//! Windows backend (spec §5.2): pins the overlay's own windows in-process
//! with Win32, no companion needed. Windows are found the same way the
//! GNOME extension finds them: owned by our pid and titled
//! `ais-overlay-<monitor>`.

pub mod tray;

use std::ptr;

use windows_sys::Win32::Foundation::{GetLastError, HWND, LPARAM, RECT};
use windows_sys::Win32::Foundation::{LRESULT, WPARAM};
use windows_sys::Win32::Graphics::Gdi::{EnumDisplayMonitors, HDC, HMONITOR};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CallNextHookEx, EnumWindows, GetMessageW, GetWindowTextW, GetWindowThreadProcessId, HC_ACTION, HWND_NOTOPMOST,
    HWND_TOPMOST, MSG, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SWP_SHOWWINDOW, SetForegroundWindow, SetWindowPos,
    SetWindowsHookExW, WH_KEYBOARD_LL,
};
use windows_sys::core::BOOL;

use super::{MonitorInfo, Pinner, Result, WindowRef};
use crate::overlay::windowed::overlay_title;

pub struct Win32Pinner;

impl Pinner for Win32Pinner {
    fn pin(&self, window_ref: WindowRef, monitor_index: usize) -> Result<()> {
        let monitor = *self.list_monitors()?.get(monitor_index).ok_or("no such monitor")?;
        let title = overlay_title(monitor_index);
        let hwnd = overlay_windows(window_ref)
            .into_iter()
            .find(|(_, t)| *t == title)
            .map(|(hwnd, _)| hwnd)
            .ok_or("overlay window not created yet")?;
        // Safety: `hwnd` was just returned by EnumWindows.
        let placed = unsafe {
            SetWindowPos(
                hwnd,
                HWND_TOPMOST,
                monitor.x,
                monitor.y,
                monitor.width as i32,
                monitor.height as i32,
                SWP_SHOWWINDOW,
            )
        };
        if placed == 0 {
            return Err(format!("SetWindowPos failed: error {}", unsafe { GetLastError() }).into());
        }
        // Best effort: Windows may refuse to move focus, the window stays topmost anyway.
        unsafe { SetForegroundWindow(hwnd) };
        Ok(())
    }

    fn unpin(&self, window_ref: WindowRef) -> Result<()> {
        for (hwnd, _) in overlay_windows(window_ref) {
            // Safety: `hwnd` was just returned by EnumWindows.
            unsafe { SetWindowPos(hwnd, HWND_NOTOPMOST, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE) };
        }
        Ok(())
    }

    fn list_monitors(&self) -> Result<Vec<MonitorInfo>> {
        unsafe extern "system" fn collect(_: HMONITOR, _: HDC, rect: *mut RECT, data: LPARAM) -> BOOL {
            // Safety: `data` is the `&mut Vec<RECT>` passed below, `rect` is valid for this call.
            unsafe { (*(data as *mut Vec<RECT>)).push(*rect) };
            1
        }
        let mut rects: Vec<RECT> = Vec::new();
        // Safety: `collect` only runs during this call, while `rects` is alive.
        let ok = unsafe { EnumDisplayMonitors(ptr::null_mut(), ptr::null(), Some(collect), &mut rects as *mut _ as LPARAM) };
        if ok == 0 {
            return Err("EnumDisplayMonitors failed".into());
        }
        Ok(rects
            .iter()
            .enumerate()
            .map(|(i, r)| MonitorInfo {
                index: i as i32,
                width: (r.right - r.left) as u32,
                height: (r.bottom - r.top) as u32,
                x: r.left,
                y: r.top,
            })
            .collect())
    }
}

/// Top-level windows of `window_ref`'s process whose title starts with
/// `ais-overlay-`, with their titles.
fn overlay_windows(window_ref: WindowRef) -> Vec<(HWND, String)> {
    struct Search {
        pid: u32,
        found: Vec<(HWND, String)>,
    }
    unsafe extern "system" fn visit(hwnd: HWND, data: LPARAM) -> BOOL {
        // Safety: `data` is the `&mut Search` passed below.
        let search = unsafe { &mut *(data as *mut Search) };
        let mut pid = 0;
        unsafe { GetWindowThreadProcessId(hwnd, &mut pid) };
        if pid == search.pid {
            let mut buf = [0u16; 64];
            let len = unsafe { GetWindowTextW(hwnd, buf.as_mut_ptr(), buf.len() as i32) };
            let title = String::from_utf16_lossy(&buf[..len.max(0) as usize]);
            if title.starts_with("ais-overlay-") {
                search.found.push((hwnd, title));
            }
        }
        1
    }
    let mut search = Search { pid: window_ref.0 as u32, found: Vec::new() };
    // Safety: `visit` only runs during this call, while `search` is alive.
    unsafe { EnumWindows(Some(visit), &mut search as *mut _ as LPARAM) };
    search.found
}

/// FR-8 on Windows: swallows every keystroke system-wide while the overlay
/// runs, so Alt+Tab, the Windows key and the like can't move focus away.
/// The overlay needs no keyboard (Dismiss is a mouse button). Ctrl+Alt+Del
/// can't be hooked and stays the way out. The hook dies with the process.
pub fn block_keyboard() -> Result<()> {
    unsafe extern "system" fn swallow(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
        if code == HC_ACTION as i32 {
            return 1;
        }
        unsafe { CallNextHookEx(ptr::null_mut(), code, wparam, lparam) }
    }
    let (ready_tx, ready_rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        // Safety: `swallow` is a plain function living as long as the process.
        let hook = unsafe { SetWindowsHookExW(WH_KEYBOARD_LL, Some(swallow), GetModuleHandleW(ptr::null()), 0) };
        let _ = ready_tx.send(if hook.is_null() { Err(unsafe { GetLastError() }) } else { Ok(()) });
        // Low-level hooks are called through this thread's message loop.
        let mut msg: MSG = unsafe { std::mem::zeroed() };
        while unsafe { GetMessageW(&mut msg, ptr::null_mut(), 0, 0) } > 0 {}
    });
    match ready_rx.recv() {
        Ok(Ok(())) => Ok(()),
        Ok(Err(code)) => Err(format!("SetWindowsHookExW failed: error {code}").into()),
        Err(_) => Err("keyboard hook thread died".into()),
    }
}

/// A blocking error dialog, for `platform::fatal`.
pub fn error_dialog(message: &str) {
    use windows_sys::Win32::UI::WindowsAndMessaging::{MB_ICONERROR, MB_OK, MessageBoxW};
    let wide = |text: &str| text.encode_utf16().chain(std::iter::once(0)).collect::<Vec<u16>>();
    unsafe { MessageBoxW(ptr::null_mut(), wide(message).as_ptr(), wide("AIS").as_ptr(), MB_OK | MB_ICONERROR) };
}
