use std::{cell::RefCell, collections::HashMap, rc::Rc, time::Duration};

use anyhow::Result;
use gpui::{
    AnyWindowHandle, App, Bounds, DisplayId, MouseButton, Pixels, SharedString, Size, Subscription,
    Task, WindowBackgroundAppearance, WindowBounds, WindowHandle, WindowKind, WindowOptions,
    canvas,
    layer_shell::{Anchor, KeyboardInteractivity, Layer, LayerShellOptions},
    point,
};
use ui::prelude::*;

use zee_core::Request;

use crate::{
    compositor::{Compositor, FocusReturn},
    popover::{self, PopoverContent},
    tray::{Tray, TrayItemHandle},
    window_list,
};

pub const PANEL_HEIGHT: f32 = 32.;

/// The panel's open popover, if any: at most one at a time.
struct OpenPopover {
    item: SharedString,
    /// Tells this popover's close notification apart from a later one's.
    generation: u64,
    state: PopoverState,
}

enum PopoverState {
    /// Opening a window is asynchronous in GPUI; dropping the task cancels it.
    Opening {
        _task: Task<()>,
    },
    Open(AnyWindowHandle),
}

/// A top bar on one output.
pub struct Panel {
    display_id: DisplayId,
    /// The output's connector name (e.g. `DP-1`), for per-output workspaces.
    output: Option<SharedString>,
    /// Each tray item's button bounds, recorded during prepaint: popover anchors.
    anchors: Rc<RefCell<HashMap<SharedString, Bounds<Pixels>>>>,
    popover: Option<OpenPopover>,
    /// Whether the panel currently asks for keyboard focus: only while a
    /// popover is open. niri gives a grabbing popup the keyboard only when
    /// its parent surface can take focus; otherwise the panel never takes it,
    /// so clicking the panel doesn't take focus away from the active window.
    keyboard: bool,
    /// The window to give focus back to once the panel lets go of the
    /// keyboard, noted when it took it.
    focus_return: Option<FocusReturn>,
    next_generation: u64,
    _item_subscriptions: Vec<Subscription>,
    _tray_subscription: Subscription,
    _compositor_subscription: Subscription,
}

impl Panel {
    pub fn open(display_id: DisplayId, cx: &mut App) -> Task<Result<WindowHandle<Self>>> {
        let options = WindowOptions {
            titlebar: None,
            display_id: Some(display_id),
            window_bounds: Some(WindowBounds::Windowed(Bounds {
                origin: point(px(0.), px(0.)),
                // Width 0 + LEFT|RIGHT anchors: the compositor sizes it to the output.
                size: Size::new(px(0.), px(PANEL_HEIGHT)),
            })),
            app_id: Some("zee".to_string()),
            window_background: WindowBackgroundAppearance::Opaque,
            kind: WindowKind::LayerShell(LayerShellOptions {
                namespace: "zee-panel".to_string(),
                layer: Layer::Top,
                anchor: Anchor::TOP | Anchor::LEFT | Anchor::RIGHT,
                exclusive_zone: Some(px(PANEL_HEIGHT)),
                keyboard_interactivity: KeyboardInteractivity::None,
                ..Default::default()
            }),
            ..Default::default()
        };

        cx.open_window(options, move |_window, cx| {
            cx.new(|cx| {
                // Redraw the clock.
                cx.spawn(async move |this, cx| {
                    loop {
                        if this.update(cx, |_, cx| cx.notify()).is_err() {
                            break;
                        }
                        cx.background_executor().timer(Duration::from_secs(1)).await;
                    }
                })
                .detach();

                let tray = Tray::global(cx);
                let tray_subscription = cx.observe(&tray, |this: &mut Self, _, cx| {
                    this.observe_items(cx);
                    cx.notify();
                });
                let compositor_subscription =
                    cx.observe(&Compositor::global(cx), |_, _, cx| cx.notify());
                let output = cx
                    .find_display(display_id)
                    .and_then(|display| display.name());
                let mut this = Self {
                    display_id,
                    output,
                    anchors: Rc::default(),
                    popover: None,
                    keyboard: false,
                    focus_return: None,
                    next_generation: 0,
                    _item_subscriptions: Vec::new(),
                    _tray_subscription: tray_subscription,
                    _compositor_subscription: compositor_subscription,
                };
                this.observe_items(cx);
                this
            })
        })
    }

