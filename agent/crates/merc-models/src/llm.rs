//! The LLM trait: the steps where a model reads data through tools (docs/MODELS.md).
//!
//! A model step gets a JSON context and a [`ToolCaller`] limited to the step's scope. Every
//! number the model uses must come back from a tool call, so it carries a receipt id. M3 has
//! fakes only; the OpenAI-compatible client arrives with M4.
//!
//! Imports: `merc-domain` ([`Plan`]), `serde_json`, [`crate::ModelError`].
//! Exports: [`LlmStep`], [`ToolReply`], [`ToolCaller`], [`Llm`].

use std::future::Future;

use merc_domain::Plan;
use serde_json::Value;

use crate::{ModelError, ToolDef};

/// The graph steps that call an LLM.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LlmStep {
    /// First look at a tick that Triage flagged.
    Investigate,
    /// One more look when Judge is near 50/50.
    SecondLook,
}

/// What a tool call gives back to the model: the receipt id to cite and the output.
#[derive(Debug, Clone, PartialEq)]
pub struct ToolReply {
    /// Receipt id (`t1`, `t2`, ...) the model cites for numbers from this call.
    pub receipt_id: String,
    /// The tool output.
    pub output: Value,
}

/// Runs the tools of one step on behalf of a model. The graph implements it over the
/// step's scope, so a model cannot call a tool outside it.
pub trait ToolCaller: Send + Sync {
    /// Calls tool `name` with `input`.
    fn call(
        &self,
        name: &str,
        input: Value,
    ) -> impl Future<Output = Result<ToolReply, ModelError>> + Send;

    /// The tools of the scope, so a real model knows what it can call. The default is none,
    /// which suits the fakes.
    fn specs(&self) -> Vec<ToolDef> {
        Vec::new()
    }
}

/// The strong or cheap LLM behind Investigate, Second look and Plan.
pub trait Llm: Send + Sync {
    /// Reads data with read tools and returns an evidence summary (plain text).
    fn investigate<T: ToolCaller>(
        &self,
        step: LlmStep,
        context: &Value,
        tools: &T,
    ) -> impl Future<Output = Result<String, ModelError>> + Send;

    /// Computes numbers with compute and simulate tools and returns a plan whose numbers
    /// cite receipts. `context` holds the lean-checker error of the last attempt, if any.
    fn plan<T: ToolCaller>(
        &self,
        context: &Value,
        tools: &T,
    ) -> impl Future<Output = Result<Plan, ModelError>> + Send;
}
impl<T: Llm + ?Sized> Llm for &T {
    fn investigate<U: ToolCaller>(
        &self,
        step: LlmStep,
        context: &Value,
        tools: &U,
    ) -> impl Future<Output = Result<String, ModelError>> + Send {
        (**self).investigate(step, context, tools)
    }

    fn plan<U: ToolCaller>(
        &self,
        context: &Value,
        tools: &U,
    ) -> impl Future<Output = Result<Plan, ModelError>> + Send {
        (**self).plan(context, tools)
    }
}
