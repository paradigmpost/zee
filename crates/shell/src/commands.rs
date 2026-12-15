//! Commands: how the compositor, scripts and tests ask zee to do things
//! (`zee msg <command>`). zee never grabs global keys itself; compositor
//! keybindings call these instead (plans/0000-gpui-shell.md §4).
//!
//! zee serves `io.github.paradigmpost.Zee` on the session bus, object
//! `/io/github/paradigmpost/Zee`, interface `io.github.paradigmpost.Zee1`,
//! method `Run(command: s)`. Features register their commands at startup with
//! [`register`]; every run is logged as `command: <name>` for tests.

use std::{collections::HashMap, rc::Rc};

use anyhow::{Context as _, Result, bail};
use gpui::{App, Global};

pub const BUS_NAME: &str = "io.github.paradigmpost.Zee";
const OBJECT_PATH: &str = "/io/github/paradigmpost/Zee";

type Handler = Rc<dyn Fn(&mut App)>;

#[derive(Default)]
struct Commands(HashMap<&'static str, Handler>);

impl Global for Commands {}

/// Makes `name` runnable as `zee msg <name>`.
pub fn register(name: &'static str, handler: impl Fn(&mut App) + 'static, cx: &mut App) {
    cx.default_global::<Commands>()
        .0
        .insert(name, Rc::new(handler));
}

/// Runs a registered command.
pub fn run(name: &str, cx: &mut App) -> Result<()> {
    let handler = cx
        .default_global::<Commands>()
        .0
        .get(name)
        .cloned()
        .with_context(|| format!("unknown command {name:?}"))?;
    log::info!("command: {name}");
    handler(cx);
    Ok(())
}

/// A request from the bus, answered once the command has run.
struct Call {
    command: String,
    reply: async_channel::Sender<Result<(), String>>,
}

struct Interface {
    calls: async_channel::Sender<Call>,
}

#[zbus::interface(name = "io.github.paradigmpost.Zee1")]
impl Interface {
    async fn run(&self, command: String) -> zbus::fdo::Result<()> {
        let (reply, response) = async_channel::bounded(1);
        self.calls
            .send(Call { command, reply })
            .await
            .map_err(|_| zbus::fdo::Error::Failed("zee is shutting down".into()))?;
        match response.recv().await {
            Ok(Ok(())) => Ok(()),
            Ok(Err(err)) => Err(zbus::fdo::Error::InvalidArgs(err)),
            Err(_) => Err(zbus::fdo::Error::Failed("no reply".into())),
        }
    }
}

/// Keeps the bus connection (and with it the name) alive.
struct Server(#[allow(dead_code)] zbus::blocking::Connection);

impl Global for Server {}

/// Serves commands on the session bus. Registers the built-in `ping`.
pub fn init(cx: &mut App) {
    register("ping", |_| {}, cx);
    let (calls, incoming) = async_channel::unbounded();
    let connection = zbus::blocking::connection::Builder::session()
        .and_then(|builder| builder.name(BUS_NAME))
        .and_then(|builder| builder.serve_at(OBJECT_PATH, Interface { calls }))
        .and_then(|builder| builder.build());
    match connection {
        Ok(connection) => {
            log::info!("serving commands as {BUS_NAME}");
            cx.set_global(Server(connection));
        }
        Err(err) => {
            log::error!("can't serve commands on the session bus: {err}");
            return;
        }
    }
    cx.spawn(async move |cx| {
        while let Ok(call) = incoming.recv().await {
            let result = cx
                .update(|cx| run(&call.command, cx))
                .map_err(|err| format!("{err:#}"));
            call.reply.send(result).await.ok();
        }
    })
    .detach();
}

/// `zee msg <command>`: runs a command in the running zee.
pub fn send(command: &str) -> Result<()> {
    let connection =
        zbus::blocking::Connection::session().context("connecting to the session bus")?;
    let reply = connection.call_method(
        Some(BUS_NAME),
        OBJECT_PATH,
        Some("io.github.paradigmpost.Zee1"),
        "Run",
        &(command,),
    );
    match reply {
        Ok(_) => Ok(()),
        Err(zbus::Error::MethodError(name, message, _)) => {
            bail!("{}: {}", name, message.unwrap_or_default())
        }
        Err(err) => Err(err).context("is zee running?"),
    }
}
