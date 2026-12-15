//! Alt-Tab: a window switcher overlay (plans/0000-gpui-shell.md, Phase 2).
//!
//! zee doesn't grab Alt+Tab itself: the compositor binds it to
//! `zee msg switcher-next` (and Alt+Shift+Tab to `switcher-previous`). The
//! first command opens a layer-shell overlay on the focused output, listing
//! windows most recently focused first, with the previous window selected.
//! The overlay takes the keyboard: Tab / Shift+Tab / arrows move, Enter
//! commits, Esc cancels, and releasing the modifier that opened it (Alt, or
//! Super, Ctrl) commits. Pressing Alt+Tab again while open either reaches the
//! overlay as a key or the compositor as another `switcher-next`; both advance.
//!
//! Stable log lines (tests/ui/alt-tab.sh): `switcher opened: selected=… count=…`,
//! `switcher selected: title=…`, `switcher committed: title=…`,
//! `switcher cancelled`.

use gpui::{
    App, AppContext as _, Bounds, Entity, FocusHandle, Focusable, Global, KeyDownEvent,
    ModifiersChangedEvent, MouseButton, ScrollHandle, Subscription, Task,
    WindowBackgroundAppearance, WindowBounds, WindowHandle, WindowKind, WindowOptions,
    layer_shell::{Anchor, KeyboardInteractivity, Layer, LayerShellOptions},
    point, px, size,
};
use ui::prelude::*;
use zee_core::{Request, Snapshot, Window as ShellWindow, WindowId};

use crate::{commands, compositor::Compositor, popover::FitToContent};

const WIDTH_REMS: f32 = 28.;
/// Rows shown before the list scrolls.
const MAX_VISIBLE_ROWS: usize = 12;
/// Like a `ListItemSpacing::Sparse` row in a Zed picker.
const ROW_HEIGHT: f32 = 30.;

pub fn init(cx: &mut App) {
    commands::register("switcher-next", |cx| step(1, cx), cx);
    commands::register("switcher-previous", |cx| step(-1, cx), cx);
}

/// The open switcher, if any.
#[derive(Default)]
struct Current(Option<Entity<Switcher>>);

impl Global for Current {}

/// Opens the switcher (selecting the previous window, or the last one when
/// going backwards), or moves its selection if it's already open.
fn step(delta: isize, cx: &mut App) {
    if let Some(switcher) = cx.default_global::<Current>().0.clone() {
        switcher.update(cx, |switcher, cx| switcher.move_selection(delta, cx));
        return;
    }
    let windows = switchable(Compositor::global(cx).read(cx).snapshot());
    if windows.is_empty() {
        log::info!("switcher: no windows");
        return;
    }
    let selected = first_selection(windows.len(), delta);
    let switcher = cx.new(|cx| Switcher::new(windows, selected, cx));
    cx.set_global(Current(Some(switcher.clone())));
    if let Some(window) = switcher.read(cx).selected_window(cx) {
        log::info!(
            "switcher opened: selected={:?} count={}",
            window.title,
            switcher.read(cx).windows.len()
        );
    }
    let open = open_window(switcher.clone(), cx);
    cx.spawn(async move |cx| {
        if let Err(err) = open.await {
            log::error!("failed to open the switcher: {err:#}");
            cx.update(|cx| close(&switcher, cx));
        }
    })
    .detach();
}

/// Where a newly opened switcher's selection starts among `len` windows: the
/// previous window going forwards, the least recent going backwards.
fn first_selection(len: usize, delta: isize) -> usize {
    if delta > 0 { 1.min(len - 1) } else { len - 1 }
}

/// The windows to offer, most recently focused first: what a taskbar would
/// list. Minimized windows are included (focusing one restores it).
fn switchable(snapshot: &Snapshot) -> Vec<WindowId> {
    snapshot
        .windows_by_recency()
        .filter(|window| !window.skip_taskbar)
        .map(|window| window.id)
        .collect()
}

