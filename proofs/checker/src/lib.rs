//! lean-checker: HTTP service that checks Merc plans with Lean 4.
//!
//! `POST /check` renders a Lean file from a template (and an optional LLM proof body
//! for a registered statement), runs Lean with a timeout and returns pass, or the
//! failing side condition with its values. `GET /health` returns the Lean version
//! and the hash of the compiled `Merc` library. The API is in docs/PROOFS.md §6.
//!
//! Exports: [`router`], [`Checker`], [`LeanRunner`], [`Settings`], [`Config`] and the
//! request and response types in [`check`].
//! Modules: `api` (HTTP), `check` (one check), `config` (environment), `guard`
//! (forbidden tokens), `lean` (runs Lean), `render` (templates).

pub mod api;
pub mod check;
pub mod config;
pub mod guard;
pub mod lean;
pub mod render;

pub use api::router;
pub use check::{
    CheckError, CheckRequest, CheckResponse, Checker, Failed, Kind, ProofBody, Status,
};
pub use config::{Config, ConfigError, Settings};
pub use lean::{LeanError, LeanRunner};
