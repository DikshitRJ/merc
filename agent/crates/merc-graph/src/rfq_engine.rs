//! The RFQ desk of the engine: starts RFQ sessions, passes seller replies to them and reads
//! their state (docs/INTERFACES.md §1, ARCHITECTURE.md §4.2).
//!
//! An RFQ session is a graph-flow session of the `rfq` graph, stored in Postgres like a tick.
//! Negotiate waits for the seller with `WaitForInput`; `reply_rfq` stores the seller's message
//! in the session and runs it on. Seller text is data: it is kept in the transcript and never
//! read as an instruction. Intake (validation and rate limits) runs before the session starts.
//!
//! Imports: `graph-flow`, `merc-store`, [`crate::env`], [`crate::rfq`].
//! Exports: methods of [`Engine`]: `start_rfq`, `reply_rfq`, `get_rfq`, `desk_status`, and the
//! [`Desk`] implementation.
//! Functions: `build_graph`, `RfqTask`.

use std::collections::HashMap;
use std::fmt::Write as _;
use std::sync::{Arc, Mutex, PoisonError};

use async_trait::async_trait;
use chrono::{Duration, Utc};
use graph_flow::{
    Context, ExecutionStatus, Graph, GraphBuilder, NextAction, Session, SessionStorage, Task,
    TaskResult,
};
use merc_domain::{EvmAddress, Price, RfqReply, RfqStatus, SignedQuote, TickKind, Token};
use merc_models::{DecisionModel, Embedder, Llm};
use merc_store::{NewRfq, QuoteRow, RfqRow};
use serde_json::{Value, json};
use tracing::Instrument;
use uuid::Uuid;

use crate::engine::Engine;
use crate::env::{Chain, Env};
use crate::error::GraphError;
use crate::rfq::{
    Desk, DeskStatus, MAX_MESSAGE_CHARS, RfqError, RfqNext, RfqRequest, RfqState, RfqStep,
    SellerMessage,
};
use crate::state::TickState;

/// One graph-flow task. It runs one [`RfqStep`].
struct RfqTask<C, L, D, E> {
    env: Arc<Env<C, L, D, E>>,
    step: RfqStep,
}

#[async_trait]
impl<C, L, D, E> Task for RfqTask<C, L, D, E>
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
        let mut state: RfqState = context
            .get("state")
            .ok_or_else(|| graph_flow::GraphError::ContextError("no RFQ state".to_owned()))?;
        let span = tracing::info_span!("rfq_step", step = self.step.id(), rfq = %state.rfq_id);
        let next = self
            .env
            .rfq_dispatch(self.step, &mut state)
            .instrument(span)
            .await
            .map_err(|e| graph_flow::GraphError::TaskExecutionFailed(e.to_string()))?;
        context.set("state", &state)?;
        Ok(match next {
            RfqNext::To(step) => TaskResult::new(None, NextAction::GoTo(step.id().to_owned())),
            RfqNext::Wait => TaskResult::new(None, NextAction::WaitForInput),
            RfqNext::End => TaskResult::new(None, NextAction::End),
        })
    }
}

/// Builds the `rfq` graph over `env`.
pub(crate) fn build_graph<C, L, D, E>(env: &Arc<Env<C, L, D, E>>) -> Result<Graph, GraphError>
where
    C: Chain,
    L: Llm + 'static,
    D: DecisionModel + 'static,
    E: Embedder + 'static,
{
    let mut builder = GraphBuilder::new("rfq").set_start_task(RfqStep::Observe.id());
    for step in RfqStep::ALL {
        builder = builder.add_task(Arc::new(RfqTask {
            env: env.clone(),
            step,
        }));
    }
    Ok(builder.build()?)
}

/// Above this many gates, the ones that nobody holds are dropped.
const GATE_PRUNE_ABOVE: usize = 256;

