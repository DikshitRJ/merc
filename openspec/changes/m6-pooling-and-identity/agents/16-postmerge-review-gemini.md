# Post-merge code review of PR #34 (issue #16)

Reviewed PR #34 (`feat: Read API, UCP checkout and identity records`, merge commit `c1be1bf0c7674dccf41a48895cf3364a6af9f218`) against `docs/INTERFACES.md`, `docs/ARCHITECTURE.md`, `docs/CODEBASE.md`, `docs/TESTING.md`, `docs/adr/0032-read-api-gating-and-ucp-checkout.md`, and `openspec/changes/m6-pooling-and-identity/specs/`.

## Findings

### 1. [blocker] UCP checkout allows unauthenticated self-execution of `MercVault.deposit()` with Merc's operator HBAR
- **Location**: `agent/crates/merc-chain/src/schedule.rs:88-115`, `agent/crates/merc-api/src/ucp.rs:129-150`
- **What is wrong**: `HieroSchedule::schedule_deposit` builds a `ScheduleCreateTransaction` with `.payer_account_id(payer)` and `.wait_for_expiry(false)` and executes it via `self.client` (whose operator is `HEDERA_AGENT_ACCOUNT_ID`), without checking whether `payer` equals `self.client.get_operator_account_id()`. `UcpDeposits::checkout` also does not check `depositor` against the operator account id. Because Hedera records the `ScheduleCreate` signer as an existing signature on the scheduled transaction, setting `payer_account_id` to Merc's own operator account satisfies the sole required signature immediately.
- **Concrete failing scenario**: An unauthenticated caller sends `POST /ucp/checkout` (or calls MCP `deposit_checkout`) with `{"depositor": "<HEDERA_AGENT_ACCOUNT_ID>", "amount_hbar": "20000"}`. Hedera immediately executes `MercVault.deposit()` paid by Merc's operator account (spending `DEPOSIT_GAS = 600_000` gas even if KYC fails, or transferring 20,000 HBAR from Merc's operator account into the vault if the operator has KYC on mHBAR), violating ADR 0032 ("Merc pays only the create fee") and `agent/crates/merc-api/AGENTS.md` ("A checkout never sends HBAR").

### 2. [major] `from >= to` returns HTTP 500 `internal` instead of HTTP 400 `bad_input` on `/v1/decisions` and `/v1/fills`
- **Location**: `agent/crates/merc-api/src/read.rs:138-172`, `agent/crates/merc-api/src/store_reads.rs:38-41`, `agent/crates/merc-api/src/store_reads.rs:69-85`
- **What is wrong**: `parse_query` validates `from` and `to` individually as RFC 3339 timestamps but never checks `from < to`. `StoreReads::decisions` and `StoreReads::fills` pass the resulting `ReadQuery` to `Store::query_history`, which calls `HistoryQuery::validate()` (`agent/crates/merc-domain/src/history.rs:143-147`) and returns `Err(StoreError::Domain(DomainError::InvalidQuery("from must be before to")))`. `StoreReads::failed` maps all `StoreError` variants to `ApiError::Internal` (HTTP 500) instead of `ApiError::BadInput` (HTTP 400), violating `docs/INTERFACES.md:103`.
- **Concrete failing input**: `GET /v1/decisions?from=2026-12-02T00:00:00Z&to=2026-12-01T00:00:00Z` (or `from == to`, or the same on `/v1/fills`) after x402 payment returns HTTP `500` with `{"error": "internal", ...}` instead of HTTP `400` with `{"error": "bad_input", ...}`.

