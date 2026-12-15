//! Quick settings: the gear. A placeholder menu until the real applets
//! (plans/0100-system-tray.md) land.

use gpui::{App, Context, DisplayId, SharedString, Window};
use ui::{ContextMenu, IconName, IconPosition};

use super::TrayItem;
use crate::popover::{self, PopoverContent};

#[derive(Default)]
pub struct QuickSettings {
    night_light: bool,
}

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
        let this = cx.entity().downgrade();
        let night_light = self.night_light;
        let max_height = popover::max_height(display, cx);
        let menu = ContextMenu::build(window, cx, move |menu, _, _| {
            menu.max_height(max_height)
                .header(format!("Display {}", u64::from(display)))
                .toggleable_entry(
                    "Night Light",
                    night_light,
                    IconPosition::Start,
                    None,
                    move |_, cx| {
                        this.update(cx, |this, cx| {
                            this.night_light = !this.night_light;
                            log::info!("night light toggled: {}", this.night_light);
                            cx.notify();
                        })
                        .ok();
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
