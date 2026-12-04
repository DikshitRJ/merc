//! Forward-looking prices: tomorrow's xSAUCE ratio and the RFQ price bound.
//!
//! Formulas from `docs/TOOLS.md` §4 and `docs/IDEA.md` §15. Prices are 1e8-scaled.
//!
//! Imports: [`crate::rounding`] (checked, directed arithmetic), [`crate::units`].
//! Exports: [`ratio_forecast`], [`RatioForecast`], [`rfq_bound`].

use serde::{Deserialize, Serialize};

use crate::MathError;
use crate::rounding::{div_down, div_up, mul, mul_div_down, mul_div_up};
use crate::units::{Amount, BPS, Bps, PRICE_SCALE, Price};

/// Result of [`ratio_forecast`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct RatioForecast {
    /// SAUCE that the buyback adds to the pool, σ·Rev / P, in SAUCE base units, rounded down.
    pub buyback: Amount,
    /// rho with the buyback scaled by (1 − u), rounded down.
    pub low: Price,
    /// `rho_next = rho + σ·Rev / (P·X)`, rounded down.
    pub mid: Price,
    /// rho with the buyback scaled by (1 + u), rounded up.
    pub high: Price,
}

/// Tomorrow's xSAUCE ratio: `rho_next = rho + σ·Rev / (P·X)`, as low, mid and high.
///
/// - `rho`: today's ratio, SAUCE per xSAUCE, 1e8-scaled.
/// - `revenue`: today's revenue in USDC base units (6 decimals, the same as SAUCE).
/// - `share`: σ, the share of revenue that buys SAUCE for the pool, in bps.
/// - `sauce_price`: P, USD per SAUCE, 1e8-scaled.
/// - `supply`: X, xSAUCE supply in base units.
/// - `uncertainty`: u, the model's doubt about the rest of the day, in bps. Low and high
///   scale the buyback by (1 − u) and (1 + u).
///
/// # Errors
/// Returns [`MathError::DivisionByZero`] if `sauce_price` or `supply` is zero, and
/// [`MathError::Overflow`] if a product does not fit in `u128`.
pub fn ratio_forecast(
    rho: Price,
    revenue: Amount,
    share: Bps,
    sauce_price: Price,
    supply: Amount,
    uncertainty: Bps,
) -> Result<RatioForecast, MathError> {
    let bps = u128::from(BPS);
    let usd_to_pool = mul(revenue.get(), u128::from(share.get()))?;
    let denom = mul(bps, sauce_price.get())?;
    let buyback_down = mul_div_down(usd_to_pool, PRICE_SCALE, denom)?;
    let buyback_up = mul_div_up(usd_to_pool, PRICE_SCALE, denom)?;

    let step_down = mul_div_down(buyback_down, PRICE_SCALE, supply.get())?;
    let step_up = mul_div_up(buyback_up, PRICE_SCALE, supply.get())?;
    let u = u128::from(uncertainty.get());
    let low_step = div_down(mul(step_down, bps.saturating_sub(u))?, bps)?;
    let high_step = div_up(mul(step_up, bps.saturating_add(u))?, bps)?;

    let shift = |step: u128| {
        rho.get()
            .checked_add(step)
            .map(Price::new)
            .ok_or(MathError::Overflow)
    };
    Ok(RatioForecast {
        buyback: Amount::new(buyback_down),
        low: shift(low_step)?,
        mid: shift(step_down)?,
        high: shift(high_step)?,
    })
}

/// Highest price Merc may pay in an RFQ: `bound = r_min − m`.
///
/// Exact in 1e8 units, so the rounding is down by construction.
///
/// # Errors
/// Returns [`MathError::Underflow`] if `margin` is above `r_min`.
pub fn rfq_bound(r_min: Price, margin: Price) -> Result<Price, MathError> {
    r_min
        .get()
        .checked_sub(margin.get())
        .map(Price::new)
        .ok_or(MathError::Underflow)
}

#[cfg(test)]
#[allow(clippy::arithmetic_side_effects)]
mod tests {
    use super::*;

    #[test]
    fn uncertainty_widens_low_and_high() {
        let f = ratio_forecast(
            Price::new(112_000_000),
            Amount::new(3_000_000_000),
            Bps::new(5000).unwrap(),
            Price::new(1_600_000),
            Amount::new(60_000_000_000_000),
            Bps::new(3600).unwrap(),
        )
        .unwrap();
        assert_eq!(f.mid, Price::new(112_156_250));
        assert_eq!(f.low, Price::new(112_100_000));
        assert_eq!(f.high, Price::new(112_212_500));
    }

    #[test]
    fn zero_supply_is_an_error() {
        let r = ratio_forecast(
            Price::new(1),
            Amount::new(1),
            Bps::FULL,
            Price::new(1),
            Amount::ZERO,
            Bps::ZERO,
        );
        assert_eq!(r, Err(MathError::DivisionByZero));
    }

    #[test]
    fn rfq_bound_cannot_go_below_zero() {
        assert_eq!(
            rfq_bound(Price::new(1), Price::new(2)),
            Err(MathError::Underflow)
        );
    }
}
