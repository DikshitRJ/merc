//! LLM, decision-model and embedding providers for Merc, paid through x402.
//!
//! This crate holds the provider traits. M3 adds only [`Embedder`]; the LLM, decision model,
//! x402 and prompt loader arrive with M4 (`docs/PLAN.md`). It must not hold tools that move
//! money. See `docs/CODEBASE.md`.
//!
//! Imports: `thiserror`.
//! Exports: [`Embedder`], [`ModelError`].

mod embed;

pub use embed::{Embedder, ModelError};
