//! The state of one tick session, stored as JSON in the graph-flow session (ARCHITECTURE.md §4.4).
//!
//! Every step loads it, changes it and saves it. graph-flow writes it to Postgres after each
//! step, so a crashed tick resumes at the step that did not finish.
//!
//! Imports: `merc-domain` (answers, card, plan), `merc-models` (triage answer).
//! Exports: [`TickState`], [`ProveState`], [`GateResult`], [`GuardResult`].

use chrono::{DateTime, Utc};
use merc_domain::{Card, Hash32, Judgment, Observation, Plan, TickOutcome};
use merc_models::TriageAnswer;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// Result of the Gate step.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct GateResult {
    /// Least confidence that makes the trade worth it (ppm).
    pub p_star_ppm: u32,
    /// True when `p_used` is at least `p_star`.
    pub pass: bool,
}

/// Progress of Prove across Plan attempts.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProveState {
    /// Plans tried so far.
    pub attempts: u32,
    /// The lean-checker error of the last failed attempt, fed back to Plan.
    pub last_error: Option<String>,
    /// The proof hash of the passing plan. One check gives its own hash; several checks give
    /// SHA-256 over the hashes in check order.
    pub proof_hash: Option<Hash32>,
}

/// Result of the Guard step.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GuardResult {
    /// Every number has a matching receipt.
    pub receipts_ok: bool,
    /// The plan is inside the limits.
    pub limits_ok: bool,
    /// The plan is big and the guardian must approve.
    pub needs_guardian: bool,
    /// Why Guard said no, if it did.
    pub reason: Option<String>,
}

/// Everything a tick knows.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TickState {
    /// Session id (also the graph-flow session id).
    pub tick_id: Uuid,
    /// Start time.
    pub started_at: DateTime<Utc>,
    /// Observe result, one observation per target.
    pub snapshot: Vec<Observation>,
    /// Index in `snapshot` of the observation with the biggest gap.
    pub focus: usize,
    /// Triage answer.
    pub triage: Option<TriageAnswer>,
    /// Evidence summary (Investigate plus any second look).
    pub evidence: Option<String>,
    /// Second looks taken.
    pub second_looks: u32,
    /// Judge answer after calibration.
    pub judgment: Option<Judgment>,
    /// Gate answer.
    pub gate: Option<GateResult>,
    /// The assumption card.
    pub card: Option<Card>,
    /// The current plan.
    pub plan: Option<Plan>,
    /// Id of the stored plan row.
    pub plan_id: Option<Uuid>,
    /// Prove progress.
    pub prove: ProveState,
    /// Guard answer.
    pub guard: Option<GuardResult>,
    /// How the tick ends.
    pub outcome: TickOutcome,
}

impl TickState {
    /// A new state for tick `tick_id`.
    #[must_use]
    pub fn new(tick_id: Uuid) -> Self {
        Self {
            tick_id,
            started_at: Utc::now(),
            snapshot: Vec::new(),
            focus: 0,
            triage: None,
            evidence: None,
            second_looks: 0,
            judgment: None,
            gate: None,
            card: None,
            plan: None,
            plan_id: None,
            prove: ProveState::default(),
            guard: None,
            outcome: TickOutcome::Open,
        }
    }

    /// The observation Triage, Judge and Plan look at.
    #[must_use]
    pub fn focus(&self) -> Option<&Observation> {
        self.snapshot.get(self.focus)
    }
}
