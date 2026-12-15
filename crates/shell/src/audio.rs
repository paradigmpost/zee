//! Volume and microphone: the media-key commands (plans/0001 §3).
//!
//! In a Plasma session, plasma-pa inside plasmashell handles the volume keys,
//! so a zee session has none until zee does; and logins without Plasma
//! (plans/0005) have no plasma-pa at all. zee drives PipeWire through `wpctl`
//! (WirePlumber's CLI) for now: enough for keys and the OSD. The tray's sound
//! applet (plans/0100) will need live state (other apps changing the volume),
//! which wants a native PipeWire or Pulse client; swap this then.
//!
//! `ZEE_AUDIO_FAKE` set (as `script/nested` does): an in-memory device, since
//! a nested session talks to the real PipeWire.

use std::{
    process::Command,
    sync::{Mutex, OnceLock},
};

use anyhow::{Context as _, Result, bail};
use gpui::App;
use ui::IconName;

use crate::{commands, osd};

/// Volume steps, as Plasma's (5%), capped at 100%.
const STEP: &str = "5%";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Device {
    Output,
    Microphone,
}

impl Device {
    fn wpctl_target(self) -> &'static str {
        match self {
            Device::Output => "@DEFAULT_AUDIO_SINK@",
            Device::Microphone => "@DEFAULT_AUDIO_SOURCE@",
        }
    }

    fn name(self) -> &'static str {
        match self {
            Device::Output => "volume",
            Device::Microphone => "microphone",
        }
    }
}

#[derive(Clone, Copy, Debug)]
enum Change {
    Up,
    Down,
    ToggleMute,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Level {
    percent: u32,
    muted: bool,
}

/// Registers `volume-up`, `volume-down`, `volume-mute`, `mic-mute`.
pub fn init(cx: &mut App) {
    let commands: [(&'static str, Device, Change); 4] = [
        ("volume-up", Device::Output, Change::Up),
        ("volume-down", Device::Output, Change::Down),
        ("volume-mute", Device::Output, Change::ToggleMute),
        ("mic-mute", Device::Microphone, Change::ToggleMute),
    ];
    for (name, device, change) in commands {
        commands::register(name, move |cx| apply(device, change, cx), cx);
    }
}

/// Changes the device off the UI thread, then shows the result.
fn apply(device: Device, change: Change, cx: &mut App) {
    cx.spawn(async move |cx| {
        let result = cx
            .background_executor()
            .spawn(async move { change_level(device, change) })
            .await;
        match result {
            Ok(level) => {
                // Stable format: tests/ui/osd.sh matches on it.
                log::info!(
                    "audio: {}={}% muted={}",
                    device.name(),
                    level.percent,
                    level.muted
                );
                cx.update(|cx| show(device, level, cx));
            }
            Err(err) => log::error!("audio: {} {change:?} failed: {err:#}", device.name()),
        }
    })
    .detach();
}

fn show(device: Device, level: Level, cx: &mut App) {
    match device {
        Device::Output => {
            let icon = if level.muted || level.percent == 0 {
                IconName::AudioOff
            } else {
                IconName::AudioOn
            };
            let percent = if level.muted { 0 } else { level.percent };
            osd::show_progress(icon, percent, cx);
        }
        Device::Microphone => {
            if level.muted {
                osd::show_text(IconName::MicMute, "Microphone muted".into(), cx);
            } else {
                osd::show_text(IconName::Mic, "Microphone on".into(), cx);
            }
        }
    }
}

fn change_level(device: Device, change: Change) -> Result<Level> {
    if std::env::var_os("ZEE_AUDIO_FAKE").is_some() {
        return Ok(fake(device, change));
    }
    let target = device.wpctl_target();
    match change {
        Change::Up => wpctl(&["set-volume", "-l", "1.0", target, &format!("{STEP}+")])?,
        Change::Down => wpctl(&["set-volume", target, &format!("{STEP}-")])?,
        Change::ToggleMute => wpctl(&["set-mute", target, "toggle"])?,
    };
    parse_volume(&wpctl(&["get-volume", target])?)
}

fn wpctl(args: &[&str]) -> Result<String> {
    let output = Command::new("wpctl")
        .args(args)
        .output()
        .context("running wpctl (WirePlumber)")?;
    if !output.status.success() {
        bail!(
            "wpctl {}: {}",
            args.join(" "),
            String::from_utf8_lossy(&output.stderr).trim()
        );
    }
    Ok(String::from_utf8_lossy(&output.stdout).into_owned())
}

/// Parses `wpctl get-volume`: "Volume: 0.45" or "Volume: 0.45 [MUTED]".
fn parse_volume(text: &str) -> Result<Level> {
    let value = text
        .split_whitespace()
        .nth(1)
        .and_then(|value| value.parse::<f64>().ok())
        .with_context(|| format!("unexpected wpctl output {text:?}"))?;
    Ok(Level {
        percent: (value * 100.0).round() as u32,
        muted: text.contains("[MUTED]"),
    })
}

/// The fake devices of a nested session: output at 50%, microphone on.
fn fake(device: Device, change: Change) -> Level {
    static LEVELS: OnceLock<Mutex<[Level; 2]>> = OnceLock::new();
    let levels = LEVELS.get_or_init(|| {
        Mutex::new(
            [Level {
                percent: 50,
                muted: false,
            }; 2],
        )
    });
    let mut levels = levels.lock().expect("fake audio levels");
    let level = &mut levels[device as usize];
    match change {
        Change::Up => level.percent = (level.percent + 5).min(100),
        Change::Down => level.percent = level.percent.saturating_sub(5),
        Change::ToggleMute => level.muted = !level.muted,
    }
    *level
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_wpctl_volume() {
        assert_eq!(
            parse_volume("Volume: 0.45\n").unwrap(),
            Level {
                percent: 45,
                muted: false
            }
        );
        assert_eq!(
            parse_volume("Volume: 1.00 [MUTED]\n").unwrap(),
            Level {
                percent: 100,
                muted: true
            }
        );
        assert!(parse_volume("nope").is_err());
    }
}
