use std::collections::VecDeque;
use std::process::{Child, Command};
use std::sync::mpsc::{self, RecvTimeoutError};
use std::time::Duration;

use time::OffsetDateTime;

use crate::config::{self, Config};
use crate::platform::{Pinner, Tray, TrayAction, WindowRef};
use crate::scheduler::Scheduler;

/// How often the daemon checks the clock and its overlay child. Coarser
/// than the 60s window each `time` entry matches, so this can't miss a
/// trigger (NFR-1).
const POLL_INTERVAL: Duration = Duration::from_secs(5);
/// How close the next interrupt must be for the tray to show it's coming.
const SOON_MINUTES: u16 = 5;

/// Daemon mode (spec §4.5): owns the config and the clock, spawns one
/// `ais overlay <message>` child per trigger and supervises it (§5.3).
pub fn run(config: Config, pinner: Option<impl Pinner>) -> ! {
    let mut scheduler = Scheduler::new(config.interrupts);
    let mut queue: VecDeque<String> = VecDeque::new();
    let mut active: Option<Child> = None;

    // `actions_tx` stays owned here so `recv_timeout` below never sees a
    // disconnected channel, tray or not.
    let (actions_tx, actions) = mpsc::channel();
    let tray = config::config_path()
        .map_err(Into::into)
        .and_then(|path| Tray::spawn(path, actions_tx.clone()))
        .inspect_err(|err| eprintln!("ais: running without a tray icon: {err}"))
        .ok();
    let mut config_error: Option<String> = None;
    let mut shown_status = (String::new(), false);

    loop {
        match OffsetDateTime::now_local() {
            Ok(now) => {
                queue.extend(scheduler.poll(now).into_iter().map(str::to_owned));
                let status = status_text(&scheduler, now, config_error.as_deref());
                if let Some(tray) = &tray
                    && status != shown_status
                {
                    tray.set_status(status.0.clone(), status.1);
                    shown_status = status;
                }
            }
            Err(err) => eprintln!("ais: could not determine local time ({err}), skipping this check"),
        }

        if let Some(child) = &mut active {
            match child.try_wait() {
                Ok(None) => {}
                Ok(Some(status)) => {
                    if !status.success() {
                        // R-1: overlay died without dismissing; release its pin.
                        // Deliberately not relaunched, so a crash loop can't
                        // turn into a permanent block.
                        eprintln!("ais: overlay exited abnormally ({status})");
                        if let Some(pinner) = &pinner
                            && let Err(err) = pinner.unpin(WindowRef(child.id() as u64))
                        {
                            eprintln!("ais: unpin after overlay failure failed: {err}");
                        }
                    }
                    active = None;
                }
                Err(err) => {
                    eprintln!("ais: cannot check overlay process: {err}");
                    active = None;
                }
            }
        }

        if active.is_none()
            && let Some(message) = queue.pop_front()
        {
            active = spawn_overlay(&message);
        }

        match actions.recv_timeout(POLL_INTERVAL) {
            // FR-12 still holds: a broken config is reported and the
            // running one is kept, never replaced by defaults.
            Ok(TrayAction::Reload) => match Config::load() {
                Ok(config) => {
                    scheduler.replace(config.interrupts);
                    config_error = None;
                }
                Err(err) => {
                    eprintln!("ais: reload failed, keeping the current config: {err}");
                    config_error = Some(err.to_string());
                }
            },
            // A running overlay is its own process and finishes normally.
            Ok(TrayAction::Quit) => std::process::exit(0),
            Err(RecvTimeoutError::Timeout | RecvTimeoutError::Disconnected) => {}
        }
    }
}

/// Tray text, and whether the next interrupt is `SOON_MINUTES` away or less.
fn status_text(scheduler: &Scheduler, now: OffsetDateTime, config_error: Option<&str>) -> (String, bool) {
    let next = scheduler.next_after(now);
    let soon = next.is_some_and(|(time, _)| {
        let minute_of_day = |h: u8, m: u8| u16::from(h) * 60 + u16::from(m);
        let until = (minute_of_day(time.hour(), time.minute()) + 24 * 60 - minute_of_day(now.hour(), now.minute()))
            % (24 * 60);
        until <= SOON_MINUTES
    });
    if let Some(err) = config_error {
        return (format!("Config error, still using the previous one: {err}"), soon);
    }
    match next {
        Some((time, message)) => (format!("Next: {:02}:{:02} · {message}", time.hour(), time.minute()), soon),
        None => ("No interrupts configured".to_string(), false),
    }
}

fn spawn_overlay(message: &str) -> Option<Child> {
    let exe = match std::env::current_exe() {
        Ok(exe) => exe,
        Err(err) => {
            eprintln!("ais: cannot locate own executable, interrupt skipped: {err}");
            return None;
        }
    };
    Command::new(exe)
        .arg("overlay")
        .arg(message)
        .spawn()
        .inspect_err(|err| eprintln!("ais: cannot start overlay, interrupt skipped: {err}"))
        .ok()
}
