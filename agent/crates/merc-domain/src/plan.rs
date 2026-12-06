//! The plan the Plan step returns (docs/TOOLS.md §9).
//!
//! Every number is `{ "value": <int or decimal string>, "receipt": "<id>" }`. Guard rejects a plan whose numbers
//! do not match a receipt.
//!
//! Imports: `merc-math` units, `serde`, `schemars`.
//! Exports: [`Cited`], [`PlanBand`], [`ExitRoute`], [`ProofBody`], [`Plan`], [`Citation`].

use merc_math::{Amount, Price, Side, Token};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::{DomainError, ReceiptId};

/// A number together with the receipt that produced it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Cited<T> {
    /// The integer value (a 1e8 price or base units). A decimal string is accepted too.
    pub value: T,
    /// Id of the receipt that holds this value.
    pub receipt: ReceiptId,
}

impl<T> JsonSchema for Cited<T> {
    fn schema_name() -> std::borrow::Cow<'static, str> {
        "Cited".into()
    }

    fn json_schema(generator: &mut schemars::SchemaGenerator) -> schemars::Schema {
        let receipt = generator.subschema_for::<ReceiptId>();
        schemars::json_schema!({
            "type": "object",
            "properties": {
                "value": generator.subschema_for::<crate::schema_types::MoneySchema>(),
                "receipt": receipt
            },
            "required": ["value", "receipt"],
            "additionalProperties": false
        })
    }
}

/// One band of the plan: a price range and the amount to place.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct PlanBand {
    /// Buy or sell side.
    #[schemars(with = "crate::schema_types::SideSchema")]
    pub side: Side,
    /// Lower price edge, 1e8.
    pub lower: Cited<Price>,
    /// Upper price edge, 1e8.
    pub upper: Cited<Price>,
    /// Amount in base units (underlying for buy, token for sell).
    pub amount: Cited<Amount>,
}

/// How Merc exits a bought position.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ExitRoute {
    /// Redeem through the staking contract.
    Redeem,
    /// Sell back into the pool.
    SellBack,
    /// Hold the position.
    Hold,
}

/// An LLM proof body for lean-checker (docs/PROOFS.md §5).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ProofBody {
    /// Statement id, for example `stmt_buy_band_v1`.
    pub statement_id: String,
    /// Lean tactic block.
    pub body: String,
}

/// The plan JSON of docs/TOOLS.md §9.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Plan {
    /// The token the bands quote.
    #[schemars(with = "crate::schema_types::TokenSchema")]
    pub token: Token,
    /// Pool EVM address.
    pub pool: String,
    /// One or two bands (at most one per side).
    pub bands: Vec<PlanBand>,
    /// Expected profit in base units of the underlying.
    pub expected_profit: Cited<Amount>,
    /// Worst-case loss bound L in base units of the underlying.
    pub loss_bound: Cited<Amount>,
    /// Exit route.
    pub exit_route: ExitRoute,
    /// Free text for the record. Never parsed for numbers.
    #[serde(default)]
    pub notes: String,
    /// Optional LLM proof body.
    #[serde(default)]
    pub proof: Option<ProofBody>,
}

/// One cited number in a plan, with its JSON path.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Citation<'a> {
    /// Path such as `bands[0].lower`.
    pub path: String,
    /// The raw integer value.
    pub value: u128,
    /// The cited receipt id.
    pub receipt: &'a ReceiptId,
}

