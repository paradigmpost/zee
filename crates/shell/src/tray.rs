//! The panel's tray: pluggable items, each an icon with an optional popover.
//!
//! Built-in applets (quick settings now; volume, Night Light, … later) and,
//! later, StatusNotifierItems all implement [`TrayItem`], so the panel never
//! hard-codes what's in it (plans/0100-system-tray.md §4). Items are app-wide
//! entities: every panel shows the same items, and an item builds its popover
//! for whichever output it was clicked on.

mod quick_settings;

use std::rc::Rc;

use gpui::{
    App, AppContext as _, Context, DisplayId, Entity, Global, SharedString, Subscription, Window,
};
use ui::IconName;

use crate::popover::PopoverContent;

pub trait TrayItem: 'static + Sized {
    /// Stable identifier: element ids, logs and tests use it.
    fn id(&self) -> SharedString;

    fn icon(&self, cx: &App) -> IconName;

    /// Content for this item's popover on `display`, built in the popover's
    /// own window. (Items that act on click without a popover: add when one
    /// needs it.)
    fn popover(
        &mut self,
        display: DisplayId,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> PopoverContent;
}

/// A type-erased [`TrayItem`] entity.
pub trait TrayItemHandle {
    fn id(&self, cx: &App) -> SharedString;
    fn icon(&self, cx: &App) -> IconName;
    fn popover(&self, display: DisplayId, window: &mut Window, cx: &mut App) -> PopoverContent;
    /// Re-renders the observer whenever the item changes.
    fn observe(&self, on_change: Box<dyn Fn(&mut App)>, cx: &mut App) -> Subscription;
}

impl<T: TrayItem> TrayItemHandle for Entity<T> {
    fn id(&self, cx: &App) -> SharedString {
        self.read(cx).id()
    }

    fn icon(&self, cx: &App) -> IconName {
        self.read(cx).icon(cx)
    }

    fn popover(&self, display: DisplayId, window: &mut Window, cx: &mut App) -> PopoverContent {
        self.update(cx, |item, cx| item.popover(display, window, cx))
    }

    fn observe(&self, on_change: Box<dyn Fn(&mut App)>, cx: &mut App) -> Subscription {
        cx.observe(self, move |_, cx| on_change(cx))
    }
}

/// The items every panel shows, in order.
pub struct Tray {
    items: Vec<Rc<dyn TrayItemHandle>>,
}

struct GlobalTray(Entity<Tray>);

impl Global for GlobalTray {}

impl Tray {
    /// Creates the tray with the built-in items.
    pub fn init(cx: &mut App) {
        let quick_settings = cx.new(|_| quick_settings::QuickSettings::default());
        let tray = cx.new(|_| Tray {
            items: vec![Rc::new(quick_settings)],
        });
        cx.set_global(GlobalTray(tray));
    }

    pub fn global(cx: &App) -> Entity<Tray> {
        cx.global::<GlobalTray>().0.clone()
    }

    pub fn items(&self) -> &[Rc<dyn TrayItemHandle>] {
        &self.items
    }
}
