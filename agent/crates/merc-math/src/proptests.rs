//! Property tests from `docs/TESTING.md` §2.
//!
//! Imports: `proptest`, the crate's public API.
//! Functions: one `proptest!` block per property group.

// Test arithmetic runs on bounded inputs; overflow here is a test bug and panics loudly.
#![allow(clippy::arithmetic_side_effects)]

use proptest::prelude::*;

use crate::{
    Amount, Bps, Price, Prob, Reserves, Resolved, Side, Token, avg_fill, calibrate, cap_band,
    div_down, div_up, exit_loss_bound, exit_within_cap, expected_value, fill_profit, isqrt,
    isqrt_up, kappa, kelly_size, loss_bps, min_confidence, mul_div_down, mul_div_up, range_amounts,
    ratio_forecast, rfq_bound, simulate_swap, slippage_bps,
};

/// A realistic 1e8-scaled price: 0.0001 to 100,000.
fn price() -> impl Strategy<Value = u128> {
    10_000_u128..10_000_000_000_000
}

proptest! {
    // Spec fixed-point-math / Property tests / isqrt bound.
    #[test]
    fn isqrt_bounds_hold_for_every_u128(n in any::<u128>()) {
        let r = isqrt(n);
        prop_assert!(r * r <= n);
        // (r + 1)^2 overflows u128 only when it is above every u128, so above n.
        prop_assert!((r + 1).checked_mul(r + 1).is_none_or(|sq| sq > n));
    }

    #[test]
    fn isqrt_up_is_the_smallest_root_at_or_above(n in any::<u128>()) {
        let r = isqrt_up(n);
        prop_assert!(r.checked_mul(r).is_none_or(|sq| sq >= n));
        if n > 0 {
            prop_assert!((r - 1) * (r - 1) < n);
        }
    }

    #[test]
    fn div_up_and_div_down_bracket_the_quotient(n in any::<u128>(), d in 1_u128..) {
        let down = div_down(n, d).unwrap();
        let up = div_up(n, d).unwrap();
        prop_assert!(up - down <= 1);
        prop_assert!(down * d <= n);
        prop_assert!(up.checked_mul(d).is_none_or(|v| v >= n));
    }
}

proptest! {
    // Issue 75: a capped band lies on its side of the pool price and inside the original band.
    #[test]
    fn cap_band_keeps_the_band_on_its_side(
        a in price(), width in 0_u128..1_000_000_000, pool in price(), buy in any::<bool>()
    ) {
        let (lo, hi) = (Price::new(a), Price::new(a + width));
        let side = if buy { Side::Buy } else { Side::Sell };
        if let Some((l, u)) = cap_band(side, lo, hi, Price::new(pool)).unwrap() {
            prop_assert!(l < u);
            prop_assert!(lo <= l && u <= hi);
            if buy {
                prop_assert!(u.get() <= pool);
            } else {
                prop_assert!(l.get() > pool);
            }
        }
    }

    #[test]
    fn avg_fill_rounds_against_merc(a in price(), width in 0_u128..1_000_000_000) {
        let b = a + width;
        let exact_sq = a * b;
        let buy = avg_fill(Price::new(a), Price::new(b), Side::Buy).unwrap().get();
        let sell = avg_fill(Price::new(a), Price::new(b), Side::Sell).unwrap().get();
        // buy avg_ceil >= exact, sell avg_floor <= exact.
        prop_assert!(buy * buy >= exact_sq);
        prop_assert!(sell * sell <= exact_sq);
        prop_assert!(buy - sell <= 1);
        prop_assert!(a <= sell && buy <= b);
    }

    // TESTING.md §2: fill_profit is never positive when b + m > r_min. The last unit a buy band
    // fills is bought at its top b, and the margin m per unit is charged as the fee.
    #[test]
    fn buy_fill_at_band_top_is_not_positive_when_gap_is_missing(
        b in price(), m in 0_u128..10_000_000, short in 1_u128..10_000_000, q in 0_u128..1_000_000_000_000_000,
    ) {
        let r_min = (b + m).saturating_sub(short).max(1);
        prop_assume!(b + m > r_min);
        let margin_fee = div_up(q * m, crate::PRICE_SCALE).unwrap();
        let band = Price::new(b);
        let out = fill_profit(Side::Buy, band, band, Price::new(r_min), Amount::new(q),
            Amount::new(margin_fee)).unwrap();
        prop_assert!(out.profit.get() <= 0, "profit {:?}", out.profit);
    }

    #[test]
    fn range_amounts_never_overstate_tokens(l in 0_u128..1_000_000_000_000_000_000, a in price(), width in 1_u128..1_000_000_000) {
        let b = a + width;
        let out = range_amounts(l, Price::new(a), Price::new(b)).unwrap();
        let sell_avg = avg_fill(Price::new(a), Price::new(b), Side::Sell).unwrap().get();
        // Δy·1e8 >= Δx·p̄: coins are never understated against tokens.
        prop_assert!(out.underlying.get() * crate::PRICE_SCALE >= out.token.get() * sell_avg);
    }

    // No range function panics on any u128 input; overflow returns Err.
    #[test]
    fn range_functions_never_panic(x in any::<u128>(), y in any::<u128>(), z in any::<u128>(), w in any::<u128>()) {
        let _ = avg_fill(Price::new(x), Price::new(y), Side::Buy);
        let _ = range_amounts(z, Price::new(x), Price::new(y));
        let _ = fill_profit(Side::Sell, Price::new(x), Price::new(y), Price::new(z),
            Amount::new(w), Amount::new(x));
    }
}