/// The turn lock of one RFQ in `gates`, created on first use.
///
/// A gate that only the map holds (strong count 1) has no turn running or waiting, so it can
/// go without harm. This keeps the map small, whatever ids callers send.
fn gate_in(
    gates: &Mutex<HashMap<Uuid, Arc<tokio::sync::Mutex<()>>>>,
    rfq_id: Uuid,
) -> Arc<tokio::sync::Mutex<()>> {
    let mut gates = gates.lock().unwrap_or_else(PoisonError::into_inner);
    if gates.len() >= GATE_PRUNE_ABOVE {
        gates.retain(|_, gate| Arc::strong_count(gate) > 1);
    }
    gates.entry(rfq_id).or_default().clone()
}

/// Lowercase hex of `bytes` with a `0x` prefix.
fn hex(bytes: &[u8]) -> String {
    bytes.iter().fold(String::from("0x"), |mut s, b| {
        let _ = write!(s, "{b:02x}");
        s
    })
}

/// The last message of Merc in a transcript: its price and its text.
fn last_merc_message(transcript: &Value) -> (Option<Price>, String) {
    let last = transcript
        .as_array()
        .and_then(|all| all.iter().rev().find(|m| m["from"] == "merc"));
    let price = last
        .and_then(|m| m["price"].as_str())
        .and_then(|s| s.parse::<u128>().ok())
        .map(Price::new);
    let text = last
        .and_then(|m| m["text"].as_str())
        .unwrap_or_default()
        .to_owned();
    (price, text)
}

/// Checks a message the seller sent: not too long.
fn checked_message(message: Option<String>) -> Result<Option<String>, RfqError> {
    match message {
        Some(text) if text.chars().count() > MAX_MESSAGE_CHARS => {
            Err(RfqError::BadRequest("the message is too long"))
        }
        other => Ok(other),
    }
}

