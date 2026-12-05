//! Step 1, Observe: read rates, pools, swaps, keys and code hashes. Plain code, no model.
//!
//! One observation per target is stored. A changed token key or contract code hash since the
//! last observation calls `watchdog`, so the vault pulls the buy side before anything thinks.
//! A tick with a small gap and no change ends quietly, without a model call.
//!
//! Imports: `merc-chain` (readers), `merc-domain` (`Observation`, `gap_bps`), [`crate::env`].
//! Functions: [`Env::observe`], `Env::read_target` (shared with the RFQ graph).

use std::collections::BTreeMap;

use chrono::Utc;
use merc_domain::{Observation, TickOutcome, gap_bps};
use merc_models::{DecisionModel, Embedder, Llm};
use uuid::Uuid;

use crate::config::Target;
use crate::env::{Chain, Env};
use crate::error::GraphError;
use crate::state::TickState;
use crate::step::{Next, Step};

impl<C, L, D, E> Env<C, L, D, E>
where
    C: Chain,
    L: Llm + 'static,
    D: DecisionModel + 'static,
    E: Embedder + 'static,
{
    /// Reads the rate, the pool, the swaps, the token keys and the code hashes of one target.
    pub(crate) async fn read_target(
        &self,
        tick_id: Uuid,
        target: &Target,
    ) -> Result<Observation, GraphError> {
        let rate = self.chain.rate_of(&target.evm).await?;
        let pool = self.chain.pool_state(&target.pool).await?;
        let swaps = self
            .chain
            .recent_swaps(&target.pool, self.config.swap_window)
            .await?;
        let keys = self.chain.token_info(&target.token_id).await?.keys;
        let mut code_hashes = BTreeMap::new();
        for contract in &target.contracts {
            let info = self.chain.contract_info(contract).await?;
            code_hashes.insert(contract.clone(), info.bytecode_hash.to_string());
        }
        Ok(Observation {
            id: Uuid::now_v7(),
            tick_id,
            at: Utc::now(),
            token: target.token,
            rate,
            gap_bps: gap_bps(rate, pool.price)?,
            pool,
            swaps,
            keys,
            code_hashes,
        })
    }

    /// Reads every target and decides whether the tick is worth a model call.
    pub(crate) async fn observe(&self, state: &mut TickState) -> Result<Next, GraphError> {
        // Wind-down depends on NAV, so read it before any step asks for the budget mode.
        self.refresh_wind_down().await;
        let mut snapshot = Vec::new();
        let mut changed = false;
        for target in &self.config.targets {
            let observation = self.read_target(state.tick_id, target).await?;
            if let Some(previous) = self.store.latest_observation(target.token).await? {
                changed |= previous.keys != observation.keys
                    || previous.code_hashes != observation.code_hashes;
            }
            snapshot.push(observation);
        }
        // The watchdog runs before the new observations are stored. A failed call then repeats
        // on the next tick, because the stored keys and hashes still differ.
        if changed {
            tracing::warn!("token key or code hash changed: calling watchdog");
            self.watchdog().await?;
        }
        for observation in &snapshot {
            self.store.insert_observation(observation).await?;
        }
        state.focus = snapshot
            .iter()
            .enumerate()
            .max_by_key(|(_, o)| o.gap_bps.unsigned_abs())
            .map_or(0, |(i, _)| i);
        let gap = snapshot
            .get(state.focus)
            .map_or(0, |o| o.gap_bps.unsigned_abs());
        state.snapshot = snapshot;
        if changed || gap >= self.config.triage_gap_bps {
            Ok(Next::To(Step::Triage))
        } else {
            state.outcome = TickOutcome::Quiet;
            Ok(Next::To(Step::Learn))
        }
    }
}
