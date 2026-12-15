//! Platform abstraction boundary (NFR-7, ADR-009). The core calls
//! `run_overlay`, `recovery_pinner` and `Tray`; which surfaces, `Pinner`
//! and tray back them is decided here, behind `cfg(target_os)` gates in
//! this file only.

#[cfg(target_os = "linux")]
pub mod linux;
#[cfg(target_os = "windows")]
pub mod windows;

/// Shows one interrupt (overlay mode) with whatever this OS and session
/// support: layer-shell surfaces where the compositor offers them,
/// otherwise fullscreen windows pinned by the native `Pinner`.
#[cfg(target_os = "linux")]
pub fn run_overlay(message: String) -> Result<()> {
    if linux::has_layer_shell() {
        let keyboard_guarded = linux::keyboard_guard::start()
            .inspect_err(|err| eprintln!("ais: compositor shortcuts stay active during the overlay: {err}"))
            .is_ok();
        linux::layer_shell::run(message, keyboard_guarded)?;
    } else {
        crate::overlay::windowed::run(linux::DbusPinner::new()?, message)?;
    }
    Ok(())
}

#[cfg(target_os = "windows")]
pub fn run_overlay(message: String) -> Result<()> {
    if let Err(err) = windows::block_keyboard() {
        eprintln!("ais: cannot block the keyboard, shortcuts stay active: {err}");
    }
    crate::overlay::windowed::run(windows::Win32Pinner, message)?;
    Ok(())
}

/// The `Pinner` the daemon uses to release a crashed overlay's pin (R-1),
/// or `None` when overlays aren't pinned at all (layer-shell surfaces
/// die with their process).
#[cfg(target_os = "linux")]
pub fn recovery_pinner() -> Result<Option<impl Pinner>> {
    if linux::has_layer_shell() { Ok(None) } else { Ok(Some(linux::DbusPinner::new()?)) }
}

#[cfg(target_os = "windows")]
pub fn recovery_pinner() -> Result<Option<impl Pinner>> {
    Ok(Some(windows::Win32Pinner))
}

/// Whether the screen is locked, so there's nobody to interrupt.
#[cfg(target_os = "linux")]
pub use linux::session_locked;
// ponytail: Windows never reports a lock, so interrupts still fire there;
// OpenInputDesktop failing is the usual signal if it matters.
#[cfg(target_os = "windows")]
pub fn session_locked() -> bool {
    false
}

/// Reports an error the process can't go on from and exits with `code`.
/// On stderr everywhere (the journal under systemd); on Windows, where
/// there's no console, also in a dialog (FR-12: fail loudly).
pub fn fatal(message: &str, code: i32) -> ! {
    eprintln!("{message}");
    #[cfg(target_os = "windows")]
    windows::error_dialog(message);
    std::process::exit(code)
}

pub type Result<T> = std::result::Result<T, Box<dyn std::error::Error + Send + Sync>>;

/// What the user picked in the tray menu (ADR-010). Edit config is
/// handled by the tray itself; these need the daemon.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TrayAction {
    Reload,
    Quit,
}

/// Tray icon: `spawn(config_path, actions)`, then `set_status(text, soon)`.
#[cfg(target_os = "linux")]
pub use linux::tray::Tray;
#[cfg(target_os = "windows")]
pub use windows::tray::Tray;

/// Rasterizes an embedded SVG icon to a `size`-pixel square, for the trays.
pub fn render_svg(svg: &[u8], size: u32) -> Result<resvg::tiny_skia::Pixmap> {
    let tree = resvg::usvg::Tree::from_data(svg, &resvg::usvg::Options::default())?;
    let mut pixmap = resvg::tiny_skia::Pixmap::new(size, size).ok_or("invalid icon size")?;
    let scale = size as f32 / tree.size().width();
    resvg::render(&tree, resvg::tiny_skia::Transform::from_scale(scale, scale), &mut pixmap.as_mut());
    Ok(pixmap)
}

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
