//! Waydroid's own D-Bus services and command line.

use std::collections::HashMap;
use std::time::Duration;

use zbus::blocking::Connection;

use super::bus::call;
use super::{HostError, command};

const CONTAINER: (&str, &str, &str) = (
    "id.waydro.Container",
    "/ContainerManager",
    "id.waydro.ContainerManager",
);
const SESSION: (&str, &str, &str) = (
    "id.waydro.Session",
    "/SessionManager",
    "id.waydro.SessionManager",
);
const BUS: (&str, &str, &str) = (
    "org.freedesktop.DBus",
    "/org/freedesktop/DBus",
    "org.freedesktop.DBus",
);
const WAYDROID: &str = "waydroid";
const ACTIVE_APPS: &str = "waydroid.active_apps";
/// Contract 11: any value other than `Waydroid` or `none` selects the
/// multi-window mode of the HWC.
const APP_WINDOWS: &str = "crownos";
const COMMAND_TIMEOUT: Duration = Duration::from_secs(30);

/// Whether the container manager is on the system bus.
pub fn container_listening(system: &Connection) -> Result<bool, HostError> {
    call(system, BUS, "NameHasOwner", &(CONTAINER.0,))
}

/// The uid of the session the container runs, if any.
pub fn session_uid(system: &Connection) -> Result<Option<u32>, HostError> {
    let session: HashMap<String, String> = call(system, CONTAINER, "GetSession", &())?;
    Ok(session.get("user_id").and_then(|uid| uid.parse().ok()))
}

pub fn stop_container(system: &Connection) -> Result<(), HostError> {
    call(system, CONTAINER, "Stop", &(true,))
}

pub fn freeze(system: &Connection) -> Result<(), HostError> {
    call(system, CONTAINER, "Freeze", &())
}

pub fn unfreeze(system: &Connection) -> Result<(), HostError> {
    call(system, CONTAINER, "Unfreeze", &())
}

/// `id.waydro.SessionManager.Stop` on the session bus.
pub fn stop_session(session: &Connection) -> Result<(), HostError> {
    call(session, SESSION, "Stop", &())
}

/// Sets an Android property through the running session and reads it
/// back. `waydroid prop set` exits 0 even when it cannot reach Android,
/// so only the read shows that the value arrived.
pub fn set_prop(key: &str, value: &str) -> Result<(), HostError> {
    command::run(WAYDROID, &["prop", "set", key, value], COMMAND_TIMEOUT)?;
    let found = get_prop(key)?;
    if found == value {
        Ok(())
    } else {
        Err(HostError::Unverified {
            key: key.to_owned(),
            expected: value.to_owned(),
            found,
        })
    }
}

/// An Android property, empty when Android does not answer.
pub fn get_prop(key: &str) -> Result<String, HostError> {
    let printed = command::output(WAYDROID, &["prop", "get", key], COMMAND_TIMEOUT)?;
    Ok(printed.trim().to_owned())
}

/// Opens `package` through the running session. Waydroid waits for
/// Android to answer, up to the command timeout.
pub fn launch_app(package: &str) -> Result<(), HostError> {
    command::run(WAYDROID, &["app", "launch", package], COMMAND_TIMEOUT)
}

/// Starts an Android intent through the running session. `waydroid app
/// intent` sets `waydroid.active_apps` to the full Android screen, so it is
/// set back to the value the agent sets at boot, which keeps each app in a
/// window of its own.
pub fn launch_intent(action: &str, uri: &str) -> Result<(), HostError> {
    command::run(WAYDROID, &["app", "intent", action, uri], COMMAND_TIMEOUT)?;
    set_prop(ACTIVE_APPS, APP_WINDOWS)
}
