//! LLM, decision-model and embedding providers for Merc, paid through x402.
//!
//! The provider traits are [`Embedder`], [`DecisionModel`] (Triage and Judge) and [`Llm`]
//! (Investigate, Second look, Plan). The real clients are [`CloudflareLlm`], [`JevClient`] and
//! [`CloudflareEmbedder`] over a [`Gateway`] that pays with x402 ([`X402Payer`]). The prompt
//! loader ([`PromptStore`]) and the budget ([`BudgetTracker`]) live here too. Scripted fakes are
//! in `fake` (feature `fake`). It must not hold tools that move money. See `docs/CODEBASE.md`.
//!
//! Imports: `merc-domain` (answer types), `serde_json`, `reqwest`, `x402-reqwest`, `sha2`,
//! `thiserror`.
//! Exports: the traits and answer types, the three clients, [`Gateway`], the x402 payer and
//! payment log, the budget types, the prompt loader and the module `fake`.

mod budget;
mod compat;
mod decision;
mod embed;
#[cfg(any(test, feature = "fake"))]
pub mod fake;
mod gateway;
mod jev;
mod llm;
mod prompts;
mod tooldef;
mod x402;

pub use budget::{
    BudgetConfig, BudgetMode, BudgetState, BudgetTracker, parse_usd_micros, worth_a_strong_call,
};
pub use compat::{CloudflareEmbedder, CloudflareLlm, LlmConfig};
pub use decision::{DecisionModel, JudgeAnswer, TriageAnswer, Urgency};
pub use embed::{Embedder, ModelError};
pub use gateway::Gateway;
pub use jev::{JevClient, JevConfig, ppm_of};
pub use llm::{Llm, LlmStep, ToolCaller, ToolReply};
pub use prompts::{
    KNOWN_PLACEHOLDERS, ModelSlot, OutputKind, PromptError, PromptSet, PromptStore, StepPrompt,
    fence_data,
};
pub use tooldef::ToolDef;
pub use x402::{
    CallContext, DEFAULT_TIMEOUT_SECS, PayerConfig, PaymentKind, PaymentLog, X402Payer,
    ledger_batches, paid,
};
