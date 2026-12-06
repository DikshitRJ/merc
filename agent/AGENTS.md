# agent/

The Merc agent: a Rust Cargo workspace that builds one binary, `merc`.

## Public interface
- Binary `merc` with subcommands `run`, `migrate`, `check-config`, `tick --once`, `reembed`.
- HTTP on `API_BIND`: `/mcp`, `/a2a`, `/v1/*`, `/.well-known/*` ([docs/INTERFACES.md](../docs/INTERFACES.md)).

## Structure
| Crate | Owns |
|---|---|
| `merc-math` | pure integer math (no I/O, no floats, no other merc crate) |
| `merc-domain` | shared types and units |
| `merc-chain` | Hedera and EVM clients |
| `merc-store` | Postgres, history queries, pgvector |
| `merc-models` | LLM, decision model, embeddings, x402, prompt loader |
| `merc-tools` | tools with receipts; locked tools |
| `merc-graph` | tick and RFQ graphs |
| `merc-api` | MCP, A2A, read API, UCP |
| `merc` | binary: config, wiring, loops |

Dependency direction and rules: [docs/CODEBASE.md](../docs/CODEBASE.md#module-rules). Each crate with code has its own `AGENTS.md` in `crates/<name>/`.

## Rules
- Only the `merc` crate reads environment variables.
- Only Execute in `merc-graph` reaches locked tools.
- Every money function states units and rounding, and has golden tests from [docs/TOOLS.md](../docs/TOOLS.md).
- No `unwrap`, no `panic!`, no float math in money paths.
- New SQL goes in `merc-store` with a migration in `migrations/`.

## Test
```bash
cargo test --workspace --lib      # unit
cargo test --workspace --tests    # integration: needs Postgres and lean-checker (docs/TESTING.md)
```
`cargo check` needs `protoc` on PATH.

## Links
[ARCHITECTURE.md](../docs/ARCHITECTURE.md), [TOOLS.md](../docs/TOOLS.md), [MODELS.md](../docs/MODELS.md), ADRs [0003](../docs/adr/0003-rust-agent-on-rig-core.md), [0004](../docs/adr/0004-graph-flow-step-graph.md), [0007](../docs/adr/0007-tools-and-scaled-integer-math.md), [0009](../docs/adr/0009-postgres-pgvector-sqlx.md).
