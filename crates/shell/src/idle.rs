//! Idle actions on niri (plans/0005 1.2):
//! - **Locking when idle**: the timer kscreenlocker runs under KWin.
//!   PowerDevil doesn't lock on idle itself (it dims, turns screens off and
//!   suspends), so without this the screen would never lock on its own.
//!   Settings come from `kscreenlockerrc` (`[Daemon]`): `Autolock`, `Timeout`
//!   (minutes) and `LockOnResume`.
//! - **Turning screens off when idle**: PowerDevil's DPMS action needs KWin's
//!   `org_kde_kwin_dpms`, which niri lacks, so zee powers monitors off via
//!   `niri msg action power-off-monitors`. Settings come from `powerdevilrc`
//!   (`[AC][Display]` / `[Battery][Display]`): `TurnOffDisplayWhenIdle`,
//!   `TurnOffDisplayIdleTimeoutSec` and
//!   `TurnOffDisplayIdleTimeoutWhenLockedSec`.
//!
//! Idle time comes from the compositor (`ext-idle-notify-v1`), whose
//! inhibitors (a playing video, through niri's `org.freedesktop.ScreenSaver`)
//! pause both timers. Settings are read again after every idle and wake-up,
//! and once a minute while disabled.
//!
//! Test overrides: `ZEE_IDLE_LOCK_SECS`, `ZEE_IDLE_SCREEN_OFF_SECS`.
//! Log lines: `idle: idle for <duration>`, `idle: screen off (<detail>)`.

use std::{
    path::{Path, PathBuf},
    time::Duration,
};

use anyhow::{Context as _, Result};
use wayland_client::{
    Connection, Dispatch, QueueHandle,
    globals::{GlobalListContents, registry_queue_init},
    protocol::{wl_registry, wl_seat::WlSeat},
};
use wayland_protocols::ext::idle_notify::v1::client::{
    ext_idle_notification_v1::{self, ExtIdleNotificationV1},
    ext_idle_notifier_v1::ExtIdleNotifierV1,
};

/// kscreenlocker's settings that zee follows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Settings {
    /// Lock after [`Settings::timeout`] idle.
    pub autolock: bool,
    pub timeout: Duration,
    /// Lock before sleep, so the screen is locked on waking.
    pub lock_on_resume: bool,
}

impl Default for Settings {
    /// kscreenlocker's defaults (6.8).
    fn default() -> Self {
        Self {
            autolock: true,
            timeout: Duration::from_secs(5 * 60),
            lock_on_resume: true,
        }
    }
}

impl Settings {
    pub fn load() -> Self {
        let mut settings = config_home()
            .and_then(|dir| std::fs::read_to_string(dir.join("kscreenlockerrc")).ok())
            .map(|contents| Self::parse(&contents))
            .unwrap_or_default();
        if let Some(secs) = std::env::var("ZEE_IDLE_LOCK_SECS")
            .ok()
            .and_then(|secs| secs.parse().ok())
        {
            settings.autolock = true;
            settings.timeout = Duration::from_secs(secs);
        }
        settings
    }

    fn parse(contents: &str) -> Self {
        let mut settings = Self::default();
        let mut in_daemon = false;
        for line in contents.lines().map(str::trim) {
            if line.starts_with('[') {
                in_daemon = line == "[Daemon]";
                continue;
            }
            let Some((key, value)) = line.split_once('=').filter(|_| in_daemon) else {
                continue;
            };
            let (key, value) = (key.trim(), value.trim());
            match key {
                "Autolock" => settings.autolock = value != "false",
                "LockOnResume" => settings.lock_on_resume = value != "false",
                "Timeout" => {
                    if let Ok(minutes) = value.parse::<u64>() {
                        settings.timeout = Duration::from_secs(minutes.max(1) * 60);
                    }
                }
                _ => {}
            }
        }
        settings
    }
}

