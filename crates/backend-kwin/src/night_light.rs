//! Night Light through KWin's own: `org.kde.KWin.NightLight` on the session
//! bus for state, and the `NightColor/Active` setting (what System Settings
//! writes) to switch it. KWin keeps its schedule and temperatures.

use std::{collections::HashMap, process::Command, thread};

use anyhow::{Context as _, Result};
use zbus::{
    blocking::{Connection, fdo::PropertiesProxy},
    names::InterfaceName,
    zvariant::OwnedValue,
};
use zee_core::{Event, NightLight};

const SERVICE: &str = "org.kde.KWin";
const PATH: &str = "/org/kde/KWin/NightLight";
const INTERFACE: &str = "org.kde.KWin.NightLight";

/// Reports KWin's Night Light state now and on every change.
pub(crate) fn watch(events: async_channel::Sender<Event>) -> Result<()> {
    let conn = Connection::session().context("connecting to the session bus")?;
    let props = PropertiesProxy::builder(&conn)
        .destination(SERVICE)?
        .path(PATH)?
        .build()?;
    let interface = InterfaceName::try_from(INTERFACE)?;
    let initial = read(&props, &interface)?;
    thread::Builder::new()
        .name("zee-kwin-night-light".into())
        .spawn(move || {
            let mut last = initial;
            events
                .send_blocking(Event::NightLightChanged(last.clone()))
                .ok();
            let changes = match props.receive_properties_changed() {
                Ok(changes) => changes,
                Err(err) => {
                    log::error!("KWin Night Light: can't watch for changes: {err}");
                    return;
                }
            };
            for change in changes {
                if change
                    .args()
                    .is_ok_and(|args| args.interface_name != interface)
                {
                    continue;
                }
                match read(&props, &interface) {
                    Ok(night_light) if night_light != last => {
                        last = night_light;
                        if events
                            .send_blocking(Event::NightLightChanged(last.clone()))
                            .is_err()
                        {
                            break;
                        }
                    }
                    Ok(_) => {}
                    Err(err) => log::error!("KWin Night Light: {err:#}"),
                }
            }
        })?;
    Ok(())
}

fn read(props: &PropertiesProxy, interface: &InterfaceName) -> Result<NightLight> {
    let all = props.get_all(interface.clone())?;
    let bool_of = |key: &str| get::<bool>(&all, key);
    let u32_of = |key: &str| get::<u32>(&all, key);
    Ok(NightLight {
        available: bool_of("available")?,
        on: bool_of("enabled")? && !bool_of("inhibited")?,
        active: bool_of("running")?,
        temperature: u32_of("currentTemperature")?,
        target_temperature: u32_of("targetTemperature")?,
    })
}

fn get<T>(all: &HashMap<String, OwnedValue>, key: &str) -> Result<T>
where
    T: TryFrom<OwnedValue>,
    T::Error: std::error::Error + Send + Sync + 'static,
{
    let value = all
        .get(key)
        .with_context(|| format!("{INTERFACE} has no {key}"))?;
    Ok(T::try_from(value.try_clone()?)?)
}

/// Switches Night Light on or off persistently, as System Settings does;
/// KWin picks the change up from the config notification.
pub(crate) fn set(on: bool) -> Result<()> {
    thread::Builder::new()
        .name("zee-kwin-night-light-set".into())
        .spawn(move || {
            let result = Command::new("kwriteconfig6")
                .args([
                    "--file",
                    "kwinrc",
                    "--group",
                    "NightColor",
                    "--key",
                    "Active",
                    "--notify",
                ])
                .arg(if on { "true" } else { "false" })
                .status();
            match result {
                Ok(status) if status.success() => {}
                Ok(status) => log::error!("kwriteconfig6 failed: {status}"),
                Err(err) => log::error!("can't run kwriteconfig6: {err}"),
            }
        })?;
    Ok(())
}
