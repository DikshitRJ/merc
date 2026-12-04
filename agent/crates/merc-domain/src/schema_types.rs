//! Schema-only mirrors of `merc-math` enums, so JSON schemas list the allowed values.
//!
//! `merc-math` must not depend on `schemars`, so these types copy the serde names of
//! [`merc_math::Token`] and [`merc_math::Side`]. A test keeps them in sync.
//!
//! Imports: `schemars`, `serde`.
//! Exports (crate only): `TokenSchema`, `SideSchema`.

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