### 3. [major] x402 facilitator HTTP client has no request timeout
- **Location**: `agent/crates/merc-api/src/read.rs:395-397`
- **What is wrong**: `X402Middleware::try_new(&pay.facilitator_url)` constructs `FacilitatorClient::try_new` (`x402-axum-2.0.2/src/facilitator_client.rs:261-293`) with `reqwest::Client::new()` and `timeout: None`. Unlike `merc-chain` (`Timeouts`) and `merc-models` (`120s`), outbound `/supported`, `/verify`, and `/settle` requests to the facilitator have no timeout.
- **Concrete failing scenario**: If the configured facilitator stalls or drops packets without closing the TCP connection, every request to `/v1/books`, `/v1/decisions`, `/v1/fills`, `/v1/playbook`, or `/v1/brier` (including unpaid requests whose 402 path calls `facilitator.supported()`) hangs indefinitely instead of timing out.

### 4. [major] `X402Middleware` defaults to `settle_after_execution`, allowing `/v1/playbook` to spend Merc's USDC before settlement and enabling concurrent `/verify` races
- **Location**: `agent/crates/merc-api/src/read.rs:395-399`, `agent/crates/merc-api/src/store_reads.rs:87-98`
- **What is wrong**: `X402Middleware::try_new` leaves `settle_before_execution` as `false` (`x402-axum-2.0.2/src/layer.rs:148`). In `Paygate::handle_request_fallible` (`x402-axum-2.0.2/src/paygate.rs:562-591`), `/verify` checks the signature without consuming the authorization on-chain, the inner handler executes, and `/settle` runs only afterward and only if the handler returns `< 400`.
- **Concrete failing scenario**: Two concurrent `GET /v1/playbook?q=test` requests carrying the same signed payment authorization both pass `/verify` before either settles; both execute `StoreReads::playbook`, calling `self.embedder.embed(text)` and paying Cloudflare AI Gateway via `X402Payer` out of Merc's own USDC wallet/budget, while the second `/settle` fails. Similarly, if `embedder.embed` succeeds and `store.playbook_search` fails (500), `x402-axum` skips `/settle` (`paygate.rs:580`) and Merc absorbs the embedding cost. Calling `.settle_before_execution()` prevents handler execution until on-chain settlement succeeds.

### 5. [major] `UcpDeposits::checkout` returns HTTP 500 for `amount_hbar > i64::MAX` tinybars and accepts `"0.0.0"` as a depositor id
- **Location**: `agent/crates/merc-api/src/ucp.rs:130-150`, `agent/crates/merc-api/src/ucp.rs:186-192`, `agent/crates/merc-chain/src/schedule.rs:92-93`
- **What is wrong**: `parse_hbar` parses `amount_hbar` as `u128` and `UcpDeposits::checkout` checks only `tinybars <= limits.deposit_cap.get()`. However, `HieroSchedule::schedule_deposit` converts `amount.get()` with `i64::try_from(amount.get()).map_err(|_| ChainError::InvalidInput("deposit amount"))?`, and `UcpDeposits::checkout` maps every `ChainError` (including `InvalidInput`) through `internal(&e)` to `ApiError::Internal` (HTTP 500). In addition, `valid_account` accepts `"0.0.0"`, which is not a valid Hedera payer account.
- **Concrete failing input**: When `deposit_cap` exceeds `i64::MAX` (e.g., `u128::MAX / 4` in `agent/crates/merc/src/demo.rs:72`, or a large `uint256` cap), `POST /ucp/checkout` with `{"depositor": "0.0.1234", "amount_hbar": "100000000000"}` (`10^19` tinybars > `i64::MAX`) passes `checkout` validation and returns HTTP `500` `internal` in live mode instead of `400` `bad_input`. Sending `{"depositor": "0.0.0", "amount_hbar": "100"}` passes `valid_account` and triggers an unnecessary chain call that fails with `INVALID_PAYER_ACCOUNT_ID` -> HTTP `500`.

