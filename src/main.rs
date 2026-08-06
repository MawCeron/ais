mod config;
mod overlay;
mod platform;
mod scheduler;

use std::sync::mpsc;
use std::time::Duration;

use config::Config;
use platform::stub::StubPinner;
use scheduler::Scheduler;
use time::OffsetDateTime;

/// How often the scheduler checks the clock. Coarser than the 60s window
/// each `time` entry matches, so this can't miss a trigger (NFR-1).
const POLL_INTERVAL: Duration = Duration::from_secs(5);

fn main() {
    // FR-12: fail loudly on a missing/malformed config rather than
    // starting with silent defaults.
    let config = Config::load().unwrap_or_else(|err| {
        eprintln!("ais: {err}");
        std::process::exit(1);
    });

    let (tx, rx) = mpsc::channel::<String>();
    std::thread::spawn(move || {
        let mut scheduler = Scheduler::new(config.interrupts);
        loop {
            std::thread::sleep(POLL_INTERVAL);
            let Ok(now) = OffsetDateTime::now_local() else {
                eprintln!("ais: could not determine local time, skipping this check");
                continue;
            };
            for message in scheduler.poll(now) {
                // Overlay may be mid-interrupt already; that's fine, the
                // receiver just processes triggers as they arrive.
                let _ = tx.send(message.to_string());
            }
        }
    });

    // TODO(step 3): swap StubPinner for platform::linux's D-Bus-backed Pinner.
    if let Err(err) = overlay::run(StubPinner, rx) {
        eprintln!("ais: overlay failed: {err}");
        std::process::exit(1);
    }
}
