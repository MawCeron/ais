mod config;
mod daemon;
mod overlay;
mod platform;
mod scheduler;

use config::Config;
use platform::NativePinner;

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
            daemon::run(config, native_pinner())
        }
        ["overlay", message] => {
            if let Err(err) = overlay::windowed::run(native_pinner(), message.to_string()) {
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

fn native_pinner() -> NativePinner {
    NativePinner::new().unwrap_or_else(|err| {
        eprintln!("ais: cannot initialize platform backend: {err}");
        std::process::exit(1);
    })
}
