//! Concentrated-liquidity range math: average fill, token and coin amounts, fill profit, and the
//! cap that keeps a one-sided band on its side of the pool price.
//!
//! Formulas from `docs/TOOLS.md` §4 and `docs/IDEA.md` §11. Prices are 1e8-scaled. A token
//! and its underlying coin have the same decimals (HBARX/HBAR 8, xSAUCE/SAUCE 6), so a
//! base-unit price equals the decimal price.
//!
//! Imports: [`crate::rounding`] (checked, directed arithmetic), [`crate::units`].
//! Exports: [`avg_fill`], [`range_amounts`], [`RangeAmounts`], [`fill_profit`], [`FillProfit`],
//! [`cap_band`], [`Edges`].

use serde::{Deserialize, Serialize};

use crate::MathError;
use crate::rounding::{
    div_down, div_up, idiv_floor, imul, isqrt, isqrt_up, isub, mul, signed, sub,
};
use crate::units::{Amount, BPS, PRICE_SCALE, Pnl, Price, Side};

/// Checks that a range has a positive lower edge at or below its upper edge.
fn check_range(lower: Price, upper: Price) -> Result<(), MathError> {
    if lower.get() == 0 || lower > upper {
        return Err(MathError::InvalidRange {
            lower: lower.get(),
            upper: upper.get(),
        });
    }
    Ok(())
}

/// Average fill price of a range from `lower` (a) to `upper` (b): p̄ = √(a·b).
///
/// Prices are 1e8-scaled. Rounds up for [`Side::Buy`] and down for [`Side::Sell`], so the
/// result never favours Merc.
///
/// # Errors
/// Returns [`MathError::InvalidRange`] if `lower` is zero or above `upper`, and
/// [`MathError::Overflow`] if `a * b` does not fit in `u128`.
pub fn avg_fill(lower: Price, upper: Price, side: Side) -> Result<Price, MathError> {
    check_range(lower, upper)?;
    let product = mul(lower.get(), upper.get())?;
    Ok(Price::new(match side {
        Side::Buy => isqrt_up(product),
        Side::Sell => isqrt(product),
    }))
}

/// Token and coin amounts of a range with liquidity L.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct RangeAmounts {
    /// Tokens the range holds or buys, Δx = L(1/√a − 1/√b), rounded down. Base units.
    pub token: Amount,
    /// Coins the range spends, Δy = L(√b − √a), rounded up. Base units of the underlying.
    pub underlying: Amount,
}

/// Scale of square-root prices: √p is kept with 16 decimals.
const SQRT_SCALE: u128 = 10_u128.pow(16);
/// Factor that turns a 1e8-scaled price into a 1e32-scaled one, so its root has 16 decimals.
const SQRT_PRICE_FACTOR: u128 = 10_u128.pow(24);

/// Amounts of a range with liquidity `liquidity` between `lower` (a) and `upper` (b).
///
/// √p is taken with 16 decimals. Δy = L(√b − √a) and Δx = L/√a − L/√b, each term rounded
/// against Merc: Δx rounds down and Δy rounds up, so tokens are never overstated and cost is
/// never understated. The error is at most 2 base units per amount.
///
/// # Errors
/// Returns [`MathError::InvalidRange`] for a bad range and [`MathError::Overflow`] if a
/// price is above 3.4e14 raw (3.4e6 decimal), or an intermediate product does not fit in
/// `u128`.
pub fn range_amounts(
    liquidity: u128,
    lower: Price,
    upper: Price,
) -> Result<RangeAmounts, MathError> {
    check_range(lower, upper)?;
    let low_sq = mul(lower.get(), SQRT_PRICE_FACTOR)?;
    let high_sq = mul(upper.get(), SQRT_PRICE_FACTOR)?;

    // Δy = L(√b − √a) / 1e16, widest difference, rounded up.
    let widest = sub(isqrt_up(high_sq), isqrt(low_sq))?;
    let underlying = div_up(mul(liquidity, widest)?, SQRT_SCALE)?;

    // Δx = L·1e16/√a − L·1e16/√b, first term down, second term up.
    let scaled = mul(liquidity, SQRT_SCALE)?;
    let from_lower = div_down(scaled, isqrt_up(low_sq))?;
    let from_upper = div_up(scaled, isqrt(high_sq))?;
    let token = from_lower.saturating_sub(from_upper);

    Ok(RangeAmounts {
        token: Amount::new(token),
        underlying: Amount::new(underlying),
    })
}

/// Result of [`fill_profit`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct FillProfit {
    /// Average fill price, rounded against Merc ([`avg_fill`]). 1e8-scaled.
    pub avg: Price,
    /// Profit after fees in base units of the underlying, rounded down. Negative is a loss.
    pub profit: Pnl,
    /// Profit as a share of the fill notional (filled × avg), in bps, rounded toward negative
    /// infinity. A loss uses the notional rounded down, so its size is never understated.
    pub pct_bps: i64,
}