impl Plan {
    /// Every cited number in the plan, in a fixed order.
    #[must_use]
    pub fn citations(&self) -> Vec<Citation<'_>> {
        let mut out = Vec::new();
        for (i, band) in self.bands.iter().enumerate() {
            out.push(Citation {
                path: format!("bands[{i}].lower"),
                value: band.lower.value.get(),
                receipt: &band.lower.receipt,
            });
            out.push(Citation {
                path: format!("bands[{i}].upper"),
                value: band.upper.value.get(),
                receipt: &band.upper.receipt,
            });
            out.push(Citation {
                path: format!("bands[{i}].amount"),
                value: band.amount.value.get(),
                receipt: &band.amount.receipt,
            });
        }
        out.push(Citation {
            path: "expected_profit".to_owned(),
            value: self.expected_profit.value.get(),
            receipt: &self.expected_profit.receipt,
        });
        out.push(Citation {
            path: "loss_bound".to_owned(),
            value: self.loss_bound.value.get(),
            receipt: &self.loss_bound.receipt,
        });
        out
    }

    /// The band for `side`, if the plan has one.
    #[must_use]
    pub fn band(&self, side: Side) -> Option<&PlanBand> {
        self.bands.iter().find(|b| b.side == side)
    }

    /// Checks the structure: one or two bands, at most one per side, `0 < lower < upper`, a
    /// non-zero lower edge and amount, and a quoted token (HBARX or xSAUCE).
    ///
    /// # Errors
    /// Returns [`DomainError::InvalidPlan`] naming the broken rule.
    pub fn validate(&self) -> Result<(), DomainError> {
        if !matches!(self.token, Token::Hbarx | Token::Xsauce) {
            return Err(DomainError::InvalidPlan("token must be HBARX or xSAUCE"));
        }
        if self.bands.is_empty() || self.bands.len() > 2 {
            return Err(DomainError::InvalidPlan("a plan has one or two bands"));
        }
        let per_side = |side| self.bands.iter().filter(|b| b.side == side).count();
        if per_side(Side::Buy) > 1 || per_side(Side::Sell) > 1 {
            return Err(DomainError::InvalidPlan("at most one band per side"));
        }
        for band in &self.bands {
            if band.lower.value.get() == 0 {
                return Err(DomainError::InvalidPlan(
                    "band lower edge must be above zero",
                ));
            }
            if band.lower.value >= band.upper.value {
                return Err(DomainError::InvalidPlan(
                    "band lower edge must be below upper edge",
                ));
            }
            if band.amount.value.get() == 0 {
                return Err(DomainError::InvalidPlan("band amount must be above zero"));
            }
        }
        Ok(())
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// The plan example from docs/TOOLS.md §9, with a real pool address.
    pub(crate) const TOOLS_EXAMPLE: &str = r#"{
      "token": "HBARX",
      "pool": "0x00000000000000000000000000000000004a3b2c",
      "bands": [
        { "side": "buy",  "lower": {"value": 127000000, "receipt": "t8"},
                          "upper": {"value": 128500000, "receipt": "t8"},
                          "amount": {"value": 1277500000000, "receipt": "t11"} },
        { "side": "sell", "lower": {"value": 130500000, "receipt": "t13"},
                          "upper": {"value": 132000000, "receipt": "t13"},
                          "amount": {"value": 500000000000, "receipt": "t14"} }
      ],
      "expected_profit": {"value": 22522010000, "receipt": "t8"},
      "loss_bound":      {"value": 63875000000, "receipt": "t9"},
      "exit_route": "redeem",
      "notes": "keep room for 2 more chunks",
      "proof": null
    }"#;

    #[test]
    fn tools_example_parses_and_round_trips() {
        let plan: Plan = serde_json::from_str(TOOLS_EXAMPLE).unwrap();
        plan.validate().unwrap();
        assert_eq!(plan.citations().len(), 8);
        assert_eq!(
            plan.band(Side::Buy).unwrap().lower.value,
            Price::new(127_000_000)
        );
        let again: Plan = serde_json::from_str(&serde_json::to_string(&plan).unwrap()).unwrap();
        assert_eq!(again, plan);
    }

    #[test]
    fn unknown_fields_and_bad_receipt_ids_are_rejected() {
        let extra = TOOLS_EXAMPLE.replacen("\"notes\"", "\"size_hint\": 1, \"notes\"", 1);
        assert!(serde_json::from_str::<Plan>(&extra).is_err());
        let bad_id = TOOLS_EXAMPLE.replacen("\"t8\"", "\"receipt-8\"", 1);
        assert!(serde_json::from_str::<Plan>(&bad_id).is_err());
    }

    // Review #50: a zero lower edge fails `avg_fill` later, so validate must reject it.
    #[test]
    fn validate_rejects_a_zero_lower_edge() {
        let mut plan: Plan = serde_json::from_str(TOOLS_EXAMPLE).unwrap();
        plan.bands[0].lower.value = Price::new(0);
        assert!(plan.validate().is_err());
        plan.bands[0].lower.value = Price::new(1);
        plan.validate().unwrap();
    }

    #[test]
    fn validate_rejects_inverted_band_and_two_buys() {
        let mut plan: Plan = serde_json::from_str(TOOLS_EXAMPLE).unwrap();
        plan.bands[0].lower.value = Price::new(129_000_000);
        assert!(plan.validate().is_err());

        let mut plan: Plan = serde_json::from_str(TOOLS_EXAMPLE).unwrap();
        plan.bands[1].side = Side::Buy;
        assert!(plan.validate().is_err());
    }
}
