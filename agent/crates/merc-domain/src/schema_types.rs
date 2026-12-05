//! Schema-only mirrors of `merc-math` enums, so JSON schemas list the allowed values.
//!
//! `merc-math` must not depend on `schemars`, so these types copy the serde names of
//! [`merc_math::Token`] and [`merc_math::Side`]. A test keeps them in sync.
//!
//! Money fields also use [`MoneySchema`] and [`SignedMoneySchema`]: an integer or a decimal
//! string, because money above `u64::MAX` travels as a string (ADR 0025).
//!
//! Imports: `schemars`, `serde`.
//! Exports (crate only): `TokenSchema`, `SideSchema`, `MoneySchema`, `SignedMoneySchema`.

use schemars::JsonSchema;
use serde::Serialize;

/// Token names as they appear in JSON.
#[derive(Serialize, JsonSchema)]
#[allow(dead_code)]
pub(crate) enum TokenSchema {
    /// Native HBAR.
    #[serde(rename = "HBAR")]
    Hbar,
    /// Wrapped HBAR.
    #[serde(rename = "WHBAR")]
    Whbar,
    /// Stader staked HBAR.
    #[serde(rename = "HBARX")]
    Hbarx,
    /// Merc vault share.
    #[serde(rename = "mHBAR")]
    Mhbar,
    /// `SaucerSwap` token.
    #[serde(rename = "SAUCE")]
    Sauce,
    /// Infinity Pool staked SAUCE.
    #[serde(rename = "xSAUCE")]
    Xsauce,
    /// USD Coin.
    #[serde(rename = "USDC")]
    Usdc,
}

/// A `u128` price or amount: a JSON integer, or a decimal string above `u64::MAX`.
pub(crate) struct MoneySchema;

impl JsonSchema for MoneySchema {
    fn schema_name() -> std::borrow::Cow<'static, str> {
        "Money".into()
    }

    fn json_schema(_: &mut schemars::SchemaGenerator) -> schemars::Schema {
        schemars::json_schema!({
            "description": "Non-negative integer. Use a decimal string above 18446744073709551615.",
            "anyOf": [
                { "type": "integer", "minimum": 0 },
                { "type": "string", "pattern": "^[0-9]+$" }
            ]
        })
    }
}

/// An `i128` profit or loss: a JSON integer, or a decimal string outside the 64-bit range.
pub(crate) struct SignedMoneySchema;

impl JsonSchema for SignedMoneySchema {
    fn schema_name() -> std::borrow::Cow<'static, str> {
        "SignedMoney".into()
    }

    fn json_schema(_: &mut schemars::SchemaGenerator) -> schemars::Schema {
        schemars::json_schema!({
            "description": "Integer. Use a decimal string outside the 64-bit range.",
            "anyOf": [
                { "type": "integer" },
                { "type": "string", "pattern": "^-?[0-9]+$" }
            ]
        })
    }
}

/// Side names as they appear in JSON.
#[derive(Serialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
#[allow(dead_code)]
pub(crate) enum SideSchema {
    /// Merc buys tokens.
    Buy,
    /// Merc sells tokens.
    Sell,
}

#[cfg(test)]
mod tests {
    use super::*;
    use merc_math::{Side, Token};

    #[test]
    fn mirrors_match_merc_math_names() {
        let pairs = [
            (TokenSchema::Hbar, Token::Hbar),
            (TokenSchema::Whbar, Token::Whbar),
            (TokenSchema::Hbarx, Token::Hbarx),
            (TokenSchema::Mhbar, Token::Mhbar),
            (TokenSchema::Sauce, Token::Sauce),
            (TokenSchema::Xsauce, Token::Xsauce),
            (TokenSchema::Usdc, Token::Usdc),
        ];
        for (mirror, token) in pairs {
            assert_eq!(
                serde_json::to_value(mirror).unwrap(),
                serde_json::to_value(token).unwrap()
            );
        }
        assert_eq!(
            serde_json::to_value(SideSchema::Buy).unwrap(),
            serde_json::to_value(Side::Buy).unwrap()
        );
        assert_eq!(
            serde_json::to_value(SideSchema::Sell).unwrap(),
            serde_json::to_value(Side::Sell).unwrap()
        );
    }
}
