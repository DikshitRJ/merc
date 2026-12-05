//! Domain types shared by every Merc crate.
//!
//! This crate owns the types that cross crate boundaries: observations, cards, plans,
//! receipts, RFQ replies, history filters and the records the store keeps. Every type has
//! serde and a `schemars` JSON schema. Money stays in the integer units of `merc-math`.
//!
//! This crate must not do I/O. See `docs/CODEBASE.md` and `agent/crates/merc-domain/AGENTS.md`.
//!
//! Imports: `merc-math` (units), `serde`, `schemars`, `uuid`, `chrono`, `thiserror`.
//!
//! Exports: the `merc-math` units, [`Observation`], [`Card`], [`Judgment`], [`Label`],
//! [`Plan`], [`Receipt`], [`RfqReply`], [`HistoryQuery`], the record types in [`records`]
//! and [`DomainError`].

pub mod card;
mod error;
pub mod hash;
pub mod history;
pub mod observation;
pub mod plan;
pub mod receipt;
pub mod records;
pub mod rfq;
mod schema_types;
pub mod serde_util;

#[cfg(test)]
mod money_tests;
#[cfg(test)]
mod schema_tests;

pub use card::{Card, Judgment, Label, LabelProbs};
pub use error::DomainError;
pub use hash::{EvmAddress, Hash32};
pub use history::{HistoryKind, HistoryOutcome, HistoryQuery, HistorySort};
pub use merc_math::{Amount, Bps, Pnl, Price, Prob, Resolved, Side, Token};
pub use observation::{Observation, PoolState, SwapEvent, TokenKeys, gap_bps};
pub use plan::{Citation, Cited, ExitRoute, Plan, PlanBand, ProofBody};
pub use receipt::{Receipt, ReceiptId};
pub use records::{
    ActionCall, ActionStatus, ExecutedAction, Fill, FillSource, HcsEnvelope, HcsMessage, HcsTopic,
    Lesson, Markout, Payment, PostMortem, TickKind, TickOutcome,
};
pub use rfq::{RfqReply, RfqStatus, SignedQuote};
