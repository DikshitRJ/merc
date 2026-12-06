# Merc

Merc is an AI market maker for liquid staking tokens on Hedera (HBARX and xSAUCE).

- When someone sells HBARX on a pool below its redemption value, Merc buys it and redeems it with the issuer for the full value.
- Models judge whether the redemption value will hold. Tools compute every number. Lean 4 proves every trade profits if that judgment holds. A Hedera smart contract holds the money and enforces the limits.
- Every judgment is posted to Hedera Consensus Service before money moves, so anyone can score it.

New to DeFi? Read [docs/IDEA.md](docs/IDEA.md) first. It explains every concept from zero.

```mermaid
flowchart LR
    S["Seller dumps HBARX<br/>below its value"] --> B["Merc's buy band<br/>on SaucerSwap"]
    B --> V["MercVault<br/>holds HBARX"]
    V --> R["Stader redeems<br/>at full value"]
    R --> P["Profit = value − price paid"]
    A["Merc agent<br/>models + tools + Lean"] -- "sets bands,<br/>posts reasoning to HCS" --> B
```

---

## How it works

| Part | Does | Docs |
|---|---|---|
| Agent (`agent/`, Rust) | Every 45 s: observe, triage, investigate, judge, plan, prove, guard, commit, execute, learn | [ARCHITECTURE.md](docs/ARCHITECTURE.md) |
| Models (Cloudflare AI Gateway) | LLM gathers evidence and plans; decision model gives probabilities | [MODELS.md](docs/MODELS.md) |
| Tools | Exact integer math with receipts | [TOOLS.md](docs/TOOLS.md) |
| Proofs (`proofs/`, Lean 4) | "No proof, no quote" | [PROOFS.md](docs/PROOFS.md) |
| Vault (`contracts/`, Solidity on Hedera) | Holds funds, enforces limits, runs the watchdog and dead man's switch | [MercVault.md](docs/contracts/MercVault.md), [ABI.md](docs/contracts/ABI.md) |
| Interfaces | RFQ desk (MCP, A2A), x402 read API, mHBAR deposits (UCP) | [INTERFACES.md](docs/INTERFACES.md) |

---

## Repository layout

```text
agent/      Rust workspace: the merc binary and its crates
contracts/  Solidity: MercVault (Foundry)
proofs/     Lean 4 theorems and the lean-checker service
prompts/    editable prompts, skills, decision questions, tool scopes
config/     feed registry
deploy/     Docker Compose, Dockerfiles, .env.example
scripts/    operator scripts
docs/       documentation and ADRs
```

Details: [docs/CODEBASE.md](docs/CODEBASE.md).

---

## Prerequisites

| Tool | Version | For |
|---|---|---|
| Rust (rustup) | 1.99.0, installed from `agent/rust-toolchain.toml` | agent |
| protoc | 3.x or newer | hiero-sdk build |
| Docker + Compose | Docker 29 | Postgres, lean-checker, agent |
| Foundry | v1.10.1 | contracts |
| elan (Lean) | Lean v4.36.0 from `proofs/lean-toolchain` | proofs |
| Node.js | 22+ | solhint (`npx`) |
| A Hedera testnet account (ECDSA) | | deploy and run |
| A Base wallet with USDC | | x402 model payments |

---

## Quickstart (testnet)

```bash
git clone <repo> merc && cd merc
cp deploy/.env.example deploy/.env          # fill in keys and ids; never commit this file

# contracts
cd contracts && forge install && forge build && forge test --no-match-path 'test/fork/*'
forge script script/Deploy.s.sol --rpc-url https://testnet.hashio.io/api --broadcast
cd ..                                        # copy the vault address into deploy/.env

# proofs
(cd proofs && lake build)

# agent + database + lean-checker (+ Cloudflare Tunnel when deploy/.env.tunnel exists)
scripts/ops.sh run --execute
# or by hand, API on 127.0.0.1:8080:
docker compose -f deploy/docker-compose.yml -f deploy/docker-compose.local.yml --env-file deploy/.env up -d --pull always
# to build the images from this checkout instead: add -f deploy/docker-compose.build.yml and use --build
docker compose -f deploy/docker-compose.yml logs -f agent
```

Without Docker for the agent:

```bash
cd agent
cargo run -p merc -- migrate
cargo run -p merc -- check-config
cargo run -p merc -- run
```

---

## Common commands

| Task | Command |
|---|---|
| Rust checks | `cd agent && cargo fmt --all --check && cargo clippy --workspace --all-targets -- -D warnings && cargo test --workspace` |
| Solidity checks | `cd contracts && forge fmt --check && forge build --sizes && forge test` |
| Lean | `cd proofs && lake build` |
| One tick, printed | `cargo run -p merc -- tick --once` |
| Reload prompts | `docker compose -f deploy/docker-compose.yml kill -s HUP agent` |

---

## Contributing

Read [docs/CONTRIBUTING.md](docs/CONTRIBUTING.md) (workflow and code standards) and [docs/TESTING.md](docs/TESTING.md). Decisions are in [docs/adr/](docs/adr/README.md).

## Status and risk

Hackathon build. Contracts are not audited. Pooling (mHBAR) runs on testnet only. Mainnet use is limited to small operator capital. Nothing here is financial advice.
