//! The error type of `merc-store`.
//!
//! Imports: `thiserror`, `sqlx`, `merc-domain`.
//! Exports: [`StoreError`].

use merc_domain::DomainError;
use thiserror::Error;

/// Errors from the store.
#[derive(Debug, Error)]
pub enum StoreError {
    /// A database error.
    #[error("database: {0}")]
    Db(#[from] sqlx::Error),
    /// A migration failed.
    #[error("migration: {0}")]
    Migrate(#[from] sqlx::migrate::MigrateError),
    /// JSON (de)serialisation of a stored body failed.
    #[error("json: {0}")]
    Json(#[from] serde_json::Error),
    /// A stored value does not decode (bad integer text, unknown enum id, wrong hash length).
    #[error("corrupt value in column {column}: {value:?}")]
    Corrupt {
        /// Column name.
        column: &'static str,
        /// The value as text.
        value: String,
    },
    /// A value does not fit the column type.
    #[error("value out of range for {0}")]
    OutOfRange(&'static str),
    /// An embedding has the wrong dimension or a non-finite value.
    #[error("embedding must have {expected} finite values, got {got}")]
    BadEmbedding {
        /// Expected dimension.
        expected: usize,
        /// Received dimension.
        got: usize,
    },
    /// A row does not exist.
    #[error("{0} not found")]
    NotFound(&'static str),
    /// A lesson cites a fill that does not exist or is not closed.
    #[error("lesson evidence rejected: {0}")]
    BadEvidence(&'static str),
    /// A history query broke a rule.
    #[error(transparent)]
    Domain(#[from] DomainError),
}
