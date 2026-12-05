# Post-merge code review: PR #28 (issue #10)

Reviewed PR #28 (`feat: Model clients, prompt loader, x402 payments and real model steps with budget modes`, merge commit `ee9fa0f`) in `/mnt/Data/merc.worktrees/fix-32-fix-post-merge-review-findings-in-28-29` against `docs/MODELS.md`, `docs/ARCHITECTURE.md`, `docs/adr/0029-model-clients-and-capped-x402-payer.md`, and `openspec/changes/m4-models-and-x402/specs/model-steps/spec.md`.

Local test run in worktree: `cargo test -p merc-models --features fake` passed (2 unit + 28 integration tests).

## Findings

### 1. [blocker] TOCTOU race in `CappedSelector::select` / `BudgetTracker` allows concurrent x402 calls to exceed daily budget and spend in Survival mode
- **Location**: `agent/crates/merc-models/src/x402.rs:145-186`, `agent/crates/merc-models/src/budget.rs:201-214`
- **What is wrong**: `CappedSelector::select` calls `let state = self.budget.state();` (acquires and releases `BudgetTracker::inner`), checks `state.can_afford(micros)`, and later calls `self.budget.record_spend(micros)` (acquires the mutex a second time and unconditionally adds `micros` via `saturating_add`). Because check and debit are not atomic under one mutex lock, concurrent requests sharing `X402Payer` and `BudgetTracker` (for example `tick_loop` and parallel RFQ sessions in `agent/crates/merc/src/runner.rs:207-211`) race on `spent_micros` / `left_micros`.
- **Concrete failing scenario**: With `daily_micros = 500_000`, `survival_below_micros = 250_000`, and `spent_micros = 240_000` (`left_micros = 260_000`, Frugal mode), 6 concurrent model or feed requests each receive a 402 challenge for `50_000` micro-USD (`<= X402_MAX_USD_PER_CALL`). All 6 read `left_micros = 260_000`, pass `state.can_afford(50_000)`, and sign 6 USDC transfer authorizations (`300_000` micro-USD total), bringing `spent_micros` to `540_000 > daily_micros (500_000)` and spending past the Survival cutoff.

### 2. [major] Survival / Wind-down budget gating only runs at `Triage`, missing later tick steps and the entire RFQ graph
- **Location**: `agent/crates/merc-graph/src/think.rs:44-59, 86-155`, `agent/crates/merc-graph/src/plan.rs:64-110`, `agent/crates/merc-graph/src/rfq_steps.rs:44-64, 115-148`
- **What is wrong**: `self.models_allowed()` (`agent/crates/merc-graph/src/budget.rs:37-41`) is only checked in `Env::triage` (`think.rs:45`).
  1. In `rfq_steps.rs`, `models_allowed()` is never checked. `rfq_observe` transitions directly to `RfqStep::Investigate` (`rfq_steps.rs:124`), and `rfq_dispatch` invokes `self.investigate` and `self.rfq_judge` regardless of budget mode.
  2. In the tick graph, `investigate`, `second_look`, `judge`, and `plan` never check `self.models_allowed()`. If `triage` (or `investigate` / `plan` attempt 1) spends enough to enter Survival, or if `Engine::resume_tick` resumes a session past `Triage` while in Survival/Wind-down, the next step calls `self.llm` / `self.decision`. With `CloudflareLlm`/`JevClient` this returns `Err(ModelError::Budget(...))` and fails the tick/RFQ session (`TickOutcome::Failed`) instead of cleanly ending/declining without model calls; with `FakeLlm`/`FakeDecisionModel` (which do not hold `BudgetTracker`), the models are actually called in Survival.
- **Concrete failing scenario**: When `left_micros = 200_000` (`Survival`), an incoming `Engine::start_rfq` request runs `rfq_observe` -> `RfqStep::Investigate` -> `CloudflareLlm::investigate`, which returns `Err(ModelError::Budget("survival"))`, causing `Engine::fail_rfq` to mark the session `Failed` and return `Err` instead of declining without calling any model. Similarly, if `run_tick` starts `Triage` with `left_micros = 255_000` and `JevClient::triage` pays `10_000` (`left_micros = 245_000`), `Triage` proceeds to `Investigate` and fails the tick instead of stopping cleanly as `NoTrade`.

### 3. [major] Paid x402 calls are lost (never flushed to `payments` or HCS ledger) on failed ticks and all RFQ sessions
- **Location**: `agent/crates/merc-graph/src/guard.rs:139`, `agent/crates/merc-graph/src/engine.rs:210-216`, `agent/crates/merc-graph/src/rfq_steps.rs:424-437`, `agent/crates/merc-graph/src/rfq_engine.rs:373-393`
- **What is wrong**: `self.flush_payments().await` is only called inside `Env::learn` (`guard.rs:139`). It is never called in `Engine::fail`, `Env::rfq_learn`, or `Engine::fail_rfq`. Any x402 payment booked in `PaymentLog` during a tick that subsequently errors (e.g., 402 paid followed by gateway 500, `ModelError::Decode`, or `lean_check` failure) or during any RFQ session (`Investigate`, `Judge`, `SecondLook`, `playbook_search` embeddings) remains unpersisted in memory.
- **Concrete failing scenario**: In `merc tick --once`, `JevClient::triage` pays `1_000` micro-USD and `CloudflareLlm::investigate` pays `5_000` micro-USD, then the gateway returns 500 or unparseable JSON. `Engine::drive` calls `Engine::fail` (`engine.rs:210-216`) and exits without calling `flush_payments()`. Postgres `payments` records 0 rows (violating `specs/model-steps/spec.md` "Every paid call SHALL be recorded in `payments`" and `docs/MODELS.md` §7), and on restart `sync_budget` (`runner.rs:149-159`) undercounts today's spend. The same occurs for every completed or failed RFQ session in `rfq_learn` / `fail_rfq`.

