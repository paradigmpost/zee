//! Popover windows (xdg_popups) that size themselves to their content.

use std::{cell::Cell, rc::Rc};

use gpui::{AnyElement, App, DisplayId, Pixels, Size, Window, canvas, px, size};
use ui::prelude::*;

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
