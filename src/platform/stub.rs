use super::Result;

/// No tray on this platform yet.
pub struct Tray;

impl Tray {
    pub fn spawn(_config_path: std::path::PathBuf, _actions: std::sync::mpsc::Sender<super::TrayAction>) -> Result<Self> {
        Err("no tray icon on this platform yet".into())
    }

    pub fn set_status(&self, _status: String, _soon: bool) {}
}