/// Any valid probability.
fn prob() -> impl Strategy<Value = Prob> {
    (0_u32..=1_000_000).prop_map(|v| Prob::new(v).unwrap())
}

/// Any valid basis-point ratio.
fn bps() -> impl Strategy<Value = Bps> {
    (0_u16..=10_000).prop_map(|v| Bps::new(v).unwrap())
}

proptest! {
    #[test]
    fn calibrate_never_moves_away_from_half(p in prob(), k in prob()) {
        let used = calibrate(p, k).unwrap().get();
        let half = Prob::HALF.get();
        prop_assert!(used.abs_diff(half) <= p.get().abs_diff(half));
        if p.get() >= half {
            prop_assert!(used <= p.get() && used >= half);
        }
    }

    #[test]
    fn kelly_fraction_never_exceeds_cap(p in prob(), win in bps(), loss in bps(), cap in bps(), nav in 0_u128..1_000_000_000_000_000_000) {
        if let Ok(k) = kelly_size(p, win, loss, cap, Amount::new(nav)) {
            prop_assert!(k.fraction.get() <= u32::from(cap.get()) * 100);
            prop_assert!(k.size.get() <= nav);
        }
    }

    #[test]
    fn min_confidence_never_understates(win in 1_u16..=10_000, loss in 0_u16..=10_000) {
        let p_star = u64::from(min_confidence(Bps::new(win).unwrap(), Bps::new(loss).unwrap()).unwrap().get());
        // p* >= L / (Π + L).
        prop_assert!(p_star * (u64::from(win) + u64::from(loss)) >= u64::from(loss) * 1_000_000);
    }

    #[test]
    fn swap_output_stays_below_reserve(x in 1_u128..1_000_000_000_000_000_000, y in 1_u128..1_000_000_000_000_000_000, q in 0_u128..1_000_000_000_000_000_000, fee in bps(), buy in any::<bool>()) {
        let side = if buy { Side::Buy } else { Side::Sell };
        let pool = Reserves { token: Amount::new(x), underlying: Amount::new(y) };
        if let Ok(out) = simulate_swap(pool, side, Amount::new(q), fee) {
            let reserve_out = if buy { x } else { y };
            prop_assert!(out.amount_out.get() < reserve_out);
        }
    }

    #[test]
    fn exit_loss_bound_never_understates(value in 0_u128..1_000_000_000_000_000_000, s in bps()) {
        let bound = exit_loss_bound(Amount::new(value), s, Amount::ZERO).unwrap().get();
        prop_assert!(bound * 10_000 >= value * u128::from(s.get()));
        prop_assert!(bound.saturating_sub(1) * 10_000 < value * u128::from(s.get()) || bound == 0);
    }

    // No decision, forecast or simulate function panics on any u128 input.
    #[test]
    fn other_functions_never_panic(x in any::<u128>(), y in any::<u128>(), z in any::<u128>(), p in prob(), b in bps(), outcomes in proptest::collection::vec((prob(), any::<bool>()), 0..80)) {
        let history: Vec<Resolved> = outcomes.into_iter().map(|(p, held)| Resolved { p, held }).collect();
        let _ = kappa(&history);
        let _ = expected_value(p, b, b, Amount::new(x), Amount::new(y));
        let _ = kelly_size(p, b, b, b, Amount::new(x));
        let _ = ratio_forecast(Price::new(x), Amount::new(y), b, Price::new(z), Amount::new(x), b);
        let _ = rfq_bound(Price::new(x), Price::new(y));
        let _ = simulate_swap(Reserves { token: Amount::new(x), underlying: Amount::new(y) }, Side::Buy, Amount::new(z), b);
        let _ = simulate_swap(Reserves { token: Amount::new(x), underlying: Amount::new(y) }, Side::Sell, Amount::new(z), b);
        let _ = slippage_bps(Price::new(x), Price::new(y));
        let _ = exit_loss_bound(Amount::new(x), b, Amount::new(y));
    }
}

proptest! {
    // TESTING.md §2: no function panics on any u128 input; overflow returns Err.
    #[test]
    fn rounding_and_unit_functions_never_panic(x in any::<u128>(), y in any::<u128>(), z in any::<u128>()) {
        let _ = mul_div_down(x, y, z);
        let _ = mul_div_up(x, y, z);
        for token in [Token::Hbar, Token::Hbarx, Token::Sauce, Token::Xsauce, Token::Usdc] {
            let _ = Amount::from_whole(x, token);
        }
    }

    #[test]
    fn remaining_formulas_never_panic(x in any::<u128>(), y in any::<u128>(), z in any::<u128>(), w in any::<u128>(), b in bps()) {
        let _ = exit_within_cap(Amount::new(x), b, Amount::new(y), Amount::new(z));
        let _ = loss_bps(Amount::new(x), Amount::new(y));
        let _ = avg_fill(Price::new(x), Price::new(y), Side::Sell);
        let _ = fill_profit(Side::Buy, Price::new(x), Price::new(y), Price::new(z),
            Amount::new(w), Amount::new(y));
    }
}
