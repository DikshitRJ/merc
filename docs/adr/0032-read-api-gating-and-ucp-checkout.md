# 0032. Read API gating and UCP checkout

- Date: 2026-12-05
- Status: Accepted

## Context

- Other agents pay for reads with x402 and pool HBAR through a UCP checkout (docs/INTERFACES.md §3 and §4).
- The checkout must not move a depositor's HBAR without their signature.
- `merc-api` needs the chain (schedules), the models (embedder) and the math (Brier score). The dependency rules say a new crate edge needs an ADR.

## Decision

- Every paid route carries the `x402-axum` layer (V2 exact scheme, USDC). The facilitator client has a 15 second timeout. `/v1/playbook` settles before the handler runs, because it spends Merc's USDC on an embedding call. `/v1/status` and `/openapi.json` are free. A test fails if an unpaid call reaches a handler.
- The read data comes through a `Reads` trait. `StoreReads` answers it with the existing typed queries of `merc-store`. No new SQL.
- The checkout is `ScheduleCreate` of `MercVault.deposit()` with the depositor as payer and a 10-minute expiry (`DepositScheduler` in `merc-chain`). The depositor signs it. Merc pays only the create fee.
- The checkout checks the account id, the amount (positive, at most 8 decimals, at most 2^63 - 1 tinybars) and the deposit cap, also the room that is left under it, before it calls the chain. `HieroSchedule` refuses the operator account as payer: the operator signs the create, and Hedera counts that signature on the schedule, so the deposit would run at once with Merc's HBAR.
- `merc-api` gains the edges to `merc-chain`, `merc-models` and `merc-math`. The chain edge carries the scheduler. The other two carry the embedder and `brier`.
- Identity records are pure builders in `merc-chain::identity`. Only the human sends them, with `merc identity publish --confirm`.
- The UCP manifest has Merc's own shape until a stable UCP schema is pinned.

## Consequences

- The paid success path needs a real facilitator. Tests prove the 402 gate only. A testnet run must prove a paid read.
- The UAID uses SHA-384 over canonical JSON. Check it against the HOL registry broker before listing.
- Paid MCP reads, transaction ids in `/v1/books`, fill markouts, the signed ENS consent and the daily stats refresh are not built.
- The checkout is free and Merc pays each create fee, so `UcpDeposits` rations it: one open schedule for each depositor (10 minutes) and 120 checkouts an hour for all depositors. Both limits live in memory and reset when the process restarts. A caller over a limit gets 429 `rate_limited`.
- The request limits (`max_in_flight`, `request_timeout`) wrap the merged router, so the read API and the checkout run under them too.
