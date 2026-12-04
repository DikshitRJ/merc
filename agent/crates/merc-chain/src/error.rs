//! The error type of `merc-chain`.
//!
//! Imports: `thiserror`.
//! Exports: [`ChainError`].

use thiserror::Error;

/// Errors from chain clients.
#[derive(Debug, Error)]
pub enum ChainError {
    /// The JSON-RPC relay or an `eth_call` failed.
    #[error("rpc: {0}")]
    Rpc(String),
    /// A transaction reverted or was not confirmed.
    #[error("transaction {tx} failed: {reason}")]
    Reverted {
        /// Transaction hash or id.
        tx: String,
        /// Reason, as reported.
        reason: String,
    },
    /// The mirror node answered with an error status.
    #[error("mirror node {status} for {path}")]
    Mirror {
        /// HTTP status.
        status: u16,
        /// Request path.
        path: String,
    },
    /// An HTTP transport error.
    #[error("http: {0}")]
    Http(#[from] reqwest::Error),
    /// A response did not decode.
    #[error("decode: {0}")]
    Decode(String),
    /// hiero-sdk returned an error (HCS, schedules).
    #[error("hedera: {0}")]
    Hedera(String),
    /// The signer failed.
    #[error("signer: {0}")]
    Signer(String),
    /// An input is not valid for the call.
    #[error("invalid input: {0}")]
    InvalidInput(&'static str),
    /// A call did not finish in time.
    #[error("timeout after {0} ms")]
    Timeout(u64),
    /// The call has no live client yet (for example pool reads before the `SaucerSwap` reader).
    #[error("not supported yet: {0}")]
    Unsupported(&'static str),
    /// A scripted failure of the fake chain.
    #[error("fake chain: {0}")]
    Fake(String),
}
