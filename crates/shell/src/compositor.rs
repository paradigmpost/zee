//! The shell's view of the compositor: a [`Snapshot`] kept current from the
//! backend's events, as an app-wide entity panels observe.

use std::sync::Arc;

use gpui::{App, AppContext as _, Entity, Global};
use zee_core::{CompositorBackend, Event, Request, Snapshot};

pub struct Compositor {
    snapshot: Snapshot,
    backend: Option<Arc<dyn CompositorBackend>>,
}

struct GlobalCompositor(Entity<Compositor>);

impl Global for GlobalCompositor {}

impl Compositor {
    /// Connects to the compositor's backend, if zee has one for it, and keeps
    /// the snapshot current. Without one, the snapshot just stays empty.
    pub fn init(cx: &mut App) {
        let connection = match zee_backend_kwin::connect() {
            Ok(connection) => Some(connection),
            Err(err) => {
                log::info!("no compositor backend: {err:#}");
                None
            }
        };
        let compositor = cx.new(|_| Compositor {
            snapshot: Snapshot::default(),
            backend: None,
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
        for event in batch {
            self.log(&event);
            self.snapshot.apply(event);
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
            Event::WindowChanged(_) | Event::WindowRemoved(_) => {}
        }
    }
}
