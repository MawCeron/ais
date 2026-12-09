// No console on Windows: the daemon starts at login and spawns the
// overlay, and a console window would show behind it, and closing that
// console would kill the overlay (FR-8). Fatal errors show a dialog
// there instead (`platform::fatal`).
#![cfg_attr(target_os = "windows", windows_subsystem = "windows")]

mod config;
mod daemon;
mod overlay;
mod platform;
mod scheduler;

use config::Config;

const USAGE: &str = "usage: ais [daemon] | ais overlay <message>";
/// Exit codes that mean "restarting won't help" (sysexits.h), so neither
/// systemd (`RestartPreventExitStatus`) nor `daemon::supervise` retries.
pub const EX_USAGE: i32 = 64;
pub const EX_CONFIG: i32 = 78;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.iter().map(String::as_str).collect::<Vec<_>>().as_slice() {
        [] | ["daemon"] => {
            // NFR-3 on Windows: Task Scheduler can't restart a crashed
            // process, so plain `ais` supervises `ais daemon` there. On
            // Linux systemd does that job.
            if cfg!(target_os = "windows") && args.is_empty() {
                daemon::supervise();
            }
            // FR-12: fail loudly on a missing/malformed config rather than
            // starting with silent defaults.
            let config = Config::load().unwrap_or_else(|err| platform::fatal(&format!("ais: {err}"), EX_CONFIG));
            let pinner = platform::recovery_pinner()
                .unwrap_or_else(|err| platform::fatal(&format!("ais: cannot initialize platform backend: {err}"), EX_CONFIG));
            daemon::run(config, pinner)
        }
        ["overlay", message] => {
            if let Err(err) = platform::run_overlay(message.to_string()) {
                platform::fatal(&format!("ais: overlay failed: {err}"), 1);
            }
        }
        _ => platform::fatal(USAGE, EX_USAGE),
    }
}
