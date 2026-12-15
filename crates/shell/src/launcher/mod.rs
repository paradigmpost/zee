//! The app launcher: a Zed command-palette-style overlay that finds desktop
//! entries by fuzzy search and launches them (plans/0000-gpui-shell.md, Phase 2).
//!
//! `zee msg launcher` toggles it; the compositor binds a key to that, zee
//! doesn't grab keys (§4). It opens on the output the compositor picks (the
//! focused one) as an overlay layer surface covering the output, with
//! exclusive keyboard; a click outside the palette closes it.
//!
//! Log lines (stable; tests/ui/launcher.sh relies on them):
//! `launcher opened: display= x= y= w=` (the palette, in output coordinates),
//! `launcher closed`, `launcher entries: count=N`,
//! `launcher matches: query="…" top=[id,…]`,
//! `launched: id=<desktop file id> exec=<argv>`, `launch failed: id=… error=…`.

pub mod desktop_entry;
mod exec;
mod rank;

use std::{cell::Cell, rc::Rc, sync::Arc};

use gpui::{
    App, Bounds, Entity, FocusHandle, Focusable, Global, KeyBinding, ListSizingBehavior,
    MouseButton, Pixels, ScrollStrategy, Subscription, Task, UniformListScrollHandle,
    WindowBackgroundAppearance, WindowBounds, WindowHandle, WindowKind, WindowOptions, canvas,
    layer_shell::{Anchor, KeyboardInteractivity, Layer, LayerShellOptions},
    point, size, uniform_list,
};
use ui::{Divider, HighlightedLabel, ListItem, ListItemSpacing, prelude::*};

use crate::{
    commands,
    text_input::{self, TextInput},
};

use desktop_entry::DesktopEntry;
use rank::{Match, Ranker, Usage};

const KEY_CONTEXT: &str = "Launcher";
/// How many of the best matches `launcher matches:` lists.
const LOGGED_MATCHES: usize = 5;

/// Registers the `launcher` command and the launcher's keys.
pub fn init(cx: &mut App) {
    cx.set_global(Launcher {
        window: WindowState::Closed,
        entries: Arc::default(),
        usage: Usage::default(),
        generation: 0,
    });
    let context = Some(KEY_CONTEXT);
    cx.bind_keys([
        KeyBinding::new("escape", menu::Cancel, context),
        KeyBinding::new("enter", menu::Confirm, context),
        KeyBinding::new("up", menu::SelectPrevious, context),
        KeyBinding::new("down", menu::SelectNext, context),
        KeyBinding::new("ctrl-p", menu::SelectPrevious, context),
        KeyBinding::new("ctrl-n", menu::SelectNext, context),
        KeyBinding::new("pageup", menu::SelectFirst, context),
        KeyBinding::new("pagedown", menu::SelectLast, context),
    ]);
    commands::register("launcher", toggle, cx);
    // Warm up, so the first open has entries to show right away.
    rescan(cx);
}

struct Launcher {
    window: WindowState,
    /// The last scan; rescanned on every open, so new apps show up.
    entries: Arc<Vec<DesktopEntry>>,
    usage: Usage,
    /// Tells a window's close notification apart from a later window's.
    generation: u64,
}

impl Global for Launcher {}