    /// Re-renders when any tray item changes (its icon, say).
    fn observe_items(&mut self, cx: &mut Context<Self>) {
        let panel = cx.entity().downgrade();
        let items = Tray::global(cx).read(cx).items().to_vec();
        self._item_subscriptions = items
            .iter()
            .map(|item| {
                let panel = panel.clone();
                item.observe(
                    Box::new(move |cx| {
                        panel.update(cx, |_, cx| cx.notify()).ok();
                    }),
                    cx,
                )
            })
            .collect();
    }

    /// Closes the open popover, if any, and returns which item it belonged to.
    /// A grabbing xdg_popup is dismissed by the compositor on clicks in *other*
    /// clients only; clicks on our own panel land here.
    fn close_popover(&mut self, cx: &mut Context<Self>) -> Option<SharedString> {
        let popover = self.popover.take()?;
        match popover.state {
            // Dropping the task cancels the pending open.
            PopoverState::Opening { .. } => {}
            PopoverState::Open(handle) => {
                handle
                    .update(cx, |_, window, _| window.remove_window())
                    .ok();
            }
        }
        cx.notify();
        Some(popover.item)
    }

    /// Opens popover `id` (a tray item's, or the window list) as an xdg_popup
    /// parented to this layer surface, under the element whose bounds were
    /// recorded as `id`'s anchor. Called from mouse-down: a popup grab must
    /// reference a still-active press.
    fn open_popover(
        &mut self,
        id: SharedString,
        align: popover::Align,
        build: impl FnOnce(DisplayId, &mut Window, &mut App) -> PopoverContent + 'static,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(bounds) = self.anchors.borrow().get(&id).copied() else {
            return;
        };
        if !self.keyboard {
            self.focus_return = Compositor::global(cx).read(cx).focus_to_return();
            window.set_keyboard_interactivity(KeyboardInteractivity::OnDemand);
            self.keyboard = true;
        }
        let generation = self.next_generation;
        self.next_generation += 1;
        let display = self.display_id;
        let panel = cx.entity().downgrade();

        let on_closed = {
            let id = id.clone();
            move |cx: &mut App| {
                panel
                    .update(cx, |panel, cx| {
                        if panel
                            .popover
                            .as_ref()
                            .is_some_and(|open| open.generation == generation)
                        {
                            panel.popover = None;
                        }
                        log::info!("popover closed: item={id} display={}", u64::from(display));
                        cx.notify();
                    })
                    .ok();
            }
        };
        let open = popover::open(
            window.window_handle(),
            popover::Anchor { bounds, align },
            move |window, cx| build(display, window, cx),
            on_closed,
            cx,
        );

