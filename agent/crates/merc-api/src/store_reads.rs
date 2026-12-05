//! The read routes answered from Postgres.
//!
//! `StoreReads` calls the typed queries of `merc-store`. It never builds SQL. The playbook route
//! embeds the query text with the same embedder the agent uses.
//!
//! Imports: `merc-store` (queries), `merc-models` (`Embedder`), `merc-math` (`brier`),
//! `merc-domain` (`HistoryQuery`).
//! Exports: [`StoreReads`].
//! Functions: methods of [`StoreReads`]: `new` and the five reads.

use merc_domain::{HistoryKind, HistoryQuery};
use merc_math::{BRIER_WINDOW, brier};
use merc_models::Embedder;
use merc_store::{Store, StoreError};
use serde_json::{Value, json};

use crate::read::{ReadQuery, Reads};
use crate::wire::ApiError;

/// Number of lessons a playbook search returns.
const PLAYBOOK_HITS: u32 = 5;

/// Reads from the Merc database.
#[derive(Debug, Clone)]
pub struct StoreReads<E> {
    store: Store,
    embedder: E,
}

impl<E> StoreReads<E> {
    /// Reads from `store`. `embedder` turns the playbook query into a vector.
    pub const fn new(store: Store, embedder: E) -> Self {
        Self { store, embedder }
    }
}

/// Logs a store failure and hides the detail from the caller.
fn failed(error: &StoreError) -> ApiError {
    tracing::error!(%error, "a read route failed");
    ApiError::Internal
}

/// The history query of a list route.
fn history(kind: HistoryKind, q: &ReadQuery) -> HistoryQuery {
    let mut query = HistoryQuery::new(kind);
    query.token = q.token;
    query.label = if matches!(kind, HistoryKind::Fill | HistoryKind::Card) {
        q.label
    } else {
        None
    };
    query.from = q.from;
    query.to = q.to;
    query.limit = q.limit;
    query.page = q.page;
    query
}

impl<E: Embedder> Reads for StoreReads<E> {
    async fn books(&self, q: &ReadQuery) -> Result<Value, ApiError> {
        let rows = self
            .store
            .pnl_summary(q.from, q.to, q.token)
            .await
            .map_err(|e| failed(&e))?;
        Ok(json!({"rows": rows}))
    }

    async fn decisions(&self, q: &ReadQuery) -> Result<Value, ApiError> {
        let page = self
            .store
            .query_history(&history(HistoryKind::Card, q))
            .await
            .map_err(|e| failed(&e))?;
        Ok(json!(page))
    }

    async fn fills(&self, q: &ReadQuery) -> Result<Value, ApiError> {
        let page = self
            .store
            .query_history(&history(HistoryKind::Fill, q))
            .await
            .map_err(|e| failed(&e))?;
        Ok(json!(page))
    }

    async fn playbook(&self, text: &str) -> Result<Value, ApiError> {
        let vector = self.embedder.embed(text).await.map_err(|error| {
            tracing::error!(%error, "the playbook query could not be embedded");
            ApiError::Internal
        })?;
        let hits = self
            .store
            .playbook_search(&vector, PLAYBOOK_HITS)
            .await
            .map_err(|e| failed(&e))?;
        Ok(json!({"hits": hits}))
    }

    async fn brier(&self) -> Result<Value, ApiError> {
        let window = u32::try_from(BRIER_WINDOW).unwrap_or(u32::MAX);
        let resolved = self
            .store
            .resolved_history(window)
            .await
            .map_err(|e| failed(&e))?;
        let score = brier(&resolved).map_err(|error| {
            tracing::error!(%error, "the Brier score failed");
            ApiError::Internal
        })?;
        Ok(json!({
            "window": window,
            "resolved": resolved.len(),
            "brier_ppm": score.map(merc_math::Prob::get),
        }))
    }
}
