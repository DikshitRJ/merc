//! Post-mortems, lessons (pgvector search), P&L summaries and payments.
//!
//! Imports: `merc-domain` ([`Lesson`], [`PostMortem`], [`Payment`], units), `sqlx`, `chrono`.
//! Exports: [`LessonHit`], [`PnlRow`] and the `Store` methods `insert_post_mortem`,
//! `insert_lesson`, `set_lesson_hcs_seq`, `playbook_search`, `pnl_summary`,
//! `insert_payment`, `spent_since`.

use std::collections::BTreeSet;

use chrono::{DateTime, Utc};
use merc_domain::{Lesson, Payment, Pnl, PostMortem, Token};
use serde::Serialize;
use uuid::Uuid;

use crate::codec::{i64_of, i128_of, serde_name, u64_of, vector_text};
use crate::{Store, StoreError};

/// A lesson found by `playbook_search`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct LessonHit {
    /// The lesson.
    pub lesson: Lesson,
    /// Cosine similarity × 1e6, rounded.
    pub similarity_ppm: i32,
}

/// Realised and open P&L for one day, token, side and label.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct PnlRow {
    /// Day (UTC midnight, whatever the session time zone is).
    pub day: DateTime<Utc>,
    /// Token name.
    pub token: String,
    /// Side name.
    pub side: String,
    /// Label id, if any.
    pub label: Option<String>,
    /// Sum of realised P&L of closed fills, base units of the underlying.
    pub realized: Pnl,
    /// Number of open fills.
    pub open_fills: u64,
}

impl Store {
    /// Stores a post-mortem and the fills it cites.
    ///
    /// # Errors
    /// Returns [`StoreError::Db`] for an unknown fill and [`StoreError::BadEmbedding`].
    pub async fn insert_post_mortem(
        &self,
        pm: &PostMortem,
        embedding: Option<&[f32]>,
    ) -> Result<(), StoreError> {
        let embedding = embedding.map(vector_text).transpose()?;
        let mut tx = self.pool.begin().await?;
        sqlx::query!(
            "insert into post_mortems (id, body, embedding) values ($1, $2, $3::text::vector)",
            pm.id,
            pm.body,
            embedding
        )
        .execute(&mut *tx)
        .await?;
        sqlx::query!(
            "insert into post_mortem_fills (post_mortem_id, fill_id)
             select $1, f from unnest($2::uuid[]) as f on conflict do nothing",
            pm.id,
            &pm.fills
        )
        .execute(&mut *tx)
        .await?;
        tx.commit().await?;
        Ok(())
    }

    /// Stores a lesson only if it cites at least one fill and every cited fill exists and is
    /// closed. The check and the insert run in one transaction.
    ///
    /// # Errors
    /// Returns [`StoreError::BadEvidence`] when a fill is missing or open.
    pub async fn insert_lesson(
        &self,
        lesson: &Lesson,
        embedding: Option<&[f32]>,
    ) -> Result<(), StoreError> {
        let cited: Vec<Uuid> = lesson
            .evidence_fills
            .iter()
            .copied()
            .collect::<BTreeSet<_>>()
            .into_iter()
            .collect();
        if cited.is_empty() {
            return Err(StoreError::BadEvidence(
                "a lesson must cite at least one fill",
            ));
        }
        let embedding = embedding.map(vector_text).transpose()?;
        let mut tx = self.pool.begin().await?;
        let closed = sqlx::query_scalar!(
            r#"select count(*) as "n!" from fills where id = any($1) and closed_at is not null"#,
            &cited
        )
        .fetch_one(&mut *tx)
        .await?;
        if u64::try_from(closed).ok() != u64::try_from(cited.len()).ok() {
            return Err(StoreError::BadEvidence(
                "every cited fill must exist and be closed",
            ));
        }
        let seq = lesson.hcs_seq.map(|s| i64_of("hcs_seq", s)).transpose()?;
        sqlx::query!(
            "insert into lessons (id, text, evidence_fills, embedding, hcs_seq)
             values ($1, $2, $3, $4::text::vector, $5)",
            lesson.id,
            lesson.text,
            &cited,
            embedding,
            seq
        )
        .execute(&mut *tx)
        .await?;
        tx.commit().await?;
        Ok(())
    }

