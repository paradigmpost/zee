//! Notifications: zee as the `org.freedesktop.Notifications` server, with
//! popup cards stacked in the top-right corner (plans/0300-notifications.md).
//!
//! zee takes the bus name only when nobody owns it: in a normal Plasma
//! session `plasmashell` keeps it, and zee logs that it isn't serving.
//! Not yet: history, Do Not Disturb (both with the tray, plans/0100),
//! `image-data` hints, inline replies.
//!
//! Stable log lines (tests/ui/notifications.sh matches on them):
//! - `notification: id=N app="…" summary="…" urgency=U timeout=Tms|never`
//! - `notification action: id=N key=K`
//! - `notification closed: id=N reason=R` (1 expired, 2 dismissed, 3 closed by a call)

use std::{
    collections::HashMap,
    path::PathBuf,
    sync::{
        Arc,
        atomic::{AtomicU32, Ordering},
    },
    time::{Duration, Instant},
};

use gpui::{
    App, AppContext as _, Bounds, Context, Entity, Global, MouseButton, Task, WeakEntity, Window,
    WindowBackgroundAppearance, WindowBounds, WindowHandle, WindowKind, WindowOptions,
    layer_shell::{Anchor, KeyboardInteractivity, Layer, LayerShellOptions},
    point, px, size,
};
use ui::{IconButton, prelude::*};
use zbus::zvariant::OwnedValue;

use crate::{
    app_icons::{self, AppIcons},
    commands,
    popover::FitToContent,
};

const BUS_NAME: &str = "org.freedesktop.Notifications";
const OBJECT_PATH: &str = "/org/freedesktop/Notifications";
const CARD_WIDTH: f32 = 360.;
const MAX_VISIBLE: usize = 5;
const MAX_BODY_CHARS: usize = 400;

/// Why a notification closed, as the spec numbers it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CloseReason {
    Expired = 1,
    Dismissed = 2,
    Closed = 3,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Urgency {
    Low,
    Normal,
    Critical,
}

impl Urgency {
    fn from_hint(value: Option<u8>) -> Self {
        match value {
            Some(0) => Self::Low,
            Some(2) => Self::Critical,
            _ => Self::Normal,
        }
    }
}

/// How long a notification stays up: `expire_timeout` as sent (-1: server
/// default, 0: never), with critical ones never expiring on their own.
pub fn timeout(expire_timeout: i32, urgency: Urgency) -> Option<Duration> {
    match (expire_timeout, urgency) {
        (0, _) | (_, Urgency::Critical) => None,
        (ms, _) if ms > 0 => Some(Duration::from_millis(ms as u64)),
        (_, Urgency::Low) => Some(Duration::from_secs(5)),
        _ => Some(Duration::from_secs(8)),
    }
}

/// The body as plain text: we advertise `body-markup`, so apps may send
/// `<b>`, `<i>`, `<a href>`… We drop tags and decode entities.
pub fn plain_body(markup: &str) -> String {
    let mut text = String::with_capacity(markup.len());
    let mut in_tag = false;
    for ch in markup.chars() {
        match ch {
            '<' => in_tag = true,
            '>' if in_tag => in_tag = false,
            _ if !in_tag => text.push(ch),
            _ => {}
        }
    }
    let text = text
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&apos;", "'")
        .replace("&#39;", "'")
        .replace("&amp;", "&");
    let text = text.trim();
    match text.char_indices().nth(MAX_BODY_CHARS) {
        Some((cut, _)) => format!("{}…", &text[..cut]),
        None => text.to_string(),
    }
}

/// A notification as it arrives from the bus.
struct Incoming {
    id: u32,
    app_name: String,
    summary: String,
    body: String,
    actions: Vec<(String, String)>,
    urgency: Urgency,
    timeout: Option<Duration>,
    /// From `app_icon` or the `image-path` hint, resolved on the bus thread.
    icon: Option<PathBuf>,
    desktop_entry: Option<String>,
    resident: bool,
}

