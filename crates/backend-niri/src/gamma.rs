//! Night Light by setting gamma ramps through `wlr-gamma-control-unstable-v1`,
//! as gammastep and wlsunset do. Works on any compositor offering it (niri on
//! a TTY; not nested niri, whose winit backend can't change gamma).
//!
//! While on, zee holds a gamma control per output with a ramp for
//! [`TEMPERATURE`]; switching off destroys them, and the compositor restores
//! the original gamma. A schedule (sunset/sunrise) is future work.

use std::{
    collections::HashMap,
    fs::File,
    io::{Seek as _, SeekFrom, Write as _},
    os::fd::AsFd as _,
    sync::{Arc, Mutex, MutexGuard},
    thread,
};

use anyhow::{Context as _, Result, anyhow};
use wayland_client::{
    Connection, Dispatch, Proxy as _, QueueHandle,
    globals::{GlobalListContents, registry_queue_init},
    protocol::{wl_output::WlOutput, wl_registry},
};
use wayland_protocols_wlr::gamma_control::v1::client::{
    zwlr_gamma_control_manager_v1::ZwlrGammaControlManagerV1,
    zwlr_gamma_control_v1::{self, ZwlrGammaControlV1},
};
use zee_core::{Event, NightLight as State};

/// The tint while on, in kelvin (KWin's default night temperature).
pub const TEMPERATURE: u32 = 4500;

/// Handle to the gamma thread.
pub struct NightLight {
    shared: Arc<Shared>,
}

struct Shared {
    conn: Connection,
    qh: QueueHandle<Dispatcher>,
    inner: Mutex<Inner>,
    events: async_channel::Sender<Event>,
}

struct Inner {
    manager: Option<ZwlrGammaControlManagerV1>,
    /// By registry name.
    outputs: HashMap<u32, Output>,
    on: bool,
}

struct Output {
    output: WlOutput,
    control: Option<ZwlrGammaControlV1>,
}

struct Dispatcher {
    shared: Arc<Shared>,
}

impl NightLight {
    pub fn start(events: async_channel::Sender<Event>) -> Result<Self> {
        let conn = Connection::connect_to_env().context("connecting to the Wayland display")?;
        let (globals, mut queue) = registry_queue_init::<Dispatcher>(&conn)?;
        let qh = queue.handle();
        let manager = globals
            .bind::<ZwlrGammaControlManagerV1, _, _>(&qh, 1..=1, ())
            .ok();
        if manager.is_none() {
            log::info!("no wlr-gamma-control: Night Light unavailable");
        }
        let mut outputs = HashMap::new();
        for global in globals.contents().clone_list() {
            if global.interface == WlOutput::interface().name {
                let output = globals
                    .registry()
                    .bind(global.name, global.version.min(4), &qh, ());
                outputs.insert(
                    global.name,
                    Output {
                        output,
                        control: None,
                    },
                );
            }
        }
        let shared = Arc::new(Shared {
            conn,
            qh,
            inner: Mutex::new(Inner {
                manager,
                outputs,
                on: false,
            }),
            events,
        });
        shared.report(&*shared.lock()?);

        let mut dispatcher = Dispatcher {
            shared: shared.clone(),
        };
        thread::Builder::new()
            .name("zee-gamma".into())
            .spawn(move || {
                while queue.blocking_dispatch(&mut dispatcher).is_ok() {}
                log::error!("gamma: Wayland connection closed");
            })?;
        Ok(Self { shared })
    }

    pub fn set(&self, on: bool) -> Result<()> {
        let mut inner = self.shared.lock()?;
        if inner.manager.is_none() {
            anyhow::bail!("Night Light is unavailable: no wlr-gamma-control");
        }
        inner.on = on;
        let names: Vec<u32> = inner.outputs.keys().copied().collect();
        for name in names {
            self.shared.apply(&mut inner, name);
        }
        self.shared.report(&inner);
        self.shared.conn.flush()?;
        Ok(())
    }
}

impl Shared {
    fn lock(&self) -> Result<MutexGuard<'_, Inner>> {
        self.inner
            .lock()
            .map_err(|_| anyhow!("gamma state poisoned"))
    }

    fn report(&self, inner: &Inner) {
        let temperature = if inner.on {
            TEMPERATURE
        } else {
            State::NEUTRAL_TEMPERATURE
        };
        self.events
            .send_blocking(Event::NightLightChanged(State {
                available: inner.manager.is_some(),
                on: inner.on,
                active: inner.on,
                temperature,
                target_temperature: TEMPERATURE,
            }))
            .ok();
    }

    /// Brings one output in line with `on`: take a gamma control (its ramp is
    /// set once the compositor reports the ramp size), or give it back.
    fn apply(&self, inner: &mut Inner, name: u32) {
        let on = inner.on;
        let Some(manager) = inner.manager.clone() else {
            return;
        };
        let Some(output) = inner.outputs.get_mut(&name) else {
            return;
        };
        match (on, &output.control) {
            (true, None) => {
                output.control = Some(manager.get_gamma_control(&output.output, &self.qh, name));
            }
            (false, Some(_)) => {
                if let Some(control) = output.control.take() {
                    control.destroy();
                }
            }
            _ => {}
        }
    }
}