/// PowerDevil's DPMS settings that zee follows on niri.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DpmsSettings {
    /// Turn displays off after idle.
    pub enabled: bool,
    /// Idle time before turning displays off when unlocked.
    pub timeout: Duration,
    /// Shorter idle time before turning displays off while the screen is locked.
    pub when_locked: Option<Duration>,
}

impl DpmsSettings {
    /// PowerDevil 6.8's defaults (`ProfileDefaults::defaultTurnOffDisplayIdleTimeoutSec`
    /// and `TurnOffDisplayIdleTimeoutWhenLockedSec`).
    pub fn defaults(on_battery: bool) -> Self {
        Self {
            enabled: true,
            timeout: Duration::from_secs(if on_battery { 5 * 60 } else { 10 * 60 }),
            when_locked: Some(Duration::from_secs(60)),
        }
    }

    pub fn load() -> Self {
        let on_battery = on_battery_power();
        let mut settings = config_home()
            .and_then(|dir| std::fs::read_to_string(dir.join("powerdevilrc")).ok())
            .map(|contents| Self::parse(&contents, on_battery))
            .unwrap_or_else(|| Self::defaults(on_battery));
        if let Some(secs) = std::env::var("ZEE_IDLE_SCREEN_OFF_SECS")
            .ok()
            .and_then(|secs| secs.parse::<u64>().ok())
        {
            let timeout = Duration::from_secs(secs.max(1));
            settings.enabled = true;
            settings.timeout = timeout;
            settings.when_locked = Some(timeout);
        }
        settings
    }

    fn parse(contents: &str, on_battery: bool) -> Self {
        let mut settings = Self::defaults(on_battery);
        let target_section = if on_battery {
            "[Battery][Display]"
        } else {
            "[AC][Display]"
        };
        let mut in_section = false;
        for line in contents.lines().map(str::trim) {
            if line.starts_with('[') {
                in_section = line == target_section;
                continue;
            }
            let Some((key, value)) = line.split_once('=').filter(|_| in_section) else {
                continue;
            };
            let (key, value) = (key.trim(), value.trim());
            match key {
                "TurnOffDisplayWhenIdle" => settings.enabled = value != "false",
                "TurnOffDisplayIdleTimeoutSec" => {
                    if let Ok(secs) = value.parse::<i64>() {
                        if secs <= 0 {
                            settings.enabled = false;
                        } else {
                            settings.timeout = Duration::from_secs(secs as u64);
                        }
                    }
                }
                "TurnOffDisplayIdleTimeoutWhenLockedSec" => {
                    if let Ok(secs) = value.parse::<i64>() {
                        settings.when_locked = if secs < 0 {
                            None
                        } else {
                            Some(Duration::from_secs(secs.max(1) as u64))
                        };
                    }
                }
                _ => {}
            }
        }
        settings
    }
}

/// Best-effort AC vs battery check from sysfs; desktops without a battery return `false`.
fn on_battery_power() -> bool {
    let Ok(entries) = std::fs::read_dir("/sys/class/power_supply") else {
        return false;
    };
    let mut has_battery = false;
    let mut has_mains = false;
    let mut any_mains_online = false;
    for entry in entries.flatten() {
        let path = entry.path();
        let Ok(kind) = std::fs::read_to_string(path.join("type")) else {
            continue;
        };
        match kind.trim() {
            "Battery" => has_battery = true,
            "Mains" => {
                has_mains = true;
                if std::fs::read_to_string(path.join("online"))
                    .is_ok_and(|online| online.trim() == "1")
                {
                    any_mains_online = true;
                }
            }
            _ => {}
        }
    }
    has_battery && has_mains && !any_mains_online
}

fn config_home() -> Option<PathBuf> {
    std::env::var_os("XDG_CONFIG_HOME")
        .filter(|dir| !dir.is_empty())
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|home| Path::new(&home).join(".config")))
}