enum Event {
    Notify(Incoming),
    Close(u32),
}

struct Interface {
    events: async_channel::Sender<Event>,
    next_id: Arc<AtomicU32>,
}

fn hint_str(hints: &HashMap<String, OwnedValue>, key: &str) -> Option<String> {
    let value: &str = hints.get(key)?.downcast_ref().ok()?;
    Some(value.to_string()).filter(|value| !value.is_empty())
}

fn icon_path(icon: &str) -> Option<PathBuf> {
    let icon = icon.strip_prefix("file://").unwrap_or(icon);
    (!icon.is_empty())
        .then(|| app_icons::lookup(icon))
        .flatten()
}

#[zbus::interface(name = "org.freedesktop.Notifications")]
impl Interface {
    fn get_capabilities(&self) -> Vec<&'static str> {
        vec!["body", "body-markup", "actions", "icon-static"]
    }

    #[allow(clippy::too_many_arguments)]
    async fn notify(
        &self,
        app_name: String,
        replaces_id: u32,
        app_icon: String,
        summary: String,
        body: String,
        actions: Vec<String>,
        hints: HashMap<String, OwnedValue>,
        expire_timeout: i32,
    ) -> u32 {
        let id = if replaces_id != 0 {
            replaces_id
        } else {
            self.next_id.fetch_add(1, Ordering::Relaxed)
        };
        let urgency = Urgency::from_hint(
            hints
                .get("urgency")
                .and_then(|value| value.downcast_ref::<u8>().ok()),
        );
        let resident = hints
            .get("resident")
            .and_then(|value| value.downcast_ref::<bool>().ok())
            .unwrap_or(false);
        let icon = icon_path(&app_icon)
            .or_else(|| hint_str(&hints, "image-path").and_then(|path| icon_path(&path)))
            .or_else(|| hint_str(&hints, "image_path").and_then(|path| icon_path(&path)));
        let actions = actions
            .as_chunks::<2>()
            .0
            .iter()
            .map(|[key, label]| (key.clone(), label.clone()))
            .collect();
        let incoming = Incoming {
            id,
            app_name,
            summary,
            body: plain_body(&body),
            actions,
            urgency,
            timeout: timeout(expire_timeout, urgency),
            icon,
            desktop_entry: hint_str(&hints, "desktop-entry"),
            resident,
        };
        self.events.send(Event::Notify(incoming)).await.ok();
        id
    }

    async fn close_notification(&self, id: u32) {
        self.events.send(Event::Close(id)).await.ok();
    }

    fn get_server_information(&self) -> (String, String, String, String) {
        (
            "zee".into(),
            "paradigmpost".into(),
            env!("CARGO_PKG_VERSION").into(),
            "1.2".into(),
        )
    }
}

/// Serves notifications if the name is free. Registers `notifications-clear`.
pub fn init(cx: &mut App) {
    let notifications = cx.new(|_| Notifications::default());
    cx.set_global(GlobalNotifications(notifications.clone()));
    commands::register(
        "notifications-clear",
        |cx| {
            let notifications = cx.global::<GlobalNotifications>().0.clone();
            notifications.update(cx, |this, cx| this.clear(cx));
        },
        cx,
    );

    let (events, incoming) = async_channel::unbounded();
    let interface = Interface {
        events,
        next_id: Arc::new(AtomicU32::new(1)),
    };
    let connection = zbus::blocking::connection::Builder::session()
        .and_then(|builder| builder.serve_at(OBJECT_PATH, interface))
        .and_then(|builder| builder.build())
        .and_then(|connection| {
            let reply = connection.request_name_with_flags(
                BUS_NAME,
                zbus::fdo::RequestNameFlags::DoNotQueue.into(),
            )?;
            Ok((connection, reply))
        });
    match connection {
        Ok((connection, zbus::fdo::RequestNameReply::PrimaryOwner)) => {
            log::info!("serving notifications as {BUS_NAME}");
            let signals = signal_thread(connection);
            notifications.update(cx, |this, _| this.signals = Some(signals));
        }
        Ok(_) | Err(zbus::Error::NameTaken) => {
            log::info!("notifications: {BUS_NAME} is taken; not serving");
            return;
        }
        Err(err) => {
            log::error!("can't serve notifications on the session bus: {err}");
            return;
        }
    }
    cx.spawn(async move |cx| {
        while let Ok(event) = incoming.recv().await {
            notifications.update(cx, |this, cx| match event {
                Event::Notify(incoming) => this.add(incoming, cx),
                Event::Close(id) => this.close(id, CloseReason::Closed, cx),
            });
        }
    })
    .detach();
}

