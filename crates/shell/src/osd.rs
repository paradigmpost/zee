//! On-screen displays (plans/0001 §3): volume, brightness and other short
//! notices, as a pill at the bottom of the focused output that hides itself.
//!
//! zee shows them for its own changes (`audio.rs`), and serves Plasma's OSD
//! service so Plasma's daemons show theirs through zee: PowerDevil sends
//! screen and keyboard brightness there, to `org.kde.osdService` at
//! `/org/kde/osdService` on the bus name `org.kde.plasmashell`. plasmashell
//! never runs in a zee session, so zee takes that name; if it's taken (a
//! plasmashell after all), zee doesn't serve it.

use std::time::Duration;

use gpui::{
    App, AppContext as _, Bounds, Context, Entity, Global, IntoElement, Render, SharedString, Task,
    WeakEntity, Window, WindowBackgroundAppearance, WindowBounds, WindowHandle, WindowKind,
    WindowOptions,
    layer_shell::{Anchor, KeyboardInteractivity, Layer, LayerShellOptions},
    point, px, size,
};
use ui::{IconName, prelude::*};

use crate::popover::FitToContent;

const BUS_NAME: &str = "org.kde.plasmashell";
const OBJECT_PATH: &str = "/org/kde/osdService";
/// How long an OSD stays after the last change.
const VISIBLE_FOR: Duration = Duration::from_millis(1500);
const WIDTH: f32 = 240.;
/// Above the bottom edge, clear of most docks.
const BOTTOM_MARGIN: f32 = 96.;

#[derive(Clone, Debug, PartialEq)]
enum Content {
    Progress { icon: IconName, percent: u32 },
    Text { icon: IconName, text: SharedString },
}

enum OsdWindow {
    Closed,
    Opening(#[allow(dead_code)] Task<()>),
    Open(WindowHandle<OsdView>),
}

pub struct Osd {
    content: Option<Content>,
    window: OsdWindow,
    hide: Option<Task<()>>,
}

struct GlobalOsd(Entity<Osd>);

impl Global for GlobalOsd {}

pub fn show_progress(icon: IconName, percent: u32, cx: &mut App) {
    show(
        Content::Progress {
            icon,
            percent: percent.min(100),
        },
        cx,
    );
}

pub fn show_text(icon: IconName, text: SharedString, cx: &mut App) {
    show(Content::Text { icon, text }, cx);
}

pub fn hide(cx: &mut App) {
    if let Some(osd) = cx.try_global::<GlobalOsd>().map(|osd| osd.0.clone()) {
        osd.update(cx, |osd, cx| osd.close(cx));
    }
}

fn show(content: Content, cx: &mut App) {
    let Some(osd) = cx.try_global::<GlobalOsd>().map(|osd| osd.0.clone()) else {
        return;
    };
    // Stable format: tests/ui/osd.sh matches on it.
    match &content {
        Content::Progress { icon, percent } => {
            log::info!("osd: progress icon={icon:?} percent={percent}")
        }
        Content::Text { icon, text } => log::info!("osd: text icon={icon:?} text={text:?}"),
    }
    osd.update(cx, |osd, cx| osd.show(content, cx));
}

impl Osd {
    fn show(&mut self, content: Content, cx: &mut Context<Self>) {
        self.content = Some(content);
        cx.notify();
        if matches!(self.window, OsdWindow::Closed) {
            self.open_window(cx);
        }
        self.hide = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(VISIBLE_FOR).await;
            this.update(cx, |this, cx| this.close(cx)).ok();
        }));
    }

    fn close(&mut self, cx: &mut Context<Self>) {
        self.hide = None;
        if self.content.take().is_some() {
            log::info!("osd: hidden");
        }
        if let OsdWindow::Open(handle) = std::mem::replace(&mut self.window, OsdWindow::Closed) {
            handle
                .update(cx, |_, window, _| window.remove_window())
                .ok();
        }
        // An opening window closes itself once open (see open_window).
    }

    fn open_window(&mut self, cx: &mut Context<Self>) {
        let options = WindowOptions {
            titlebar: None,
            // No display: the compositor puts it on the focused output.
            display_id: None,
            window_bounds: Some(WindowBounds::Windowed(Bounds {
                origin: point(px(0.), px(0.)),
                size: FitToContent::outer_size(size(px(WIDTH), px(48.))),
            })),
            app_id: Some("zee".to_string()),
            window_background: WindowBackgroundAppearance::Transparent,
            kind: WindowKind::LayerShell(LayerShellOptions {
                namespace: "zee-osd".to_string(),
                layer: Layer::Overlay,
                anchor: Anchor::BOTTOM,
                exclusive_zone: None,
                margin: Some((px(0.), px(0.), px(BOTTOM_MARGIN), px(0.))),
                keyboard_interactivity: KeyboardInteractivity::None,
                ..Default::default()
            }),
            ..Default::default()
        };
        let model = cx.entity().downgrade();
        let open = cx.open_window(options, move |_, cx| {
            cx.new(|cx| OsdView {
                _observe: model
                    .upgrade()
                    .map(|model| cx.observe(&model, |_, _, cx| cx.notify())),
                model,
                fit: FitToContent::new(),
            })
        });
        self.window = OsdWindow::Opening(cx.spawn(async move |this, cx| {
            let result = open.await;
            this.update(cx, |this, cx| match result {
                Ok(handle) => {
                    this.window = OsdWindow::Open(handle);
                    if this.content.is_none() {
                        // Hidden again while it was opening.
                        this.close(cx);
                    }
                }
                Err(err) => {
                    log::error!("can't open the OSD: {err:#}");
                    this.window = OsdWindow::Closed;
                }
            })
            .ok();
        }));
    }
}