/// Calls `on_idle` (on its own thread) each time the session has been idle
/// for the configured timeout.
pub fn start(on_idle: impl Fn() + Send + 'static) -> Result<()> {
    let conn = Connection::connect_to_env().context("connecting to the compositor")?;
    let (globals, mut queue) =
        registry_queue_init::<Idle>(&conn).context("listing the compositor's globals")?;
    let qh = queue.handle();
    let notifier: ExtIdleNotifierV1 = globals
        .bind(&qh, 1..=2, ())
        .context("the compositor has no ext-idle-notify-v1")?;
    let seat: WlSeat = globals.bind(&qh, 1..=1, ()).context("no seat")?;

    std::thread::Builder::new()
        .name("zee-idle".into())
        .spawn(move || {
            loop {
                let settings = Settings::load();
                if !settings.autolock {
                    std::thread::sleep(Duration::from_secs(60));
                    continue;
                }
                let millis = settings.timeout.as_millis().clamp(1000, u32::MAX as u128) as u32;
                let notification = notifier.get_idle_notification(millis, &seat, &qh, ());
                let mut idle = Idle::default();
                while !idle.idled {
                    if queue.blocking_dispatch(&mut idle).is_err() {
                        return;
                    }
                }
                log::info!("idle: idle for {:?}", settings.timeout);
                on_idle();
                while !idle.resumed {
                    if queue.blocking_dispatch(&mut idle).is_err() {
                        return;
                    }
                }
                notification.destroy();
            }
        })
        .context("starting the idle thread")?;
    Ok(())
}

