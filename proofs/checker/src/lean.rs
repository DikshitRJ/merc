//! Finds the Lean toolchain and runs Lean on one rendered file.
//!
//! [`LeanRunner::discover`] asks `lean` and `lake` once at start for the real compiler
//! path and `LEAN_PATH`, so each check runs `lean` directly (the same as `lake env lean`)
//! and a timeout kills the compiler itself. Imports: `tokio::process` to run Lean,
//! `sha2` for the library hash. Exports: [`LeanRunner`], [`Message`], [`Pos`],
//! [`RunOutcome`], [`LeanError`].

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::Duration;

use serde::Deserialize;
use sha2::{Digest, Sha256};
use tokio::io::AsyncWriteExt;
use tokio::process::Command;

/// The Lean toolchain and compiled library that checks run against.
#[derive(Debug, Clone)]
pub struct LeanRunner {
    /// Path of the real `lean` binary (not the elan proxy).
    pub lean_bin: PathBuf,
    /// `LEAN_PATH` from `lake env`: the `Merc` build folder and the core library.
    pub lean_path: OsString,
    /// Lean project folder. Lean runs with this working folder.
    pub proofs_dir: PathBuf,
    /// Lean version, for example `v4.36.0`.
    pub version: String,
    /// sha256 over every `.olean` file of the compiled `Merc` library.
    pub merc_hash: [u8; 32],
}

/// Failure to find or run Lean.
#[derive(Debug, thiserror::Error)]
pub enum LeanError {
    /// A process did not start.
    #[error("cannot run {cmd}: {source}")]
    Spawn {
        /// The command.
        cmd: String,
        /// The OS error.
        source: std::io::Error,
    },
    /// A discovery command exited with an error.
    #[error("{cmd} failed: {output}")]
    Failed {
        /// The command.
        cmd: String,
        /// Its stderr and stdout.
        output: String,
    },
    /// `lean --version` printed something unexpected.
    #[error("unexpected lean --version output: {0}")]
    Version(String),
    /// No `.olean` files: `lake build` has not run.
    #[error("no compiled Merc library in {0}; run lake build")]
    NoLibrary(PathBuf),
    /// A library file could not be read.
    #[error("cannot read {path}: {source}")]
    Read {
        /// The file or folder.
        path: PathBuf,
        /// The OS error.
        source: std::io::Error,
    },
}

/// Source position of a Lean message (1-based line, 0-based column).
#[derive(Debug, Clone, Copy, Default, Deserialize)]
pub struct Pos {
    /// Line, from 1.
    pub line: usize,
    /// Column, from 0.
    pub column: usize,
}

/// One message that `lean --json` prints.
#[derive(Debug, Clone, Deserialize)]
pub struct Message {
    /// `error`, `warning` or `information`.
    pub severity: String,
    /// Message text.
    pub data: String,
    /// Start position.
    #[serde(default)]
    pub pos: Pos,
    /// Message class, for example `runtime.maxHeartbeats`.
    #[serde(default)]
    pub kind: String,
}

/// Result of one Lean run.
#[derive(Debug, Clone)]
pub enum RunOutcome {
    /// Lean finished. Holds every message, including a synthetic error when Lean
    /// failed without printing one.
    Finished(Vec<Message>),
    /// Lean ran past the timeout and was killed.
    TimedOut,
}

impl LeanRunner {
    /// Finds the toolchain and the compiled `Merc` library for `proofs_dir`.
    ///
    /// Runs `lean --print-prefix`, `lean --version` and `lake env printenv LEAN_PATH`
    /// in `proofs_dir`, then hashes the `.olean` files under `.lake/build/lib/lean`.
    ///
    /// # Errors
    /// Returns [`LeanError`] when a command fails or the library is not built.
    pub fn discover(proofs_dir: &Path) -> Result<Self, LeanError> {
        let prefix = capture(Path::new("lean"), &["--print-prefix"], proofs_dir)?;
        let lean_bin = PathBuf::from(prefix.trim()).join("bin").join("lean");
        let version = parse_version(&capture(&lean_bin, &["--version"], proofs_dir)?)?;
        let lean_path = capture(
            Path::new("lake"),
            &["env", "printenv", "LEAN_PATH"],
            proofs_dir,
        )?;
        let merc_hash = library_hash(&proofs_dir.join(".lake/build/lib/lean"))?;
        Ok(Self {
            lean_bin,
            lean_path: OsString::from(lean_path.trim()),
            proofs_dir: proofs_dir.to_path_buf(),
            version,
            merc_hash,
        })
    }

