//! Scripted models for tests and for `merc tick --demo`: no network, no cost.
//!
//! `FakeDecisionModel` returns fixed Triage and Judge answers. `FakeLlm` runs scripted tool
//! calls through the real [`ToolCaller`] and builds the plan from the replies, so every plan
//! number carries a real receipt. Both count their calls, so a test can prove that a quiet
//! tick calls no model. The feature `fake` turns this module on.
//!
//! Imports: `crate::decision`, `crate::llm`, `crate::Embedder`, `merc-domain`.
//! Exports: [`FakeDecisionModel`], [`FakeLlm`], [`PlanScript`], [`FakeEmbedder`].

// The fakes answer at once, so their async trait methods have nothing to await.
#![allow(clippy::unused_async_trait_impl)]

use std::collections::VecDeque;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use merc_domain::{Label, LabelProbs, Plan, Prob};
use serde_json::Value;

use crate::decision::{DecisionModel, JudgeAnswer, TriageAnswer, Urgency};
use crate::llm::{Llm, LlmStep, ToolCaller, ToolReply};
use crate::{Embedder, ModelError};

/// Locks a mutex; a poisoned lock still yields the data (tests only).
fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

/// A ppm probability, or a provider error.
fn prob(ppm: u32) -> Result<Prob, ModelError> {
    Prob::new(ppm).map_err(|e| ModelError::Provider(e.to_string()))
}

#[derive(Debug)]
struct DecisionState {
    triage: Prob,
    judges: VecDeque<JudgeAnswer>,
    triage_calls: usize,
    judge_calls: usize,
    judge_snapshots: Vec<Value>,
}

/// A decision model with fixed answers. Judge answers come from a queue; the last one
/// repeats.
#[derive(Debug)]
pub struct FakeDecisionModel {
    state: Mutex<DecisionState>,
}

impl FakeDecisionModel {
    /// A model whose Triage says `triage_ppm` and whose Judge says nothing yet.
    ///
    /// # Panics
    /// Panics when `triage_ppm` is above 1,000,000 (a test bug).
    #[must_use]
    #[allow(clippy::expect_used)]
    pub fn new(triage_ppm: u32) -> Self {
        Self {
            state: Mutex::new(DecisionState {
                triage: prob(triage_ppm).expect("triage ppm"),
                judges: VecDeque::new(),
                triage_calls: 0,
                judge_calls: 0,
                judge_snapshots: Vec::new(),
            }),
        }
    }

    /// Queues a Judge answer: top `label` with probability 0.9 and `p_raw_ppm`.
    ///
    /// # Panics
    /// Panics when `p_raw_ppm` is above 1,000,000 (a test bug).
    #[must_use]
    #[allow(clippy::expect_used)]
    pub fn with_judge(self, label: Label, p_raw_ppm: u32) -> Self {
        let mut probs = LabelProbs::new();
        probs.insert(label, prob(900_000).expect("0.9"));
        lock(&self.state).judges.push_back(JudgeAnswer {
            label,
            label_probs: probs,
            p_raw: prob(p_raw_ppm).expect("p_raw ppm"),
        });
        self
    }

    /// Queues a Judge answer like [`Self::with_judge`], but the top label has probability
    /// `label_ppm` instead of 0.9.
    ///
    /// # Panics
    /// Panics when a ppm value is above 1,000,000 (a test bug).
    #[must_use]
    #[allow(clippy::expect_used)]
    pub fn with_judge_confidence(self, label: Label, p_raw_ppm: u32, label_ppm: u32) -> Self {
        let mut probs = LabelProbs::new();
        probs.insert(label, prob(label_ppm).expect("label ppm"));
        lock(&self.state).judges.push_back(JudgeAnswer {
            label,
            label_probs: probs,
            p_raw: prob(p_raw_ppm).expect("p_raw ppm"),
        });
        self
    }

    /// The snapshot that each Judge call received, so a test can see what Jev would read.
    #[must_use]
    pub fn judge_snapshots(&self) -> Vec<Value> {
        lock(&self.state).judge_snapshots.clone()
    }

    /// How many times Triage ran.
    #[must_use]
    pub fn triage_calls(&self) -> usize {
        lock(&self.state).triage_calls
    }

    /// How many times Judge ran.
    #[must_use]
    pub fn judge_calls(&self) -> usize {
        lock(&self.state).judge_calls
    }
}

impl DecisionModel for FakeDecisionModel {
    async fn triage(&self, _snapshot: &Value) -> Result<TriageAnswer, ModelError> {
        let mut state = lock(&self.state);
        state.triage_calls = state.triage_calls.saturating_add(1);
        Ok(TriageAnswer {
            p: state.triage,
            urgency: Urgency::Medium,
            reason: "scripted".to_owned(),
        })
    }

    async fn judge(&self, snapshot: &Value, _evidence: &str) -> Result<JudgeAnswer, ModelError> {
        let mut state = lock(&self.state);
        state.judge_calls = state.judge_calls.saturating_add(1);
        state.judge_snapshots.push(snapshot.clone());
        let answer = if state.judges.len() > 1 {
            state.judges.pop_front()
        } else {
            state.judges.front().cloned()
        };
        answer.ok_or_else(|| ModelError::Provider("no scripted judge answer".to_owned()))
    }
}

/// Builds a plan from the replies of the scripted tool calls.
pub type PlanBuilder = Arc<dyn Fn(&[ToolReply]) -> Plan + Send + Sync>;

/// One Plan attempt: tool calls to run, then a builder for the plan.
#[derive(Clone)]
pub struct PlanScript {
    /// Tool name and input, run in order.
    pub calls: Vec<(String, Value)>,
    /// Builds the plan from the replies, in call order.
    pub build: PlanBuilder,
}

