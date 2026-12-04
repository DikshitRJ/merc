//! Property tests from `docs/TESTING.md` §2.
//!
//! Imports: `proptest`, the crate's public API.
//! Functions: one `proptest!` block per property group.

// Test arithmetic runs on bounded inputs; overflow here is a test bug and panics loudly.
#![allow(clippy::arithmetic_side_effects)]

use proptest::prelude::*;

use crate::{
    Amount, Price, Side, avg_fill, div_down, div_up, fill_profit, isqrt, isqrt_up, range_amounts,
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
