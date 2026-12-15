//! Popovers: xdg_popups anchored to a panel element, sized to their content.

use std::{cell::Cell, rc::Rc};

use anyhow::Result;
use gpui::{
    AnyElement, AnyView, AnyWindowHandle, App, Bounds, DismissEvent, DisplayId, Entity,
    EventEmitter, FocusHandle, Focusable, Pixels, Size, Subscription, Task, Window,
    WindowBackgroundAppearance, WindowBounds, WindowHandle, WindowKind, WindowOptions, canvas,
    point,
    popup::{PopupAnchor, PopupConstraintAdjustment, PopupGravity, PopupOptions},
    px, size,
};
use ui::prelude::*;

type SubscribeDismiss = Box<dyn FnOnce(&mut Window, &mut Context<PopoverWindow>) -> Subscription>;

/// What a popover shows: a view that takes focus when the popover opens and
/// emits [`DismissEvent`] to close it (as `ui::ContextMenu` does).
pub struct PopoverContent {
    view: AnyView,
    focus: FocusHandle,
    subscribe_dismiss: SubscribeDismiss,
}

impl PopoverContent {
    pub fn new<V>(view: Entity<V>, cx: &App) -> Self
    where
        V: Render + Focusable + EventEmitter<DismissEvent>,
    {
        let focus = view.focus_handle(cx);
        let dismissable = view.clone();
        Self {
            view: view.into(),
            focus,
            subscribe_dismiss: Box::new(move |window, cx| {
                cx.subscribe_in(&dismissable, window, |_, _, _: &DismissEvent, window, _| {
                    window.remove_window();
                })
            }),
        }
    }
}

/// The root view of a popover window.
pub struct PopoverWindow {
    content: AnyView,
    fit: FitToContent,
    _dismiss: Subscription,
}

impl Render for PopoverWindow {
    fn render(&mut self, window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        self.fit.wrap(self.content.clone(), window)
    }
}

/// Which edges of a popover and its anchor line up.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Align {
    /// Left edges; the popover extends rightwards.
    Left,
    /// Right edges; the popover extends leftwards (tray items).
    #[default]
    Right,
}

/// Where a popover opens: below `bounds` (in the parent window's
/// coordinates), lined up by `align`. A bare `Bounds` aligns right edges.
#[derive(Clone, Copy, Debug)]
pub struct Anchor {
    pub bounds: Bounds<Pixels>,
    pub align: Align,
}

impl From<Bounds<Pixels>> for Anchor {
    fn from(bounds: Bounds<Pixels>) -> Self {
        Self {
            bounds,
            align: Align::Right,
        }
    }
}

/// Opens a popover below `anchor`, lined up with it (right edges, unless the
/// anchor says otherwise), sliding and flipping to stay on the output. It
/// grabs the pointer, so it must be opened from a mouse-down.
/// `build` makes the content inside the new window; `on_closed` runs when the
/// window goes away, however that happens (dismissed, outside click, removed).
pub fn open(
    parent: AnyWindowHandle,
    anchor: impl Into<Anchor>,
    build: impl FnOnce(&mut Window, &mut App) -> PopoverContent + 'static,
    on_closed: impl FnOnce(&mut App) + 'static,
    cx: &mut App,
) -> Task<Result<WindowHandle<PopoverWindow>>> {
    let anchor = anchor.into();
    let (popup_anchor, gravity) = match anchor.align {
        Align::Left => (PopupAnchor::BottomLeft, PopupGravity::BottomRight),
        Align::Right => (PopupAnchor::BottomRight, PopupGravity::BottomLeft),
    };
    let options = WindowOptions {
        titlebar: None,
        // A guess; FitToContent corrects it after the first layout.
        window_bounds: Some(WindowBounds::Windowed(Bounds {
            origin: point(px(0.), px(0.)),
            size: FitToContent::outer_size(size(px(200.), px(120.))),
        })),
        window_background: WindowBackgroundAppearance::Transparent,
        kind: WindowKind::AnchoredPopup(PopupOptions {
            parent,
            anchor_rect: anchor.bounds,
            anchor: popup_anchor,
            gravity,
            constraint_adjustment: PopupConstraintAdjustment::SLIDE_X
                | PopupConstraintAdjustment::FLIP_Y,
            offset: point(px(0.), px(4.)),
            grab: true,
        }),
        ..Default::default()
    };
    cx.open_window(options, move |window, cx| {
        let content = build(window, cx);
        cx.new(|cx| {
            cx.on_release(move |_, cx| on_closed(cx)).detach();
            content.focus.focus(window, cx);
            PopoverWindow {
                _dismiss: (content.subscribe_dismiss)(window, cx),
                content: content.view,
                fit: FitToContent::new(),
            }
        })
    })
}

/// Closes every open popover. A grabbing popup is dismissed by the compositor
/// only on clicks in *other* clients, so zee's own surfaces (the background)
/// call this on mouse-down. Each popover's `on_closed` runs as usual.
pub fn dismiss_all(cx: &mut App) {
    for handle in cx.windows() {
        if let Some(popover) = handle.downcast::<PopoverWindow>() {
            popover
                .update(cx, |_, window, _| window.remove_window())
                .ok();
        }
    }
}

/// Transparent margin around popover content, outside the popup's window
/// geometry: room for the content's drop shadow. The compositor places and
/// constrains the geometry, and clicks in the margin fall through to whatever
/// is below (GPUI's client inset excludes it from the input region).
pub const SHADOW_MARGIN: Pixels = px(8.);

/// Wraps popover content so the popup window tracks the content's natural
/// size. The popup opens at a guessed size; after the first layout this resizes
/// it (GPUI re-runs the xdg_positioner, so it stays anchored).
pub struct FitToContent {
    requested: Rc<Cell<Option<Size<Pixels>>>>,
}

impl FitToContent {
    pub fn new() -> Self {
        Self {
            requested: Rc::default(),
        }
    }

    /// The window size to open a popover at when its content is about `content`.
    pub fn outer_size(content: Size<Pixels>) -> Size<Pixels> {
        size(
            content.width + SHADOW_MARGIN * 2.,
            content.height + SHADOW_MARGIN * 2.,
        )
    }

    pub fn wrap(&self, content: impl IntoElement, window: &mut Window) -> AnyElement {
        window.set_client_inset(SHADOW_MARGIN);
        let requested = self.requested.clone();
        let measure = canvas(
            move |bounds, window, _| {
                let want =
                    Self::outer_size(size(bounds.size.width.ceil(), bounds.size.height.ceil()));
                let current = requested.get().unwrap_or_else(|| window.viewport_size());
                if want != current {
                    requested.set(Some(want));
                    window.resize(want);
                }
            },
            |_, _, _, _| {},
        )
        .absolute()
        .top_0()
        .left_0()
        .size_full();

        div()
            .size_full()
            .p(SHADOW_MARGIN)
            .flex()
            .items_start()
            .child(div().flex_none().relative().child(content).child(measure))
            .into_any_element()
    }
}

/// The tallest a popover's content should get on this output before it
/// scrolls: three quarters of the output's height.
pub fn max_height(display_id: DisplayId, cx: &App) -> Pixels {
    cx.find_display(display_id)
        .map_or(px(600.), |display| display.bounds().size.height * 0.75)
}