/// Profit of filling `filled` tokens in a band from `lower` to `upper` against true value
/// `value`, minus `fees`.
///
/// Buy: filled·(V − p̄) − c. Sell: filled·(p̄ − V) − c. Prices are 1e8-scaled; `filled` is
/// token base units; `fees` and the profit are base units of the underlying. The average
/// rounds against Merc and the profit rounds down (toward negative infinity).
///
/// # Errors
/// Returns [`MathError::InvalidRange`] for a bad band and [`MathError::Overflow`] if a
/// product does not fit in `i128`.
pub fn fill_profit(
    side: Side,
    lower: Price,
    upper: Price,
    value: Price,
    filled: Amount,
    fees: Amount,
) -> Result<FillProfit, MathError> {
    let avg = avg_fill(lower, upper, side)?;
    let (avg_s, value_s) = (signed(avg.get())?, signed(value.get())?);
    let edge = match side {
        Side::Buy => isub(value_s, avg_s)?,
        Side::Sell => isub(avg_s, value_s)?,
    };
    let filled_s = signed(filled.get())?;
    let gross = idiv_floor(imul(filled_s, edge)?, signed(PRICE_SCALE)?)?;
    let profit = isub(gross, signed(fees.get())?)?;

    // A gain divides by the notional rounded up and a loss by the notional rounded down, so
    // the percentage always rounds against Merc. A notional below 1 base unit uses its exact
    // value.
    let exact_notional = mul(filled.get(), avg.get())?;
    let pct = if exact_notional == 0 {
        0
    } else {
        let notional = if profit >= 0 {
            div_up(exact_notional, PRICE_SCALE)?
        } else {
            div_down(exact_notional, PRICE_SCALE)?
        };
        if notional == 0 {
            // A loss on less than 1 base unit: use the exact notional so the size of the loss
            // is not understated. Rounding up to 1 base unit would halve it.
            let scaled = imul(imul(profit, i128::from(BPS))?, signed(PRICE_SCALE)?)?;
            idiv_floor(scaled, signed(exact_notional)?)?
        } else {
            idiv_floor(imul(profit, i128::from(BPS))?, signed(notional)?)?
        }
    };
    let pct_bps = i64::try_from(pct).map_err(|_| MathError::Overflow)?;
    Ok(FillProfit {
        avg,
        profit: Pnl::new(profit),
        pct_bps,
    })
}

/// A band edge pair after [`cap_band`]: lower edge, upper edge.
pub type Edges = (Price, Price);

/// Caps a band so it sits on one side of the pool price (issue 75).
///
/// A one-sided `SaucerSwap` V2 position only has liquidity when the whole range is on one side
/// of the pool price. A buy band holds the underlying and must end at or below the price, so
/// its upper edge is cut to `pool_price`. A sell band holds the token and must start above the
/// price, so its lower edge is raised to `pool_price + 1`. The vault rounds the edges inward
/// to the tick spacing, so a band on the right side in price stays on it in ticks.
///
/// Returns the new edges, or `None` when nothing is left (the lower edge reaches the upper
/// edge). The edges stay the same when the band is already on its side.
///
/// # Errors
/// Returns [`MathError::Overflow`] if `pool_price + 1` does not fit in `u128`.
pub fn cap_band(
    side: Side,
    lower: Price,
    upper: Price,
    pool_price: Price,
) -> Result<Option<Edges>, MathError> {
    let (lo, hi) = match side {
        Side::Buy => (lower, upper.min(pool_price)),
        Side::Sell => (
            lower.max(Price::new(
                pool_price.get().checked_add(1).ok_or(MathError::Overflow)?,
            )),
            upper,
        ),
    };
    Ok((lo < hi).then_some((lo, hi)))
}

#[cfg(test)]
#[allow(clippy::arithmetic_side_effects)]
mod tests {
    use super::*;

    // Issue 75: a buy band ends at the pool price, a sell band starts above it.
    #[test]
    fn buy_band_is_capped_at_the_pool_price() {
        // docs/IDEA.md: pool 1.281, buy 1.270 to 1.285.
        assert_eq!(
            cap_band(Side::Buy, p(127_000_000), p(128_500_000), p(128_100_000)),
            Ok(Some((p(127_000_000), p(128_100_000))))
        );
        // Already below the price: unchanged.
        assert_eq!(
            cap_band(Side::Buy, p(127_000_000), p(128_000_000), p(128_100_000)),
            Ok(Some((p(127_000_000), p(128_000_000))))
        );
    }

