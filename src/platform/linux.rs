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
