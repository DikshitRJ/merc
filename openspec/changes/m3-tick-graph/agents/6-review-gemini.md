# PR #24 Review (`feat/6-agent-data-layer-domain-types-migrations`)

Checked against `docs/` (ARCHITECTURE, TOOLS, CODEBASE, CONTRIBUTING, PROOFS, ABI), ADRs 0025 and 0026, and `openspec/changes/m3-tick-graph/specs`.

## Findings

1. **`agent/crates/merc-tools/src/prove.rs:42` (blocker)**
   - **Defect:** `LeanRequest.params` is typed `BTreeMap<String, u128>`, whereas `docs/PROOFS.md` section 6 and `proofs/checker/src/render.rs:78-80` accept JSON integers up to `u64::MAX` or decimal strings for larger natural numbers (`serde_json::Value` without `arbitrary_precision` parses larger unquoted numbers as `f64`).
   - **Failure case:** Checking a buy band or RFQ where `cost = price * q` exceeds `u64::MAX` (for example `128000000000000000000` from `docs/PROOFS.md` section 6, around 1,440 HBARX): passing a decimal string to `ToolBox::call("lean_check", ...)` fails `LeanRequest` deserialization, while passing `u128` sends an unquoted integer that `lean-checker` rejects with HTTP 400.

2. **`agent/crates/merc-chain/src/vault.rs:155-194` & `agent/crates/merc-chain/src/hcs.rs:51-70` (major)**
   - **Defect:** `AlloyVault` (`rate_of`, `limits`, `send`) and `HieroHcs::submit` (`execute_all`, `get_receipt`, `get_record`) never wrap network calls in `tokio::time::timeout` (`ChainError::Timeout` in `error.rs:47` is unused), violating `docs/CONTRIBUTING.md` section 4.
   - **Failure case:** A stalled JSON-RPC relay during `pending.get_receipt().await` or a stalled Hedera consensus node during `get_record` hangs the tick or RFQ session indefinitely.

3. **`agent/crates/merc-chain/src/mirror.rs:226-237` & `agent/crates/merc-chain/src/vault.rs:176-193` (major)**
   - **Defect:** Idempotent reads (`MirrorClient::get` and `AlloyVault::rate_of` / `limits`) have no retries with capped exponential backoff, violating `docs/CONTRIBUTING.md` section 4.
   - **Failure case:** A transient HTTP 429 or 502 from the mirror node or a brief JSON-RPC error during `Observe` or `trace_wallet` fails the tick on the first attempt.

4. **`agent/crates/merc-tools/src/guard.rs:62-104` (major)**
   - **Defect:** `verify_plan` takes only `(&Plan, &[Receipt])` and never verifies `Read` receipts or `Simulate` snapshot bindings against stored `Observation` snapshots, contrary to `docs/TOOLS.md` section 2.
   - **Failure case:** A plan citing a `get_pool` or `simulate_swap` receipt whose `snapshot` UUID does not match the session's stored `Observation` passes `verify_plan`.

5. **`agent/crates/merc-tools/src/compute.rs:265-352` & `agent/crates/merc-domain/src/receipt.rs:127` (minor)**
   - **Defect:** `compute::run` calls `serde_json::to_value` on `u128`/`i128` outputs without `arbitrary_precision`, and `Receipt::mentions` only checks `n.as_u64()`.
   - **Failure case:** A `range_amounts` or `fill_profit` call whose output exceeds `u64::MAX` errors with `NumberOutOfRange` inside `serde_json::to_value`.

6. **`agent/crates/merc-chain/src/mirror.rs:193-203` (minor)**
   - **Defect:** `id()` checks only character set membership (`[A-Za-z0-9.-]`), so `"."` and `".."` are accepted.
   - **Failure case:** Model-supplied `".."` in `token_info` or `contract_changes` passes `id()` and sends `GET /api/v1/tokens/..`.

7. **`agent/crates/merc-tools/tests/tools.rs` & `agent/crates/merc-tools/src/locked.rs:303-305` (minor)**
   - **Defect:** `tools.rs` lacks `ToolBox::call` integration tests for 13 read and learn tools (`trace_wallet`, `token_info`, `contract_changes`, `protocol_feed`, `read_feed_item`, `playbook_search`, `query_history`, `markout`, `pnl`, `brier`, `propose_lesson`, `get_rates`, `recent_swaps`), and `only_merc_graph_enables_locked` only matches single-line `"locked"` strings.
   - **Failure case:** A regression in `ToolBox` dispatch for `markout` or `propose_lesson`, or a multi-line `[dependencies.merc-tools]` block enabling `locked`, is not caught.

## Summary

Counts: 1 blocker, 3 major, 3 minor.