    /// Records the playbook-topic sequence number of a posted lesson.
    ///
    /// # Errors
    /// Returns [`StoreError::NotFound`] for an unknown id.
    pub async fn set_lesson_hcs_seq(&self, id: Uuid, seq: u64) -> Result<(), StoreError> {
        let done = sqlx::query!(
            "update lessons set hcs_seq = $2 where id = $1",
            id,
            i64_of("hcs_seq", seq)?
        )
        .execute(&self.pool)
        .await?;
        if done.rows_affected() == 0 {
            return Err(StoreError::NotFound("lesson"));
        }
        Ok(())
    }

    /// The `k` lessons nearest to `embedding` by cosine distance (k is clamped to 1..=10).
    ///
    /// # Errors
    /// Returns [`StoreError::BadEmbedding`] or [`StoreError::Db`].
    pub async fn playbook_search(
        &self,
        embedding: &[f32],
        k: u32,
    ) -> Result<Vec<LessonHit>, StoreError> {
        let query = vector_text(embedding)?;
        let k = i64::from(k.clamp(1, 10));
        let rows = sqlx::query!(
            r#"select id, text, evidence_fills, hcs_seq,
                      round(((1 - (embedding <=> $1::text::vector)) * 1000000)::numeric)::int as "sim!"
               from lessons where embedding is not null
               order by embedding <=> $1::text::vector limit $2"#,
            query,
            k
        )
        .fetch_all(&self.pool)
        .await?;
        rows.into_iter()
            .map(|r| {
                Ok(LessonHit {
                    lesson: Lesson {
                        id: r.id,
                        text: r.text,
                        evidence_fills: r.evidence_fills,
                        hcs_seq: r
                            .hcs_seq
                            .map(|s| u64_of("lessons.hcs_seq", s))
                            .transpose()?,
                    },
                    similarity_ppm: r.sim,
                })
            })
            .collect()
    }

    /// P&L by day, token, side and label for fills in `[from, to)`, newest day first.
    ///
    /// # Errors
    /// Returns [`StoreError::Db`] or [`StoreError::Corrupt`].
    pub async fn pnl_summary(
        &self,
        from: Option<DateTime<Utc>>,
        to: Option<DateTime<Utc>>,
        token: Option<Token>,
    ) -> Result<Vec<PnlRow>, StoreError> {
        let token = token.map(|t| serde_name(&t)).transpose()?;
        let rows = sqlx::query!(
            r#"select date_trunc('day', at, 'UTC') as "day!", token, side, label,
                      coalesce(sum(pnl) filter (where closed_at is not null), 0)::text as "realized!",
                      count(*) filter (where closed_at is null) as "open!"
               from fills
               where ($1::timestamptz is null or at >= $1) and ($2::timestamptz is null or at < $2)
                 and ($3::text is null or token = $3)
               group by 1, 2, 3, 4 order by 1 desc, 2, 3, 4"#,
            from,
            to,
            token
        )
        .fetch_all(&self.pool)
        .await?;
        rows.into_iter()
            .map(|r| {
                Ok(PnlRow {
                    day: r.day,
                    token: r.token,
                    side: r.side,
                    label: r.label,
                    realized: Pnl::new(i128_of("pnl", &r.realized)?),
                    open_fills: u64_of("open", r.open)?,
                })
            })
            .collect()
    }

    /// Stores a payment.
    ///
    /// # Errors
    /// Returns [`StoreError::Db`] for an unknown kind.
    pub async fn insert_payment(&self, p: &Payment) -> Result<(), StoreError> {
        sqlx::query!(
            "insert into payments (id, tick_id, kind, model, usd_micros, base_tx, at)
             values ($1, $2, $3, $4, $5, $6, $7)",
            p.id,
            p.tick_id,
            p.kind,
            p.model,
            i64_of("usd_micros", p.usd_micros)?,
            p.base_tx,
            p.at
        )
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    /// Total micro-USD of AI spend since `since` (budget input). Wallet top-ups are not spend.
    ///
    /// # Errors
    /// Returns [`StoreError::Db`] or [`StoreError::Corrupt`].
    pub async fn spent_since(&self, since: DateTime<Utc>) -> Result<u64, StoreError> {
        let total = sqlx::query_scalar!(
            r#"select coalesce(sum(usd_micros), 0)::bigint as "total!" from payments
               where at >= $1 and kind <> 'topup'"#,
            since
        )
        .fetch_one(&self.pool)
        .await?;
        u64_of("usd_micros", total)
    }
}