struct GlobalNotifications(Entity<Notifications>);

impl Global for GlobalNotifications {}

struct Item {
    id: u32,
    app_name: SharedString,
    summary: SharedString,
    body: SharedString,
    actions: Vec<(String, String)>,
    icon: Option<PathBuf>,
    urgency: Urgency,
    resident: bool,
    /// Time left, and since when it's been running (`None`: paused, hovered).
    remaining: Option<Duration>,
    running_since: Option<Instant>,
}

impl Item {
    fn expired(&self, now: Instant) -> bool {
        match (self.remaining, self.running_since) {
            (Some(remaining), Some(since)) => now.duration_since(since) >= remaining,
            _ => false,
        }
    }

    fn pause(&mut self, now: Instant) {
        if let (Some(remaining), Some(since)) = (self.remaining, self.running_since.take()) {
            self.remaining = Some(remaining.saturating_sub(now.duration_since(since)));
        }
    }

    fn resume(&mut self, now: Instant) {
        if self.remaining.is_some() && self.running_since.is_none() {
            // A little grace after the pointer leaves.
            self.remaining = self.remaining.map(|left| left.max(Duration::from_secs(2)));
            self.running_since = Some(now);
        }
    }
}

enum Signal {
    Closed(u32, u32),
    ActionInvoked(u32, String),
}

/// Sends queued signals until zee exits; owns the connection (and the name).
fn signal_thread(bus: zbus::blocking::Connection) -> std::sync::mpsc::Sender<Signal> {
    let (sender, signals) = std::sync::mpsc::channel();
    std::thread::Builder::new()
        .name("zee-notify".into())
        .spawn(move || {
            for signal in signals {
                let emitted = match &signal {
                    Signal::Closed(id, reason) => bus.emit_signal(
                        None::<zbus::names::BusName>,
                        OBJECT_PATH,
                        BUS_NAME,
                        "NotificationClosed",
                        &(*id, *reason),
                    ),
                    Signal::ActionInvoked(id, key) => bus.emit_signal(
                        None::<zbus::names::BusName>,
                        OBJECT_PATH,
                        BUS_NAME,
                        "ActionInvoked",
                        &(*id, key.as_str()),
                    ),
                };
                if let Err(err) = emitted {
                    log::warn!("notifications: can't emit a signal: {err}");
                }
            }
        })
        .expect("spawn the notification signal thread");
    sender
}

