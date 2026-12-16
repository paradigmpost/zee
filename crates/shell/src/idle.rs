//! Locking when idle on niri (plans/0005 1.2): the timer kscreenlocker runs
//! under KWin. PowerDevil doesn't lock on idle itself (it dims, turns screens
//! off and suspends), so without this the screen would never lock on its own.
//!
//! Idle time comes from the compositor (`ext-idle-notify-v1`), whose
//! inhibitors (a playing video, through niri's `org.freedesktop.ScreenSaver`)
//! pause it. The settings are kscreenlocker's, so System Settings → Screen
//! Locking still sets them (`kscreenlockerrc`, `[Daemon]`): `Autolock`,
//! `Timeout` (minutes) and `LockOnResume`. They're read again after every
//! idle and wake-up, and once a minute while autolock is off.
//!
//! `ZEE_IDLE_LOCK_SECS` overrides the timeout, for tests. Log line:
//! `idle: idle for <duration>`.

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
}