fn open_window(
    switcher: Entity<Switcher>,
    cx: &mut App,
) -> Task<anyhow::Result<WindowHandle<Switcher>>> {
    let rows = switcher.read(cx).windows.len().min(MAX_VISIBLE_ROWS);
    let guess = size(px(WIDTH_REMS * 16.), px(rows as f32 * ROW_HEIGHT + 8.));
    let options = WindowOptions {
        titlebar: None,
        // No display: the compositor puts it on the focused output.
        display_id: None,
        window_bounds: Some(WindowBounds::Windowed(Bounds {
            origin: point(px(0.), px(0.)),
            size: FitToContent::outer_size(guess),
        })),
        app_id: Some("zee".to_string()),
        window_background: WindowBackgroundAppearance::Transparent,
        kind: WindowKind::LayerShell(LayerShellOptions {
            namespace: "zee-switcher".to_string(),
            layer: Layer::Overlay,
            // No anchors: centered on the output.
            anchor: Anchor::empty(),
            exclusive_zone: None,
            keyboard_interactivity: KeyboardInteractivity::Exclusive,
            ..Default::default()
        }),
        ..Default::default()
    };
    cx.open_window(options, move |window, cx| {
        switcher.update(cx, |switcher, cx| {
            switcher.window = Some(window.window_handle());
            switcher.focus.focus(window, cx);
            switcher._activation =
                Some(cx.observe_window_activation(window, |this, window, cx| {
                    if window.is_window_active() {
                        this.activated = true;
                    } else if this.activated {
                        // Something else took the keyboard (a lock screen, say).
                        this.finish(None, cx);
                    }
                }));
        });
        switcher
    })
}

/// Forgets the switcher and closes its window.
fn close(switcher: &Entity<Switcher>, cx: &mut App) {
    let current = cx.default_global::<Current>();
    if current.0.as_ref() == Some(switcher) {
        current.0 = None;
    }
    if let Some(handle) = switcher.read(cx).window {
        handle
            .update(cx, |_, window, _| window.remove_window())
            .ok();
    }
}

pub struct Switcher {
    /// Most recently focused first, as of opening; closed windows drop out.
    windows: Vec<WindowId>,
    selected: usize,
    focus: FocusHandle,
    scroll: ScrollHandle,
    fit: FitToContent,
    window: Option<gpui::AnyWindowHandle>,
    /// Has had keyboard focus: losing it after this cancels.
    activated: bool,
    finished: bool,
    _activation: Option<Subscription>,
    _compositor: Subscription,
}

impl Switcher {
    fn new(windows: Vec<WindowId>, selected: usize, cx: &mut Context<Self>) -> Self {
        let compositor = cx.observe(
            &Compositor::global(cx),
            |this: &mut Self, compositor, cx| {
                let snapshot = compositor.read(cx).snapshot().clone();
                this.windows_changed(&snapshot, cx);
            },
        );
        let scroll = ScrollHandle::new();
        scroll.scroll_to_item(selected);
        Self {
            windows,
            selected,
            focus: cx.focus_handle(),
            scroll,
            fit: FitToContent::new(),
            window: None,
            activated: false,
            finished: false,
            _activation: None,
            _compositor: compositor,
        }
    }

