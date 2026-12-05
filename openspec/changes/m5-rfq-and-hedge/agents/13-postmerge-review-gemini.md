# Post-merge Review of PR #29 (Issue #13: RFQ graph, negotiation, and MCP/A2A desk)

Reviewed PR #29 (`feat/13-rfq-graph-negotiation-and-the-mcp-and`, merged as `65576b1`) against current `development` in `/mnt/Data/merc.worktrees/fix-32-fix-post-merge-review-findings-in-28-29`, `docs/INTERFACES.md`, `docs/contracts/ABI.md` section 3, `docs/ARCHITECTURE.md`, `docs/TOOLS.md`, and `openspec/changes/m5-rfq-and-hedge/specs/`.

## Checks run and verified

- `SQLX_OFFLINE=true cargo test -p merc-api`: 4 passed, 0 failed (`tests/desk.rs`).
- `SQLX_OFFLINE=true cargo test -p merc-graph --lib`: 6 passed, 0 failed (`rfq::tests`).
- `SQLX_OFFLINE=true cargo test -p merc-chain --lib`: 11 passed, 0 failed, 1 ignored (`vault::tests` EIP-712 vector and `net::tests`).
- `SQLX_OFFLINE=true cargo test -p merc-tools --lib`: 17 passed, 0 failed (`locked::tests`, `scopes::tests`, `compute::tests`).
- EIP-712 digest and signature in `agent/crates/merc-chain/src/vault.rs` match `contracts/src/MercVault.sol` and `openspec/changes/m5-rfq-and-hedge/agents/eip712-quote-vector.json`.
- `InventoryLock` (`pg_advisory_xact_lock`), monotonic `next_quote_nonce` under lock + DB `unique` constraint, HCS commit-before-`sign_quote` (`Commitment` type rule and `rfq_issue` ordering), `checked_*` integer math without floats, and locked-tool isolation (`only_merc_graph_enables_locked`) are implemented as specified.

## Findings

1. **`agent/crates/merc-graph/src/rfq_steps.rs:397-402` (`Env::rfq_limits`): Quote size uses agreed `price` rounded down instead of `rate` rounded up**
   - What is wrong: `Env::rfq_limits` computes the quote value checked against `inventory` and `guardian_above` as `state.amount.get().checked_mul(price.get()).map(|v| v / PRICE_SCALE)` (using `price`, truncated down). On-chain, `MercVault.fillQuote` (`contracts/src/MercVault.sol:236-237`) computes `FixedPoint.mulDivUp(quote.amount, rate, FixedPoint.PRICE_SCALE)` using the live redemption `rate` (`rate >= bound + minMargin > price`) and rounding up. This underestimates the on-chain size check and violates the rounding-against-Merc rule (`docs/TOOLS.md` §1, `docs/ARCHITECTURE.md` §9).
   - Failing scenario: With `rate = 130_000_000` (1.30), `price = 120_000_000` (1.20), `guardian_above = 5_000_000_000_000` (50,000 HBAR), and `nav = 20_000_000_000_000` (inventory cap 60,000 HBAR), a seller quoting `amount = 4_000_000_000_000` (40,000 HBARX) passes `rfq_limits` (`value = 4_800_000_000_000 <= 5_000_000_000_000`), commits to HCS, and receives a signed quote, which then reverts on-chain in `MercVault.fillQuote` with `SizeAboveLimit(5200000000000, 5000000000000)`. The same mismatch occurs near the inventory cap (e.g., `amount = 2_820_000_000_000`, `price = 128_000_000`, `rate = 130_000_000`, `nav = 12_120_000_000_000`, cap `3_636_000_000_000`) and for any `amount * rate` not divisible by `1e8`.
   - Severity: major

2. **`agent/crates/merc-graph/src/rfq_engine.rs:157-184` (`Engine::start_rfq`), `agent/migrations/0007_rfqs.sql:2-13`: TOCTOU race bypasses one-open-RFQ-per-seller and daily size cap**
   - What is wrong: `Engine::start_rfq` reads `store.open_rfq_of(&seller, ...)` and `store.rfq_size_since(&seller, ...)` outside any lock or serializing transaction before calling `store.insert_rfq(...)`, and `rfqs` has no partial unique index preventing concurrent open RFQs per seller.
   - Failing scenario: Two concurrent `request_quote` HTTP calls to `/mcp` or `/a2a` for the same `seller` and `amount = 50_000_000_000_000` (`RFQ_DAILY_CAP_TOKENS = 500_000`) both observe `open_rfq_of == None` and `rfq_size_since == 0` before either inserts into `rfqs`. Both succeed and start parallel RFQ sessions, bypassing both the one-open-RFQ-per-seller limit (`docs/INTERFACES.md` §2) and the `500,000` token daily cap (quoting `1,000,000` tokens).
   - Severity: major