impl<C, L, D, E> Engine<C, L, D, E>
where
    C: Chain,
    L: Llm + 'static,
    D: DecisionModel + 'static,
    E: Embedder + 'static,
{
    /// Starts an RFQ and returns Merc's first reply: an offer, or a decline.
    ///
    /// Intake checks the token, the amount, the price, the message length, that the seller has
    /// no open RFQ and that the seller is under the daily size cap. Then the session runs up to
    /// the first offer.
    ///
    /// # Errors
    /// Returns [`GraphError::Rfq`] for a refused request and the error of a failing step.
    pub async fn start_rfq(&self, request: RfqRequest) -> Result<RfqReply, GraphError> {
        let config = &self.env.config;
        if config.target(request.token).is_none() {
            return Err(RfqError::UnknownToken(request.token).into());
        }
        if request.amount.get() == 0 {
            return Err(RfqError::BadRequest("the amount must be above zero").into());
        }
        if request.ask_price.is_some_and(|p| p.get() == 0) {
            return Err(RfqError::BadRequest("the price must be above zero").into());
        }
        let message = checked_message(request.message)?;
        let seller = request.seller.as_str().to_lowercase();
        let now = Utc::now();
        let session_ttl = i64::try_from(config.rfq.session_ttl_secs).unwrap_or(i64::MAX);
        let ago = |d: Duration| now.checked_sub_signed(d).ok_or(GraphError::State("time"));
        let store = &self.env.store;
        // One intake at a time: the checks and the insert must not interleave with another
        // request from the same seller.
        let intake = self.rfq_intake.lock().await;
        if let Some(open) = store
            .open_rfq_of(&seller, ago(Duration::seconds(session_ttl))?)
            .await?
        {
            return Err(RfqError::SellerBusy(open).into());
        }
        let used = store
            .rfq_size_since(&seller, request.token, ago(Duration::hours(24))?)
            .await?;
        let total = used.get().checked_add(request.amount.get());
        if total.is_none_or(|t| t > config.rfq.daily_cap.get()) {
            return Err(RfqError::DailyCap.into());
        }

        let tick_id = store.start_tick(TickKind::Rfq).await?;
        let inserted = store
            .insert_rfq(&NewRfq {
                tick_id: Some(tick_id),
                counterparty: seller,
                token: request.token,
                amount: request.amount,
            })
            .await;
        drop(intake);
        let rfq_id = match inserted {
            Ok(id) => id,
            Err(e) => return Err(self.end_failed(tick_id, e.into()).await),
        };
        let pending = SellerMessage {
            price: request.ask_price,
            text: message,
        };
        if let Err(e) = store
            .append_rfq_message(rfq_id, &seller_entry(&pending))
            .await
        {
            return self.abandon_rfq(rfq_id, tick_id, e.into()).await;
        }
        let state = RfqState {
            tick: TickState::new(tick_id),
            rfq_id,
            seller: request.seller,
            token: request.token,
            amount: request.amount,
            bound: None,
            pool_avg: None,
            offer: None,
            rounds: 0,
            pending: Some(pending),
            agreed: None,
            proof_hash: None,
            reason: None,
        };
        if let Err(e) = self.save_rfq_session(tick_id, &state).await {
            return self.abandon_rfq(rfq_id, tick_id, e).await;
        }
        self.drive_rfq(rfq_id, tick_id).await?;
        self.get_rfq(rfq_id).await
    }

    /// Passes the seller's next message to a running RFQ and returns Merc's reply.
    ///
    /// # Errors
    /// Returns [`GraphError::Rfq`] when the RFQ is unknown or closed, or the message is bad.
    pub async fn reply_rfq(
        &self,
        rfq_id: Uuid,
        price: Option<Price>,
        message: Option<String>,
    ) -> Result<RfqReply, GraphError> {
        if price.is_some_and(|p| p.get() == 0) {
            return Err(RfqError::BadRequest("the price must be above zero").into());
        }
        let message = checked_message(message)?;
        // An unknown id must not allocate a gate: the desk is open to anyone.
        self.rfq_row(rfq_id).await?;
        let gate = self.rfq_gate(rfq_id);
        let _turn = gate.lock().await;
        let row = self.rfq_row(rfq_id).await?;
        if row.status != RfqStatus::Offer {
            return Err(RfqError::Closed(row.status).into());
        }
        // A session past its TTL takes no more replies: its card, bound and pool route are
        // stale, and intake no longer counts it as the seller's open RFQ.
        let ttl = i64::try_from(self.env.config.rfq.session_ttl_secs).unwrap_or(i64::MAX);
        let age = Utc::now().signed_duration_since(row.created_at);
        if age > Duration::seconds(ttl) {
            self.env
                .store
                .set_rfq_status(rfq_id, RfqStatus::Expired)
                .await?;
            self.rfq_gates
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .remove(&rfq_id);
            return Err(RfqError::Closed(RfqStatus::Expired).into());
        }
        let tick_id = row.tick_id.ok_or(RfqError::NotFound)?;
        let session = self
            .storage
            .get(&tick_id.to_string())
            .await?
            .ok_or(RfqError::NotFound)?;
        let mut state: RfqState = session
            .context
            .get("state")
            .ok_or(GraphError::State("RFQ state"))?;
        if session.current_task_id != RfqStep::Negotiate.id() {
            return Err(RfqError::BadRequest("the RFQ is not waiting for a reply").into());
        }
        let pending = SellerMessage {
            price,
            text: message,
        };
        self.env
            .store
            .append_rfq_message(rfq_id, &seller_entry(&pending))
            .await?;
        state.pending = Some(pending);
        session.context.set("state", &state)?;
        self.storage.save(session).await?;
        self.drive_rfq(rfq_id, tick_id).await?;
        let reply = self.get_rfq(rfq_id).await?;
        if reply.status != RfqStatus::Offer {
            // The RFQ takes no more replies: drop its gate.
            self.rfq_gates
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .remove(&rfq_id);
        }
        Ok(reply)
    }

    /// The latest reply of an RFQ, with the signed quote when there is one. A quote past its
    /// expiry reads as `expired`.
    ///
    /// # Errors
    /// Returns [`RfqError::NotFound`] for an unknown id.
    pub async fn get_rfq(&self, rfq_id: Uuid) -> Result<RfqReply, GraphError> {
        let row = self.rfq_row(rfq_id).await?;
        let store = &self.env.store;
        let mut status = row.status;
        let mut quote = None;
        if status == RfqStatus::Quote
            && let Some(q) = store.quote_for_rfq(rfq_id).await?
        {
            if Utc::now() >= q.expiry {
                store.set_rfq_status(rfq_id, RfqStatus::Expired).await?;
                status = RfqStatus::Expired;
            } else {
                quote = Some(self.signed_quote(&row, &q)?);
            }
        }
        let (offer_price, mut message) = last_merc_message(&row.transcript);
        if status == RfqStatus::Expired {
            "The quote expired.".clone_into(&mut message);
        }
        Ok(RfqReply {
            rfq_id,
            status,
            offer_price,
            message,
            quote,
        })
    }

    /// Stores the first session of an RFQ, at the Observe step.
    async fn save_rfq_session(&self, tick_id: Uuid, state: &RfqState) -> Result<(), GraphError> {
        let context = Context::new();
        context.set("state", state)?;
        let mut session = Session::new_from_task(tick_id.to_string(), RfqStep::Observe.id());
        session.context = context;
        self.storage.save(session).await?;
        Ok(())
    }

    /// Closes an RFQ whose session never started, so the seller is not blocked by it.
    async fn abandon_rfq(
        &self,
        rfq_id: Uuid,
        tick_id: Uuid,
        error: GraphError,
    ) -> Result<RfqReply, GraphError> {
        let _ = self
            .env
            .store
            .set_rfq_status(rfq_id, RfqStatus::Declined)
            .await;
        Err(self.end_failed(tick_id, error).await)
    }

    /// Marks the tick row failed and gives back `error`. A failure to mark it is ignored.
    async fn end_failed(&self, tick_id: Uuid, error: GraphError) -> GraphError {
        let _ = self
            .env
            .store
            .end_tick(tick_id, merc_domain::TickOutcome::Failed)
            .await;
        error
    }

    /// Mode, tokens, rates and NAV, for `get_status`.
    ///
    /// # Errors
    /// Returns [`GraphError::Chain`] when a vault read fails.
    pub async fn desk_status(&self) -> Result<DeskStatus, GraphError> {
        let chain = &self.env.chain;
        let mut tokens = Vec::new();
        let mut rates = Vec::new();
        for target in &self.env.config.targets {
            tokens.push(target.token);
            rates.push((target.token, chain.rate_of(&target.evm).await?));
        }
        // Without a budget tracker (fake models) the desk is in its normal mode.
        let mode = self
            .env
            .budget
            .as_ref()
            .map_or("normal", |b| b.state().mode.as_str());
        Ok(DeskStatus {
            mode: mode.to_owned(),
            tokens,
            rates,
            nav: chain.nav().await?,
        })
    }

    /// The turn lock of one RFQ, so two replies to the same RFQ run one after the other.
    fn rfq_gate(&self, rfq_id: Uuid) -> Arc<tokio::sync::Mutex<()>> {
        gate_in(&self.rfq_gates, rfq_id)
    }

    /// Reads an RFQ row; an unknown id is [`RfqError::NotFound`].
    async fn rfq_row(&self, rfq_id: Uuid) -> Result<RfqRow, GraphError> {
        match self.env.store.rfq(rfq_id).await {
            Err(merc_store::StoreError::NotFound(_)) => Err(RfqError::NotFound.into()),
            other => Ok(other?),
        }
    }

    /// The signed quote of an RFQ as the seller needs it.
    fn signed_quote(&self, row: &RfqRow, quote: &QuoteRow) -> Result<SignedQuote, GraphError> {
        let config = &self.env.config;
        let token: &Token = &row.token;
        let target = config
            .target(*token)
            .ok_or_else(|| GraphError::Config(format!("no target for {token:?}")))?;
        let expiry = u64::try_from(quote.expiry.timestamp())
            .map_err(|_| GraphError::State("quote expiry"))?;
        Ok(SignedQuote {
            seller: EvmAddress::parse(&row.counterparty)?,
            token: target.evm.clone(),
            amount: row.amount,
            price: quote.price,
            bound: quote.bound,
            nonce: quote.nonce,
            expiry,
            proof_hash: quote.proof_hash,
            signature: hex(&quote.signature),
            vault: config.vault_address.clone(),
            chain_id: config.chain_id,
        })
    }

    /// Runs an RFQ session until it waits for the seller or ends.
    async fn drive_rfq(&self, rfq_id: Uuid, tick_id: Uuid) -> Result<(), GraphError> {
        let id = tick_id.to_string();
        loop {
            match self.rfq_runner.run(&id).await {
                Ok(result) => match result.status {
                    ExecutionStatus::Completed | ExecutionStatus::WaitingForInput => return Ok(()),
                    ExecutionStatus::Paused { .. } => {}
                },
                Err(error) => return self.fail_rfq(rfq_id, tick_id, error.into()).await,
            }
        }
    }

    /// Marks the session failed and the RFQ declined, then returns `error`.
    async fn fail_rfq(
        &self,
        rfq_id: Uuid,
        tick_id: Uuid,
        error: GraphError,
    ) -> Result<(), GraphError> {
        tracing::error!(%error, rfq = %rfq_id, "RFQ session failed");
        // Payments made before the failure are still owed to the `payments` table and the ledger.
        self.env.flush_payments().await;
        let store = &self.env.store;
        if let Err(e) = store
            .end_tick(tick_id, merc_domain::TickOutcome::Failed)
            .await
        {
            tracing::error!(error = %e, "could not mark the RFQ session failed");
        }
        let note = json!({"from": "merc", "status": RfqStatus::Declined, "price": Value::Null,
                          "text": "I cannot quote this trade now."});
        if store.append_rfq_message(rfq_id, &note).await.is_ok() {
            let _ = store.set_rfq_status(rfq_id, RfqStatus::Declined).await;
        }
        Err(error)
    }
}