### 6. [minor] Unauthenticated `POST /ucp/checkout` / `deposit_checkout` has no rate limit or remaining-cap check against `nav()`
- **Location**: `agent/crates/merc-api/src/ucp.rs:129-159`
- **What is wrong**: While ADR 0032 accepts creating a second schedule for the same depositor, `POST /ucp/checkout` and MCP `deposit_checkout` are unauthenticated and unthrottled while causing Merc's operator to pay a Hedera `ScheduleCreate` transaction fee per call. Furthermore, `checkout` checks only `tinybars > limits.deposit_cap` without checking whether existing outside deposits plus `tinybars` already exceed `deposit_cap`.
- **Concrete failing scenario**: When `deposit_cap` is `50000` HBAR and the vault already holds `49000` HBAR of deposits, an unauthenticated caller can repeatedly submit `POST /ucp/checkout` with `{"depositor": "0.0.1234", "amount_hbar": "50000"}`, forcing Merc to pay `ScheduleCreate` fees for schedules guaranteed to revert on-chain with `DepositNotAllowed`.

### 7. [minor] Unbounded `page` parameter permits large Postgres `OFFSET` scan DoS
- **Location**: `agent/crates/merc-api/src/read.rs:132`, `agent/crates/merc-api/src/read.rs:169`, `agent/crates/merc-store/src/history.rs:94`, `agent/crates/merc-store/src/history.rs:167`
- **What is wrong**: `parse_query` accepts any `u32` for `page` (up to `u32::MAX`) without an upper bound. `HistoryQuery::offset()` (`agent/crates/merc-domain/src/history.rs:160`) computes `(self.page as u64).saturating_mul(self.limit as u64)`, which fits in `i64` and is passed straight to `OFFSET` in Postgres.
- **Concrete failing input**: `GET /v1/decisions?page=4294967295&limit=50` executes `LIMIT 50 OFFSET 214748364750` in Postgres.

### 8. [minor] Unbounded `q` length on `GET /v1/playbook?q=...`
- **Location**: `agent/crates/merc-api/src/read.rs:242-251`
- **What is wrong**: `playbook` checks only `!text.trim().is_empty()` and imposes no maximum byte or character length on `q` before forwarding it to `self.embedder.embed(text.trim())`.
- **Concrete failing input**: `GET /v1/playbook?q=<megabyte string>` forwards an oversized input to the Cloudflare embedding endpoint instead of rejecting it with `400` `bad_input`.

### 9. [minor] `API_ALLOWED_HOSTS` with only commas/whitespace silently disables `/mcp` host allow-list
- **Location**: `agent/crates/merc/src/settings.rs:262-267`, `agent/crates/merc-api/src/lib.rs:79`
- **What is wrong**: `Settings::from_lookup` splits `API_ALLOWED_HOSTS` on `,` and filters empty segments, so an input such as `API_ALLOWED_HOSTS=","` produces an empty `Vec<String>`. In `rmcp` (`rmcp-3.12.1/src/transport/streamable_http_server/tower.rs:1101-1104`), `host_is_allowed` returns `true` for all `Host` headers when `allowed_hosts.is_empty()`.
- **Concrete failing input**: Setting `API_ALLOWED_HOSTS=","` disables the DNS rebinding protection on `/mcp` instead of rejecting the configuration or preserving defaults.

### 10. [minor] `Identity::host()` includes port/query in UAID `domain=`, and `uaid()` emits `uid=0` before registration
- **Location**: `agent/crates/merc-chain/src/identity.rs:68-74`, `agent/crates/merc-chain/src/identity.rs:225-231`
- **What is wrong**: `Identity::host()` strips only `scheme://` and `/path`, keeping `:port` (or `?query`/`#fragment` if no path slash precedes it). With the default `API_PUBLIC_URL=http://localhost:8080`, `uaid()` emits `;domain=localhost:8080`. Additionally, when `agent_id` is `None`, `uaid()` falls back to `id.agent_id.unwrap_or(0)`, emitting `uid=0` (a valid ERC-721 token id) even though `registrations` is empty.
- **Concrete failing input**: Running `merc --demo identity print` with default `API_PUBLIC_URL=http://localhost:8080` and unset `ERC8004_AGENT_ID` outputs `uaid:aid:...;uid=0;registry=erc8004;proto=a2a;nativeId=merc.eth;domain=localhost:8080`.

