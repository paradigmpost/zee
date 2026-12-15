//! The shell's view of the compositor: a [`Snapshot`] kept current from the
//! backend's events, as an app-wide entity panels observe.

use std::sync::Arc;

use gpui::{App, AppContext as _, Entity, Global};
use zee_core::{CompositorBackend, Event, Request, Snapshot};

pub struct Compositor {
    snapshot: Snapshot,
    backend: Option<Arc<dyn CompositorBackend>>,
    /// Whether the backend has reported Night Light yet: its first report is
    /// logged even if it matches the default.
    night_light_reported: bool,
}

struct GlobalCompositor(Entity<Compositor>);

impl Global for GlobalCompositor {}

impl Compositor {
    /// Connects to the compositor's backend, if zee has one for it, and keeps
    /// the snapshot current. Without one, the snapshot just stays empty.
    pub fn init(cx: &mut App) {
        let connection = zee_backend_kwin::connect()
            .inspect_err(|err| log::info!("not KWin: {err:#}"))
            .or_else(|_| zee_backend_niri::connect())
            .inspect_err(|err| log::info!("no compositor backend: {err:#}"))
            .ok();
        let compositor = cx.new(|_| Compositor {
            snapshot: Snapshot::default(),
            backend: None,
            night_light_reported: false,
        });
        if let Some(connection) = connection {
            log::info!("compositor backend: {}", connection.backend.name());
            compositor.update(cx, |this, _| this.backend = Some(connection.backend.into()));
            let events = connection.events;
            let weak = compositor.downgrade();
            cx.spawn(async move |cx| {
                while let Ok(event) = events.recv().await {
                    // Apply everything already queued, then re-render once.
                    let mut batch = vec![event];
                    while let Ok(event) = events.try_recv() {
                        batch.push(event);
                    }
                    let alive = weak.update(cx, |this, cx| {
                        this.apply(batch);
                        cx.notify();
                    });
                    if alive.is_err() {
                        break;
                    }
                }
            })
            .detach();
        }
        cx.set_global(GlobalCompositor(compositor));
    }

    pub fn global(cx: &App) -> Entity<Compositor> {
        cx.global::<GlobalCompositor>().0.clone()
    }

    pub fn snapshot(&self) -> &Snapshot {
        &self.snapshot
    }

    pub fn request(&self, request: Request) {
        let Some(backend) = &self.backend else {
            return;
        };
        if let Err(err) = backend.request(request.clone()) {
            log::error!("{request:?} failed: {err:#}");
        }
    }

    fn apply(&mut self, batch: Vec<Event>) {
        let focused_before = self.snapshot.focused_window().map(|w| w.title.clone());
        let night_light_before = self.snapshot.night_light.clone();
        let mut night_light_first_report = false;
        for event in batch {
            if matches!(event, Event::NightLightChanged(_)) && !self.night_light_reported {
                self.night_light_reported = true;
                night_light_first_report = true;
            }
            self.log(&event);
            self.snapshot.apply(event);
        }
        let night_light = &self.snapshot.night_light;
        // Temperatures move continuously during transitions: not logged.
        let state = |n: &zee_core::NightLight| (n.available, n.on, n.active);
        if night_light_first_report || state(night_light) != state(&night_light_before) {
            log::info!(
                "night light: available={} on={} active={} target={}K",
                night_light.available,
                night_light.on,
                night_light.active,
                night_light.target_temperature
            );
        }
        let focused = self.snapshot.focused_window().map(|w| w.title.clone());
        if focused != focused_before {
            match &focused {
                Some(title) => log::info!("focused window: title={title:?}"),
                None => log::info!("focused window: none"),
            }
        }
    }

    /// Stable formats: tests/ui scenarios match on them.
    fn log(&self, event: &Event) {
        match event {
            Event::WorkspaceChanged(ws) => log::info!(
                "workspace: id={} name={:?} position={} active={}",
                ws.id,
                ws.name,
                ws.position,
                ws.active
            ),
            Event::WorkspaceRemoved(id) => log::info!("workspace removed: id={id}"),
            Event::WindowChanged(_) | Event::WindowRemoved(_) | Event::NightLightChanged(_) => {}
        }
    }
}
