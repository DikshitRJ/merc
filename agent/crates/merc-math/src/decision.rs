//! Decision math: expected value, minimum confidence, half-Kelly size and calibration.
//!
//! Formulas from `docs/TOOLS.md` §4 and `docs/IDEA.md` §12. Probabilities are ppm and
//! profit and loss rates are bps. Every result rounds against Merc: EV, Kelly size and
//! `p_used` round down, and `p*` rounds up.
//!
//! Imports: [`crate::rounding`] (checked, directed arithmetic), [`crate::units`].
//! Exports: [`expected_value`], [`min_confidence`], [`kelly_size`], [`KellySize`],
//! [`calibrate`], [`brier`], [`kappa`], [`Resolved`] and the calibration constants.

use serde::{Deserialize, Serialize};

use crate::MathError;
use crate::rounding::{div_down, div_up, idiv_floor, imul, isub, mul, signed};
use crate::units::{Amount, BPS, Bps, PPM, Pnl, Prob};

/// Granularity of [`min_confidence`]: p* rounds up to a step of 0.0001 (100 ppm).
pub const MIN_CONFIDENCE_STEP_PPM: u32 = 100;
/// Number of most recent resolved calls that [`brier`] and [`kappa`] read.
pub const BRIER_WINDOW: usize = 50;
/// κ when there is no resolved call yet: 0.8.
pub const KAPPA_DEFAULT: Prob = match Prob::new(800_000) {
    Ok(p) => p,
    Err(_) => Prob::ONE,
};
/// Lowest κ: 0.5.
pub const KAPPA_MIN: Prob = Prob::HALF;

/// Expected value of a trade of `size`: EV = size·(p·Π − (1 − p)·L) − C.
///
/// `profit` (Π) and `loss` (L) are bps of `size`; `size` and `costs` (C) are base units of
/// the underlying. Rounds down (toward negative infinity).
///
/// # Errors
/// Returns [`MathError::Overflow`] if `size` times the edge does not fit in `i128`.
pub fn expected_value(
    p: Prob,
    profit: Bps,
    loss: Bps,
    costs: Amount,
    size: Amount,
) -> Result<Pnl, MathError> {
    let win = imul(i128::from(p.get()), i128::from(profit.get()))?;
    let miss = imul(
        i128::from(PPM.saturating_sub(p.get())),
        i128::from(loss.get()),
    )?;
    let edge = isub(win, miss)?;
    let denom = imul(i128::from(PPM), i128::from(BPS))?;
    let gross = idiv_floor(imul(signed(size.get())?, edge)?, denom)?;
    Ok(Pnl::new(isub(gross, signed(costs.get())?)?))
}

/// Minimum confidence for a trade to have positive EV: p* = L / (Π + L).
///
/// Rounds up to a step of [`MIN_CONFIDENCE_STEP_PPM`], so Π = 1.76% and L = 5% give
/// 0.7397 (739,700 ppm), up from 0.739645.
///
/// # Errors
/// Returns [`MathError::DivisionByZero`] if Π + L is zero.
pub fn min_confidence(profit: Bps, loss: Bps) -> Result<Prob, MathError> {
    let total = u128::from(profit.get()).saturating_add(u128::from(loss.get()));
    let steps = div_up(mul(u128::from(loss.get()), u128::from(BPS))?, total)?;
    let ppm = mul(steps, u128::from(MIN_CONFIDENCE_STEP_PPM))?;
    Prob::new(u32::try_from(ppm).map_err(|_| MathError::Overflow)?)
}

/// Result of [`kelly_size`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct KellySize {
    /// Uncapped half-Kelly fraction ½(p/L − (1−p)/Π) in ppm, rounded down. May be negative
    /// or above 1,000,000.
    pub raw_ppm: i64,
    /// Fraction used: `raw_ppm` clamped to 0 and to the cap.
    pub fraction: Prob,
    /// Size: fraction × NAV in base units, rounded down.
    pub size: Amount,
}

