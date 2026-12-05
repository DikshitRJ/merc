//! Typed filters of the `query_history` tool (docs/TOOLS.md §3).
//!
//! Each kind maps to one prepared statement in `merc-store`. The model never writes SQL.
//!
//! Imports: `merc-math` units, `serde`, `schemars`, `chrono`.
//! Exports: [`HistoryKind`], [`HistoryOutcome`], [`HistorySort`], [`HistoryQuery`].

use chrono::{DateTime, Utc};
use merc_math::{Amount, Side, Token};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::{DomainError, Label};

/// What to list.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum HistoryKind {
    /// Fills.
    Fill,
    /// RFQ quotes.
    Quote,
    /// RFQ sessions.
    Rfq,
    /// Assumption cards.
    Card,
    /// Judge labels.
    Label,
    /// Post-mortems.
    PostMortem,
    /// x402 payments.
    Payment,
    /// Execute actions.
    Action,
}

/// Fill outcome filter.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum HistoryOutcome {
    /// Closed with P&L > 0.
    Profit,
    /// Closed with P&L ≤ 0.
    Loss,
    /// Not closed.
    Open,
}

/// Sort order.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum HistorySort {
    /// Newest first.
    #[default]
    TimeDesc,
    /// Highest P&L first (fills only; others fall back to time).
    PnlDesc,
    /// Lowest P&L first (fills only; others fall back to time).
    PnlAsc,
}

/// The `query_history` input. Every field is optional except `kind`. Unknown fields fail.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct HistoryQuery {
    /// What to list.
    pub kind: HistoryKind,
    /// Token filter.
    #[serde(default)]
    #[schemars(with = "Option<crate::schema_types::TokenSchema>")]
    pub token: Option<Token>,
    /// Label filter (fills, cards, labels).
    #[serde(default)]
    pub label: Option<Label>,
    /// Side filter (fills).
    #[serde(default)]
    #[schemars(with = "Option<crate::schema_types::SideSchema>")]
    pub side: Option<Side>,
    /// From time, inclusive.
    #[serde(default)]
    pub from: Option<DateTime<Utc>>,
    /// To time, exclusive.
    #[serde(default)]
    pub to: Option<DateTime<Utc>>,
    /// Outcome filter (fills).
    #[serde(default)]
    pub outcome: Option<HistoryOutcome>,
    /// Minimum amount in base units (fills, RFQs).
    #[serde(default)]
    #[schemars(with = "Option<crate::schema_types::MoneySchema>")]
    pub min_amount: Option<Amount>,
    /// Maximum amount in base units (fills, RFQs).
    #[serde(default)]
    #[schemars(with = "Option<crate::schema_types::MoneySchema>")]
    pub max_amount: Option<Amount>,
    /// Sort order.
    #[serde(default)]
    pub sort: HistorySort,
    /// Page size, 1 to 50. Default 20.
    #[serde(default = "default_limit")]
    pub limit: u32,
    /// Page number from 0.
    #[serde(default)]
    pub page: u32,
}

/// Default page size.
const fn default_limit() -> u32 {
    20
}

impl HistoryQuery {
    /// Largest allowed page size.
    pub const MAX_LIMIT: u32 = 50;

    /// A query for `kind` with every filter empty.
    #[must_use]
    pub const fn new(kind: HistoryKind) -> Self {
        Self {
            kind,
            token: None,
            label: None,
            side: None,
            from: None,
            to: None,
            outcome: None,
            min_amount: None,
            max_amount: None,
            sort: HistorySort::TimeDesc,
            limit: default_limit(),
            page: 0,
        }
    }

    /// Checks `1 ≤ limit ≤ 50`, `from < to` and `min_amount ≤ max_amount`.
    ///
    /// # Errors
    /// Returns [`DomainError::InvalidQuery`] naming the broken rule.
    pub fn validate(&self) -> Result<(), DomainError> {
        if self.limit == 0 || self.limit > Self::MAX_LIMIT {
            return Err(DomainError::InvalidQuery("limit must be 1 to 50"));
        }
        if let (Some(from), Some(to)) = (self.from, self.to)
            && from >= to
        {
            return Err(DomainError::InvalidQuery("from must be before to"));
        }
        if let (Some(min), Some(max)) = (self.min_amount, self.max_amount)
            && min > max
        {
            return Err(DomainError::InvalidQuery(
                "min_amount must not exceed max_amount",
            ));
        }
        Ok(())
    }

    /// Row offset of the page: `page × limit`, saturating.
    #[must_use]
    pub const fn offset(&self) -> u64 {
        (self.page as u64).saturating_mul(self.limit as u64)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_and_limits() {
        let q: HistoryQuery = serde_json::from_str(r#"{"kind":"fill"}"#).unwrap();
        assert_eq!(q, HistoryQuery::new(HistoryKind::Fill));
        q.validate().unwrap();

        let big: HistoryQuery = serde_json::from_str(r#"{"kind":"fill","limit":51}"#).unwrap();
        assert!(big.validate().is_err());
        let mut page = HistoryQuery::new(HistoryKind::Card);
        page.page = 3;
        assert_eq!(page.offset(), 60);
    }

    #[test]
    fn unknown_fields_and_kinds_fail() {
        assert!(serde_json::from_str::<HistoryQuery>(r#"{"kind":"fill","sql":"drop"}"#).is_err());
        assert!(serde_json::from_str::<HistoryQuery>(r#"{"kind":"wallets"}"#).is_err());
        assert!(serde_json::from_str::<HistoryQuery>(r#"{"token":"HBARX"}"#).is_err());
    }

    #[test]
    fn full_tools_example_parses() {
        let q: HistoryQuery = serde_json::from_str(
            r#"{"kind":"fill","token":"HBARX","label":"forced_liquidation","side":"buy",
                "from":"2026-12-01T00:00:00Z","to":"2026-12-08T00:00:00Z","outcome":"profit",
                "min_amount":0,"max_amount":1000,"sort":"pnl_desc","limit":20,"page":0}"#,
        )
        .unwrap();
        q.validate().unwrap();
        assert_eq!(q.sort, HistorySort::PnlDesc);
    }
}
