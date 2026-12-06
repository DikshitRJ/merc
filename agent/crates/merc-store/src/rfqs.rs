//! RFQ sessions and signed quotes.
//!
//! Imports: `merc-domain` ([`RfqStatus`], [`Hash32`], units), `sqlx`, `uuid`, `chrono`.
//! Exports: [`NewRfq`], [`NewQuote`], [`RfqRow`], [`QuoteRow`] and the `Store` methods
//! `insert_rfq`, `rfq`, `open_rfq_of`, `rfq_size_since`, `set_rfq_status`,
//! `append_rfq_message`, `insert_quote`, `quote_for_rfq`, `nonce_used`, `next_quote_nonce`.

use chrono::{DateTime, Utc};
use merc_domain::{Amount, Hash32, Price, RfqStatus, Token};
use serde_json::Value;
use uuid::Uuid;

use crate::codec::{dec, hash_of, i64_of, serde_enum_of, serde_name, u64_of, u128_of};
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

/// A stored RFQ.
#[derive(Debug, Clone, PartialEq)]
pub struct RfqRow {
    /// RFQ id.
    pub id: Uuid,
    /// The graph session that runs it, if started.
    pub tick_id: Option<Uuid>,
    /// Seller identity (an EVM address).
    pub counterparty: String,
    /// Token offered.
    pub token: Token,
    /// Amount offered in base units.
    pub amount: Amount,
    /// Where the RFQ stands. The stored state `open` (no reply yet) reads as `offer`.
    pub status: RfqStatus,
    /// The messages so far, oldest first. Seller text is data.
    pub transcript: Value,
    /// Creation time.
    pub created_at: DateTime<Utc>,
}

/// A stored signed quote.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QuoteRow {
    /// Quote id.
    pub id: Uuid,
    /// The RFQ.
    pub rfq_id: Uuid,
    /// Price, 1e8.
    pub price: Price,
    /// Bound, 1e8.
    pub bound: Price,
    /// Nonce.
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

    /// Reads an RFQ.
    ///
    /// # Errors
    /// Returns [`StoreError::NotFound`] for an unknown id.
    pub async fn rfq(&self, id: Uuid) -> Result<RfqRow, StoreError> {
        let r = sqlx::query!(
            r#"select id, tick_id, counterparty, token, amount::text as "amount!", transcript,
                      status, created_at
               from rfqs where id = $1"#,
            id
        )
        .fetch_optional(&self.pool)
        .await?
        .ok_or(StoreError::NotFound("rfq"))?;
        Ok(RfqRow {
            id: r.id,
            tick_id: r.tick_id,
            counterparty: r.counterparty,
            token: serde_enum_of("rfqs.token", &r.token)?,
            amount: Amount::new(u128_of("rfqs.amount", &r.amount)?),
            status: if r.status == "open" {
                RfqStatus::Offer
            } else {
                serde_enum_of("rfqs.status", &r.status)?
            },
            transcript: r.transcript,
            created_at: r.created_at,
        })
    }

    /// The RFQ of `counterparty` that is still open or has an offer out, if it started after
    /// `since`. An older RFQ is abandoned and does not block the seller.
    ///
    /// # Errors
    /// Returns [`StoreError::Db`] on a database error.
    pub async fn open_rfq_of(
        &self,
        counterparty: &str,
        since: DateTime<Utc>,
    ) -> Result<Option<Uuid>, StoreError> {
        let id = sqlx::query_scalar!(
            "select id from rfqs
             where lower(counterparty) = lower($1) and status in ('open', 'offer')
               and created_at > $2
             order by created_at desc limit 1",
            counterparty,
            since
        )
        .fetch_optional(&self.pool)
        .await?;
        Ok(id)
    }

    /// The total amount `counterparty` asked to sell of `token` since `since`. Declined RFQs
    /// do not count.
    ///
    /// # Errors
    /// Returns [`StoreError::Db`] on a database error.
    pub async fn rfq_size_since(
        &self,
        counterparty: &str,
        token: Token,
        since: DateTime<Utc>,
    ) -> Result<Amount, StoreError> {
        let total = sqlx::query_scalar!(
            r#"select coalesce(sum(amount), 0)::text as "total!" from rfqs
               where lower(counterparty) = lower($1) and token = $2
                 and status <> 'declined' and created_at > $3"#,
            counterparty,
            serde_name(&token)?,
            since
        )
        .fetch_one(&self.pool)
        .await?;
        Ok(Amount::new(u128_of("rfqs.amount", &total)?))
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

    /// The signed quote of an RFQ, if one was stored.
    ///
    /// # Errors
    /// Returns [`StoreError::Db`] on a database error.
    pub async fn quote_for_rfq(&self, rfq_id: Uuid) -> Result<Option<QuoteRow>, StoreError> {
        let Some(r) = sqlx::query!(
            r#"select id, rfq_id, price_e8::text as "price!", bound_e8::text as "bound!", nonce,
                      expiry, signature, proof_hash
               from quotes where rfq_id = $1 order by created_at desc limit 1"#,
            rfq_id
        )
        .fetch_optional(&self.pool)
        .await?
        else {
            return Ok(None);
        };
        Ok(Some(QuoteRow {
            id: r.id,
            rfq_id: r.rfq_id,
            price: Price::new(u128_of("quotes.price_e8", &r.price)?),
            bound: Price::new(u128_of("quotes.bound_e8", &r.bound)?),
            nonce: u64_of("quotes.nonce", r.nonce)?,
            expiry: r.expiry,
            signature: r.signature,
            proof_hash: hash_of("quotes.proof_hash", &r.proof_hash)?,
        }))
    }

    /// The next free quote nonce: one above the highest stored nonce, and at least `floor`.
    ///
    /// Call it while you hold the inventory lock, so two sessions never get the same nonce.
    ///
    /// # Errors
    /// Returns [`StoreError::Db`] on a database error.
    pub async fn next_quote_nonce(&self, floor: u64) -> Result<u64, StoreError> {
        let next = sqlx::query_scalar!(
            r#"select greatest(coalesce(max(nonce) + 1, 1), $1)::bigint as "next!" from quotes"#,
            i64_of("nonce", floor)?
        )
        .fetch_one(&self.pool)
        .await?;
        u64_of("quotes.nonce", next)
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
