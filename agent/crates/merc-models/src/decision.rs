//! The decision-model trait: Triage and Judge (docs/MODELS.md).
//!
//! The decision model answers typed questions with probabilities. It never calls tools and
//! never moves money. M3 has fakes only; the Jev client arrives with M4.
//!
//! Imports: `merc-domain` ([`Label`], [`LabelProbs`], [`Prob`]), `serde`, [`crate::ModelError`].
//! Exports: [`Urgency`], [`TriageAnswer`], [`JudgeAnswer`], [`DecisionModel`].

use std::future::Future;

use merc_domain::{Label, LabelProbs, Prob};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::ModelError;

/// How soon Triage wants a decision.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Urgency {
    /// Can wait for the next tick.
    Low,
    /// Look now.
    Medium,
    /// Act now.
    High,
}

/// Triage answer: does this tick need a decision?
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TriageAnswer {
    /// Probability that the tick needs a decision (ppm).
    pub p: Prob,
    /// How soon.
    pub urgency: Urgency,
    /// One sentence for the record.
    pub reason: String,
}

/// Judge answer: who is selling, and how likely the rate holds.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct JudgeAnswer {
    /// Top seller label.
    pub label: Label,
    /// Probability of each label (ppm).
    pub label_probs: LabelProbs,
    /// Probability that the rate holds over the horizon, before calibration (ppm).
    pub p_raw: Prob,
}

/// The decision model behind Triage and Judge.
pub trait DecisionModel: Send + Sync {
    /// Triage for one tick. `snapshot` is the Observe result as JSON data.
    fn triage(
        &self,
        snapshot: &Value,
    ) -> impl Future<Output = Result<TriageAnswer, ModelError>> + Send;

    /// Judge the seller and the rate, given the snapshot and the evidence summary.
    fn judge(
        &self,
        snapshot: &Value,
        evidence: &str,
    ) -> impl Future<Output = Result<JudgeAnswer, ModelError>> + Send;
}

impl<T: DecisionModel + ?Sized> DecisionModel for &T {
    fn triage(
        &self,
        snapshot: &Value,
    ) -> impl Future<Output = Result<TriageAnswer, ModelError>> + Send {
        (**self).triage(snapshot)
    }

    fn judge(
        &self,
        snapshot: &Value,
        evidence: &str,
    ) -> impl Future<Output = Result<JudgeAnswer, ModelError>> + Send {
        (**self).judge(snapshot, evidence)
    }
}
