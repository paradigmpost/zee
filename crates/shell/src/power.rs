//! Power actions: lock, suspend, log out, restart, shut down (plans/0001 §5).
//!
//! Each works on every login zee runs in (plans/0005):
//! - With Plasma's session manager running (ksmserver, "Plasma (zee)"), log
//!   out, restart and shut down go through it (`org.kde.Shutdown`), so apps
//!   are asked to close and the session is saved, as from Plasma's own menu.
//! - Without it, logging out ends the compositor's session (niri, or the
//!   systemd user unit named by `ZEE_SESSION_UNIT` on Zee (KWin), so
//!   `ExecStopPost` restores KWin shortcuts before KWin exits) or falls back
//!   to logind; restart and shut down go to logind.
//! - Lock: on KWin, logind, whose `Lock` signal kscreenlocker follows; on
//!   niri, zee's own locker (`screensaver.rs`), which follows that signal too.
//! - Suspend always goes to logind.
//!
//! `ZEE_POWER_DRY_RUN` set (as `script/nested` does): only log what would
//! happen. Nested sessions share the real system bus, so a click there would
//! otherwise suspend or shut down the real machine.

use std::fmt;

use anyhow::{Context as _, Result};
use gpui::App;
use zbus::blocking::Connection;

use crate::commands;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    Lock,
    Suspend,
    LogOut,
    Restart,
    ShutDown,
}

impl Action {
    pub const ALL: [Action; 5] = [
        Action::Lock,
        Action::Suspend,
        Action::LogOut,
        Action::Restart,
        Action::ShutDown,
    ];

    /// The `zee msg` command, and the word in logs.
    pub fn command(self) -> &'static str {
        match self {
            Action::Lock => "lock",
            Action::Suspend => "suspend",
            Action::LogOut => "log-out",
            Action::Restart => "restart",
            Action::ShutDown => "shut-down",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Action::Lock => "Lock Screen",
            Action::Suspend => "Suspend",
            Action::LogOut => "Log Out",
            Action::Restart => "Restart",
            Action::ShutDown => "Shut Down",
        }
    }

    /// Whether the menu asks before doing it: these end the session.
    pub fn confirms(self) -> bool {
        matches!(self, Action::LogOut | Action::Restart | Action::ShutDown)
    }
}

impl fmt::Display for Action {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.command())
    }
}

/// Registers `zee msg lock`, `suspend`, `log-out`, `restart`, `shut-down`.
/// These act at once: they're for key bindings, which are deliberate.
pub fn init(cx: &mut App) {
    for action in Action::ALL {
        commands::register(action.command(), move |cx| run(action, cx), cx);
    }
}

/// Does `action`, off the UI thread (logind may wait on polkit).
pub fn run(action: Action, cx: &mut App) {
    if action == Action::Lock && crate::screensaver::available(cx) {
        // zee's own locker (niri). It only touches this compositor, so
        // nested tests lock for real (tests/ui/lock.sh).
        log::info!("power: lock via zee");
        crate::screensaver::lock("power", cx);
        return;
    }
    if std::env::var_os("ZEE_POWER_DRY_RUN").is_some() {
        // Stable format: tests/ui/power.sh matches on it.
        log::info!("power: would {action} via {}", route(action));
        return;
    }
    log::info!("power: {action} via {}", route(action));
    std::thread::spawn(move || {
        if let Err(err) = perform(action) {
            log::error!("power: {action} failed: {err:#}");
        }
    });
}

/// Who carries `action` out, decided from what's running.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Route {
    Ksmserver,
    Niri,
    Systemd,
    Logind,
}

impl fmt::Display for Route {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Route::Ksmserver => "ksmserver",
            Route::Niri => "niri",
            Route::Systemd => "systemd",
            Route::Logind => "logind",
        })
    }
}

fn route(action: Action) -> Route {
    route_with(
        action,
        ksmserver_running(),
        std::env::var_os("NIRI_SOCKET").is_some(),
        session_unit().is_some(),
    )
}

