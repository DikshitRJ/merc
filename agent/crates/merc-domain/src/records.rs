//! Records the store keeps for ticks, actions, fills, learning, payments and HCS.
//!
//! Imports: `merc-math` units, `serde`, `schemars`, `uuid`, `chrono`.
//! Exports: [`TickKind`], [`TickOutcome`], [`ActionCall`], [`ActionStatus`],
//! [`ExecutedAction`], [`FillSource`], [`Fill`], [`Markout`], [`PostMortem`], [`Lesson`],
//! [`Payment`], [`HcsTopic`], [`HcsEnvelope`], [`HcsMessage`].

use chrono::{DateTime, Utc};
use merc_math::{Amount, Pnl, Price, Side, Token};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use uuid::Uuid;

use crate::Label;

/// Defines a string enum with stable `snake_case` ids for the database.
macro_rules! text_enum {
    ($(#[$meta:meta])* $name:ident { $($(#[$vmeta:meta])* $variant:ident => $text:literal),+ $(,)? }) => {
        $(#[$meta])*
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
        #[serde(rename_all = "snake_case")]
        pub enum $name { $($(#[$vmeta])* $variant),+ }

        impl $name {
            /// Every variant.
            pub const ALL: &'static [Self] = &[$(Self::$variant),+];

            /// The stable id stored in the database.
            #[must_use]
            pub const fn as_str(self) -> &'static str {
                match self { $(Self::$variant => $text),+ }
            }

            /// Parses a stable id.
            #[must_use]
            pub fn parse(text: &str) -> Option<Self> {
                Self::ALL.iter().copied().find(|v| v.as_str() == text)
            }
        }
    };
}

text_enum! {
    /// Kind of session.
    TickKind {
        /// A market tick.
        Tick => "tick",
        /// An RFQ session.
        Rfq => "rfq",
    }
}

text_enum! {
    /// How a session ended.
    TickOutcome {
        /// Still running.
        Open => "open",
        /// Triage below threshold: no model call, no action.
        Quiet => "quiet",
        /// Decided not to trade.
        NoTrade => "no_trade",
        /// Pulled the buy side.
        Pulled => "pulled",
        /// Bands placed or quote signed.
        Executed => "executed",
        /// Guard rejected the plan.
        Rejected => "rejected",
        /// Waiting for the guardian.
        AwaitingGuardian => "awaiting_guardian",
        /// A step failed; retried next tick.
        Failed => "failed",
    }
}

text_enum! {
    /// Chain call made by Execute.
    ActionCall {
        /// `MercVault.setBands`.
        SetBands => "set_bands",
        /// `MercVault.pullBuySide`.
        PullBuySide => "pull_buy_side",
        /// EIP-712 quote signature.
        SignQuote => "sign_quote",
        /// `MercVault.redeem`.
        Redeem => "redeem",
        /// `MercVault.mintAtValue`.
        MintAtValue => "mint_at_value",
        /// `MercVault.heartbeat`.
        Heartbeat => "heartbeat",
        /// `MercVault.watchdog`.
        Watchdog => "watchdog",
        /// Scheduled transaction for the guardian.
        ScheduleGuardian => "schedule_guardian",
    }
}

text_enum! {
    /// Progress of an action.
    ActionStatus {
        /// Recorded, not sent.
        Pending => "pending",
        /// Sent, waiting for the receipt.
        Sent => "sent",
        /// Succeeded on chain.
        Confirmed => "confirmed",
        /// Reverted or failed.
        Failed => "failed",
    }
}

text_enum! {
    /// Where a fill came from.
    FillSource {
        /// A seller swapped into a band.
        Band => "band",
        /// A seller filled an RFQ quote.
        Quote => "quote",
        /// Merc exited a position.
        Exit => "exit",
    }
}

text_enum! {
    /// HCS stream (one topic each).
    HcsTopic {
        /// Cards, plans, proof hashes, RFQ quotes.
        Decisions => "decisions",
        /// Triage answers, labels, p.
        Judgments => "judgments",
        /// Daily books and payments.
        Ledger => "ledger",
        /// Post-mortems and lessons.
        Playbook => "playbook",
        /// Watchdog trips, mode changes, upgrades.
        Ops => "ops",
    }
}

/// An action Execute sent or tried to send. One row per (session, step, call).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ExecutedAction {
    /// Action id.
    pub id: Uuid,
    /// Session id.
    pub tick_id: Uuid,
    /// Plan, if the action carries one.
    pub plan_id: Option<Uuid>,
    /// Graph step that sent it (idempotency key with `tick_id` and `call`).
    pub step: String,
    /// Chain call.
    pub call: ActionCall,
    /// Hedera transaction id or EVM hash, once sent.
    pub tx_id: Option<String>,
    /// Progress.
    pub status: ActionStatus,
}

/// A trade fill.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Fill {
    /// Fill id.
    pub id: Uuid,
    /// Source.
    pub source: FillSource,
    /// Action that placed the band, if any.
    pub action_id: Option<Uuid>,
    /// RFQ quote, if any.
    pub quote_id: Option<Uuid>,
    /// Token.
    #[schemars(with = "crate::schema_types::TokenSchema")]
    pub token: Token,
    /// Merc's side.
    #[schemars(with = "crate::schema_types::SideSchema")]
    pub side: Side,
    /// Token amount in base units.
    #[schemars(with = "crate::schema_types::MoneySchema")]
    pub amount: Amount,
    /// Average price, 1e8.
    #[schemars(with = "crate::schema_types::MoneySchema")]
    pub avg_price: Price,
    /// Transaction id.
    pub tx_id: String,
    /// Seller label at fill time.
    pub label: Option<Label>,
    /// Realised P&L in base units of the underlying, once closed.
    #[schemars(with = "Option<crate::schema_types::SignedMoneySchema>")]
    pub pnl: Option<Pnl>,
    /// Fill time.
    pub at: DateTime<Utc>,
    /// Close time, once the position is closed.
    pub closed_at: Option<DateTime<Utc>>,
}

/// Markout of a fill at one horizon: `(m(t+h) − p_fill) / p_fill`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Markout {
    /// The fill.
    pub fill_id: Uuid,
    /// Horizon in seconds.
    pub horizon_s: u32,
    /// Markout in signed bps.
    pub markout_bps: i32,
}

/// A post-mortem after a fill. Cites fills as evidence.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct PostMortem {
    /// Post-mortem id.
    pub id: Uuid,
    /// Structured body written by the cheap LLM.
    pub body: Value,
    /// Fills it cites.
    pub fills: Vec<Uuid>,
}

