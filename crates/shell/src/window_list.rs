//! The window list: a panel dropdown of open windows, most recently focused
//! first. Its button shows the focused window's title; choosing an entry
//! focuses that window (the compositor switches workspace and unminimizes as
//! needed).

use std::{cell::RefCell, rc::Rc};

use gpui::{
    App, AppContext as _, Context, DismissEvent, DisplayId, Entity, EventEmitter, FocusHandle,
    Focusable, IntoElement, Render, SharedString, Subscription, Window, px,
};
use ui::{ContextMenu, prelude::*};
use zee_core::{Request, Snapshot, WindowId};

use crate::{
    compositor::Compositor,
    popover::{self, PopoverContent},
};

/// The popover's id: element ids, logs (`popover opened: item=window-list`)
/// and tests use it.
pub const ID: &str = "window-list";

/// Widest a title gets, in the button and in the list, before truncating.
const MAX_TITLE_WIDTH: f32 = 420.;
/// The list's width at least; see `Render for WindowList`.
const MIN_WIDTH: f32 = 340.;

/// One row of the list.
#[derive(Clone, Debug, PartialEq)]
struct Entry {
    id: WindowId,
    title: SharedString,
    app_id: SharedString,
    focused: bool,
    minimized: bool,
    /// The workspace it's on, when that isn't an active one.
    elsewhere: Option<SharedString>,
}

/// The windows to list, most recently focused first. Windows that ask to be
/// left out of taskbars are; minimized ones stay (shown dimmed).
///
/// The checked one is the window the button shows: the focused one or, when
/// the compositor reports none (niri, while the list's popover holds the
/// keyboard), the most recently focused one.
fn entries(snapshot: &Snapshot) -> Vec<Entry> {
    let checked = snapshot
        .focused_window()
        .or_else(|| snapshot.windows_by_recency().next())
        .filter(|window| !window.skip_taskbar)
        .map(|window| window.id);
    snapshot
        .windows_by_recency()
        .filter(|window| !window.skip_taskbar)
        .map(|window| {
            let visible_here = window.on_all_workspaces
                || window.workspaces.is_empty()
                || window
                    .workspaces
                    .iter()
                    .any(|id| snapshot.workspaces.get(id).is_some_and(|ws| ws.active));
            let elsewhere = (!visible_here)
                .then(|| window.workspaces.first())
                .flatten()
                .and_then(|id| snapshot.workspaces.get(id))
                .map(|ws| {
                    if ws.name.is_empty() {
                        format!("Workspace {}", ws.position + 1).into()
                    } else {
                        ws.name.clone().into()
                    }
                });
            let title = if !window.title.is_empty() {
                window.title.clone()
            } else if !window.app_id.is_empty() {
                window.app_id.clone()
            } else {
                "Untitled".to_string()
            };
            Entry {
                id: window.id,
                title: title.into(),
                app_id: window.app_id.clone().into(),
                focused: Some(window.id) == checked,
                minimized: window.minimized,
                elsewhere,
            }
        })
        .collect()
}

/// The panel button: the focused window's title and a chevron.
///
/// While one of the panel's popovers is open, the panel holds the keyboard
/// and the compositor reports no focused window (niri); the button keeps
/// showing the window that had focus, the most recently focused one.
pub fn button(open: bool, popover_open: bool, cx: &App) -> impl IntoElement + use<> {
    let snapshot = Compositor::global(cx).read(cx).snapshot();
    let focused_title = snapshot
        .focused_window()
        .or_else(|| {
            popover_open
                .then(|| snapshot.windows_by_recency().next())
                .flatten()
        })
        .filter(|window| !window.skip_taskbar)
        .map(|window| window.title.clone())
        .filter(|title| !title.is_empty());
    let label = focused_title.unwrap_or_else(|| "Windows".to_string());
    div().max_w(px(MAX_TITLE_WIDTH)).child(
        Button::new("window-list-button", label)
            .label_size(LabelSize::Small)
            .color(Color::Muted)
            .truncate(true)
            .end_icon(
                Icon::new(IconName::ChevronDown)
                    .size(IconSize::XSmall)
                    .color(Color::Muted),
            )
            .toggle_state(open),
    )
}

/// The list's popover content: a `ContextMenu` (keyboard navigation, Zed's
/// look) rebuilt whenever the compositor's state changes while it's open.
pub struct WindowList {
    menu: Entity<ContextMenu>,
    _subscriptions: [Subscription; 2],
}

impl WindowList {
    pub fn popover(display: DisplayId, window: &mut Window, cx: &mut App) -> PopoverContent {
        let max_height = popover::max_height(display, cx);
        // What was last logged: rebuilds that change nothing visible stay quiet.
        let logged: Rc<RefCell<Option<Vec<Entry>>>> = Rc::default();
        let menu = ContextMenu::build_persistent(window, cx, move |menu, _, cx| {
            let entries = entries(Compositor::global(cx).read(cx).snapshot());
            if logged.borrow().as_ref() != Some(&entries) {
                // Stable format: tests/ui/window-list.sh matches on it.
                let titles: Vec<_> = entries.iter().map(|entry| &entry.title).collect();
                log::info!("window list: entries={titles:?}");
                *logged.borrow_mut() = Some(entries.clone());
            }
            build_menu(menu, max_height, entries)
        });
        let list = cx.new(|cx| WindowList {
            _subscriptions: [
                cx.observe_in(
                    &Compositor::global(cx),
                    window,
                    |this: &mut Self, _, window, cx| {
                        this.menu.update(cx, |menu, cx| menu.rebuild(window, cx));
                    },
                ),
                cx.subscribe(&menu, |_, _, _: &DismissEvent, cx| cx.emit(DismissEvent)),
            ],
            menu,
        });
        PopoverContent::new(list, cx)
    }
}

