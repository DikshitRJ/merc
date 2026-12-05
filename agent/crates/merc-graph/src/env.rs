//! What every step needs: store, chain, models, tool box settings and the config.
//!
//! Imports: `merc-chain` (traits), `merc-store`, `merc-models`, `merc-tools`.
//! Exports: [`Chain`], [`Env`], [`ScopedTools`] (crate-private helper).

use merc_chain::{
    GuardianScheduler, HcsPublisher, MirrorReader, PoolReader, QuoteSigner, VaultReader,
    VaultWriter,
};
use std::sync::Arc;

use merc_domain::Receipt;
use merc_models::{
    BudgetTracker, DecisionModel, Embedder, Llm, ModelError, PaymentLog, PromptStore, ToolCaller,
    ToolDef, ToolReply,
};
use merc_store::Store;
use merc_tools::{LeanClient, Scopes, Session, ToolBox, ToolScope};
use serde_json::Value;

use crate::config::GraphConfig;
use crate::error::GraphError;
use crate::state::TickState;

/// Every chain capability the graph uses. One client type gives all of them: the live
/// client in the binary, `FakeChain` in tests.
pub trait Chain:
    MirrorReader
    + VaultReader
    + VaultWriter
    + QuoteSigner
    + HcsPublisher
    + PoolReader
    + GuardianScheduler
    + 'static
{
}

impl<T> Chain for T where
    T: MirrorReader
        + VaultReader
        + VaultWriter
        + QuoteSigner
        + HcsPublisher
        + PoolReader
        + GuardianScheduler
        + 'static
{
}

/// The dependencies of the step graph.
#[derive(Debug)]
pub struct Env<C, L, D, E> {
    /// Postgres access.
    pub store: Store,
    /// Chain access.
    pub chain: C,
    /// The LLM (Investigate, Second look, Plan).
    pub llm: L,
    /// The decision model (Triage, Judge).
    pub decision: D,
    /// The embedder.
    pub embedder: E,
    /// lean-checker, if configured.
    pub lean: Option<LeanClient>,
    /// Tool scopes per LLM step.
    pub scopes: Scopes,
    /// Settings.
    pub config: GraphConfig,
    /// The AI budget, if real models are paid for (fakes have none).
    pub budget: Option<Arc<BudgetTracker>>,
    /// Payments waiting to be stored and posted.
    pub payments: Option<Arc<PaymentLog>>,
    /// The live prompts, if real models run. Cards record the hashes of the set in use.
    pub prompts: Option<Arc<PromptStore>>,
}

impl<C, L, D, E> Env<C, L, D, E>
where
    C: Chain,
    L: Llm + 'static,
    D: DecisionModel + 'static,
    E: Embedder + 'static,
{
    /// An environment without lean-checker. Prove then fails with a missing-context error.
    #[allow(clippy::too_many_arguments)] // a plain bundle of the dependencies
    pub const fn new(
        store: Store,
        chain: C,
        llm: L,
        decision: D,
        embedder: E,
        scopes: Scopes,
        config: GraphConfig,
    ) -> Self {
        Self {
            store,
            chain,
            llm,
            decision,
            embedder,
            lean: None,
            scopes,
            config,
            budget: None,
            payments: None,
            prompts: None,
        }
    }

    /// Adds the live prompt store, so that each card records the hashes of the prompts in use.
    #[must_use]
    pub fn with_prompts(mut self, prompts: Arc<PromptStore>) -> Self {
        self.prompts = Some(prompts);
        self
    }

    /// Adds the lean-checker client.
    #[must_use]
    pub fn with_lean(mut self, lean: LeanClient) -> Self {
        self.lean = Some(lean);
        self
    }

    /// A tool box over the chain, the embedder, the store and lean-checker.
    pub(crate) fn toolbox(&self) -> ToolBox<&C, &E> {
        let mut tools = ToolBox::new(&self.chain, &self.embedder).with_store(self.store.clone());
        if let Some(lean) = &self.lean {
            tools = tools.with_lean(lean.clone());
        }
        tools
    }

    /// The tool session of a tick: its snapshot and the receipts stored so far.
    pub(crate) async fn session(&self, state: &TickState) -> Result<Session, GraphError> {
        let receipts = self.store.receipts_for_tick(state.tick_id).await?;
        Ok(Session::resume(
            state.tick_id,
            state.snapshot.clone(),
            receipts,
        ))
    }

    /// The scope of an LLM step from `scopes.json`.
    pub(crate) fn scope(&self, step: &str) -> Result<&ToolScope, GraphError> {
        self.scopes
            .scope(step)
            .ok_or_else(|| GraphError::Config(format!("scopes.json has no scope {step:?}")))
    }
}

/// A scope for a step that runs plain code (Judge, Gate, Prove). Not read from the file.
pub(crate) fn code_scope(name: &str, tools: &[&str]) -> ToolScope {
    ToolScope {
        name: name.to_owned(),
        tools: tools.iter().map(|t| (*t).to_owned()).collect(),
    }
}

/// Gives a model the tools of one scope and nothing else.
pub(crate) struct ScopedTools<'a, C, E> {
    /// The tool box.
    pub(crate) tools: &'a ToolBox<&'a C, &'a E>,
    /// The tick's session.
    pub(crate) session: &'a Session,
    /// The scope.
    pub(crate) scope: &'a ToolScope,
}

impl<C: Chain, E: Embedder + 'static> ToolCaller for ScopedTools<'_, C, E> {
    async fn call(&self, name: &str, input: Value) -> Result<ToolReply, ModelError> {
        let receipt: Receipt = self
            .tools
            .call(self.session, self.scope, name, input)
            .await
            .map_err(|e| ModelError::Provider(e.to_string()))?;
        Ok(ToolReply {
            receipt_id: receipt.id.to_string(),
            output: receipt.output,
        })
    }

    fn specs(&self) -> Vec<ToolDef> {
        merc_tools::specs(self.scope)
            .into_iter()
            .map(|spec| ToolDef {
                name: spec.name.to_owned(),
                description: spec.description.to_owned(),
                parameters: spec.parameters,
            })
            .collect()
    }
}
