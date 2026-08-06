use std::sync::mpsc::Receiver;
use std::time::{Duration, Instant};

use eframe::egui;
use rand::{Rng, RngExt};

use crate::platform::{MonitorInfo, Pinner, WindowRef};

/// Mandatory wait before the dismiss control appears (FR-5).
const RECOVERY: Duration = Duration::from_secs(8);
const DISMISS_BUTTON_SIZE: egui::Vec2 = egui::vec2(160.0, 48.0);

#[derive(Debug, Clone, PartialEq)]
struct DismissButton {
    monitor_index: usize,
    x: f32,
    y: f32,
}

/// Pure state machine (spec §4.4), decoupled from egui so it's testable
/// without a display: `Idle` -> `Active` (dismiss hidden) -> `Active`
/// (dismiss revealed) -> `Idle`.
#[derive(Debug, Clone, PartialEq)]
enum OverlayState {
    Idle,
    Active { message: String, triggered_at: Instant, dismiss: Option<DismissButton> },
}

impl OverlayState {
    fn trigger(message: String, now: Instant) -> Self {
        OverlayState::Active { message, triggered_at: now, dismiss: None }
    }

    /// Reveals the dismiss control once the recovery window has elapsed
    /// (FR-5/FR-6). No-op while Idle or once already revealed.
    fn tick(&mut self, now: Instant, monitors: &[MonitorInfo], rng: &mut impl Rng) {
        if let OverlayState::Active { triggered_at, dismiss, .. } = self
            && dismiss.is_none()
            && now.duration_since(*triggered_at) >= RECOVERY
            && !monitors.is_empty()
        {
            *dismiss = Some(random_dismiss_position(monitors, rng));
        }
    }

    fn dismiss(&mut self) {
        *self = OverlayState::Idle;
    }
}

fn random_dismiss_position(monitors: &[MonitorInfo], rng: &mut impl Rng) -> DismissButton {
    let monitor_index = rng.random_range(0..monitors.len());
    let m = &monitors[monitor_index];
    let max_x = (m.width as f32 - DISMISS_BUTTON_SIZE.x).max(0.0);
    let max_y = (m.height as f32 - DISMISS_BUTTON_SIZE.y).max(0.0);
    DismissButton { monitor_index, x: rng.random_range(0.0..=max_x), y: rng.random_range(0.0..=max_y) }
}

struct OverlayApp<P: Pinner> {
    pinner: P,
    // Same handle passed to every `pin`/`unpin` call: the D-Bus contract
    // (spec §5.1) identifies windows by pid, and every overlay viewport in
    // this process shares one pid. Disambiguating which viewport is which
    // on the extension side is a platform::linux concern (step 3), not
    // this state machine's.
    window_ref: WindowRef,
    trigger_rx: Receiver<String>,
    state: OverlayState,
    monitors: Vec<MonitorInfo>,
    rng: rand::rngs::ThreadRng,
}

impl<P: Pinner> OverlayApp<P> {
    fn new(pinner: P, trigger_rx: Receiver<String>) -> Self {
        OverlayApp {
            pinner,
            window_ref: WindowRef(std::process::id() as u64),
            trigger_rx,
            state: OverlayState::Idle,
            monitors: Vec::new(),
            rng: rand::rng(),
        }
    }

    fn start_interrupt(&mut self, message: String) {
        match self.pinner.list_monitors() {
            Ok(monitors) if !monitors.is_empty() => {
                for index in 0..monitors.len() {
                    if let Err(err) = self.pinner.pin(self.window_ref, index) {
                        eprintln!("ais: failed to pin overlay on monitor {index}: {err}");
                    }
                }
                self.monitors = monitors;
                self.state = OverlayState::trigger(message, Instant::now());
            }
            Ok(_) => eprintln!("ais: interrupt skipped, no monitors reported"),
            Err(err) => eprintln!("ais: interrupt skipped, failed to list monitors: {err}"),
        }
    }

    fn dismiss(&mut self) {
        for index in 0..self.monitors.len() {
            if let Err(err) = self.pinner.unpin(self.window_ref) {
                eprintln!("ais: failed to unpin overlay on monitor {index}: {err}");
            }
        }
        self.monitors.clear();
        self.state.dismiss();
    }
}

