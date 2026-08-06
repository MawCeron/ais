use super::{MonitorInfo, Pinner, Result, WindowRef};

/// Temporary no-op backend, used to drive `overlay.rs` end-to-end before
/// `platform::linux` (step 3) or `platform::windows` (step 4) exist. Logs
/// what it would do and always succeeds. Not a real platform backend —
/// replaced once the Linux backend lands.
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
