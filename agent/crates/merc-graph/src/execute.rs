//! Step 8, Execute, and every other call that needs a locked tool.
//!
//! This is the only file that builds `LockedTools` (a test checks it). Commit before execute:
//! Execute posts the card, plan and proof hash to HCS and waits for consensus, then sends
//! `setBands` (or schedules it for the guardian) with the `Commitment`. Actions are recorded
//! under (session, step, call), so a resumed session never sends twice. The Pull step, the
//! watchdog call and the heartbeat are safety calls and do not wait for HCS.
//!
//! The RFQ Execute (`rfq_execute`) lives here too, because it signs the quote. Tick and RFQ
//! Execute both hold the inventory lock.
//!
//! Imports: `merc-tools` (`LockedTools`), `merc-chain` (`BandArgs`, `QuoteArgs`),
//! `merc-store`, [`crate::env`].
//! Functions: methods of [`Env`]: `execute`, `rfq_execute`, `pull`, `heartbeat`,
//! `watchdog`, `publish_best_effort`.

use chrono::Utc;
use merc_chain::{BandArgs, QuoteArgs, TxRef};
use merc_domain::{
    ActionCall, ActionStatus, Card, ExecutedAction, Hash32, HcsEnvelope, HcsMessage, HcsTopic,
    Plan, Price, RfqStatus, Side, TickOutcome,
};
use merc_models::{DecisionModel, Embedder, Llm};
use merc_store::NewQuote;
use merc_tools::ToolError;
use merc_tools::locked::{Commitment, LockedTools};
use serde_json::{Value, json};
use uuid::Uuid;

use crate::env::{Chain, Env};
use crate::error::GraphError;
use crate::rfq::{RfqNext, RfqState, RfqStep, fmt_price};
use crate::state::TickState;
use crate::step::{Next, Step};