/// The transcript entry of a seller message. The text is data: it is stored as a JSON string.
fn seller_entry(message: &SellerMessage) -> Value {
    json!({
        "from": "seller",
        "price": message.price.map(|p| p.get().to_string()),
        "text": message.text,
    })
}

impl<C, L, D, E> Desk for Engine<C, L, D, E>
where
    C: Chain,
    L: Llm + 'static,
    D: DecisionModel + 'static,
    E: Embedder + 'static,
{
    async fn request_quote(&self, request: RfqRequest) -> Result<RfqReply, GraphError> {
        self.start_rfq(request).await
    }

    async fn reply_quote(
        &self,
        rfq_id: Uuid,
        price: Option<Price>,
        message: Option<String>,
    ) -> Result<RfqReply, GraphError> {
        self.reply_rfq(rfq_id, price, message).await
    }

    async fn get_quote(&self, rfq_id: Uuid) -> Result<RfqReply, GraphError> {
        self.get_rfq(rfq_id).await
    }

    async fn status(&self) -> Result<DeskStatus, GraphError> {
        self.desk_status().await
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Many unknown or finished RFQs leave no pile of gates, and a gate in use stays.
    #[test]
    fn gates_stay_bounded_and_keep_the_ones_in_use() {
        let gates = Mutex::new(HashMap::new());
        let held_id = Uuid::now_v7();
        let held = gate_in(&gates, held_id);
        for _ in 0..2_000 {
            drop(gate_in(&gates, Uuid::now_v7()));
        }
        let len = gates.lock().unwrap().len();
        assert!(len <= GATE_PRUNE_ABOVE + 1, "{len} gates kept");
        assert!(Arc::ptr_eq(&held, &gate_in(&gates, held_id)));
    }
}