enum WindowState {
    Closed,
    /// Opening a window is asynchronous; dropping the task cancels it.
    Opening(#[allow(dead_code)] Task<()>),
    Open(WindowHandle<LauncherView>),
}

/// Opens the launcher, or closes it if it's open.
pub fn toggle(cx: &mut App) {
    let launcher = cx.global_mut::<Launcher>();
    match std::mem::replace(&mut launcher.window, WindowState::Closed) {
        WindowState::Open(handle) => {
            handle
                .update(cx, |_, window, _| window.remove_window())
                .ok();
        }
        // Cancelled by the drop; it never opened, so there's nothing to log.
        WindowState::Opening(_) => {}
        WindowState::Closed => open(cx),
    }
}

fn open(cx: &mut App) {
    let launcher = cx.global_mut::<Launcher>();
    launcher.generation += 1;
    let generation = launcher.generation;
    let entries = launcher.entries.clone();

    let options = WindowOptions {
        titlebar: None,
        // No output: the compositor puts it on the focused one.
        display_id: None,
        // 0×0 with all four anchors: the compositor sizes it to the output.
        window_bounds: Some(WindowBounds::Windowed(Bounds {
            origin: point(px(0.), px(0.)),
            size: size(px(0.), px(0.)),
        })),
        app_id: Some("zee".to_string()),
        window_background: WindowBackgroundAppearance::Transparent,
        kind: WindowKind::LayerShell(LayerShellOptions {
            namespace: "zee-launcher".to_string(),
            layer: Layer::Overlay,
            anchor: Anchor::TOP | Anchor::BOTTOM | Anchor::LEFT | Anchor::RIGHT,
            // Cover panels too, so a click anywhere outside the palette closes it.
            exclusive_zone: Some(px(-1.)),
            keyboard_interactivity: KeyboardInteractivity::Exclusive,
            ..Default::default()
        }),
        ..Default::default()
    };
    let opening = cx.open_window(options, move |window, cx| {
        cx.new(|cx| LauncherView::new(entries, generation, window, cx))
    });
    let task = cx.spawn(async move |cx| {
        let result = opening.await;
        cx.update(|cx| {
            let launcher = cx.global_mut::<Launcher>();
            if launcher.generation != generation {
                return;
            }
            match result {
                Ok(handle) => {
                    launcher.window = WindowState::Open(handle);
                    // A scan may have finished while the window was opening.
                    let entries = launcher.entries.clone();
                    handle
                        .update(cx, |view, _, cx| view.set_entries(entries, cx))
                        .ok();
                }
                Err(err) => {
                    log::error!("failed to open the launcher: {err:#}");
                    launcher.window = WindowState::Closed;
                }
            }
        });
    });
    cx.global_mut::<Launcher>().window = WindowState::Opening(task);

    // The window shows the last scan until this one is done.
    rescan(cx);
}

/// Scans the desktop entries in the background and hands them to the open
/// launcher, if any.
fn rescan(cx: &mut App) {
    cx.spawn(async move |cx| {
        let entries = cx
            .background_spawn(async {
                let mut entries = desktop_entry::scan(
                    &desktop_entry::data_dirs(),
                    &desktop_entry::Environment::from_env(),
                );
                crate::app_icons::resolve(&mut entries);
                entries
            })
            .await;
        log::info!(
            "launcher entries: count={} with_icons={}",
            entries.len(),
            entries
                .iter()
                .filter(|entry| entry.icon_path.is_some())
                .count()
        );
        let entries = Arc::new(entries);
        cx.update(|cx| {
            crate::app_icons::AppIcons::update(&entries, cx);
            let launcher = cx.global_mut::<Launcher>();
            launcher.entries = entries.clone();
            if let WindowState::Open(handle) = &launcher.window {
                let handle = *handle;
                handle
                    .update(cx, |view, _, cx| view.set_entries(entries, cx))
                    .ok();
            }
        });
    })
    .detach();
}

/// The launcher window's root view.
pub struct LauncherView {
    input: Entity<TextInput>,
    entries: Arc<Vec<DesktopEntry>>,
    ranker: Ranker,
    matches: Vec<Match>,
    selected: usize,
    scroll: UniformListScrollHandle,
    /// Whether `launcher opened` has been logged (once the palette is laid out).
    logged_open: Rc<Cell<bool>>,
    /// Has the window had keyboard focus? Losing it after that closes the launcher.
    was_active: bool,
    _subscriptions: Vec<Subscription>,
}

impl LauncherView {
    fn new(
        entries: Arc<Vec<DesktopEntry>>,
        generation: u64,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let input = cx.new(|cx| TextInput::new("Search applications…", cx));
        input.focus_handle(cx).focus(window, cx);
        let subscriptions = vec![
            cx.subscribe_in(&input, window, |this, _, _: &text_input::Changed, _, cx| {
                this.update_matches(cx);
            }),
            cx.observe_window_activation(window, |this, window, _| {
                if window.is_window_active() {
                    this.was_active = true;
                } else if this.was_active {
                    // Focus went elsewhere (another output, say): get out of the way.
                    window.remove_window();
                }
            }),
            cx.on_release(move |_, cx| {
                let launcher = cx.global_mut::<Launcher>();
                if launcher.generation == generation {
                    launcher.window = WindowState::Closed;
                }
                log::info!("launcher closed");
            }),
        ];
        let mut this = Self {
            input,
            entries,
            ranker: Ranker::default(),
            matches: Vec::new(),
            selected: 0,
            scroll: UniformListScrollHandle::new(),
            logged_open: Rc::default(),
            was_active: false,
            _subscriptions: subscriptions,
        };
        this.update_matches(cx);
        this
    }

