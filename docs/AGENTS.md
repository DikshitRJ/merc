# Agents guide

Commands and rules for coding agents working in this repo. Humans can use it as a quick reference.

This file is about agents that write code. The Merc trading agent itself is described in [ARCHITECTURE.md](ARCHITECTURE.md).

---

## Read first

| Task | Read |
|---|---|
| Any task | [CODEBASE.md](CODEBASE.md), [CONTRIBUTING.md](CONTRIBUTING.md) |
| Math or tools | [TOOLS.md](TOOLS.md) (units, rounding, golden values) |
| Graph, steps, state | [ARCHITECTURE.md](ARCHITECTURE.md) |
| Prompts, models, x402 | [MODELS.md](MODELS.md), `prompts/README.md` |
| Contract | [contracts/MercVault.md](contracts/MercVault.md), [contracts/ABI.md](contracts/ABI.md) |
| Lean | [PROOFS.md](PROOFS.md) |
| MCP, A2A, read API | [INTERFACES.md](INTERFACES.md) |
| Why something is the way it is | [adr/](adr/README.md) |
| DeFi terms | [IDEA.md §31](IDEA.md#31-glossary) |

---

## Commands

```bash
# setup (once)
rustup show                              # installs 1.99.0 from agent/rust-toolchain.toml
cp deploy/.env.example deploy/.env       # then fill in keys (never commit it)
cd contracts && forge install            # submodules

# Rust
cd agent
cargo check --workspace                  # needs protoc on PATH (hiero-sdk)
cargo fmt --all
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
cargo run -p merc -- --demo tick --once   # one tick with fake chain and models (needs DATABASE_URL)
cargo run -p merc -- check-config --offline

# Solidity
cd contracts
forge fmt && forge build --sizes
forge test --no-match-path 'test/fork/*'
npx solhint 'src/**/*.sol'

# Lean
cd proofs && lake build

# Stack (tunnel when deploy/.env.tunnel exists, else API on 127.0.0.1:8080)
scripts/ops.sh run --execute
```

---

## Rules

Do:
- Write the failing test first. Keep each change to one concern.
- Put numbers in `merc-math`, queries in `merc-store`, prompts in `prompts/`, settings in `.env.example`.
- Update the matching doc and, for a design change, add an ADR in the same PR.
- Use scaled integers and the rounding rules in TOOLS.md. Copy golden values into tests.
- Regenerate ABI.md tables after any change to `IMercVault.sol`.
- Run the local gate ([CONTRIBUTING.md §10](CONTRIBUTING.md#10-formatting-and-linting)) before you push.

Do not:
- Commit `deploy/.env`, keys or `.claude/settings.local.json`.
- Send a mainnet transaction, change limits or upgrade the vault without the human's go-ahead.
- Expose a locked tool (`set_bands`, `pull_buy_side`, `sign_quote`, `redeem`, `mint_at_value`, `post_hcs`, `heartbeat`) to a model or list it in `prompts/tools/scopes.json`.
- Let a model write SQL, Solidity calls or Lean statements.
- Use floats in money paths, `unwrap` outside tests, or revert strings in Solidity.
- Weaken a Lean statement to make it compile, or add `sorry`.
- Push to `main` or `development`, squash merges, or force-push shared branches.

---

## Where things go

| Change | Files |
|---|---|
| New formula | `merc-math` + golden test + TOOLS.md |
| New tool | `merc-tools` + `prompts/tools/scopes.json` + TOOLS.md |
| New step or edge | `merc-graph` + ARCHITECTURE.md (flowchart and step table) |
| New prompt or skill | `prompts/` + MODELS.md if the format changes |
| New contract function | `IMercVault.sol` (NatSpec) + `MercVault.sol` + tests + MercVault.md + ABI.md |
| New theorem | `proofs/Merc/` + checker template + PROOFS.md |
| New setting | `deploy/.env.example` + config struct in `merc` |
| New feed | `config/feeds.json` |
| New table | `agent/migrations/NNNN_*.sql` + ARCHITECTURE.md ER diagram |