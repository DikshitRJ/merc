//! Golden values from `docs/TOOLS.md` §1, §4 and §5.
//!
//! Every expected number is copied from that page. Amounts are base units: 1 HBAR and 1 HBARX
//! are 1e8, 1 SAUCE, 1 xSAUCE and 1 USDC are 1e6. Where TOOLS.md shows a rounded display value
//! (for example 225.22 HBAR), the test asserts the exact base-unit value behind it.
//!
//! Imports: `merc_math` (every formula under test).
//! Functions: one test per TOOLS.md table row group.

// Golden inputs are valid by construction; a failing unwrap is a test failure.
#![allow(clippy::unwrap_used)]

use merc_math::{
    Amount, Bps, Pnl, Price, Prob, Reserves, Side, Token, avg_fill, calibrate, cap_band,
    exit_loss_bound, expected_value, fill_profit, kappa, kelly_size, min_confidence,
    ratio_forecast, rfq_bound, simulate_swap, slippage_bps,
};

/// One HBAR (or HBARX) in base units.
const HBAR: u128 = 100_000_000;
/// One SAUCE (or xSAUCE, USDC) in base units.
const SAUCE: u128 = 1_000_000;

fn bps(v: u16) -> Bps {
    Bps::new(v).unwrap()
}

fn prob(v: u32) -> Prob {
    Prob::new(v).unwrap()
}

#[test]
fn units_match_tools_md_section_1() {
    assert_eq!(Price::parse("1.2775").unwrap(), Price::new(127_750_000));
    assert_eq!(
        Amount::from_whole(10_000, Token::Hbarx).unwrap(),
        Amount::new(1_000_000_000_000)
    );
    assert_eq!(
        Amount::from_whole(12_775, Token::Hbar).unwrap(),
        Amount::new(1_277_500_000_000)
    );
    assert_eq!(Prob::new(956_000).unwrap().get(), 956_000);
    assert_eq!(Bps::new(3000).unwrap().get(), 3000);
    assert_eq!(Token::Xsauce.decimals(), 6);
    assert_eq!(Token::Mhbar.decimals(), 8);
}

