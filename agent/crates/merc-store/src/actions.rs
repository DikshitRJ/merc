//! Execute actions with an idempotency key (session, step, call).
//!
//! Imports: `merc-domain` ([`ExecutedAction`], [`ActionCall`], [`ActionStatus`]), `sqlx`.
//! Exports: the `Store` methods `record_action`, `update_action`, `action_for`,
//! `actions_for_tick`.

use merc_domain::{ActionCall, ActionStatus, ExecutedAction};
use uuid::Uuid;

use crate::codec::enum_of;
use crate::{Store, StoreError};

impl Store {
    /// Records an action before it is sent. Returns false when the same
    /// (session, step, call) already exists, so a resumed session never sends twice.
    ///
    /// # Errors
    /// Returns [`StoreError::Db`] on a database error.
    pub async fn record_action(&self, action: &ExecutedAction) -> Result<bool, StoreError> {
        let done = sqlx::query!(
            "insert into actions (id, tick_id, plan_id, step, call, tx_id, status)
             values ($1, $2, $3, $4, $5, $6, $7)
             on conflict (tick_id, step, call) do nothing",
            action.id,
            action.tick_id,
            action.plan_id,
            action.step,
            action.call.as_str(),
            action.tx_id,
            action.status.as_str()
        )
        .execute(&self.pool)
        .await?;
        Ok(done.rows_affected() == 1)
    }

    /// Updates the status and transaction id of an action.
    ///
    /// # Errors
    /// Returns [`StoreError::NotFound`] for an unknown id.
    pub async fn update_action(
        &self,
        id: Uuid,
        status: ActionStatus,
        tx_id: Option<&str>,
    ) -> Result<(), StoreError> {
        let done = sqlx::query!(
            "update actions set status = $2, tx_id = coalesce($3, tx_id), updated_at = now()
             where id = $1",
            id,
            status.as_str(),
            tx_id
        )
        .execute(&self.pool)
        .await?;
        if done.rows_affected() == 0 {
            return Err(StoreError::NotFound("action"));
        }
        Ok(())
    }

    /// The action for (session, step, call), if recorded.
    ///
    /// # Errors
    /// Returns [`StoreError::Db`] or [`StoreError::Corrupt`].
    pub async fn action_for(
        &self,
        tick_id: Uuid,
        step: &str,
        call: ActionCall,
    ) -> Result<Option<ExecutedAction>, StoreError> {
        let row = sqlx::query!(
            "select id, tick_id, plan_id, step, call, tx_id, status from actions
             where tick_id = $1 and step = $2 and call = $3",
            tick_id,
            step,
            call.as_str()
        )
        .fetch_optional(&self.pool)
        .await?;
        row.map(|r| {
            Ok(ExecutedAction {
                id: r.id,
                tick_id: r.tick_id,
                plan_id: r.plan_id,
                step: r.step,
                call: enum_of("actions.call", &r.call, ActionCall::parse)?,
                tx_id: r.tx_id,
                status: enum_of("actions.status", &r.status, ActionStatus::parse)?,
            })
        })
        .transpose()
    }

    /// Every action of a session, oldest first.
    ///
    /// # Errors
    /// Returns [`StoreError::Db`] or [`StoreError::Corrupt`].
    pub async fn actions_for_tick(&self, tick_id: Uuid) -> Result<Vec<ExecutedAction>, StoreError> {
        let rows = sqlx::query!(
            "select id, tick_id, plan_id, step, call, tx_id, status from actions
             where tick_id = $1 order by created_at, id",
            tick_id
        )
        .fetch_all(&self.pool)
        .await?;
        rows.into_iter()
            .map(|r| {
                Ok(ExecutedAction {
                    id: r.id,
                    tick_id: r.tick_id,
                    plan_id: r.plan_id,
                    step: r.step,
                    call: enum_of("actions.call", &r.call, ActionCall::parse)?,
                    tx_id: r.tx_id,
                    status: enum_of("actions.status", &r.status, ActionStatus::parse)?,
                })
            })
            .collect()
    }
}
