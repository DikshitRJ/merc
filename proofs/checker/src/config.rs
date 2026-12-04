//! Service settings read from the environment.
//!
//! Imports: `std::env` for variables. Exports: [`Settings`], [`Config`], [`ConfigError`].

use std::env;
use std::net::SocketAddr;
use std::path::PathBuf;
use std::time::Duration;

/// Per-check settings of a [`crate::Checker`].
#[derive(Debug, Clone)]
pub struct Settings {
    /// Folder with `<kind>.lean.tmpl` files.
    pub templates_dir: PathBuf,
    /// Folder with `<statement_id>.lean` files for LLM proof bodies.
    pub statements_dir: PathBuf,
    /// Wall-clock limit for one Lean run (`LEAN_TIMEOUT_SECS`).
    pub timeout: Duration,
    /// Maximum number of Lean runs at the same time (`LEAN_MAX_JOBS`).
    pub max_jobs: usize,
}

/// Full service configuration.
#[derive(Debug, Clone)]
pub struct Config {
    /// Lean project folder with `lakefile.toml` and the built `Merc` library.
    pub proofs_dir: PathBuf,
    /// Check settings.
    pub settings: Settings,
    /// Listen address (`LEAN_CHECKER_ADDR`).
    pub addr: SocketAddr,
}

/// A variable that is set but cannot be parsed.
#[derive(Debug, thiserror::Error)]
#[error("environment variable {name} has a bad value {value:?}")]
pub struct ConfigError {
    /// Variable name.
    pub name: &'static str,
    /// The value that failed to parse.
    pub value: String,
}

impl Config {
    /// Reads the configuration from the environment.
    ///
    /// Variables and defaults: `MERC_PROOFS_DIR` (`.`), `LEAN_TEMPLATES_DIR`
    /// (`<proofs>/checker/templates`), `LEAN_STATEMENTS_DIR` (`<proofs>/checker/statements`),
    /// `LEAN_TIMEOUT_SECS` (10), `LEAN_MAX_JOBS` (2), `LEAN_CHECKER_ADDR` (`0.0.0.0:8090`).
    ///
    /// # Errors
    /// Returns [`ConfigError`] for a number or address that does not parse, or a zero.
    pub fn from_env() -> Result<Self, ConfigError> {
        let proofs_dir = PathBuf::from(var("MERC_PROOFS_DIR").unwrap_or_else(|| ".".into()));
        let templates_dir = var("LEAN_TEMPLATES_DIR")
            .map_or_else(|| proofs_dir.join("checker/templates"), PathBuf::from);
        let statements_dir = var("LEAN_STATEMENTS_DIR")
            .map_or_else(|| proofs_dir.join("checker/statements"), PathBuf::from);
        let timeout = Duration::from_secs(parse("LEAN_TIMEOUT_SECS", 10)?);
        let max_jobs = parse("LEAN_MAX_JOBS", 2)?;
        let addr = parse("LEAN_CHECKER_ADDR", SocketAddr::from(([0, 0, 0, 0], 8090)))?;
        Ok(Self {
            proofs_dir,
            settings: Settings {
                templates_dir,
                statements_dir,
                timeout,
                max_jobs,
            },
            addr,
        })
    }
}

/// Returns a non-empty variable.
fn var(name: &str) -> Option<String> {
    env::var(name).ok().filter(|v| !v.trim().is_empty())
}

/// Parses `name` or returns `default` when it is unset. Rejects a parsed zero number.
fn parse<T: std::str::FromStr + ToString>(
    name: &'static str,
    default: T,
) -> Result<T, ConfigError> {
    let Some(value) = var(name) else {
        return Ok(default);
    };
    match value.trim().parse::<T>() {
        Ok(parsed) if parsed.to_string() != "0" => Ok(parsed),
        _ => Err(ConfigError { name, value }),
    }
}
