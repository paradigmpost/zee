//! Locking on niri (plans/0005 1.2). KWin locks for itself (kscreenlocker), so
//! all of this runs on niri only:
//! - **The locker**: `zee lock-screen` (`lock/`), its own process. Started by
//!   `zee msg lock`, `org.freedesktop.ScreenSaver.Lock`, logind's `Lock` and
//!   before sleep. If it dies while locked, the compositor keeps the session
//!   locked and a new one is started.
//! - **`org.freedesktop.ScreenSaver`** on the session bus, as KWin serves it on
//!   Plasma: PowerDevil locks through it on idle, and apps inhibit through it
//!   (videos). Inhibitions go on to PowerDevil's policy agent.
//! - **logind** (not in nested tests, which share this machine's system bus):
//!   its `Lock` and `Unlock` signals (`loginctl lock-session`, and
//!   `unlock-session`, which takes an admin: a way back in from another TTY),
//!   locking before sleep (a delay inhibitor, released once locked) and the
//!   session's `LockedHint`.
//!
//! Log lines for tests: `screensaver: locking (<why>)`, `screensaver: locked`,
//! `screensaver: unlocked`, `screensaver: inhibit app="…" cookie=N`,
//! `screensaver: uninhibit cookie=N`.

use std::{
    collections::HashMap,
    io::{BufRead as _, BufReader},
    process::{Command, Stdio},
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

use anyhow::{Context as _, Result};
use gpui::{App, AsyncApp, BorrowAppContext as _, Global};
use zbus::zvariant::OwnedFd;

const BUS_NAME: &str = "org.freedesktop.ScreenSaver";
/// KDE apps use the first, freedesktop ones the second.
const OBJECT_PATHS: [&str; 2] = ["/ScreenSaver", "/org/freedesktop/ScreenSaver"];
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

/// What the D-Bus and logind threads read.
#[derive(Default)]
struct Shared {
    /// When the screen locked, while it is.
    locked_since: Option<Instant>,
    /// logind's delay inhibitor for sleep, held until the screen is locked.
    sleep_inhibitor: Option<OwnedFd>,
}

struct Locker {
    state: State,
    events: async_channel::Sender<Event>,
    shared: Arc<Mutex<Shared>>,
    restarts: Vec<Instant>,
    /// The running locker's stdin, for `unlock`.
    locker_input: Option<std::process::ChildStdin>,
    bus: Option<zbus::blocking::Connection>,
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

    let bus = match serve(events.clone(), shared.clone()) {
        Ok(bus) => Some(bus),
        Err(err) => {
            log::error!("screensaver: not serving {BUS_NAME}: {err:#}");
            None
        }
    };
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
        events,
        shared,
        restarts: Vec::new(),
        locker_input: None,
        bus,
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
        if !locked {
            self.locker_input = None;
        }
        {
            let mut shared = self.shared.lock().unwrap();
            shared.locked_since = locked.then(Instant::now);
            // Locked, or failed to: either way sleep may go ahead.
            shared.sleep_inhibitor = None;
        }
        if locked != was_locked {
            if let Some(bus) = &self.bus {
                for path in OBJECT_PATHS {
                    bus.emit_signal(None::<()>, path, BUS_NAME, "ActiveChanged", &(locked,))
                        .map_err(|err| log::warn!("screensaver: ActiveChanged: {err}"))
                        .ok();
                }
            }
            if let Some(logind) = &self.logind {
                logind.set_locked_hint(locked);
            }
        }
    }
}

