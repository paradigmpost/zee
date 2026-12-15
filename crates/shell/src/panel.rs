use std::{cell::Cell, rc::Rc, time::Duration};

use anyhow::Result;
use gpui::{
    AnyWindowHandle, App, Bounds, DismissEvent, DisplayId, Entity, Focusable, MouseButton, Pixels,
    Size, Subscription, WindowBackgroundAppearance, WindowBounds, WindowHandle, WindowKind,
    WindowOptions, canvas,
    layer_shell::{Anchor, KeyboardInteractivity, Layer, LayerShellOptions},
    point,
    popup::{PopupAnchor, PopupConstraintAdjustment, PopupGravity, PopupOptions},
};
use ui::{ContextMenu, prelude::*};

const PANEL_HEIGHT: f32 = 32.;

/// A top bar on one output.
pub struct Panel {
    display_id: DisplayId,
    /// Bounds of the menu button, recorded during prepaint, used as the popup's anchor.
    menu_button_bounds: Rc<Cell<Bounds<Pixels>>>,
    /// The open menu popup, if any.
    menu: Option<AnyWindowHandle>,
    night_light: Rc<Cell<bool>>,
}

impl Panel {
    pub fn open(display_id: DisplayId, cx: &mut App) -> Result<WindowHandle<Self>> {
        // Layer-shell's usual "width 0 = stretch between the LEFT|RIGHT anchors"
        // doesn't work in GPUI v1.32: it sets the wp_viewport destination to the
        // initial size, and 0 is a protocol error. Use the output's width, and
        // follow it in `fit_to_display`: at startup GPUI may report a provisional
        // size before the compositor has sent the output's final logical size.
        let width = display_width(display_id, cx).unwrap_or(px(1280.));
        let options = WindowOptions {
            titlebar: None,
            display_id: Some(display_id),
            window_bounds: Some(WindowBounds::Windowed(Bounds {
                origin: point(px(0.), px(0.)),
                size: Size::new(width, px(PANEL_HEIGHT)),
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

        cx.open_window(options, |_window, cx| {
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
                    menu: None,
                    night_light: Rc::default(),
                }
            })
        })
    }

    /// Resizes the panel to its output's current width.
    pub fn fit_to_display(&self, window: &mut Window, cx: &mut App) {
        if let Some(width) = display_width(self.display_id, cx) {
            log::info!("panel on {:?}: width {width:?}", self.display_id);
            window.resize(Size::new(width, px(PANEL_HEIGHT)));
        }
    }

    /// Closes the menu popup. A grabbing xdg_popup is dismissed by the compositor
    /// on clicks in *other* clients only; clicks on our own panel land here.
    fn close_menu(&mut self, cx: &mut Context<Self>) -> bool {
        let Some(handle) = self.menu.take() else {
            return false;
        };
        handle
            .update(cx, |_, window, _| window.remove_window())
            .ok();
        cx.notify();
        true
    }

    /// Opens the menu as a native xdg_popup parented to this layer surface.
    ///
    /// Called from mouse-down: a popup grab must reference a still-active press.
    fn open_menu(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.menu.is_some() {
            return;
        }
        let options = WindowOptions {
            titlebar: None,
            window_bounds: Some(WindowBounds::Windowed(Bounds {
                origin: point(px(0.), px(0.)),
                size: Size::new(px(240.), px(180.)),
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
        let result = cx.open_window(options, move |window, cx| {
            cx.new(|cx| MenuPopup::new(panel, night_light, display_id, window, cx))
        });
        match result {
            Ok(handle) => self.menu = Some(handle.into()),
            Err(err) => log::error!("failed to open menu popup: {err:#}"),
        }
        cx.notify();
    }
}

fn display_width(display_id: DisplayId, cx: &App) -> Option<Pixels> {
    // GPUI's own display bounds are wrong under fractional scaling; see outputs.rs.
    crate::outputs::logical_size(display_id, cx).map(|size| size.width)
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
                                    .toggle_state(self.menu.is_some()),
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
        let menu = ContextMenu::build(window, cx, move |menu, _, _| {
            let nl = night_light.clone();
            menu.header(format!("Display {display_id:?}"))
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
                    panel.menu = None;
                    cx.notify();
                })
                .ok();
        })
        .detach();

        Self {
            menu,
            _subscription: subscription,
        }
    }
}

impl Render for MenuPopup {
    fn render(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        div().size_full().child(self.menu.clone())
    }
}