    #[test]
    fn sell_band_starts_above_the_pool_price() {
        assert_eq!(
            cap_band(Side::Sell, p(130_500_000), p(132_000_000), p(131_000_000)),
            Ok(Some((p(131_000_001), p(132_000_000))))
        );
        assert_eq!(
            cap_band(Side::Sell, p(131_500_000), p(132_000_000), p(131_000_000)),
            Ok(Some((p(131_500_000), p(132_000_000))))
        );
    }

    #[test]
    fn a_band_on_the_wrong_side_of_the_price_is_empty() {
        // The pool is below the whole buy band, and above the whole sell band.
        assert_eq!(
            cap_band(Side::Buy, p(127_000_000), p(128_500_000), p(123_500_000)),
            Ok(None)
        );
        assert_eq!(
            cap_band(Side::Sell, p(130_500_000), p(132_000_000), p(135_000_000)),
            Ok(None)
        );
        // A buy band capped to its own lower edge has no width.
        assert_eq!(
            cap_band(Side::Buy, p(127_000_000), p(128_500_000), p(127_000_000)),
            Ok(None)
        );
        assert_eq!(
            cap_band(Side::Sell, p(1), p(2), p(u128::MAX)),
            Err(MathError::Overflow)
        );
    }

    fn p(v: u128) -> Price {
        Price::new(v)
    }

    // Spec fixed-point-math / Rounding against Merc / Buy average rounds up.
    #[test]
    fn buy_average_rounds_up() {
        assert_eq!(
            avg_fill(p(127_000_000), p(128_500_000), Side::Buy),
            Ok(p(127_747_799))
        );
    }

    // Spec fixed-point-math / Rounding against Merc / Sell average rounds down.
    #[test]
    fn sell_average_rounds_down() {
        assert_eq!(
            avg_fill(p(130_500_000), p(132_000_000), Side::Sell),
            Ok(p(131_247_857))
        );
    }

    // Spec fixed-point-math / Scaled integer units / Overflow.
    #[test]
    fn huge_band_overflows_without_panic() {
        assert_eq!(
            avg_fill(p(u128::MAX), p(u128::MAX), Side::Buy),
            Err(MathError::Overflow)
        );
        assert_eq!(
            fill_profit(
                Side::Buy,
                p(1),
                p(1),
                p(2),
                Amount::new(u128::MAX),
                Amount::ZERO
            ),
            Err(MathError::Overflow)
        );
    }

    #[test]
    fn bad_ranges_are_rejected() {
        let err = MathError::InvalidRange { lower: 2, upper: 1 };
        assert_eq!(avg_fill(p(2), p(1), Side::Buy), Err(err));
        assert!(avg_fill(p(0), p(1), Side::Sell).is_err());
    }

    #[test]
    fn range_amounts_average_matches_avg_fill() {
        // About 10,000 HBARX of liquidity on the HBARX buy band.
        let out = range_amounts(190_000_000_000_000, p(127_000_000), p(128_500_000)).unwrap();
        let implied = div_up(out.underlying.get() * PRICE_SCALE, out.token.get()).unwrap();
        let avg = avg_fill(p(127_000_000), p(128_500_000), Side::Buy)
            .unwrap()
            .get();
        assert!(
            implied >= avg && implied - avg <= 2,
            "implied {implied}, avg {avg}"
        );
    }

    // Review #50: a loss on a notional below 1 base unit must not be understated.
    #[test]
    fn loss_on_a_sub_unit_notional_is_not_understated() {
        let out = fill_profit(
            Side::Buy,
            p(50_000_000),
            p(50_000_000),
            p(1),
            Amount::new(1),
            Amount::ZERO,
        )
        .unwrap();
        assert_eq!(out.profit, Pnl::new(-1));
        // Exact notional is 0.5 base units, so -1 / 0.5 = -200% = -20,000 bps.
        assert_eq!(out.pct_bps, -20_000);
    }

    #[test]
    fn loss_percentage_rounds_toward_negative_infinity() {
        // Loss 1 base unit on a notional of 1.00000001 base units: below −100%.
        let out = fill_profit(
            Side::Buy,
            p(100_000_001),
            p(100_000_001),
            p(100_000_000),
            Amount::new(1),
            Amount::ZERO,
        )
        .unwrap();
        assert_eq!(out.profit, Pnl::new(-1));
        assert_eq!(out.pct_bps, -10_000);
    }

    #[test]
    fn fees_reduce_profit_and_losses_round_down() {
        let fees = Amount::new(10);
        let out = fill_profit(Side::Buy, p(100), p(100), p(99), Amount::new(3), fees).unwrap();
        // 3 × (99 − 100) / 1e8 = −3e-8, floored to −1, minus 10 fees.
        assert_eq!(out.profit, Pnl::new(-11));
    }
}
