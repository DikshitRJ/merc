# Review of PR #44 (`fix: Fix post-merge review findings in #34 and #35`)

Reviewed PR #44 on branch `fix/41-fix-post-merge-review-findings-in-34-and` (HEAD `c309778`) against `openspec/changes/m6-pooling-and-identity/agents/16-postmerge-review-gemini.md`, `openspec/changes/m6-pooling-and-identity/agents/33-postmerge-review-gemini.md`, `docs/INTERFACES.md`, `docs/contracts/MercVault.md`, and `docs/adr/0032-read-api-gating-and-ucp-checkout.md` / `0033-dead-shares-and-entry-shares.md`.

## Verification of fixes and rejections

- **PR #34 findings (`16-postmerge-review-gemini.md`)**:
  - **#1 (blocker, operator as payer)**: Fixed in `agent/crates/merc-chain/src/schedule.rs` (`refuse_operator`), `agent/crates/merc-api/src/ucp.rs` (`schedule_failed`), and `agent/crates/merc-chain/src/fake.rs` (`with_operator`), with tests `the_operator_cannot_be_the_payer`, `a_schedule_with_the_operator_as_payer_is_refused`, and `checkout_refuses_the_operator_account_as_payer`.
  - **#2 (major, `from >= to`)**: Fixed in `agent/crates/merc-api/src/read.rs` (`parse_query`) and `agent/crates/merc-api/src/store_reads.rs` (`failed` mapping `DomainError::InvalidQuery` to `ApiError::BadInput`), with unit tests in both modules.
  - **#3 (major, facilitator timeout)**: Fixed in `agent/crates/merc-api/src/read.rs` (`FacilitatorClient::try_from(...).with_timeout(FACILITATOR_TIMEOUT)`, 15s). Verified in `x402-axum-2.0.2/src/facilitator_client.rs` that `timeout` applies to `get_json` and `post_json` (`/supported`, `/verify`, `/settle`).
  - **#4 (major, `/v1/playbook` settle timing)**: Fixed for `/v1/playbook` via `x402.settle_before_execution()` in `agent/crates/merc-api/src/read.rs`. Keeping settle-after on the DB-only routes (`/v1/books`, `/v1/decisions`, `/v1/fills`, `/v1/brier`) is rightly scoped so failed requests are not charged while Merc's outbound embedding spend is protected.
  - **#5 (major, `i64::MAX` tinybars and `0.0.0`)**: Fixed in `agent/crates/merc-api/src/ucp.rs` (`i64::try_from(tinybars)`, `valid_account` rejecting `num == 0`, and `schedule_failed`), covered by `checkout_refuses_a_zero_account_and_an_amount_beyond_i64` and `account_ids_are_three_numbers`.
  - **#6 (minor, remaining cap and rate limit)**: Remaining-cap check against `nav()` fixed in `agent/crates/merc-api/src/ucp.rs` (`nav.get().saturating_add(tinybars) > limits.deposit_cap.get()`), covered by `checkout_refuses_an_amount_that_leaves_no_room_under_the_cap`. Omitting per-caller rate limiting in the API is rightly rejected as belonging to the front-end proxy/host.
  - **#7, #8 (minor, `page` and `q` bounds)**: Fixed in `agent/crates/merc-api/src/read.rs` (`MAX_PAGE = 10_000`, `MAX_QUERY_CHARS = 512`), with unit coverage for `MAX_PAGE`.
  - **#9 (minor, `API_ALLOWED_HOSTS`)**: Already fixed on `development` (`agent/crates/merc/src/settings.rs` and `agent/crates/merc-api/src/lib.rs`); `deploy/.env.example` comment updated.
  - **#10 (minor, UAID `domain=` and `uid=`)**: Fixed in `agent/crates/merc-chain/src/identity.rs`, covered by `the_uaid_domain_is_the_bare_host` and `an_unregistered_agent_has_no_uid_in_its_uaid`.
  - **#11 (minor, OpenAPI `label` and JSON `400` on malformed query)**: Fixed in `agent/crates/merc-api/src/read.rs` (`doc_decisions` `label` param, `query_params` mapping `QueryRejection` to `ApiError::BadInput` across `books`, `decisions`, `fills`, `playbook`), covered by `a_malformed_query_string_is_bad_input_not_plain_text`.
  - **#12 (minor, duplicate ADR `0032` and `StoreReads`/`IdentityClient` tests)**: Duplicate ADR fixed (renumbered to `docs/adr/0033-dead-shares-and-entry-shares.md` with references updated). Deferring live Postgres/RPC tests for `StoreReads` and `IdentityClient` matches `agent/crates/merc-api/AGENTS.md` and `agent/crates/merc-chain/AGENTS.md` while query-error mapping is unit-tested.
- **PR #35 findings (`33-postmerge-review-gemini.md`)**:
  - **#1 (major, phantom `entryShares`)**: Fixed in `contracts/src/libraries/Pooling.sol:173-177` by clamping `kept` to `IERC20(token).balanceOf(depositor) + s.lockedShares[depositor]` before `Nav.blendEntry` and adding `shares`, covered by `test_settle_sharesTransferredAwayLeaveNoPhantomEntryPrice` in `contracts/test/unit/MercVault.Books.t.sol`. The residual out-then-in HTS transfer roundtrip without an intervening `deposit()` cannot be observed on-chain without HTS transfer callbacks and is documented in `docs/adr/0033-dead-shares-and-entry-shares.md`.
  - **#2, #3, #4 (minor, ADR numbering, `docs/contracts/MercVault.md` diagram/layout table, `vault-pooling` spec)**: All fixed and consistent with the implementation.

## Checks run

- `scripts/verify.sh`: passed (`cargo fmt`, `cargo clippy --workspace --all-targets --locked -- -D warnings`, `cargo doc`, `cargo test --workspace --lib --locked`, `cargo deny check -s`, `forge fmt --check`, `forge build --sizes`, `forge test --no-match-path 'test/fork/**'` with 223 passed, 0 failed, 1 skipped `test_validate_ozUpgradeSafety` due to multiple incremental `out/build-info` files, `solhint`).
- `cargo test -p merc-api --locked`: 9 unit tests, 6 `desk` integration tests, and 11 `read_ucp` integration tests passed.
- `cargo test -p merc-chain --locked`: 27 unit tests passed (2 ignored testnet tests), 4 `mirror` tests and 3 `vault` tests passed.

## Defects

None.

Counts: 0 blocker, 0 major, 0 minor
