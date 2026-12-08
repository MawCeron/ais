mod config;
mod daemon;
mod overlay;
mod platform;
mod scheduler;

use config::Config;
use platform::stub::StubPinner;

const USAGE: &str = "usage: ais [daemon] | ais overlay <message>";

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    // TODO(step 3): swap StubPinner for platform::linux's D-Bus-backed Pinner.
    match args.iter().map(String::as_str).collect::<Vec<_>>().as_slice() {
        [] | ["daemon"] => {
            // FR-12: fail loudly on a missing/malformed config rather than
            // starting with silent defaults.
            let config = Config::load().unwrap_or_else(|err| {
                eprintln!("ais: {err}");
                std::process::exit(1);
            });
            daemon::run(config, StubPinner)
        }
        ["overlay", message] => {
            if let Err(err) = overlay::run(StubPinner, message.to_string()) {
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