/// Starts `zee lock-screen`; a thread reports its `locked` line and its exit.
/// Returns its stdin.
fn spawn_locker(events: async_channel::Sender<Event>) -> Result<std::process::ChildStdin> {
    let exe = std::env::current_exe().context("finding zee's executable")?;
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

/// Serves `org.freedesktop.ScreenSaver`, if no one else does.
fn serve(
    events: async_channel::Sender<Event>,
    shared: Arc<Mutex<Shared>>,
) -> Result<zbus::blocking::Connection> {
    let inhibitions = Arc::new(Mutex::new(Inhibitions::default()));
    let mut builder = zbus::blocking::connection::Builder::session()?;
    for path in OBJECT_PATHS {
        builder = builder.serve_at(
            path,
            ScreenSaver {
                events: events.clone(),
                shared: shared.clone(),
                inhibitions: inhibitions.clone(),
            },
        )?;
    }
    let connection = builder.build()?;
    match connection
        .request_name_with_flags(BUS_NAME, zbus::fdo::RequestNameFlags::DoNotQueue.into())?
    {
        zbus::fdo::RequestNameReply::PrimaryOwner => {}
        _ => anyhow::bail!("{BUS_NAME} is taken"),
    }
    log::info!("screensaver: serving {BUS_NAME}");

    // An app that exits without uninhibiting loses its inhibitions.
    let watcher = connection.clone();
    std::thread::Builder::new()
        .name("zee-inhibitions".into())
        .spawn(move || {
            let Ok(dbus) = zbus::blocking::fdo::DBusProxy::new(&watcher) else {
                return;
            };
            let Ok(changes) = dbus.receive_name_owner_changed() else {
                return;
            };
            for change in changes {
                let Ok(args) = change.args() else { continue };
                if args.new_owner().is_none() {
                    let gone = args.name().to_string();
                    let released = inhibitions.lock().unwrap().release_owner(&gone);
                    for inhibition in released {
                        log::info!(
                            "screensaver: uninhibit cookie={} (owner gone)",
                            inhibition.0
                        );
                        inhibition.1.release(&watcher);
                    }
                }
            }
        })?;
    Ok(connection)
}

/// One app's inhibition, and PowerDevil's cookie for it if PowerDevil runs.
struct Inhibition {
    owner: String,
    powerdevil: Option<u32>,
}

impl Inhibition {
    fn release(&self, bus: &zbus::blocking::Connection) {
        if let Some(cookie) = self.powerdevil {
            powerdevil_release(bus, cookie)
                .map_err(|err| log::warn!("screensaver: releasing PowerDevil's inhibition: {err}"))
                .ok();
        }
    }
}

#[derive(Default)]
struct Inhibitions {
    next_cookie: u32,
    active: HashMap<u32, Inhibition>,
}

impl Inhibitions {
    fn release_owner(&mut self, owner: &str) -> Vec<(u32, Inhibition)> {
        let cookies: Vec<u32> = self
            .active
            .iter()
            .filter(|(_, inhibition)| inhibition.owner == owner)
            .map(|(cookie, _)| *cookie)
            .collect();
        cookies
            .into_iter()
            .filter_map(|cookie| self.active.remove(&cookie).map(|i| (cookie, i)))
            .collect()
    }
}

// PowerDevil's `PolicyAgent`, which owns idle actions on every zee login.
const POLICY_AGENT: &str = "org.kde.Solid.PowerManagement.PolicyAgent";
const POLICY_AGENT_PATH: &str = "/org/kde/Solid/PowerManagement/PolicyAgent";

fn powerdevil_release(bus: &zbus::blocking::Connection, cookie: u32) -> Result<()> {
    bus.call_method(
        Some(POLICY_AGENT),
        POLICY_AGENT_PATH,
        Some(POLICY_AGENT),
        "ReleaseInhibition",
        &(cookie,),
    )?;
    Ok(())
}

/// PowerDevil's `ChangeScreenSettings`: no dimming, screens off or locking,
/// which is what kscreenlocker asks for on Plasma.
const INHIBIT_SCREEN_SETTINGS: u32 = 4;

struct ScreenSaver {
    events: async_channel::Sender<Event>,
    shared: Arc<Mutex<Shared>>,
    inhibitions: Arc<Mutex<Inhibitions>>,
}

#[zbus::interface(name = "org.freedesktop.ScreenSaver")]
impl ScreenSaver {
    #[zbus(name = "Lock")]
    async fn lock(&self) {
        self.events.send(Event::Lock("ScreenSaver.Lock")).await.ok();
    }

    #[zbus(name = "GetActive")]
    fn get_active(&self) -> bool {
        self.shared.lock().unwrap().locked_since.is_some()
    }

    /// Seconds the screen has been locked; 0 when it isn't.
    #[zbus(name = "GetActiveTime")]
    fn get_active_time(&self) -> u32 {
        self.shared
            .lock()
            .unwrap()
            .locked_since
            .map_or(0, |since| since.elapsed().as_secs() as u32)
    }

    /// Only locking is honored, as kscreenlocker does: nothing unlocks
    /// without a password.
    #[zbus(name = "SetActive")]
    async fn set_active(&self, active: bool) -> bool {
        if active {
            self.events
                .send(Event::Lock("ScreenSaver.SetActive"))
                .await
                .ok();
        }
        active
    }

    /// Idle time is PowerDevil's to track (through the compositor).
    #[zbus(name = "SimulateUserActivity")]
    fn simulate_user_activity(&self) {}

    #[zbus(name = "GetSessionIdleTime")]
    fn get_session_idle_time(&self) -> u32 {
        0
    }

    #[zbus(name = "Inhibit")]
    async fn inhibit(
        &self,
        application_name: String,
        reason_for_inhibit: String,
        #[zbus(header)] header: zbus::message::Header<'_>,
        #[zbus(connection)] connection: &zbus::Connection,
    ) -> u32 {
        let owner = header
            .sender()
            .map(|sender| sender.to_string())
            .unwrap_or_default();
        // Async: a blocking call here would wait on the very connection
        // that has to deliver its reply.
        let powerdevil = async {
            let reply = connection
                .call_method(
                    Some(POLICY_AGENT),
                    POLICY_AGENT_PATH,
                    Some(POLICY_AGENT),
                    "AddInhibition",
                    &(
                        INHIBIT_SCREEN_SETTINGS,
                        application_name.as_str(),
                        reason_for_inhibit.as_str(),
                    ),
                )
                .await?;
            reply.body().deserialize::<u32>()
        }
        .await
        .map_err(|err| log::info!("screensaver: no PowerDevil to inhibit: {err}"))
        .ok();
        let mut inhibitions = self.inhibitions.lock().unwrap();
        inhibitions.next_cookie += 1;
        let cookie = inhibitions.next_cookie;
        inhibitions
            .active
            .insert(cookie, Inhibition { owner, powerdevil });
        log::info!("screensaver: inhibit app={application_name:?} cookie={cookie}");
        cookie
    }

    #[zbus(name = "UnInhibit")]
    async fn un_inhibit(&self, cookie: u32, #[zbus(connection)] connection: &zbus::Connection) {
        let inhibition = self.inhibitions.lock().unwrap().active.remove(&cookie);
        let Some(inhibition) = inhibition else { return };
        log::info!("screensaver: uninhibit cookie={cookie}");
        if let Some(powerdevil) = inhibition.powerdevil {
            connection
                .call_method(
                    Some(POLICY_AGENT),
                    POLICY_AGENT_PATH,
                    Some(POLICY_AGENT),
                    "ReleaseInhibition",
                    &(powerdevil,),
                )
                .await
                .map_err(|err| log::warn!("screensaver: releasing PowerDevil's inhibition: {err}"))
                .ok();
        }
    }

    #[zbus(signal, name = "ActiveChanged")]
    async fn active_changed(
        emitter: &zbus::object_server::SignalEmitter<'_>,
        active: bool,
    ) -> zbus::Result<()>;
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
                    if going_to_sleep {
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_owner_going_away_releases_only_its_inhibitions() {
        let mut inhibitions = Inhibitions::default();
        for (cookie, owner) in [(1, ":1.5"), (2, ":1.7"), (3, ":1.5")] {
            inhibitions.active.insert(
                cookie,
                Inhibition {
                    owner: owner.to_string(),
                    powerdevil: None,
                },
            );
        }
        let mut released: Vec<u32> = inhibitions
            .release_owner(":1.5")
            .into_iter()
            .map(|(cookie, _)| cookie)
            .collect();
        released.sort();
        assert_eq!(released, [1, 3]);
        assert_eq!(inhibitions.active.keys().copied().collect::<Vec<_>>(), [2]);
    }
}
