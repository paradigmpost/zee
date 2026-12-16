//! Locking on niri (plans/0005 1.2). KWin locks for itself (kscreenlocker), so
//! all of this runs on niri only:
//! - **The locker**: `zee lock-screen` (`lock/`), its own process. Started by
//!   `zee msg lock` (keys, the power menu), when idle (`idle.rs`, the timer
//!   kscreenlocker runs under KWin), logind's `Lock` and before sleep. If it
//!   dies while locked, the compositor keeps the session locked and a new one
//!   is started.
//! - **Not `org.freedesktop.ScreenSaver`**: niri serves it itself (Inhibit and
//!   UnInhibit only, pausing its idle notifications, which PowerDevil's idle
//!   time and `idle.rs` both come from), and won't hand it over. So
//!   PowerDevil's own `Lock` calls (a lid set to "turn off screen") fail on
//!   niri; its default, suspending, locks through logind below.
//! - **logind** (not in nested tests, which share this machine's system bus):
//!   its `Lock` and `Unlock` signals (`loginctl lock-session`, and
//!   `unlock-session`, which takes an admin: a way back in from another TTY),
//!   locking before sleep (a delay inhibitor, released once locked) and the
//!   session's `LockedHint`.
//!
//! Log lines for tests: `screensaver: locking (<why>)`, `screensaver: locked`,
//! `screensaver: unlocked`.

use std::{
    io::{BufRead as _, BufReader},
    path::PathBuf,
    process::{Command, Stdio},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant},
};

use anyhow::{Context as _, Result};
use gpui::{App, AsyncApp, BorrowAppContext as _, Global};
use zbus::zvariant::OwnedFd;

/// Restarts of a crashing locker allowed within [`RESTART_WINDOW`].
const MAX_RESTARTS: usize = 5;
const RESTART_WINDOW: Duration = Duration::from_secs(60);

