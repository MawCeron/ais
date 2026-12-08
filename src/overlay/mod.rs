//! Overlay core (FR-3 to FR-8): state, messages and view, independent of
//! how the fullscreen surfaces get created. Two runners drive it:
//! layer-shell surfaces (`platform::linux::layer_shell`) and ordinary
//! fullscreen windows pinned through a `Pinner` (`windowed`).

pub mod windowed;

use std::time::{Duration, Instant};

use iced::widget::{button, center, container, mouse_area, pin, stack, text};
use iced::{Color, Element, Length, Size, Subscription, event, mouse, window};
use rand::{Rng, RngExt};

/// Mandatory wait before the dismiss control appears (FR-5).
const RECOVERY: Duration = Duration::from_secs(8);
const BUTTON: Size = Size::new(160.0, 48.0);
/// Button placement area when no surface has reported its size yet.
const FALLBACK_SURFACE: Size = Size::new(1280.0, 720.0);
const TICK: Duration = Duration::from_millis(250);

#[derive(Debug, Clone)]
pub enum Message {
    Tick,
    Dismiss,
    /// A surface was opened or resized.
    Surface(window::Id, Size),
    /// The pointer entered a surface.
    CursorEntered(window::Id),
}

#[derive(Debug, Clone, Copy, PartialEq)]
struct DismissButton {
    /// `None`: shown on every surface. Only used if no surface size is
    /// known by the time it's due, so the button can never go missing.
    surface: Option<window::Id>,
    x: f32,
    y: f32,
}

pub struct Overlay {
    message: String,
    started: Instant,
    surfaces: Vec<(window::Id, Size)>,
    dismiss: Option<DismissButton>,
    /// See `with_cursor_refresh`. Surfaces the pointer has entered an odd
    /// number of times.
    cursor_refresh: bool,
    cursor_parity: Vec<window::Id>,
}

impl Overlay {
    pub fn new(message: String) -> Self {
        Overlay {
            message,
            started: Instant::now(),
            surfaces: Vec::new(),
            dismiss: None,
            cursor_refresh: false,
            cursor_parity: Vec::new(),
        }
    }

    /// ponytail: works around iced_layershell 0.19.1 only sending a cursor
    /// shape when the UI's mouse interaction *changes*. The first one is
    /// computed before the pointer enters, so it's never sent and the
    /// compositor draws no cursor. Flipping the background between two
    /// interactions that iced_layershell both maps to the default arrow
    /// on every pointer enter forces a resend. Drop once fixed upstream.
    #[allow(dead_code, reason = "only the layer-shell runner (Linux) uses it")]
    pub fn with_cursor_refresh(mut self) -> Self {
        self.cursor_refresh = true;
        self
    }

    /// Handles everything except `Dismiss`, which ends the process and is
    /// the runner's job (it may need to unpin first).
    pub fn update(&mut self, message: Message) {
        match message {
            Message::Tick => self.reveal_if_due(Instant::now(), &mut rand::rng()),
            Message::Surface(id, size) => match self.surfaces.iter_mut().find(|(known, _)| *known == id) {
                Some(entry) => entry.1 = size,
                None => self.surfaces.push((id, size)),
            },
            Message::CursorEntered(id) => match self.cursor_parity.iter().position(|known| *known == id) {
                Some(index) => {
                    self.cursor_parity.swap_remove(index);
                }
                None => self.cursor_parity.push(id),
            },
            Message::Dismiss => {}
        }
    }

    /// FR-5/FR-6: after the recovery window, place exactly one dismiss
    /// button at a random spot on a random surface.
    fn reveal_if_due(&mut self, now: Instant, rng: &mut impl Rng) {
        if self.dismiss.is_some() || now.duration_since(self.started) < RECOVERY {
            return;
        }
        let (surface, size) = if self.surfaces.is_empty() {
            (None, FALLBACK_SURFACE)
        } else {
            let (id, size) = self.surfaces[rng.random_range(0..self.surfaces.len())];
            (Some(id), size)
        };
        let max_x = (size.width - BUTTON.width).max(0.0);
        let max_y = (size.height - BUTTON.height).max(0.0);
        self.dismiss =
            Some(DismissButton { surface, x: rng.random_range(0.0..=max_x), y: rng.random_range(0.0..=max_y) });
    }

