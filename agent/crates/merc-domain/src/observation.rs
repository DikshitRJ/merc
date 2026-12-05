//! What Observe saw for one token in one tick.
//!
//! Read and simulate tools bind to an observation id, so a re-run uses the same data.
//!
//! Imports: `merc-math` units and [`merc_math::Reserves`], `serde`, `schemars`, `uuid`, `chrono`.
//! Exports: [`Observation`], [`PoolState`], [`SwapEvent`], [`TokenKeys`], [`gap_bps`].

use std::collections::BTreeMap;

use chrono::{DateTime, Utc};
use merc_math::{Amount, Bps, Price, Reserves, Side, Token};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::DomainError;

/// One token's snapshot: redemption rate, pool state, recent swaps, keys and code hashes.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Observation {
    /// Observation id (`UUIDv7`). Receipts of read and simulate tools cite it.
    pub id: Uuid,
    /// The tick that made this observation.
    pub tick_id: Uuid,
    /// Observation time (UTC).
    pub at: DateTime<Utc>,
    /// The quoted token (HBARX or xSAUCE).
    #[schemars(with = "crate::schema_types::TokenSchema")]
    pub token: Token,
    /// Redemption value R (HBARX) or rho (xSAUCE), 1e8, rounded down.
    #[schemars(with = "crate::schema_types::MoneySchema")]
    pub rate: Price,
    /// The main pool of the token.
    pub pool: PoolState,
    /// Gap between rate and pool price in signed bps. Positive: the pool is below the rate.
    pub gap_bps: i32,
    /// Recent swaps in the pool, newest first.
    pub swaps: Vec<SwapEvent>,
    /// Token keys and pause state from the mirror node.
    pub keys: TokenKeys,
    /// Bytecode hash by contract address (vault, staking contracts, pools).
    pub code_hashes: BTreeMap<String, String>,
}

/// State of a pool at observation time.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct PoolState {
    /// Pool EVM address.
    pub address: String,
    /// Pool price (underlying per token), 1e8.
    #[schemars(with = "crate::schema_types::MoneySchema")]
    pub price: Price,
    /// Pool fee in bps.
    #[schemars(with = "u16")]
    pub fee_bps: Bps,
    /// Token reserve in base units (constant-product view).
    #[schemars(with = "crate::schema_types::MoneySchema")]
    pub reserve_token: Amount,
    /// Underlying reserve in base units (constant-product view).
    #[schemars(with = "crate::schema_types::MoneySchema")]
    pub reserve_underlying: Amount,
}

impl PoolState {
    /// The reserves as [`merc_math::Reserves`] for `simulate_swap`.
    #[must_use]
    pub const fn reserves(&self) -> Reserves {
        Reserves {
            token: self.reserve_token,
            underlying: self.reserve_underlying,
        }
    }
}

/// One swap seen in a pool.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SwapEvent {
    /// Hedera transaction id.
    pub tx_id: String,
    /// Trader account (`0.0.n` or EVM address).
    pub account: String,
    /// Trader side: `sell` means the trader sold the token into the pool.
    #[schemars(with = "crate::schema_types::SideSchema")]
    pub side: Side,
    /// Token amount in base units.
    #[schemars(with = "crate::schema_types::MoneySchema")]
    pub amount: Amount,
    /// Average swap price, 1e8.
    #[schemars(with = "crate::schema_types::MoneySchema")]
    pub price: Price,
    /// Consensus time.
    pub at: DateTime<Utc>,
}

/// Keys of an HTS token. A changed key is a watchdog trigger.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct TokenKeys {
    /// Admin key, if set.
    pub admin: Option<String>,
    /// Supply key, if set.
    pub supply: Option<String>,
    /// Pause key, if set.
    pub pause: Option<String>,
    /// KYC key, if set.
    pub kyc: Option<String>,
    /// Freeze key, if set.
    pub freeze: Option<String>,
    /// True when the token is paused.
    pub paused: bool,
}

/// Signed gap (rate − pool) / rate in bps, rounded toward zero.
///
/// Positive when the pool trades below the redemption rate (a buy opportunity).
///
/// # Errors
/// Returns [`DomainError::Math`] when `rate` is zero or a value does not fit in `i32`.
pub fn gap_bps(rate: Price, pool: Price) -> Result<i32, DomainError> {
    use merc_math::MathError;
    let rate_i = i128::try_from(rate.get()).map_err(|_| MathError::Overflow)?;
    let pool_i = i128::try_from(pool.get()).map_err(|_| MathError::Overflow)?;
    if rate_i == 0 {
        return Err(MathError::DivisionByZero.into());
    }
    let diff = rate_i.checked_sub(pool_i).ok_or(MathError::Overflow)?;
    let scaled = diff
        .checked_mul(i128::from(merc_math::BPS))
        .ok_or(MathError::Overflow)?;
    let gap = scaled.checked_div(rate_i).ok_or(MathError::Overflow)?;
    Ok(i32::try_from(gap).map_err(|_| MathError::Overflow)?)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gap_is_positive_when_pool_is_below_rate() {
        // 1.30 rate, 1.2350 pool: 5% below.
        assert_eq!(
            gap_bps(Price::new(130_000_000), Price::new(123_500_000)).unwrap(),
            500
        );
        assert_eq!(
            gap_bps(Price::new(130_000_000), Price::new(136_500_000)).unwrap(),
            -500
        );
    }

    #[test]
    fn gap_rejects_zero_rate() {
        assert!(gap_bps(Price::new(0), Price::new(1)).is_err());
    }
}
