//! Deterministic step graphs for Merc, built on graph-flow (docs/ARCHITECTURE.md §4).
//!
//! The tick graph has twelve steps: Observe, Triage, Investigate, Judge, Second look, Gate, Pull,
//! Plan, Prove, Guard, Execute and Learn. Edges are fixed in code; only Triage, Investigate,
//! Judge and Plan use models, and only when the budget mode allows them. [`Engine`] stores each session in Postgres after every step.
//! Commit before execute: the Execute step posts the card to HCS and waits for consensus
//! before it sends a transaction. This is the only crate that enables the `locked` feature of
//! `merc-tools`, and only `execute.rs` builds `LockedTools`.
//!
//! The RFQ graph arrives with M5. See `docs/CODEBASE.md` and `agent/crates/merc-graph/AGENTS.md`.
//!
//! Imports: `graph-flow`, `merc-tools`, `merc-chain`, `merc-store`, `merc-models`, `merc-domain`.
//! Exports: [`Engine`], [`TickReport`], [`Env`], [`Chain`], [`GraphConfig`], [`Target`],
//! [`Topics`], [`OffchainLimits`], [`Step`], [`TickState`], [`GraphError`].

mod budget;
mod config;
mod engine;
mod env;
mod error;
mod execute;
mod guard;
mod observe;
mod plan;
mod state;
mod step;
mod think;

pub use config::{GraphConfig, OffchainLimits, Target, Topics};
pub use engine::{Engine, TickReport};
pub use env::{Chain, Env};
pub use error::GraphError;
pub use state::{GateResult, GuardResult, ProveState, TickState};
pub use step::Step;
