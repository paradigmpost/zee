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

use crate::{
    popover,
    tray::{Tray, TrayItemHandle},
};

const PANEL_HEIGHT: f32 = 32.;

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
    /// Each tray item's button bounds, recorded during prepaint: popover anchors.
    anchors: Rc<RefCell<HashMap<SharedString, Bounds<Pixels>>>>,
    popover: Option<OpenPopover>,
    next_generation: u64,
    _item_subscriptions: Vec<Subscription>,
    _tray_subscription: Subscription,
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
                let mut this = Self {
                    display_id,
                    anchors: Rc::default(),
                    popover: None,
                    next_generation: 0,
                    _item_subscriptions: Vec::new(),
                    _tray_subscription: tray_subscription,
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

    /// Opens `item`'s popover as an xdg_popup parented to this layer surface.
    /// Called from mouse-down: a popup grab must reference a still-active press.
    fn open_popover(
        &mut self,
        item: Rc<dyn TrayItemHandle>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let id = item.id(cx);
        let Some(anchor) = self.anchors.borrow().get(&id).copied() else {
            return;
        };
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
            anchor,
            move |window, cx| item.popover(display, window, cx),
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
        let anchors = self.anchors.clone();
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
                        this.open_popover(item.clone(), window, cx);
                    }
                }),
            )
            .child(
                IconButton::new(ElementId::Name(anchor_id.clone()), icon)
                    .icon_size(IconSize::Small)
                    .toggle_state(open),
            )
            .child(
                canvas(
                    move |bounds, _, _| {
                        anchors.borrow_mut().insert(anchor_id.clone(), bounds);
                    },
                    |_, _, _, _| {},
                )
                .absolute()
                .size_full(),
            )
    }
}

impl Render for Panel {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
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
                    .gap_2()
                    .child(
                        Label::new("zee")
                            .size(LabelSize::Small)
                            .color(Color::Accent),
                    )
                    .child(
                        Label::new(format!("display {}", u64::from(self.display_id)))
                            .size(LabelSize::Small)
                            .color(Color::Muted),
                    ),
            )
            .child(
                h_flex()
                    .gap_1()
                    .child(Label::new(clock).size(LabelSize::Small))
                    .children(items.iter().map(|item| self.render_item(item, cx))),
            )
    }
}
