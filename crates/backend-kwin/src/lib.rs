//! [`CompositorBackend`] for KWin, over KDE's Wayland protocols:
//! `org_kde_plasma_window_management` (windows) and
//! `org_kde_plasma_virtual_desktop_management` (workspaces = virtual desktops),
//! which KWin offers to unsandboxed clients; and its D-Bus API for Night Light
//! (`night_light`).
//!
//! The backend owns its own Wayland connection, dispatched on a dedicated
//! thread. Changes are reported once per dispatch burst, not per protocol
//! event: KWin moves focus as "A inactive" then "B active", and sends
//! desktop (de)activation without a closing `done`, so per-event reports would
//! flicker through intermediate states or stall. Requests are sent from the
//! caller's thread: wayland-client proxies are thread-safe, and the connection
//! is flushed after each one.

mod night_light;

use std::{
    collections::{HashMap, HashSet},
    sync::{Arc, Mutex},
    thread,
};

use anyhow::{Context as _, Result, anyhow};
use wayland_client::{
    Connection, Dispatch, Proxy, QueueHandle,
    backend::ObjectId,
    globals::{GlobalListContents, registry_queue_init},
    protocol::wl_registry::WlRegistry,
};
use wayland_protocols_plasma::{
    plasma_virtual_desktop::client::{
        org_kde_plasma_virtual_desktop::{self, OrgKdePlasmaVirtualDesktop},
        org_kde_plasma_virtual_desktop_management::{self, OrgKdePlasmaVirtualDesktopManagement},
    },
    plasma_window_management::client::{
        org_kde_plasma_window::{self, OrgKdePlasmaWindow},
        org_kde_plasma_window_management::{
            self, OrgKdePlasmaWindowManagement, State as WindowState,
        },
    },
};
use zee_core::{CompositorBackend, Event, Request, Window, WindowId, Workspace, WorkspaceId};

/// Connects to the compositor in `WAYLAND_DISPLAY`. Fails if it isn't KWin
/// (no `org_kde_plasma_window_management`).
pub fn connect() -> Result<zee_core::Connection> {
    let conn = Connection::connect_to_env().context("connecting to the Wayland display")?;
    let (globals, mut queue) = registry_queue_init::<State>(&conn)?;
    let qh = queue.handle();
    // v13: window_with_uuid; v16: everything else we read. KWin 6.8 has v21.
    globals
        .bind::<OrgKdePlasmaWindowManagement, _, _>(&qh, 16..=18, ())
        .map_err(|err| anyhow!("no org_kde_plasma_window_management v16+ (not KWin?): {err}"))?;
    if let Err(err) = globals.bind::<OrgKdePlasmaVirtualDesktopManagement, _, _>(&qh, 1..=2, ()) {
        log::warn!("no org_kde_plasma_virtual_desktop_management: no workspaces ({err})");
    }

    let (sender, events) = async_channel::unbounded();
    if let Err(err) = night_light::watch(sender.clone()) {
        log::error!("KWin Night Light unavailable: {err:#}");
    }
    let shared = Arc::new(Shared {
        conn: conn.clone(),
        windows: Mutex::default(),
        desktops: Mutex::default(),
    });
    let mut state = State {
        events: sender,
        shared: shared.clone(),
        next_window: 0,
        windows: HashMap::new(),
        desktop_order: Vec::new(),
        desktops: HashMap::new(),
        dirty_windows: HashSet::new(),
        dirty_desktops: HashSet::new(),
    };
    thread::Builder::new()
        .name("zee-kwin".into())
        .spawn(move || {
            loop {
                if let Err(err) = queue.blocking_dispatch(&mut state) {
                    log::error!("KWin backend: Wayland connection failed: {err}");
                    break;
                }
                state.flush();
                if state.events.is_closed() {
                    break;
                }
            }
        })?;

    Ok(zee_core::Connection {
        backend: Box::new(KwinBackend { shared }),
        events,
    })
}

struct KwinBackend {
    shared: Arc<Shared>,
}

/// What both threads need: proxies to send requests on.
struct Shared {
    conn: Connection,
    windows: Mutex<HashMap<WindowId, OrgKdePlasmaWindow>>,
    desktops: Mutex<HashMap<WorkspaceId, OrgKdePlasmaVirtualDesktop>>,
}

