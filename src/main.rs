// No console on Windows: the daemon starts at login and spawns the
// overlay, and a console window would show behind it, and closing that
// console would kill the overlay (FR-8). Output then goes nowhere there.
#![cfg_attr(target_os = "windows", windows_subsystem = "windows")]

mod config;
mod daemon;
mod overlay;
mod platform;
mod scheduler;

use config::Config;

const USAGE: &str = "usage: ais [daemon] | ais overlay <message>";

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.iter().map(String::as_str).collect::<Vec<_>>().as_slice() {
        [] | ["daemon"] => {
            // FR-12: fail loudly on a missing/malformed config rather than
            // starting with silent defaults.
            let config = Config::load().unwrap_or_else(|err| {
                eprintln!("ais: {err}");
                std::process::exit(1);
            });
            let pinner = platform::recovery_pinner().unwrap_or_else(|err| {
                eprintln!("ais: cannot initialize platform backend: {err}");
                std::process::exit(1);
            });
            daemon::run(config, pinner)
        }
        ["overlay", message] => {
            if let Err(err) = platform::run_overlay(message.to_string()) {
                eprintln!("ais: overlay failed: {err}");
                std::process::exit(1);
            }
        }
        _ => {
            eprintln!("{USAGE}");
            std::process::exit(2);
        }
    }
}
