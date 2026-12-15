//! Synthetic input for nested test sessions, so popups and menus can be
//! exercised from scripts (plans/0000-gpui-shell.md §3.7).
//!
//! - KWin: `org_kde_kwin_fake_input` (pointer + keyboard).
//! - niri (and other wlroots-style compositors): `zwlr_virtual_pointer_v1`
//!   (pointer only; `key` steps fail there for now).
//!
//! Usage: zee-dev-input [--extent WxH] <step>...
//!   move X Y        absolute pointer position, compositor logical coordinates
//!   click [BUTTON]  press + release (left|right|middle, default left)
//!   down [BUTTON]   press
//!   up [BUTTON]     release
//!   key CODE        press + release an evdev keycode (1 = Esc, 28 = Enter, 108 = Down); KWin only
//!   keydown CODE    press and hold (released when the device goes away: hold across
//!   keyup CODE        other actions with `exec` in the same invocation); KWin only
//!   type TEXT       type ASCII letters, digits, space and -./_ (US layout); KWin only
//!   exec CMD        run `sh -c CMD` and wait for it, e.g. `zee msg …` while Alt is held
//!   sleep MS
//!
//! `--extent` is the size of the whole output layout in logical pixels. The
//! wlr virtual pointer needs it to map absolute positions; default 1600x1000.
//!
//! Example: zee-dev-input move 1262 16 click sleep 500 key 108 key 1

use std::{
    thread,
    time::{Duration, Instant},
};

use anyhow::{Context as _, Result, bail};
use wayland_client::{
    Connection, Dispatch, EventQueue, QueueHandle,
    globals::{GlobalListContents, registry_queue_init},
    protocol::{wl_pointer::ButtonState, wl_registry},
};
use wayland_protocols_plasma::fake_input::client::org_kde_kwin_fake_input::OrgKdeKwinFakeInput;
use wayland_protocols_wlr::virtual_pointer::v1::client::{
    zwlr_virtual_pointer_manager_v1::ZwlrVirtualPointerManagerV1,
    zwlr_virtual_pointer_v1::ZwlrVirtualPointerV1,
};

const BTN_LEFT: u32 = 0x110;
const BTN_RIGHT: u32 = 0x111;
const BTN_MIDDLE: u32 = 0x112;

struct State;

macro_rules! ignore_events {
    ($($iface:ty),*) => {$(
        impl Dispatch<$iface, ()> for State {
            fn event(
                _: &mut Self,
                _: &$iface,
                _: <$iface as wayland_client::Proxy>::Event,
                _: &(),
                _: &Connection,
                _: &QueueHandle<Self>,
            ) {
            }
        }
    )*};
}
ignore_events!(
    OrgKdeKwinFakeInput,
    ZwlrVirtualPointerManagerV1,
    ZwlrVirtualPointerV1
);

impl Dispatch<wl_registry::WlRegistry, GlobalListContents> for State {
    fn event(
        _: &mut Self,
        _: &wl_registry::WlRegistry,
        _: wl_registry::Event,
        _: &GlobalListContents,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
}

enum Device {
    Kwin(OrgKdeKwinFakeInput),
    Wlr {
        pointer: ZwlrVirtualPointerV1,
        extent: (u32, u32),
        start: Instant,
    },
}

impl Device {
    fn time(&self) -> u32 {
        match self {
            Device::Kwin(_) => 0,
            Device::Wlr { start, .. } => start.elapsed().as_millis() as u32,
        }
    }

    fn move_to(&self, x: f64, y: f64) {
        match self {
            Device::Kwin(input) => input.pointer_motion_absolute(x, y),
            Device::Wlr {
                pointer, extent, ..
            } => {
                pointer.motion_absolute(self.time(), x as u32, y as u32, extent.0, extent.1);
                pointer.frame();
            }
        }
    }

    fn button(&self, code: u32, pressed: bool) {
        match self {
            Device::Kwin(input) => input.button(code, pressed as u32),
            Device::Wlr { pointer, .. } => {
                let state = if pressed {
                    ButtonState::Pressed
                } else {
                    ButtonState::Released
                };
                pointer.button(self.time(), code, state);
                pointer.frame();
            }
        }
    }

