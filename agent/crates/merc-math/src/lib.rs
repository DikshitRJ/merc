//! Pure fixed-point math for Merc: units, directed rounding and every compute formula in
//! `docs/TOOLS.md` §4 and §5.
//!
//! Prices are `u128` scaled by 1e8, amounts are token base units, probabilities are ppm and
//! ratios are bps. All arithmetic is checked. Every rounding goes against Merc.
//!
//! This crate must not do I/O, use async, use floats in money paths or depend on another
//! merc crate. See `docs/CODEBASE.md` and `agent/crates/merc-math/AGENTS.md`.
//!
//! Exports: the unit newtypes in [`units`], [`MathError`], the rounding helpers and the
//! range formulas in [`range`].

mod error;
pub mod range;
pub mod rounding;
pub mod units;

#[cfg(test)]
mod proptests;

pub use error::MathError;
pub use range::{FillProfit, RangeAmounts, avg_fill, fill_profit, range_amounts};
pub use rounding::{div_down, div_up, isqrt, isqrt_up, mul_div_down, mul_div_up};
pub use units::{
    Amount, BPS, Bps, PPM, PRICE_DECIMALS, PRICE_SCALE, Pnl, Price, Prob, Side, Token,
};