    pub fn view(&self, id: window::Id) -> Element<'_, Message> {
        let background = container(center(text(&self.message).size(32).color(Color::WHITE)))
            .width(Length::Fill)
            .height(Length::Fill)
            .style(|_| container::Style { background: Some(Color::BLACK.into()), ..Default::default() });
        let interaction = if self.cursor_refresh && self.cursor_parity.contains(&id) {
            mouse::Interaction::Alias
        } else {
            mouse::Interaction::None
        };
        let background = mouse_area(background).interaction(interaction);

        match self.dismiss {
            Some(d) if d.surface.is_none_or(|surface| surface == id) => {
                let dismiss = button(center(text("Dismiss")))
                    .width(BUTTON.width)
                    .height(BUTTON.height)
                    .on_press(Message::Dismiss);
                stack![background, pin(dismiss).x(d.x).y(d.y)].into()
            }
            _ => background.into(),
        }
    }

    /// `extra_tick`: the runner still has work to retry on each tick
    /// (pinning), even after the button is revealed.
    pub fn subscription(&self, extra_tick: bool) -> Subscription<Message> {
        let surfaces = event::listen_with(|event, _status, id| match event {
            iced::Event::Window(window::Event::Opened { size, .. } | window::Event::Resized(size)) => {
                Some(Message::Surface(id, size))
            }
            iced::Event::Mouse(mouse::Event::CursorEntered) => Some(Message::CursorEntered(id)),
            _ => None,
        });
        if self.dismiss.is_none() || extra_tick {
            Subscription::batch([surfaces, iced::time::every(TICK).map(|_| Message::Tick)])
        } else {
            surfaces
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn overlay_started(ago: Duration) -> Overlay {
        let mut overlay = Overlay::new("test".into());
        overlay.started = Instant::now() - ago;
        overlay
    }

    #[test]
    fn stays_hidden_before_recovery_elapses() {
        let mut overlay = overlay_started(Duration::ZERO);
        overlay.reveal_if_due(Instant::now(), &mut rand::rng());
        assert_eq!(overlay.dismiss, None);
    }

    #[test]
    fn reveals_on_a_known_surface_within_bounds() {
        let id = window::Id::unique();
        let size = Size::new(1920.0, 1080.0);
        for _ in 0..100 {
            let mut overlay = overlay_started(Duration::from_secs(9));
            overlay.update(Message::Surface(id, size));
            overlay.reveal_if_due(Instant::now(), &mut rand::rng());
            let d = overlay.dismiss.expect("revealed");
            assert_eq!(d.surface, Some(id));
            assert!(d.x >= 0.0 && d.x + BUTTON.width <= size.width);
            assert!(d.y >= 0.0 && d.y + BUTTON.height <= size.height);
        }
    }

    #[test]
    fn picks_any_surface_not_just_one() {
        let surfaces = [window::Id::unique(), window::Id::unique()];
        let mut chosen = std::collections::HashSet::new();
        for _ in 0..100 {
            let mut overlay = overlay_started(Duration::from_secs(9));
            for id in surfaces {
                overlay.update(Message::Surface(id, Size::new(1920.0, 1080.0)));
            }
            overlay.reveal_if_due(Instant::now(), &mut rand::rng());
            chosen.insert(overlay.dismiss.expect("revealed").surface);
        }
        assert_eq!(chosen.len(), surfaces.len(), "FR-6: every monitor must be able to get the button");
    }

    #[test]
    fn reveals_everywhere_when_no_surface_is_known() {
        let mut overlay = overlay_started(Duration::from_secs(9));
        overlay.reveal_if_due(Instant::now(), &mut rand::rng());
        assert_eq!(overlay.dismiss.expect("revealed").surface, None);
    }

    #[test]
    fn position_is_not_regenerated_once_revealed() {
        let mut overlay = overlay_started(Duration::from_secs(9));
        overlay.reveal_if_due(Instant::now(), &mut rand::rng());
        let first = overlay.dismiss;
        overlay.reveal_if_due(Instant::now(), &mut rand::rng());
        assert_eq!(overlay.dismiss, first);
    }
}
