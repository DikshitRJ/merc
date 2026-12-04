//! Tool receipts.
//!
//! Imports: `merc-domain` ([`Receipt`], [`ReceiptId`]), `sqlx`, `uuid`.
//! Exports: the `Store` methods `insert_receipt` and `receipts_for_tick`.

use merc_domain::{Receipt, ReceiptId};
use uuid::Uuid;

use crate::codec::hash_of;
use crate::{Store, StoreError};

impl Store {
    /// Stores a receipt. The short id must be new in its session.
    ///
    /// # Errors
    /// Returns [`StoreError::Db`] on a duplicate short id or an unknown tick or snapshot.
    pub async fn insert_receipt(&self, receipt: &Receipt) -> Result<(), StoreError> {
        sqlx::query!(
            "insert into receipts (id, tick_id, short_id, tool, input, output, snapshot, hash, at)
             values ($1, $2, $3, $4, $5, $6, $7, $8, $9)",
            receipt.receipt,
            receipt.tick_id,
            receipt.id.as_str(),
            receipt.tool,
            receipt.input,
            receipt.output,
            receipt.snapshot,
            receipt.hash.bytes().as_slice(),
            receipt.at
        )
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    /// Every receipt of a session, in call order.
    ///
    /// # Errors
    /// Returns [`StoreError::Db`] or [`StoreError::Corrupt`].
    pub async fn receipts_for_tick(&self, tick_id: Uuid) -> Result<Vec<Receipt>, StoreError> {
        let rows = sqlx::query!(
            "select id, tick_id, short_id, tool, input, output, snapshot, hash, at
             from receipts where tick_id = $1 order by at, id",
            tick_id
        )
        .fetch_all(&self.pool)
        .await?;
        rows.into_iter()
            .map(|r| {
                Ok(Receipt {
                    id: ReceiptId::parse(&r.short_id).map_err(|_| StoreError::Corrupt {
                        column: "receipts.short_id",
                        value: r.short_id.clone(),
                    })?,
                    receipt: r.id,
                    tick_id: r.tick_id,
                    tool: r.tool,
                    input: r.input,
                    output: r.output,
                    snapshot: r.snapshot,
                    hash: hash_of("receipts.hash", &r.hash)?,
                    at: r.at,
                })
            })
            .collect()
    }
}
