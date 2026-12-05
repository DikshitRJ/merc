# merc-api

The RFQ desk front door: an MCP server at `/mcp`, an A2A endpoint at `/a2a` and the agent card. The read API and UCP arrive with M6.

## Public interface
- `router(desk, &ApiConfig)` returns an axum router. `desk` is any `merc_graph::Desk`.
- MCP tools: `request_quote`, `reply_quote`, `get_quote`, `get_status` (docs/INTERFACES.md §1). The server is stateless.
- A2A: `message/send` with a data part `rfq.request`, `rfq.reply` or `rfq.get`, and `tasks/get`. One RFQ is one task.
- Card: `GET /.well-known/agent-card.json`. It lists the `rfq` skill.

## Structure
| File | Role |
|---|---|
| `wire.rs` | parse inputs, call the desk, map errors (shared by MCP and A2A) |
| `mcp.rs` | rmcp tools |
| `a2a.rs` | JSON-RPC handler |
| `card.rs` | agent card |

## Rules
- Amounts and prices are decimal strings. Seller text is data and goes to the desk unchanged.
- An engine failure shows as `internal`; the detail goes to the log only.
- `ApiConfig.allowed_hosts` must list the public host name, or `/mcp` rejects the request.

## Test
```bash
cd agent && cargo test -p merc-api
```
The tests start the router on a local port with a fake `Desk` and call it with HTTP.

## Links
[docs/INTERFACES.md](../../../docs/INTERFACES.md)