    fn key(&self, code: u32, pressed: bool) -> Result<()> {
        match self {
            Device::Kwin(input) => {
                input.keyboard_key(code, pressed as u32);
                Ok(())
            }
            Device::Wlr { .. } => bail!("key steps need org_kde_kwin_fake_input (KWin)"),
        }
    }
}

const KEY_LEFTSHIFT: u32 = 42;

/// Evdev keycode for an ASCII character on a US layout, and whether it needs Shift.
fn keycode(c: char) -> Result<(u32, bool)> {
    const LETTERS: [u32; 26] = [
        30, 48, 46, 32, 18, 33, 34, 35, 23, 36, 37, 38, 50, 49, 24, 25, 16, 19, 31, 20, 22, 47, 17,
        45, 21, 44,
    ];
    Ok(match c {
        'a'..='z' => (LETTERS[(c as u8 - b'a') as usize], false),
        'A'..='Z' => (LETTERS[(c as u8 - b'A') as usize], true),
        '1'..='9' => (2 + (c as u8 - b'1') as u32, false),
        '0' => (11, false),
        ' ' => (57, false),
        '-' => (12, false),
        '_' => (12, true),
        '.' => (52, false),
        '/' => (53, false),
        other => bail!("can't type {other:?}"),
    })
}

fn button(name: Option<&str>) -> Result<u32> {
    Ok(match name {
        None | Some("left") => BTN_LEFT,
        Some("right") => BTN_RIGHT,
        Some("middle") => BTN_MIDDLE,
        Some(other) => bail!("unknown button {other}"),
    })
}

fn parse_extent(value: &str) -> Result<(u32, u32)> {
    let (w, h) = value.split_once('x').context("--extent WxH")?;
    Ok((w.parse()?, h.parse()?))
}

fn main() -> Result<()> {
    let mut args: Vec<String> = std::env::args().skip(1).collect();
    let mut extent = (1600, 1000);
    if args.first().map(String::as_str) == Some("--extent") {
        extent = parse_extent(args.get(1).context("--extent WxH")?)?;
        args.drain(..2);
    }
    if args.is_empty() {
        bail!(
            "usage: zee-dev-input [--extent WxH] <move X Y | click [B] | down [B] | up [B] | key CODE | sleep MS>..."
        );
    }

    let conn = Connection::connect_to_env().context("connecting to Wayland")?;
    let (globals, mut queue) = registry_queue_init::<State>(&conn)?;
    let qh = queue.handle();

    let device = if let Ok(input) = globals.bind::<OrgKdeKwinFakeInput, _, _>(&qh, 4..=5, ()) {
        input.authenticate("zee-dev-input".into(), "zee test automation".into());
        Device::Kwin(input)
    } else if let Ok(manager) = globals.bind::<ZwlrVirtualPointerManagerV1, _, _>(&qh, 1..=2, ()) {
        Device::Wlr {
            pointer: manager.create_virtual_pointer(None, &qh, ()),
            extent,
            start: Instant::now(),
        }
    } else {
        bail!("neither org_kde_kwin_fake_input nor zwlr_virtual_pointer_manager_v1 is available");
    };

    let flush = |queue: &mut EventQueue<State>| -> Result<()> {
        queue.roundtrip(&mut State)?;
        Ok(())
    };
    flush(&mut queue)?;
    // The compositor registers the new device asynchronously; events sent before that are dropped.
    thread::sleep(Duration::from_millis(150));

    let mut it = args.iter().map(String::as_str).peekable();
    let is_button = |s: &&str| matches!(*s, "left" | "right" | "middle");
    while let Some(step) = it.next() {
        match step {
            "move" => {
                let x: f64 = it.next().context("move X Y")?.parse()?;
                let y: f64 = it.next().context("move X Y")?.parse()?;
                device.move_to(x, y);
            }
            "click" | "down" | "up" => {
                let code = button(it.next_if(is_button))?;
                if step != "up" {
                    device.button(code, true);
                    flush(&mut queue)?;
                }
                if step == "click" {
                    thread::sleep(Duration::from_millis(40));
                }
                if step != "down" {
                    device.button(code, false);
                }
            }
            "key" => {
                let code: u32 = it.next().context("key CODE")?.parse()?;
                device.key(code, true)?;
                flush(&mut queue)?;
                thread::sleep(Duration::from_millis(30));
                device.key(code, false)?;
            }
            "keydown" | "keyup" => {
                let code: u32 = it.next().context("keydown/keyup CODE")?.parse()?;
                device.key(code, step == "keydown")?;
            }
            "type" => {
                let text = it.next().context("type TEXT")?;
                for c in text.chars() {
                    let (code, shift) = keycode(c)?;
                    if shift {
                        device.key(KEY_LEFTSHIFT, true)?;
                    }
                    device.key(code, true)?;
                    flush(&mut queue)?;
                    thread::sleep(Duration::from_millis(20));
                    device.key(code, false)?;
                    if shift {
                        device.key(KEY_LEFTSHIFT, false)?;
                    }
                    flush(&mut queue)?;
                    thread::sleep(Duration::from_millis(20));
                }
            }
            "exec" => {
                let command = it.next().context("exec CMD")?;
                flush(&mut queue)?;
                let status = std::process::Command::new("sh")
                    .args(["-c", command])
                    .status()?;
                if !status.success() {
                    bail!("exec {command:?}: {status}");
                }
            }
            "sleep" => {
                let ms: u64 = it.next().context("sleep MS")?.parse()?;
                flush(&mut queue)?;
                thread::sleep(Duration::from_millis(ms));
            }
            other => bail!("unknown step {other}"),
        }
        flush(&mut queue)?;
    }
    // Disconnecting removes the device; give the compositor time to deliver the last events.
    thread::sleep(Duration::from_millis(150));
    Ok(())
}