impl CompositorBackend for KwinBackend {
    fn name(&self) -> &'static str {
        "kwin"
    }

    fn request(&self, request: Request) -> Result<()> {
        match &request {
            Request::FocusWindow(id) => {
                let windows = self
                    .shared
                    .windows
                    .lock()
                    .map_err(|_| anyhow!("poisoned"))?;
                let window = windows
                    .get(id)
                    .with_context(|| format!("no window {id:?}"))?;
                let active = u32::from(WindowState::Active);
                window.set_state(active, active);
            }
            Request::ActivateWorkspace(id) => {
                let desktops = self
                    .shared
                    .desktops
                    .lock()
                    .map_err(|_| anyhow!("poisoned"))?;
                desktops
                    .get(id)
                    .with_context(|| format!("no workspace {id}"))?
                    .request_activate();
            }
            Request::SetNightLight(on) => return night_light::set(*on),
        }
        self.shared.conn.flush().context("sending the request")?;
        Ok(())
    }
}

struct State {
    events: async_channel::Sender<Event>,
    shared: Arc<Shared>,
    next_window: u64,
    windows: HashMap<ObjectId, TrackedWindow>,
    /// Desktop ids in position order.
    desktop_order: Vec<WorkspaceId>,
    desktops: HashMap<WorkspaceId, TrackedDesktop>,
    /// Changed since the last burst; reported by `flush`.
    dirty_windows: HashSet<ObjectId>,
    dirty_desktops: HashSet<WorkspaceId>,
}

struct TrackedWindow {
    window: Window,
    /// KWin has sent `initial_state`: the window is complete enough to report.
    ready: bool,
    last_sent: Option<Window>,
}

struct TrackedDesktop {
    workspace: Workspace,
    /// KWin has sent the desktop's first `done`.
    ready: bool,
    last_sent: Option<Workspace>,
}

impl State {
    fn send(&self, event: Event) {
        // The receiver is gone only when the shell is shutting down.
        self.events.send_blocking(event).ok();
    }

    /// Reports everything that changed during the last dispatch burst:
    /// workspaces first, so windows never name an unknown workspace.
    fn flush(&mut self) {
        let desktops: Vec<_> = self.dirty_desktops.drain().collect();
        for id in &desktops {
            self.flush_desktop(id);
        }
        let windows: Vec<_> = self.dirty_windows.drain().collect();
        for id in &windows {
            self.flush_window(id);
        }
    }

    fn flush_window(&mut self, id: &ObjectId) {
        let Some(tracked) = self.windows.get_mut(id) else {
            return;
        };
        if tracked.ready && tracked.last_sent.as_ref() != Some(&tracked.window) {
            tracked.last_sent = Some(tracked.window.clone());
            let event = Event::WindowChanged(tracked.window.clone());
            self.send(event);
        }
    }

    fn flush_desktop(&mut self, id: &WorkspaceId) {
        let Some(tracked) = self.desktops.get_mut(id) else {
            return;
        };
        if tracked.ready && tracked.last_sent.as_ref() != Some(&tracked.workspace) {
            tracked.last_sent = Some(tracked.workspace.clone());
            let event = Event::WorkspaceChanged(tracked.workspace.clone());
            self.send(event);
        }
    }

    /// Positions follow `desktop_order`: re-number after an insert or removal.
    fn renumber_desktops(&mut self) {
        for (position, id) in self.desktop_order.iter().enumerate() {
            if let Some(tracked) = self.desktops.get_mut(id) {
                tracked.workspace.position = position as u32;
                self.dirty_desktops.insert(id.clone());
            }
        }
    }
}

