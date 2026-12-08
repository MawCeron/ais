use std::{
    env, fmt, fs,
    path::{Path, PathBuf},
};

use serde::Deserialize;
use time::Time;
use time::macros::format_description;

#[derive(Debug, Deserialize)]
struct RawConfig {
    #[serde(rename = "interrupt", default)]
    interrupts: Vec<RawInterrupt>,
}

#[derive(Debug, Deserialize)]
struct RawInterrupt {
    time: String,
    message: String,
}

#[derive(Debug)]
pub struct Interrupt {
    pub time: Time,
    pub message: String,
}

#[derive(Debug)]
pub struct Config {
    pub interrupts: Vec<Interrupt>,
}

#[derive(Debug)]
pub enum ConfigError {
    NoConfigDir,
    Io(PathBuf, std::io::Error),
    Parse(PathBuf, toml::de::Error),
    InvalidTime { entry: usize, time: String },
    EmptyMessage { entry: usize },
}

impl fmt::Display for ConfigError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ConfigError::NoConfigDir => write!(
                f,
                "could not determine config directory (no XDG_CONFIG_HOME, HOME, or APPDATA set)"
            ),
            ConfigError::Io(path, err) => write!(f, "cannot read {}: {err}", path.display()),
            ConfigError::Parse(path, err) => write!(f, "malformed config {}: {err}", path.display()),
            ConfigError::InvalidTime { entry, time } => write!(
                f,
                "interrupt #{entry}: invalid time {time:?}, expected 24h HH:MM"
            ),
            ConfigError::EmptyMessage { entry } => {
                write!(f, "interrupt #{entry}: message must not be empty")
            }
        }
    }
}

impl std::error::Error for ConfigError {}

/// Resolves the config file path by checking, in order: `APPDATA`
/// (Windows), `XDG_CONFIG_HOME`, then `HOME` (Linux fallback). No
/// `cfg(target_os)` needed: `APPDATA` only exists on Windows, and it goes
/// first because Windows shells like Git Bash also set `HOME`.
pub fn config_path() -> Result<PathBuf, ConfigError> {
    if let Ok(appdata) = env::var("APPDATA") {
        return Ok(PathBuf::from(appdata).join("ais").join("config.toml"));
    }
    if let Ok(dir) = env::var("XDG_CONFIG_HOME") {
        return Ok(PathBuf::from(dir).join("ais").join("config.toml"));
    }
    if let Ok(home) = env::var("HOME") {
        return Ok(PathBuf::from(home).join(".config/ais/config.toml"));
    }
    Err(ConfigError::NoConfigDir)
}

const TIME_FORMAT: &[time::format_description::FormatItem<'_>] =
    format_description!("[hour repr:24]:[minute]");

impl Config {
    pub fn load() -> Result<Config, ConfigError> {
        let path = config_path()?;
        let raw = fs::read_to_string(&path).map_err(|e| ConfigError::Io(path.clone(), e))?;
        Self::parse(&raw, &path)
    }

    fn parse(raw: &str, path: &Path) -> Result<Config, ConfigError> {
        let raw: RawConfig = toml::from_str(raw).map_err(|e| ConfigError::Parse(path.to_path_buf(), e))?;

        let interrupts = raw
            .interrupts
            .into_iter()
            .enumerate()
            .map(|(i, entry)| {
                let time = Time::parse(&entry.time, TIME_FORMAT).map_err(|_| ConfigError::InvalidTime {
                    entry: i,
                    time: entry.time.clone(),
                })?;
                if entry.message.is_empty() {
                    return Err(ConfigError::EmptyMessage { entry: i });
                }
                Ok(Interrupt { time, message: entry.message })
            })
            .collect::<Result<Vec<_>, _>>()?;

        Ok(Config { interrupts })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_valid_entries() {
        let cfg = Config::parse(
            r#"
            [[interrupt]]
            time = "12:30"
            message = "Lunch time."
            "#,
            &PathBuf::from("test.toml"),
        )
        .unwrap();
        assert_eq!(cfg.interrupts.len(), 1);
        assert_eq!(cfg.interrupts[0].message, "Lunch time.");
        assert_eq!(cfg.interrupts[0].time.hour(), 12);
        assert_eq!(cfg.interrupts[0].time.minute(), 30);
    }

    #[test]
    fn rejects_invalid_time() {
        let err = Config::parse(
            r#"
            [[interrupt]]
            time = "25:99"
            message = "bad"
            "#,
            &PathBuf::from("test.toml"),
        )
        .unwrap_err();
        assert!(matches!(err, ConfigError::InvalidTime { .. }));
    }

    #[test]
    fn rejects_empty_message() {
        let err = Config::parse(
            r#"
            [[interrupt]]
            time = "08:00"
            message = ""
            "#,
            &PathBuf::from("test.toml"),
        )
        .unwrap_err();
        assert!(matches!(err, ConfigError::EmptyMessage { .. }));
    }

    #[test]
    fn rejects_malformed_toml() {
        let err = Config::parse("not valid toml [[", &PathBuf::from("test.toml")).unwrap_err();
        assert!(matches!(err, ConfigError::Parse(..)));
    }
}