/// Half-Kelly size: `f = min(½(p/L − (1−p)/Π), f_max)` and `size = f·nav`.
///
/// p/L rounds down and (1−p)/Π rounds up, so f is never overstated. A negative f gives size 0.
///
/// # Errors
/// Returns [`MathError::DivisionByZero`] if `profit` or `loss` is zero, and
/// [`MathError::Overflow`] if `nav` times the fraction does not fit in `u128`.
pub fn kelly_size(
    p: Prob,
    profit: Bps,
    loss: Bps,
    cap: Bps,
    nav: Amount,
) -> Result<KellySize, MathError> {
    let bps = u128::from(BPS);
    let win = div_down(mul(u128::from(p.get()), bps)?, u128::from(loss.get()))?;
    let miss = div_up(
        mul(u128::from(PPM.saturating_sub(p.get())), bps)?,
        u128::from(profit.get()),
    )?;
    let raw = idiv_floor(isub(signed(win)?, signed(miss)?)?, 2)?;
    let raw_ppm = i64::try_from(raw).map_err(|_| MathError::Overflow)?;

    let cap_ppm = mul(u128::from(cap.get()), 100)?;
    let fraction = u128::try_from(raw).unwrap_or(0).min(cap_ppm);
    let size = div_down(mul(nav.get(), fraction)?, u128::from(PPM))?;
    let fraction = Prob::new(u32::try_from(fraction).map_err(|_| MathError::Overflow)?)?;
    Ok(KellySize {
        raw_ppm,
        fraction,
        size: Amount::new(size),
    })
}

/// Honesty correction: `p_used = ½ + κ(p − ½)`, rounded down.
///
/// κ ≤ 1 pulls p toward 0.5. Below 0.5 the correction rounds away from 0.5, so `p_used` is
/// still never overstated.
///
/// # Errors
/// Returns [`MathError::Overflow`] only on an internal invariant break; inputs are bounded.
pub fn calibrate(p: Prob, kappa: Prob) -> Result<Prob, MathError> {
    let half = u128::from(Prob::HALF.get());
    let ppm = u128::from(PPM);
    let k = u128::from(kappa.get());
    let p_raw = u128::from(p.get());
    let used = if p_raw >= half {
        let pull = div_down(mul(k, p_raw.saturating_sub(half))?, ppm)?;
        half.saturating_add(pull)
    } else {
        let pull = div_up(mul(k, half.saturating_sub(p_raw))?, ppm)?;
        half.saturating_sub(pull)
    };
    Prob::new(u32::try_from(used).map_err(|_| MathError::Overflow)?)
}

/// One resolved Judge call: the confidence it gave and whether the assumption held.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Resolved {
    /// Confidence `p_i` the model gave.
    pub p: Prob,
    /// Outcome `o_i`: true if the rate stayed at or above `r_min` and redemptions worked.
    pub held: bool,
}

/// Brier score `B = (1/n) Σ (p_i − o_i)²` over the last [`BRIER_WINDOW`] calls, in ppm.
///
/// Rounds up, so the model's calibration is never overstated. Returns `None` with no history.
///
/// # Errors
/// Returns [`MathError::Overflow`] only on an internal invariant break; inputs are bounded.
pub fn brier(history: &[Resolved]) -> Result<Option<Prob>, MathError> {
    let mut sum: u128 = 0;
    let mut count: u128 = 0;
    for call in history.iter().rev().take(BRIER_WINDOW) {
        let outcome = if call.held { PPM } else { 0 };
        let miss = u128::from(call.p.get().abs_diff(outcome));
        sum = sum
            .checked_add(mul(miss, miss)?)
            .ok_or(MathError::Overflow)?;
        count = count.checked_add(1).ok_or(MathError::Overflow)?;
    }
    if count == 0 {
        return Ok(None);
    }
    let score = div_up(sum, mul(count, u128::from(PPM))?)?;
    Ok(Some(Prob::new(
        u32::try_from(score).map_err(|_| MathError::Overflow)?,
    )?))
}

