//! Evidence and Judge answers, and the resolved history for Brier and κ.
//!
//! Imports: `merc-domain` (judgments, [`Resolved`]), `sqlx`, `uuid`.
//! Exports: [`NewEvidence`] and the `Store` methods `insert_evidence`, `insert_judgment`,
//! `resolve_judgment`, `resolved_history`.

use merc_domain::{Judgment, ReceiptId, Resolved};
use uuid::Uuid;

use crate::codec::{i64_of, ppm, prob_of, vector_text};
use crate::{Store, StoreError};

/// Investigate's evidence for one tick.
#[derive(Debug, Clone, PartialEq)]
pub struct NewEvidence {
    /// The tick.
    pub tick_id: Uuid,
    /// Summary text (≤ 250 words, facts with receipt ids).
    pub summary: String,
    /// Receipts the summary cites.
    pub receipt_ids: Vec<ReceiptId>,
    /// Embedding of the summary, if computed.
    pub embedding: Option<Vec<f32>>,
}

impl Store {
    /// Stores the evidence of a tick and returns its id.
    ///
    /// # Errors
    /// Returns [`StoreError::BadEmbedding`] for a wrong dimension and [`StoreError::Db`]
    /// when the tick already has evidence.
    pub async fn insert_evidence(&self, evidence: &NewEvidence) -> Result<Uuid, StoreError> {
        let id = Uuid::now_v7();
        let ids: Vec<String> = evidence
            .receipt_ids
            .iter()
            .map(|r| r.as_str().to_owned())
            .collect();
        let embedding = evidence.embedding.as_deref().map(vector_text).transpose()?;
        sqlx::query!(
            "insert into evidence (id, tick_id, summary, receipt_ids, embedding)
             values ($1, $2, $3, $4, $5::text::vector)",
            id,
            evidence.tick_id,
            evidence.summary,
            &ids,
            embedding
        )
        .execute(&self.pool)
        .await?;
        Ok(id)
    }

    /// Stores a Judge answer.
    ///
    /// # Errors
    /// Returns [`StoreError::Db`] on a database error.
    pub async fn insert_judgment(&self, j: &Judgment) -> Result<(), StoreError> {
        sqlx::query!(
            "insert into judgments (id, tick_id, label, label_probs, p_raw_ppm, p_used_ppm, second_look)
             values ($1, $2, $3, $4, $5, $6, $7)",
            j.id,
            j.tick_id,
            j.label.as_str(),
            serde_json::to_value(&j.label_probs)?,
            ppm(j.p_raw)?,
            ppm(j.p_used)?,
            j.second_look
        )
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    /// Records whether the assumption of a judgment held when its horizon ended.
    ///
    /// # Errors
    /// Returns [`StoreError::NotFound`] for an unknown id.
    pub async fn resolve_judgment(&self, id: Uuid, held: bool) -> Result<(), StoreError> {
        let done = sqlx::query!(
            "update judgments set held = $2, resolved_at = now() where id = $1",
            id,
            held
        )
        .execute(&self.pool)
        .await?;
        if done.rows_affected() == 0 {
            return Err(StoreError::NotFound("judgment"));
        }
        Ok(())
    }

    /// The last `window` resolved judgments, newest first, as Brier inputs (raw p).
    ///
    /// # Errors
    /// Returns [`StoreError::Db`] or [`StoreError::Corrupt`].
    pub async fn resolved_history(&self, window: u32) -> Result<Vec<Resolved>, StoreError> {
        let rows = sqlx::query!(
            r#"select p_raw_ppm, held as "held!" from judgments
               where resolved_at is not null and held is not null
               order by resolved_at desc limit $1"#,
            i64_of("window", u64::from(window))?
        )
        .fetch_all(&self.pool)
        .await?;
        rows.into_iter()
            .map(|r| {
                Ok(Resolved {
                    p: prob_of("judgments.p_raw_ppm", r.p_raw_ppm)?,
                    held: r.held,
                })
            })
            .collect()
    }
}
