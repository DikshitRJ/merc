# merc-api

The public front door of Merc: the RFQ desk (MCP at `/mcp`, A2A at `/a2a`), the x402-gated read API, the UCP deposit checkout, the agent card and the registration file.

## Public interface
- `app(Services, &ApiConfig, &PayConfig)` returns the full axum router. `Services` holds the desk (any `merc_graph::Desk`), `reads` (any `Reads`), `deposits` (any `Deposits`) and the registration JSON. It fails with `BuildError` for a bad facilitator URL, pay-to address, price or public URL.
- `router(desk, &ApiConfig)` builds the RFQ desk only. Its deposit tools answer `unavailable`.
- MCP tools: `request_quote`, `reply_quote`, `get_quote`, `get_status`, `deposit_offer`, `deposit_checkout` (docs/INTERFACES.md §1). The server is stateless.
- A2A: `message/send` with a data part `rfq.request`, `rfq.reply` or `rfq.get`, and `tasks/get`. One RFQ is one task.
- Read API: `/v1/books`, `/v1/decisions`, `/v1/fills`, `/v1/playbook`, `/v1/brier` behind x402. `/v1/status` and `/openapi.json` are free.
- UCP: `GET /.well-known/ucp`, `POST /ucp/checkout`. `UcpDeposits<C>` answers them from a chain client (`VaultReader + DepositScheduler`).
- `StoreReads<E>` answers `Reads` from Postgres with the typed queries of `merc-store`.
- Files: `/.well-known/agent-card.json` (skills `rfq`, `deposit`) and `/.well-known/agent-registration.json`.

## Structure
| File | Role |
|---|---|
| `wire.rs` | parse inputs, call the desk, map errors (shared by MCP and A2A) |
| `mcp.rs` | rmcp tools |
| `a2a.rs` | JSON-RPC handler |
| `card.rs` | agent card |
| `read.rs` | `Reads` trait, query parsing, x402 layer, `OpenAPI` document, read routes |
| `store_reads.rs` | `StoreReads`: the read routes on Postgres |
| `ucp.rs` | `Deposits` trait, offer, checkout, amount parsing, UCP routes |

## Rules
- Amounts and prices are decimal strings. Seller text is data and goes to the desk unchanged.
- An engine or chain failure shows as `internal`; the detail goes to the log only.
- A paid route must sit behind the x402 layer. A test fails if an unpaid call reaches a handler. Add every new paid route to `every_paid_route_is_gated`.
- Every route of `app` runs under `limited` (in-flight and time limits). Add new routes before that wrap.
- The checkout allows one open schedule for each depositor and 120 an hour in total (`rate_limited`, 429), because Merc pays the create fee.
- A checkout never sends HBAR. It creates a schedule with the depositor as payer. The depositor signs it.
- The checkout refuses a bad account id, the operator account, a zero amount, more than 8 decimals, an amount above 2^63 - 1 tinybars and an amount that does not fit under the deposit cap, all before it calls the chain. A chain `InvalidInput` is `bad_input`, not `internal`.
- A paid route that costs Merc money settles before its handler runs (`settle_before_execution`). The facilitator client keeps its timeout.
- A query the caller can get wrong is `bad_input`: `from` before `to`, `page` up to 10000, `q` up to 512 characters, and a query string that does not parse.
- `ApiConfig.allowed_hosts` must list the public host name, or `/mcp` rejects the request. An empty list falls back to the loopback hosts. It never switches the Host check off.
- Every desk route runs under `request_timeout` (504) and `max_in_flight` (503).
- `StoreReads` calls only existing store queries. A new query goes into `merc-store` first.

## Test
```bash
cd agent && cargo test -p merc-api
```
`tests/desk.rs` runs the RFQ desk with a fake `Desk`. `tests/read_ucp.rs` runs the whole app with a fake desk, fake reads and `FakeChain`, over HTTP. The facilitator URL points to a closed port, so no payment verifies. The paid success path and `StoreReads` need a facilitator and Postgres, so CI covers them later.

## Links
[docs/INTERFACES.md](../../../docs/INTERFACES.md), [ADR 0032](../../../docs/adr/0032-read-api-gating-and-ucp-checkout.md).
