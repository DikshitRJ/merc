//! The steps of the RFQ graph (docs/ARCHITECTURE.md §4.2).
//!
//! Observe, Investigate and Judge reuse the tick steps. Gate, Bound, Negotiate, Prove and
//! Guard are RFQ code: every number comes from a tool receipt or from `next_move`, and the
//! seller's text is only stored. Execute is in `execute.rs`, because it signs the quote.
//!
//! Imports: `merc-tools` (`rfq_bound`, `simulate_swap`, `min_confidence`, `lean_check`),
//! `merc-store`, [`crate::env`], [`crate::rfq`].
//! Functions: methods of [`Env`]: `rfq_dispatch`, `rfq_say`, `rfq_decline`, `rfq_limits`;
//! `quote_value`.

use std::collections::BTreeMap;

use merc_domain::{Hash32, Label, Price, RfqStatus, TickOutcome};
use merc_models::{DecisionModel, Embedder, Llm};
use merc_tools::num::Nat;
use merc_tools::prove::{LeanKind, LeanRequest, LeanResponse, LeanStatus};
use serde_json::{Value, json};

use crate::env::{Chain, Env, code_scope};
use crate::error::GraphError;
use crate::plan::field;
use crate::rfq::{Move, RfqNext, RfqState, RfqStep, fmt_price, next_move, opening_offer};
use crate::state::GateResult;
use crate::step::{Next, Step};

/// Prices carry 8 decimals.
const PRICE_SCALE: u128 = 100_000_000;

/// The value of `amount` tokens at `rate` (8 decimals), rounded up.
///
/// `MercVault.fillQuote` checks the size the same way, so a quote that passes here cannot
/// revert on `SizeAboveLimit`. Rounding is always against Merc (docs/TOOLS.md §1).
pub(crate) fn quote_value(amount: u128, rate: u128) -> Result<u128, GraphError> {
    amount
        .checked_mul(rate)
        .map(|v| v.div_ceil(PRICE_SCALE))
        .ok_or(GraphError::State("value overflow"))
}

/// `nav * bps / 10_000`, or a state error on overflow.
fn share(nav: u128, bps: u16) -> Result<u128, GraphError> {
    nav.checked_mul(u128::from(bps))
        .and_then(|v| v.checked_div(10_000))
        .ok_or(GraphError::State("limit overflow"))
}

