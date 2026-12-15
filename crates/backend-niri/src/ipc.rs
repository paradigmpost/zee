//! Windows and workspaces from niri's IPC (`$NIRI_SOCKET`): an event stream
//! on one connection, and one short connection per action.
//!
//! The stream starts with the full state, then reports changes. `niri_ipc`'s
//! `EventStreamState` keeps the state; after each event the backend reports
//! whatever changed in zee's model, as whole-object upserts and removals
//! (zee_core::Event).

use std::{
    collections::HashMap,
    io::{BufRead as _, BufReader, Write as _},
    os::unix::net::UnixStream,
    path::PathBuf,
};

use anyhow::{Context as _, Result, bail};
use async_channel::Sender;
use niri_ipc::{
    Action, Reply, Request, Response, WorkspaceReferenceArg,
    state::{EventStreamState, EventStreamStatePart as _},
};
use zee_core::{Event, Window, WindowId, Workspace, WorkspaceId};

fn socket_path() -> Result<PathBuf> {
    std::env::var_os("NIRI_SOCKET")
        .map(PathBuf::from)
        .context("NIRI_SOCKET is unset")
}

/// Sends `request` on a fresh connection and returns the reply, plus the
/// connection's reader (an event stream continues on it).
fn request(request: &Request) -> Result<(Response, BufReader<UnixStream>)> {
    let mut stream = UnixStream::connect(socket_path()?).context("connecting to niri")?;
    let mut line = serde_json::to_string(request)?;
    line.push('\n');
    stream.write_all(line.as_bytes())?;
    let mut reader = BufReader::new(stream);
    let mut reply = String::new();
    reader.read_line(&mut reply)?;
    match serde_json::from_str::<Reply>(&reply).context("reading niri's reply")? {
        Ok(response) => Ok((response, reader)),
        Err(message) => bail!("niri: {message}"),
    }
}

/// Runs a niri action, off the calling thread (it's a socket round trip).
pub fn action(action: Action) {
    std::thread::spawn(move || {
        if let Err(err) = request(&Request::Action(action)) {
            log::error!("niri action failed: {err:#}");
        }
    });
}

pub fn focus_window(id: WindowId) {
    action(Action::FocusWindow { id: id.0 });
}

pub fn focus_workspace(id: &WorkspaceId) -> Result<()> {
    let id: u64 = id.0.parse().context("not a niri workspace id")?;
    action(Action::FocusWorkspace {
        reference: WorkspaceReferenceArg::Id(id),
    });
    Ok(())
}

/// Starts the event-stream thread.
pub fn start(sender: Sender<Event>) -> Result<()> {
    let (response, reader) = request(&Request::EventStream)?;
    if !matches!(response, Response::Handled) {
        bail!("unexpected reply to EventStream: {response:?}");
    }
    std::thread::Builder::new()
        .name("zee-niri".into())
        .spawn(move || {
            let mut stream = Stream::default();
            for line in reader.lines() {
                let line = match line {
                    Ok(line) => line,
                    Err(err) => {
                        log::error!("niri event stream: {err}");
                        break;
                    }
                };
                // Newer niri may send events this niri_ipc doesn't know.
                let event = match serde_json::from_str::<niri_ipc::Event>(&line) {
                    Ok(event) => event,
                    Err(err) => {
                        log::debug!("skipping niri event ({err}): {line}");
                        continue;
                    }
                };
                stream.state.apply(event);
                for event in stream.changes() {
                    if sender.send_blocking(event).is_err() {
                        return;
                    }
                }
            }
            log::warn!("niri event stream ended");
        })?;
    Ok(())
}

#[derive(Default)]
struct Stream {
    state: EventStreamState,
    sent_windows: HashMap<WindowId, Window>,
    sent_workspaces: HashMap<WorkspaceId, Workspace>,
}

impl Stream {
    /// What changed in zee's model since the last call.
    fn changes(&mut self) -> Vec<Event> {
        let mut events = Vec::new();

        let workspaces: HashMap<_, _> = self
            .state
            .workspaces
            .workspaces
            .values()
            .map(|ws| {
                let workspace = workspace(ws);
                (workspace.id.clone(), workspace)
            })
            .collect();
        self.sent_workspaces.retain(|id, _| {
            let keep = workspaces.contains_key(id);
            if !keep {
                events.push(Event::WorkspaceRemoved(id.clone()));
            }
            keep
        });
        for (id, workspace) in workspaces {
            if self.sent_workspaces.get(&id) != Some(&workspace) {
                self.sent_workspaces.insert(id, workspace.clone());
                events.push(Event::WorkspaceChanged(workspace));
            }
        }

        let windows = &self.state.windows.windows;
        self.sent_windows.retain(|id, _| {
            let keep = windows.contains_key(&id.0);
            if !keep {
                events.push(Event::WindowRemoved(*id));
            }
            keep
        });
        // New windows in focus order (the focused one, then most recently
        // focused first), so zee's focus history starts out right.
        let mut changed: Vec<_> = windows
            .values()
            .map(|w| (window(w), w.focus_timestamp))
            .filter(|(window, _)| self.sent_windows.get(&window.id) != Some(window))
            .collect();
        changed.sort_by_key(|(window, timestamp)| {
            (
                !window.focused,
                std::cmp::Reverse(timestamp.map(|t| (t.secs, t.nanos))),
            )
        });
        for (window, _) in changed {
            self.sent_windows.insert(window.id, window.clone());
            events.push(Event::WindowChanged(window));
        }
        events
    }
}

fn workspace(ws: &niri_ipc::Workspace) -> Workspace {
    Workspace {
        id: WorkspaceId(ws.id.to_string().into()),
        name: ws.name.clone().unwrap_or_default(),
        // niri's idx counts from 1 on each output.
        position: u32::from(ws.idx).saturating_sub(1),
        active: ws.is_active,
        output: ws.output.clone(),
    }
}

fn window(w: &niri_ipc::Window) -> Window {
    Window {
        id: WindowId(w.id),
        title: w.title.clone().unwrap_or_default(),
        app_id: w.app_id.clone().unwrap_or_default(),
        workspaces: w
            .workspace_id
            .map(|id| WorkspaceId(id.to_string().into()))
            .into_iter()
            .collect(),
        // niri has neither sticky nor minimized windows, nor a taskbar hint.
        on_all_workspaces: false,
        focused: w.is_focused,
        minimized: false,
        skip_taskbar: false,
    }
}
