//! [`CompositorBackend`] for niri.
//!
//! So far only Night Light, through `wlr-gamma-control` (`gamma`): niri has
//! no Night Light of its own, so zee tints the outputs itself. Windows and
//! workspaces come from niri's IPC in Phase 4 (plans/0000-gpui-shell.md §5).

mod gamma;

use anyhow::{Result, bail};
use zee_core::{CompositorBackend, Request};

/// Connects if running under niri (`NIRI_SOCKET` is set).
pub fn connect() -> Result<zee_core::Connection> {
    if std::env::var_os("NIRI_SOCKET").is_none() {
        bail!("NIRI_SOCKET is unset (not niri?)");
    }
    let (sender, events) = async_channel::unbounded();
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
            Request::FocusWindow(_) | Request::ActivateWorkspace(_) => {
                bail!("{request:?}: not implemented for niri yet (Phase 4)")
            }
        }
    }
}
