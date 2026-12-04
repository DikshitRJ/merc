//! The error type of `merc-domain`.
//!
//! Imports: `thiserror`, `merc-math` ([`MathError`]).
//! Exports: [`DomainError`].

use merc_math::MathError;
use thiserror::Error;

/// Validation errors for domain values.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum DomainError {
    /// A receipt id is not of the form `t<n>` with n ≥ 1.
    #[error("invalid receipt id {0:?}: expected t1, t2, ...")]
    InvalidReceiptId(String),
    /// A hex value has the wrong length or a non-hex character.
    #[error("invalid hex value {0:?}")]
    InvalidHex(String),
    /// An EVM address is not `0x` followed by 40 hex characters.
    #[error("invalid EVM address {0:?}")]
    InvalidAddress(String),
    /// A decimal string does not parse as an unsigned integer.
    #[error("invalid integer string {0:?}")]
    InvalidInteger(String),
    /// A plan breaks a structural rule.
    #[error("invalid plan: {0}")]
    InvalidPlan(&'static str),
    /// A history query breaks a rule in docs/TOOLS.md §3.
    #[error("invalid history query: {0}")]
    InvalidQuery(&'static str),
    /// A unit conversion failed.
    #[error(transparent)]
    Math(#[from] MathError),
}