    /// Runs `lean --stdin --json` on `source` and kills it after `timeout`.
    ///
    /// # Errors
    /// Returns [`LeanError::Spawn`] when Lean does not start or its pipes fail.
    pub async fn run(&self, source: &str, timeout: Duration) -> Result<RunOutcome, LeanError> {
        let spawn_err = |source| LeanError::Spawn {
            cmd: self.lean_bin.display().to_string(),
            source,
        };
        let mut child = Command::new(&self.lean_bin)
            .args(["--stdin", "--json"])
            .env_clear()
            .env("LEAN_PATH", &self.lean_path)
            .current_dir(&self.proofs_dir)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .kill_on_drop(true)
            .spawn()
            .map_err(spawn_err)?;
        if let Some(mut stdin) = child.stdin.take() {
            stdin
                .write_all(source.as_bytes())
                .await
                .map_err(spawn_err)?;
        }
        let Ok(output) = tokio::time::timeout(timeout, child.wait_with_output()).await else {
            // Dropping the future dropped the child, and kill_on_drop killed Lean.
            return Ok(RunOutcome::TimedOut);
        };
        let output = output.map_err(spawn_err)?;
        let mut messages = Vec::new();
        for line in String::from_utf8_lossy(&output.stdout)
            .lines()
            .filter(|l| !l.trim().is_empty())
        {
            messages.push(serde_json::from_str(line).unwrap_or_else(|_| error_message(line)));
        }
        if !output.status.success() && !messages.iter().any(|m| m.severity == "error") {
            let stderr = String::from_utf8_lossy(&output.stderr);
            messages.push(error_message(&format!(
                "lean exited with {}: {}",
                output.status,
                stderr.trim()
            )));
        }
        Ok(RunOutcome::Finished(messages))
    }
}

/// An error message at no position, for output that is not a Lean JSON message.
fn error_message(text: &str) -> Message {
    Message {
        severity: "error".into(),
        data: text.to_string(),
        pos: Pos::default(),
        kind: String::new(),
    }
}

/// Runs a discovery command and returns its stdout.
fn capture(cmd: &Path, args: &[&str], dir: &Path) -> Result<String, LeanError> {
    let name = format!("{} {}", cmd.display(), args.join(" "));
    let out = std::process::Command::new(cmd)
        .args(args)
        .current_dir(dir)
        .output()
        .map_err(|source| LeanError::Spawn {
            cmd: name.clone(),
            source,
        })?;
    if !out.status.success() {
        let output = format!(
            "{}{}",
            String::from_utf8_lossy(&out.stderr),
            String::from_utf8_lossy(&out.stdout)
        );
        return Err(LeanError::Failed { cmd: name, output });
    }
    Ok(String::from_utf8_lossy(&out.stdout).into_owned())
}

/// Reads `v4.36.0` from `Lean (version 4.36.0, x86_64-unknown-linux-gnu, ...)`.
fn parse_version(text: &str) -> Result<String, LeanError> {
    text.split_once("version ")
        .and_then(|(_, rest)| rest.split([',', ' ', ')']).next())
        .filter(|v| !v.is_empty())
        .map(|v| format!("v{v}"))
        .ok_or_else(|| LeanError::Version(text.trim().to_string()))
}

/// Hashes every `.olean` file under `root`, in path order: relative path, a zero byte,
/// the file length (8 bytes, little endian), then the file bytes.
fn library_hash(root: &Path) -> Result<[u8; 32], LeanError> {
    let mut files = Vec::new();
    collect_oleans(root, &mut files)?;
    if files.is_empty() {
        return Err(LeanError::NoLibrary(root.to_path_buf()));
    }
    files.sort();
    let mut hasher = Sha256::new();
    for path in files {
        let bytes = std::fs::read(&path).map_err(|source| LeanError::Read {
            path: path.clone(),
            source,
        })?;
        let rel = path.strip_prefix(root).unwrap_or(&path);
        hasher.update(rel.to_string_lossy().as_bytes());
        hasher.update([0]);
        hasher.update((bytes.len() as u64).to_le_bytes());
        hasher.update(&bytes);
    }
    Ok(hasher.finalize().into())
}

/// Adds every `.olean` file under `dir` to `out`.
fn collect_oleans(dir: &Path, out: &mut Vec<PathBuf>) -> Result<(), LeanError> {
    let read_err = |source| LeanError::Read {
        path: dir.to_path_buf(),
        source,
    };
    let entries = match std::fs::read_dir(dir) {
        Ok(entries) => entries,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        Err(e) => return Err(read_err(e)),
    };
    for entry in entries {
        let path = entry.map_err(read_err)?.path();
        if path.is_dir() {
            collect_oleans(&path, out)?;
        } else if path.extension().is_some_and(|e| e == "olean") {
            out.push(path);
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::parse_version;

    #[test]
    fn reads_the_version() {
        let text = "Lean (version 4.36.0, x86_64-unknown-linux-gnu, commit 611c, Release)";
        assert_eq!(parse_version(text).ok(), Some("v4.36.0".to_string()));
        assert!(parse_version("nonsense").is_err());
    }
}