enum StackWindow {
    Closed,
    Opening(#[allow(dead_code)] Task<()>),
    Open(WindowHandle<Stack>),
}

pub struct Notifications {
    /// Newest first.
    items: Vec<Item>,
    window: StackWindow,
    signals: Option<std::sync::mpsc::Sender<Signal>>,
    ticker: Option<Task<()>>,
}

impl Default for Notifications {
    fn default() -> Self {
        Self {
            items: Vec::new(),
            window: StackWindow::Closed,
            signals: None,
            ticker: None,
        }
    }
}

impl Notifications {
    fn add(&mut self, incoming: Incoming, cx: &mut Context<Self>) {
        let Incoming {
            id,
            app_name,
            summary,
            body,
            actions,
            urgency,
            timeout,
            icon,
            desktop_entry,
            resident,
        } = incoming;
        log::info!(
            "notification: id={id} app={app_name:?} summary={summary:?} urgency={} timeout={}",
            urgency as u8,
            timeout.map_or("never".into(), |t| format!("{}ms", t.as_millis())),
        );
        let icon = icon
            .or_else(|| desktop_entry.and_then(|entry| AppIcons::for_app_id(&entry, cx)))
            .or_else(|| AppIcons::for_app_id(&app_name, cx));
        let item = Item {
            id,
            app_name: app_name.into(),
            summary: summary.into(),
            body: body.into(),
            actions,
            icon,
            urgency,
            resident,
            remaining: timeout,
            running_since: Some(Instant::now()),
        };
        // `replaces_id`: update in place, keeping its spot.
        match self.items.iter_mut().find(|existing| existing.id == id) {
            Some(existing) => *existing = item,
            None => self.items.insert(0, item),
        }
        self.sync(cx);
    }

    fn close(&mut self, id: u32, reason: CloseReason, cx: &mut Context<Self>) {
        let Some(ix) = self.items.iter().position(|item| item.id == id) else {
            return;
        };
        self.items.remove(ix);
        log::info!("notification closed: id={id} reason={}", reason as u32);
        self.emit(Signal::Closed(id, reason as u32));
        self.sync(cx);
    }

    fn clear(&mut self, cx: &mut Context<Self>) {
        let ids: Vec<u32> = self.items.iter().map(|item| item.id).collect();
        for id in ids {
            self.close(id, CloseReason::Dismissed, cx);
        }
    }

    /// The card was clicked: its default action if it has one, then it closes.
    fn activate(&mut self, id: u32, key: Option<String>, cx: &mut Context<Self>) {
        let Some(item) = self.items.iter().find(|item| item.id == id) else {
            return;
        };
        let key = key.or_else(|| {
            item.actions
                .iter()
                .any(|(key, _)| key == "default")
                .then(|| "default".to_string())
        });
        let resident = item.resident;
        if let Some(key) = &key {
            log::info!("notification action: id={id} key={key}");
            self.emit(Signal::ActionInvoked(id, key.clone()));
        }
        if !(resident && key.is_some()) {
            self.close(id, CloseReason::Dismissed, cx);
        }
    }

    fn set_hovered(&mut self, id: u32, hovered: bool, cx: &mut Context<Self>) {
        let now = Instant::now();
        if let Some(item) = self.items.iter_mut().find(|item| item.id == id) {
            if hovered {
                item.pause(now);
            } else {
                item.resume(now);
            }
        }
        cx.notify();
    }

    /// Queues a signal. One thread sends them all, in order: apps stop
    /// listening at `NotificationClosed`, so `ActionInvoked` must come first.
    fn emit(&self, signal: Signal) {
        if let Some(signals) = &self.signals {
            signals.send(signal).ok();
        }
    }

    /// Opens or closes the stack window to match, and runs the expiry ticker
    /// while anything can expire.
    fn sync(&mut self, cx: &mut Context<Self>) {
        cx.notify();
        if self.items.is_empty() {
            if let StackWindow::Open(handle) =
                std::mem::replace(&mut self.window, StackWindow::Closed)
            {
                handle
                    .update(cx, |_, window, _| window.remove_window())
                    .ok();
            }
            // An opening window is closed when it finishes opening.
        } else if matches!(self.window, StackWindow::Closed) {
            self.open_window(cx);
        }
        let expiring = self.items.iter().any(|item| item.remaining.is_some());
        if !expiring {
            self.ticker = None;
        } else if self.ticker.is_none() {
            self.ticker = Some(cx.spawn(async move |this, cx| {
                loop {
                    cx.background_executor()
                        .timer(Duration::from_millis(200))
                        .await;
                    let alive = this.update(cx, |this, cx| {
                        let now = Instant::now();
                        let expired: Vec<u32> = this
                            .items
                            .iter()
                            .filter(|item| item.expired(now))
                            .map(|item| item.id)
                            .collect();
                        for id in expired {
                            this.close(id, CloseReason::Expired, cx);
                        }
                        this.items.iter().any(|item| item.remaining.is_some())
                    });
                    if !matches!(alive, Ok(true)) {
                        break;
                    }
                }
                this.update(cx, |this, _| this.ticker = None).ok();
            }));
        }
    }

