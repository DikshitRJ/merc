//! Sessions: one row per tick or RFQ.
//!
//! Imports: `merc-domain` ([`TickKind`], [`TickOutcome`]), `sqlx`, `uuid`, `chrono`.
//! Exports: [`TickRow`] and the `Store` methods `start_tick`, `end_tick`, `tick`.

use chrono::{DateTime, Utc};
use merc_domain::{TickKind, TickOutcome};
use uuid::Uuid;

use crate::codec::enum_of;
use crate::{Store, StoreError};

/// A stored session.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TickRow {
    /// Session id.
    pub id: Uuid,
    /// Tick or RFQ.
    pub kind: TickKind,
    /// Start time.
    pub started_at: DateTime<Utc>,
    /// End time, once ended.
    pub ended_at: Option<DateTime<Utc>>,
    /// Outcome (`open` while running).
    pub outcome: TickOutcome,
}

impl Store {
    /// Starts a session and returns its new `UUIDv7` id.
    ///
    /// # Errors
    /// Returns [`StoreError::Db`] on a database error.
    pub async fn start_tick(&self, kind: TickKind) -> Result<Uuid, StoreError> {
        let id = Uuid::now_v7();
        sqlx::query!(
            "insert into ticks (id, kind) values ($1, $2)",
            id,
            kind.as_str()
        )
        .execute(&self.pool)
        .await?;
        Ok(id)
    }

    /// Ends a session with `outcome` and stamps the end time.
    ///
    /// # Errors
    /// Returns [`StoreError::NotFound`] for an unknown id.
    pub async fn end_tick(&self, id: Uuid, outcome: TickOutcome) -> Result<(), StoreError> {
        let done = sqlx::query!(
            "update ticks set outcome = $2, ended_at = now() where id = $1",
            id,
            outcome.as_str()
        )
        .execute(&self.pool)
        .await?;
        if done.rows_affected() == 0 {
            return Err(StoreError::NotFound("tick"));
        }
        Ok(())
    }

    /// Reads a session.
    ///
    /// # Errors
    /// Returns [`StoreError::NotFound`] for an unknown id.
    pub async fn tick(&self, id: Uuid) -> Result<TickRow, StoreError> {
        let row = sqlx::query!(
            "select id, kind, started_at, ended_at, outcome from ticks where id = $1",
            id
        )
        .fetch_optional(&self.pool)
        .await?
        .ok_or(StoreError::NotFound("tick"))?;
        Ok(TickRow {
            id: row.id,
            kind: enum_of("ticks.kind", &row.kind, TickKind::parse)?,
            started_at: row.started_at,
            ended_at: row.ended_at,
            outcome: enum_of("ticks.outcome", &row.outcome, TickOutcome::parse)?,
        })
    }
}