fn build_menu(menu: ContextMenu, max_height: Pixels, entries: Vec<Entry>) -> ContextMenu {
    let menu = menu.max_height(max_height).keep_open_on_confirm(false);
    if entries.is_empty() {
        return menu.label("No windows");
    }
    entries.into_iter().fold(menu, |menu, entry| {
        let (id, title) = (entry.id, entry.title.clone());
        menu.custom_entry(
            move |_, cx| render_entry(&entry, cx),
            move |_, cx| {
                // Stable format: tests/ui/window-list.sh matches on it.
                log::info!("window list: chose title={:?}", title.as_ref());
                Compositor::global(cx)
                    .read(cx)
                    .request(Request::FocusWindow(id));
            },
        )
    })
}

fn render_entry(entry: &Entry, cx: &mut App) -> AnyElement {
    let icon = crate::app_icons::AppIcons::for_app_id(&entry.app_id, cx);
    let notes: Vec<&str> = entry
        .elsewhere
        .as_deref()
        .into_iter()
        .chain(entry.minimized.then_some("Minimized"))
        .collect();
    h_flex()
        .w_full()
        .gap_4()
        .justify_between()
        .child(
            h_flex()
                .gap_1p5()
                .min_w_0()
                // The focused window is checked, as toggled menu entries are.
                .child(
                    div()
                        .flex_none()
                        .size(IconSize::Small.rems())
                        .when(entry.focused, |this| {
                            this.child(
                                Icon::new(IconName::Check)
                                    .size(IconSize::Small)
                                    .color(Color::Accent),
                            )
                        }),
                )
                .child(crate::app_icons::app_icon(icon, px(16.)))
                .child(
                    div().max_w(px(MAX_TITLE_WIDTH)).overflow_hidden().child(
                        Label::new(entry.title.clone())
                            .truncate()
                            .when(entry.minimized, |this| this.color(Color::Hidden)),
                    ),
                )
                .when(
                    !entry.app_id.is_empty() && entry.app_id != entry.title,
                    |this| {
                        this.child(
                            Label::new(entry.app_id.clone())
                                .size(LabelSize::Small)
                                .color(Color::Muted)
                                .truncate(),
                        )
                    },
                ),
        )
        .when(!notes.is_empty(), |this| {
            this.child(
                Label::new(notes.join(" · "))
                    .size(LabelSize::Small)
                    .color(Color::Muted),
            )
        })
        .into_any_element()
}

impl EventEmitter<DismissEvent> for WindowList {}

impl Focusable for WindowList {
    fn focus_handle(&self, cx: &App) -> FocusHandle {
        self.menu.focus_handle(cx)
    }
}

impl Render for WindowList {
    fn render(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        // Popovers fit their content's height but can't grow wider than they
        // open (plans/0000 §3.6), so give rows room for an app id and a
        // workspace note; long titles truncate.
        div().min_w(px(MIN_WIDTH)).child(self.menu.clone())
    }
}

#[cfg(test)]
mod tests {
    use zee_core::{Event, Window as CoreWindow, Workspace, WorkspaceId};

    use super::*;

    fn workspace(id: &str, position: u32, active: bool) -> Event {
        Event::WorkspaceChanged(Workspace {
            id: WorkspaceId(id.into()),
            name: if id == "b" {
                String::new()
            } else {
                id.to_uppercase()
            },
            position,
            active,
            output: None,
        })
    }

    fn window(id: u64, title: &str, workspace: &str) -> CoreWindow {
        CoreWindow {
            id: WindowId(id),
            title: title.into(),
            app_id: "app".into(),
            workspaces: vec![WorkspaceId(workspace.into())],
            on_all_workspaces: false,
            focused: false,
            minimized: false,
            skip_taskbar: false,
        }
    }

    #[test]
    fn lists_windows_by_recency_with_notes() {
        let mut snapshot = Snapshot::default();
        snapshot.apply(workspace("a", 0, true));
        snapshot.apply(workspace("b", 1, false));
        snapshot.apply(Event::WindowChanged(window(1, "One", "a")));
        snapshot.apply(Event::WindowChanged(CoreWindow {
            focused: true,
            ..window(2, "Two", "b")
        }));
        snapshot.apply(Event::WindowChanged(CoreWindow {
            skip_taskbar: true,
            ..window(3, "Hidden", "a")
        }));
        snapshot.apply(Event::WindowChanged(CoreWindow {
            minimized: true,
            on_all_workspaces: true,
            ..window(4, "", "b")
        }));

        let entries = entries(&snapshot);
        let summary: Vec<_> = entries
            .iter()
            .map(|e| {
                (
                    e.title.as_ref(),
                    e.focused,
                    e.minimized,
                    e.elsewhere.as_deref(),
                )
            })
            .collect();
        assert_eq!(
            summary,
            [
                ("Two", true, false, Some("Workspace 2")),
                ("One", false, false, None),
                ("app", false, true, None),
            ]
        );
    }

    #[test]
    fn checks_the_most_recent_window_when_none_is_focused() {
        let mut snapshot = Snapshot::default();
        snapshot.apply(workspace("a", 0, true));
        snapshot.apply(Event::WindowChanged(window(1, "One", "a")));
        snapshot.apply(Event::WindowChanged(CoreWindow {
            focused: true,
            ..window(2, "Two", "a")
        }));
        // The list's popover takes the keyboard: niri reports no focus.
        snapshot.apply(Event::WindowChanged(window(2, "Two", "a")));

        let checked: Vec<_> = entries(&snapshot)
            .iter()
            .map(|e| (e.title.to_string(), e.focused))
            .collect();
        assert_eq!(checked, [("Two".into(), true), ("One".into(), false)]);
    }
}
