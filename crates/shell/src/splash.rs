//! Ends Plasma's login splash screen (KSplash) once zee's desktop is up.
//!
//! In a Plasma session, plasmashell tells KSplash the "desktop" stage is done,
//! and the splash waits for that until its timeout. In a zee session there is
//! no plasmashell, so zee says it instead, after its first panel is ready.

use std::sync::Once;

use zbus::message::{Flags, Message};

/// Sends KSplash the "desktop" stage, once per run. Never starts KSplash: when
/// none is running (a restart of zee, a nested session), it does nothing.
pub fn desktop_ready() {
    static ONCE: Once = Once::new();
    ONCE.call_once(|| {
        std::thread::spawn(|| {
            if let Err(err) = send() {
                log::debug!("splash: {err}");
            }
        });
    });
}

fn send() -> zbus::Result<()> {
    let connection = zbus::blocking::Connection::session()?;
    let message = Message::method_call("/KSplash", "setStage")?
        .destination("org.kde.KSplash")?
        .interface("org.kde.KSplash")?
        .with_flags(Flags::NoAutoStart)?
        .with_flags(Flags::NoReplyExpected)?
        .build(&("desktop",))?;
    connection.send(&message)
}
