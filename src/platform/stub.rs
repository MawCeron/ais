use super::{MonitorInfo, Pinner, Result, WindowRef};

/// No-op backend: logs what it would do and always succeeds. Stands in
/// for `platform::windows` until step 4 lands.
pub struct StubPinner;

impl StubPinner {
    #[allow(dead_code, reason = "only the NativePinner on non-Linux targets")]
    pub fn new() -> super::Result<Self> {
        Ok(StubPinner)
    }
}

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