/// Calls `on_screen_off` (on its own thread) when the session has been idle for
/// PowerDevil's display-off timeout (or its shorter locked timeout while
/// `is_locked()` is true).
pub fn start_dpms(
    is_locked: impl Fn() -> bool + Send + 'static,
    on_screen_off: impl Fn() + Send + 'static,
) -> Result<()> {
    let conn = Connection::connect_to_env().context("connecting to the compositor")?;
    let (globals, mut queue) =
        registry_queue_init::<DpmsIdle>(&conn).context("listing the compositor's globals")?;
    let qh = queue.handle();
    let notifier: ExtIdleNotifierV1 = globals
        .bind(&qh, 1..=2, ())
        .context("the compositor has no ext-idle-notify-v1")?;
    let seat: WlSeat = globals.bind(&qh, 1..=1, ()).context("no seat")?;

    std::thread::Builder::new()
        .name("zee-idle-dpms".into())
        .spawn(move || {
            loop {
                let settings = DpmsSettings::load();
                if !settings.enabled {
                    std::thread::sleep(Duration::from_secs(60));
                    continue;
                }
                let unlocked_ms = settings.timeout.as_millis().clamp(1000, u32::MAX as u128) as u32;
                let unlocked_notif =
                    notifier.get_idle_notification(unlocked_ms, &seat, &qh, DpmsKind::Unlocked);
                let locked_timeout = settings
                    .when_locked
                    .filter(|locked| *locked < settings.timeout);
                let locked_notif = locked_timeout.map(|timeout| {
                    let ms = timeout.as_millis().clamp(1000, u32::MAX as u128) as u32;
                    notifier.get_idle_notification(ms, &seat, &qh, DpmsKind::Locked)
                });

                let mut state = DpmsIdle::default();
                let mut powered_off = false;
                while !state.resumed {
                    if queue.blocking_dispatch(&mut state).is_err() {
                        return;
                    }
                    if !powered_off && state.locked_idled && is_locked() {
                        log::info!(
                            "idle: screen off (locked, idle for {:?})",
                            locked_timeout.unwrap_or(settings.timeout)
                        );
                        on_screen_off();
                        powered_off = true;
                    }
                    if !powered_off && state.unlocked_idled {
                        log::info!("idle: screen off (idle for {:?})", settings.timeout);
                        on_screen_off();
                        powered_off = true;
                    }
                }
                unlocked_notif.destroy();
                if let Some(notif) = locked_notif {
                    notif.destroy();
                }
            }
        })
        .context("starting the DPMS idle thread")?;
    Ok(())
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum DpmsKind {
    Unlocked,
    Locked,
}

#[derive(Default)]
struct DpmsIdle {
    unlocked_idled: bool,
    locked_idled: bool,
    resumed: bool,
}

impl Dispatch<ExtIdleNotificationV1, DpmsKind> for DpmsIdle {
    fn event(
        state: &mut Self,
        _: &ExtIdleNotificationV1,
        event: ext_idle_notification_v1::Event,
        kind: &DpmsKind,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        match event {
            ext_idle_notification_v1::Event::Idled => match kind {
                DpmsKind::Unlocked => state.unlocked_idled = true,
                DpmsKind::Locked => state.locked_idled = true,
            },
            ext_idle_notification_v1::Event::Resumed => state.resumed = true,
            _ => {}
        }
    }
}

impl Dispatch<wl_registry::WlRegistry, GlobalListContents> for DpmsIdle {
    fn event(
        _: &mut Self,
        _: &wl_registry::WlRegistry,
        _: wl_registry::Event,
        _: &GlobalListContents,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
}

wayland_client::delegate_noop!(DpmsIdle: ignore WlSeat);
wayland_client::delegate_noop!(DpmsIdle: ExtIdleNotifierV1);

#[derive(Default)]
struct Idle {
    idled: bool,
    resumed: bool,
}

impl Dispatch<ExtIdleNotificationV1, ()> for Idle {
    fn event(
        state: &mut Self,
        _: &ExtIdleNotificationV1,
        event: ext_idle_notification_v1::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        match event {
            ext_idle_notification_v1::Event::Idled => state.idled = true,
            ext_idle_notification_v1::Event::Resumed => state.resumed = true,
            _ => {}
        }
    }
}

impl Dispatch<wl_registry::WlRegistry, GlobalListContents> for Idle {
    fn event(
        _: &mut Self,
        _: &wl_registry::WlRegistry,
        _: wl_registry::Event,
        _: &GlobalListContents,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
}

wayland_client::delegate_noop!(Idle: ignore WlSeat);
wayland_client::delegate_noop!(Idle: ExtIdleNotifierV1);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_kscreenlockers_settings() {
        assert_eq!(Settings::parse(""), Settings::default());
        let settings = Settings::parse(
            "[Greeter]\nTimeout=1\n\n[Daemon]\nAutolock=false\nTimeout=15\nLockOnResume=false\n",
        );
        assert_eq!(
            settings,
            Settings {
                autolock: false,
                timeout: Duration::from_secs(15 * 60),
                lock_on_resume: false,
            }
        );
    }

    #[test]
    fn reads_powerdevils_dpms_settings() {
        assert_eq!(
            DpmsSettings::parse("", false),
            DpmsSettings::defaults(false)
        );
        assert_eq!(DpmsSettings::parse("", true), DpmsSettings::defaults(true));

        let ac = DpmsSettings::parse(
            "[AC][Display]\nTurnOffDisplayWhenIdle=true\nTurnOffDisplayIdleTimeoutSec=900\nTurnOffDisplayIdleTimeoutWhenLockedSec=30\n\n[Battery][Display]\nTurnOffDisplayWhenIdle=false\n",
            false,
        );
        assert_eq!(
            ac,
            DpmsSettings {
                enabled: true,
                timeout: Duration::from_secs(900),
                when_locked: Some(Duration::from_secs(30)),
            }
        );

        let battery = DpmsSettings::parse(
            "[AC][Display]\nTurnOffDisplayIdleTimeoutSec=900\n\n[Battery][Display]\nTurnOffDisplayWhenIdle=false\n",
            true,
        );
        assert!(!battery.enabled);

        let no_locked_dpms = DpmsSettings::parse(
            "[AC][Display]\nTurnOffDisplayIdleTimeoutWhenLockedSec=-1\n",
            false,
        );
        assert_eq!(no_locked_dpms.when_locked, None);
    }
}
