//! The error type of `merc-graph`.
//!
//! Imports: `thiserror` and the error types of the crates the steps call.
//! Exports: [`GraphError`].

use merc_chain::ChainError;
use merc_domain::DomainError;
use merc_models::ModelError;
use merc_store::StoreError;
use merc_tools::ToolError;
use thiserror::Error;

use crate::rfq::RfqError;

/// Errors from a step or from the engine. A failed step ends the tick; the next tick starts
/// again, never in the middle of a transaction.
#[derive(Debug, Error)]
pub enum GraphError {
    /// A store call failed.
    #[error(transparent)]
    Store(#[from] StoreError),
    /// A tool call failed.
    #[error(transparent)]
    Tool(#[from] ToolError),
    /// A chain call failed.
    #[error(transparent)]
    Chain(#[from] ChainError),
    /// A model call failed.
    #[error(transparent)]
    Model(#[from] ModelError),
    /// A domain rule failed.
    #[error(transparent)]
    Domain(#[from] DomainError),
    /// An RFQ request or reply was refused.
    #[error(transparent)]
    Rfq(#[from] RfqError),
    /// graph-flow failed (storage, missing task).
    #[error("graph-flow: {0}")]
    Flow(#[from] graph_flow::GraphError),
    /// JSON failed.
    #[error("json: {0}")]
    Json(#[from] serde_json::Error),
    /// The session state does not have what the step needs.
    #[error("session state: {0}")]
    State(&'static str),
    /// A setting is missing or wrong.
    #[error("config: {0}")]
    Config(String),
}
