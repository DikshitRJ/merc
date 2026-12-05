//! Judge output and the assumption card.
//!
//! Imports: `merc-math` units, `serde`, `schemars`, `uuid`.
//! Exports: [`Label`], [`LabelProbs`], [`Judgment`], [`Card`].

use std::collections::BTreeMap;

use merc_math::{Price, Prob, Token};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// Who is on the other side of the flow. Option ids match `prompts/decisions/judge.json`
/// and are stored in the database, so they never change.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum Label {
    /// A seller forced to sell now; backing is fine.
    ForcedLiquidation,
    /// A long-time holder exiting normally.
    HolderLeaving,
    /// A bot moving price between pools.
    ArbitrageBot,
    /// Many sellers reacting to news or fear.
    MarketPanic,
    /// A new or unexplained wallet.
    UnknownFreshWallet,
    /// Signs the backing is broken.
    ExploitPattern,
}

impl Label {
    /// Every label, in prompt order.
    pub const ALL: [Self; 6] = [
        Self::ForcedLiquidation,
        Self::HolderLeaving,
        Self::ArbitrageBot,
        Self::MarketPanic,
        Self::UnknownFreshWallet,
        Self::ExploitPattern,
    ];

    /// The stable option id (`forced_liquidation`, ...).
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::ForcedLiquidation => "forced_liquidation",
            Self::HolderLeaving => "holder_leaving",
            Self::ArbitrageBot => "arbitrage_bot",
            Self::MarketPanic => "market_panic",
            Self::UnknownFreshWallet => "unknown_fresh_wallet",
            Self::ExploitPattern => "exploit_pattern",
        }
    }

    /// Parses a stable option id.
    #[must_use]
    pub fn parse(text: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|l| l.as_str() == text)
    }
}

/// Probability of each label, in ppm.
pub type LabelProbs = BTreeMap<Label, Prob>;

/// The Judge step's answer for one tick.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Judgment {
    /// Judgment id.
    pub id: Uuid,
    /// The tick it belongs to.
    pub tick_id: Uuid,
    /// Top label.
    pub label: Label,
    /// Probability of each label (ppm).
    #[schemars(with = "BTreeMap<Label, u32>")]
    pub label_probs: LabelProbs,
    /// `rate_holds` probability from the decision model (ppm).
    #[schemars(with = "u32")]
    pub p_raw: Prob,
    /// Calibrated probability, rounded down (ppm).
    #[schemars(with = "u32")]
    pub p_used: Prob,
    /// True when the LLM took a second look.
    pub second_look: bool,
}

/// The assumption card: what Merc believes before it trades. Posted to HCS before execute.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Card {
    /// Card id.
    pub id: Uuid,
    /// The tick that made it.
    pub tick_id: Uuid,
    /// The RFQ it prices, if any.
    pub rfq_id: Option<Uuid>,
    /// The judgment it is based on, if any.
    pub judgment_id: Option<Uuid>,
    /// The token.
    #[schemars(with = "crate::schema_types::TokenSchema")]
    pub token: Token,
    /// Lowest redemption value assumed over the horizon, 1e8.
    #[schemars(with = "crate::schema_types::MoneySchema")]
    pub r_min: Price,
    /// Horizon in hours.
    pub horizon_h: u32,
    /// What to watch (keys, contracts, feeds) during the horizon.
    pub watch: Vec<String>,
    /// Seller label.
    pub label: Label,
    /// Calibrated probability that the rate holds (ppm).
    #[schemars(with = "u32")]
    pub p_used: Prob,
    /// SHA-256 of each prompt used, by prompt name.
    pub prompt_hashes: BTreeMap<String, String>,
    /// HCS sequence number on the decisions topic, once posted.
    pub hcs_seq: Option<u64>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn label_ids_match_the_judge_prompt() {
        for label in Label::ALL {
            let json = serde_json::to_string(&label).unwrap();
            assert_eq!(json, format!("\"{}\"", label.as_str()));
            assert_eq!(Label::parse(label.as_str()), Some(label));
        }
        assert_eq!(Label::parse("nope"), None);
    }
}