impl Dispatch<ZwlrGammaControlV1, u32> for Dispatcher {
    fn event(
        dispatcher: &mut Self,
        control: &ZwlrGammaControlV1,
        event: zwlr_gamma_control_v1::Event,
        name: &u32,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        match event {
            zwlr_gamma_control_v1::Event::GammaSize { size } => {
                if let Err(err) = set_gamma(control, size, TEMPERATURE) {
                    log::error!("gamma: setting the ramp for output {name}: {err:#}");
                }
            }
            zwlr_gamma_control_v1::Event::Failed => {
                // Another client holds the output's gamma, or it has none.
                log::warn!("gamma: output {name} refused a gamma control");
                control.destroy();
                if let Ok(mut inner) = dispatcher.shared.lock()
                    && let Some(output) = inner.outputs.get_mut(name)
                    && output.control.as_ref() == Some(control)
                {
                    output.control = None;
                }
            }
            _ => {}
        }
    }
}

impl Dispatch<wl_registry::WlRegistry, GlobalListContents> for Dispatcher {
    fn event(
        dispatcher: &mut Self,
        registry: &wl_registry::WlRegistry,
        event: wl_registry::Event,
        _: &GlobalListContents,
        _: &Connection,
        qh: &QueueHandle<Self>,
    ) {
        let shared = dispatcher.shared.clone();
        let Ok(mut inner) = shared.lock() else {
            return;
        };
        match event {
            wl_registry::Event::Global {
                name,
                interface,
                version,
            } if interface == WlOutput::interface().name => {
                let output = registry.bind(name, version.min(4), qh, ());
                inner.outputs.insert(
                    name,
                    Output {
                        output,
                        control: None,
                    },
                );
                shared.apply(&mut inner, name);
            }
            wl_registry::Event::GlobalRemove { name } => {
                if let Some(output) = inner.outputs.remove(&name) {
                    if let Some(control) = output.control {
                        control.destroy();
                    }
                    output.output.release();
                }
            }
            _ => {}
        }
    }
}

macro_rules! ignore_events {
    ($($ty:ty),*) => {$(
        impl Dispatch<$ty, ()> for Dispatcher {
            fn event(_: &mut Self, _: &$ty, _: <$ty as wayland_client::Proxy>::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {}
        }
    )*};
}
ignore_events!(WlOutput, ZwlrGammaControlManagerV1);

/// Hands the compositor a ramp of `size` entries per channel for `kelvin`.
fn set_gamma(control: &ZwlrGammaControlV1, size: u32, kelvin: u32) -> Result<()> {
    let ramp = ramp(size as usize, kelvin);
    let dir = std::env::var_os("XDG_RUNTIME_DIR").context("XDG_RUNTIME_DIR unset")?;
    let path = std::path::Path::new(&dir).join(format!("zee-gamma-{}", std::process::id()));
    let mut file = File::options()
        .read(true)
        .write(true)
        .create(true)
        .truncate(true)
        .open(&path)?;
    std::fs::remove_file(&path)?;
    let bytes: Vec<u8> = ramp.iter().flat_map(|v| v.to_ne_bytes()).collect();
    file.write_all(&bytes)?;
    // The compositor reads from the fd's current offset.
    file.seek(SeekFrom::Start(0))?;
    control.set_gamma(file.as_fd());
    Ok(())
}

/// Gamma ramps for `kelvin`: red, then green, then blue, `size` entries each.
pub fn ramp(size: usize, kelvin: u32) -> Vec<u16> {
    let white = whitepoint(kelvin);
    let mut ramp = Vec::with_capacity(size * 3);
    for channel in white {
        for i in 0..size {
            let level = if size > 1 {
                i as f64 / (size - 1) as f64
            } else {
                1.0
            };
            ramp.push((level * channel * f64::from(u16::MAX)).round() as u16);
        }
    }
    ramp
}

/// Relative RGB of a blackbody at `kelvin`, normalized so that 6500 K is white
/// (Tanner Helland's fit of the Planckian locus; plenty for a screen tint).
pub fn whitepoint(kelvin: u32) -> [f64; 3] {
    fn raw(kelvin: u32) -> [f64; 3] {
        let t = f64::from(kelvin.clamp(1000, 40000)) / 100.0;
        let red = if t <= 66.0 {
            255.0
        } else {
            329.698727446 * (t - 60.0).powf(-0.1332047592)
        };
        let green = if t <= 66.0 {
            99.4708025861 * t.ln() - 161.1195681661
        } else {
            288.1221695283 * (t - 60.0).powf(-0.0755148492)
        };
        let blue = if t >= 66.0 {
            255.0
        } else if t <= 19.0 {
            0.0
        } else {
            138.5177312231 * (t - 10.0).ln() - 305.0447927307
        };
        [red, green, blue].map(|c| c.clamp(0.0, 255.0))
    }
    let color = raw(kelvin);
    let neutral = raw(State::NEUTRAL_TEMPERATURE);
    [0, 1, 2].map(|i| (color[i] / neutral[i]).min(1.0))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn neutral_temperature_is_the_identity_ramp() {
        assert_eq!(whitepoint(6500), [1.0, 1.0, 1.0]);
        let ramp = ramp(256, 6500);
        assert_eq!(ramp.len(), 768);
        for channel in ramp.chunks(256) {
            assert_eq!(channel[0], 0);
            assert_eq!(channel[255], u16::MAX);
            assert_eq!(channel[128], (128.0 / 255.0 * 65535.0_f64).round() as u16);
        }
    }

    #[test]
    fn warm_temperatures_cut_blue_more_than_green() {
        let [r, g, b] = whitepoint(TEMPERATURE);
        assert_eq!(r, 1.0);
        assert!(g < 1.0 && b < g, "{g} {b}");
        let [_, g_warmer, b_warmer] = whitepoint(3000);
        assert!(g_warmer < g && b_warmer < b);
    }

    #[test]
    fn ramps_are_monotonic() {
        for channel in ramp(1024, TEMPERATURE).chunks(1024) {
            assert!(channel.windows(2).all(|w| w[0] <= w[1]));
        }
    }
}