struct OsdView {
    model: WeakEntity<Osd>,
    fit: FitToContent,
    _observe: Option<gpui::Subscription>,
}

impl Render for OsdView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let content = self
            .model
            .upgrade()
            .and_then(|model| model.read(cx).content.clone());
        let colors = cx.theme().colors();
        let pill = h_flex()
            .w(px(WIDTH))
            .h(px(40.))
            .px_3()
            .gap_3()
            .rounded_lg()
            .border_1()
            .border_color(colors.border_variant)
            .bg(colors.elevated_surface_background)
            .shadow_md();
        let pill = match content {
            None => pill,
            Some(Content::Progress { icon, percent }) => pill
                .child(Icon::new(icon).size(IconSize::Medium).color(Color::Muted))
                .child(
                    div()
                        .flex_1()
                        .h(px(4.))
                        .rounded_full()
                        .bg(colors.element_background)
                        .child(
                            div()
                                .h_full()
                                .rounded_full()
                                .bg(colors.text)
                                .w(relative(percent as f32 / 100.)),
                        ),
                )
                .child(
                    div()
                        .w(px(36.))
                        .flex()
                        .justify_end()
                        .child(Label::new(format!("{percent}%")).color(Color::Muted)),
                ),
            Some(Content::Text { icon, text }) => pill
                .child(Icon::new(icon).size(IconSize::Medium).color(Color::Muted))
                .child(Label::new(text).truncate()),
        };
        self.fit.wrap(pill, window)
    }
}

/// What arrives from Plasma's OSD service, for the UI thread.
enum Request {
    Progress(IconName, i32),
    Text(IconName, String),
    Hide,
}

struct Service {
    requests: async_channel::Sender<Request>,
}

impl Service {
    fn send(&self, request: Request) {
        self.requests.try_send(request).ok();
    }

    fn toggle(&self, icon: IconName, what: &str, on: bool) {
        let state = if on { "on" } else { "off" };
        self.send(Request::Text(icon, format!("{what} {state}")));
    }
}

/// The parts of plasmashell's `org.kde.osdService` (plasma-workspace
/// `shell/osd.h`) that Plasma's daemons call. Method names are its own.
/// Volume isn't here: plasma-pa lives in plasmashell, and zee handles volume
/// itself.
#[zbus::interface(name = "org.kde.osdService")]
impl Service {
    #[zbus(name = "brightnessChanged")]
    fn brightness_changed(&self, percent: i32) {
        self.send(Request::Progress(IconName::Screen, percent));
    }