impl<P: Pinner> eframe::App for OverlayApp<P> {
    /// Called every pass, including while the (permanently hidden) root
    /// viewport is not shown — this is where all polling and per-monitor
    /// viewport spawning happens. The root `ui()` below stays empty.
    fn logic(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        if matches!(self.state, OverlayState::Idle)
            && let Ok(message) = self.trigger_rx.try_recv()
        {
            self.start_interrupt(message);
        }

        if matches!(self.state, OverlayState::Idle) {
            ctx.request_repaint_after(Duration::from_secs(1));
            return;
        }

        self.state.tick(Instant::now(), &self.monitors, &mut self.rng);

        let OverlayState::Active { message, dismiss, .. } = &self.state else {
            unreachable!("checked non-Idle above")
        };
        let message = message.clone();
        let dismiss = dismiss.clone();

        let mut dismiss_clicked = false;
        for (index, monitor) in self.monitors.clone().iter().enumerate() {
            let viewport_id = egui::ViewportId::from_hash_of(("ais-overlay", index));
            let builder = egui::ViewportBuilder::default()
                .with_fullscreen(true)
                .with_decorations(false)
                .with_resizable(false)
                .with_position(egui::pos2(monitor.x as f32, monitor.y as f32))
                .with_inner_size(egui::vec2(monitor.width as f32, monitor.height as f32));

            let this_dismiss = dismiss.as_ref().filter(|d| d.monitor_index == index);
            let message = message.clone();
            let clicked = ctx.show_viewport_immediate(viewport_id, builder, |ui, _class| {
                // FR-8: no window-manager close action is honored.
                if ui.ctx().input(|i| i.viewport().close_requested()) {
                    ui.ctx().send_viewport_cmd(egui::ViewportCommand::CancelClose);
                }
                let mut clicked = false;
                egui::CentralPanel::default().frame(egui::Frame::default().fill(egui::Color32::BLACK)).show(
                    ui,
                    |ui| {
                        ui.centered_and_justified(|ui| {
                            ui.label(egui::RichText::new(&message).size(32.0).color(egui::Color32::WHITE));
                        });
                        if let Some(d) = this_dismiss {
                            egui::Area::new(egui::Id::new(("ais-dismiss", index)))
                                .fixed_pos(egui::pos2(d.x, d.y))
                                .show(ui.ctx(), |ui| {
                                    if ui.add_sized(DISMISS_BUTTON_SIZE, egui::Button::new("Dismiss")).clicked() {
                                        clicked = true;
                                    }
                                });
                        }
                    },
                );
                clicked
            });
            dismiss_clicked |= clicked;
        }

        if dismiss_clicked {
            self.dismiss();
        }
        ctx.request_repaint_after(Duration::from_millis(100));
    }

    /// Root viewport stays empty and hidden (see `NativeOptions` in `run`);
    /// all real UI happens in per-monitor viewports spawned from `logic`.
    fn ui(&mut self, _ui: &mut egui::Ui, _frame: &mut eframe::Frame) {}
}

/// Runs the overlay UI. Blocks until the window event loop exits. New
/// interrupts are received from `trigger_rx` (fed by the scheduler polling
/// loop in `main.rs`).
pub fn run<P: Pinner + 'static>(pinner: P, trigger_rx: Receiver<String>) -> eframe::Result<()> {
    let native_options =
        eframe::NativeOptions { viewport: egui::ViewportBuilder::default().with_visible(false), ..Default::default() };
    eframe::run_native("ais", native_options, Box::new(move |_cc| Ok(Box::new(OverlayApp::new(pinner, trigger_rx)))))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn monitor() -> MonitorInfo {
        MonitorInfo { index: 0, width: 1920, height: 1080, x: 0, y: 0 }
    }

    #[test]
    fn stays_hidden_before_recovery_elapses() {
        let mut state = OverlayState::trigger("test".into(), Instant::now());
        let mut rng = rand::rng();
        state.tick(Instant::now(), &[monitor()], &mut rng);
        assert!(matches!(state, OverlayState::Active { dismiss: None, .. }));
    }

    #[test]
    fn reveals_dismiss_after_recovery_elapses() {
        let triggered_at = Instant::now() - Duration::from_secs(9);
        let mut state = OverlayState::Active { message: "test".into(), triggered_at, dismiss: None };
        let mut rng = rand::rng();
        state.tick(Instant::now(), &[monitor()], &mut rng);
        assert!(matches!(state, OverlayState::Active { dismiss: Some(_), .. }));
    }

    #[test]
    fn dismiss_position_stays_within_monitor_bounds() {
        let mut rng = rand::rng();
        let monitors = [monitor()];
        for _ in 0..100 {
            let d = random_dismiss_position(&monitors, &mut rng);
            assert!(d.x >= 0.0 && d.x + DISMISS_BUTTON_SIZE.x <= monitors[0].width as f32);
            assert!(d.y >= 0.0 && d.y + DISMISS_BUTTON_SIZE.y <= monitors[0].height as f32);
        }
    }

    #[test]
    fn dismiss_resets_to_idle() {
        let mut state = OverlayState::trigger("test".into(), Instant::now());
        state.dismiss();
        assert_eq!(state, OverlayState::Idle);
    }
}