### 11. [minor] OpenAPI `/v1/decisions` omits `label`, and malformed query types return plain-text 400
- **Location**: `agent/crates/merc-api/src/read.rs:209-245`, `agent/crates/merc-api/src/read.rs:301-316`
- **What is wrong**: `doc_decisions` omits the `label` query parameter even though `docs/INTERFACES.md:97` specifies it and `StoreReads::decisions` (`agent/crates/merc-api/src/store_reads.rs:47-48`) filters by `q.label`. Also, `Query(params): Query<Params>` fails deserialization on non-integer `limit`/`page` before reaching the handler, returning Axum's plain-text `400` rather than JSON `{"error": "bad_input"}` as required by `docs/INTERFACES.md:103`.
- **Concrete failing input**: `GET /openapi.json` lacks `label` under `/v1/decisions` parameters; `GET /v1/decisions?limit=abc` (with payment) returns plain text `Failed to deserialize query string: ...` instead of `{"error": "bad_input"}`.

### 12. [minor] Zero test coverage for `StoreReads` and `IdentityClient`, plus duplicate ADR number `0032`
- **Location**: `agent/crates/merc-api/src/store_reads.rs`, `agent/crates/merc-chain/src/identity.rs:299-410`, `docs/adr/README.md:38-39`
- **What is wrong**: `agent/crates/merc-api/tests/read_ucp.rs` exercises only `FakeReads`, leaving all five `StoreReads` methods untested against Postgres (which allowed defect #2 to ship). `IdentityClient::set_ens_records` and `IdentityClient::register_agent` have no mock-RPC tests (unlike `AlloyVault`). In addition, `docs/adr/0032-read-api-gating-and-ucp-checkout.md` reuses ADR number `0032`, which is already used by `docs/adr/0032-dead-shares-and-entry-shares.md`.
- **Concrete failing scenario**: Running `cargo test -p merc-api` passes without ever executing `StoreReads::books`, `decisions`, `fills`, `playbook`, or `brier`.

Counts: 1 blocker, 4 major, 7 minor

## Orchestrator notes

Checked by fix41 (issue #41) against the code at `68192c2`. Every finding is a real defect or a gap, with two parts that are not changed:

- 1 blocker, fixed. `HieroSchedule` refuses the operator account as payer (`refuse_operator`), and the checkout maps the refusal to `bad_input`. Tests: `checkout_refuses_the_operator_account_as_payer`, `a_schedule_with_the_operator_as_payer_is_refused`.
- 2 fixed. `parse_query` refuses `from >= to`, and `StoreReads` maps a domain `InvalidQuery` to `bad_input`.
- 3 fixed. The facilitator client has a 15 second timeout.
- 4 fixed for `/v1/playbook` only, the one route that costs Merc money. It settles before the handler runs. The other routes keep settle after, so a failed call is not charged.
- 5 fixed. The checkout refuses an amount above `i64::MAX` tinybars, the account `0.0.0`, and maps a chain `InvalidInput` to `bad_input`.
- 6 fixed in part. The checkout refuses an amount that does not fit in the room left under the cap. Not a bug: no rate limit. ADR 0032 accepts that Merc pays the create fee, and a rate limit belongs to the host in front of the API.
- 7, 8 fixed (`page` up to 10000, `q` up to 512 characters). 9 was fixed on development by PR #36 (an empty `API_ALLOWED_HOSTS` is a config error, and the router falls back to the loopback hosts).
- 10 fixed. `domain=` is the bare host, and an unregistered agent has no `uid=`.
- 11 fixed. `label` is in the OpenAPI document, and a query string that does not parse gives the JSON `bad_input`.
- 12 partly. The duplicate ADR number is fixed (ADR 0033). Not changed: tests of `StoreReads` on Postgres and of `IdentityClient` on a mock RPC. They need a database and an RPC harness and are a test gap, not a defect. The bug they would have caught (2) has unit and mapping tests.
