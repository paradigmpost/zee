//! Compositor-agnostic shell data model and the [`CompositorBackend`] trait.
//!
//! A backend (KWin, niri, …) runs on its own thread and reports what the
//! compositor tells it as [`Event`]s: whole objects, added or changed
//! ("upserts"), and removals. The shell folds them into a [`Snapshot`] and
//! sends [`Request`]s back. Nothing here knows about GPUI or Wayland.
//! See plans/0000-gpui-shell.md §3.3 and §4 (the niri-portability guardrail).

use std::{collections::BTreeMap, fmt, sync::Arc};

/// A window, as identified by the backend. Opaque and never reused within a session.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct WindowId(pub u64);

/// A workspace (KWin: virtual desktop), as identified by the backend.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct WorkspaceId(pub Arc<str>);

impl fmt::Display for WorkspaceId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Window {
    pub id: WindowId,
    pub title: String,
    pub app_id: String,
    /// The workspaces it's on. Ignored when `on_all_workspaces`.
    pub workspaces: Vec<WorkspaceId>,
    pub on_all_workspaces: bool,
    /// Has keyboard focus (KWin: "active").
    pub focused: bool,
    pub minimized: bool,
    /// Asked not to be listed in taskbars (panels, docks, …).
    pub skip_taskbar: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Workspace {
    pub id: WorkspaceId,
    pub name: String,
    /// Order among the workspaces of its output (or of all outputs), from 0.
    pub position: u32,
    pub active: bool,
    /// The output (connector name) it belongs to; `None` when workspaces span
    /// all outputs (KWin's virtual desktops).
    pub output: Option<String>,
}

/// Night Light: warmer colors to reduce blue light. Every backend provides it
/// (KWin: its own Night Light; elsewhere: zee sets gamma ramps itself).
#[derive(Clone, Debug, PartialEq)]
pub struct NightLight {
    /// The compositor can change colors at all (KWin: gamma ramps supported;
    /// wlroots-style: `wlr-gamma-control` offered).
    pub available: bool,
    /// Switched on. It may still be inactive, e.g. during the day on a schedule.
    pub on: bool,
    /// Tinting the screen right now.
    pub active: bool,
    /// Color temperature in kelvin: the screen's now, and the one it moves towards.
    pub temperature: u32,
    pub target_temperature: u32,
}

impl NightLight {
    /// Daylight: no tint.
    pub const NEUTRAL_TEMPERATURE: u32 = 6500;

    pub fn unavailable() -> Self {
        Self {
            available: false,
            on: false,
            active: false,
            temperature: Self::NEUTRAL_TEMPERATURE,
            target_temperature: Self::NEUTRAL_TEMPERATURE,
        }
    }
}

impl Default for NightLight {
    fn default() -> Self {
        Self::unavailable()
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Event {
    WindowChanged(Window),
    WindowRemoved(WindowId),
    WorkspaceChanged(Workspace),
    WorkspaceRemoved(WorkspaceId),
    NightLightChanged(NightLight),
}

#[derive(Clone, Debug, PartialEq)]
pub enum Request {
    FocusWindow(WindowId),
    ActivateWorkspace(WorkspaceId),
    SetNightLight(bool),
}

/// The compositor-specific half of the shell. Implementations are cheap
/// handles to a backend thread; requests return once sent, and their effect
/// arrives later as events.
pub trait CompositorBackend: Send + Sync {
    fn name(&self) -> &'static str;
    fn request(&self, request: Request) -> anyhow::Result<()>;
}

/// A connected backend and its event stream.
pub struct Connection {
    pub backend: Box<dyn CompositorBackend>,
    pub events: async_channel::Receiver<Event>,
}

/// What the compositor has told us so far.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Snapshot {
    pub windows: BTreeMap<WindowId, Window>,
    pub workspaces: BTreeMap<WorkspaceId, Workspace>,
    pub night_light: NightLight,
    /// Windows by how recently they had focus, most recent first. Built from
    /// focus changes seen since the backend connected (compositors report
    /// stacking order at best), so windows never focused since then trail in
    /// the order they appeared.
    pub focus_history: Vec<WindowId>,
}

impl Snapshot {
    pub fn apply(&mut self, event: Event) {
        match event {
            Event::WindowChanged(window) => {
                let id = window.id;
                let focused = window.focused;
                let is_new = self.windows.insert(id, window).is_none();
                if focused {
                    self.focus_history.retain(|other| *other != id);
                    self.focus_history.insert(0, id);
                } else if is_new {
                    self.focus_history.push(id);
                }
            }
            Event::WindowRemoved(id) => {
                self.windows.remove(&id);
                self.focus_history.retain(|other| *other != id);
            }
            Event::WorkspaceChanged(workspace) => {
                self.workspaces.insert(workspace.id.clone(), workspace);
            }
            Event::WorkspaceRemoved(id) => {
                self.workspaces.remove(&id);
            }
            Event::NightLightChanged(night_light) => self.night_light = night_light,
        }
    }

