//! Runner for compositors with `wlr-layer-shell` (Sway, Hyprland, KDE,
//! niri, Umbriel, ...): one surface per output on the Overlay layer, with
//! exclusive keyboard focus. The compositor keeps it above everything,
//! including fullscreen windows and on every workspace, so no `Pinner`
//! and no companion process is involved; when the process exits the
//! surfaces go with it (R-1).

use iced::{Element, Task, window};
use iced_layershell::build_pattern::daemon;
use iced_layershell::reexport::{Anchor, KeyboardInteractivity, Layer};
use iced_layershell::settings::{LayerShellSettings, Settings, StartMode};
use iced_layershell::to_layer_message;

use crate::overlay::{self, Overlay};

/// The core's messages, plus the layer-shell actions the macro adds.
#[to_layer_message(multi)]
#[derive(Debug, Clone)]
enum Message {
    Core(overlay::Message),
}

/// `keyboard_guarded`: `keyboard_guard` holds the keyboard, so these
/// surfaces don't take it.
pub fn run(message: String, keyboard_guarded: bool) -> Result<(), iced_layershell::Error> {
    daemon(move || Overlay::new(message.clone()).with_cursor_refresh(), || "ais-overlay".to_string(), update, view)
        .subscription(|state: &Overlay| state.subscription(false).map(Message::Core))
        .settings(Settings {
            layer_settings: LayerShellSettings {
                anchor: Anchor::Top | Anchor::Bottom | Anchor::Left | Anchor::Right,
                layer: Layer::Overlay,
                // -1: cover panels and bars too, ignoring their reserved space.
                exclusive_zone: -1,
                size: Some((0, 0)),
                // FR-8: input can't reach anything underneath.
                keyboard_interactivity: if keyboard_guarded {
                    KeyboardInteractivity::None
                } else {
                    KeyboardInteractivity::Exclusive
                },
                start_mode: StartMode::AllScreens,
                ..Default::default()
            },
            ..Default::default()
        })
        .run()
}

fn update(state: &mut Overlay, message: Message) -> Task<Message> {
    match message {
        Message::Core(overlay::Message::Dismiss) => std::process::exit(0),
        Message::Core(message) => state.update(message),
        _ => {}
    }
    Task::none()
}

fn view(state: &Overlay, id: window::Id) -> Element<'_, Message> {
    state.view(id).map(Message::Core)
}