    fn set_entries(&mut self, entries: Arc<Vec<DesktopEntry>>, cx: &mut Context<Self>) {
        if Arc::ptr_eq(&self.entries, &entries) {
            return;
        }
        self.entries = entries;
        self.update_matches(cx);
    }

    fn update_matches(&mut self, cx: &mut Context<Self>) {
        let query = self.input.read(cx).text().to_string();
        let usage = cx.global::<Launcher>().usage.clone();
        self.matches = self.ranker.rank(&self.entries, &query, &usage);
        self.select(0, cx);
        let top: Vec<&str> = self
            .matches
            .iter()
            .take(LOGGED_MATCHES)
            .map(|m| self.entries[m.index].id.as_str())
            .collect();
        log::info!(
            "launcher matches: query={query:?} count={} top=[{}]",
            self.matches.len(),
            top.join(",")
        );
    }

    fn select(&mut self, index: usize, cx: &mut Context<Self>) {
        self.selected = index;
        if !self.matches.is_empty() {
            self.scroll.scroll_to_item(index, ScrollStrategy::Nearest);
        }
        cx.notify();
    }

    fn select_next(&mut self, _: &menu::SelectNext, _: &mut Window, cx: &mut Context<Self>) {
        if !self.matches.is_empty() {
            self.select((self.selected + 1) % self.matches.len(), cx);
        }
    }

    fn select_previous(
        &mut self,
        _: &menu::SelectPrevious,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.matches.is_empty() {
            let count = self.matches.len();
            self.select((self.selected + count - 1) % count, cx);
        }
    }

    fn select_first(&mut self, _: &menu::SelectFirst, _: &mut Window, cx: &mut Context<Self>) {
        self.select(0, cx);
    }

    fn select_last(&mut self, _: &menu::SelectLast, _: &mut Window, cx: &mut Context<Self>) {
        self.select(self.matches.len().saturating_sub(1), cx);
    }

    fn confirm(&mut self, _: &menu::Confirm, window: &mut Window, cx: &mut Context<Self>) {
        self.launch(self.selected, window, cx);
    }

    fn cancel(&mut self, _: &menu::Cancel, window: &mut Window, _: &mut Context<Self>) {
        window.remove_window();
    }

    /// Launches the `index`th match and closes the launcher.
    fn launch(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(entry) = self
            .matches
            .get(index)
            .map(|m| self.entries[m.index].clone())
        else {
            return;
        };
        let result = exec::launch_command(&entry).and_then(|argv| {
            let app_id = entry.id.strip_suffix(".desktop").unwrap_or(&entry.id);
            exec::spawn(&argv, entry.path.as_deref(), app_id)?;
            Ok(argv)
        });
        match result {
            Ok(argv) => {
                log::info!("launched: id={} exec={}", entry.id, argv.join(" "));
                cx.global_mut::<Launcher>().usage.record(&entry.id);
            }
            Err(err) => log::error!("launch failed: id={} error={err:#}", entry.id),
        }
        window.remove_window();
    }