impl Dispatch<WlRegistry, GlobalListContents> for State {
    fn event(
        _: &mut Self,
        _: &WlRegistry,
        _: <WlRegistry as Proxy>::Event,
        _: &GlobalListContents,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
}

impl Dispatch<OrgKdePlasmaWindowManagement, ()> for State {
    fn event(
        state: &mut Self,
        manager: &OrgKdePlasmaWindowManagement,
        event: org_kde_plasma_window_management::Event,
        _: &(),
        _: &Connection,
        qh: &QueueHandle<Self>,
    ) {
        // `window` (by internal id) is also sent; `window_with_uuid` supersedes it.
        if let org_kde_plasma_window_management::Event::WindowWithUuid { uuid, .. } = event {
            let proxy = manager.get_window_by_uuid(uuid, qh, ());
            let id = WindowId(state.next_window);
            state.next_window += 1;
            state.windows.insert(
                proxy.id(),
                TrackedWindow {
                    window: Window {
                        id,
                        title: String::new(),
                        app_id: String::new(),
                        workspaces: Vec::new(),
                        on_all_workspaces: false,
                        focused: false,
                        minimized: false,
                        skip_taskbar: false,
                    },
                    ready: false,
                    last_sent: None,
                },
            );
            if let Ok(mut windows) = state.shared.windows.lock() {
                windows.insert(id, proxy);
            }
        }
    }
}

impl Dispatch<OrgKdePlasmaWindow, ()> for State {
    fn event(
        state: &mut Self,
        proxy: &OrgKdePlasmaWindow,
        event: org_kde_plasma_window::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        use org_kde_plasma_window::Event as E;
        let key = proxy.id();
        let Some(tracked) = state.windows.get_mut(&key) else {
            return;
        };
        let window = &mut tracked.window;
        match event {
            E::TitleChanged { title } => window.title = title,
            E::AppIdChanged { app_id } => window.app_id = app_id,
            E::StateChanged { flags } => {
                let has = |state: WindowState| flags & u32::from(state) != 0;
                window.focused = has(WindowState::Active);
                window.minimized = has(WindowState::Minimized);
                window.on_all_workspaces = has(WindowState::OnAllDesktops);
                window.skip_taskbar = has(WindowState::Skiptaskbar);
            }
            E::VirtualDesktopEntered { id } => {
                let id = WorkspaceId(id.into());
                if !window.workspaces.contains(&id) {
                    window.workspaces.push(id);
                }
            }
            E::VirtualDesktopLeft { is } => window.workspaces.retain(|id| *id.0 != *is),
            E::InitialState => tracked.ready = true,
            E::Unmapped => {
                let id = window.id;
                let was_sent = tracked.last_sent.is_some();
                state.windows.remove(&key);
                state.dirty_windows.remove(&key);
                if let Ok(mut windows) = state.shared.windows.lock() {
                    windows.remove(&id);
                }
                proxy.destroy();
                if was_sent {
                    state.send(Event::WindowRemoved(id));
                }
                return;
            }
            _ => return,
        }
        state.dirty_windows.insert(key);
    }
}

impl Dispatch<OrgKdePlasmaVirtualDesktopManagement, ()> for State {
    fn event(
        state: &mut Self,
        manager: &OrgKdePlasmaVirtualDesktopManagement,
        event: org_kde_plasma_virtual_desktop_management::Event,
        _: &(),
        _: &Connection,
        qh: &QueueHandle<Self>,
    ) {
        use org_kde_plasma_virtual_desktop_management::Event as E;
        match event {
            E::DesktopCreated {
                desktop_id,
                position,
            } => {
                let id = WorkspaceId(desktop_id.as_str().into());
                let proxy = manager.get_virtual_desktop(desktop_id, qh, id.clone());
                let index = (position as usize).min(state.desktop_order.len());
                state.desktop_order.insert(index, id.clone());
                state.desktops.insert(
                    id.clone(),
                    TrackedDesktop {
                        workspace: Workspace {
                            id: id.clone(),
                            name: String::new(),
                            position,
                            active: false,
                            output: None,
                        },
                        ready: false,
                        last_sent: None,
                    },
                );
                if let Ok(mut desktops) = state.shared.desktops.lock() {
                    desktops.insert(id, proxy);
                }
                state.renumber_desktops();
            }
            E::DesktopRemoved { desktop_id } => {
                let id = WorkspaceId(desktop_id.into());
                state.desktop_order.retain(|other| *other != id);
                state.dirty_desktops.remove(&id);
                let was_sent = state
                    .desktops
                    .remove(&id)
                    .is_some_and(|tracked| tracked.last_sent.is_some());
                if let Ok(mut desktops) = state.shared.desktops.lock() {
                    desktops.remove(&id);
                }
                if was_sent {
                    state.send(Event::WorkspaceRemoved(id));
                }
                state.renumber_desktops();
            }
            _ => {}
        }
    }
}

impl Dispatch<OrgKdePlasmaVirtualDesktop, WorkspaceId> for State {
    fn event(
        state: &mut Self,
        _: &OrgKdePlasmaVirtualDesktop,
        event: org_kde_plasma_virtual_desktop::Event,
        id: &WorkspaceId,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        use org_kde_plasma_virtual_desktop::Event as E;
        let Some(tracked) = state.desktops.get_mut(id) else {
            return;
        };
        match event {
            E::Name { name } => tracked.workspace.name = name,
            E::Activated => tracked.workspace.active = true,
            E::Deactivated => tracked.workspace.active = false,
            E::Done => tracked.ready = true,
            _ => return,
        }
        state.dirty_desktops.insert(id.clone());
    }
}