    /// Windows by how recently they had focus, most recent first.
    pub fn windows_by_recency(&self) -> impl Iterator<Item = &Window> {
        self.focus_history
            .iter()
            .filter_map(|id| self.windows.get(id))
    }

    pub fn focused_window(&self) -> Option<&Window> {
        self.windows.values().find(|window| window.focused)
    }

    /// The workspaces to show on `output`, in order: those that belong to it,
    /// plus those that span all outputs.
    pub fn workspaces_on(&self, output: Option<&str>) -> Vec<&Workspace> {
        let mut workspaces: Vec<_> = self
            .workspaces
            .values()
            .filter(|workspace| workspace.output.is_none() || workspace.output.as_deref() == output)
            .collect();
        workspaces.sort_by_key(|workspace| (workspace.position, workspace.id.clone()));
        workspaces
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn workspace(id: &str, position: u32, active: bool, output: Option<&str>) -> Workspace {
        Workspace {
            id: WorkspaceId(id.into()),
            name: id.to_uppercase(),
            position,
            active,
            output: output.map(Into::into),
        }
    }

    fn window(id: u64, title: &str, focused: bool) -> Window {
        Window {
            id: WindowId(id),
            title: title.into(),
            app_id: String::new(),
            workspaces: Vec::new(),
            on_all_workspaces: false,
            focused,
            minimized: false,
            skip_taskbar: false,
        }
    }

    #[test]
    fn upserts_replace_and_removals_remove() {
        let mut snapshot = Snapshot::default();
        snapshot.apply(Event::WindowChanged(window(1, "a", false)));
        snapshot.apply(Event::WindowChanged(window(1, "b", true)));
        assert_eq!(snapshot.windows.len(), 1);
        assert_eq!(
            snapshot.focused_window().map(|w| w.title.as_str()),
            Some("b")
        );
        snapshot.apply(Event::WindowRemoved(WindowId(1)));
        assert!(snapshot.windows.is_empty());
        assert_eq!(snapshot.focused_window(), None);
    }

    #[test]
    fn focus_history_is_most_recent_first() {
        let mut snapshot = Snapshot::default();
        let order = |s: &Snapshot| s.windows_by_recency().map(|w| w.id.0).collect::<Vec<_>>();
        snapshot.apply(Event::WindowChanged(window(1, "a", false)));
        snapshot.apply(Event::WindowChanged(window(2, "b", false)));
        assert_eq!(
            order(&snapshot),
            [1, 2],
            "never focused: in order of appearance"
        );
        snapshot.apply(Event::WindowChanged(window(2, "b", true)));
        assert_eq!(order(&snapshot), [2, 1]);
        snapshot.apply(Event::WindowChanged(window(2, "b", false)));
        snapshot.apply(Event::WindowChanged(window(1, "a", true)));
        assert_eq!(order(&snapshot), [1, 2]);
        snapshot.apply(Event::WindowChanged(window(3, "c", true)));
        assert_eq!(order(&snapshot), [3, 1, 2]);
        snapshot.apply(Event::WindowRemoved(WindowId(1)));
        assert_eq!(order(&snapshot), [3, 2]);
    }

    #[test]
    fn workspaces_on_an_output_are_ordered_and_include_global_ones() {
        let mut snapshot = Snapshot::default();
        for ws in [
            workspace("c", 2, false, None),
            workspace("a", 0, true, None),
            workspace("x", 0, false, Some("DP-2")),
            workspace("b", 1, false, Some("DP-1")),
        ] {
            snapshot.apply(Event::WorkspaceChanged(ws));
        }
        fn ids(snapshot: &Snapshot, output: Option<&str>) -> Vec<String> {
            snapshot
                .workspaces_on(output)
                .iter()
                .map(|ws| ws.id.to_string())
                .collect()
        }
        assert_eq!(ids(&snapshot, Some("DP-1")), ["a", "b", "c"]);
        assert_eq!(ids(&snapshot, Some("DP-2")), ["a", "x", "c"]);
        assert_eq!(ids(&snapshot, None), ["a", "c"]);
        snapshot.apply(Event::WorkspaceRemoved(WorkspaceId("a".into())));
        assert_eq!(ids(&snapshot, Some("DP-1")), ["b", "c"]);
    }
}
