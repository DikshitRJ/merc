//! The inventory lock shared by tick and RFQ sessions (docs/ARCHITECTURE.md §4.2).
//!
//! Guard and Execute take it, so the inventory and loss checks never race with another
//! session's trade. A process-wide mutex queues the sessions of this process first, so only
//! one pool connection waits on the Postgres lock at a time. The Postgres lock is
//! `pg_advisory_xact_lock` in a transaction, so a crash or a dropped guard frees it.
//!
//! Imports: `sqlx` (transaction), `tokio` (mutex).
//! Exports: [`InventoryLock`] and the `Store` method `lock_inventory`.

use std::sync::Arc;

use sqlx::{Postgres, Transaction};
use tokio::sync::{Mutex, OwnedMutexGuard};

use crate::{Store, StoreError};

/// The advisory lock key ("MERCINV" and a version byte).
const INVENTORY_KEY: i64 = 0x4d45_5243_494e_5601;

/// Holds the inventory lock until [`InventoryLock::release`] or until it drops.
#[derive(Debug)]
pub struct InventoryLock {
    tx: Transaction<'static, Postgres>,
    _local: OwnedMutexGuard<()>,
}

impl InventoryLock {
    /// Releases the lock now. Dropping the guard releases it too, a little later.
    ///
    /// # Errors
    /// Returns [`StoreError::Db`] when the transaction cannot end. The lock is then released
    /// with the connection.
    pub async fn release(self) -> Result<(), StoreError> {
        self.tx.rollback().await?;
        Ok(())
    }
}

/// The process-wide queue in front of the Postgres lock.
pub(crate) type LocalQueue = Arc<Mutex<()>>;

impl Store {
    /// Waits for the inventory lock and returns it.
    ///
    /// # Errors
    /// Returns [`StoreError::Db`] when the database is unreachable.
    pub async fn lock_inventory(&self) -> Result<InventoryLock, StoreError> {
        let local = self.inventory.clone().lock_owned().await;
        let mut tx = self.pool.begin().await?;
        sqlx::query!(
            r#"select 1 as "locked!" from pg_advisory_xact_lock($1)"#,
            INVENTORY_KEY
        )
        .fetch_one(&mut *tx)
        .await?;
        Ok(InventoryLock { tx, _local: local })
    }
}
