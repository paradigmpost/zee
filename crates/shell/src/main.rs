//! zee: a Zed-styled Wayland desktop shell.
//!
//! Phase 0 spike (plans/0000-gpui-shell.md §5): one layer-shell panel per
//! output, rendered with Zed's `ui` components and the built-in theme, with a
//! grabbed xdg_popup menu anchored under a panel button.

mod assets;
mod outputs;
mod panel;
mod theme_settings;

use std::{cell::RefCell, collections::HashMap, rc::Rc};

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

        let panels = Panels::default();
        for display in cx.displays() {
            panels.open(display.id(), cx);
        }

        cx.observe_displays(move |event, cx| match event {
            DisplayEvent::Added(id) => panels.open(id, cx),
            DisplayEvent::Removed(id) => panels.close(id, cx),
            DisplayEvent::Changed { id, .. } => panels.fit_to_display(id, cx),
            _ => {}
        })
        .detach();
    });
}

/// The panel per display. A slot is `None` while its window is still opening.
#[derive(Clone, Default)]
struct Panels(Rc<RefCell<HashMap<DisplayId, Option<WindowHandle<Panel>>>>>);

impl Panels {
    fn open(&self, id: DisplayId, cx: &mut App) {
        if self.0.borrow().contains_key(&id) {
            return;
        }
        self.0.borrow_mut().insert(id, None);
        let open = Panel::open(id, cx);
        let panels = self.clone();
        cx.spawn(async move |_| match open.await {
            Ok(handle) => {
                log::info!("opened panel on display {id:?}");
                // The display may have gone away while the window was opening.
                if let Some(slot) = panels.0.borrow_mut().get_mut(&id) {
                    *slot = Some(handle);
                }
            }
            Err(err) => {
                log::error!("failed to open panel on display {id:?}: {err:#}");
                panels.0.borrow_mut().remove(&id);
            }
        })
        .detach();
    }

    fn close(&self, id: DisplayId, cx: &mut App) {
        log::info!("display {id:?} removed");
        if let Some(Some(handle)) = self.0.borrow_mut().remove(&id) {
            handle
                .update(cx, |_, window, _| window.remove_window())
                .ok();
        }
    }

    fn fit_to_display(&self, id: DisplayId, cx: &mut App) {
        let handle = self.0.borrow().get(&id).copied().flatten();
        if let Some(handle) = handle {
            handle
                .update(cx, |panel, window, cx| panel.fit_to_display(window, cx))
                .ok();
        }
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