    fn render_match(&self, index: usize, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let m = &self.matches[index];
        let entry = &self.entries[m.index];
        let detail = entry.generic_name.clone().or_else(|| entry.comment.clone());
        ListItem::new(index)
            .inset(true)
            .spacing(ListItemSpacing::Sparse)
            .toggle_state(index == self.selected)
            .start_slot(crate::app_icons::app_icon(entry.icon_path.clone(), px(20.)))
            .on_click(cx.listener(move |this, _, window, cx| this.launch(index, window, cx)))
            .child(
                h_flex()
                    .w_full()
                    .py_px()
                    .gap_2()
                    .justify_between()
                    .child(
                        HighlightedLabel::new(entry.name.clone(), m.positions.clone()).truncate(),
                    )
                    .children(detail.map(|detail| {
                        div().flex_shrink(1.).min_w_0().overflow_hidden().child(
                            Label::new(detail)
                                .size(LabelSize::Small)
                                .color(Color::Muted)
                                .truncate(),
                        )
                    })),
            )
    }
}

/// Logs where the palette is, once: `launcher opened: display= x= y= w=`, in
/// the output's logical coordinates (the window covers the output).
fn log_opened(logged: &Cell<bool>, palette: Bounds<Pixels>, window: &Window, cx: &App) {
    // The first layouts can come before the compositor has sized the surface
    // and told us its output.
    if logged.get() || palette.size.width <= px(0.) {
        return;
    }
    let Some(display) = window.display(cx) else {
        return;
    };
    logged.set(true);
    let display = u64::from(display.id());
    log::info!(
        "launcher opened: display={display} x={} y={} w={}",
        f32::from(palette.origin.x).round(),
        f32::from(palette.origin.y).round(),
        f32::from(palette.size.width).round(),
    );
}

impl Focusable for LauncherView {
    fn focus_handle(&self, cx: &App) -> FocusHandle {
        self.input.focus_handle(cx)
    }
}

impl Render for LauncherView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let viewport = window.viewport_size();
        let max_list_height = (viewport.height * 0.5).max(px(120.));

        let logged_open = self.logged_open.clone();

        let list = if self.matches.is_empty() {
            div()
                .px_3()
                .py_2()
                .child(Label::new("No matching applications").color(Color::Muted))
                .into_any_element()
        } else {
            // As in Zed's picker: the list grows into a capped container.
            v_flex()
                .max_h(max_list_height)
                .py_1()
                .child(
                    uniform_list(
                        "launcher-matches",
                        self.matches.len(),
                        cx.processor(|this, range: std::ops::Range<usize>, _, cx| {
                            range
                                .map(|index| this.render_match(index, cx).into_any_element())
                                .collect::<Vec<_>>()
                        }),
                    )
                    .with_sizing_behavior(ListSizingBehavior::Infer)
                    .track_scroll(&self.scroll)
                    .flex_grow(1.),
                )
                .into_any_element()
        };

        div()
            .size_full()
            .key_context(KEY_CONTEXT)
            .on_action(cx.listener(Self::select_next))
            .on_action(cx.listener(Self::select_previous))
            .on_action(cx.listener(Self::select_first))
            .on_action(cx.listener(Self::select_last))
            .on_action(cx.listener(Self::confirm))
            .on_action(cx.listener(Self::cancel))
            // A press anywhere outside the palette closes the launcher.
            .on_any_mouse_down(|_, window, _| window.remove_window())
            .flex()
            .flex_col()
            .items_center()
            // Like Zed's command palette: near the top, horizontally centered.
            .pt(viewport.height * 0.2)
            .child(
                v_flex()
                    .relative()
                    .w(rems(38.))
                    .max_w(viewport.width - px(32.))
                    .elevation_3(cx)
                    .overflow_hidden()
                    .on_any_mouse_down(|_, _, cx| cx.stop_propagation())
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .child(
                        h_flex()
                            .h_9()
                            .px_2p5()
                            .gap_2()
                            .flex_none()
                            .child(
                                Icon::new(IconName::MagnifyingGlass)
                                    .color(Color::Muted)
                                    .size(IconSize::Small),
                            )
                            .child(div().flex_1().child(self.input.clone())),
                    )
                    .child(Divider::horizontal())
                    .child(list)
                    .child(
                        canvas(
                            move |bounds, window, cx| log_opened(&logged_open, bounds, window, cx),
                            |_, _, _, _| {},
                        )
                        .absolute()
                        .top_0()
                        .left_0()
                        .size_full(),
                    ),
            )
    }
}
