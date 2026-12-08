use super::{MonitorInfo, Pinner, Result, WindowRef};

/// No-op backend: logs what it would do and always succeeds. Stands in
/// for `platform::windows` until step 4 lands.
pub struct StubPinner;

impl Pinner for StubPinner {
    fn pin(&self, window_ref: WindowRef, monitor_index: usize) -> Result<()> {
        eprintln!("[stub] pin({window_ref:?}, monitor {monitor_index})");
        Ok(())
    }

    fn unpin(&self, window_ref: WindowRef) -> Result<()> {
        eprintln!("[stub] unpin({window_ref:?})");
        Ok(())
    }

    fn list_monitors(&self) -> Result<Vec<MonitorInfo>> {
        Ok(vec![MonitorInfo { index: 0, width: 1920, height: 1080, x: 0, y: 0 }])
    }
}

/// No tray on this platform yet.
pub struct Tray;

impl Tray {
    pub fn spawn(_config_path: std::path::PathBuf, _actions: std::sync::mpsc::Sender<super::TrayAction>) -> Result<Self> {
        Err("no tray icon on this platform yet".into())
    }

    pub fn set_status(&self, _status: String, _soon: bool) {}
}