/// A playbook lesson. Stored only when every cited fill exists and is closed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Lesson {
    /// Lesson id.
    pub id: Uuid,
    /// Lesson text.
    pub text: String,
    /// Fills cited as evidence.
    pub evidence_fills: Vec<Uuid>,
    /// HCS sequence on the playbook topic, once posted.
    pub hcs_seq: Option<u64>,
}

/// A paid model or data call.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Payment {
    /// Payment id.
    pub id: Uuid,
    /// Session, if any.
    pub tick_id: Option<Uuid>,
    /// Kind: `llm`, `decision`, `embedding`, `data`, `topup`.
    pub kind: String,
    /// Model or data source id.
    pub model: String,
    /// Cost in micro-USD (1e-6 USD).
    pub usd_micros: u64,
    /// Base transaction hash of the x402 payment, if any.
    pub base_tx: Option<String>,
    /// Payment time.
    pub at: DateTime<Utc>,
}

/// The JSON every HCS message carries (docs/ARCHITECTURE.md, HCS topics).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct HcsEnvelope {
    /// Schema id, for example `merc.card.v1`.
    pub schema: String,
    /// Creation time.
    pub ts: DateTime<Utc>,
    /// Message body.
    pub body: Value,
}

/// A message that reached consensus on a topic.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct HcsMessage {
    /// Stream.
    pub stream: HcsTopic,
    /// Topic id (`0.0.n`).
    pub topic: String,
    /// Sequence number on the topic.
    pub seq: u64,
    /// Consensus time.
    pub consensus_at: DateTime<Utc>,
    /// The envelope.
    pub body: HcsEnvelope,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn text_enums_round_trip() {
        for call in ActionCall::ALL {
            assert_eq!(ActionCall::parse(call.as_str()), Some(*call));
            assert_eq!(serde_json::to_value(call).unwrap(), call.as_str());
        }
        for outcome in TickOutcome::ALL {
            assert_eq!(TickOutcome::parse(outcome.as_str()), Some(*outcome));
            assert_eq!(serde_json::to_value(outcome).unwrap(), outcome.as_str());
        }
        assert_eq!(HcsTopic::parse("ops"), Some(HcsTopic::Ops));
        assert_eq!(FillSource::parse("nope"), None);
    }
}
