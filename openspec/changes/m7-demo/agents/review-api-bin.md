### [major] The request limits do not cover the read API, the UCP checkout or the free routes
- Where: agent/crates/merc-api/src/lib.rs:140-142 (layer) and 179-181 (merge)
- What is wrong: `bounded` (the in-flight limit and the 504 timeout) is added with `.layer` inside `desk_router`. A `Router::layer` call wraps only the routes added before it. `app` then merges `read::routes` and `ucp::routes` and adds the registration route after that call. None of these routes run under `max_in_flight` or `request_timeout`. The doc of `ApiConfig` and `router` says every route runs under the limits.
- Failing case: A client opens many parallel `POST /ucp/checkout` calls. Each call is free, runs two or three chain reads and then a `ScheduleCreate` that Merc pays for. No call gets a 503, and a call that stalls on the chain RPC never gets a 504. The same holds for `GET /v1/status`, which calls the desk and the chain for each unpaid request. The paid routes also run without a timeout, apart from the 15 second facilitator limit.

### [major] The UCP checkout is free, has no rate limit and makes Merc pay a fee per call
- Where: agent/crates/merc-api/src/ucp.rs:132-176, agent/crates/merc-api/src/mcp.rs:103-111
- What is wrong: `checkout` needs no payment and no proof of the depositor. Each accepted call creates a Hedera schedule, and the operator account (Merc) pays the create fee (ADR 0032, "Merc pays only the create fee"). Nothing limits calls per depositor, per IP or per time. A second call for the same depositor makes a second schedule (ADR consequence), so there is no de-duplication. The limit in `bounded` does not cover this route (see the finding above), and MCP calls hold the `/mcp` permit only while the call runs.
- Failing case: A script posts `{"depositor":"0.0.1234","amount_hbar":"1"}` in a loop. Every call passes the cap checks and creates a schedule. Merc's HBAR drains by one create fee per call until the operator account is empty, and the tick loop and heartbeat then fail.

### [minor] An empty or bad `READ_API_PAY_TO` is found only after the tick loop has started, and it cancels a running tick
- Where: agent/crates/merc/src/runner.rs:270-276 and 307-309, agent/crates/merc/src/settings.rs:281-287
- What is wrong: `READ_API_PAY_TO` defaults to the empty string, and `check-config` does not check it (the comment says so). `merc_api::app` returns `BuildError::PayTo` only when `serve_desk` runs. In `tokio::try_join!` the first future (`tick_loop`) is polled first and starts a tick. `serve_desk` then fails in the same poll. `try_join` drops the tick future at its first pending await.
- Failing case: `merc run` with `READ_API_PAY_TO` unset. The process starts a paid model call or a chain read, then exits with "cannot build the public server". `merc check-config` printed "config ok" before. A bad `X402_FACILITATOR_URL` and a bad `API_PUBLIC_URL` fail the same way.

### [minor] No signal handling and no graceful shutdown
- Where: agent/crates/merc/src/runner.rs:270-277 and 314-316
- What is wrong: `axum::serve` runs without `with_graceful_shutdown`, and nothing handles SIGTERM or SIGINT. The three loops are joined with `try_join!`. The only signal code is the SIGHUP prompt reload. A SIGTERM from the container runtime ends the process at once.
- Failing case: `docker stop` during a tick that has sent a vault transaction or a paid x402 call. The process dies before the tick result, the payment log and the in-flight HTTP replies are written. A schedule or an RFQ reply that was half done is lost to the caller.

### [minor] The Host allow-list accepts the loopback names only by default and misses `::1`
- Where: agent/crates/merc-api/src/lib.rs:73-75, agent/crates/merc/src/settings.rs:262-267
- What is wrong: `API_ALLOWED_HOSTS` defaults to `localhost,127.0.0.1`, and the public host from `API_PUBLIC_URL` is not added. A deployment that sets `API_PUBLIC_URL=https://merc.example` and leaves `API_ALLOWED_HOSTS` alone answers 403 on `/mcp` for every real client. The same list also lacks `::1`, which rmcp allows by default, so a local client that uses `[::1]` is refused. The check covers `/mcp` only: `/a2a`, `/v1/*` and `/ucp/*` have no Host check.
- Failing case: Production start with `API_PUBLIC_URL=https://merc.example` and no `API_ALLOWED_HOSTS`. `GET /.well-known/agent-card.json` advertises `https://merc.example/mcp`, and a POST to it gets 403 from the rmcp host guard.

### [minor] Tick and heartbeat intervals of 0 and unknown network names are accepted
- Where: agent/crates/merc/src/settings.rs:257-258 and 307-308
- What is wrong: `TICK_SECS` and `HEARTBEAT_SECS` take any `u64` including 0. `tick_loop` and `heartbeat_loop` then call the engine in a tight loop with no sleep. `HEDERA_NETWORK` is not checked: any value except `mainnet` gives chain id 296, so `HEDERA_NETWORK=Mainnet` or `mainet` signs quotes with the testnet chain id while the other clients receive the typo.
- Failing case: `TICK_SECS=0` makes back-to-back ticks that each spend on x402 model calls until the daily budget stops them. `HEDERA_NETWORK=Mainnet` gives chain id 296 in every signed quote, so the vault rejects each quote on mainnet.

### [minor] `merc identity publish --register` registers again when `ERC8004_AGENT_ID` is already set
- Where: agent/crates/merc/src/identity_cmd.rs:117-141
- What is wrong: `register` never looks at `settings.identity.agent_id`. The settings already hold the agent id once the agent is registered. A second run with `--confirm` sends another transaction and mints a second identity NFT.
- Failing case: The human runs `merc identity publish --register --confirm` twice (for example after a retry). Two agent ids exist and the registration file points to the old one.

### [minor] The MCP `get_status` tool omits the share price that INTERFACES.md lists
- Where: agent/crates/merc-api/src/wire.rs:150-167, agent/crates/merc-api/src/mcp.rs:86-92, docs/INTERFACES.md §1
- What is wrong: The doc says `get_status` returns "mode, tokens quoted, current bands, NAV, share price". `wire::status` returns mode, tokens, rates and nav only. Only `/v1/status` adds `share_price`.
- Failing case: An MCP client reads `get_status` and finds no `share_price` field.

### [minor] Body-parse errors on `/a2a` and `/ucp/checkout` are plain text, not the documented JSON
- Where: agent/crates/merc-api/src/a2a.rs:30-33, agent/crates/merc-api/src/ucp.rs:311-314
- What is wrong: Both handlers take `Json<...>` as a plain extractor. A bad body or a missing `Content-Type` gets axum's text rejection (415 or 422). The read routes were fixed to return `{"error":"bad_input"}`, and A2A clients expect a JSON-RPC error (-32700 or -32600).
- Failing case: `POST /a2a` with body `not json` returns a plain text 400 or 415. `POST /ucp/checkout` without `Content-Type: application/json` returns plain text 415.

Counts: 0 blocker, 2 major, 7 minor

## Orchestrator notes
- All nine findings were real and are fixed. Tests: the_in_flight_limit_covers_the_checkout_and_the_read_routes, the_time_limit_covers_the_checkout, a_depositor_with_an_open_schedule_cannot_start_another, the_hourly_checkout_limit_stops_a_flood_from_many_accounts, bad_bodies_get_json_errors, mcp_get_status_has_the_share_price and the_public_host_is_allowed_and_zero_intervals_are_refused.
- The 504 and 503 tests were written after the fix, so they were not seen failing first.
- Graceful shutdown: the loops stop between ticks and the server drains on SIGINT or SIGTERM. No test covers it.
- The checkout limits are in memory only and are per process.
