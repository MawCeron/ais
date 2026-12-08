//! Platform abstraction boundary (NFR-7). The shared core depends only on
//! the `Pinner` trait defined here; OS-specific implementations live in
//! their own modules, behind `cfg(target_os)` gates in this file only
//! (see spec ADR-003, ADR-007).

#[cfg(target_os = "linux")]
pub mod linux;
pub mod stub;

/// The backend for the OS being built. The only `cfg(target_os)` switch
/// the core sees is behind this alias (NFR-7).
#[cfg(target_os = "linux")]
pub type NativePinner = linux::DbusPinner;
// TODO(step 4): platform::windows.
#[cfg(not(target_os = "linux"))]
pub type NativePinner = stub::StubPinner;

pub type Result<T> = std::result::Result<T, Box<dyn std::error::Error + Send + Sync>>;

/// Opaque handle to a native window: a PID on Linux (D-Bus `Pin`/`Unpin`
/// take a pid), a raw HWND value on Windows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WindowRef(pub u64);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MonitorInfo {
    pub index: i32,
    pub width: u32,
    pub height: u32,
    pub x: i32,
    pub y: i32,
}

/// Force a window fullscreen and above everything else on a given monitor.
/// One implementation per OS (spec §4.2): D-Bus calls to the GNOME Shell
/// extension on Linux, direct Win32 calls on Windows.
pub trait Pinner {
    /// Force `window_ref` to fullscreen, above all other windows, on the
    /// given monitor.
    fn pin(&self, window_ref: WindowRef, monitor_index: usize) -> Result<()>;

    /// Reverse `pin`.
    fn unpin(&self, window_ref: WindowRef) -> Result<()>;

    /// Enumerate connected monitors and their geometry.
    fn list_monitors(&self) -> Result<Vec<MonitorInfo>>;
}
