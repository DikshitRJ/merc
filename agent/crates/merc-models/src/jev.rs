//! The Jev decision-model client (docs/MODELS.md section 2).
//!
//! Triage and Judge send the state and the typed questions of `prompts/decisions/*.json` to the
//! decision endpoint and read a probability for every option. Probabilities arrive as decimal
//! numbers and are turned into ppm integers by reading the digits, never through floats. In
//! Survival and Wind-down the client makes no call.
//!
//! The wire format is an assumption (see docs/MODELS.md, open items): `POST {base}{path}` with
//! `{model, state, questions}`, answered by `{answers: {name: ...}}`.
//!
//! Imports: [`crate::Gateway`], [`crate::PromptStore`], [`crate::BudgetTracker`], `merc-domain`.
//! Exports: [`JevConfig`], [`JevClient`], [`ppm_of`].
//! Functions: [`JevClient::triage`], [`JevClient::judge`], [`ppm_of`].

use std::collections::BTreeMap;
use std::sync::Arc;

use merc_domain::{Label, LabelProbs, Prob};
use serde_json::{Value, json};

use crate::{
    BudgetTracker, CallContext, DecisionModel, Gateway, JudgeAnswer, ModelError, PaymentKind,
    PromptStore, TriageAnswer, Urgency,
};

/// Settings of the decision client.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct JevConfig {
    /// `DECISION_MODEL`.
    pub model: String,
    /// The endpoint path after the base URL (`DECISION_PATH`, default `/decide`).
    pub path: String,
    /// `JUDGE_HORIZON_HOURS`, for the `{{horizon_hours}}` placeholder of the questions.
    pub horizon_hours: u32,
}

/// The decision model behind Triage and Judge.
#[derive(Debug, Clone)]
pub struct JevClient {
    gateway: Gateway,
    config: JevConfig,
    prompts: Arc<PromptStore>,
    budget: Arc<BudgetTracker>,
}

/// A probability as ppm, read from the digits of a JSON number (0 to 1).
///
/// Digits after the sixth decimal are dropped. An exponent (`1e-6`) is read too. This never
/// uses floats.
///
/// # Errors
/// [`ModelError::Decode`] for a value that is not a number in 0 to 1, or that is written with an
/// exponent.
pub fn ppm_of(value: &Value) -> Result<Prob, ModelError> {
    let bad = || ModelError::Decode(format!("not a probability: {value}"));
    let text = value.as_number().ok_or_else(bad)?.to_string();
    let (mantissa, exp) = text.split_once(['e', 'E']).unwrap_or((text.as_str(), "0"));
    let exp: i32 = exp.parse().map_err(|_| bad())?;
    let (whole, frac) = mantissa.split_once('.').unwrap_or((mantissa, ""));
    let digits = format!("{whole}{frac}");
    if digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_digit()) || digits.len() > 30 {
        return Err(bad());
    }
    let frac_len = i32::try_from(frac.len()).map_err(|_| bad())?;
    let n: u128 = digits.parse().map_err(|_| bad())?;
    // value = n x 10^(exp - frac_len); ppm = value x 10^6.
    let shift = exp.saturating_sub(frac_len).saturating_add(6);
    let scale = |k: u32| 10_u128.checked_pow(k);
    let ppm = if shift >= 0 {
        n.checked_mul(scale(shift.unsigned_abs()).ok_or_else(bad)?)
            .ok_or_else(bad)?
    } else {
        // Digits below one millionth are dropped.
        scale(shift.unsigned_abs()).map_or(0, |d| n.checked_div(d).unwrap_or(0))
    };
    Prob::new(u32::try_from(ppm).map_err(|_| bad())?).map_err(|_| bad())
}

impl JevClient {
    /// A client. `prompts` is the live prompt set and `budget` the shared tracker.
    #[must_use]
    pub fn new(
        gateway: Gateway,
        config: JevConfig,
        prompts: Arc<PromptStore>,
        budget: Arc<BudgetTracker>,
    ) -> Self {
        Self {
            gateway,
            config,
            prompts,
            budget,
        }
    }