impl<C, L, D, E> Env<C, L, D, E>
where
    C: Chain,
    L: Llm + 'static,
    D: DecisionModel + 'static,
    E: Embedder + 'static,
{
    /// The locked tools over this environment's chain.
    fn locked(&self) -> LockedTools<&C, &C, &C> {
        LockedTools::new(
            &self.chain,
            &self.chain,
            &self.chain,
            self.config.vault_address.clone(),
            self.config.chain_id,
        )
    }

    /// The topic id of a stream.
    fn topic(&self, stream: HcsTopic) -> &str {
        let t = &self.config.topics;
        match stream {
            HcsTopic::Decisions => &t.decisions,
            HcsTopic::Judgments => &t.judgments,
            HcsTopic::Ledger => &t.ledger,
            HcsTopic::Playbook => &t.playbook,
            HcsTopic::Ops => &t.ops,
        }
    }

    /// Posts a message, waits for consensus and stores it.
    async fn publish(
        &self,
        stream: HcsTopic,
        schema: &str,
        body: Value,
        proof_hash: Option<Hash32>,
    ) -> Result<Commitment, GraphError> {
        let envelope = HcsEnvelope {
            schema: schema.to_owned(),
            ts: Utc::now(),
            body,
        };
        let commitment = self
            .locked()
            .post_hcs(self.topic(stream), &envelope, proof_hash)
            .await?;
        self.store
            .insert_hcs_message(&HcsMessage {
                stream,
                topic: commitment.topic().to_owned(),
                seq: commitment.seq(),
                consensus_at: commitment.consensus_at(),
                body: envelope,
            })
            .await?;
        Ok(commitment)
    }

    /// Posts a record that no transaction depends on. A failure is logged, not raised.
    pub(crate) async fn publish_best_effort(&self, stream: HcsTopic, schema: &str, body: Value) {
        if let Err(error) = self.publish(stream, schema, body, None).await {
            tracing::warn!(%error, schema, "hcs record not posted");
        }
    }

    /// The commitment of a card: the stored message when the card was posted before,
    /// else a new post.
    async fn commit(
        &self,
        card: &Card,
        plan: &Plan,
        proof_hash: Hash32,
    ) -> Result<Commitment, GraphError> {
        let stored = self.store.card(card.id).await?;
        if let Some(seq) = stored.hcs_seq {
            let topic = &self.config.topics.decisions;
            let messages = self.store.hcs_messages(HcsTopic::Decisions, 200).await?;
            if let Some(message) = messages.iter().find(|m| m.seq == seq && &m.topic == topic) {
                return Ok(self
                    .locked()
                    .commitment_from_record(message, Some(proof_hash)));
            }
        }
        let body = json!({"card": card, "plan": plan, "proof_hash": proof_hash.to_string()});
        let commitment = self
            .publish(HcsTopic::Decisions, "merc.card.v1", body, Some(proof_hash))
            .await?;
        self.store
            .set_card_hcs_seq(card.id, commitment.seq())
            .await?;
        Ok(commitment)
    }

    /// Records an action before it is sent. Returns its id, or `None` when the same
    /// (session, step, call) is already confirmed.
    async fn begin_action(
        &self,
        state: &TickState,
        step: Step,
        call: ActionCall,
    ) -> Result<Option<Uuid>, GraphError> {
        if let Some(found) = self
            .store
            .action_for(state.tick_id, step.id(), call)
            .await?
        {
            return Ok((found.status != ActionStatus::Confirmed).then_some(found.id));
        }
        let action = ExecutedAction {
            id: Uuid::now_v7(),
            tick_id: state.tick_id,
            plan_id: state.plan_id,
            step: step.id().to_owned(),
            call,
            tx_id: None,
            status: ActionStatus::Pending,
        };
        self.store.record_action(&action).await?;
        Ok(Some(action.id))
    }

    /// Marks an action confirmed or failed from the result of its call.
    async fn finish_action(
        &self,
        id: Uuid,
        result: Result<TxRef, ToolError>,
    ) -> Result<(), GraphError> {
        match result {
            Ok(tx) => {
                self.store
                    .update_action(id, ActionStatus::Confirmed, Some(&tx.tx_id))
                    .await?;
                Ok(())
            }
            Err(error) => {
                self.store
                    .update_action(id, ActionStatus::Failed, None)
                    .await?;
                Err(error.into())
            }
        }
    }

    /// Step 8: commit to HCS, then `setBands` or a scheduled `setBands` for the guardian.
    ///
    /// It holds the inventory lock from the limit re-check to the end, so it never overlaps
    /// with the Execute step of an RFQ session.
    pub(crate) async fn execute(&self, state: &mut TickState) -> Result<Next, GraphError> {
        let lock = self.store.lock_inventory().await?;
        let result = self.execute_locked(state).await;
        lock.release().await?;
        result
    }

    /// The body of [`Env::execute`], run under the inventory lock.
    async fn execute_locked(&self, state: &mut TickState) -> Result<Next, GraphError> {
        let plan = state.plan.clone().ok_or(GraphError::State("plan"))?;
        let card = state.card.clone().ok_or(GraphError::State("card"))?;
        let proof = state
            .prove
            .proof_hash
            .ok_or(GraphError::State("proof hash"))?;
        let prior = self.store.actions_for_tick(state.tick_id).await?;
        let mut needs_guardian = state
            .guard
            .as_ref()
            .ok_or(GraphError::State("guard result"))?
            .needs_guardian;
        // Another session may have used the inventory since Guard. Check again, unless a
        // resumed session already sent something.
        let sent = prior.iter().any(|a| a.step == Step::Execute.id());
        // A resumed session keeps the path its first try chose: scheduling for the guardian
        // must not turn into a direct setBands.
        needs_guardian |= prior
            .iter()
            .any(|a| a.step == Step::Execute.id() && a.call == ActionCall::ScheduleGuardian);
        if !sent {
            let (reason, big) = self.plan_limits(state, &plan).await?;
            if let Some(reason) = reason {
                tracing::warn!(%reason, "execute rejected the plan under the lock");
                if let Some(guard) = state.guard.as_mut() {
                    guard.limits_ok = false;
                    guard.reason = Some(reason);
                }
                state.outcome = TickOutcome::Rejected;
                return Ok(Next::To(Step::Learn));
            }
            needs_guardian |= big;
            // The pool price moves between Plan and Execute. The edges are proved and posted, so
            // a band that now crosses the price stops the tick; the next tick plans again.
            if let Some(reason) = self.band_side_problem(&plan).await? {
                tracing::warn!(%reason, "execute stopped: a band crosses the pool price");
                if let Some(guard) = state.guard.as_mut() {
                    guard.limits_ok = false;
                    guard.reason = Some(reason);
                }
                state.outcome = TickOutcome::Rejected;
                return Ok(Next::To(Step::Learn));
            }
        }
        let token = self
            .config
            .target(plan.token)
            .ok_or_else(|| GraphError::Config(format!("no target for {:?}", plan.token)))?
            .evm
            .clone();
        let band = |side| {
            plan.band(side).map_or(BandArgs::EMPTY, |b| BandArgs {
                lower: b.lower.value,
                upper: b.upper.value,
                amount: b.amount.value,
            })
        };

        let commitment = self.commit(&card, &plan, proof).await?;
        let locked = self.locked();
        let call = if needs_guardian {
            ActionCall::ScheduleGuardian
        } else {
            ActionCall::SetBands
        };
        if let Some(id) = self.begin_action(state, Step::Execute, call).await? {
            let sent = if needs_guardian {
                locked
                    .schedule_set_bands(&commitment, &token, band(Side::Buy), band(Side::Sell))
                    .await
            } else {
                locked
                    .set_bands(&commitment, &token, band(Side::Buy), band(Side::Sell))
                    .await
            };
            self.finish_action(id, sent).await?;
        }
        state.outcome = if needs_guardian {
            TickOutcome::AwaitingGuardian
        } else {
            TickOutcome::Executed
        };
        Ok(Next::To(Step::Learn))
    }

    /// RFQ Execute: under the inventory lock, commit the card and the quote to HCS, then sign
    /// the quote. The commitment comes first, so the signature exists only after the decision is
    /// public (commit before execute).
    pub(crate) async fn rfq_execute(&self, state: &mut RfqState) -> Result<RfqNext, GraphError> {
        let lock = self.store.lock_inventory().await?;
        let result = self.rfq_sign(state).await;
        lock.release().await?;
        result
    }

    /// The body of [`Env::rfq_execute`], run under the inventory lock.
    async fn rfq_sign(&self, state: &mut RfqState) -> Result<RfqNext, GraphError> {
        if let Some(reason) = self.rfq_limits(state).await? {
            self.rfq_decline(state, TickOutcome::Rejected, &reason)
                .await?;
            return Ok(RfqNext::To(RfqStep::Learn));
        }
        let card = state.tick.card.clone().ok_or(GraphError::State("card"))?;
        let proof = state.proof_hash.ok_or(GraphError::State("proof hash"))?;
        let price = state.agreed.ok_or(GraphError::State("agreed price"))?;
        let bound = state.bound.ok_or(GraphError::State("bound"))?;
        if self.store.quote_for_rfq(state.rfq_id).await?.is_some() {
            // A resumed session that already signed: nothing more to send.
            state.tick.outcome = TickOutcome::Executed;
            return Ok(RfqNext::To(RfqStep::Learn));
        }
        if self.store.card(card.id).await?.hcs_seq.is_some() {
            // The card is on HCS but no quote was stored. The 60 s quote would be stale, and
            // a second signature would not match the posted record.
            self.rfq_decline(
                state,
                TickOutcome::NoTrade,
                "the session resumed after the commit",
            )
            .await?;
            return Ok(RfqNext::To(RfqStep::Learn));
        }
        self.rfq_issue(state, &card, proof, price, bound).await
    }

    /// Commits the quote to HCS, signs it and stores it. Run under the inventory lock.
    #[allow(clippy::too_many_lines)] // one straight line: terms, commit, sign, store
    async fn rfq_issue(
        &self,
        state: &mut RfqState,
        card: &Card,
        proof: Hash32,
        price: Price,
        bound: Price,
    ) -> Result<RfqNext, GraphError> {
        let token = self
            .config
            .target(state.token)
            .ok_or_else(|| GraphError::Config(format!("no target for {:?}", state.token)))?
            .evm
            .clone();
        let now = Utc::now();
        let ttl = i64::try_from(self.config.rfq.quote_ttl_secs).unwrap_or(i64::MAX);
        let expires = now
            .checked_add_signed(chrono::Duration::seconds(ttl))
            .ok_or(GraphError::State("quote expiry"))?;
        let floor = u64::try_from(now.timestamp_millis()).unwrap_or(0);
        let nonce = self.store.next_quote_nonce(floor).await?;
        let args = QuoteArgs {
            seller: state.seller.clone(),
            token,
            amount: state.amount,
            price,
            bound,
            nonce,
            expiry: u64::try_from(expires.timestamp()).map_err(|_| GraphError::State("expiry"))?,
            proof_hash: proof,
        };
        let body = json!({
            "card": card,
            "quote": {
                "rfq_id": state.rfq_id,
                "seller": args.seller,
                "token": args.token,
                "amount": args.amount.get().to_string(),
                "price": args.price.get().to_string(),
                "bound": args.bound.get().to_string(),
                "nonce": args.nonce.to_string(),
                "expiry": args.expiry.to_string(),
            },
            "proof_hash": proof.to_string(),
        });
        let commitment = self
            .publish(HcsTopic::Decisions, "merc.quote.v1", body, Some(proof))
            .await?;
        self.store
            .set_card_hcs_seq(card.id, commitment.seq())
            .await?;

        let Some(action) = self
            .begin_action(&state.tick, Step::Execute, ActionCall::SignQuote)
            .await?
        else {
            return Ok(RfqNext::To(RfqStep::Learn));
        };
        let signature = match self.locked().sign_quote(&commitment, &args).await {
            Ok(signature) => signature,
            Err(error) => {
                self.store
                    .update_action(action, ActionStatus::Failed, None)
                    .await?;
                return Err(error.into());
            }
        };
        self.store
            .update_action(action, ActionStatus::Confirmed, None)
            .await?;
        self.store
            .insert_quote(&NewQuote {
                rfq_id: state.rfq_id,
                price,
                bound,
                nonce,
                expiry: expires,
                signature,
                proof_hash: proof,
            })
            .await?;
        let text = format!(
            "Agreed at {}. The quote is valid for {} seconds. Call fillQuote before it expires.",
            fmt_price(price),
            self.config.rfq.quote_ttl_secs
        );
        self.rfq_say(state, RfqStatus::Quote, Some(price), &text)
            .await?;
        state.tick.outcome = TickOutcome::Executed;
        Ok(RfqNext::To(RfqStep::Learn))
    }

    /// Pulls the buy side of the focus token. A safety call: it does not wait for HCS.
    pub(crate) async fn pull(&self, state: &mut TickState) -> Result<Next, GraphError> {
        let focus = state.focus().ok_or(GraphError::State("snapshot"))?;
        let token = focus.token;
        let evm = self
            .config
            .target(token)
            .ok_or_else(|| GraphError::Config(format!("no target for {token:?}")))?
            .evm
            .clone();
        if let Some(id) = self
            .begin_action(state, Step::Pull, ActionCall::PullBuySide)
            .await?
        {
            let sent = self.locked().pull_buy_side(&evm).await;
            self.finish_action(id, sent).await?;
        }
        let judgment = state.judgment.as_ref();
        let record = json!({
            "tick_id": state.tick_id,
            "token": token,
            "label": judgment.map(|j| j.label),
            "p_used_ppm": judgment.map(|j| j.p_used.get()),
            "p_star_ppm": state.gate.map(|g| g.p_star_ppm),
        });
        self.publish_best_effort(HcsTopic::Decisions, "merc.pull.v1", record)
            .await;
        state.outcome = TickOutcome::Pulled;
        Ok(Next::To(Step::Learn))
    }

    /// Asks the vault to check its invariants (`watchdog`). A safety call.
    ///
    /// # Errors
    /// Returns [`GraphError::Tool`] when the transaction fails.
    pub(crate) async fn watchdog(&self) -> Result<(), GraphError> {
        self.locked().watchdog().await?;
        Ok(())
    }

    /// Sends `heartbeat`, which pushes the dead man's switch forward. A safety call.
    ///
    /// # Errors
    /// Returns [`GraphError::Tool`] when the transaction fails.
    pub async fn heartbeat(&self) -> Result<TxRef, GraphError> {
        Ok(self.locked().heartbeat().await?)
    }

    /// Records a posted judgment on the judgments topic. Best effort.
    pub(crate) async fn post_judgment(&self, body: Value) {
        self.publish_best_effort(HcsTopic::Judgments, "merc.judgment.v1", body)
            .await;
    }

    /// Records a failed tick on the ops topic. Best effort.
    pub(crate) async fn post_failure(&self, state: &TickState, reason: &str) {
        let body = json!({"tick_id": state.tick_id, "reason": reason,
                          "attempts": state.prove.attempts});
        self.publish_best_effort(HcsTopic::Ops, "merc.fail.v1", body)
            .await;
    }
}