fn route_with(action: Action, ksmserver: bool, niri: bool, has_session_unit: bool) -> Route {
    match action {
        Action::Lock | Action::Suspend => Route::Logind,
        Action::LogOut | Action::Restart | Action::ShutDown if ksmserver => Route::Ksmserver,
        Action::LogOut if niri => Route::Niri,
        Action::LogOut if has_session_unit => Route::Systemd,
        _ => Route::Logind,
    }
}

fn session_unit() -> Option<String> {
    std::env::var("ZEE_SESSION_UNIT")
        .ok()
        .filter(|unit| !unit.is_empty())
}

fn ksmserver_running() -> bool {
    let has_owner = || -> Result<bool> {
        let bus = Connection::session()?;
        let proxy = zbus::blocking::fdo::DBusProxy::new(&bus)?;
        // org.kde.Shutdown is D-Bus activated on demand (/usr/bin/plasma-shutdown),
        // so check org.kde.ksmserver (which stays owned for the Plasma session).
        Ok(proxy.name_has_owner("org.kde.ksmserver".try_into()?)?)
    };
    has_owner().unwrap_or(false)
}

fn perform(action: Action) -> Result<()> {
    match route(action) {
        Route::Ksmserver => {
            let method = match action {
                Action::LogOut => "logout",
                Action::Restart => "logoutAndReboot",
                _ => "logoutAndShutdown",
            };
            Connection::session()?
                .call_method(
                    Some("org.kde.Shutdown"),
                    "/Shutdown",
                    Some("org.kde.Shutdown"),
                    method,
                    &(),
                )
                .with_context(|| format!("org.kde.Shutdown.{method}"))?;
        }
        Route::Niri => {
            let status = std::process::Command::new("niri")
                .args(["msg", "action", "quit", "--skip-confirmation"])
                .status()
                .context("running niri msg")?;
            anyhow::ensure!(status.success(), "niri msg action quit: {status}");
        }
        Route::Systemd => {
            let unit = session_unit().context("ZEE_SESSION_UNIT is unset")?;
            let status = std::process::Command::new("systemctl")
                .args(["--user", "stop", &unit])
                .status()
                .context("running systemctl --user stop")?;
            anyhow::ensure!(status.success(), "systemctl --user stop {unit}: {status}");
        }
        Route::Logind => logind(action)?,
    }
    Ok(())
}

fn logind(action: Action) -> Result<()> {
    let bus = Connection::system()?;
    let manager = |method: &str| {
        // `true`: interactive, so polkit may ask (it usually doesn't for the
        // local, active session).
        bus.call_method(
            Some("org.freedesktop.login1"),
            "/org/freedesktop/login1",
            Some("org.freedesktop.login1.Manager"),
            method,
            &(true,),
        )
        .with_context(|| format!("login1.Manager.{method}"))
    };
    let session = |method: &str| {
        // "auto": the session zee runs in.
        bus.call_method(
            Some("org.freedesktop.login1"),
            "/org/freedesktop/login1/session/auto",
            Some("org.freedesktop.login1.Session"),
            method,
            &(),
        )
        .with_context(|| format!("login1.Session.{method}"))
    };
    match action {
        Action::Lock => session("Lock")?,
        Action::Suspend => manager("Suspend")?,
        Action::LogOut => session("Terminate")?,
        Action::Restart => manager("Reboot")?,
        Action::ShutDown => manager("PowerOff")?,
    };
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn picks_logout_route_by_session_type() {
        assert_eq!(
            route_with(Action::LogOut, true, false, true),
            Route::Ksmserver
        );
        assert_eq!(route_with(Action::LogOut, false, true, false), Route::Niri);
        assert_eq!(
            route_with(Action::LogOut, false, false, true),
            Route::Systemd
        );
        assert_eq!(
            route_with(Action::LogOut, false, false, false),
            Route::Logind
        );
        assert_eq!(
            route_with(Action::Restart, false, false, true),
            Route::Logind
        );
    }
}
