//! The Jev decision-model client (docs/MODELS.md section 2).
//!
//! Triage and Judge send the state and the typed questions of `prompts/decisions/*.json` to the
//! decision endpoint and read a probability for every option. Probabilities arrive as decimal
//! numbers and are turned into ppm integers by reading the digits, never through floats. In
//! Survival and Wind-down the client makes no call.
//!
//! The wire format is the Cloudflare REST API (`POST {base}/ai/run`, docs/MODELS.md section 2):
//! `{model, input: {state, questions}}`, answered by `{answers: {name: ...}}`, bare or inside
//! the v4 envelope `{success, errors, result}`. With `DECISION_API=typesafe` the body is
//! the flat `{model, state, questions}` of the `TypeSafe` API, as Ollama serves the local Laya
//! model at `/v1/systemone`. A `noul` answer holds its probability in `noul`; `choice` and `score` answers hold theirs in `probabilities`.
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
    /// The endpoint path after the base URL (`DECISION_PATH`, default `/ai/run`).
    pub path: String,
    /// `JUDGE_HORIZON_HOURS`, for the `{{horizon_hours}}` placeholder of the questions.
    pub horizon_hours: u32,
    /// `DECISION_API`: true for Cloudflare (`{model, input: {state, questions}}`), false for
    /// the native `TypeSafe` body (`{model, state, questions}`), which Ollama serves for Laya.
    pub wrap_input: bool,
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
        let ask = json!({"state": state, "questions": questions.get("questions")});
        let body = if self.config.wrap_input {
            json!({"model": self.config.model, "input": ask})
        } else {
            json!({"model": self.config.model, "state": state, "questions": questions.get("questions")})
        };
        let ctx = CallContext {
            kind: PaymentKind::Decision,
            model: self.config.model.clone(),
            tick_id: None,
        };
        let answer = self.gateway.post(&self.config.path, &body, ctx).await?;
        answers_of(answer)
    }
}

/// The `answers` object of a reply, bare or under one or more `result` levels (the Cloudflare
/// v4 envelope, then the job result `{state, result}` of live replies).
///
/// # Errors
/// [`ModelError::Provider`] when the envelope says `success: false` or lists errors (their
/// messages are kept). [`ModelError::Decode`] when there is no `answers` object.
fn answers_of(mut reply: Value) -> Result<Value, ModelError> {
    let errors = reply
        .get("errors")
        .and_then(Value::as_array)
        .filter(|e| !e.is_empty());
    if reply.get("success") == Some(&Value::Bool(false)) || errors.is_some() {
        let text = errors.map_or_else(String::new, |e| {
            e.iter()
                .map(|x| x.get("message").and_then(Value::as_str).unwrap_or("error"))
                .collect::<Vec<_>>()
                .join("; ")
        });
        return Err(ModelError::Provider(format!(
            "decision model refused: {text}"
        )));
    }
    while reply.get("answers").is_none()
        && let Some(result) = reply.get_mut("result")
    {
        reply = result.take();
    }
    match reply.get_mut("answers") {
        Some(answers) if answers.is_object() => Ok(answers.take()),
        _ => Err(ModelError::Decode("no answers".to_owned())),
    }
}

/// The probability of a `noul` answer, read from its `noul` field.
fn noul(answers: &Value, name: &str) -> Result<Prob, ModelError> {
    let value = answers
        .get(name)
        .and_then(|a| a.get("noul"))
        .ok_or_else(|| ModelError::Decode(format!("no noul answer for {name}")))?;
    ppm_of(value)
}

/// The urgency of a `score` answer: the most likely of four levels (none, low, medium, high).
///
/// `probabilities` maps level indexes (`"0"` to `"3"`) to probabilities. On a tie the higher
/// level wins. Urgency is a hint, not a gate, so a missing answer reads as low.
fn urgency(answers: &Value) -> Urgency {
    let top = answers
        .pointer("/urgency/probabilities")
        .and_then(Value::as_object)
        .and_then(|levels| {
            levels
                .iter()
                .filter_map(|(k, v)| {
                    Some((k.parse::<usize>().ok()?, ppm_of(v).map_or(0, Prob::get)))
                })
                .max_by_key(|(i, p)| (*p, *i))
        })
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
            .pointer("/seller_label/probabilities")
            .and_then(Value::as_object)
            .ok_or_else(|| ModelError::Decode("no seller_label probabilities".to_owned()))?;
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
