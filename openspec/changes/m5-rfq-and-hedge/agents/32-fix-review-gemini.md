# Fix review of PR #36 (issue #32)

Reviewed PR #36 (`fix/32-fix-post-merge-review-findings-in-28-29`) in `/mnt/Data/merc.worktrees/fix-32-fix-post-merge-review-findings-in-28-29` against the post-merge reviews in `openspec/changes/m4-models-and-x402/agents/10-postmerge-review-gemini.md`, `openspec/changes/m5-rfq-and-hedge/agents/13-postmerge-review-gemini.md`, and `openspec/changes/m7-demo/agents/17-postmerge-review-gemini.md`.

Local checks run:
- `scripts/verify.sh` passed (`cargo fmt`, `cargo clippy`, `cargo doc`, `cargo test --workspace --lib --locked`, `cargo deny check`, `bash -n`, `scripts/tests/ops_test.sh`, JSON/scope checks).
- `cargo test -p merc-models --features fake -p merc-api --locked` passed (all unit and integration tests in `merc-models` and `merc-api`).

Verification of prior findings:
- PR #28 findings 1–7 are fixed (atomic `BudgetTracker::try_reserve` in `CappedSelector::select`, `stop_for_budget` and RFQ budget checks, `flush_payments` in `fail`/`fail_rfq`/`rfq_learn`, `r_min` and `judgment` passed to Jev and LLM steps, `p_raw` + top label confidence `< 0.5` second-look check, `Env::with_prompts` for live card `prompt_hashes`, and per-round budget recheck in `CloudflareLlm::converse`). Finding 8 (`worth_a_strong_call`) is rightly deferred as an unimplemented feature not required by `specs/model-steps/spec.md`.
- PR #29 findings 1–3, 5, and 6 are fixed (`quote_value` using live rate rounded up matching `MercVault.fillQuote`, `Engine::rfq_intake` serialization, bounded `Engine::rfq_gates` with pre-check + pruning, RFQ budget gate + payment flush, and `ApiConfig` `request_timeout`/`max_in_flight` + loopback fallback for empty `allowed_hosts`). Finding 4 (`get_status` budget mode) is fixed for `mode`, with bands/share price left to M6.
- PR #30 findings 1–3 and 5–7 are fixed (`check_extra` allow-list after `--`, network/RPC/chain-id checks, `merc()` running from `agent/` with `--offline` in `run`, `docs/TESTING.md` flags, `curl` timeouts, and `said`/`not_said` test helpers). Finding 4 (`testnet-demo` scripts/tests) is acknowledged as deferred until a funded testnet wallet is available.

## Defects

1. **`agent/crates/merc-graph/src/rfq_steps.rs:67`, `agent/crates/merc-graph/src/rfq_steps.rs:161-164`, `agent/crates/merc-graph/src/think.rs:101,120`, `agent/crates/merc-graph/src/plan.rs:100`: Mid-step `ModelError::Budget` turns Survival into `Failed` / `ApiError::Internal` instead of `NoTrade` / `Declined`**
   - **What is wrong**: Each model-calling graph step checks `models_allowed()` / `stop_for_budget()` only before calling the model client, and propagates errors from `self.llm` / `self.decision` with `?`. Because PR #36 added a per-round budget check inside `CloudflareLlm::converse` (`agent/crates/merc-models/src/compat.rs:242-245`), a call whose round 0 spends enough to enter `Survival` returns `Err(ModelError::Budget("survival"))` on round 1. `Engine::drive` (`agent/crates/merc-graph/src/engine.rs:203`) and `Engine::drive_rfq` (`agent/crates/merc-graph/src/rfq_engine.rs:402`) route that error to `fail` / `fail_rfq`.
   - **Failing case**: With `left_micros = 260_000` (`Frugal`, above `MODE_SURVIVAL_BELOW_USD = 250_000`), an incoming RFQ passes `self.models_allowed()` at `rfq_steps.rs:64` and enters `self.investigate(&mut state.tick)`. Round 0 of `CloudflareLlm::converse` pays `20_000` micro-USD (`left_micros = 240_000`, now `Survival`) and receives a `tool_calls` response (`get_rates`). Round 1 hits `compat.rs:244` and returns `Err(ModelError::Budget("survival"))`, which `rfq_steps.rs:67` propagates to `Engine::fail_rfq`, marking the tick `TickOutcome::Failed` and returning `ApiError::Internal` (`merc-api/src/wire.rs:57-59`) to the caller instead of returning `RfqReply { status: RfqStatus::Declined }` (`TickOutcome::NoTrade`), contradicting `docs/MODELS.md:235` ("An RFQ in Survival is declined, not failed"). Similarly, a tick that crosses into `Survival` mid-step in `Investigate`, `SecondLook`, or `Plan` ends as `TickOutcome::Failed` instead of `TickOutcome::NoTrade`.
   - **Severity**: minor

Counts: 0 blocker, 0 major, 1 minor

## Orchestrator notes

- 1 (minor): not fixed, by order of the orchestrator (blockers and majors only, no more review rounds). A Survival entry in the middle of a model step still ends the tick or RFQ as failed. Payments are stored in that case. A later task can map `ModelError::Budget` to `NoTrade` or `Declined` in `Engine::drive` and `drive_rfq`.
