# Testing

How Merc is tested. Tests come first: write the failing test, then the code.

There is no local Hedera node. Contracts are tested on a fork of Hedera mainnet state and on testnet. Postgres and lean-checker run in Docker, locally and in CI.

---

## 1. Test layers

```mermaid
flowchart TB
    U["Unit + property tests<br/>merc-math, merc-domain, Solidity units<br/>no network, seconds"]
    G["Golden tests<br/>TOOLS.md values, same in Rust, Solidity, Lean"]
    F["Foundry fork tests<br/>real Stader, Infinity Pool, SaucerSwap state"]
    I["Rust integration tests<br/>Postgres + lean-checker + fake models"]
    T["Testnet runs<br/>deployed vault, real HCS, real models"]
    U --> G --> F --> I --> T
```

| Layer | Where | Runs in | Needs |
|---|---|---|---|
| Rust unit and property | `#[cfg(test)]` in each crate | CI phase 1 | nothing |
| Golden values | `merc-math/tests/golden.rs`, `contracts/test/unit/Golden.t.sol`, `proofs/checker/tests/` | CI phase 1 | nothing |
| Solidity unit, fuzz | `contracts/test/unit/` | CI phase 1 | nothing |
| Solidity invariant | `contracts/test/invariant/` | CI phase 1 | nothing |
| Lean | `lake build` | CI phase 1 | Lean toolchain |
| Solidity fork | `contracts/test/fork/` | CI phase 2 | mainnet RPC (Hashio) |
| Rust integration | `agent/crates/*/tests/` | CI phase 2 | Postgres, lean-checker |
| Operator scripts | `scripts/tests/ops_test.sh` | CI phase 1, `scripts/verify.sh` | nothing (stub tools) |
| Images | `scripts/tests/images_test.sh` (Dockerfile pins, non-root, labels, `.dockerignore`, compose hardening, `images.yml` permissions and pins) | CI phase 1, `scripts/verify.sh` | `docker compose` (config only, no daemon) |
| Deploy files | `scripts/tests/deploy_test.sh` (agent image layout, compose config, `.env.example`) | CI phase 1, `scripts/verify.sh` | `docker compose` (config only, no daemon) |
| Prompts and config | `scripts/tests/prompts_test.sh` (skill shape, data rule, locked tools, schema refs) | CI phase 1, `scripts/verify.sh` | nothing |
| Proof gate | `scripts/tests/check_proofs_test.sh` (cheats in a copy of `proofs/`) | CI phase 1, `scripts/verify.sh` | Lean toolchain |
| Testnet stand-ins | `contracts/test/unit/TestnetStader*.t.sol`, `TestnetScripts.t.sol`, `scripts/tests/ops_test.sh`, `topics_*` in `agent/crates/merc/tests/cli.rs` | CI phase 1 (the topics tests run in phase 2 with the other `cli.rs` tests) | nothing (mock HTS, call recorders, stub tools) |
| Testnet end to end | `agent/crates/merc/tests/testnet_*.rs` (`#[ignore]` by default), and the live steps of [§5](#5-testnet-checks-before-every-release-pr) | not written yet (task 7.1 follow-up, needs a funded wallet) | testnet account, deployed vault |

---

## 2. Rust

### Unit and property tests
- `merc-math`: every function has golden tests ([TOOLS.md](TOOLS.md#golden-values-unit-tests-must-assert-these)) and proptest properties:
  - rounding is always against Merc (`buy avg_ceil ≥ exact`, `sell avg_floor ≤ exact`),
  - `isqrt_floor(n)² ≤ n < (isqrt_floor(n) + 1)²`,
  - `fill_profit` is never positive when `b + m > r_min`,
  - no function panics on any `u128` input (overflow returns `Err`).
- `merc-domain`: JSON round trips; schema snapshots (`insta`) for `Plan`, `Card`, `Receipt`, `RfqReply`.
- `merc-tools`: each tool returns a receipt; receipt hashes are stable; scopes never expose locked tools.

### Integration tests
- Postgres: `sqlx::test` creates a fresh database per test and runs migrations.
- lean-checker: tests call `LEAN_CHECKER_URL`; CI starts the container.
- Models: a `FakeLlm` and a `FakeDecisionModel` implement the provider traits with scripted answers. No test calls a paid model.
- Chain: a `FakeChain` serves recorded mirror-node and `eth_call` responses from `agent/crates/merc-chain/tests/fixtures/`.

Graph tests (`merc-graph/tests/tick.rs`, M3 task 3.2). They need Postgres (`DATABASE_URL`) and use `FakeChain`, `FakeLlm`, `FakeDecisionModel` and a fake lean-checker served by axum:

| Test | Proves |
|---|---|
| `quiet_tick_skips_models` | triage below threshold → no LLM call, bands unchanged |
| `big_seller_tick_places_bands` | full path Observe → Execute; HCS commit before execute |
| `second_look_runs_once_and_low_confidence_pulls_buy_side` | p = 0.55 → one second look, then Gate; p below p* → `pull_buy_side`, sell side unchanged |
| `exploit_label_pulls_now` | top label `exploit_pattern` → pull, no Plan |
| `lean_fail_retries_then_stops` | 3 failed proofs → no execute, failure on HCS ops topic |
| `models_receive_r_min_and_the_judgment`, `second_look_receives_the_judgment` | Jev and the LLM steps get `r_min` and the judgment (post-merge review of PR 28) |
| `second_look_follows_the_raw_p_not_the_calibrated_p`, `low_label_confidence_earns_a_second_look` | second look rule of docs/MODELS.md |
| `survival_after_triage_ends_the_tick_cleanly`, `a_failed_tick_still_stores_its_payments`, `survival_declines_an_rfq_and_status_shows_the_mode` (`budget.rs`) | budget gate in every model step and the RFQ graph, payment flush on failure |
| `rfq_quote_matches_card` (oversized RFQ part), `intake_limits` (parallel part) in `rfq.rs` | RFQ size check matches `fillQuote`; intake is serialized. Kept inside existing tests: each test leaks its engine and pools, and more than eight tests in this binary exhaust the CI Postgres connections |
| `guard_rejects_unreceipted_number` | a plan number without a receipt is rejected |
| `guard_routes_big_size_to_guardian` | size > guardianAbove → scheduled transaction, not direct call |
| `budget_survival_skips_llm` | Survival mode → no model calls, safety jobs still run |
| `rfq_session_respects_lock` | tick and RFQ never execute at the same time |
| `rfq_quote_matches_card` | agree 1.280, bound 1.290: the quote price is 128000000 with the Lean proof hash; price ≤ bound ≤ r_min − m |
| `offers_stay_at_or_below_the_bound_and_no_deal_declines` | no offer passes the bound; no deal ends in a decline |
| `low_confidence_declines_without_a_quote`, `failed_proof_means_no_quote` | Gate or Prove fails → no quote, nothing signed |
| `intake_limits` | one open RFQ per seller, daily cap, bad input, unknown token; nonces never repeat |
| `expired_quote_reads_as_expired` | a quote past its expiry reads as `expired` |
| `desk_status_reads_the_chain` | `get_status` mode, tokens, rates, NAV |
| `quote_digest_and_signature_match_the_shared_vector` (merc-chain) | `sign_quote` equals the contract EIP-712 digest and signature |
| merc-api `tests/desk.rs` | MCP and A2A over HTTP with a fake desk: 25000 HBARX gives `rfq_id` and a first reply |
| `prompt_reload_keeps_old_on_error` | bad prompt file → old prompts stay, error logged |
| `resumed_execute_does_not_send_twice` | a resumed Execute reuses the stored HCS message and confirmed action, so nothing is sent twice |
| `locked_tools_are_built_only_in_execute` | only `execute.rs` builds `LockedTools` |

Both M4 tests are written: `budget_survival_skips_llm` is in `merc-graph/tests/budget.rs` and `prompt_reload_keeps_old_on_error` is in `merc-models/tests/prompts.rs`. The RFQ tests are in `agent/crates/merc-graph/tests/rfq.rs`. The replay, expired-quote and early-completion contract scenarios are in `MercVault.Rfq.t.sol` (issue #12).

Binary tests (`agent/crates/merc/tests/cli.rs`): `check_config_names_every_missing_variable`, `check_config_accepts_a_full_environment_and_hides_keys`, `check_config_rejects_a_bad_address`, `live_tick_needs_the_model_settings_without_the_fake_models_flag`, `demo_tick_runs_end_to_end` (one whole tick through the binary), `identity_print_shows_every_record_and_sends_nothing`, `identity_publish_is_a_dry_run_without_confirm`, `identity_publish_names_the_missing_ens_settings`, `topics_create_is_a_dry_run_without_confirm`, `topics_create_confirm_names_every_missing_operator_setting`, `topics_create_confirm_refuses_a_bad_network_and_a_bad_key_without_echoing_the_key`.

OpenSpec scenarios of `m6-pooling-and-identity`, task 6.2 (`agent/crates/merc-api/tests/read_ucp.rs`):

| Scenario | Test |
|---|---|
| agent-identity / Paid read API / Unpaid books | `unpaid_books_return_402_with_x402_details`, `every_paid_route_is_gated` |
| agent-identity / UCP checkout / Checkout | `mcp_deposit_checkout_returns_a_schedule_id_and_an_expiry`, `http_checkout_matches_the_mcp_tool`, `checkout_refuses_bad_input_and_schedules_nothing` |
| vault-pooling / Share minting / First deposit | task 6.1 (contracts, issue #15), not this task |
| vault-pooling / Withdrawal at settle / Profit fee | task 6.1 (contracts, issue #15), not this task |

Other task 6.2 tests: `status_and_openapi_are_free`, `ucp_manifest_holds_the_deposit_offer`, `the_registration_file_and_the_card_are_served` (merc-api); `identity::tests` and `schedule::tests` (merc-chain: ERC-8004 conformance, ENS namehash and multicall data, UAID, `deposit()` selector). Live sends (`schedule::tests::schedules_a_deposit_on_testnet`) are `#[ignore]`.

OpenSpec scenarios of `m3-tick-graph`, task 3.2:

| Scenario | Test |
|---|---|
| tick-graph / Receipts for every number / Unreceipted number | `guard_rejects_unreceipted_number` |
| tick-graph / Commit before execute / Big seller tick | `big_seller_tick_places_bands` |
| tick-graph / Locked tools / Locked tool in scopes | `merc-tools` `scopes::tests::locked_tool_in_scopes_fails_to_load`, `locked_tools_are_built_only_in_execute` |
| tick-graph / Quiet tick / Quiet market | `quiet_tick_skips_models` |
| vault-deployment scenarios | task 3.3 (contracts), not this task |

### Commands

```bash
cd agent
cargo test --workspace --lib                    # unit
docker compose -f ../deploy/docker-compose.yml -f ../deploy/docker-compose.test.yml \
  --env-file ../deploy/.env up -d postgres lean-checker
export DATABASE_URL=postgres://merc:change-me@127.0.0.1:5432/merc LEAN_CHECKER_URL=http://127.0.0.1:8090
cargo test --workspace --tests                  # integration
cargo test -p merc --test testnet_tick -- --ignored   # testnet, needs deploy/.env
```

---

## 3. Solidity

| Kind | File pattern | What |
|---|---|---|
| Unit | `test/unit/MercVault.<Area>.t.sol` | one area per file: Quoting, Rfq, Hedging, Safety, Pooling, Books, Upgrade |
| Fuzz | inside unit files, `testFuzz_*` | band edges, quote prices, deposit sizes |
| Invariant | `test/invariant/MercVault.invariant.t.sol` + `Handler.sol` | the list below |
| Fork | `test/fork/*.fork.t.sol` | reads of Hedera mainnet state (list below) |
| Testnet stand-ins | `test/unit/TestnetStader.t.sol`, `TestnetStader.Vault.t.sol`, `TestnetScripts.t.sol` | the Stader stand-in on the mock HTS, one vault redeem through it, and the testnet scripts on call recorders ([ADR 0037](adr/0037-testnet-stand-ins.md)) |
| Golden | `test/unit/Golden.t.sol` | `FixedPoint` and `RangeMath` match TOOLS.md values |

What the fork tests prove. They read Hashio mainnet. A Foundry fork cannot run 0x16b, so system contract answers come from `eth_call` through the relay:
- Read and simulated through `eth_call`: the real Stader rate, a stake from a contract, the HBARX/WHBAR pool identity (tokens, fee, spacing), tick math against the live pool, the position NFT association, and `scheduleCall`.
- The SaucerSwap `mint` (issues 75 and 77): `SaucerBand.fork.t.sol` runs `multicall([mint, refundETH])` as an `eth_call`. It proves that the manager refuses a mint with no fee, and one at the rounded down fee, with `MF`, and accepts one tinybar more and the adapter's quote (with margin). It proves that a WHBAR-only band below the live price passes the fee check, the pool mint and the payment. It cannot prove the returned liquidity: the relay simulates with the mirror node, which cannot see an NFT that the same call minted, so every full mint ends with `INVALID_NFT_ID` at the move of the new LP NFT. A contract caller sees that as an empty revert (the "no reason" of PR 76); an account caller sees the name. A replay of two real mainnet mints (`0xf9410eb0…`, `0xd46d0979…`) ends the same way, so it is the simulator and not the vault. A full mint is proven only on testnet or mainnet.
- Selector checks only: Stader `unStake` and `withdraw`, position `collect` and `burn`, and Infinity Pool `enter` and `leave`. They show that the selector exists, not what the call does.

Invariants (`test/invariant/MercVault.invariant.t.sol`, driven by `Handler.sol`):

| Invariant | Test | Status |
|---|---|---|
| No caller without `AGENT_ROLE` or `GUARDIAN_ROLE` changes bands, limits or roles | `invariant_strangersChangeNothing`, `invariant_agentCannotDoGuardianWork`, `invariant_rolesStayPut`, `invariant_limitsOnlyFromGuardian` | M3 |
| A buy band upper edge plus `minMargin` is never above the recorded rate | `invariant_buyBandBelowRecordedRate` | M3 |
| A sell band lower edge is never at or below the rate | `invariant_sellBandAboveRecordedRate` | M3 |
| No call path sends value to an address other than the vault, a seller under a valid quote, a protocol adapter target, or a withdrawing holder | Partial: `invariant_valueStaysInVaultOrPositions` proves that the vault plus its positions keep the same token totals, and that the native HBAR balance falls only by the mint fees (`npm.feesPaid()`). In the pooling handler, `invariant_noHbarAppearsOrVanishes` proves that native HBAR moves only through deposits, payouts, gifts and losses | M6 |
| A nonce is filled at most once | Unit: `test_fillQuote_secondFillRevertsWithNonceUsed` in `MercVault.Rfq.t.sol` (the invariant handler does not fill quotes yet) | M5 |
| Inventory never exceeds `inventoryNavBps` of NAV after any call | Unit: `test_fillQuote_revertsWhenInventoryWouldPassTheNavShare` in `MercVault.Rfq.t.sol`, `test_watchdog_inventoryBit` in `MercVault.Books.t.sol`. The watchdog pulls the buy side when bit 6 trips. `setBands` does not check it | M6 |
| mHBAR supply × share price ≈ NAV (within rounding, always rounded against the depositor) | `invariant_sharesNeverClaimMoreThanNav`, `invariant_priceOnlyFallsAfterALoss`, `invariant_holdersGainOnlyFromGifts`, `invariant_lockedSharesAreHeldByTheVault` in `MercVault.Pooling.invariant.t.sol` | M6 |

- The handler acts as the agent, the guardian, the market (rates, pool prices, clock) and strangers. Strangers call every role-gated function, including `upgradeToAndCall` and `grantRole` or `revokeRole` for `AGENT_ROLE`, `GUARDIAN_ROLE` and `DEFAULT_ADMIN_ROLE`. The agent also calls every guardian-only function. The handler hashes all guarded state (bands, limits, token configs, rate baselines, stop flags, position manager, roles of every actor and of the caller, role admins, implementation) before and after each stranger call.
- `test_handlerExploresRealPaths` runs 600 fixed calls and fails if `setBands`, `recenter` or `resume` never succeed, so the invariants never run on a vault that only reverts.
- The buy band invariant uses the `minMargin` from when the band was placed. `setLimits` does not move live bands ([MercVault.md §10](contracts/MercVault.md#10-known-limits-hackathon-scope)).

Mocks for unit tests: `test/mocks/` has `MockStader`, `MockInfinityPool`, `MockSaucerPool`, `MockPositionManager` (needs the HBAR mint fee, has `multicall` and `refundETH`), `MockHTS` (etched at 0x167), `MockHSS` (etched at 0x16b), `MockExchangeRate` (etched at 0x168) and `MockCallRecorder` (etched at the SaucerSwap testnet addresses, it records the calls of the testnet scripts). Fork tests use `hedera-forking`, which emulates HTS on a fork.

Commands:

```bash
cd contracts
forge test --no-match-path 'test/fork/*'                   # unit, fuzz, invariant
forge test --match-path 'test/fork/*' --fork-url https://mainnet.hashio.io/api
forge coverage --report summary
forge snapshot --check                                     # gas regression
```

---

## 4. Lean

- `lake build` must pass with no `sorry`. CI also greps for forbidden tokens.
- lean-checker tests (`proofs/checker/tests/check.rs`) run real Lean. Run `lake build` first:

```bash
cd proofs && lake build && cd checker && cargo test
```

| Scenario (OpenSpec `m2-proofs-and-checker`) | Test |
|---|---|
| lean-proofs / Exit loss theorem / Build | `lake build`, the forbidden-token grep, `exit_within_loss_limit_passes_and_over_limit_fails_on_hloss` |
| lean-proofs / RFQ theorem / Quoted price below bound | `rfq_quote_below_bound_passes_every_side_condition` |
| lean-checker / Check endpoint / Good buy band | `good_buy_band_passes_with_proof_hash` |
| lean-checker / Check endpoint / Band too high | `band_too_high_fails_on_hgap_with_values` |
| lean-checker / Untrusted proof bodies / sorry in body | `forbidden_tokens_are_rejected_before_lean_runs` (the checker has no Lean binary, so a run would be a 500) |
| lean-checker / Untrusted proof bodies / Loop | `looping_body_times_out` (`repeat skip`, timeout set to 2 s) |
| lean-checker / Health / Health check | `health_check_reports_lean_version_and_library_hash` |

- More tests: an extra axiom is rejected (`extra_axiom_is_rejected`, fixture in `tests/fixtures/statements/`), LLM bodies pass and fail, sell band, RFQ `hprice` failure, proof hash stability, malformed requests give 400.
- Unit tests in `src/` cover the token screen, rendering, axiom parsing and statement ids.
- The Docker image is checked in CI phase 2: it must answer `GET /health` on port 8090 with a read-only filesystem.

---

## 5. Testnet checks (before every release PR)

Use `scripts/ops.sh` for the steps below ([scripts/README.md](../scripts/README.md)). Run each command without `--execute` first.

- [ ] Deploy the vault from `development` to testnet: `scripts/ops.sh deploy --execute --account deployer`, then `configure --role guardian --execute --account guardian` and `configure --role agent --execute --account agent`.
- [ ] `scripts/ops.sh status` shows `config ok`, the agent balance and the vault id (`merc check-config`).
- [ ] Run for one hour: heartbeat, watchdog and switch schedules appear on HashScan.
- [ ] Simulated seller (`ops.sh sim-sell`) sells into the band; HCS shows card before fill.
- [ ] RFQ round trip with the test client agent; `fillQuote` succeeds; replayed nonce fails.
- [ ] Stop the agent; dead man's switch pulls the buy side after `deadManDelay`.
- [ ] Deposit and withdraw mHBAR through UCP checkout.
- [ ] Record transaction ids in the release PR as evidence.

### 5.1 Testnet stand-ins (issue 69)

Stader has no testnet deployment and the testnet HBARX/WHBAR pool is empty, so the run uses the stand-ins of [ADR 0037](adr/0037-testnet-stand-ins.md). Steps and settings: [scripts/README.md](../scripts/README.md#testnet-stand-ins). Run each command without `--execute` first.

| Step | Command | Proven now (no key) | Waits for a funded keystore |
|---|---|---|---|
| 1 | `ops.sh testnet-setup --step stader` | stand-in and token on the mock HTS; a dry run against the testnet RPC lists three transactions | the token id on HashScan |
| 2 | `ops.sh testnet-setup --step liquidity` | the calls and amounts, on call recorders | pool creation fee, WHBAR wrap and position mint accepted by SaucerSwap |
| 3 | `ops.sh testnet-setup --step env` | the env lines | the pool address read from the factory |
| 4 | `ops.sh topics --execute` | dry run, settings and key checks | five topic ids |
| 5 | `ops.sh sim-sell --amount N` | the `exactInputSingle` call data | the swap moves the pool price |
| 6 | vault `redeem`, then `completeWithdrawal` after the delay | one vault redeem through the stand-in on mocks | the same on the live HTS |

- [ ] Steps 1 to 3 give a pool with liquidity, and `deploy/.env` holds its lines.
- [ ] After `sim-sell`, the pool price is inside the buy band and the HCS card comes before the fill.
- [ ] A hedge redeems HBARX at the stand-in, and the HBAR arrives after `TESTNET_STADER_DELAY_SECS`.
- [ ] Record the transaction ids in the release PR.

### 5.2 Deploy and configure with cast (issue 73)

Forge runs every script call on a local EVM where 0x167 (HTS) and 0x16b (HSS) have no code. So forge sends only the libraries and the implementation, and `cast send` sends the proxy and the configure calls ([ADR 0039](adr/0039-hts-calls-go-out-with-cast.md)).

| Step | Proven now (no key) | Test | Waits for a funded keystore |
|---|---|---|---|
| Implementation deploy and proxy creation code | both run with nothing at 0x167 and 0x16b; the proxy creation reverts there, which is why cast sends it | `MercVault.Deploy.t.sol`: `test_forgePhasesRunWithNothingAtTheSystemContracts`, `test_proxyCreationNeedsHts` | the proxy on HashScan |
| Configure plans | the calls, their order, and the fee on `createShareToken` only; replayed on the mocks they give the old result | `MercVault.Deploy.t.sol`: `test_configure_plansTheGuardianCallsInOrder`, `test_configure_*` | `createShareToken` accepted with the real HTS fee |
| `ops.sh deploy` and `configure` | order forge then cast; a dry run sends nothing; `--execute` passes `--account` and never a private key; the implementation and proxy addresses come from receipts; a failed receipt stops the run | `scripts/tests/ops_test.sh` (stub `forge` and `cast`) | the same on the live relay |

- [ ] On testnet, `ops.sh deploy --execute` prints a proxy address, and `cast call $VAULT_ADDRESS "limits()"` returns the limits.
- [ ] The libraries linked into the implementation sit at the addresses forge guessed locally. Check this on the first live run.

---

## 6. Scenario → test map

| Scenario (from ARCHITECTURE and IDEA) | Test |
|---|---|
| Big seller hits the pool | `big_seller_tick_places_bands`, fork `SaucerBand.fork.t.sol` |
| A band crosses the pool price | `plan_caps_a_buy_band_at_the_pool_price`, `bands_that_cross_the_pool_price_do_not_trade`, `MercVault.BandSide.t.sol`, `cap_band_golden` |
| Assumption breaks (rate falls) | `MercVault.Safety.t.sol::test_watchdogTripsOnRateFall`, invariant rate |
| Agent dies | `MercVault.Safety.t.sol::test_deadManSwitchPulls`, testnet check |
| RFQ deal | `rfq_quote_matches_card`, `MercVault.Rfq.t.sol` |
| Replay a quote | `MercVault.Rfq.t.sol::test_revertsOnUsedNonce` |
| Model unsure | `second_look_runs_once`, `low_confidence_pulls_buy_side` |
| Proof fails | `lean_fail_retries_then_stops` |
| Out of budget | `budget_survival_skips_llm` |
| Depositor joins and leaves | `MercVault.Pooling.t.sol` (first deposit, cap, KYC), `MercVault.Books.t.sol` (profit fee, queue, wind-down), testnet check |
| Prompt injection in a feed | `merc-models/tests/injection.rs` (data stays fenced; no locked tool reachable) |
| Bad prompt file on SIGHUP | `merc-models/tests/prompts.rs::prompt_reload_keeps_old_on_error` |
| Stader stand-in mints and redeems on HTS (`testnet-demo`) | `TestnetStader.t.sol` (`test_stake_*`, `test_unStake_*`, `test_withdraw_*`) |
| Vault redeems through the stand-in | `TestnetStader.Vault.t.sol::test_vaultStakesRedeemsAndCollectsThroughTestnetStader` |
| Setup refuses other chains | `TestnetScripts.t.sol::test_everyStepRefusesAChainThatIsNotTestnet` |
| Operator commands are dry runs | `scripts/tests/ops_test.sh` (testnet-setup, sim-sell, topics cases) |
| Topics print env lines | `topics_*` in `agent/crates/merc/tests/cli.rs`, `topics_cmd::tests` |
| Budget modes and the paid-call cap | `merc-models/tests/budget.rs`, `merc-models/tests/x402.rs`, `merc-models/tests/clients.rs::survival_makes_no_model_call` |
| Jev on the Cloudflare REST API | `merc-models/tests/clients.rs`: `jev_sends_the_cloudflare_run_envelope`, `jev_triage_and_judge_read_the_documented_answers`, `jev_refuses_the_old_shapes_and_cloudflare_errors`; live: `jev_answers_on_cloudflare` (`--ignored`, needs `CF_ACCOUNT_ID` and `DECISION_API_KEY`) |