3. **`agent/crates/merc-graph/src/engine.rs:108`, `agent/crates/merc-graph/src/rfq_engine.rs:230-232`, `agent/crates/merc-graph/src/rfq_engine.rs:318-324`: Unbounded `Engine::rfq_gates` map allows memory DoS**
   - What is wrong: `Engine::reply_rfq` calls `self.rfq_gate(rfq_id)` (inserting a `Uuid -> Arc<tokio::sync::Mutex<()>>` entry into `self.rfq_gates`) before verifying that `rfq_id` exists (`self.rfq_row(rfq_id)`), and entries are never removed from `rfq_gates` when an RFQ is not found, closed, or finished.
   - Failing scenario: Because `/mcp` (`reply_quote`) and `/a2a` (`message/send` with `rfq.reply`) are unauthenticated and free, sending repeated requests with distinct random UUIDs permanently allocates entries in `Engine::rfq_gates` on every `not_found` response until memory is exhausted.
   - Severity: major

4. **`agent/crates/merc-graph/src/rfq_engine.rs:301-315` (`Engine::desk_status`), `agent/crates/merc-graph/src/rfq.rs:64-73` (`DeskStatus`): `get_status` hardcodes `mode: "normal"` and omits bands and share price**
   - What is wrong: `docs/INTERFACES.md` §1 defines `get_status` output as `mode, tokens quoted, current bands, NAV, share price`. `Engine::desk_status` hardcodes `mode: "normal".to_owned()` instead of reading the active `BudgetMode` from `self.env.budget` (already present on `Env` from PR #28), and `DeskStatus` omits current bands and share price.
   - Failing scenario: When `BudgetTracker` transitions to `Survival` or `WindDown` (below `MODE_SURVIVAL_BELOW_USD`), calling `get_status` over `/mcp` still reports `"mode": "normal"` instead of `"survival"` or `"wind_down"`, and never includes current bands or share price.
   - Severity: minor

5. **`agent/crates/merc-graph/src/rfq_steps.rs:51-54` (`RfqStep::Investigate`), `agent/crates/merc-graph/src/rfq_steps.rs:424-437` (`Env::rfq_learn`): Missing budget gate and payment flush in RFQ graph**
   - What is wrong: Unlike the tick graph (`think.rs:45`, `guard.rs:139`), `RfqStep::Investigate` does not check `self.models_allowed()` before invoking the LLM/Jev models, and `rfq_learn` does not call `self.flush_payments().await`.
   - Failing scenario: In `Survival` or `WindDown` budget mode with real model clients (`CloudflareLlm`/`JevClient`), an incoming `request_quote` fails inside `rfq_investigate` with `ModelError::Budget`, causing `fail_rfq` to mark the tick `Failed` and return `ApiError::Internal` / JSON-RPC `-32603` instead of a clean `Declined` (`NoTrade`) reply. In `Healthy`/`Frugal` mode, x402 payments made during RFQ `Investigate`/`Judge` are not flushed to `payments` or `HCS_TOPIC_LEDGER` when the RFQ finishes.
   - Severity: minor

6. **`agent/crates/merc-api/src/lib.rs:51-72`, `agent/crates/merc/src/runner.rs:231-239`, `agent/crates/merc/src/settings.rs:222-227`: No HTTP timeout/concurrency limit on desk routes, and empty `allowed_hosts` disables Host check**
   - What is wrong: Neither `merc_api::router` nor `serve_desk` configures an HTTP request timeout or concurrency limit on `/mcp`, `/a2a`, or `/.well-known/agent-card.json`. In addition, `StreamableHttpServerConfig::with_allowed_hosts(config.allowed_hosts.clone())` disables `Host` header validation in `rmcp` whenever `allowed_hosts` is empty (for instance if `API_ALLOWED_HOSTS=","` yields an empty `Vec` after filtering empty strings in `settings.rs:222-227`, or if `ApiConfig` is constructed with `allowed_hosts: vec![]`).
   - Failing scenario: Configuring `API_ALLOWED_HOSTS=","` causes `rmcp::host_is_allowed` to return `true` for `Host: evil.attacker.example` on `/mcp` instead of rejecting with `403 Forbidden`; concurrent or slow-stalled `/mcp` and `/a2a` requests have no server-side request timeout or concurrency bound.
   - Severity: minor

Counts: 0 blocker, 3 major, 3 minor

## Orchestrator notes

- 1 (major): fixed. `rfq_limits` sizes the quote with `quote_value` (live rate, rounded up), like `fillQuote`. Tests: `quote_value_rounds_up_at_the_rate`, and the oversized RFQ part of `rfq_quote_matches_card`.
- 2 (major): fixed. `Engine::rfq_intake` serializes the checks and the insert in `start_rfq`. The agent runs as one process, so an in-process lock is enough. Test: the parallel part of `intake_limits`.
- 3 (major): fixed. `reply_rfq` reads the row before it makes a gate, a closed RFQ drops its gate, and `gate_in` prunes gates that nobody holds. Test: `gates_stay_bounded_and_keep_the_ones_in_use`.
- 4 (minor): partly fixed. `get_status` now reports the budget mode. Bands and share price are still missing: they need new chain reads, and they belong to the M6 read API (`GET /v1/status`).
- 5 (minor): fixed, with finding 2 and 3 of the PR 28 review.
- 6 (minor): fixed. `merc-api` has `request_timeout` (504) and `max_in_flight` (503). An empty host list falls back to the loopback hosts, and `API_ALLOWED_HOSTS` with no host name is a configuration error. Tests: `an_empty_host_list_still_rejects_foreign_hosts`, `a_slow_request_times_out_and_the_limit_sheds_load`.