/// Calibration factor κ = clamp(1 − B / 0.25, 0.5, 1.0), rounded down.
///
/// With no history κ is [`KAPPA_DEFAULT`] (0.8).
///
/// # Errors
/// Returns [`MathError::Overflow`] only on an internal invariant break; inputs are bounded.
pub fn kappa(history: &[Resolved]) -> Result<Prob, MathError> {
    let Some(score) = brier(history)? else {
        return Ok(KAPPA_DEFAULT);
    };
    // B / B_ref with B_ref = 0.25 is 4B.
    let k = PPM.saturating_sub(score.get().saturating_mul(4));
    Prob::new(k.max(KAPPA_MIN.get()))
}

#[cfg(test)]
#[allow(clippy::arithmetic_side_effects)]
mod tests {
    use super::*;

    fn bps(v: u16) -> Bps {
        Bps::new(v).unwrap()
    }

    fn prob(v: u32) -> Prob {
        Prob::new(v).unwrap()
    }

    // Spec fixed-point-math / Golden values / Minimum confidence.
    #[test]
    fn min_confidence_rounds_up_to_0_7397() {
        assert_eq!(min_confidence(bps(176), bps(500)), Ok(prob(739_700)));
        assert_eq!(
            min_confidence(Bps::ZERO, Bps::ZERO),
            Err(MathError::DivisionByZero)
        );
    }

    // Spec fixed-point-math / Golden values / Kelly cap binds.
    #[test]
    fn kelly_cap_binds_at_36360_hbar() {
        let nav = Amount::new(12_120_000_000_000);
        let k = kelly_size(prob(956_000), bps(176), bps(500), bps(3000), nav).unwrap();
        assert_eq!(k.raw_ppm, 8_310_000);
        assert_eq!(k.size, Amount::new(3_636_000_000_000));
    }

    #[test]
    fn negative_kelly_gives_zero_size() {
        let k = kelly_size(
            prob(100_000),
            bps(100),
            bps(500),
            bps(3000),
            Amount::new(1_000),
        )
        .unwrap();
        assert!(k.raw_ppm < 0);
        assert_eq!(k.size, Amount::ZERO);
    }

    #[test]
    fn negative_ev_rounds_down() {
        let ev =
            expected_value(Prob::ZERO, bps(100), bps(1), Amount::new(5), Amount::new(1)).unwrap();
        // 1 × (0 − 1e6·1) / 1e10 floors to −1, minus costs 5.
        assert_eq!(ev, Pnl::new(-6));
    }

    #[test]
    fn calibrate_pulls_toward_half_from_both_sides() {
        assert_eq!(calibrate(prob(970_000), prob(970_000)), Ok(prob(955_900)));
        assert_eq!(calibrate(prob(100_000), prob(500_000)), Ok(prob(300_000)));
        assert_eq!(calibrate(prob(100_001), prob(500_000)), Ok(prob(300_000)));
    }

    #[test]
    fn kappa_follows_the_brier_score() {
        let coin_flip = [Resolved {
            p: Prob::HALF,
            held: true,
        }; 4];
        assert_eq!(brier(&coin_flip), Ok(Some(prob(250_000))));
        assert_eq!(kappa(&coin_flip), Ok(KAPPA_MIN));
        let perfect = [
            Resolved {
                p: Prob::ONE,
                held: true,
            },
            Resolved {
                p: Prob::ZERO,
                held: false,
            },
        ];
        assert_eq!(kappa(&perfect), Ok(Prob::ONE));
        assert_eq!(kappa(&[]), Ok(KAPPA_DEFAULT));
    }

    #[test]
    fn brier_reads_only_the_last_window() {
        let mut history = vec![
            Resolved {
                p: Prob::ZERO,
                held: true
            };
            10
        ];
        history.extend(
            [Resolved {
                p: Prob::ONE,
                held: true,
            }; BRIER_WINDOW],
        );
        assert_eq!(brier(&history), Ok(Some(Prob::ZERO)));
    }
}
