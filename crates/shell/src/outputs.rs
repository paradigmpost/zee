//! Logical output sizes, queried over a separate Wayland connection.
//!
//! Workaround for GPUI v1.32: it derives a display's logical bounds from the
//! current mode divided by the *integer* `wl_output.scale`, so with fractional
//! scaling (e.g. 1.25, advertised as scale 2) every output looks too small. The
//! real logical size comes from `zxdg_output_v1.logical_size`. Remove this once
//! GPUI uses xdg-output (plans/0000-gpui-shell.md §3.1, GPUI patches).

use std::collections::HashMap;

use anyhow::{Context as _, Result};
use gpui::{DisplayId, Pixels, Size, px, size};
use wayland_client::{
    Connection, Dispatch, QueueHandle,
    globals::{GlobalListContents, registry_queue_init},
    protocol::{wl_output, wl_registry},
};
use wayland_protocols::xdg::xdg_output::zv1::client::{zxdg_output_manager_v1, zxdg_output_v1};

#[derive(Default)]
struct OutputInfo {
    name: Option<String>,
    logical_size: Option<(i32, i32)>,
}

#[derive(Default)]
struct State {
    outputs: Vec<OutputInfo>,
}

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

impl Dispatch<wl_output::WlOutput, usize> for State {
    fn event(
        state: &mut Self,
        _: &wl_output::WlOutput,
        event: wl_output::Event,
        index: &usize,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let wl_output::Event::Name { name } = event {
            state.outputs[*index].name = Some(name);
        }
    }
}

impl Dispatch<zxdg_output_manager_v1::ZxdgOutputManagerV1, ()> for State {
    fn event(
        _: &mut Self,
        _: &zxdg_output_manager_v1::ZxdgOutputManagerV1,
        _: zxdg_output_manager_v1::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
}

impl Dispatch<zxdg_output_v1::ZxdgOutputV1, usize> for State {
    fn event(
        state: &mut Self,
        _: &zxdg_output_v1::ZxdgOutputV1,
        event: zxdg_output_v1::Event,
        index: &usize,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        match event {
            zxdg_output_v1::Event::LogicalSize { width, height } => {
                state.outputs[*index].logical_size = Some((width, height));
            }
            // xdg-output v1/v2 carry the name here; v3+ defers to wl_output.name.
            zxdg_output_v1::Event::Name { name } => {
                state.outputs[*index].name.get_or_insert(name);
            }
            _ => {}
        }
    }
}

/// Output name → logical size, as the compositor reports it.
fn query() -> Result<HashMap<String, Size<Pixels>>> {
    let conn = Connection::connect_to_env().context("connecting to Wayland")?;
    let (globals, mut queue) = registry_queue_init::<State>(&conn)?;
    let qh = queue.handle();
    let manager: zxdg_output_manager_v1::ZxdgOutputManagerV1 = globals
        .bind(&qh, 1..=3, ())
        .context("zxdg_output_manager_v1 unavailable")?;

    let mut state = State::default();
    let wl_outputs: Vec<_> = globals.contents().with_list(|list| {
        list.iter()
            .filter(|global| global.interface == "wl_output")
            .map(|global| (global.name, global.version))
            .collect()
    });
    for (index, (name, version)) in wl_outputs.into_iter().enumerate() {
        state.outputs.push(OutputInfo::default());
        let output: wl_output::WlOutput = globals.registry().bind(name, version.min(4), &qh, index);
        manager.get_xdg_output(&output, &qh, index);
    }
    queue.roundtrip(&mut state)?;
    queue.roundtrip(&mut state)?;

    Ok(state
        .outputs
        .into_iter()
        .filter_map(|info| {
            let (w, h) = info.logical_size?;
            Some((info.name?, size(px(w as f32), px(h as f32))))
        })
        .collect())
}

/// The logical size of a GPUI display, matched by output name (GPUI's display
/// UUID is a v5 UUID of the output name).
pub fn logical_size(display_id: DisplayId, cx: &gpui::App) -> Option<Size<Pixels>> {
    let display = cx
        .displays()
        .into_iter()
        .find(|display| display.id() == display_id)?;
    let uuid = display.uuid().ok()?;
    let sizes = query()
        .inspect_err(|err| log::warn!("xdg-output query failed: {err:#}"))
        .ok()?;
    sizes.into_iter().find_map(|(name, size)| {
        (uuid::Uuid::new_v5(&uuid::Uuid::NAMESPACE_DNS, name.as_bytes()) == uuid).then_some(size)
    })
}
