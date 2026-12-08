//! Tray icon (ADR-010) in the Windows notification area, through
//! `Shell_NotifyIconW`. A hidden window on its own thread receives the
//! icon's clicks and shows the same menu as on Linux.

use std::path::PathBuf;
use std::process::Command;
use std::ptr;
use std::sync::Mutex;
use std::sync::mpsc::{self, Sender};

use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, WPARAM};
use windows_sys::Win32::Graphics::Gdi::{
    BI_RGB, BITMAPINFO, BITMAPINFOHEADER, CreateBitmap, CreateDIBSection, DIB_RGB_COLORS, DeleteObject,
};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::Shell::{
    NIF_ICON, NIF_MESSAGE, NIF_TIP, NIM_ADD, NIM_DELETE, NIM_MODIFY, NOTIFYICONDATAW, ShellExecuteW, Shell_NotifyIconW,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    ASFW_ANY, AllowSetForegroundWindow, AppendMenuW, CreateIconIndirect, CreatePopupMenu, CreateWindowExW,
    DefWindowProcW, DestroyMenu, DispatchMessageW, GetCursorPos, GetMessageW, GetSystemMetrics, HICON, ICONINFO,
    MF_GRAYED, MF_SEPARATOR, MF_STRING, MSG, PostMessageW, RegisterClassW, RegisterWindowMessageW, SM_CXSMICON,
    SW_SHOWNORMAL, SetForegroundWindow, TPM_NONOTIFY, TPM_RETURNCMD, TPM_RIGHTBUTTON, TrackPopupMenu,
    TranslateMessage, WM_APP, WM_LBUTTONUP, WM_NULL, WM_RBUTTONUP, WNDCLASSW,
};

use crate::platform::{Result, TrayAction, render_svg};

const ICON: &[u8] = include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/assets/icons/ais-symbolic.svg"));
const ICON_SOON: &[u8] = include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/assets/icons/ais-soon-symbolic.svg"));

/// Clicks on the icon arrive as this message.
const WM_TRAY: u32 = WM_APP + 1;
/// `set_status` changed the text or icon.
const WM_STATUS: u32 = WM_APP + 2;
const CMD_EDIT: usize = 1;
const CMD_RELOAD: usize = 2;
const CMD_QUIT: usize = 3;

/// Shared between `set_status` (daemon thread) and the window procedure.
/// Handles are stored as `isize` so the state is `Send`.
struct State {
    status: String,
    soon: bool,
    icon: isize,
    icon_soon: isize,
    config_path: PathBuf,
    actions: Sender<TrayAction>,
}

static STATE: Mutex<Option<State>> = Mutex::new(None);

pub struct Tray(isize);

impl Tray {
    pub fn spawn(config_path: PathBuf, actions: Sender<TrayAction>) -> Result<Self> {
        let size = unsafe { GetSystemMetrics(SM_CXSMICON) }.max(16) as u32;
        *STATE.lock().unwrap() = Some(State {
            status: String::new(),
            soon: false,
            icon: make_icon(ICON, size)?,
            icon_soon: make_icon(ICON_SOON, size)?,
            config_path,
            actions,
        });
        let (hwnd_tx, hwnd_rx) = mpsc::channel();
        std::thread::spawn(move || {
            let hwnd = create_window();
            let _ = hwnd_tx.send(hwnd as isize);
            if hwnd.is_null() {
                return;
            }
            // Explorer may not be up yet at login; TaskbarCreated re-adds it.
            notify(hwnd, NIM_ADD);
            let mut msg: MSG = unsafe { std::mem::zeroed() };
            while unsafe { GetMessageW(&mut msg, ptr::null_mut(), 0, 0) } > 0 {
                unsafe {
                    TranslateMessage(&msg);
                    DispatchMessageW(&msg);
                }
            }
        });
        match hwnd_rx.recv()? {
            0 => Err("cannot create the tray window".into()),
            hwnd => Ok(Tray(hwnd)),
        }
    }

    /// `soon`: an interrupt is minutes away; shown with the amber icon.
    pub fn set_status(&self, status: String, soon: bool) {
        if let Some(state) = STATE.lock().unwrap().as_mut() {
            state.status = status;
            state.soon = soon;
        }
        unsafe { PostMessageW(self.0 as HWND, WM_STATUS, 0, 0) };
    }
}

fn create_window() -> HWND {
    let class = wide("ais-tray");
    unsafe {
        let instance = GetModuleHandleW(ptr::null());
        let wc = WNDCLASSW {
            lpfnWndProc: Some(window_proc),
            hInstance: instance,
            lpszClassName: class.as_ptr(),
            ..std::mem::zeroed()
        };
        RegisterClassW(&wc);
        // A hidden top-level window, not a message-only one: only those
        // get the TaskbarCreated broadcast after Explorer restarts.
        CreateWindowExW(
            0,
            class.as_ptr(),
            class.as_ptr(),
            0,
            0,
            0,
            0,
            0,
            ptr::null_mut(),
            ptr::null_mut(),
            instance,
            ptr::null(),
        )
    }
}

unsafe extern "system" fn window_proc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    let taskbar_created = unsafe { RegisterWindowMessageW(wide("TaskbarCreated").as_ptr()) };
    match msg {
        WM_TRAY if matches!(lparam as u32, WM_LBUTTONUP | WM_RBUTTONUP) => {
            show_menu(hwnd);
            0
        }
        WM_STATUS => {
            notify(hwnd, NIM_MODIFY);
            0
        }
        _ if msg == taskbar_created => {
            notify(hwnd, NIM_ADD);
            0
        }
        _ => unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
    }
}

