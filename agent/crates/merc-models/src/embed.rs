//! The embedding provider trait.
//!
//! `merc-tools` embeds search queries and lessons through it. Embeddings are model output, not
//! money, so they are `f32`.
//!
//! Imports: `thiserror`.
//! Exports: [`Embedder`], [`ModelError`].

use std::future::Future;

use thiserror::Error;

/// Errors from model providers.
#[derive(Debug, Error)]
pub enum ModelError {
    /// The provider failed or answered with an error.
    #[error("provider: {0}")]
    Provider(String),
    /// The answer did not decode.
    #[error("decode: {0}")]
    Decode(String),
    /// The budget mode forbids the call (Survival or Wind-down).
    #[error("budget: {0}")]
    Budget(String),
}

/// Turns text into a fixed-size vector (`EMBEDDING_DIM` values).
pub trait Embedder: Send + Sync {
    /// Embeds `text`.
    fn embed(&self, text: &str) -> impl Future<Output = Result<Vec<f32>, ModelError>> + Send;
}

impl<T: Embedder + ?Sized> Embedder for &T {
    fn embed(&self, text: &str) -> impl Future<Output = Result<Vec<f32>, ModelError>> + Send {
        (**self).embed(text)
    }
}
