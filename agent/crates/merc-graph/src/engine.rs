//! The engine: builds the graph, stores sessions in Postgres and runs ticks.
//!
//! Every step is a graph-flow task. The session is saved after each step, so a crashed tick
//! resumes at the step that did not finish ([`Engine::resume_tick`]).
//!
//! Imports: `graph-flow` (graph, runner, Postgres session storage), [`crate::env`].
//! Exports: [`Engine`], [`TickReport`].

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use async_trait::async_trait;
use graph_flow::{
    Context, ExecutionStatus, FlowRunner, GraphBuilder, NextAction, PostgresSessionStorage,
    Session, SessionStorage, Task, TaskResult,
};
use merc_chain::TxRef;
use merc_domain::{TickKind, TickOutcome};
use merc_models::{CallContext, DecisionModel, Embedder, Llm, PaymentKind, paid};
use tracing::Instrument;
use uuid::Uuid;

use crate::env::{Chain, Env};
use crate::error::GraphError;
use crate::state::TickState;
use crate::step::{Next, Step};

/// How a tick ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TickReport {
    /// The session id.
    pub tick_id: Uuid,
    /// The outcome stored in `ticks`.
    pub outcome: TickOutcome,
}

/// One graph-flow task. It runs one [`Step`] of the tick graph.
struct StepTask<C, L, D, E> {
    env: Arc<Env<C, L, D, E>>,
    step: Step,
}

#[async_trait]
impl<C, L, D, E> Task for StepTask<C, L, D, E>
where
    C: Chain,
    L: Llm + 'static,
    D: DecisionModel + 'static,
    E: Embedder + 'static,
{
    fn id(&self) -> &str {
        self.step.id()
    }

    async fn run(&self, context: Context) -> graph_flow::Result<TaskResult> {
        let mut state: TickState = context
            .get("state")
            .ok_or_else(|| graph_flow::GraphError::ContextError("no tick state".to_owned()))?;
        let span = tracing::info_span!("step", step = self.step.id(), tick = %state.tick_id);
        let next = self
            .dispatch(&mut state)
            .instrument(span)
            .await
            .map_err(|e| graph_flow::GraphError::TaskExecutionFailed(e.to_string()))?;
        context.set("state", &state)?;
        Ok(match next {
            Next::To(step) => TaskResult::new(None, NextAction::GoTo(step.id().to_owned())),
            Next::End => TaskResult::new(None, NextAction::End),
        })
    }
}

impl<C, L, D, E> StepTask<C, L, D, E>
where
    C: Chain,
    L: Llm + 'static,
    D: DecisionModel + 'static,
    E: Embedder + 'static,
{
    /// Runs the step.
    async fn dispatch(&self, state: &mut TickState) -> Result<Next, GraphError> {
        let env = &self.env;
        match self.step {
            Step::Observe => env.observe(state).await,
            Step::Triage => env.triage(state).await,
            Step::Investigate => env.investigate(state).await,
            Step::Judge => env.judge(state).await,
            Step::SecondLook => env.second_look(state).await,
            Step::Gate => env.gate(state).await,
            Step::Pull => env.pull(state).await,
            Step::Plan => env.plan(state).await,
            Step::Prove => env.prove(state).await,
            Step::Guard => env.guard(state).await,
            Step::Execute => env.execute(state).await,
            Step::Learn => env.learn(state).await,
        }
    }
}

/// Runs tick sessions of the step graph, and RFQ sessions of the RFQ graph.
pub struct Engine<C, L, D, E> {
    pub(crate) env: Arc<Env<C, L, D, E>>,
    pub(crate) storage: Arc<PostgresSessionStorage>,
    runner: FlowRunner,
    /// Runs the `rfq` graph over the same session storage.
    pub(crate) rfq_runner: FlowRunner,
    /// One turn lock for each RFQ, so replies to the same RFQ run one after the other.
    pub(crate) rfq_gates: Mutex<HashMap<Uuid, Arc<tokio::sync::Mutex<()>>>>,
    /// Serializes RFQ intake: the open-RFQ and daily-cap checks and the insert run as one step,
    /// so parallel requests from one seller cannot all pass the checks.
    pub(crate) rfq_intake: tokio::sync::Mutex<()>,
}

