//! RFQ sessions and signed quotes.
//!
//! Imports: `merc-domain` ([`RfqStatus`], [`Hash32`], units), `sqlx`, `uuid`, `chrono`.
//! Exports: [`NewRfq`], [`NewQuote`] and the `Store` methods `insert_rfq`,
//! `set_rfq_status`, `append_rfq_message`, `insert_quote`, `nonce_used`.

use chrono::{DateTime, Utc};
use merc_domain::{Amount, Hash32, Price, RfqStatus, Token};
use serde_json::Value;
use uuid::Uuid;

use crate::codec::{dec, i64_of, serde_name};
use crate::{Store, StoreError};

/// A new RFQ from a seller.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewRfq {
    /// The RFQ session, if started.
    pub tick_id: Option<Uuid>,
    /// Seller identity (agent id or address).
    pub counterparty: String,
    /// Token offered.
    pub token: Token,
    /// Amount offered in base units.
    pub amount: Amount,
}

/// A signed quote to store.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewQuote {
    /// The RFQ.
    pub rfq_id: Uuid,
    /// Price, 1e8.
    pub price: Price,
    /// Bound `r_min − m`, 1e8. The database rejects `price > bound`.
    pub bound: Price,
    /// Nonce, unique across all quotes.
    pub nonce: u64,
    /// Expiry.
    pub expiry: DateTime<Utc>,
    /// Signature bytes.
    pub signature: Vec<u8>,
    /// Proof hash posted to HCS.
    pub proof_hash: Hash32,
}

impl Store {
    /// Stores a new RFQ (status `open`) and returns its id.
    ///
    /// # Errors
    /// Returns [`StoreError::Db`] on a database error.
    pub async fn insert_rfq(&self, rfq: &NewRfq) -> Result<Uuid, StoreError> {
        let id = Uuid::now_v7();
        sqlx::query!(
            "insert into rfqs (id, tick_id, counterparty, token, amount)
             values ($1, $2, $3, $4, $5::text::numeric)",
            id,
            rfq.tick_id,
            rfq.counterparty,
            serde_name(&rfq.token)?,
            dec(rfq.amount.get())
        )
        .execute(&self.pool)
        .await?;
        Ok(id)
    }

    /// Sets the status of an RFQ.
    ///
    /// # Errors
    /// Returns [`StoreError::NotFound`] for an unknown id.
    pub async fn set_rfq_status(&self, id: Uuid, status: RfqStatus) -> Result<(), StoreError> {
        let done = sqlx::query!(
            "update rfqs set status = $2 where id = $1",
            id,
            serde_name(&status)?
        )
        .execute(&self.pool)
        .await?;
        if done.rows_affected() == 0 {
            return Err(StoreError::NotFound("rfq"));
        }
        Ok(())
    }

    /// Appends one message to the RFQ transcript.
    ///
    /// # Errors
    /// Returns [`StoreError::NotFound`] for an unknown id.
    pub async fn append_rfq_message(&self, id: Uuid, message: &Value) -> Result<(), StoreError> {
        let done = sqlx::query!(
            "update rfqs set transcript = transcript || jsonb_build_array($2::jsonb) where id = $1",
            id,
            message
        )
        .execute(&self.pool)
        .await?;
        if done.rows_affected() == 0 {
            return Err(StoreError::NotFound("rfq"));
        }
        Ok(())
    }

    /// Stores a signed quote and returns its id.
    ///
    /// # Errors
    /// Returns [`StoreError::Db`] for a reused nonce or a price above the bound.
    pub async fn insert_quote(&self, quote: &NewQuote) -> Result<Uuid, StoreError> {
        let id = Uuid::now_v7();
        sqlx::query!(
            "insert into quotes (id, rfq_id, price_e8, bound_e8, nonce, expiry, signature, proof_hash)
             values ($1, $2, $3::text::numeric, $4::text::numeric, $5, $6, $7, $8)",
            id,
            quote.rfq_id,
            dec(quote.price.get()),
            dec(quote.bound.get()),
            i64_of("nonce", quote.nonce)?,
            quote.expiry,
            quote.signature,
            quote.proof_hash.bytes().as_slice()
        )
        .execute(&self.pool)
        .await?;
        Ok(id)
    }

    /// True when a quote with `nonce` exists.
    ///
    /// # Errors
    /// Returns [`StoreError::Db`] on a database error.
    pub async fn nonce_used(&self, nonce: u64) -> Result<bool, StoreError> {
        let used = sqlx::query_scalar!(
            r#"select exists (select 1 from quotes where nonce = $1) as "used!""#,
            i64_of("nonce", nonce)?
        )
        .fetch_one(&self.pool)
        .await?;
        Ok(used)
    }
}