/// `(case, side, a, b, V, filled, avg, profit, pct_bps)`
type FillRow = (&'static str, Side, u128, u128, u128, u128, u128, i128, i64);

const FILLS: [FillRow; 5] = [
    (
        "HBARX buy",
        Side::Buy,
        127_000_000,
        128_500_000,
        130_000_000,
        10_000 * HBAR,
        127_747_799,
        22_522_010_000,
        176,
    ),
    (
        "HBARX sell",
        Side::Sell,
        130_500_000,
        132_000_000,
        130_000_000,
        10_000 * HBAR,
        131_247_857,
        12_478_570_000,
        95,
    ),
    (
        "xSAUCE buy",
        Side::Buy,
        110_000_000,
        111_000_000,
        112_000_000,
        10_000 * SAUCE,
        110_498_869,
        150_113_100,
        135,
    ),
    (
        "xSAUCE sell",
        Side::Sell,
        112_500_000,
        113_500_000,
        112_000_000,
        10_000 * SAUCE,
        112_998_893,
        99_889_300,
        88,
    ),
    (
        "HBARX buy, band too high",
        Side::Buy,
        127_000_000,
        129_500_000,
        130_000_000,
        10_000 * HBAR,
        128_243_909,
        17_560_910_000,
        136,
    ),
];

#[test]
fn fill_golden_values() {
    for (case, side, a, b, value, filled, avg, profit, pct) in FILLS {
        let lower = Price::new(a);
        let upper = Price::new(b);
        assert_eq!(
            avg_fill(lower, upper, side).unwrap(),
            Price::new(avg),
            "{case}: avg"
        );
        let out = fill_profit(
            side,
            lower,
            upper,
            Price::new(value),
            Amount::new(filled),
            Amount::ZERO,
        )
        .unwrap();
        assert_eq!(out.avg, Price::new(avg), "{case}: avg");
        assert_eq!(out.profit, Pnl::new(profit), "{case}: profit");
        assert_eq!(out.pct_bps, pct, "{case}: pct_bps");
    }
}

#[test]
fn min_confidence_golden() {
    // p* = 0.7397, rounded up from 0.739645.
    assert_eq!(min_confidence(bps(176), bps(500)).unwrap(), prob(739_700));
}

#[test]
fn expected_value_golden() {
    // 146.256 HBAR (TOOLS.md shows 146.25).
    let ev = expected_value(
        prob(956_000),
        bps(176),
        bps(500),
        Amount::ZERO,
        Amount::new(10_000 * HBAR),
    )
    .unwrap();
    assert_eq!(ev, Pnl::new(14_625_600_000));
}

#[test]
fn kelly_size_golden() {
    let k = kelly_size(
        prob(956_000),
        bps(176),
        bps(500),
        bps(3000),
        Amount::new(121_200 * HBAR),
    )
    .unwrap();
    assert_eq!(k.raw_ppm, 8_310_000, "raw f = 8.31");
    assert_eq!(k.fraction, prob(300_000), "cap binds");
    assert_eq!(k.size, Amount::new(36_360 * HBAR));
}

#[test]
fn calibrate_golden() {
    assert_eq!(
        calibrate(prob(970_000), prob(970_000)).unwrap(),
        prob(955_900)
    );
    // No history yet: kappa = 0.8.
    assert_eq!(kappa(&[]).unwrap(), prob(800_000));
}

#[test]
fn ratio_forecast_golden() {
    let f = ratio_forecast(
        Price::new(112_000_000),
        Amount::new(3_000 * SAUCE), // $3,000 in USDC base units
        bps(5000),
        Price::new(1_600_000),           // $0.016
        Amount::new(60_000_000 * SAUCE), // 60M xSAUCE
        Bps::ZERO,
    )
    .unwrap();
    assert_eq!(f.buyback, Amount::new(93_750 * SAUCE));
    assert_eq!(f.mid, Price::new(112_156_250));
    assert_eq!(f.low, Price::new(112_156_250));
    assert_eq!(f.high, Price::new(112_156_250));
}

#[test]
fn cap_band_golden() {
    let p = Price::new;
    // TOOLS.md cap_band: a buy band ends at the pool price, a sell band starts above it.
    assert_eq!(
        cap_band(Side::Buy, p(127_000_000), p(128_500_000), p(128_100_000)).unwrap(),
        Some((p(127_000_000), p(128_100_000)))
    );
    assert_eq!(
        cap_band(Side::Sell, p(127_000_000), p(128_500_000), p(128_100_000)).unwrap(),
        Some((p(128_100_001), p(128_500_000)))
    );
    // A band that is already on its side stays as it is.
    assert_eq!(
        cap_band(Side::Buy, p(127_000_000), p(128_000_000), p(128_100_000)).unwrap(),
        Some((p(127_000_000), p(128_000_000)))
    );
    // A buy band above the price and a sell band below it have no room.
    assert_eq!(
        cap_band(Side::Buy, p(129_000_000), p(130_000_000), p(128_100_000)).unwrap(),
        None
    );
    assert_eq!(
        cap_band(Side::Sell, p(120_000_000), p(128_000_000), p(128_100_000)).unwrap(),
        None
    );
}

#[test]
fn rfq_bound_golden() {
    assert_eq!(
        rfq_bound(Price::new(130_000_000), Price::new(1_000_000)).unwrap(),
        Price::new(129_000_000)
    );
}

#[test]
fn simulate_swap_golden() {
    let pool = Reserves {
        token: Amount::new(1_000_000 * HBAR),
        underlying: Amount::new(1_300_000 * HBAR),
    };
    let out = simulate_swap(pool, Side::Sell, Amount::new(50_000 * HBAR), Bps::ZERO).unwrap();
    assert_eq!(
        out.price_after,
        Price::new(117_913_832),
        "price after 1.1791"
    );
    assert_eq!(out.amount_out, Amount::new(6_190_476_190_476));
    assert_eq!(out.avg_price, Price::new(123_809_523));
    // 9.3% below 1.30.
    assert_eq!(
        slippage_bps(Price::new(130_000_000), out.price_after).unwrap(),
        bps(930)
    );
}

#[test]
fn exit_loss_bound_golden() {
    // 638.75 HBAR exactly; the bound rounds up when the product is not exact.
    let bound = exit_loss_bound(Amount::new(12_775 * HBAR), bps(500), Amount::ZERO).unwrap();
    assert_eq!(bound, Amount::new(63_875_000_000));
    assert_eq!(
        exit_loss_bound(Amount::new(1), bps(500), Amount::ZERO).unwrap(),
        Amount::new(1)
    );
}
