pub mod keyboard_guard;
pub mod layer_shell;
pub mod tray;

use wayland_client::globals::{GlobalListContents, registry_queue_init};
use wayland_client::protocol::wl_registry::{self, WlRegistry};
use zbus::blocking::Connection;

use super::{MonitorInfo, Pinner, Result, WindowRef};

const SERVICE: &str = "org.attentioninterrupt.Shell";
const PATH: &str = "/org/attentioninterrupt/Shell";
const INTERFACE: &str = "org.attentioninterrupt.Shell";

/// Linux backend (spec §5.1): forwards every call to the GNOME Shell
/// extension in `gnome-extension/` over the session bus (NFR-6). On
/// Linux `WindowRef` is the overlay process pid.
pub struct DbusPinner {
    conn: Connection,
}

impl DbusPinner {
    pub fn new() -> Result<Self> {
        Ok(DbusPinner { conn: Connection::session()? })
    }

    fn call<B>(&self, method: &str, body: &B) -> Result<zbus::message::Message>
    where
        B: serde::Serialize + zbus::zvariant::DynamicType,
    {
        Ok(self.conn.call_method(Some(SERVICE), PATH, Some(INTERFACE), method, body)?)
    }
}

impl Pinner for DbusPinner {
    fn pin(&self, window_ref: WindowRef, monitor_index: usize) -> Result<()> {
        self.call("Pin", &(window_ref.0 as u32, monitor_index as i32))?;
        Ok(())
    }

    fn unpin(&self, window_ref: WindowRef) -> Result<()> {
        self.call("Unpin", &(window_ref.0 as u32,))?;
        Ok(())
    }

    fn list_monitors(&self) -> Result<Vec<MonitorInfo>> {
        let reply = self.call("ListMonitors", &())?;
        let raw: Vec<(i32, u32, u32, i32, i32)> = reply.body().deserialize()?;
        Ok(raw.into_iter().map(|(index, width, height, x, y)| MonitorInfo { index, width, height, x, y }).collect())
    }
}

/// Whether logind says this session is locked. A failed query counts as
/// unlocked: better to interrupt by mistake than to silently never do it.
pub fn session_locked() -> bool {
    let query = || -> Result<bool> {
        let reply = Connection::system()?.call_method(
            Some("org.freedesktop.login1"),
            "/org/freedesktop/login1/session/auto",
            Some("org.freedesktop.DBus.Properties"),
            "Get",
            &("org.freedesktop.login1.Session", "LockedHint"),
        )?;
        let value: zbus::zvariant::OwnedValue = reply.body().deserialize()?;
        Ok(bool::try_from(value)?)
    };
    query().unwrap_or_else(|err| {
        eprintln!("ais: cannot tell if the session is locked: {err}");
        false
    })
}

/// Whether the running Wayland compositor offers `wlr-layer-shell`.
/// False on GNOME (which doesn't implement it) and outside Wayland.
pub fn has_layer_shell() -> bool {
    struct Probe;
    impl wayland_client::Dispatch<WlRegistry, GlobalListContents> for Probe {
        fn event(
            _: &mut Self,
            _: &WlRegistry,
            _: wl_registry::Event,
            _: &GlobalListContents,
            _: &wayland_client::Connection,
            _: &wayland_client::QueueHandle<Self>,
        ) {
        }
    }

    let Ok(conn) = wayland_client::Connection::connect_to_env() else { return false };
    let Ok((globals, _queue)) = registry_queue_init::<Probe>(&conn) else { return false };
    globals.contents().with_list(|list| list.iter().any(|g| g.interface == "zwlr_layer_shell_v1"))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Talks to whatever owns `org.attentioninterrupt.Shell` on the session
    /// bus: the real extension, or a mock. `cargo test -- --ignored`.
    #[test]
    #[ignore = "needs the GNOME extension (or a mock) on the session bus"]
    fn round_trips_against_live_service() {
        let pinner = DbusPinner::new().unwrap();
        let monitors = pinner.list_monitors().unwrap();
        assert!(!monitors.is_empty());
        // pid 1 never owns an `ais-overlay-0` window: must come back as an error.
        assert!(pinner.pin(WindowRef(1), 0).is_err());
        pinner.unpin(WindowRef(1)).unwrap();
    }
}
