### [major] Wind-down mode never starts and the profit share of the budget is never used
- Where: agent/crates/merc-models/src/budget.rs:279-301 (setters), agent/crates/merc-graph/src/observe.rs:63 (no caller), agent/crates/merc/src/runner.rs:211-221
- What is wrong: `BudgetTracker::set_wind_down` and `set_net_profit_7d` have no caller outside tests. The runner only calls `new_day` and `record_spend`. NAV against `windDownFloor` never reaches the tracker, so the mode is never WindDown. The daily budget is always the floor.
- Failing case: NAV drops below the vault's `windDownFloor`. docs/MODELS.md section 8 says no model runs in Wind-down. The tracker still says Healthy and every tick keeps paying for LLM and decision calls from a failing vault.

### [minor] A failed budget reset at midnight is never retried
- Where: agent/crates/merc/src/runner.rs:222-235
- What is wrong: `budget_day_loop` sets `day = today` before it calls `sync_budget`. When the call fails (database down for a moment) the error is logged and the next check sees the same day, so the reset never runs again.
- Failing case: the database is down at 00:00 UTC. Yesterday's spend stays in the tracker for the whole new day. The mode is Survival or Frugal until the next restart, and no model runs.

### [minor] A markout can use an observation from long after the horizon and overwrite the right one
- Where: agent/crates/merc-tools/src/learn.rs:85-99, agent/crates/merc-store/src/observations.rs:77-92
- What is wrong: `markout` takes the first observation at or after `fill.at + horizon` with no upper limit, and stores the result for that horizon (`on conflict do update`).
- Failing case: the agent was off for two days after a fill. Asking for the 5 minute markout gives the price two days later. It is stored as `horizon_s = 300` and replaces a correct value. Brier and lessons then learn from a wrong markout.

### [minor] Decision-model and embedding payments are stored without the tick id
- Where: agent/crates/merc-models/src/jev.rs:527-531, agent/crates/merc-models/src/compat.rs (CloudflareEmbedder::embed)
- What is wrong: both clients set `tick_id: None` in the `CallContext`. docs/MODELS.md section 3 says every request is stored with the tick id. Only the LLM client takes it from the context.
- Failing case: `query_history kind=payment` for a tick lists the LLM payments only. The Jev and embedding cost of the tick is missing from the per-tick cost.

Counts: 0 blocker, 1 major, 3 minor

## Orchestrator notes
- Wind-down: fixed (Observe calls `apply_nav` each tick). The 7-day profit share stays unfed: it needs an HBAR/USD price and the agent has no source for one. The floor-only budget errs on the safe side. Documented in docs/MODELS.md section 8.
