//! Runner for compositors without layer-shell (GNOME) and for Windows:
//! one ordinary fullscreen window per monitor, forced above everything by
//! the platform `Pinner` (spec §4.2).

use std::cell::RefCell;

use iced::{Element, Point, Size, Task, window};

use super::{Message, Overlay};
use crate::platform::{Pinner, WindowRef};

struct Windowed<P> {
    core: Overlay,
    pinner: P,
    // The process pid: one handle for every window (spec §5.1).
    window_ref: WindowRef,
    /// (window, monitor index, pinned yet). Pinning is retried on every
    /// tick, since a window may not be mapped the first time we try.
    windows: Vec<(window::Id, usize, bool)>,
    pin_error_logged: bool,
}

/// Window title the GNOME extension matches on, together with the pid
/// (spec §5.1).
pub fn overlay_title(monitor_index: usize) -> String {
    format!("ais-overlay-{monitor_index}")
}

pub fn run<P: Pinner + 'static>(pinner: P, message: String) -> iced::Result {
    let boot_args = RefCell::new(Some((pinner, message)));
    iced::daemon(
        move || boot(boot_args.take().expect("iced boots once")),
        update::<P>,
        view::<P>,
    )
    .title(|state: &Windowed<P>, id| {
        state.windows.iter().find(|(known, ..)| *known == id).map_or_else(String::new, |(_, i, _)| overlay_title(*i))
    })
    .subscription(|state: &Windowed<P>| state.core.subscription(state.windows.iter().any(|(.., pinned)| !pinned)))
    .run()
}

fn boot<P: Pinner>((pinner, message): (P, String)) -> (Windowed<P>, Task<Message>) {
    let monitors = match pinner.list_monitors() {
        Ok(monitors) if !monitors.is_empty() => monitors,
        // Exit non-zero so the daemon sees the interrupt didn't happen.
        Ok(_) => {
            eprintln!("ais: interrupt skipped, no monitors reported");
            std::process::exit(1);
        }
        Err(err) => {
            eprintln!("ais: interrupt skipped, failed to list monitors: {err}");
            std::process::exit(1);
        }
    };

    let mut core = Overlay::new(message);
    let mut windows = Vec::new();
    let mut tasks = Vec::new();
    for (index, monitor) in monitors.iter().enumerate() {
        let size = Size::new(monitor.width as f32, monitor.height as f32);
        let (id, open) = window::open(window::Settings {
            size,
            position: window::Position::Specific(Point::new(monitor.x as f32, monitor.y as f32)),
            fullscreen: true,
            decorations: false,
            resizable: false,
            // FR-8: closing via the window manager does nothing.
            exit_on_close_request: false,
            ..Default::default()
        });
        core.update(Message::Surface(id, size));
        windows.push((id, index, false));
        tasks.push(open.discard());
    }

    let state = Windowed {
        core,
        pinner,
        window_ref: WindowRef(std::process::id() as u64),
        windows,
        pin_error_logged: false,
    };
    (state, Task::batch(tasks))
}

fn update<P: Pinner>(state: &mut Windowed<P>, message: Message) -> Task<Message> {
    match message {
        Message::Dismiss => {
            // One `unpin` covers every window: it's keyed by the pid.
            if let Err(err) = state.pinner.unpin(state.window_ref) {
                eprintln!("ais: failed to unpin overlay: {err}");
            }
            std::process::exit(0);
        }
        Message::Tick => {
            state.core.update(Message::Tick);
            pin_pending(state);
        }
        other => state.core.update(other),
    }
    Task::none()
}

fn pin_pending<P: Pinner>(state: &mut Windowed<P>) {
    for (_, index, pinned) in state.windows.iter_mut().filter(|(.., pinned)| !pinned) {
        match state.pinner.pin(state.window_ref, *index) {
            Ok(()) => *pinned = true,
            Err(err) if !state.pin_error_logged => {
                eprintln!("ais: cannot pin overlay on monitor {index} yet, retrying: {err}");
                state.pin_error_logged = true;
            }
            Err(_) => {}
        }
    }
}

fn view<P: Pinner>(state: &Windowed<P>, id: window::Id) -> Element<'_, Message> {
    state.core.view(id)
}