    fn open_window(&mut self, cx: &mut Context<Self>) {
        let options = WindowOptions {
            titlebar: None,
            // No display: the compositor puts it on the focused output.
            display_id: None,
            window_bounds: Some(WindowBounds::Windowed(Bounds {
                origin: point(px(0.), px(0.)),
                size: FitToContent::outer_size(size(px(CARD_WIDTH), px(96.))),
            })),
            app_id: Some("zee".to_string()),
            window_background: WindowBackgroundAppearance::Transparent,
            kind: WindowKind::LayerShell(LayerShellOptions {
                namespace: "zee-notifications".to_string(),
                layer: Layer::Overlay,
                anchor: Anchor::TOP | Anchor::RIGHT,
                // Zero: below the panel's exclusive zone.
                exclusive_zone: None,
                margin: Some((px(4.), px(4.), px(0.), px(0.))),
                keyboard_interactivity: KeyboardInteractivity::None,
                ..Default::default()
            }),
            ..Default::default()
        };
        let model = cx.entity().downgrade();
        let open = cx.open_window(options, move |_, cx| {
            cx.new(|cx| Stack {
                _observe: model
                    .upgrade()
                    .map(|model| cx.observe(&model, |_, _, cx| cx.notify())),
                model,
                fit: FitToContent::new(),
            })
        });
        self.window = StackWindow::Opening(cx.spawn(async move |this, cx| {
            let result = open.await;
            this.update(cx, |this, cx| match result {
                Ok(handle) => {
                    this.window = StackWindow::Open(handle);
                    if this.items.is_empty() {
                        this.sync(cx);
                    } else {
                        // Render the stack with what's arrived meanwhile.
                        handle.update(cx, |_, _, cx| cx.notify()).ok();
                    }
                }
                Err(err) => {
                    log::error!("can't open the notification stack: {err:#}");
                    this.window = StackWindow::Closed;
                }
            })
            .ok();
        }));
    }
}

/// The window's view: the newest cards, top to bottom.
struct Stack {
    model: WeakEntity<Notifications>,
    fit: FitToContent,
    _observe: Option<gpui::Subscription>,
}

impl Render for Stack {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let Some(model) = self.model.upgrade() else {
            return div().into_any_element();
        };
        let cards: Vec<AnyElement> = model
            .read(cx)
            .items
            .iter()
            .take(MAX_VISIBLE)
            .map(|item| render_card(item, &model, cx))
            .collect();
        let content = v_flex().w(px(CARD_WIDTH)).gap_2().children(cards);
        self.fit.wrap(content, window)
    }
}

