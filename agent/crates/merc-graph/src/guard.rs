//! Step 7, Guard, and step 9, Learn.
//!
//! Guard re-runs every receipt (`verify_plan`), checks the plan against the limits and decides
//! whether the guardian must approve. The limits are the stricter of the off-chain settings and
//! the vault's. Learn writes the outcome. The AI budget check and the Brier and markout
//! learning arrive with the models and the fills (M4, M5).
//!
//! Imports: `merc-tools` (`verify_plan`), `merc-chain` (`VaultReader`), [`crate::env`].
//! Functions: [`Env::guard`], [`Env::learn`].

use merc_domain::{Plan, Side, TickOutcome};
use merc_models::{DecisionModel, Embedder, Llm};
use merc_tools::verify_plan;

use crate::env::{Chain, Env};
use crate::error::GraphError;
use crate::state::{GuardResult, TickState};
use crate::step::{Next, Step};

/// Prices carry 8 decimals.
const PRICE_SCALE: u128 = 100_000_000;

/// `value * bps / 10_000`, or a state error on overflow.
fn share(value: u128, bps: u16) -> Result<u128, GraphError> {
    value
        .checked_mul(u128::from(bps))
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
    /// Step 7: receipts, limits, guardian threshold. It holds the inventory lock, so a tick and
    /// an RFQ session never check against the same inventory at the same time.
    pub(crate) async fn guard(&self, state: &mut TickState) -> Result<Next, GraphError> {
        let lock = self.store.lock_inventory().await?;
        let result = self.guard_checks(state).await;
        lock.release().await?;
        result
    }

    /// The checks of [`Env::guard`], run under the inventory lock.
    async fn guard_checks(&self, state: &mut TickState) -> Result<Next, GraphError> {
        let plan = state.plan.clone().ok_or(GraphError::State("plan"))?;
        let receipts = self.session(state).await?.receipts();
        if let Err(error) = verify_plan(&plan, &receipts, &state.snapshot) {
            tracing::warn!(%error, "guard rejected the plan");
            state.guard = Some(GuardResult {
                receipts_ok: false,
                limits_ok: false,
                needs_guardian: false,
                reason: Some(error.to_string()),
            });
            state.outcome = TickOutcome::Rejected;
            return Ok(Next::To(Step::Learn));
        }

        let (reason, size_needs_guardian) = self.plan_limits(state, &plan).await?;
        let limits_ok = reason.is_none();
        state.guard = Some(GuardResult {
            receipts_ok: true,
            limits_ok,
            needs_guardian: limits_ok && size_needs_guardian,
            reason,
        });
        if limits_ok {
            Ok(Next::To(Step::Execute))
        } else {
            state.outcome = TickOutcome::Rejected;
            Ok(Next::To(Step::Learn))
        }
    }

    /// Checks the plan against the limits (the stricter of ours and the vault's). Returns the
    /// reason it fails, if any, and whether the plan is big enough to need the guardian.
    ///
    /// Execute runs it again under the lock, because the vault may have changed since Guard.
    pub(crate) async fn plan_limits(
        &self,
        state: &TickState,
        plan: &Plan,
    ) -> Result<(Option<String>, bool), GraphError> {
        let vault = self.chain.limits().await?;
        let nav = self.chain.nav().await?.get();
        let ours = self.config.limits;
        let inventory = share(
            nav,
            ours.inventory_nav_bps.min(vault.inventory_nav_bps.get()),
        )?;
        let loss = share(nav, ours.daily_loss_bps.min(vault.daily_loss_bps.get()))?;
        let buy = plan.band(Side::Buy).map_or(0, |b| b.amount.value.get());
        // The vault compares buy amount plus the sell amount at the rate, rounded up.
        let rate = state
            .focus()
            .ok_or(GraphError::State("snapshot"))?
            .rate
            .get();
        let sell_value = plan.band(Side::Sell).map_or(Ok(0), |b| {
            b.amount
                .value
                .get()
                .checked_mul(rate)
                .map(|v| v.div_ceil(PRICE_SCALE))
                .ok_or(GraphError::State("limit overflow"))
        })?;
        let size = buy
            .checked_add(sell_value)
            .ok_or(GraphError::State("limit overflow"))?;
        let guardian_above = ours.guardian_above.get().min(vault.guardian_above.get());

        let reason = if buy > inventory {
            Some(format!(
                "buy band {buy} is above the inventory limit {inventory}"
            ))
        } else if plan.loss_bound.value.get() > loss {
            Some(format!(
                "loss bound {} is above the loss limit {loss}",
                plan.loss_bound.value.get()
            ))
        } else {
            None
        };

        Ok((reason, size > guardian_above))
    }

    /// Step 9: stores how the tick ended.
    pub(crate) async fn learn(&self, state: &mut TickState) -> Result<Next, GraphError> {
        if state.outcome == TickOutcome::Open {
            state.outcome = TickOutcome::NoTrade;
        }
        self.store.end_tick(state.tick_id, state.outcome).await?;
        tracing::info!(tick = %state.tick_id, outcome = state.outcome.as_str(), "tick ended");
        self.flush_payments().await;
        Ok(Next::End)
    }
}
