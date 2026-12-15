//! zee: a Zed-styled Wayland desktop shell.
//!
//! Phase 0 spike (plans/0000-gpui-shell.md §5): one layer-shell panel per
//! output, rendered with Zed's `ui` components and the built-in theme, with a
//! grabbed xdg_popup menu anchored under a panel button.

mod assets;
mod outputs;
mod panel;
mod theme_settings;

use std::collections::HashMap;

use gpui::{App, DisplayEvent, DisplayId, KeyBinding, WindowHandle};
use gpui_platform::application;

use crate::{assets::DirAssets, panel::Panel, theme_settings::ShellThemeSettings};

fn main() {
    env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("info")).init();

    let assets = DirAssets::from_env();
    let font_assets = DirAssets::from_env();
    application().with_assets(assets).run(move |cx: &mut App| {
        font_assets.load_fonts(cx);
        theme::init(theme::LoadThemes::JustBase, cx);
        theme::set_theme_settings_provider(Box::new(ShellThemeSettings::new()), cx);
        menu::init();
        bind_menu_keys(cx);

        let mut panels: HashMap<DisplayId, WindowHandle<Panel>> = HashMap::new();
        for display in cx.displays() {
            open_panel(display.id(), &mut panels, cx);
        }

        cx.observe_displays(move |event, cx| match event {
            DisplayEvent::Added(id) => open_panel(id, &mut panels, cx),
            DisplayEvent::Removed(id) => {
                log::info!("display {id:?} removed");
                if let Some(handle) = panels.remove(&id) {
                    handle
                        .update(cx, |_, window, _| window.remove_window())
                        .ok();
                }
            }
            DisplayEvent::Changed { id, .. } => {
                if let Some(handle) = panels.get(&id) {
                    handle
                        .update(cx, |panel, window, cx| panel.fit_to_display(window, cx))
                        .ok();
                }
            }
            _ => {}
        })
        .detach();
    });
}

fn open_panel(id: DisplayId, panels: &mut HashMap<DisplayId, WindowHandle<Panel>>, cx: &mut App) {
    if panels.contains_key(&id) {
        return;
    }
    match Panel::open(id, cx) {
        Ok(handle) => {
            log::info!("opened panel on display {id:?}");
            panels.insert(id, handle);
        }
        Err(err) => log::error!("failed to open panel on display {id:?}: {err:#}"),
    }
}

fn bind_menu_keys(cx: &mut App) {
    cx.bind_keys([
        KeyBinding::new("escape", menu::Cancel, Some("menu")),
        KeyBinding::new("enter", menu::Confirm, Some("menu")),
        KeyBinding::new("up", menu::SelectPrevious, Some("menu")),
        KeyBinding::new("down", menu::SelectNext, Some("menu")),
        KeyBinding::new("home", menu::SelectFirst, Some("menu")),
        KeyBinding::new("end", menu::SelectLast, Some("menu")),
    ]);
}
