//! Pure fixed-point math for Merc: units, directed rounding and every compute formula in
//! `docs/TOOLS.md` §4 and §5.
//!
//! Prices are `u128` scaled by 1e8, amounts are token base units, probabilities are ppm and
//! ratios are bps. All arithmetic is checked. Every rounding goes against Merc.
//!
//! This crate must not do I/O, use async, use floats in money paths or depend on another
//! merc crate. See `docs/CODEBASE.md` and `agent/crates/merc-math/AGENTS.md`.
//!
//! Exports: the unit newtypes in [`units`], [`MathError`], the rounding helpers in [`rounding`],
//! and the formulas in [`range`], [`decision`], [`forecast`] and [`simulate`].

pub mod decision;
mod error;
pub mod forecast;
pub mod range;
pub mod rounding;
pub mod simulate;
pub mod units;

#[cfg(test)]
mod proptests;

pub use decision::{
    BRIER_WINDOW, KAPPA_DEFAULT, KAPPA_MIN, KellySize, MIN_CONFIDENCE_STEP_PPM, Resolved, brier,
    calibrate, expected_value, kappa, kelly_size, min_confidence,
};
pub use error::MathError;
pub use forecast::{RatioForecast, ratio_forecast, rfq_bound};
pub use range::{Edges, FillProfit, RangeAmounts, avg_fill, cap_band, fill_profit, range_amounts};
pub use rounding::{div_down, div_up, isqrt, isqrt_up, mul_div_down, mul_div_up};
pub use simulate::{
    Reserves, SwapResult, exit_loss_bound, exit_within_cap, loss_bps, simulate_swap, slippage_bps,
};
pub use units::{
    Amount, BPS, Bps, PPM, PRICE_DECIMALS, PRICE_SCALE, Pnl, Price, Prob, Side, Token,
};
