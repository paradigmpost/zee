//! zee: a Zed-styled Wayland desktop shell (plans/0000-gpui-shell.md).
//!
//!   zee                 run the shell
//!   zee msg <command>   run a command in the running shell (commands.rs)
//!   zee export-theme DIR  write zee's look as tokens for non-GPUI parts (theme_export.rs)
//!   zee lock-screen [--preview]  lock the session (niri; lock/mod.rs), or
//!                       show the lock screen in a window without locking

mod app_icons;
mod audio;
mod background;
mod brightness;
mod commands;
mod compositor;
mod icons;
mod idle;
mod launcher;
mod lock;
mod notifications;
mod osd;
mod panel;
mod popover;
mod power;
mod screensaver;
mod splash;
mod switcher;
mod text_input;
mod theme_export;
mod theme_settings;
mod tray;
mod window_list;

use std::{cell::RefCell, collections::HashMap, rc::Rc};

use gpui::{App, DisplayEvent, DisplayId, KeyBinding, QuitMode, WindowHandle};
use gpui_platform::application;

use crate::{icons::Icons, panel::Panel, theme_settings::ShellThemeSettings};

fn main() {
    env_logger::Builder::from_env(
        env_logger::Env::default().default_filter_or("info,zbus=warn,tracing=warn"),
    )
    .init();

    let args: Vec<String> = std::env::args().skip(1).collect();
    match args
        .iter()
        .map(String::as_str)
        .collect::<Vec<_>>()
        .as_slice()
    {
        [] => {}
        ["msg", command] => {
            if let Err(err) = commands::send(command) {
                eprintln!("zee msg {command}: {err:#}");
                std::process::exit(1);
            }
            return;
        }
        ["export-theme", dir] => {
            if let Err(err) = theme_export::export(std::path::Path::new(dir)) {
                eprintln!("zee export-theme: {err:#}");
                std::process::exit(1);
            }
            return;
        }
        ["lock-screen"] => std::process::exit(lock::run(false)),
        ["lock-screen", "--preview"] => std::process::exit(lock::run(true)),
        _ => {
            eprintln!("usage: zee [msg <command> | export-theme DIR | lock-screen [--preview]]");
            std::process::exit(2);
        }
    }

    application()
        .with_assets(Icons::default())
        // A shell outlives its windows: when every output goes away (a VT
        // switch, monitors asleep), its panels close and must come back.
        .with_quit_mode(QuitMode::Explicit)
        .run(move |cx: &mut App| {
            theme::init(theme::LoadThemes::JustBase, cx);
            theme::set_theme_settings_provider(Box::new(ShellThemeSettings::new()), cx);
            menu::init();
            bind_menu_keys(cx);
            commands::init(cx);
            compositor::Compositor::init(cx);
            tray::Tray::init(cx);
            switcher::init(cx);
            text_input::init(cx);
            launcher::init(cx);
            notifications::init(cx);
            screensaver::init(cx);
            power::init(cx);
            osd::init(cx);
            audio::init(cx);
            brightness::init(cx);

            let panels = Panels::default();
            let backgrounds = background::Backgrounds::default();
            for display in cx.displays() {
                backgrounds.open(display.id(), cx);
                panels.open(display.id(), cx);
            }

            cx.observe_displays(move |event, cx| match event {
                DisplayEvent::Added(id) => {
                    backgrounds.open(id, cx);
                    panels.open(id, cx);
                }
                DisplayEvent::Removed(id) => {
                    backgrounds.close(id, cx);
                    panels.close(id, cx);
                }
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
        cx.spawn(async move |cx| match open.await {
            Ok(handle) => {
                let bounds = cx.update(|cx| {
                    cx.displays()
                        .into_iter()
                        .find(|display| display.id() == id)
                        .map(|display| (display.bounds(), display.name()))
                });
                // Stable format: script/ui-test parses it.
                if let Some((b, name)) = bounds {
                    log::info!(
                        "panel ready: display={} x={} y={} w={} h={} output={}",
                        u64::from(id),
                        f32::from(b.origin.x),
                        f32::from(b.origin.y),
                        f32::from(b.size.width),
                        f32::from(b.size.height),
                        name.as_deref().unwrap_or("?"),
                    );
                }
                splash::desktop_ready();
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
