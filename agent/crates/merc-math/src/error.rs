//! The error type of `merc-math`.
//!
//! Every fallible function in the crate returns [`MathError`]. No function panics or wraps.
//!
//! Imports: `thiserror` (derives `Error` and `Display`).
//! Exports: [`MathError`].

use thiserror::Error;

/// Why a computation in `merc-math` failed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Error)]
pub enum MathError {
    /// A product, sum or conversion does not fit in its integer type.
    #[error("arithmetic overflow")]
    Overflow,
    /// A difference would go below zero where the result is unsigned.
    #[error("result is below zero")]
    Underflow,
    /// A divisor is zero.
    #[error("division by zero")]
    DivisionByZero,
    /// A price range has a zero lower edge or a lower edge above the upper edge.
    #[error("invalid range: lower {lower} must be positive and at most upper {upper}")]
    InvalidRange {
        /// Lower edge, 1e8-scaled.
        lower: u128,
        /// Upper edge, 1e8-scaled.
        upper: u128,
    },
    /// A probability is above 1,000,000 ppm.
    #[error("probability {0} ppm is above 1000000")]
    ProbOutOfRange(u32),
    /// A ratio is above 10,000 bps.
    #[error("ratio {0} bps is above 10000")]
    BpsOutOfRange(u16),
    /// A decimal string is empty, has a sign or a non-digit, or has more than 8 decimals.
    #[error("invalid decimal literal")]
    InvalidDecimal,
}
