//! Simulation math: a constant-product swap and the exit loss bound of Theorem 2.
//!
//! The V2 tick walk lives in `merc-tools`. This module holds the pure x·y = k step and the
//! loss arithmetic (`docs/TOOLS.md` §5, `docs/PROOFS.md` §3).
//!
//! Imports: [`crate::rounding`] (checked, directed arithmetic), [`crate::units`].
//! Exports: [`simulate_swap`], [`Reserves`], [`SwapResult`], [`slippage_bps`],
//! [`exit_loss_bound`], [`exit_within_cap`], [`loss_bps`].

use serde::{Deserialize, Serialize};

use crate::MathError;
use crate::rounding::{div_up, mul, mul_div_down, mul_div_up, sub};
use crate::units::{Amount, BPS, Bps, PRICE_SCALE, Price, Side};

/// Reserves of a constant-product pool, in base units. Token and underlying share decimals.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Reserves {
    /// Token reserve x (HBARX or xSAUCE).
    pub token: Amount,
    /// Underlying reserve y (HBAR or SAUCE).
    pub underlying: Amount,
}

/// Result of [`simulate_swap`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct SwapResult {
    /// What Merc receives, rounded down. Underlying for a sell, tokens for a buy.
    pub amount_out: Amount,
    /// Average price in underlying per token, 1e8-scaled. Down for a sell, up for a buy.
    pub avg_price: Price,
    /// Pool price y/x after the swap, 1e8-scaled. Down for a sell, up for a buy.
    pub price_after: Price,
}

/// Swaps `amount_in` through a constant-product pool (x·y = k) with fee `fee`.
///
/// [`Side::Sell`]: Merc sells `amount_in` tokens for the underlying. [`Side::Buy`]: Merc pays
/// `amount_in` underlying for tokens. The fee comes off the input. The new reserve on the out
/// side rounds up, so the output is never overstated.
///
/// # Errors
/// Returns [`MathError::DivisionByZero`] for a pool with an empty side or zero output on a buy, and
/// [`MathError::Overflow`] if x·y does not fit in `u128`.
pub fn simulate_swap(
    pool: Reserves,
    side: Side,
    amount_in: Amount,
    fee: Bps,
) -> Result<SwapResult, MathError> {
    let bps = u128::from(BPS);
    let input_after_fee = mul_div_down(
        amount_in.get(),
        bps.saturating_sub(u128::from(fee.get())),
        bps,
    )?;
    let (reserve_in, reserve_out) = match side {
        Side::Sell => (pool.token.get(), pool.underlying.get()),
        Side::Buy => (pool.underlying.get(), pool.token.get()),
    };
    if reserve_in == 0 || reserve_out == 0 {
        return Err(MathError::DivisionByZero);
    }
    let k = mul(reserve_in, reserve_out)?;
    let new_in = reserve_in
        .checked_add(input_after_fee)
        .ok_or(MathError::Overflow)?;
    let new_out = div_up(k, new_in)?;
    let out = sub(reserve_out, new_out)?;

    let (avg_price, price_after) = match side {
        Side::Sell => (
            mul_div_down(out, PRICE_SCALE, amount_in.get())?,
            mul_div_down(new_out, PRICE_SCALE, new_in)?,
        ),
        Side::Buy => (
            mul_div_up(amount_in.get(), PRICE_SCALE, out)?,
            mul_div_up(new_in, PRICE_SCALE, new_out)?,
        ),
    };
    Ok(SwapResult {
        amount_out: Amount::new(out),
        avg_price: Price::new(avg_price),
        price_after: Price::new(price_after),
    })
}

/// Slippage of an exit price below the spot price, s = (spot − exit) / spot, rounded up.
///
/// An exit at or above spot gives 0.
///
/// # Errors
/// Returns [`MathError::DivisionByZero`] if `spot` is zero.
pub fn slippage_bps(spot: Price, exit: Price) -> Result<Bps, MathError> {
    let drop = spot.get().saturating_sub(exit.get());
    let s = div_up(mul(drop, u128::from(BPS))?, spot.get())?;
    Bps::new(u16::try_from(s).map_err(|_| MathError::Overflow)?)
}

/// Worst-case exit loss of Theorem 2: L = value·s + c, rounded up.
///
/// `value` and `fees` are base units of the underlying; `slippage` is s in bps.
///
/// # Errors
/// Returns [`MathError::Overflow`] if the result does not fit in `u128`.
pub fn exit_loss_bound(value: Amount, slippage: Bps, fees: Amount) -> Result<Amount, MathError> {
    let slip = div_up(
        mul(value.get(), u128::from(slippage.get()))?,
        u128::from(BPS),
    )?;
    slip.checked_add(fees.get())
        .map(Amount::new)
        .ok_or(MathError::Overflow)
}

