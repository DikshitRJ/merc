//! The error type of `merc-tools`.
//!
//! Imports: `thiserror`, the error types of `merc-math`, `merc-domain`, `merc-chain`,
//! `merc-store`, `merc-models`.
//! Exports: [`ToolError`].

use merc_chain::ChainError;
use merc_domain::DomainError;
use merc_math::MathError;
use merc_models::ModelError;
use merc_store::StoreError;
use thiserror::Error;

/// Errors from tools, the scope loader and the locked tools.
#[derive(Debug, Error)]
pub enum ToolError {
    /// No tool has this name.
    #[error("unknown tool {0:?}")]
    UnknownTool(String),
    /// The tool exists but the step's scope does not list it.
    #[error("tool {tool:?} is not in scope {scope:?}")]
    NotInScope {
        /// Tool name.
        tool: String,
        /// Scope (step) name.
        scope: String,
    },
    /// A scopes file names a locked tool.
    #[error("scope {scope:?} lists locked tool {tool:?}")]
    LockedInScope {
        /// Scope name.
        scope: String,
        /// Locked tool name.
        tool: String,
    },
    /// A scopes file is malformed.
    #[error("invalid scopes file: {0}")]
    BadScopes(String),
    /// The input does not match the tool's schema or a rule.
    #[error("bad input for {tool}: {reason}")]
    BadInput {
        /// Tool name.
        tool: String,
        /// What is wrong.
        reason: String,
    },
    /// The tool needs data the session does not have (no snapshot, no store, unknown pool).
    #[error("missing context: {0}")]
    MissingContext(String),
    /// The tool is listed in TOOLS.md but its data source arrives in a later milestone.
    #[error("tool {0} is not available yet")]
    Unavailable(&'static str),
    /// A locked call broke the commit-before-execute rule.
    #[error("commit before execute: {0}")]
    NotCommitted(&'static str),
    /// lean-checker failed to answer.
    #[error("lean-checker: {0}")]
    Lean(String),
    /// Math error from a formula.
    #[error(transparent)]
    Math(#[from] MathError),
    /// Domain validation error.
    #[error(transparent)]
    Domain(#[from] DomainError),
    /// Chain client error.
    #[error(transparent)]
    Chain(#[from] ChainError),
    /// Store error.
    #[error(transparent)]
    Store(#[from] StoreError),
    /// Model provider error.
    #[error(transparent)]
    Model(#[from] ModelError),
    /// JSON error.
    #[error("json: {0}")]
    Json(#[from] serde_json::Error),
}

impl ToolError {
    /// A [`ToolError::BadInput`] for `tool`.
    pub(crate) fn bad(tool: &str, reason: impl std::fmt::Display) -> Self {
        Self::BadInput {
            tool: tool.to_owned(),
            reason: reason.to_string(),
        }
    }
}
