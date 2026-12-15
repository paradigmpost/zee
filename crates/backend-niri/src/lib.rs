//! [`CompositorBackend`] for niri.
//!
//! - Windows and workspaces: niri's IPC (`ipc`).
//! - Night Light: `wlr-gamma-control` (`gamma`). niri has no Night Light of
//!   its own, so zee tints the outputs itself.

mod gamma;
mod ipc;

use anyhow::{Result, bail};
use zee_core::{CompositorBackend, Request};

/// Connects if running under niri (`NIRI_SOCKET` is set).
pub fn connect() -> Result<zee_core::Connection> {
    if std::env::var_os("NIRI_SOCKET").is_none() {
        bail!("NIRI_SOCKET is unset (not niri?)");
    }
    let (sender, events) = async_channel::unbounded();
    // Without the IPC, Night Light still works; the panel just has no windows.
    if let Err(err) = ipc::start(sender.clone()) {
        log::error!("niri IPC unavailable: {err:#}");
    }
    let gamma = gamma::NightLight::start(sender)?;
    Ok(zee_core::Connection {
        backend: Box::new(NiriBackend { gamma }),
        events,
    })
}

struct NiriBackend {
    gamma: gamma::NightLight,
}

impl CompositorBackend for NiriBackend {
    fn name(&self) -> &'static str {
        "niri"
    }

    fn request(&self, request: Request) -> Result<()> {
        match request {
            Request::SetNightLight(on) => self.gamma.set(on),
            Request::FocusWindow(id) => {
                ipc::focus_window(id);
                Ok(())
            }
            Request::ActivateWorkspace(id) => ipc::focus_workspace(&id),
        }
    }
}
