use std::collections::VecDeque;
use std::process::{Child, Command};
use std::time::Duration;

use time::OffsetDateTime;

use crate::config::Config;
use crate::platform::{Pinner, WindowRef};
use crate::scheduler::Scheduler;

/// How often the daemon checks the clock and its overlay child. Coarser
/// than the 60s window each `time` entry matches, so this can't miss a
/// trigger (NFR-1).
const POLL_INTERVAL: Duration = Duration::from_secs(5);

/// Daemon mode (spec §4.5): owns the config and the clock, spawns one
/// `ais overlay <message>` child per trigger and supervises it (§5.3).
pub fn run(config: Config, pinner: Option<impl Pinner>) -> ! {
    let mut scheduler = Scheduler::new(config.interrupts);
    let mut queue: VecDeque<String> = VecDeque::new();
    let mut active: Option<Child> = None;

    loop {
        match OffsetDateTime::now_local() {
            Ok(now) => queue.extend(scheduler.poll(now).into_iter().map(str::to_owned)),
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

        std::thread::sleep(POLL_INTERVAL);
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
