//! LLM, decision-model and embedding providers for Merc, paid through x402.
//!
//! This crate holds the provider traits: [`Embedder`], [`DecisionModel`] (Triage and Judge)
//! and [`Llm`] (Investigate, Second look, Plan). M3 adds the traits and the fakes in `fake`
//! (feature `fake`). The real clients, x402 and the prompt loader arrive with M4
//! (`docs/PLAN.md`). It must not hold tools that move money. See `docs/CODEBASE.md`.
//!
//! Imports: `merc-domain` (answer types), `serde`, `serde_json`, `thiserror`.
//! Exports: [`Embedder`], [`ModelError`], [`DecisionModel`], [`TriageAnswer`], [`JudgeAnswer`],
//! [`Urgency`], [`Llm`], [`LlmStep`], [`ToolCaller`], [`ToolReply`] and the module `fake`.

mod decision;
mod embed;
#[cfg(any(test, feature = "fake"))]
pub mod fake;
mod llm;

pub use decision::{DecisionModel, JudgeAnswer, TriageAnswer, Urgency};
pub use embed::{Embedder, ModelError};
pub use llm::{Llm, LlmStep, ToolCaller, ToolReply};