    fn selected_window<'a>(&self, cx: &'a App) -> Option<&'a ShellWindow> {
        let id = self.windows.get(self.selected)?;
        Compositor::global(cx).read(cx).snapshot().windows.get(id)
    }

    fn move_selection(&mut self, delta: isize, cx: &mut Context<Self>) {
        if self.finished || self.windows.is_empty() {
            return;
        }
        let len = self.windows.len() as isize;
        self.selected = (self.selected as isize + delta).rem_euclid(len) as usize;
        self.scroll.scroll_to_item(self.selected);
        if let Some(window) = self.selected_window(cx) {
            log::info!("switcher selected: title={:?}", window.title);
        }
        cx.notify();
    }

    fn windows_changed(&mut self, snapshot: &Snapshot, cx: &mut Context<Self>) {
        let selected = self.windows.get(self.selected).copied();
        self.windows.retain(|id| {
            snapshot
                .windows
                .get(id)
                .is_some_and(|window| !window.skip_taskbar)
        });
        if self.windows.is_empty() {
            self.finish(None, cx);
            return;
        }
        self.selected = selected
            .and_then(|id| self.windows.iter().position(|other| *other == id))
            .unwrap_or_else(|| self.selected.min(self.windows.len() - 1));
        cx.notify();
    }

    /// Commits (focuses the selected window) or cancels, then closes.
    fn finish(&mut self, commit: Option<usize>, cx: &mut Context<Self>) {
        if self.finished {
            return;
        }
        self.finished = true;
        let compositor = Compositor::global(cx);
        match commit.and_then(|ix| self.windows.get(ix)) {
            Some(id) => {
                let title = compositor
                    .read(cx)
                    .snapshot()
                    .windows
                    .get(id)
                    .map(|window| window.title.clone())
                    .unwrap_or_default();
                log::info!("switcher committed: title={title:?}");
                compositor.read(cx).request(Request::FocusWindow(*id));
            }
            None => log::info!("switcher cancelled"),
        }
        let this = cx.entity();
        // Not while this entity is being updated: closing reads it.
        cx.defer(move |cx| close(&this, cx));
    }

    fn on_key_down(&mut self, event: &KeyDownEvent, _: &mut Window, cx: &mut Context<Self>) {
        let keystroke = &event.keystroke;
        match keystroke.key.as_str() {
            "tab" if keystroke.modifiers.shift => self.move_selection(-1, cx),
            "tab" | "down" | "right" => self.move_selection(1, cx),
            "up" | "left" => self.move_selection(-1, cx),
            "enter" | "space" => self.finish(Some(self.selected), cx),
            "escape" => self.finish(None, cx),
            _ => return,
        }
        cx.stop_propagation();
    }

    /// Releasing the modifier held since opening commits. If it was released
    /// before the overlay got the keyboard (a quick tap), the compositor's
    /// first report, sent with keyboard focus, already shows it up.
    fn on_modifiers_changed(
        &mut self,
        event: &ModifiersChangedEvent,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let held = event.modifiers.alt || event.modifiers.control || event.modifiers.platform;
        if !held {
            self.finish(Some(self.selected), cx);
        }
    }

    fn render_row(
        &self,
        ix: usize,
        window: &ShellWindow,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let title = if window.title.is_empty() {
            window.app_id.clone()
        } else {
            window.title.clone()
        };
        // Like an inset `ListItem`, but without its hover highlight: a
        // pointer resting under the overlay would look like a second selection.
        let selected = ix == self.selected;
        let icon = crate::app_icons::AppIcons::for_app_id(&window.app_id, cx);
        div().px_1().child(
            h_flex()
                .id(ix)
                .h(px(ROW_HEIGHT))
                .px_2()
                .rounded_sm()
                .when(selected, |row| row.bg(cx.theme().colors().element_selected))
                .on_click(cx.listener(move |this, _, _, cx| this.finish(Some(ix), cx)))
                .w_full()
                .min_w_0()
                .gap_2()
                .child(crate::app_icons::app_icon(icon, px(16.)))
                .child(
                    div().flex_1().min_w_0().overflow_hidden().child(
                        Label::new(title)
                            .color(if window.minimized {
                                Color::Muted
                            } else {
                                Color::Default
                            })
                            .truncate(),
                    ),
                )
                .when(window.minimized, |row| {
                    row.child(
                        Label::new("minimized")
                            .size(LabelSize::Small)
                            .color(Color::Disabled),
                    )
                })
                .when(!window.app_id.is_empty(), |row| {
                    row.child(
                        div().flex_none().max_w(rems(10.)).overflow_hidden().child(
                            Label::new(window.app_id.clone())
                                .size(LabelSize::Small)
                                .color(Color::Muted)
                                .truncate(),
                        ),
                    )
                }),
        )
    }
}

impl Focusable for Switcher {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl Render for Switcher {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let snapshot = Compositor::global(cx).read(cx).snapshot().clone();
        let rows: Vec<_> = self
            .windows
            .iter()
            .enumerate()
            .filter_map(|(ix, id)| snapshot.windows.get(id).map(|w| (ix, w)))
            .map(|(ix, w)| self.render_row(ix, w, cx).into_any_element())
            .collect();
        let max_height = px(MAX_VISIBLE_ROWS as f32 * ROW_HEIGHT + 8.);
        let content = v_flex()
            .key_context("Switcher")
            .track_focus(&self.focus)
            .on_key_down(cx.listener(Self::on_key_down))
            .on_modifiers_changed(cx.listener(Self::on_modifiers_changed))
            // Clicks outside the rows (but inside the overlay) do nothing.
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .w(rems(WIDTH_REMS))
            .elevation_3(cx)
            .overflow_hidden()
            .child(
                v_flex()
                    .id("switcher-rows")
                    .max_h(max_height)
                    .overflow_y_scroll()
                    .track_scroll(&self.scroll)
                    .py_1()
                    .children(rows),
            );
        self.fit.wrap(content, window)
    }
}

#[cfg(test)]
mod tests {
    use zee_core::Event;

    use super::*;

    fn window(id: u64, focused: bool, skip_taskbar: bool) -> ShellWindow {
        ShellWindow {
            id: WindowId(id),
            title: format!("w{id}"),
            app_id: String::new(),
            workspaces: Vec::new(),
            on_all_workspaces: false,
            focused,
            minimized: false,
            skip_taskbar,
        }
    }

    #[test]
    fn offers_taskbar_windows_most_recent_first() {
        let mut snapshot = Snapshot::default();
        for w in [
            window(1, true, false),
            window(2, true, true),
            window(3, true, false),
        ] {
            snapshot.apply(Event::WindowChanged(w));
        }
        assert_eq!(switchable(&snapshot), [WindowId(3), WindowId(1)]);
    }

    #[test]
    fn first_selection_is_the_previous_window_or_the_last() {
        assert_eq!(first_selection(1, 1), 0);
        assert_eq!(first_selection(3, 1), 1);
        assert_eq!(first_selection(1, -1), 0);
        assert_eq!(first_selection(3, -1), 2);
    }
}