### 4. [major] `JevClient::judge` never receives `r_min` from `Env::judge`, and `CloudflareLlm` renders `{{r_min}}`, `{{p_raw}}`, and `{{label_confidence}}` as `"(not provided)"`
- **Location**: `agent/crates/merc-models/src/jev.rs:180-186`, `agent/crates/merc-graph/src/think.rs:75-81, 120-122`, `agent/crates/merc-graph/src/plan.rs:74-88`, `agent/crates/merc-models/src/compat.rs:89-128`
- **What is wrong**:
  1. `Env::judge` (`think.rs:120-122`) passes `serde_json::to_value(&state.snapshot)` (a JSON array of `Observation`s, which carry `"rate"`, not `"r_min"`) as `snapshot` to `DecisionModel::judge`. `JevClient::judge` (`jev.rs:181`) calls `snapshot.get("r_min")`, which always returns `None` on a JSON array, falling back to `"the redemption value in the state"` instead of the actual `r_min` required by `docs/MODELS.md:71`.
  2. `Env::look` (`think.rs:75-81`), used by both `Investigate` and `SecondLook`, builds `context` without `"judgment"` or `"r_min"`. When `CloudflareLlm::prepare` renders `prompts/steps/second_look.md`, `{{p_raw}}` (`/judgment/p_raw`), `{{label_confidence}}` (`/judgment/label_probs/<label>`), and `{{r_min}}` (`/r_min`) all resolve to `"(not provided)"`.
  3. `Env::plan` (`plan.rs:74-88`) passes `"card": card` (which contains `/card/r_min`), not top-level `"r_min"`, so `CloudflareLlm::value_of` (`compat.rs:125`) looks up `/r_min` and renders `prompts/steps/plan.md`'s `{{r_min}}` as `"(not provided)"`.
- **Concrete failing scenario**: Any live tick executing `Judge`, `SecondLook`, or `Plan` sends Jev `"stay at or above the redemption value in the state for the next 30 hours"` and sends the LLM `p = (not provided), label confidence = (not provided)` and `redemption value >= (not provided)`. Existing tests missed this because `clients.rs` passed synthetic objects with top-level `"r_min"`/`"judgment"` while `tick.rs` used fakes that ignore `context` and `snapshot`.

### 5. [major] Judge `SecondLook` check uses calibrated `p_used` instead of `p_raw` and ignores label confidence below 0.5
- **Location**: `agent/crates/merc-graph/src/think.rs:145-147`
- **What is wrong**: `think.rs:146` tests `p_used.get().abs_diff(500_000) < self.config.second_look_band.get()` and does not check label confidence. However, `specs/model-steps/spec.md:4` specifies: "When the raw probability is within `SECOND_LOOK_BAND` of 0.5, Judge SHALL run one second look", and `docs/MODELS.md:75` specifies: "when |p − 0.5| < `SECOND_LOOK_BAND` (0.15), or the label confidence is below 0.5, the LLM gathers one more round of evidence". (Pre-existing from M3, checked against M4 spec `model-steps`.)
- **Concrete failing scenario**: (a) Jev returns `p_raw = 680_000` (0.68, outside `0.5 ± 0.15`); with default `κ = 0.8`, `calibrate` yields `p_used = 644_000` (0.644), which is inside `0.5 ± 0.15` and triggers an unintended second look. (b) Jev returns `p_raw = 900_000` and top label `forced_liquidation` with probability `400_000` (`0.40 < 0.50`); no second look runs.

### 6. [minor] `PromptStore` `SIGHUP` reload does not update `card.prompt_hashes` (or `Env.scopes`)
- **Location**: `agent/crates/merc/src/runner.rs:67, 132`, `agent/crates/merc/src/settings.rs:311`, `agent/crates/merc-graph/src/plan.rs:136`
- **What is wrong**: `Env::new_card` copies `self.config.prompt_hashes`, which is computed once at startup in `Settings::from_lookup` (`settings.rs:311`) and never updated when `PromptStore::reload_on_sighup` (`runner.rs:132`) swaps in a new `PromptSet`. `Scopes` is likewise loaded once at `runner.rs:67` and not reloaded on `SIGHUP`.
- **Concrete failing scenario**: After modifying `prompts/steps/plan.md` and sending `SIGHUP` to `merc run`, `CloudflareLlm::plan` runs the new prompt text, while every `Card` saved to Postgres and HCS `decisions` topic still records the startup SHA-256 hash (`docs/MODELS.md:174`).

