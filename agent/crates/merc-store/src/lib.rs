//! Postgres access for Merc through sqlx: typed repositories, history queries, pgvector search.
//!
//! Every SQL statement lives here as a compile-checked `sqlx::query!`. Callers pass typed
//! values; no SQL is ever built from model text. Money columns are `numeric` holding exact
//! integers; this crate reads them as text and parses them into `u128` or `i128`.
//!
//! This crate must not build SQL from model text or read environment variables. See
//! `docs/CODEBASE.md` and `agent/crates/merc-store/AGENTS.md`.
//!
//! Imports: `sqlx` (Postgres pool, macros, migrations), `merc-domain` (types), `serde_json`,
//! `uuid`, `chrono`, `tokio` (the inventory lock queue), `tracing`.
//!
//! Exports: [`Store`], [`StoreError`], [`InventoryLock`], [`MIGRATOR`], [`EMBEDDING_DIM`] and
//! the row types of each repository module.

mod actions;
mod codec;
mod error;
mod feeds;
mod fills;
mod hcs;
mod history;
mod judgments;
mod learn;
mod lock;
mod observations;
mod plans;
mod receipts;
mod rfqs;
mod ticks;

use sqlx::PgPool;
use sqlx::postgres::PgPoolOptions;

pub use codec::EMBEDDING_DIM;
pub use error::StoreError;
pub use feeds::{FEED_PAGE_CHARS, FeedHeadline, FeedItemPage, NewFeedItem};
pub use history::HistoryPage;
pub use judgments::NewEvidence;
pub use learn::{LessonHit, PnlRow};
pub use lock::InventoryLock;
pub use plans::{NewPlan, PlanRow, ProofStatus};
pub use rfqs::{NewQuote, NewRfq, QuoteRow, RfqRow};
pub use ticks::TickRow;

/// The embedded migrations in `agent/migrations`.
pub static MIGRATOR: sqlx::migrate::Migrator = sqlx::migrate!("../../migrations");

/// Handle to the Merc database. Cheap to clone (it wraps a pool).
#[derive(Debug, Clone)]
pub struct Store {
    pool: PgPool,
    /// Queues this process's sessions in front of the Postgres inventory lock.
    inventory: lock::LocalQueue,
}

impl Store {
    /// Connects to `url` with a pool of at most `max_connections`.
    ///
    /// # Errors
    /// Returns [`StoreError::Db`] when the database is unreachable.
    pub async fn connect(url: &str, max_connections: u32) -> Result<Self, StoreError> {
        let pool = PgPoolOptions::new()
            .max_connections(max_connections)
            .acquire_timeout(std::time::Duration::from_secs(10))
            .connect(url)
            .await?;
        Ok(Self::from_pool(pool))
    }

    /// Wraps an existing pool (tests use the pool `sqlx::test` creates).
    #[must_use]
    pub fn from_pool(pool: PgPool) -> Self {
        Self {
            pool,
            inventory: lock::LocalQueue::default(),
        }
    }

    /// The underlying pool.
    #[must_use]
    pub const fn pool(&self) -> &PgPool {
        &self.pool
    }

    /// Runs every pending migration.
    ///
    /// # Errors
    /// Returns [`StoreError::Migrate`] when a migration fails.
    pub async fn migrate(&self) -> Result<(), StoreError> {
        MIGRATOR.run(&self.pool).await?;
        Ok(())
    }
}