impl<C, L, D, E> std::fmt::Debug for Engine<C, L, D, E> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Engine").finish_non_exhaustive()
    }
}

impl<C, L, D, E> Engine<C, L, D, E>
where
    C: Chain,
    L: Llm + 'static,
    D: DecisionModel + 'static,
    E: Embedder + 'static,
{
    /// Builds the graph and connects the session storage at `database_url`.
    ///
    /// graph-flow creates its `sessions` table on first use.
    ///
    /// # Errors
    /// Returns [`GraphError::Flow`] when the database is unreachable or the graph is invalid.
    pub async fn new(env: Env<C, L, D, E>, database_url: &str) -> Result<Self, GraphError> {
        let env = Arc::new(env);
        let storage = Arc::new(PostgresSessionStorage::connect(database_url).await?);
        let mut builder = GraphBuilder::new("tick").set_start_task(Step::Observe.id());
        for step in Step::ALL {
            builder = builder.add_task(Arc::new(StepTask {
                env: env.clone(),
                step,
            }));
        }
        let graph = Arc::new(builder.build()?);
        let runner = FlowRunner::new(graph, storage.clone());
        let rfq_graph = Arc::new(crate::rfq_engine::build_graph(&env)?);
        let rfq_runner = FlowRunner::new(rfq_graph, storage.clone());
        Ok(Self {
            env,
            storage,
            runner,
            rfq_runner,
            rfq_gates: Mutex::new(HashMap::new()),
            rfq_intake: tokio::sync::Mutex::new(()),
        })
    }

    /// The environment (store, chain, config).
    #[must_use]
    pub fn env(&self) -> &Env<C, L, D, E> {
        &self.env
    }

    /// Starts a tick session and runs it to its end.
    ///
    /// # Errors
    /// Returns the error of the step that failed. The tick is then marked `failed`; the next
    /// tick starts fresh.
    pub async fn run_tick(&self) -> Result<TickReport, GraphError> {
        let tick_id = self.env.store.start_tick(TickKind::Tick).await?;
        let context = Context::new();
        context.set("state", TickState::new(tick_id))?;
        let mut session = Session::new_from_task(tick_id.to_string(), Step::Observe.id());
        session.context = context;
        self.storage.save(session).await?;
        self.drive(tick_id).await
    }

    /// Runs a stored session from the step it stopped at.
    ///
    /// # Errors
    /// Returns [`GraphError::Flow`] for an unknown session and the error of a failing step.
    pub async fn resume_tick(&self, tick_id: Uuid) -> Result<TickReport, GraphError> {
        self.drive(tick_id).await
    }

    /// Sends `heartbeat` to the vault.
    ///
    /// # Errors
    /// Returns [`GraphError::Tool`] when the transaction fails.
    pub async fn heartbeat(&self) -> Result<TxRef, GraphError> {
        self.env.heartbeat().await
    }

    /// Runs one step at a time until the graph ends.
    async fn drive(&self, tick_id: Uuid) -> Result<TickReport, GraphError> {
        let id = tick_id.to_string();
        loop {
            // Every payment of a step (also the decision model and the embedder) books this tick.
            let scope = CallContext {
                kind: PaymentKind::Data,
                model: "tick".to_owned(),
                tick_id: Some(tick_id),
            };
            match paid(scope, self.runner.run(&id)).await {
                Ok(result) => match result.status {
                    ExecutionStatus::Completed | ExecutionStatus::WaitingForInput => break,
                    ExecutionStatus::Paused { .. } => {}
                },
                Err(error) => return self.fail(tick_id, error.into()).await,
            }
        }
        let row = self.env.store.tick(tick_id).await?;
        Ok(TickReport {
            tick_id,
            outcome: row.outcome,
        })
    }

    /// Marks the tick failed and returns `error`.
    async fn fail(&self, tick_id: Uuid, error: GraphError) -> Result<TickReport, GraphError> {
        tracing::error!(%error, tick = %tick_id, "tick failed");
        // Payments made before the failure are still owed to the `payments` table and the ledger.
        self.env.flush_payments().await;
        if let Err(e) = self.env.store.end_tick(tick_id, TickOutcome::Failed).await {
            tracing::error!(error = %e, "could not mark the tick failed");
        }
        Err(error)
    }
}
