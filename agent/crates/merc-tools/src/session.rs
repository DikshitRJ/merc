//! Per-session tool state: the Observe snapshot and the receipt book.
//!
//! Receipt ids are `t1`, `t2`, ... in call order, unique within the session.
//!
//! Imports: `merc-domain` ([`Observation`], [`Receipt`], [`ReceiptId`]), `chrono`, `uuid`,
//! [`crate::canonical`].
//! Exports: [`Session`].

use std::sync::{Mutex, MutexGuard, PoisonError};

use chrono::{SubsecRound, Utc};
use merc_domain::{Observation, Receipt, ReceiptId};
use serde_json::Value;
use uuid::Uuid;

use crate::canonical::receipt_hash;

/// Mutable receipt list.
#[derive(Debug, Default)]
struct Book {
    receipts: Vec<Receipt>,
}

/// Tool context for one tick or RFQ session.
#[derive(Debug)]
pub struct Session {
    tick_id: Uuid,
    snapshot: Vec<Observation>,
    book: Mutex<Book>,
}

impl Session {
    /// A session for `tick_id` bound to the observations Observe made.
    #[must_use]
    pub fn new(tick_id: Uuid, snapshot: Vec<Observation>) -> Self {
        Self {
            tick_id,
            snapshot,
            book: Mutex::new(Book::default()),
        }
    }

    /// Resumes a session with its stored receipts, so new ids continue after them.
    #[must_use]
    pub fn resume(tick_id: Uuid, snapshot: Vec<Observation>, receipts: Vec<Receipt>) -> Self {
        Self {
            tick_id,
            snapshot,
            book: Mutex::new(Book { receipts }),
        }
    }

    /// The session id.
    #[must_use]
    pub const fn tick_id(&self) -> Uuid {
        self.tick_id
    }

    /// The Observe snapshot.
    #[must_use]
    pub fn snapshot(&self) -> &[Observation] {
        &self.snapshot
    }

    /// The observation whose pool has `address` (case-insensitive).
    #[must_use]
    pub fn pool(&self, address: &str) -> Option<&Observation> {
        self.snapshot
            .iter()
            .find(|o| o.pool.address.eq_ignore_ascii_case(address))
    }

    /// Ids of the snapshot's observations.
    #[must_use]
    pub fn snapshot_ids(&self) -> Vec<Uuid> {
        self.snapshot.iter().map(|o| o.id).collect()
    }

    /// Locks the book; a poisoned lock still yields the data.
    fn book(&self) -> MutexGuard<'_, Book> {
        self.book.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Every receipt so far, in call order.
    #[must_use]
    pub fn receipts(&self) -> Vec<Receipt> {
        self.book().receipts.clone()
    }

    /// Records a call: assigns the next id, hashes it and keeps it.
    pub(crate) fn record(
        &self,
        tool: &str,
        input: Value,
        output: Value,
        snapshot: Option<Uuid>,
    ) -> Receipt {
        let mut book = self.book();
        let next = book
            .receipts
            .iter()
            .map(|r| r.id.number())
            .max()
            .unwrap_or(0)
            .saturating_add(1);
        let receipt = Receipt {
            id: ReceiptId::nth(next),
            receipt: Uuid::now_v7(),
            tick_id: self.tick_id,
            tool: tool.to_owned(),
            hash: receipt_hash(tool, &input, &output, snapshot),
            input,
            output,
            snapshot,
            // Microseconds, the precision of Postgres timestamptz.
            at: Utc::now().trunc_subsecs(6),
        };
        book.receipts.push(receipt.clone());
        receipt
    }
}

/// The observation in `snapshot` whose pool has `address` (case-insensitive).
pub(crate) fn find_pool<'a>(
    snapshot: &'a [Observation],
    address: &str,
) -> Result<&'a Observation, crate::ToolError> {
    snapshot
        .iter()
        .find(|o| o.pool.address.eq_ignore_ascii_case(address))
        .ok_or_else(|| crate::ToolError::MissingContext(format!("pool {address} not in snapshot")))
}