/// What the shell's side of locking hears about.
enum Event {
    /// Lock now; the reason is for the log.
    Lock(&'static str),
    /// logind's `Unlock` (`loginctl unlock-session`, which takes an admin).
    Unlock,
    /// The locker reports the session locked.
    Locked,
    /// The locker exited: its status code, if it wasn't killed by a signal.
    Exited(Option<i32>),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum State {
    Unlocked,
    /// The locker is starting; the compositor hasn't locked yet.
    Locking,
    Locked,
}

/// What the logind threads share with the shell.
#[derive(Default)]
struct Shared {
    /// logind's delay inhibitor for sleep, held until the screen is locked.
    sleep_inhibitor: Option<OwnedFd>,
}

struct Locker {
    state: State,
    /// Shared with the DPMS idle thread so it uses the shorter locked timeout.
    locked: Arc<AtomicBool>,
    events: async_channel::Sender<Event>,
    shared: Arc<Mutex<Shared>>,
    restarts: Vec<Instant>,
    /// The running locker's stdin, for `unlock`.
    locker_input: Option<std::process::ChildStdin>,
    logind: Option<Logind>,
}

impl Global for Locker {}

/// Whether this session's locking is zee's (niri).
pub fn available(cx: &App) -> bool {
    cx.has_global::<Locker>()
}

/// Locks the screen, unless it already is.
pub fn lock(why: &'static str, cx: &mut App) {
    if let Some(locker) = cx.try_global::<Locker>() {
        locker.events.send_blocking(Event::Lock(why)).ok();
    }
}

pub fn init(cx: &mut App) {
    if std::env::var_os("NIRI_SOCKET").is_none() {
        return;
    }
    let (events, incoming) = async_channel::unbounded();
    let shared = Arc::new(Mutex::new(Shared::default()));
    let locked = Arc::new(AtomicBool::new(false));

    let idle_events = events.clone();
    if let Err(err) = crate::idle::start(move || {
        idle_events.send_blocking(Event::Lock("idle")).ok();
    }) {
        log::error!("screensaver: no idle lock: {err:#}");
    }
    let dpms_locked = locked.clone();
    if let Err(err) = crate::idle::start_dpms(
        move || dpms_locked.load(Ordering::Relaxed),
        power_off_monitors,
    ) {
        log::error!("screensaver: no idle screen-off: {err:#}");
    }
    // Nested tests share this machine's system bus: leave its logind alone.
    let logind = if std::env::var_os("ZEE_POWER_DRY_RUN").is_some() {
        None
    } else {
        match Logind::start(events.clone(), shared.clone()) {
            Ok(logind) => Some(logind),
            Err(err) => {
                log::error!("screensaver: no logind: {err:#}");
                None
            }
        }
    };

    cx.set_global(Locker {
        state: State::Unlocked,
        locked,
        events,
        shared,
        restarts: Vec::new(),
        locker_input: None,
        logind,
    });
    cx.spawn(async move |cx: &mut AsyncApp| {
        while let Ok(event) = incoming.recv().await {
            cx.update(|cx| cx.update_global::<Locker, _>(|locker, _| locker.handle(event)));
        }
    })
    .detach();
}

impl Locker {
    fn handle(&mut self, event: Event) {
        match event {
            Event::Lock(why) => {
                if self.state == State::Unlocked {
                    log::info!("screensaver: locking ({why})");
                    self.restarts.clear();
                    self.start();
                } else if self.state == State::Locked {
                    // Already locked: nothing holds sleep back.
                    self.shared.lock().unwrap().sleep_inhibitor = None;
                }
            }
            Event::Unlock => {
                if let Some(input) = self.locker_input.as_mut() {
                    use std::io::Write as _;
                    log::info!("screensaver: unlocking (logind)");
                    writeln!(input, "unlock")
                        .map_err(|err| log::warn!("screensaver: telling the locker: {err}"))
                        .ok();
                }
            }
            Event::Locked => {
                if self.state != State::Locked {
                    log::info!("screensaver: locked");
                    self.set_locked(true);
                }
            }
            Event::Exited(_) if self.state == State::Unlocked => {}
            Event::Exited(Some(0)) => {
                log::info!("screensaver: unlocked");
                self.set_locked(false);
            }
            Event::Exited(Some(2)) => {
                // Another locker (swaylock?) holds the lock; it's theirs.
                log::warn!("screensaver: the compositor refused the lock; another locker?");
                self.set_locked(false);
            }
            Event::Exited(status) => {
                let now = Instant::now();
                self.restarts
                    .retain(|at| now.duration_since(*at) < RESTART_WINDOW);
                if self.restarts.len() >= MAX_RESTARTS {
                    // The compositor keeps the session locked (niri shows a
                    // plain color); a later Lock tries again.
                    log::error!(
                        "screensaver: the locker keeps failing ({status:?}); giving up for now"
                    );
                    self.state = State::Unlocked;
                    return;
                }
                log::error!("screensaver: the locker exited ({status:?}) while locked; restarting");
                self.restarts.push(now);
                self.start();
            }
        }
    }

    fn start(&mut self) {
        self.state = State::Locking;
        match spawn_locker(self.events.clone()) {
            Ok(input) => self.locker_input = Some(input),
            Err(err) => {
                log::error!("screensaver: can't start the locker: {err:#}");
                self.state = State::Unlocked;
                self.shared.lock().unwrap().sleep_inhibitor = None;
            }
        }
    }

    fn set_locked(&mut self, locked: bool) {
        let was_locked = self.state == State::Locked;
        self.state = if locked {
            State::Locked
        } else {
            State::Unlocked
        };
        self.locked.store(locked, Ordering::Relaxed);
        if !locked {
            self.locker_input = None;
        }
        // Locked, or failed to: either way sleep may go ahead.
        self.shared.lock().unwrap().sleep_inhibitor = None;
        if locked != was_locked
            && let Some(logind) = &self.logind
        {
            logind.set_locked_hint(locked);
        }
    }
}

/// Starts `zee lock-screen`; a thread reports its `locked` line and its exit.
/// Returns its stdin.
fn spawn_locker(events: async_channel::Sender<Event>) -> Result<std::process::ChildStdin> {
    let exe = locker_executable()?;
    let mut child = Command::new(exe)
        .arg("lock-screen")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .context("starting zee lock-screen")?;
    let stdout = child.stdout.take().context("the locker's stdout")?;
    let stdin = child.stdin.take().context("the locker's stdin")?;
    std::thread::Builder::new()
        .name("zee-locker".into())
        .spawn(move || {
            for line in BufReader::new(stdout).lines() {
                match line {
                    Ok(line) if line == "locked" => {
                        events.send_blocking(Event::Locked).ok();
                    }
                    Ok(_) => {}
                    Err(_) => break,
                }
            }
            let status = child.wait().ok().and_then(|status| status.code());
            events.send_blocking(Event::Exited(status)).ok();
        })
        .context("starting the locker's watcher")?;
    Ok(stdin)
}

/// This login's logind session: its `Lock` signal, sleep, and `LockedHint`.
struct Logind {
    bus: zbus::blocking::Connection,
    session: zbus::zvariant::OwnedObjectPath,
}

const LOGIND: &str = "org.freedesktop.login1";
const MANAGER_PATH: &str = "/org/freedesktop/login1";
const MANAGER: &str = "org.freedesktop.login1.Manager";
const SESSION: &str = "org.freedesktop.login1.Session";

impl Logind {
    fn start(events: async_channel::Sender<Event>, shared: Arc<Mutex<Shared>>) -> Result<Self> {
        let bus = zbus::blocking::Connection::system()?;
        // "auto": the caller's session, else (zee runs as a user service,
        // outside it) the user's graphical one.
        let session: zbus::zvariant::OwnedObjectPath = bus
            .call_method(
                Some(LOGIND),
                MANAGER_PATH,
                Some(MANAGER),
                "GetSession",
                &("auto",),
            )
            .context("login1.Manager.GetSession")?
            .body()
            .deserialize()?;
        log::info!("screensaver: logind session {}", session.as_str());
        take_sleep_inhibitor(&bus, &shared);

        let lock_rule = zbus::MatchRule::builder()
            .msg_type(zbus::message::Type::Signal)
            .sender(LOGIND)?
            .path(session.clone())?
            .interface(SESSION)?
            .member("Lock")?
            .build();
        let sleep_rule = zbus::MatchRule::builder()
            .msg_type(zbus::message::Type::Signal)
            .sender(LOGIND)?
            .path(MANAGER_PATH)?
            .interface(MANAGER)?
            .member("PrepareForSleep")?
            .build();
        let unlock_rule = zbus::MatchRule::builder()
            .msg_type(zbus::message::Type::Signal)
            .sender(LOGIND)?
            .path(session.clone())?
            .interface(SESSION)?
            .member("Unlock")?
            .build();
        let locks = zbus::blocking::MessageIterator::for_match_rule(lock_rule, &bus, None)?;
        let unlocks = zbus::blocking::MessageIterator::for_match_rule(unlock_rule, &bus, None)?;
        let sleeps = zbus::blocking::MessageIterator::for_match_rule(sleep_rule, &bus, None)?;

        let unlock_events = events.clone();
        std::thread::Builder::new()
            .name("zee-logind-unlock".into())
            .spawn(move || {
                for _ in unlocks.flatten() {
                    unlock_events.send_blocking(Event::Unlock).ok();
                }
            })?;
        let lock_events = events.clone();
        std::thread::Builder::new()
            .name("zee-logind-lock".into())
            .spawn(move || {
                for _ in locks.flatten() {
                    lock_events.send_blocking(Event::Lock("logind")).ok();
                }
            })?;
        let sleep_bus = bus.clone();
        std::thread::Builder::new()
            .name("zee-logind-sleep".into())
            .spawn(move || {
                for message in sleeps.flatten() {
                    let Ok(going_to_sleep) = message.body().deserialize::<bool>() else {
                        continue;
                    };
                    if going_to_sleep && !crate::idle::Settings::load().lock_on_resume {
                        // "Lock after waking from sleep" is off.
                        shared.lock().unwrap().sleep_inhibitor = None;
                    } else if going_to_sleep {
                        events.send_blocking(Event::Lock("sleep")).ok();
                        // If locking hangs, sleep anyway: logind would after
                        // its InhibitDelayMaxSec (5 s) regardless.
                        let shared = shared.clone();
                        std::thread::spawn(move || {
                            std::thread::sleep(Duration::from_secs(3));
                            shared.lock().unwrap().sleep_inhibitor = None;
                        });
                    } else {
                        take_sleep_inhibitor(&sleep_bus, &shared);
                    }
                }
            })?;
        Ok(Self { bus, session })
    }

    fn set_locked_hint(&self, locked: bool) {
        self.bus
            .call_method(
                Some(LOGIND),
                self.session.as_str(),
                Some(SESSION),
                "SetLockedHint",
                &(locked,),
            )
            .map_err(|err| log::warn!("screensaver: SetLockedHint: {err}"))
            .ok();
    }
}

/// Holds sleep back until the screen is locked (released in `set_locked`).
fn take_sleep_inhibitor(bus: &zbus::blocking::Connection, shared: &Mutex<Shared>) {
    let fd = bus
        .call_method(
            Some(LOGIND),
            MANAGER_PATH,
            Some(MANAGER),
            "Inhibit",
            &("sleep", "zee", "Lock the screen before sleep", "delay"),
        )
        .and_then(|reply| reply.body().deserialize::<OwnedFd>());
    match fd {
        Ok(fd) => shared.lock().unwrap().sleep_inhibitor = Some(fd),
        Err(err) => log::warn!("screensaver: no sleep inhibitor: {err}"),
    }
}

/// Powers off monitors through niri (PowerDevil's DPMS needs KWin's
/// `org_kde_kwin_dpms`). Moving the pointer or pressing a key wakes them.
fn power_off_monitors() {
    if std::env::var_os("ZEE_POWER_DRY_RUN").is_some() {
        log::info!("screensaver: would power off monitors");
        return;
    }
    log::info!("screensaver: powering off monitors");
    match Command::new("niri")
        .args(["msg", "action", "power-off-monitors"])
        .status()
    {
        Ok(status) if status.success() => {}
        Ok(status) => log::error!("screensaver: niri msg action power-off-monitors: {status}"),
        Err(err) => log::error!("screensaver: running niri msg: {err}"),
    }
}

/// Path to `zee` for spawning `zee lock-screen`.
///
/// On Linux, replacing the binary on disk (e.g. `script/install-niri-session`
/// while zee is running) makes `/proc/self/exe` end in ` (deleted)`. Strip that
/// suffix when the replacement path exists so locking still works without
/// restarting the shell first.
fn locker_executable() -> Result<PathBuf> {
    let exe = std::env::current_exe().context("finding zee's executable")?;
    Ok(resolve_deleted_exe(exe))
}

fn resolve_deleted_exe(exe: PathBuf) -> PathBuf {
    if exe.exists() {
        return exe;
    }
    if let Some(original) = exe.to_str().and_then(|s| s.strip_suffix(" (deleted)")) {
        let replaced = PathBuf::from(original);
        if replaced.exists() {
            return replaced;
        }
    }
    exe
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolves_replaced_binary_path() {
        let dir = std::env::temp_dir().join(format!("zee-exe-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let bin = dir.join("zee");
        std::fs::write(&bin, b"").unwrap();
        let deleted = PathBuf::from(format!("{} (deleted)", bin.display()));
        assert_eq!(resolve_deleted_exe(deleted), bin);
        assert_eq!(resolve_deleted_exe(bin.clone()), bin);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
