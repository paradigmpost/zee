//! Quick settings: the gear. Night Light is real; the other entries are
//! placeholders until their applets (plans/0100-system-tray.md) land.

use gpui::{App, Context, DisplayId, SharedString, Window};
use ui::{ContextMenu, IconName, IconPosition};
use zee_core::Request;

use super::TrayItem;
use crate::{
    compositor::Compositor,
    popover::{self, PopoverContent},
};

#[derive(Default)]
pub struct QuickSettings;

impl TrayItem for QuickSettings {
    fn id(&self) -> SharedString {
        "quick-settings".into()
    }

    fn icon(&self, _cx: &App) -> IconName {
        IconName::Settings
    }

    fn popover(
        &mut self,
        display: DisplayId,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> PopoverContent {
        let night_light = Compositor::global(cx)
            .read(cx)
            .snapshot()
            .night_light
            .clone();
        let max_height = popover::max_height(display, cx);
        let menu = ContextMenu::build(window, cx, move |menu, _, _| {
            menu.max_height(max_height)
                .header(format!("Display {}", u64::from(display)))
                .toggleable_entry_disabled_when(
                    "Night Light",
                    night_light.on,
                    !night_light.available,
                    IconPosition::Start,
                    None,
                    move |_, cx| {
                        Compositor::global(cx)
                            .read(cx)
                            .request(Request::SetNightLight(!night_light.on));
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
        PopoverContent::new(menu, cx)
    }
}
