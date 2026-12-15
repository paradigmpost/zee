use std::{cell::Cell, rc::Rc, time::Duration};

use anyhow::Result;
use gpui::{
    AnyWindowHandle, App, Bounds, DismissEvent, DisplayId, Entity, Focusable, MouseButton, Pixels,
    Size, Subscription, Task, WindowBackgroundAppearance, WindowBounds, WindowHandle, WindowKind,
    WindowOptions, canvas,
    layer_shell::{Anchor, KeyboardInteractivity, Layer, LayerShellOptions},
    point,
    popup::{PopupAnchor, PopupConstraintAdjustment, PopupGravity, PopupOptions},
};
use ui::{ContextMenu, prelude::*};

use crate::popover::{self, FitToContent};

const PANEL_HEIGHT: f32 = 32.;

/// The panel menu's lifecycle. Opening a window is asynchronous in GPUI;
/// dropping the pending task cancels it.
#[derive(Default)]
enum MenuState {
    #[default]
    Closed,
    /// Held only so that dropping it cancels the pending open.
    Opening {
        _task: Task<()>,
    },
    Open(AnyWindowHandle),
}

/// A top bar on one output.
pub struct Panel {
    display_id: DisplayId,
    /// Bounds of the menu button, recorded during prepaint, used as the popup's anchor.
    menu_button_bounds: Rc<Cell<Bounds<Pixels>>>,
    menu: MenuState,
    night_light: Rc<Cell<bool>>,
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

                Self {
                    display_id,
                    menu_button_bounds: Rc::default(),
                    menu: MenuState::Closed,
                    night_light: Rc::default(),
                }
            })
        })
    }

    /// Closes the menu popup. A grabbing xdg_popup is dismissed by the compositor
    /// on clicks in *other* clients only; clicks on our own panel land here.
    fn close_menu(&mut self, cx: &mut Context<Self>) -> bool {
        match std::mem::take(&mut self.menu) {
            MenuState::Closed => return false,
            // Dropping the task cancels the pending open.
            MenuState::Opening { .. } => {}
            MenuState::Open(handle) => {
                handle
                    .update(cx, |_, window, _| window.remove_window())
                    .ok();
            }
        }
        cx.notify();
        true
    }

    /// Opens the menu as a native xdg_popup parented to this layer surface.
    ///
    /// Called from mouse-down: a popup grab must reference a still-active press.
    fn open_menu(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !matches!(self.menu, MenuState::Closed) {
            return;
        }
        let options = WindowOptions {
            titlebar: None,
            window_bounds: Some(WindowBounds::Windowed(Bounds {
                origin: point(px(0.), px(0.)),
                // A guess; FitToContent corrects it after the first layout.
                size: FitToContent::outer_size(Size::new(px(200.), px(120.))),
            })),
            window_background: WindowBackgroundAppearance::Transparent,
            kind: WindowKind::AnchoredPopup(PopupOptions {
                parent: window.window_handle(),
                anchor_rect: self.menu_button_bounds.get(),
                anchor: PopupAnchor::BottomRight,
                gravity: PopupGravity::BottomLeft,
                constraint_adjustment: PopupConstraintAdjustment::SLIDE_X
                    | PopupConstraintAdjustment::FLIP_Y,
                offset: point(px(0.), px(4.)),
                grab: true,
            }),
            ..Default::default()
        };

        let panel = cx.entity().downgrade();
        let night_light = self.night_light.clone();
        let display_id = self.display_id;
        let open = cx.open_window(options, move |window, cx| {
            cx.new(|cx| MenuPopup::new(panel, night_light, display_id, window, cx))
        });
        let task = cx.spawn(async move |this, cx| {
            let result = open.await;
            this.update(cx, |this, cx| {
                this.menu = match result {
                    Ok(handle) => {
                        log::info!("menu opened: display={}", u64::from(this.display_id));
                        MenuState::Open(handle.into())
                    }
                    Err(err) => {
                        log::error!("failed to open menu popup: {err:#}");
                        MenuState::Closed
                    }
                };
                cx.notify();
            })
            .ok();
        });
        self.menu = MenuState::Opening { _task: task };
        cx.notify();
    }
}

impl Render for Panel {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = cx.theme().colors();
        let clock = chrono::Local::now()
            .format("%a %b %-d  %H:%M:%S")
            .to_string();
        let bounds_cell = self.menu_button_bounds.clone();

        h_flex()
            .id("panel")
            // Any press on the panel closes an open menu.
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, _, cx| {
                    this.close_menu(cx);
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
                        Label::new(format!("display {:?}", self.display_id))
                            .size(LabelSize::Small)
                            .color(Color::Muted),
                    ),
            )
            .child(
                h_flex()
                    .gap_1()
                    .child(Label::new(clock).size(LabelSize::Small))
                    .child(
                        div()
                            .relative()
                            // Open on mouse-down so the popup grab gets a live press serial.
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(|this, _, window, cx| {
                                    cx.stop_propagation();
                                    // The menu button toggles.
                                    if !this.close_menu(cx) {
                                        this.open_menu(window, cx);
                                    }
                                }),
                            )
                            .child(
                                IconButton::new("panel-menu", IconName::Settings)
                                    .icon_size(IconSize::Small)
                                    .toggle_state(!matches!(self.menu, MenuState::Closed)),
                            )
                            .child(
                                canvas(
                                    move |bounds, _, _| bounds_cell.set(bounds),
                                    |_, _, _, _| {},
                                )
                                .absolute()
                                .size_full(),
                            ),
                    ),
            )
    }
}

/// The root view of the popup window: hosts a Zed `ContextMenu`.
struct MenuPopup {
    menu: Entity<ContextMenu>,
    fit: FitToContent,
    _subscription: Subscription,
}

impl MenuPopup {
    fn new(
        panel: gpui::WeakEntity<Panel>,
        night_light: Rc<Cell<bool>>,
        display_id: DisplayId,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let max_height = popover::max_height(display_id, cx);
        let menu = ContextMenu::build(window, cx, move |menu, _, _| {
            let nl = night_light.clone();
            menu.max_height(max_height)
                .header(format!("Display {display_id:?}"))
                .toggleable_entry(
                    "Night Light",
                    night_light.get(),
                    IconPosition::Start,
                    None,
                    move |_, _| {
                        nl.set(!nl.get());
                        log::info!("night light toggled: {}", nl.get());
                    },
                )
                .separator()
                .entry("Display Configuration…", None, |_, _| {
                    log::info!("display configuration clicked")
                })
                .entry("Power Profile…", None, |_, _| {
                    log::info!("power profile clicked")
                })
        });
        menu.focus_handle(cx).focus(window, cx);

        // Close the popup window when the menu dismisses itself (Esc, confirm).
        let subscription = cx.subscribe_in(&menu, window, |_, _, _: &DismissEvent, window, _| {
            window.remove_window();
        });

        // Tell the panel when this popup goes away, however that happens
        // (dismissed, or closed by the compositor on an outside click).
        cx.on_release(move |_, cx| {
            panel
                .update(cx, |panel, cx| {
                    log::info!("menu closed: display={}", u64::from(panel.display_id));
                    panel.menu = MenuState::Closed;
                    cx.notify();
                })
                .ok();
        })
        .detach();

        Self {
            menu,
            fit: FitToContent::new(),
            _subscription: subscription,
        }
    }
}

impl Render for MenuPopup {
    fn render(&mut self, window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        self.fit.wrap(self.menu.clone(), window)
    }
}
