//! Budget modes and paid-call bookkeeping for the tick graph (docs/MODELS.md section 8).
//!
//! Every step that calls a model reads the budget mode first. In Survival and Wind-down the
//! tick makes no model call and goes to Learn. The heartbeat job does not use models, so it keeps running.
//! After each tick, Learn stores the x402 payments of the tick and posts them to the HCS ledger
//! topic in batches.
//!
//! Imports: `merc-models` ([`BudgetTracker`], [`PaymentLog`], `ledger_batches`), `merc-store`.
//! Functions: [`Env::with_budget`], [`Env::refresh_wind_down`], [`Env::models_allowed`],
//! [`Env::stop_for_budget`], [`Env::flush_payments`].

use std::sync::Arc;

use merc_domain::HcsTopic;
use merc_models::{BudgetTracker, DecisionModel, Embedder, Llm, PaymentLog, ledger_batches};

use crate::env::{Chain, Env};
use crate::state::TickState;
use crate::step::{Next, Step};

/// Payments in one HCS ledger message.
const LEDGER_BATCH: usize = 20;

impl<C, L, D, E> Env<C, L, D, E>
where
    C: Chain,
    L: Llm + 'static,
    D: DecisionModel + 'static,
    E: Embedder + 'static,
{
    /// Adds the budget tracker and the payment log that the paying model clients share.
    #[must_use]
    pub fn with_budget(mut self, budget: Arc<BudgetTracker>, payments: Arc<PaymentLog>) -> Self {
        self.budget = Some(budget);
        self.payments = Some(payments);
        self
    }

    /// Sets Wind-down from the vault: on when NAV is below the vault's `windDownFloor`.
    ///
    /// Observe calls it on every tick, so the shared tracker is right for the model clients and
    /// for the RFQ desk. A failed read keeps the last answer and is logged.
    pub(crate) async fn refresh_wind_down(&self) {
        let Some(budget) = &self.budget else {
            return;
        };
        match (self.chain.nav().await, self.chain.limits().await) {
            (Ok(nav), Ok(limits)) => budget.apply_nav(nav.get(), limits.wind_down_floor.get()),
            (Err(error), _) => tracing::warn!(%error, "wind-down check: NAV read failed"),
            (_, Err(error)) => tracing::warn!(%error, "wind-down check: limits read failed"),
        }
    }

    /// True when the budget mode allows model calls. Without a tracker (fakes) it is true.
    pub(crate) fn models_allowed(&self) -> bool {
        self.budget
            .as_ref()
            .is_none_or(|b| b.state().mode.models_allowed())
    }

    /// Ends the tick with no trade when the budget no longer allows model calls.
    ///
    /// Every step that calls a model asks first. A tick can enter Survival after Triage, or a
    /// resumed session can start in it, so Triage alone is not enough. Returns the next step
    /// (Learn) to take, or `None` when the step may go on.
    pub(crate) fn stop_for_budget(&self, state: &TickState) -> Option<Next> {
        if self.models_allowed() {
            return None;
        }
        tracing::warn!(tick = %state.tick_id, "budget: no more model calls, ending the tick");
        Some(Next::To(Step::Learn))
    }

    /// Stores the payments made since the last flush and posts them to the ledger topic.
    /// A failure is logged and never fails the tick.
    pub(crate) async fn flush_payments(&self) {
        let Some(log) = &self.payments else {
            return;
        };
        let rows = log.drain();
        if rows.is_empty() {
            return;
        }
        for row in &rows {
            if let Err(error) = self.store.insert_payment(row).await {
                tracing::error!(%error, payment = %row.id, "payment not stored");
            }
        }
        for batch in ledger_batches(&rows, LEDGER_BATCH) {
            self.publish_best_effort(HcsTopic::Ledger, "merc.payments.v1", batch)
                .await;
        }
    }
}
