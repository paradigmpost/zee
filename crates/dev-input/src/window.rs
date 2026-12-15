//! A minimal xdg-shell window for UI tests: shows a solid color, titled as
//! asked, until it's closed or killed. Works on any compositor with xdg-shell.
//!
//! Usage: zee-dev-window [--title TITLE] [--app-id ID] [--size WxH] [--decorations server|client]
//!
//! `--decorations` says who draws the title bar, over xdg-decoration: `server`
//! asks the compositor to (as Qt/KDE apps do on KWin), `client` says the app
//! draws its own (as GTK apps do). Without it, the window doesn't say, and
//! KWin draws one anyway. This window never draws one itself.

use std::{fs::File, io::Write as _, os::fd::AsFd as _};

use anyhow::{Context as _, Result, bail};
use wayland_client::{
    Connection, Dispatch, QueueHandle,
    globals::{GlobalListContents, registry_queue_init},
    protocol::{
        wl_buffer::WlBuffer, wl_compositor::WlCompositor, wl_registry::WlRegistry, wl_shm,
        wl_shm::WlShm, wl_shm_pool::WlShmPool, wl_surface::WlSurface,
    },
};
use wayland_protocols::xdg::{
    decoration::zv1::client::{
        zxdg_decoration_manager_v1::ZxdgDecorationManagerV1,
        zxdg_toplevel_decoration_v1::{self, ZxdgToplevelDecorationV1},
    },
    shell::client::{
        xdg_surface::{self, XdgSurface},
        xdg_toplevel::{self, XdgToplevel},
        xdg_wm_base::{self, XdgWmBase},
    },
};

struct App {
    surface: WlSurface,
    buffer: WlBuffer,
    closed: bool,
}

fn main() -> Result<()> {
    let mut title = "zee-dev-window".to_string();
    let mut app_id = "zee-dev-window".to_string();
    let (mut width, mut height) = (320u32, 200u32);
    let mut decorations = None;
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        let mut value = || args.next().with_context(|| format!("{arg} needs a value"));
        match arg.as_str() {
            "--title" => title = value()?,
            "--app-id" => app_id = value()?,
            "--decorations" => {
                decorations = Some(match value()?.as_str() {
                    "server" => zxdg_toplevel_decoration_v1::Mode::ServerSide,
                    "client" => zxdg_toplevel_decoration_v1::Mode::ClientSide,
                    other => bail!("--decorations server|client, not {other}"),
                });
            }
            "--size" => {
                let size = value()?;
                let (w, h) = size.split_once('x').context("--size WxH")?;
                (width, height) = (w.parse()?, h.parse()?);
            }
            _ => bail!("unknown argument: {arg}"),
        }
    }

    let conn = Connection::connect_to_env()?;
    let (globals, mut queue) = registry_queue_init::<App>(&conn)?;
    let qh = queue.handle();
    let compositor: WlCompositor = globals.bind(&qh, 1..=4, ())?;
    let shm: WlShm = globals.bind(&qh, 1..=1, ())?;
    let wm_base: XdgWmBase = globals.bind(&qh, 1..=2, ())?;

    // One shm buffer of a solid color, in an unlinked file.
    let stride = width * 4;
    let len = (stride * height) as usize;
    let dir = std::env::var_os("XDG_RUNTIME_DIR").context("XDG_RUNTIME_DIR unset")?;
    let path = std::path::Path::new(&dir).join(format!("zee-dev-window-{}", std::process::id()));
    let mut file = File::options()
        .read(true)
        .write(true)
        .create_new(true)
        .open(&path)?;
    std::fs::remove_file(&path)?;
    let pixel = 0xff4c_7bd9_u32.to_le_bytes(); // ARGB8888: a blue
    file.write_all(&pixel.repeat(len / 4))?;
    let pool: WlShmPool = shm.create_pool(file.as_fd(), len as i32, &qh, ());
    let buffer = pool.create_buffer(
        0,
        width as i32,
        height as i32,
        stride as i32,
        wl_shm::Format::Argb8888,
        &qh,
        (),
    );

    let surface = compositor.create_surface(&qh, ());
    let xdg_surface = wm_base.get_xdg_surface(&surface, &qh, ());
    let toplevel = xdg_surface.get_toplevel(&qh, ());
    // Kept alive for the window's lifetime: destroying it would end the request.
    let _decoration = match decorations {
        Some(mode) => {
            let manager: ZxdgDecorationManagerV1 = globals
                .bind(&qh, 1..=1, ())
                .context("the compositor has no xdg-decoration")?;
            let decoration = manager.get_toplevel_decoration(&toplevel, &qh, ());
            decoration.set_mode(mode);
            Some(decoration)
        }
        None => None,
    };
    toplevel.set_title(title);
    toplevel.set_app_id(app_id);
    surface.commit();

    let mut app = App {
        surface,
        buffer,
        closed: false,
    };
    while !app.closed {
        queue.blocking_dispatch(&mut app)?;
    }
    Ok(())
}

impl Dispatch<XdgSurface, ()> for App {
    fn event(
        app: &mut Self,
        xdg_surface: &XdgSurface,
        event: xdg_surface::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let xdg_surface::Event::Configure { serial } = event {
            xdg_surface.ack_configure(serial);
            app.surface.attach(Some(&app.buffer), 0, 0);
            app.surface.damage(0, 0, i32::MAX, i32::MAX);
            app.surface.commit();
        }
    }
}

impl Dispatch<XdgToplevel, ()> for App {
    fn event(
        app: &mut Self,
        _: &XdgToplevel,
        event: xdg_toplevel::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let xdg_toplevel::Event::Close = event {
            app.closed = true;
        }
    }
}

impl Dispatch<XdgWmBase, ()> for App {
    fn event(
        _: &mut Self,
        wm_base: &XdgWmBase,
        event: xdg_wm_base::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let xdg_wm_base::Event::Ping { serial } = event {
            wm_base.pong(serial);
        }
    }
}

macro_rules! ignore_events {
    ($($ty:ty),*) => {$(
        impl Dispatch<$ty, ()> for App {
            fn event(_: &mut Self, _: &$ty, _: <$ty as wayland_client::Proxy>::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {}
        }
    )*};
}
ignore_events!(WlCompositor, WlShm, WlShmPool, WlBuffer, WlSurface);

impl Dispatch<WlRegistry, GlobalListContents> for App {
    fn event(
        _: &mut Self,
        _: &WlRegistry,
        _: <WlRegistry as wayland_client::Proxy>::Event,
        _: &GlobalListContents,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
}

impl Dispatch<ZxdgDecorationManagerV1, ()> for App {
    fn event(
        _: &mut Self,
        _: &ZxdgDecorationManagerV1,
        _: <ZxdgDecorationManagerV1 as wayland_client::Proxy>::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
}

impl Dispatch<ZxdgToplevelDecorationV1, ()> for App {
    fn event(
        _: &mut Self,
        _: &ZxdgToplevelDecorationV1,
        _: zxdg_toplevel_decoration_v1::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
}