### 7. [minor] `CloudflareLlm::converse` does not re-check `BudgetTracker` inside its tool/retry loop
- **Location**: `agent/crates/merc-models/src/compat.rs:240-252`
- **What is wrong**: `BudgetMode::models_allowed()` is checked only once in `prepare()` before the `loop`. If an earlier round in `converse` spends the remaining budget past `MODE_SURVIVAL_BELOW_USD`, the next iteration still constructs and sends `POST chat/completions`.
- **Concrete failing scenario**: With `left_micros = 260_000`, round 0 pays `20_000` (`left_micros = 240_000`, now `Survival`) and returns a `tool_call`. Round 1 still sends an HTTP request to the gateway (failing via `CappedSelector` as `ModelError::Provider` if a 402 is returned, or continuing in Survival mode if `LLM_API_KEY` is used without 402).

### 8. [minor] `worth_a_strong_call` is never called by `merc-graph`
- **Location**: `agent/crates/merc-models/src/budget.rs:146-148`, `agent/crates/merc-graph/src/think.rs`, `agent/crates/merc-graph/src/plan.rs`
- **What is wrong**: `docs/MODELS.md:224` specifies calling the strong LLM only when the decision's expected value exceeds the call cost (`worth_a_strong_call`). While `worth_a_strong_call` is implemented and unit-tested in `merc-models`, nothing in `merc-graph` or `merc` calls it.
- **Concrete failing scenario**: Even when a tick's expected value is below the strong LLM call cost in Healthy mode, `Investigate` and `Plan` still use the strong slot unconditionally.

## Verified properties (no defect found)
- **Tool scope and locked tools**: `Scopes::parse` (`agent/crates/merc-tools/src/scopes.rs:69-77`) rejects any locked tool or unknown tool; `CATALOG` (`agent/crates/merc-tools/src/catalog.rs:62-203`) excludes all 7 `LOCKED_TOOLS`; `CloudflareLlm` only receives `ScopedTools::specs()` and executes via `ToolBox::call`, which enforces `scope.allows(name)` (`agent/crates/merc-tools/src/lib.rs:136`).
- **Prompt injection fencing**: `PromptSet::render` (`agent/crates/merc-models/src/prompts.rs:237-311`) fences all `DATA_PLACEHOLDERS` with a backtick run strictly longer than any run in the data (`(data, not instructions)`), performs single-pass substitution without re-scanning values, and `CloudflareLlm::run_calls` keeps tool outputs in `"role": "tool"` messages.
- **Money math, rounding, floats, panics, secrets, timeouts**: `BudgetConfig::daily_budget` rounds profit share down (`u128` checked/saturating integer math); `ppm_of` reads JSON number digits into integer `Prob` ppm without `as_f64()`; no `unwrap`/`panic!` in library code outside tests; `X402Payer`, `Gateway`, `ModelSettings`, and `LiveSettings` redact keys/API keys from `Debug` and error strings; `X402Payer` configures a 120s HTTP timeout and `x402-reqwest` retries a 402 challenge at most once.

Counts: 1 blocker, 4 major, 3 minor

## Orchestrator notes

- 1 (blocker): fixed. `BudgetTracker::try_reserve` checks and books under one lock, and `CappedSelector` uses it. Test: `parallel_reserves_cannot_overspend_into_survival`.
- 2 (major): fixed. `Env::stop_for_budget` runs before Investigate, Second look, Judge and Plan. The RFQ graph checks before Investigate, in the Judge loop and declines. Tests: `survival_after_triage_ends_the_tick_cleanly`, `survival_declines_an_rfq_and_status_shows_the_mode`.
- 3 (major): fixed. `Engine::fail`, `Engine::fail_rfq` and `rfq_learn` call `flush_payments`. Tests: `a_failed_tick_still_stores_its_payments`, `survival_declines_an_rfq_and_status_shows_the_mode`.
- 4 (major): fixed. `judge` passes `{snapshot, r_min}`. `look` and `plan` pass `r_min` and the judgment. `r_min` is decimal text (`1.300`). Tests: `models_receive_r_min_and_the_judgment`, `second_look_receives_the_judgment`.
- 5 (major): fixed. The second look tests `p_raw` and the top label confidence (below 0.5). Tests: `second_look_follows_the_raw_p_not_the_calibrated_p`, `low_label_confidence_earns_a_second_look`.
- 6 (minor): fixed for the prompt hashes: `Env::with_prompts` makes cards read `PromptSet::hashes` of the live set. Not changed: `Scopes` stay loaded at startup. `docs/MODELS.md` says SIGHUP reloads prompts, and a scope change is a security change that needs a restart.
- 7 (minor): fixed. `converse` checks the mode before every request. Test: `a_tool_round_rechecks_the_budget`.
- 8 (minor): not a bug. `worth_a_strong_call` needs an expected value for the decision before Investigate, and no step computes one yet. The strong slot is still allowed by the mode. This is a missing feature, left for a later task.
