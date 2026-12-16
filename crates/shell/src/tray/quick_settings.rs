//! Quick settings: the gear. Night Light and the power actions are real; the
//! other entries are placeholders until their applets
//! (plans/0100-system-tray.md) land.
//!
//! Log out, restart and shut down ask first: the menu rebuilds itself into a
//! confirmation ("Restart now?") in the same popover.

use std::{cell::Cell, cell::RefCell, rc::Rc};

use gpui::{App, Context, DismissEvent, DisplayId, SharedString, WeakEntity, Window};
use ui::{ContextMenu, IconName, IconPosition};
use zee_core::Request;

use super::TrayItem;
use crate::{
    compositor::Compositor,
    popover::{self, PopoverContent},
    power::{self, Action},
};

#[derive(Default)]
pub struct QuickSettings;

/// The menu's own handle, for entries that rebuild or close it.
#[derive(Clone, Default)]
struct MenuHandle(Rc<RefCell<Option<WeakEntity<ContextMenu>>>>);

impl MenuHandle {
    /// Runs `f` on the menu after the current event: entries run while the
    /// menu is being updated, so it can't be updated from inside them.
    fn defer(
        &self,
        window: &mut Window,
        cx: &mut App,
        f: impl FnOnce(&mut ContextMenu, &mut Window, &mut Context<ContextMenu>) + 'static,
    ) {
        let Some(menu) = self.0.borrow().as_ref().and_then(|menu| menu.upgrade()) else {
            return;
        };
        window.defer(cx, move |window, cx| {
            menu.update(cx, |menu, cx| f(menu, window, cx));
        });
    }

    fn close(&self, window: &mut Window, cx: &mut App) {
        self.defer(window, cx, |_, _, cx| cx.emit(DismissEvent));
    }

    /// Rebuilds the menu; `select_first`: put the keyboard selection on the
    /// first row (otherwise it stays on the nearest row to where it was).
    fn rebuild(&self, select_first: bool, window: &mut Window, cx: &mut App) {
        self.defer(window, cx, move |menu, window, cx| {
            menu.rebuild(window, cx);
            if select_first {
                menu.select_first(&menu::SelectFirst, window, cx);
            }
        });
    }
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
        let max_height = popover::max_height(display, cx);
        let handle = MenuHandle::default();
        // The action waiting for confirmation, if any.
        let pending: Rc<Cell<Option<Action>>> = Rc::default();
        let menu = ContextMenu::build_persistent(window, cx, {
            let handle = handle.clone();
            move |menu, _, cx| {
                let menu = menu.max_height(max_height).keep_open_on_confirm(true);
                match pending.get() {
                    Some(action) => confirmation(menu, action, &pending, &handle),
                    None => {
                        let night_light = Compositor::global(cx)
                            .read(cx)
                            .snapshot()
                            .night_light
                            .clone();
                        main_menu(menu, display, night_light, &pending, &handle)
                    }
                }
            }
        });
        *handle.0.borrow_mut() = Some(menu.downgrade());
        PopoverContent::new(menu, cx)
    }
}

fn main_menu(
    menu: ContextMenu,
    display: DisplayId,
    night_light: zee_core::NightLight,
    pending: &Rc<Cell<Option<Action>>>,
    handle: &MenuHandle,
) -> ContextMenu {
    let menu = menu
        .header(format!("Display {}", u64::from(display)))
        .toggleable_entry_disabled_when(
            "Night Light",
            night_light.on,
            !night_light.available,
            IconPosition::Start,
            None,
            {
                let handle = handle.clone();
                move |window, cx| {
                    Compositor::global(cx)
                        .read(cx)
                        .request(Request::SetNightLight(!night_light.on));
                    handle.close(window, cx);
                }
            },
        )
        .separator()
        .entry("Display Configuration…", None, {
            let handle = handle.clone();
            move |window, cx| {
                log::info!("display configuration clicked");
                handle.close(window, cx);
            }
        })
        .entry("Power Profile…", None, {
            let handle = handle.clone();
            move |window, cx| {
                log::info!("power profile clicked");
                handle.close(window, cx);
            }
        })
        .separator();
    Action::ALL.into_iter().fold(menu, |menu, action| {
        let label = if action.confirms() {
            format!("{}…", action.label())
        } else {
            action.label().to_string()
        };
        let (pending, handle) = (pending.clone(), handle.clone());
        menu.entry(label, None, move |window, cx| {
            if action.confirms() {
                // Stable format: tests/ui/power.sh matches on it.
                log::info!("power: confirm {action}?");
                pending.set(Some(action));
                // Enter again confirms; Cancel is the next row.
                handle.rebuild(true, window, cx);
            } else {
                handle.close(window, cx);
                power::run(action, cx);
            }
        })
    })
}

fn confirmation(
    menu: ContextMenu,
    action: Action,
    pending: &Rc<Cell<Option<Action>>>,
    handle: &MenuHandle,
) -> ContextMenu {
    let question = match action {
        Action::LogOut => "Log out now?",
        Action::Restart => "Restart now?",
        _ => "Shut down now?",
    };
    menu.header(question)
        .label("Open apps will be asked to close.")
        .entry(action.label(), None, {
            let handle = handle.clone();
            move |window, cx| {
                handle.close(window, cx);
                power::run(action, cx);
            }
        })
        .entry("Cancel", None, {
            let (pending, handle) = (pending.clone(), handle.clone());
            move |window, cx| {
                log::info!("power: cancelled {action}");
                pending.set(None);
                handle.rebuild(false, window, cx);
            }
        })
}