/// Returns true if the exit loss bound fits the loss cap: `value·s + c·10000 ≤ L_max·10000`.
///
/// This is the instance check of Theorem 2 in `docs/PROOFS.md` §3.
///
/// # Errors
/// Returns [`MathError::Overflow`] if a product does not fit in `u128`.
pub fn exit_within_cap(
    value: Amount,
    slippage: Bps,
    fees: Amount,
    cap: Amount,
) -> Result<bool, MathError> {
    let bps = u128::from(BPS);
    let lhs = mul(value.get(), u128::from(slippage.get()))?
        .checked_add(mul(fees.get(), bps)?)
        .ok_or(MathError::Overflow)?;
    Ok(lhs <= mul(cap.get(), bps)?)
}

/// Converts a loss bound to bps of the position value, rounded up.
///
/// # Errors
/// Returns [`MathError::DivisionByZero`] if `value` is zero, [`MathError::Overflow`] if
/// `loss * 10000` does not fit in `u128`, and [`MathError::BpsOutOfRange`] if the loss is
/// above the value.
pub fn loss_bps(loss: Amount, value: Amount) -> Result<Bps, MathError> {
    let raw = div_up(mul(loss.get(), u128::from(BPS))?, value.get())?;
    let raw = u16::try_from(raw).map_err(|_| MathError::BpsOutOfRange(u16::MAX))?;
    Bps::new(raw)
}

#[cfg(test)]
#[allow(clippy::arithmetic_side_effects)]
mod tests {
    use super::*;

    fn pool() -> Reserves {
        Reserves {
            token: Amount::new(100_000_000_000_000),
            underlying: Amount::new(130_000_000_000_000),
        }
    }

    // Review #50: a pool with one empty side is empty, in both directions.
    #[test]
    fn half_empty_pool_is_rejected() {
        for (token, underlying) in [(0, 1_000_000_000), (1_000_000_000, 0), (0, 0)] {
            let pool = Reserves {
                token: Amount::new(token),
                underlying: Amount::new(underlying),
            };
            for side in [Side::Sell, Side::Buy] {
                assert_eq!(
                    simulate_swap(pool, side, Amount::new(1), Bps::ZERO),
                    Err(MathError::DivisionByZero),
                    "{token} {underlying} {side:?}"
                );
            }
        }
    }

    #[test]
    fn buy_pays_up_and_moves_price_up() {
        let out =
            simulate_swap(pool(), Side::Buy, Amount::new(1_300_000_000_000), Bps::ZERO).unwrap();
        assert!(out.avg_price > Price::new(130_000_000));
        assert!(out.price_after > out.avg_price);
    }

    #[test]
    fn fee_reduces_output() {
        let q = Amount::new(5_000_000_000_000);
        let free = simulate_swap(pool(), Side::Sell, q, Bps::ZERO).unwrap();
        let paid = simulate_swap(pool(), Side::Sell, q, Bps::new(30).unwrap()).unwrap();
        assert!(paid.amount_out < free.amount_out);
    }

    #[test]
    fn empty_pool_is_an_error() {
        let empty = Reserves {
            token: Amount::ZERO,
            underlying: Amount::ZERO,
        };
        assert_eq!(
            simulate_swap(empty, Side::Sell, Amount::ZERO, Bps::ZERO),
            Err(MathError::DivisionByZero)
        );
    }

    #[test]
    fn exit_bound_and_cap_check_agree() {
        let value = Amount::new(1_277_500_000_000);
        let bound = exit_loss_bound(value, Bps::new(500).unwrap(), Amount::ZERO).unwrap();
        assert!(exit_within_cap(value, Bps::new(500).unwrap(), Amount::ZERO, bound).unwrap());
        let below = Amount::new(bound.get().saturating_sub(1));
        assert!(!exit_within_cap(value, Bps::new(500).unwrap(), Amount::ZERO, below).unwrap());
        assert_eq!(loss_bps(bound, value), Ok(Bps::new(500).unwrap()));
    }

    #[test]
    fn exit_above_spot_has_no_slippage() {
        assert_eq!(
            slippage_bps(Price::new(100), Price::new(120)),
            Ok(Bps::ZERO)
        );
    }
}