    /// Asks the questions of decision file `file` about `state` and returns the `answers` object.
    async fn ask(&self, file: &str, state: &Value, r_min: String) -> Result<Value, ModelError> {
        let budget = self.budget.state();
        if !budget.mode.models_allowed() {
            return Err(ModelError::Budget(budget.mode.as_str().to_owned()));
        }
        let mut values = BTreeMap::new();
        values.insert("r_min".to_owned(), r_min);
        values.insert(
            "horizon_hours".to_owned(),
            self.config.horizon_hours.to_string(),
        );
        let text = self
            .prompts
            .current()
            .render_decision(file, &values)
            .map_err(|e| ModelError::Provider(e.to_string()))?;
        let questions: Value =
            serde_json::from_str(&text).map_err(|e| ModelError::Decode(e.to_string()))?;
        let body = json!({
            "model": self.config.model,
            "state": state,
            "questions": questions.get("questions"),
        });
        let ctx = CallContext {
            kind: PaymentKind::Decision,
            model: self.config.model.clone(),
            tick_id: None,
        };
        let mut answer = self.gateway.post(&self.config.path, &body, ctx).await?;
        match answer.get_mut("answers") {
            Some(answers) => Ok(answers.take()),
            None => Err(ModelError::Decode("no answers".to_owned())),
        }
    }
}

/// The probability of a `noul` answer: `{p}` or a bare number.
fn noul(answers: &Value, name: &str) -> Result<Prob, ModelError> {
    let answer = answers
        .get(name)
        .ok_or_else(|| ModelError::Decode(format!("no answer for {name}")))?;
    ppm_of(answer.get("p").unwrap_or(answer))
}

/// The urgency of a `score` answer: the most likely of four levels (none, low, medium, high).
fn urgency(answers: &Value) -> Urgency {
    let probs = answers
        .pointer("/urgency/probs")
        .and_then(Value::as_array)
        .map(|levels| {
            levels
                .iter()
                .map(|v| ppm_of(v).map_or(0, Prob::get))
                .collect::<Vec<_>>()
        })
        .unwrap_or_default();
    let top = probs
        .iter()
        .enumerate()
        .rev()
        .max_by_key(|(_, p)| **p)
        .map_or(0, |(i, _)| i);
    match top {
        3 => Urgency::High,
        2 => Urgency::Medium,
        _ => Urgency::Low,
    }
}

impl DecisionModel for JevClient {
    async fn triage(&self, snapshot: &Value) -> Result<TriageAnswer, ModelError> {
        let answers = self.ask("triage", snapshot, String::new()).await?;
        Ok(TriageAnswer {
            p: noul(&answers, "needs_decision")?,
            urgency: urgency(&answers),
            reason: answers
                .pointer("/needs_decision/reason")
                .and_then(Value::as_str)
                .unwrap_or("decision model")
                .to_owned(),
        })
    }

    async fn judge(&self, snapshot: &Value, evidence: &str) -> Result<JudgeAnswer, ModelError> {
        let r_min = snapshot.get("r_min").map_or_else(
            || "the redemption value in the state".to_owned(),
            |v| v.as_str().map_or_else(|| v.to_string(), str::to_owned),
        );
        let state = json!({"snapshot": snapshot, "evidence": evidence, "r_min": r_min});
        let answers = self.ask("judge", &state, r_min).await?;
        let probs = answers
            .pointer("/seller_label/probs")
            .and_then(Value::as_object)
            .ok_or_else(|| ModelError::Decode("no seller_label probs".to_owned()))?;
        let mut label_probs = LabelProbs::new();
        for label in Label::ALL {
            let key = serde_json::to_value(label).map_err(|e| ModelError::Decode(e.to_string()))?;
            if let Some(v) = key.as_str().and_then(|k| probs.get(k)) {
                label_probs.insert(label, ppm_of(v)?);
            }
        }
        // The most likely label; on a tie the earlier one in prompt order.
        let label = label_probs
            .iter()
            .fold(None::<(Label, Prob)>, |best, (l, p)| match best {
                Some((_, bp)) if bp >= *p => best,
                _ => Some((*l, *p)),
            })
            .map(|(l, _)| l)
            .ok_or_else(|| ModelError::Decode("no known label in seller_label".to_owned()))?;
        Ok(JudgeAnswer {
            label,
            label_probs,
            p_raw: noul(&answers, "rate_holds")?,
        })
    }
}