impl std::fmt::Debug for PlanScript {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PlanScript")
            .field("calls", &self.calls)
            .finish_non_exhaustive()
    }
}

#[derive(Debug, Default)]
struct LlmState {
    summary: String,
    investigate_calls: Vec<(String, Value)>,
    plans: VecDeque<PlanScript>,
    investigations: usize,
    plan_attempts: usize,
    plan_contexts: Vec<Value>,
    look_contexts: Vec<(LlmStep, Value)>,
}

/// An LLM with scripted tool calls. Plan scripts come from a queue; the last one repeats.
#[derive(Debug, Default)]
pub struct FakeLlm {
    state: Mutex<LlmState>,
}

impl FakeLlm {
    /// An LLM whose evidence summary is `summary`.
    #[must_use]
    pub fn new(summary: &str) -> Self {
        Self {
            state: Mutex::new(LlmState {
                summary: summary.to_owned(),
                ..LlmState::default()
            }),
        }
    }

    /// Adds a read-tool call that Investigate and Second look make.
    #[must_use]
    pub fn with_investigate_call(self, tool: &str, input: Value) -> Self {
        lock(&self.state)
            .investigate_calls
            .push((tool.to_owned(), input));
        self
    }

    /// Queues a Plan attempt.
    #[must_use]
    pub fn with_plan(self, script: PlanScript) -> Self {
        lock(&self.state).plans.push_back(script);
        self
    }

    /// Investigate and Second look runs so far.
    #[must_use]
    pub fn investigations(&self) -> usize {
        lock(&self.state).investigations
    }

    /// Plan attempts so far.
    #[must_use]
    pub fn plan_attempts(&self) -> usize {
        lock(&self.state).plan_attempts
    }

    /// Every LLM call so far (investigations and plan attempts).
    #[must_use]
    pub fn total_calls(&self) -> usize {
        let state = lock(&self.state);
        state.investigations.saturating_add(state.plan_attempts)
    }

    /// The step and context of each Investigate and Second look run.
    #[must_use]
    pub fn look_contexts(&self) -> Vec<(LlmStep, Value)> {
        lock(&self.state).look_contexts.clone()
    }

    /// The context of each Plan attempt, so a test can see the lean-checker error fed back.
    #[must_use]
    pub fn plan_contexts(&self) -> Vec<Value> {
        lock(&self.state).plan_contexts.clone()
    }
}

impl Llm for FakeLlm {
    async fn investigate<T: ToolCaller>(
        &self,
        step: LlmStep,
        context: &Value,
        tools: &T,
    ) -> Result<String, ModelError> {
        let (calls, summary) = {
            let mut state = lock(&self.state);
            state.investigations = state.investigations.saturating_add(1);
            state.look_contexts.push((step, context.clone()));
            (state.investigate_calls.clone(), state.summary.clone())
        };
        for (name, input) in calls {
            tools.call(&name, input).await?;
        }
        Ok(summary)
    }

    async fn plan<T: ToolCaller>(&self, context: &Value, tools: &T) -> Result<Plan, ModelError> {
        let script = {
            let mut state = lock(&self.state);
            state.plan_attempts = state.plan_attempts.saturating_add(1);
            state.plan_contexts.push(context.clone());
            if state.plans.len() > 1 {
                state.plans.pop_front()
            } else {
                state.plans.front().cloned()
            }
        }
        .ok_or_else(|| ModelError::Provider("no scripted plan".to_owned()))?;
        let mut replies = Vec::new();
        for (name, input) in &script.calls {
            replies.push(tools.call(name, input.clone()).await?);
        }
        Ok((script.build)(&replies))
    }
}

/// An embedder that returns a zero vector of `dim` values.
#[derive(Debug, Clone, Copy)]
pub struct FakeEmbedder {
    dim: usize,
}

impl FakeEmbedder {
    /// An embedder of `dim` values per vector.
    #[must_use]
    pub const fn new(dim: usize) -> Self {
        Self { dim }
    }
}

impl Embedder for FakeEmbedder {
    async fn embed(&self, _text: &str) -> Result<Vec<f32>, ModelError> {
        Ok(vec![0.0; self.dim])
    }
}
#[cfg(test)]
mod tests {
    use super::*;

    struct NoTools;

    impl ToolCaller for NoTools {
        async fn call(&self, name: &str, _input: Value) -> Result<ToolReply, ModelError> {
            Err(ModelError::Provider(format!("no tool {name}")))
        }
    }

    #[tokio::test]
    async fn decision_fake_counts_calls_and_repeats_the_last_judge_answer() {
        let model = FakeDecisionModel::new(50_000)
            .with_judge(Label::MarketPanic, 550_000)
            .with_judge(Label::ForcedLiquidation, 970_000);
        assert_eq!(model.triage(&Value::Null).await.unwrap().p.get(), 50_000);
        assert_eq!(
            model.judge(&Value::Null, "").await.unwrap().label,
            Label::MarketPanic
        );
        for _ in 0..2 {
            assert_eq!(
                model.judge(&Value::Null, "").await.unwrap().label,
                Label::ForcedLiquidation
            );
        }
        assert_eq!((model.triage_calls(), model.judge_calls()), (1, 3));
    }

    #[tokio::test]
    async fn llm_fake_without_a_script_fails_and_counts() {
        let llm = FakeLlm::new("summary");
        assert_eq!(
            llm.investigate(LlmStep::Investigate, &Value::Null, &NoTools)
                .await
                .unwrap(),
            "summary"
        );
        assert!(llm.plan(&Value::Null, &NoTools).await.is_err());
        assert_eq!((llm.investigations(), llm.plan_attempts()), (1, 1));
        assert_eq!(llm.total_calls(), 2);
    }
}
