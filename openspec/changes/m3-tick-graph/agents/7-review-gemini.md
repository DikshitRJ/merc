# PR #26 Review (m3-tick-graph / task #7)

Verdict: **Changes requested** (0 blockers, 5 majors).

Spec scenarios in `openspec/changes/m3-tick-graph/specs/tick-graph/spec.md` are proved by tests in `merc-graph/tests/tick.rs`, `merc-tools`, and `merc/tests/cli.rs`. Docs, ADR 0028, and module `AGENTS.md` files are updated with zero em/en dashes. Locked tools stay isolated to `merc-graph/src/execute.rs` and rejected in `scopes.json`. Commits follow Conventional Commits.

## Major findings

1. **`agent/crates/merc-graph/src/guard.rs:60-66,84`: Guardian threshold check disagrees with `MercVault.setBands`**
   - What is wrong: `guard.rs` computes `biggest = max(band.amount)` across bands without converting sell token amount to HBAR value or summing buy and sell sizes. `contracts/src/MercVault.sol:128-132` checks `buy.amount + mulDivUp(sell.amount, rate, PRICE_SCALE) > guardianAbove`.
   - Concrete failure case: With `guardianAbove = 50_000 HBAR` and `rate = 1.30`, a plan with `buy = 30_000 HBAR` and `sell = 30_000 HBARX` (or a single `45_000 HBARX` sell band, `58_500 HBAR` value) passes `guard.rs` with `needs_guardian = false`, then `MercVault.setBands` reverts with `SizeAboveLimit`.
   - Severity: major

2. **`agent/crates/merc-graph/src/plan.rs:226-246` and `agent/crates/merc-graph/src/guard.rs:39-76`: `loss_bound` is not tied to the buy band size or plan pool**
   - What is wrong: `Prove` checks `LeanKind::Exit` using `value`, `slippage_bps`, and `fees` from whatever `exit_loss_bound` receipt `plan.loss_bound` cites, and `Guard` compares `plan.loss_bound.value` against `daily_loss_bps * nav`. Neither verifies that `cited.input["pool"] == plan.pool` or that `exit_loss_bound` covers the buy band's position size.
   - Concrete failure case: An LLM plan places a `100_000 HBAR` buy band while calling `exit_loss_bound(pool, amount = "1")` and citing that receipt in `loss_bound`. Both `LeanKind::Exit` and `Guard`'s daily loss check pass on a 1-tinybar position.
   - Severity: major

3. **`agent/crates/merc-graph/src/plan.rs:163-225`, `guard.rs:39-93`, `execute.rs:187-192`: `plan.token` and `plan.pool` are not checked against `card` / `focus`**
   - What is wrong: `new_card` (`plan.rs:113-139`) binds `card.token` and `card.r_min` to `focus`, and `Prove` validates bands against `card.r_min` and `focus.rate`, while `Execute` targets `plan.token`. Neither `Prove` nor `Guard` checks `plan.token == card.token` or `plan.pool == target.pool`.
   - Concrete failure case: A plan sets `token: "xSAUCE"` when `card` and `focus` are `HBARX` (`rate = 1.30`). `Prove` checks `b + m <= 1.30`, and `Execute` commits the HBARX card then sends `setBands` for `xSAUCE`.
   - Severity: major

4. **`agent/crates/merc-graph/src/observe.rs:58-68`: `insert_observation` runs before `watchdog()`**
   - What is wrong: Each target's observation is written to Postgres (`observe.rs:62`) before `self.watchdog().await?` runs (`observe.rs:67`).
   - Concrete failure case: When a token key or code hash changes and `watchdog()` fails on a transient RPC error, the tick aborts after persisting the new keys/hashes. The next tick's `latest_observation` sees no diff, `changed` is `false`, and `watchdog()` is never called.
   - Severity: major

5. **`agent/crates/merc-graph/src/think.rs:163-173`: Gate rounds `margin_bps` down and clamps non-positive profit to `1` bps**
   - What is wrong: `margin_bps` uses `checked_div` (rounding down, in Merc's favour instead of `div_up`, violating `docs/TOOLS.md §1`) and `.unwrap_or(0)`, while line 172 clamps `gap.saturating_sub(deducted).max(1)` instead of failing Gate when net edge is `<= 0`.
   - Concrete failure case: When a key/code change or small gap (`gap <= fee_bps + margin_bps`) reaches Gate with zero or negative profit, `profit_bps` becomes `1`, `min_confidence(1, 500)` returns `0.9981`, and a `p_used = 0.999` Judge passes Gate instead of pulling the buy side.
   - Severity: major