    /// PowerDevil 6.8, per display; one display at a time, so the label goes.
    #[zbus(name = "screenBrightnessChanged")]
    fn screen_brightness_changed(
        &self,
        percent: i32,
        _display_id: String,
        _display_label: String,
        _priority: i32,
        _screen_rect: (i32, i32, i32, i32),
    ) {
        self.send(Request::Progress(IconName::Screen, percent));
    }

    #[zbus(name = "keyboardBrightnessChanged")]
    fn keyboard_brightness_changed(&self, percent: i32) {
        self.send(Request::Progress(IconName::Keyboard, percent));
    }

    #[zbus(name = "microphoneVolumeChanged")]
    fn microphone_volume_changed(&self, percent: i32) {
        self.send(Request::Progress(IconName::Mic, percent));
    }

    #[zbus(name = "kbdLayoutChanged")]
    fn kbd_layout_changed(&self, layout: String) {
        self.send(Request::Text(IconName::Keyboard, layout));
    }

    #[zbus(name = "touchpadEnabledChanged")]
    fn touchpad_enabled_changed(&self, on: bool) {
        self.toggle(IconName::Info, "Touchpad", on);
    }

    #[zbus(name = "wifiEnabledChanged")]
    fn wifi_enabled_changed(&self, on: bool) {
        self.toggle(IconName::Info, "Wi-Fi", on);
    }

    #[zbus(name = "bluetoothEnabledChanged")]
    fn bluetooth_enabled_changed(&self, on: bool) {
        self.toggle(IconName::Info, "Bluetooth", on);
    }

    #[zbus(name = "wwanEnabledChanged")]
    fn wwan_enabled_changed(&self, on: bool) {
        self.toggle(IconName::Info, "Mobile broadband", on);
    }

    #[zbus(name = "virtualKeyboardEnabledChanged")]
    fn virtual_keyboard_enabled_changed(&self, on: bool) {
        self.toggle(IconName::Keyboard, "Virtual keyboard", on);
    }

    #[zbus(name = "powerManagementInhibitedChanged")]
    fn power_management_inhibited_changed(&self, inhibited: bool) {
        let text = if inhibited {
            "Sleep and screen locking blocked"
        } else {
            "Sleep and screen locking unblocked"
        };
        self.send(Request::Text(IconName::Power, text.into()));
    }

    #[zbus(name = "powerProfileChanged")]
    fn power_profile_changed(&self, profile: String) {
        self.send(Request::Text(
            IconName::Power,
            format!("Power profile: {profile}"),
        ));
    }

    /// `icon` is a freedesktop icon name, which zee doesn't draw.
    #[zbus(name = "showText")]
    fn show_text(&self, _icon: String, text: String) {
        self.send(Request::Text(IconName::Info, text));
    }

    #[zbus(name = "hide")]
    fn hide(&self) {
        self.send(Request::Hide);
    }
}

/// Keeps the bus connection (and with it the name) alive.
struct Server(#[allow(dead_code)] zbus::blocking::Connection);

impl Global for Server {}

pub fn init(cx: &mut App) {
    let osd = cx.new(|_| Osd {
        content: None,
        window: OsdWindow::Closed,
        hide: None,
    });
    cx.set_global(GlobalOsd(osd));

    let (requests, incoming) = async_channel::unbounded();
    let connection = zbus::blocking::connection::Builder::session()
        .and_then(|builder| builder.serve_at(OBJECT_PATH, Service { requests }))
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
            log::info!("serving Plasma's OSD service as {BUS_NAME}");
            cx.set_global(Server(connection));
        }
        Ok(_) | Err(zbus::Error::NameTaken) => {
            log::info!("osd: {BUS_NAME} is taken (plasmashell?); not serving");
            return;
        }
        Err(err) => {
            log::error!("can't serve Plasma's OSD service: {err}");
            return;
        }
    }
    cx.spawn(async move |cx| {
        while let Ok(request) = incoming.recv().await {
            cx.update(|cx| match request {
                Request::Progress(icon, percent) => {
                    show_progress(icon, percent.clamp(0, 100) as u32, cx)
                }
                Request::Text(icon, text) => show_text(icon, text.into(), cx),
                Request::Hide => hide(cx),
            });
        }
    })
    .detach();
}