/// Adds, updates or removes the icon with the current status as tooltip.
fn notify(hwnd: HWND, action: u32) {
    let (icon, status) = match STATE.lock().unwrap().as_ref() {
        Some(state) => (if state.soon { state.icon_soon } else { state.icon }, state.status.clone()),
        None => return,
    };
    let mut data: NOTIFYICONDATAW = unsafe { std::mem::zeroed() };
    data.cbSize = size_of::<NOTIFYICONDATAW>() as u32;
    data.hWnd = hwnd;
    data.uID = 1;
    data.uFlags = NIF_MESSAGE | NIF_ICON | NIF_TIP;
    data.uCallbackMessage = WM_TRAY;
    data.hIcon = icon as HICON;
    let tip = if status.is_empty() { "AIS".to_string() } else { format!("AIS\n{status}") };
    // Leaves room for the terminating NUL; a cut tooltip beats none.
    let max = data.szTip.len() - 1;
    for (slot, unit) in data.szTip.iter_mut().zip(tip.encode_utf16().take(max)) {
        *slot = unit;
    }
    unsafe { Shell_NotifyIconW(action, &data) };
}

/// No pause or snooze entry on purpose (FR-11).
fn show_menu(hwnd: HWND) {
    let status = match STATE.lock().unwrap().as_ref() {
        Some(state) => state.status.clone(),
        None => return,
    };
    let command = unsafe {
        let menu = CreatePopupMenu();
        AppendMenuW(menu, MF_STRING | MF_GRAYED, 0, wide(&status).as_ptr());
        AppendMenuW(menu, MF_SEPARATOR, 0, ptr::null());
        AppendMenuW(menu, MF_STRING, CMD_EDIT, wide("Edit config").as_ptr());
        AppendMenuW(menu, MF_STRING, CMD_RELOAD, wide("Reload config").as_ptr());
        AppendMenuW(menu, MF_SEPARATOR, 0, ptr::null());
        AppendMenuW(menu, MF_STRING, CMD_QUIT, wide("Quit").as_ptr());
        let mut cursor = POINT { x: 0, y: 0 };
        GetCursorPos(&mut cursor);
        // Without these two the menu doesn't close when clicking elsewhere.
        SetForegroundWindow(hwnd);
        let command = TrackPopupMenu(
            menu,
            TPM_RETURNCMD | TPM_NONOTIFY | TPM_RIGHTBUTTON,
            cursor.x,
            cursor.y,
            0,
            hwnd,
            ptr::null(),
        );
        PostMessageW(hwnd, WM_NULL, 0, 0);
        DestroyMenu(menu);
        command as usize
    };
    let Some((config_path, actions)) =
        STATE.lock().unwrap().as_ref().map(|state| (state.config_path.clone(), state.actions.clone()))
    else {
        return;
    };
    match command {
        CMD_EDIT => open_config(&config_path),
        CMD_RELOAD => {
            let _ = actions.send(TrayAction::Reload);
        }
        CMD_QUIT => {
            // The daemon exits right away; remove the icon first so no
            // dead icon lingers in the notification area.
            notify(hwnd, NIM_DELETE);
            let _ = actions.send(TrayAction::Quit);
        }
        _ => {}
    }
}

/// Opens the config with its associated app, or Notepad when `.toml` has
/// none (as on a fresh install). The menu click made us the foreground
/// process; passing that on lets an already-running editor come forward.
fn open_config(path: &std::path::Path) {
    unsafe { AllowSetForegroundWindow(ASFW_ANY) };
    let file = wide(&path.to_string_lossy());
    let result =
        unsafe { ShellExecuteW(ptr::null_mut(), wide("open").as_ptr(), file.as_ptr(), ptr::null(), ptr::null(), SW_SHOWNORMAL) };
    // ShellExecuteW reports success as a value above 32.
    if result as isize <= 32 && Command::new("notepad.exe").arg(path).spawn().is_err() {
        eprintln!("ais: cannot open {}", path.display());
    }
}

/// An HICON from an SVG: 32-bit BGRA with straight alpha, plus the
/// all-zero mask Windows still requires.
fn make_icon(svg: &[u8], size: u32) -> Result<isize> {
    let pixmap = render_svg(svg, size)?;
    unsafe {
        let mut header: BITMAPINFO = std::mem::zeroed();
        header.bmiHeader = BITMAPINFOHEADER {
            biSize: size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: size as i32,
            // Negative: rows top to bottom, as tiny-skia stores them.
            biHeight: -(size as i32),
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB,
            ..std::mem::zeroed()
        };
        let mut bits: *mut std::ffi::c_void = ptr::null_mut();
        let color = CreateDIBSection(ptr::null_mut(), &header, DIB_RGB_COLORS, &mut bits, ptr::null_mut(), 0);
        if color.is_null() || bits.is_null() {
            return Err("CreateDIBSection failed".into());
        }
        let out = std::slice::from_raw_parts_mut(bits as *mut u8, (size * size * 4) as usize);
        for (dst, pixel) in out.as_chunks_mut::<4>().0.iter_mut().zip(pixmap.pixels()) {
            let c = pixel.demultiply();
            *dst = [c.blue(), c.green(), c.red(), c.alpha()];
        }
        let mask_bits = vec![0u8; (size.div_ceil(16) * 2 * size) as usize];
        let mask = CreateBitmap(size as i32, size as i32, 1, 1, mask_bits.as_ptr().cast());
        let info = ICONINFO { fIcon: 1, xHotspot: 0, yHotspot: 0, hbmMask: mask, hbmColor: color };
        let icon = CreateIconIndirect(&info);
        DeleteObject(color);
        DeleteObject(mask);
        if icon.is_null() { Err("CreateIconIndirect failed".into()) } else { Ok(icon as isize) }
    }
}

/// NUL-terminated UTF-16, as the W functions want.
fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain(std::iter::once(0)).collect()
}