fn render_card(item: &Item, model: &Entity<Notifications>, cx: &App) -> AnyElement {
    let id = item.id;
    let on_model = |f: fn(&mut Notifications, u32, &mut Context<Notifications>)| {
        let model = model.downgrade();
        move |cx: &mut App| {
            model.update(cx, |this, cx| f(this, id, cx)).ok();
        }
    };
    let dismiss = on_model(|this, id, cx| this.close(id, CloseReason::Dismissed, cx));
    let activate = on_model(|this, id, cx| this.activate(id, None, cx));
    let hover_model = model.downgrade();

    let buttons: Vec<AnyElement> = item
        .actions
        .iter()
        .filter(|(key, _)| key != "default")
        .enumerate()
        .map(|(ix, (key, label))| {
            let model = model.downgrade();
            let key = key.clone();
            Button::new(
                SharedString::from(format!("action-{id}-{ix}")),
                label.clone(),
            )
            .style(ButtonStyle::Filled)
            .on_click(move |_, _, cx| {
                cx.stop_propagation();
                let key = key.clone();
                model
                    .update(cx, |this, cx| this.activate(id, Some(key), cx))
                    .ok();
            })
            .into_any_element()
        })
        .collect();

    v_flex()
        .id(SharedString::from(format!("notification-{id}")))
        .w_full()
        .p_3()
        .gap_2()
        .elevation_3(cx)
        .when(item.urgency == Urgency::Critical, |card| {
            card.border_color(cx.theme().status().error_border)
        })
        .cursor_pointer()
        .on_hover(move |hovered, _, cx| {
            let hovered = *hovered;
            hover_model
                .update(cx, |this, cx| this.set_hovered(id, hovered, cx))
                .ok();
        })
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .on_click(move |_, _, cx| activate(cx))
        .child(
            h_flex()
                .items_start()
                .gap_3()
                .child(app_icons::app_icon(item.icon.clone(), px(32.)))
                .child(
                    v_flex()
                        .flex_1()
                        .min_w_0()
                        .gap_0p5()
                        .when(!item.app_name.is_empty(), |col| {
                            col.child(
                                Label::new(item.app_name.clone())
                                    .size(LabelSize::XSmall)
                                    .color(Color::Muted)
                                    .truncate(),
                            )
                        })
                        .child(Label::new(item.summary.clone()).weight(gpui::FontWeight::MEDIUM))
                        .when(!item.body.is_empty(), |col| {
                            col.child(
                                Label::new(item.body.clone())
                                    .size(LabelSize::Small)
                                    .color(Color::Muted),
                            )
                        }),
                )
                .child(
                    IconButton::new(SharedString::from(format!("close-{id}")), IconName::Close)
                        .icon_size(IconSize::Small)
                        .on_click(move |_, _, cx| {
                            cx.stop_propagation();
                            dismiss(cx);
                        }),
                ),
        )
        .when(!buttons.is_empty(), |card| {
            card.child(h_flex().justify_end().gap_1().children(buttons))
        })
        .into_any_element()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bodies_lose_markup_and_keep_text() {
        assert_eq!(
            plain_body("<b>Bold</b> &amp; <a href=\"x\">link</a> 1 &lt; 2"),
            "Bold & link 1 < 2"
        );
        assert_eq!(plain_body("  plain  "), "plain");
        let long = "x".repeat(MAX_BODY_CHARS + 10);
        assert_eq!(plain_body(&long).chars().count(), MAX_BODY_CHARS + 1);
    }

    #[test]
    fn timeouts_follow_the_spec_and_urgency() {
        assert_eq!(timeout(-1, Urgency::Normal), Some(Duration::from_secs(8)));
        assert_eq!(timeout(-1, Urgency::Low), Some(Duration::from_secs(5)));
        assert_eq!(
            timeout(1500, Urgency::Normal),
            Some(Duration::from_millis(1500))
        );
        assert_eq!(timeout(0, Urgency::Normal), None);
        assert_eq!(timeout(1500, Urgency::Critical), None);
    }

    #[test]
    fn hovering_pauses_the_timeout() {
        let start = Instant::now();
        let mut item = Item {
            id: 1,
            app_name: "".into(),
            summary: "".into(),
            body: "".into(),
            actions: vec![],
            icon: None,
            urgency: Urgency::Normal,
            resident: false,
            remaining: Some(Duration::from_secs(5)),
            running_since: Some(start),
        };
        item.pause(start + Duration::from_secs(4));
        assert!(!item.expired(start + Duration::from_secs(60)));
        item.resume(start + Duration::from_secs(60));
        // One second was left; the grace period stretches it to two.
        assert!(!item.expired(start + Duration::from_millis(61_500)));
        assert!(item.expired(start + Duration::from_secs(62)));
    }
}
