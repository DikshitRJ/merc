//! Assumption cards and plans.
//!
//! Imports: `merc-domain` ([`Card`], [`Plan`], [`Hash32`]), `sqlx`, `uuid`.
//! Exports: [`ProofStatus`], [`NewPlan`], [`PlanRow`] and the `Store` methods
//! `insert_card`, `card`, `set_card_hcs_seq`, `insert_plan`, `set_plan_proof`, `plan`.

use merc_domain::{Card, Hash32, Label, Plan, Price};
use uuid::Uuid;

use crate::codec::{
    dec, enum_of, hash_of, i32_of, i64_of, ppm, prob_of, serde_enum_of, serde_name, u32_of, u64_of,
    u128_of,
};
use crate::{Store, StoreError};

/// Result of the Prove step for a plan.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProofStatus {
    /// Not checked yet.
    Pending,
    /// lean-checker passed.
    Pass,
    /// A theorem failed.
    Fail,
    /// The proof body was rejected before Lean ran.
    Rejected,
    /// Lean timed out.
    Timeout,
}

impl ProofStatus {
    /// Every status.
    pub const ALL: [Self; 5] = [
        Self::Pending,
        Self::Pass,
        Self::Fail,
        Self::Rejected,
        Self::Timeout,
    ];

    /// The stored id.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Pending => "pending",
            Self::Pass => "pass",
            Self::Fail => "fail",
            Self::Rejected => "rejected",
            Self::Timeout => "timeout",
        }
    }

    /// Parses a stored id.
    #[must_use]
    pub fn parse(text: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|s| s.as_str() == text)
    }
}

/// A plan to store for a card.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewPlan {
    /// The card.
    pub card_id: Uuid,
    /// The session.
    pub tick_id: Uuid,
    /// The plan body.
    pub plan: Plan,
    /// Prove attempt, from 1.
    pub attempt: u32,
}

/// A stored plan.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlanRow {
    /// Plan id.
    pub id: Uuid,
    /// The card.
    pub card_id: Uuid,
    /// The session.
    pub tick_id: Uuid,
    /// The plan body.
    pub plan: Plan,
    /// Prove result.
    pub proof_status: ProofStatus,
    /// Proof hash, once passed.
    pub proof_hash: Option<Hash32>,
    /// Prove attempt.
    pub attempt: u32,
}

impl Store {
    /// Stores an assumption card.
    ///
    /// # Errors
    /// Returns [`StoreError::Db`] on a database error.
    pub async fn insert_card(&self, card: &Card) -> Result<(), StoreError> {
        let seq = card.hcs_seq.map(|s| i64_of("hcs_seq", s)).transpose()?;
        sqlx::query!(
            "insert into cards (id, tick_id, judgment_id, rfq_id, token, r_min_e8, horizon_h,
                                watch, label, p_used_ppm, prompt_hashes, hcs_seq)
             values ($1, $2, $3, $4, $5, $6::text::numeric, $7, $8, $9, $10, $11, $12)",
            card.id,
            card.tick_id,
            card.judgment_id,
            card.rfq_id,
            serde_name(&card.token)?,
            dec(card.r_min.get()),
            i32_of("horizon_h", card.horizon_h)?,
            serde_json::to_value(&card.watch)?,
            card.label.as_str(),
            ppm(card.p_used)?,
            serde_json::to_value(&card.prompt_hashes)?,
            seq
        )
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    /// Reads a card.
    ///
    /// # Errors
    /// Returns [`StoreError::NotFound`] for an unknown id.
    pub async fn card(&self, id: Uuid) -> Result<Card, StoreError> {
        let r = sqlx::query!(
            r#"select id, tick_id, judgment_id, rfq_id, token, r_min_e8::text as "r_min!",
                      horizon_h, watch, label, p_used_ppm, prompt_hashes, hcs_seq
               from cards where id = $1"#,
            id
        )
        .fetch_optional(&self.pool)
        .await?
        .ok_or(StoreError::NotFound("card"))?;
        Ok(Card {
            id: r.id,
            tick_id: r.tick_id,
            rfq_id: r.rfq_id,
            judgment_id: r.judgment_id,
            token: serde_enum_of("cards.token", &r.token)?,
            r_min: Price::new(u128_of("cards.r_min_e8", &r.r_min)?),
            horizon_h: u32_of("cards.horizon_h", r.horizon_h)?,
            watch: serde_json::from_value(r.watch)?,
            label: enum_of("cards.label", &r.label, Label::parse)?,
            p_used: prob_of("cards.p_used_ppm", r.p_used_ppm)?,
            prompt_hashes: serde_json::from_value(r.prompt_hashes)?,
            hcs_seq: r.hcs_seq.map(|s| u64_of("cards.hcs_seq", s)).transpose()?,
        })
    }

    /// Records the decisions-topic sequence number of a posted card.
    ///
    /// # Errors
    /// Returns [`StoreError::NotFound`] for an unknown id.
    pub async fn set_card_hcs_seq(&self, id: Uuid, seq: u64) -> Result<(), StoreError> {
        let done = sqlx::query!(
            "update cards set hcs_seq = $2 where id = $1",
            id,
            i64_of("hcs_seq", seq)?
        )
        .execute(&self.pool)
        .await?;
        if done.rows_affected() == 0 {
            return Err(StoreError::NotFound("card"));
        }
        Ok(())
    }

    /// Stores a plan attempt and returns its id.
    ///
    /// # Errors
    /// Returns [`StoreError::Db`] on a repeated attempt number for the card.
    pub async fn insert_plan(&self, new: &NewPlan) -> Result<Uuid, StoreError> {
        let id = Uuid::now_v7();
        sqlx::query!(
            "insert into plans (id, card_id, tick_id, body, attempt) values ($1, $2, $3, $4, $5)",
            id,
            new.card_id,
            new.tick_id,
            serde_json::to_value(&new.plan)?,
            i32_of("attempt", new.attempt)?
        )
        .execute(&self.pool)
        .await?;
        Ok(id)
    }

    /// Records the Prove result of a plan.
    ///
    /// # Errors
    /// Returns [`StoreError::NotFound`] for an unknown id.
    pub async fn set_plan_proof(
        &self,
        id: Uuid,
        status: ProofStatus,
        proof_hash: Option<Hash32>,
    ) -> Result<(), StoreError> {
        let hash = proof_hash.map(|h| h.bytes().to_vec());
        let done = sqlx::query!(
            "update plans set proof_status = $2, proof_hash = $3 where id = $1",
            id,
            status.as_str(),
            hash
        )
        .execute(&self.pool)
        .await?;
        if done.rows_affected() == 0 {
            return Err(StoreError::NotFound("plan"));
        }
        Ok(())
    }

    /// Reads a plan.
    ///
    /// # Errors
    /// Returns [`StoreError::NotFound`] for an unknown id.
    pub async fn plan(&self, id: Uuid) -> Result<PlanRow, StoreError> {
        let r = sqlx::query!(
            "select id, card_id, tick_id, body, proof_status, proof_hash, attempt
             from plans where id = $1",
            id
        )
        .fetch_optional(&self.pool)
        .await?
        .ok_or(StoreError::NotFound("plan"))?;
        Ok(PlanRow {
            id: r.id,
            card_id: r.card_id,
            tick_id: r.tick_id,
            plan: serde_json::from_value(r.body)?,
            proof_status: enum_of("plans.proof_status", &r.proof_status, ProofStatus::parse)?,
            proof_hash: r
                .proof_hash
                .map(|h| hash_of("plans.proof_hash", &h))
                .transpose()?,
            attempt: u32_of("plans.attempt", r.attempt)?,
        })
    }
}