impl<C, L, D, E> Env<C, L, D, E>
where
    C: Chain,
    L: Llm + 'static,
    D: DecisionModel + 'static,
    E: Embedder + 'static,
{
    /// Runs one step of the RFQ graph.
    pub(crate) async fn rfq_dispatch(
        &self,
        step: RfqStep,
        state: &mut RfqState,
    ) -> Result<RfqNext, GraphError> {
        match step {
            RfqStep::Observe => self.rfq_observe(state).await,
            RfqStep::Investigate => {
                if !self.models_allowed() {
                    return self.rfq_no_budget(state).await;
                }
                self.investigate(&mut state.tick).await?;
                Ok(RfqNext::To(RfqStep::Judge))
            }
            RfqStep::Judge => self.rfq_judge(state).await,
            RfqStep::Gate => self.rfq_gate(state).await,
            RfqStep::Bound => self.rfq_bound_step(state).await,
            RfqStep::Negotiate => self.rfq_negotiate(state).await,
            RfqStep::Prove => self.rfq_prove(state).await,
            RfqStep::Guard => self.rfq_guard(state).await,
            RfqStep::Execute => self.rfq_execute(state).await,
            RfqStep::Learn => self.rfq_learn(state).await,
        }
    }

    /// Declines the RFQ because the AI budget allows no model call (Survival or Wind-down).
    /// The seller gets the same polite decline as for any other reason, not an error.
    async fn rfq_no_budget(&self, state: &mut RfqState) -> Result<RfqNext, GraphError> {
        self.rfq_decline(
            state,
            TickOutcome::NoTrade,
            "the AI budget allows no model call now",
        )
        .await?;
        Ok(RfqNext::To(RfqStep::Learn))
    }

    /// Adds a message of Merc to the transcript and sets the status of the RFQ.
    pub(crate) async fn rfq_say(
        &self,
        state: &RfqState,
        status: RfqStatus,
        price: Option<Price>,
        text: &str,
    ) -> Result<(), GraphError> {
        let message = json!({
            "from": "merc",
            "status": status,
            "price": price.map(|p| p.get().to_string()),
            "text": text,
        });
        self.store
            .append_rfq_message(state.rfq_id, &message)
            .await?;
        self.store.set_rfq_status(state.rfq_id, status).await?;
        Ok(())
    }

    /// Ends the RFQ without a quote. The seller gets a short, polite text; the reason stays in
    /// the transcript and the log.
    pub(crate) async fn rfq_decline(
        &self,
        state: &mut RfqState,
        outcome: TickOutcome,
        reason: &str,
    ) -> Result<(), GraphError> {
        tracing::info!(rfq = %state.rfq_id, reason, "RFQ declined");
        state.reason = Some(reason.to_owned());
        state.tick.outcome = outcome;
        let message = json!({
            "from": "merc",
            "status": RfqStatus::Declined,
            "price": Value::Null,
            "reason": reason,
            "text": "I cannot quote this trade now.",
        });
        self.store
            .append_rfq_message(state.rfq_id, &message)
            .await?;
        self.store
            .set_rfq_status(state.rfq_id, RfqStatus::Declined)
            .await?;
        Ok(())
    }

    /// Reads the rate and the pool of the token.
    async fn rfq_observe(&self, state: &mut RfqState) -> Result<RfqNext, GraphError> {
        let target = self
            .config
            .target(state.token)
            .ok_or_else(|| GraphError::Config(format!("no target for {:?}", state.token)))?;
        let observation = self.read_target(state.tick.tick_id, target).await?;
        self.store.insert_observation(&observation).await?;
        state.tick.snapshot = vec![observation];
        state.tick.focus = 0;
        Ok(RfqNext::To(RfqStep::Investigate))
    }

    /// Judge, with the same second look rule as a tick. An exploit label ends the RFQ.
    async fn rfq_judge(&self, state: &mut RfqState) -> Result<RfqNext, GraphError> {
        loop {
            // The budget can run out between Investigate, Judge and the second look.
            if !self.models_allowed() {
                return self.rfq_no_budget(state).await;
            }
            match self.judge(&mut state.tick).await? {
                Next::To(Step::Learn) => return self.rfq_no_budget(state).await,
                Next::To(Step::SecondLook) => {
                    self.second_look(&mut state.tick).await?;
                }
                Next::To(Step::Pull) => {
                    let label = state.tick.judgment.as_ref().map(|j| j.label);
                    debug_assert_eq!(label, Some(Label::ExploitPattern));
                    self.rfq_decline(
                        state,
                        TickOutcome::NoTrade,
                        "the seller looks like an exploit",
                    )
                    .await?;
                    return Ok(RfqNext::To(RfqStep::Learn));
                }
                _ => return Ok(RfqNext::To(RfqStep::Gate)),
            }
        }
    }

    /// `min_confidence` at the worst price Merc may pay. The profit is the margin in bps of
    /// the rate, rounded down.
    async fn rfq_gate(&self, state: &mut RfqState) -> Result<RfqNext, GraphError> {
        let rate = state
            .tick
            .focus()
            .ok_or(GraphError::State("snapshot"))?
            .rate
            .get();
        let p_used = state
            .tick
            .judgment
            .as_ref()
            .ok_or(GraphError::State("judgment"))?
            .p_used;
        let profit = self
            .config
            .margin
            .get()
            .checked_mul(10_000)
            .and_then(|v| v.checked_div(rate))
            .ok_or(GraphError::State("margin"))?;
        let profit_bps = u16::try_from(profit).unwrap_or(u16::MAX);
        if profit_bps == 0 {
            state.tick.gate = Some(GateResult {
                p_star_ppm: 1_000_000,
                pass: false,
            });
            self.rfq_decline(state, TickOutcome::NoTrade, "no edge at the bound")
                .await?;
            return Ok(RfqNext::To(RfqStep::Learn));
        }
        let session = self.session(&state.tick).await?;
        let receipt = self
            .toolbox()
            .call(
                &session,
                &code_scope("rfq_gate", &["min_confidence"]),
                "min_confidence",
                json!({"profit_bps": profit_bps, "loss_bps": self.config.gate_loss_bps}),
            )
            .await?;
        let p_star_ppm = u32::try_from(field(&receipt.output, "p_star_ppm")?)
            .map_err(|_| GraphError::State("p_star_ppm"))?;
        let pass = p_used.get() >= p_star_ppm;
        state.tick.gate = Some(GateResult { p_star_ppm, pass });
        if !pass {
            self.rfq_decline(
                state,
                TickOutcome::NoTrade,
                "confidence is below break-even",
            )
            .await?;
            return Ok(RfqNext::To(RfqStep::Learn));
        }
        Ok(RfqNext::To(RfqStep::Bound))
    }

    /// `rfq_bound`, the seller's pool route and a Lean check at the bound.
    async fn rfq_bound_step(&self, state: &mut RfqState) -> Result<RfqNext, GraphError> {
        let focus = state.tick.focus().ok_or(GraphError::State("snapshot"))?;
        let rate = focus.rate.get();
        let pool = focus.pool.address.clone();
        let session = self.session(&state.tick).await?;
        let tools = self.toolbox();
        let scope = self.scope("negotiate")?;
        let bound = tools
            .call(
                &session,
                scope,
                "rfq_bound",
                json!({"r_min": rate.to_string(), "margin": self.config.margin.get().to_string()}),
            )
            .await?;
        let bound = Price::new(field(&bound.output, "bound")?);
        let route = tools
            .call(
                &session,
                scope,
                "simulate_swap",
                json!({"pool": pool, "side": "sell", "amount_in": state.amount.get().to_string()}),
            )
            .await?;
        state.bound = Some(bound);
        state.pool_avg = Some(Price::new(field(&route.output, "avg_price")?));

        let mut card = self.new_card(&state.tick)?;
        card.rfq_id = Some(state.rfq_id);
        self.store.insert_card(&card).await?;
        state.tick.card = Some(card);

        if let Err(reason) = self.rfq_check(state, bound).await? {
            self.rfq_decline(state, TickOutcome::NoTrade, &reason)
                .await?;
            return Ok(RfqNext::To(RfqStep::Learn));
        }
        Ok(RfqNext::To(RfqStep::Negotiate))
    }

    /// Asks lean-checker to prove Theorem 1 for a quote at `price`. Returns the proof hash, or
    /// the reason the check failed.
    async fn rfq_check(
        &self,
        state: &RfqState,
        price: Price,
    ) -> Result<Result<Hash32, String>, GraphError> {
        let card = state.tick.card.as_ref().ok_or(GraphError::State("card"))?;
        let bound = state.bound.ok_or(GraphError::State("bound"))?;
        let q = state.amount.get();
        let cost = price
            .get()
            .checked_mul(q)
            .ok_or(GraphError::State("cost overflow"))?;
        let nat = |v: u128| Nat(v);
        let params = BTreeMap::from([
            ("q".to_owned(), nat(q)),
            ("cost".to_owned(), nat(cost)),
            ("rmin".to_owned(), nat(card.r_min.get())),
            ("price".to_owned(), nat(price.get())),
            ("bound".to_owned(), nat(bound.get())),
            ("m".to_owned(), nat(self.config.margin.get())),
        ]);
        let request = LeanRequest {
            kind: LeanKind::Rfq,
            card_id: card.id,
            params,
            proof: None,
        };
        let session = self.session(&state.tick).await?;
        let receipt = self
            .toolbox()
            .call(
                &session,
                self.scope("negotiate")?,
                "lean_check",
                serde_json::to_value(&request)?,
            )
            .await?;
        let answer: LeanResponse = serde_json::from_value(receipt.output)?;
        if answer.status == LeanStatus::Pass {
            return Ok(Ok(answer
                .proof_hash
                .ok_or(GraphError::State("proof hash"))?));
        }
        Ok(Err(answer.failed.map_or_else(
            || format!("{:?}", answer.status),
            |f| format!("{}: {}", f.theorem, f.detail),
        )))
    }

    /// Offers and counter-offers. The first run makes the opening offer; each later run reads
    /// the seller's message. Waits for the seller after every offer.
    async fn rfq_negotiate(&self, state: &mut RfqState) -> Result<RfqNext, GraphError> {
        let bound = state.bound.ok_or(GraphError::State("bound"))?;
        let pool_avg = state.pool_avg.ok_or(GraphError::State("pool route"))?;
        let first = state.offer.is_none();
        let offer = *state
            .offer
            .get_or_insert_with(|| opening_offer(pool_avg, bound));
        let ask = state.pending.take().and_then(|m| m.price);
        let text = |price: Price| {
            format!(
                "Your pool route averages {}. I can pay {}.",
                fmt_price(pool_avg),
                fmt_price(price)
            )
        };
        if first && ask.is_none() {
            self.rfq_say(state, RfqStatus::Offer, Some(offer), &text(offer))
                .await?;
            return Ok(RfqNext::Wait);
        }
        let (mv, rounds) = next_move(offer, bound, state.rounds, self.config.rfq.max_rounds, ask);
        state.rounds = rounds;
        match mv {
            Move::Offer(price) => {
                state.offer = Some(price);
                self.rfq_say(state, RfqStatus::Offer, Some(price), &text(price))
                    .await?;
                Ok(RfqNext::Wait)
            }
            Move::Agree(price) => {
                state.agreed = Some(price);
                Ok(RfqNext::To(RfqStep::Prove))
            }
            Move::Decline => {
                self.rfq_decline(state, TickOutcome::NoTrade, "no deal inside the bound")
                    .await?;
                Ok(RfqNext::To(RfqStep::Learn))
            }
        }
    }

    /// Theorem 1 at the agreed price.
    async fn rfq_prove(&self, state: &mut RfqState) -> Result<RfqNext, GraphError> {
        let price = state.agreed.ok_or(GraphError::State("agreed price"))?;
        match self.rfq_check(state, price).await? {
            Ok(hash) => {
                state.proof_hash = Some(hash);
                Ok(RfqNext::To(RfqStep::Guard))
            }
            Err(reason) => {
                self.rfq_decline(state, TickOutcome::NoTrade, &reason)
                    .await?;
                Ok(RfqNext::To(RfqStep::Learn))
            }
        }
    }

    /// The vault's quote checks and the limits, under the inventory lock.
    async fn rfq_guard(&self, state: &mut RfqState) -> Result<RfqNext, GraphError> {
        let lock = self.store.lock_inventory().await?;
        let reason = self.rfq_limits(state).await;
        lock.release().await?;
        if let Some(reason) = reason? {
            self.rfq_decline(state, TickOutcome::Rejected, &reason)
                .await?;
            return Ok(RfqNext::To(RfqStep::Learn));
        }
        Ok(RfqNext::To(RfqStep::Execute))
    }

    /// Why the agreed quote may not be signed now, or `None`. It repeats the checks of
    /// `fillQuote` (`price <= bound`, `bound + minMargin <= rate`) against the live rate, and
    /// the inventory and guardian limits. Call it while you hold the inventory lock.
    pub(crate) async fn rfq_limits(&self, state: &RfqState) -> Result<Option<String>, GraphError> {
        let price = state.agreed.ok_or(GraphError::State("agreed price"))?;
        let bound = state.bound.ok_or(GraphError::State("bound"))?;
        let target = self
            .config
            .target(state.token)
            .ok_or_else(|| GraphError::Config(format!("no target for {:?}", state.token)))?;
        let rate = self.chain.rate_of(&target.evm).await?.get();
        let vault = self.chain.limits().await?;
        let margin = self.config.margin.get();
        if price > bound {
            return Ok(Some("the price is above the bound".to_owned()));
        }
        let covered = bound.get().checked_add(margin).is_some_and(|b| b <= rate);
        if !covered {
            return Ok(Some(
                "the bound plus the margin is above the rate".to_owned(),
            ));
        }
        if margin < vault.min_margin.get() {
            return Ok(Some("the margin is below the vault minimum".to_owned()));
        }
        // The vault sizes the quote at the live rate, rounded up (MercVault.fillQuote).
        let value = quote_value(state.amount.get(), rate)?;
        let nav = self.chain.nav().await?.get();
        let ours = self.config.limits;
        let inventory = share(
            nav,
            ours.inventory_nav_bps.min(vault.inventory_nav_bps.get()),
        )?;
        if value > inventory {
            return Ok(Some(format!(
                "the quote value {value} is above the inventory limit {inventory}"
            )));
        }
        let guardian_above = ours.guardian_above.get().min(vault.guardian_above.get());
        if value > guardian_above {
            return Ok(Some(format!(
                "the quote value {value} needs the guardian and a quote cannot wait"
            )));
        }
        Ok(None)
    }

    /// Ends the session row with the outcome.
    async fn rfq_learn(&self, state: &mut RfqState) -> Result<RfqNext, GraphError> {
        if state.tick.outcome == TickOutcome::Open {
            state.tick.outcome = TickOutcome::NoTrade;
        }
        self.store
            .end_tick(state.tick.tick_id, state.tick.outcome)
            .await?;
        tracing::info!(
            rfq = %state.rfq_id,
            outcome = state.tick.outcome.as_str(),
            "RFQ ended"
        );
        self.flush_payments().await;
        Ok(RfqNext::End)
    }
}

#[cfg(test)]
mod tests {
    use super::quote_value;

    /// The size check uses the rate and rounds up, like the vault.
    #[test]
    fn quote_value_rounds_up_at_the_rate() {
        // The review case: 28,400 tokens at rate 1.30 are above the limit that price 1.28 fits.
        assert_eq!(
            quote_value(2_840_000_000_000, 130_000_000).ok(),
            Some(3_692_000_000_000)
        );
        assert_eq!(quote_value(1, 130_000_000).ok(), Some(2));
        assert_eq!(quote_value(0, 130_000_000).ok(), Some(0));
        assert!(quote_value(u128::MAX, 2).is_err());
    }
}