        let task = cx.spawn({
            let id = id.clone();
            async move |this, cx| {
                let result = open.await;
                this.update(cx, |this, cx| {
                    let Some(open) = this
                        .popover
                        .as_mut()
                        .filter(|open| open.generation == generation)
                    else {
                        return;
                    };
                    match result {
                        Ok(handle) => {
                            log::info!("popover opened: item={id} display={}", u64::from(display));
                            open.state = PopoverState::Open(handle.into());
                        }
                        Err(err) => {
                            log::error!("failed to open popover for {id}: {err:#}");
                            this.popover = None;
                        }
                    }
                    cx.notify();
                })
                .ok();
            }
        });
        self.popover = Some(OpenPopover {
            item: id,
            generation,
            state: PopoverState::Opening { _task: task },
        });
        cx.notify();
    }

    fn render_item(
        &self,
        item: &Rc<dyn TrayItemHandle>,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let id = item.id(cx);
        let icon = item.icon(cx);
        let open = self.popover.as_ref().is_some_and(|open| open.item == id);
        let anchor_id = id.clone();
        let item = item.clone();
        div()
            .relative()
            .rounded_sm()
            // The open item stays highlighted while the pointer is in its popover.
            .when(open, |this| this.bg(cx.theme().colors().element_selected))
            // Open on mouse-down so the popup grab gets a live press serial.
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, _, window, cx| {
                    cx.stop_propagation();
                    // An item's button toggles its popover; another item's
                    // popover closes first.
                    if this.close_popover(cx).as_ref() != Some(&id) {
                        let item = item.clone();
                        this.open_popover(
                            id.clone(),
                            popover::Align::Right,
                            move |display, window, cx| item.popover(display, window, cx),
                            window,
                            cx,
                        );
                    }
                }),
            )
            .child(
                IconButton::new(ElementId::Name(anchor_id.clone()), icon)
                    .icon_size(IconSize::Small)
                    .toggle_state(open),
            )
            .child(self.record_anchor(anchor_id))
    }

    /// The window list's button: the focused window's title, opening the list.
    fn render_window_list(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let id = SharedString::from(window_list::ID);
        let open = self.popover.as_ref().is_some_and(|open| open.item == id);
        div()
            .relative()
            .min_w_0()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, _, window, cx| {
                    cx.stop_propagation();
                    if this.close_popover(cx).as_ref() != Some(&id) {
                        this.open_popover(
                            id.clone(),
                            popover::Align::Left,
                            window_list::WindowList::popover,
                            window,
                            cx,
                        );
                    }
                }),
            )
            .child(window_list::button(open, self.popover.is_some(), cx))
            .child(self.record_anchor(window_list::ID.into()))
    }

    /// Records the bounds of the element it fills as popover `id`'s anchor.
    fn record_anchor(&self, id: SharedString) -> impl IntoElement + use<> {
        let anchors = self.anchors.clone();
        canvas(
            move |bounds, _, _| {
                anchors.borrow_mut().insert(id.clone(), bounds);
            },
            |_, _, _, _| {},
        )
        .absolute()
        .size_full()
    }
}

impl Panel {
    /// One square button per workspace, in order; the active one highlighted.
    /// Layout (tests/ui/workspaces.sh relies on it): 24 px squares, 2 px apart,
    /// starting at the panel's left padding.
    fn render_workspaces(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let colors = cx.theme().colors();
        // This output's workspaces (niri), plus any that span all outputs
        // (KWin's virtual desktops).
        let workspaces: Vec<_> = Compositor::global(cx)
            .read(cx)
            .snapshot()
            .workspaces_on(self.output.as_deref())
            .into_iter()
            .cloned()
            .collect();
        h_flex()
            .gap(px(2.))
            .children(workspaces.into_iter().map(|ws| {
                let id = ws.id.clone();
                div()
                    .id(SharedString::from(format!("workspace-{}", ws.id)))
                    .size(px(24.))
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded_sm()
                    .when(ws.active, |this| this.bg(colors.element_selected))
                    .hover(|this| this.bg(colors.element_hover))
                    .on_mouse_down(MouseButton::Left, move |_, _, cx| {
                        Compositor::global(cx)
                            .read(cx)
                            .request(Request::ActivateWorkspace(id.clone()));
                    })
                    .child(
                        Label::new((ws.position + 1).to_string())
                            .size(LabelSize::Small)
                            .color(if ws.active {
                                Color::Accent
                            } else {
                                Color::Muted
                            }),
                    )
            }))
    }
}

impl Render for Panel {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if self.keyboard && self.popover.is_none() {
            window.set_keyboard_interactivity(KeyboardInteractivity::None);
            self.keyboard = false;
            if let Some(focus) = self.focus_return.take() {
                focus.give_back(cx);
            }
        }
        let colors = cx.theme().colors();
        let clock = chrono::Local::now()
            .format("%a %b %-d  %H:%M:%S")
            .to_string();
        let items = Tray::global(cx).read(cx).items().to_vec();

        h_flex()
            .id("panel")
            // Any other press on the panel closes an open popover.
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, _, cx| {
                    this.close_popover(cx);
                }),
            )
            .size_full()
            .px_2()
            .gap_2()
            .justify_between()
            .bg(colors.title_bar_background)
            .border_b_1()
            .border_color(colors.border)
            .text_color(colors.text)
            .child(
                h_flex()
                    .gap_3()
                    .min_w_0()
                    .child(self.render_workspaces(cx))
                    .child(self.render_window_list(cx)),
            )
            .child(
                h_flex()
                    .gap_1()
                    .child(Label::new(clock).size(LabelSize::Small))
                    .children(items.iter().map(|item| self.render_item(item, cx))),
            )
    }
}
