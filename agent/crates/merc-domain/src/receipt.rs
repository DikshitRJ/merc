//! Tool receipts (docs/TOOLS.md §2).
//!
//! The hash is computed in `merc-tools` over the canonical JSON of tool, input, output and
//! snapshot. This module only holds the data.
//!
//! Imports: `serde`, `serde_json`, `schemars`, `uuid`, `chrono`.
//! Exports: [`ReceiptId`], [`Receipt`].

use std::fmt;

use chrono::{DateTime, Utc};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use uuid::Uuid;

use crate::{DomainError, Hash32};

/// Short receipt id that models cite: `t1`, `t2`, ... Unique within a session.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct ReceiptId(String);

impl ReceiptId {
    /// The id for the n-th receipt of a session (n ≥ 1).
    #[must_use]
    pub fn nth(n: u32) -> Self {
        Self(format!("t{}", n.max(1)))
    }

    /// Parses `t<n>` with n ≥ 1 and no leading zero.
    ///
    /// # Errors
    /// Returns [`DomainError::InvalidReceiptId`] otherwise.
    pub fn parse(text: &str) -> Result<Self, DomainError> {
        let ok = text.strip_prefix('t').is_some_and(|n| {
            !n.is_empty()
                && !n.starts_with('0')
                && n.len() <= 9
                && n.bytes().all(|c| c.is_ascii_digit())
        });
        if ok {
            Ok(Self(text.to_owned()))
        } else {
            Err(DomainError::InvalidReceiptId(text.to_owned()))
        }
    }

    /// The id text.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// The sequence number n of `t<n>`.
    #[must_use]
    pub fn number(&self) -> u32 {
        self.0.get(1..).and_then(|n| n.parse().ok()).unwrap_or(0)
    }
}

impl fmt::Display for ReceiptId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl TryFrom<String> for ReceiptId {
    type Error = DomainError;
    fn try_from(value: String) -> Result<Self, Self::Error> {
        Self::parse(&value)
    }
}

impl From<ReceiptId> for String {
    fn from(value: ReceiptId) -> Self {
        value.0
    }
}

impl JsonSchema for ReceiptId {
    fn schema_name() -> std::borrow::Cow<'static, str> {
        "ReceiptId".into()
    }

    fn json_schema(_: &mut schemars::SchemaGenerator) -> schemars::Schema {
        schemars::json_schema!({ "type": "string", "pattern": "^t[1-9][0-9]{0,8}$" })
    }
}

/// A stored tool call. Guard re-runs compute and simulate receipts and compares hashes.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Receipt {
    /// Short id the model cites.
    pub id: ReceiptId,
    /// Global receipt id (`UUIDv7`), the primary key in `receipts`.
    pub receipt: Uuid,
    /// The session (tick or RFQ) that made the call.
    pub tick_id: Uuid,
    /// Tool name.
    pub tool: String,
    /// Canonical tool input.
    pub input: Value,
    /// Tool output.
    pub output: Value,
    /// Observation the call is bound to, if any.
    pub snapshot: Option<Uuid>,
    /// SHA-256 of the canonical JSON of tool, input, output and snapshot.
    pub hash: Hash32,
    /// Call time (UTC).
    pub at: DateTime<Utc>,
}

impl Receipt {
    /// True when `value` appears as an integer (or a decimal string) anywhere in the input
    /// or output. Guard uses it to match a plan number to its receipt.
    #[must_use]
    pub fn mentions(&self, value: u128) -> bool {
        contains_integer(&self.output, value) || contains_integer(&self.input, value)
    }
}

/// Depth-first search for an integer in a JSON value.
fn contains_integer(json: &Value, value: u128) -> bool {
    match json {
        Value::Number(n) => n.as_u64().is_some_and(|v| u128::from(v) == value),
        Value::String(s) => s.parse::<u128>().is_ok_and(|v| v == value),
        Value::Array(items) => items.iter().any(|v| contains_integer(v, value)),
        Value::Object(map) => map.values().any(|v| contains_integer(v, value)),
        Value::Bool(_) | Value::Null => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn receipt_ids_are_validated() {
        assert_eq!(ReceiptId::parse("t7").unwrap().number(), 7);
        assert_eq!(ReceiptId::nth(12).as_str(), "t12");
        for bad in ["", "t", "t0", "t01", "x7", "t7a", "T7"] {
            assert!(ReceiptId::parse(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn mentions_finds_numbers_and_strings() {
        let r = Receipt {
            id: ReceiptId::nth(1),
            receipt: Uuid::nil(),
            tick_id: Uuid::nil(),
            tool: "fill_profit".into(),
            input: serde_json::json!({"a": 127_000_000_u64, "q": "1000000000000"}),
            output: serde_json::json!({"avg": 127_747_799_u64, "parts": [22_522_010_000_u64]}),
            snapshot: None,
            hash: Hash32::default(),
            at: DateTime::<Utc>::UNIX_EPOCH,
        };
        assert!(r.mentions(127_000_000));
        assert!(r.mentions(1_000_000_000_000));
        assert!(r.mentions(22_522_010_000));
        assert!(!r.mentions(5));

        // Values above u64::MAX travel as decimal strings (ADR 0025).
        let big = Receipt {
            output: serde_json::json!({"underlying": "66313426751535489345"}),
            ..r
        };
        assert!(big.mentions(66_313_426_751_535_489_345));
        assert!(!big.mentions(66_313_426_751_535_489_344));
    }
}
