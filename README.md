# Merc

**Someone just dumped HBARX 4% under its redemption value. Is that free money, or the first sign of a hack?**

Merc is an AI market maker on Hedera that tries to answer that question before it buys anything. It works out who sold and why, and it decides if the discount is a bargain or a trap. Then it proves in Lean 4 that its plan is safe, and only after that does it place a buy order from its vault. Every judgment goes on a public Hedera Consensus Service topic. If Merc is wrong, anyone can see when it was wrong and why.

Dashboard: [merc.dikshitrj.in](https://merc.dikshitrj.in). ETHGlobal: [showcase](https://ethglobal.com/showcase/merc-e60a6). For agents: [A2A agent card](https://merc-api.dikshitrj.in/.well-known/agent-card.json) and [MCP](https://merc-api.dikshitrj.in/mcp). New to DeFi? Start with [docs/IDEA.md](docs/IDEA.md).

---

## The trade

HBARX is Stader's liquid-staked HBAR. Stader always redeems 1 HBARX for a known amount of HBAR (the rate R, about 1.30). On SaucerSwap, HBARX trades freely, so a big seller can push the pool price below R.

- If the backing is intact, the gap is profit. Merc buys the cheap HBARX, redeems it at Stader for R, and keeps the difference.
- If the backing is broken (an exploit, a bad mint), R is about to drop and the "discount" is a trap. Merc stays out.

A price chart can't tell those two cases apart. Lido stETH in 2022 (panic, backing fine) and Ankr aBNBc in 2022 (infinite-mint hack) looked the same on a chart. Merc reads the evidence first.

| Side | Band | What Merc does | Profit comes from |
|---|---|---|---|
| Buy | below R | buys HBARX from sellers, redeems at Stader | gap minus fees, if the backing holds |
| Sell | above R | sells HBARX to buyers, mints new HBARX at Stader | premium, with no judgment needed |

Depositors pool HBAR into the vault and get **mHBAR** shares (testnet only for now).

---

## One tick

Every 45 seconds (`TICK_SECS`) the agent runs one tick. The path through it is fixed in code. Models only fill in the steps.

```mermaid
flowchart TD
    O["Observe<br/>rates, pool, swaps, key changes"] --> T{"Triage<br/>worth a look?"}
    T -- "quiet" --> L
    T -- "yes" --> I["Investigate<br/>LLM + read tools,<br/>every number has a receipt"]
    I --> J{"Judge<br/>decision model labels the seller,<br/>calibrated p"}
    J -- "exploit_pattern" --> P
    J --> G{"Gate<br/>p ≥ p* = L / (Π + L)?"}
    G -- "no" --> P["Pull the buy side<br/>on chain"]
    G -- "yes" --> PL["Plan<br/>bands, size, exit"]
    PL --> PR{"Prove<br/>Lean 4 theorems"}
    PR -- "fail (max 3 tries)" --> PL
    PR -- "pass" --> GU{"Guard<br/>re-run receipts, hard limits"}
    GU -- "ok" --> C["Commit to HCS,<br/>then Execute via MercVault"]
    GU -- "limit hit" --> L
    P --> C
    C --> L["Learn<br/>markout, profit, calibration"]
```

| Step | Who does it | Output |
|---|---|---|
| Triage | decision model | chance the tick needs a decision |
| Investigate | LLM with tools | evidence summary, each fact tied to a tool receipt |
| Judge | decision model | seller label (one of 6) and p = chance the rate holds |
| Gate | `min_confidence` tool | p* from proven profit Π and loss cap L |
| Prove | lean-checker | pass or fail on Theorems 1 and 2 for this plan |
| Guard | plain Rust | receipts match, inventory ≤ 30% of NAV, daily loss ≤ 2% |
| Execute | MercVault | `setBands`, `pullBuySide`, `redeem`, `mintAtValue` |

Π is what the trade makes if the rate holds. L is what it can lose if it doesn't (5% by default, `GATE_LOSS_BPS`). The thinner the gap, the more sure Merc has to be.

---

## Live on mainnet

Merc has run on Hedera mainnet since 2026-12-06, against the real Stader HBARX and the SaucerSwap V2 HBARX/WHBAR pool.

| What | Link |
|---|---|
| Vault (MercVault on HSCS) | [0.0.10979625](https://hashscan.io/mainnet/contract/0.0.10979625) · `0x536bbd00dccec2232f9a01c996e5f04eb63a3879` |
| mHBAR share token | [0.0.10979626](https://hashscan.io/mainnet/token/0.0.10979626) |
| Judgments topic | [0.0.10979616](https://hashscan.io/mainnet/topic/0.0.10979616) |
| Decisions topic | [0.0.10979615](https://hashscan.io/mainnet/topic/0.0.10979615) |
| Ledger, playbook, ops topics | [0.0.10979617](https://hashscan.io/mainnet/topic/0.0.10979617) · [0.0.10979618](https://hashscan.io/mainnet/topic/0.0.10979618) · [0.0.10979619](https://hashscan.io/mainnet/topic/0.0.10979619) |
| Guardian and agent accounts | [0.0.10979528](https://hashscan.io/mainnet/account/0.0.10979528) · [0.0.10979529](https://hashscan.io/mainnet/account/0.0.10979529) |
| Market | [SaucerSwap pool 0.0.3961531](https://hashscan.io/mainnet/contract/0.0.3961531) · [Stader 0.0.1412503](https://hashscan.io/mainnet/contract/0.0.1412503) |
| Agent API | [agent card](https://merc-api.dikshitrj.in/.well-known/agent-card.json) · [MCP](https://merc-api.dikshitrj.in/mcp) |

---

## A real run (testnet, 2026-12-06)

A test wallet sold HBARX into the HBARX/WHBAR pool. On testnet, Stader is a stand-in contract with R set to 1.30.

| Gap | What happened |
|---|---|
| 3.9% (price 1.25 vs R 1.30) | The judge labelled the seller and gave p_used 0.55. Break-even was p\* = 0.75. Merc pulled back and logged why. |
| 9.85% | p\* fell to 0.36 and the Gate passed. The vault itself refused the buys: the pool was past its 5% max pool discount. |
| 3% | The plan was proven in Lean, passed the Guard, and the vault placed a real buy band. |

All of it is public:

- The buy band (`setBands`): [0x0ab9c4c8…](https://hashscan.io/testnet/transaction/0x0ab9c4c83f00be33141f1dda36574e2b17bd2546d655d84081f2e6fce8a6ee7d)
- Vault: [0.0.11761548](https://hashscan.io/testnet/contract/0.0.11761548)
- Judgments topic: [0.0.11761461](https://hashscan.io/testnet/topic/0.0.11761461)
- Decisions topic: [0.0.11761460](https://hashscan.io/testnet/topic/0.0.11761460)

The 9.85% case is the interesting one. The model was happy to buy, and the contract still said no. A model can be talked into things, so the vault keeps its own limits.

---

## How it stays safe

```mermaid
flowchart LR
    M["Models<br/>judge"] --> LN["Lean 4<br/>proves the plan"]
    LN --> GD["Guard<br/>code limits"]
    GD --> V["MercVault<br/>on-chain limits"]
    H["Human guardian"] -.-> V
    S["Hedera schedules<br/>watchdog, dead man's switch"] -.-> V
```

| Layer | What it stops |
|---|---|
| Tool receipts | an LLM making up a number. Guard re-runs every receipt and compares hashes. |
| Lean 4 proofs | a plan that loses money even when the judgment is right. No proof, no quote. |
| Guard | trades over 30% of NAV, past the daily loss limit, or over the AI budget |
| Vault limits | buys past the max pool discount, bands on the wrong side of the price |
| Pull | a bad label or low confidence. `pullBuySide` removes buy bands on chain. The sell side keeps running. |
| Watchdog | a changed token key or contract code, a stale heartbeat. It runs on a Hedera schedule, so it works with the agent offline. |
| Dead man's switch | an agent crash. Each heartbeat pushes a scheduled `pullBuySide` forward; no heartbeat for 15 minutes and it fires. |
| Human guardian | big moves. Above `LIMIT_GUARDIAN_ABOVE_HBAR` the guardian must sign a scheduled transaction. Upgrades are guardian only. |

Models never see the tools that move money. Only the Execute step, which is plain code, can call them.

---

## Stack

| Part | Built with |
|---|---|
| Agent | Rust: graph-flow step graph, rig-core tools, alloy, hiero SDK, Postgres 18 + pgvector |
| Vault | Solidity, Foundry: MercVault (UUPS proxy), HTS share token mHBAR, Stader and SaucerSwap V2 adapters, watchdog and heartbeat on the Hedera schedule service |
| Proofs | Lean 4 (core only, no Mathlib), checked by the `lean-checker` service on an internal network |
| Models | gpt-oss-120b and gpt-oss-20b through Cloudflare AI Gateway, or local Ollama; `typesafe/jev` decision model for labels and probabilities |
| Interfaces | MCP and A2A RFQ desk, paid read API, x402 payments |
| Ops | Docker Compose, Cloudflare Tunnel, signed images on GHCR |
| Dashboard | static React app that reads the mirror node |

---

## Quick start (testnet)

You need Docker, Foundry, a funded Hedera testnet ECDSA account, and a Cloudflare account for the models. Full list and versions: [docs/CODEBASE.md](docs/CODEBASE.md).

```bash
cp deploy/.env.example deploy/.env       # fill in the [REQUIRED] lines; never commit this file
cast wallet import deployer --interactive  # same for guardian and agent: keys stay in Foundry keystores

# testnet stand-ins: Stader with its own HBARX, then an HBARX/WHBAR pool
scripts/ops.sh testnet-setup --step stader --execute --account deployer
scripts/ops.sh testnet-setup --step liquidity --execute --account deployer
scripts/ops.sh testnet-setup --step env      # prints the deploy/.env lines to copy
scripts/ops.sh topics --execute              # creates the five HCS topics

# the vault
scripts/ops.sh deploy --execute --account deployer      # copy the printed VAULT_ADDRESS into deploy/.env
scripts/ops.sh configure --role guardian --execute --account guardian
scripts/ops.sh configure --role agent --execute --account agent

# the agent, Postgres and lean-checker
scripts/ops.sh run --execute
scripts/ops.sh status
scripts/ops.sh sim-sell --amount 25 --execute --account deployer   # play the seller
```

- Every `ops.sh` command is a dry run until you add `--execute`. Mainnet also needs `--mainnet`.
- `scripts/ops.sh run --demo` runs one fake tick.
- `run` pulls the GHCR images. Add `--build` to build from this checkout.
- With `deploy/.env.tunnel` present, `run` also starts the Cloudflare Tunnel. Without it, the API listens on `127.0.0.1:8080`.
- Local models: see [docs/MODELS.md](docs/MODELS.md) and the Ollama notes in `deploy/.env.example`.

---

## Repository

| Path | What's there | Guide |
|---|---|---|
| `agent/` | Rust workspace, one binary `merc` | [agent/AGENTS.md](agent/AGENTS.md) |
| `contracts/` | MercVault and adapters (Foundry) | [contracts/AGENTS.md](contracts/AGENTS.md) |
| `proofs/` | Lean 4 theorems and the lean-checker | [proofs/AGENTS.md](proofs/AGENTS.md) |
| `prompts/` | step prompts, skills, decision questions, tool scopes | [prompts/README.md](prompts/README.md) |
| `config/` | feed registry | |
| `deploy/` | Compose files, Dockerfiles, `.env.example` | |
| `scripts/` | `ops.sh` and checks | [scripts/README.md](scripts/README.md) |
| `web/` | dashboard | |
| `docs/` | everything below | [docs/README.md](docs/README.md) |

## Docs

| Read | For |
|---|---|
| [IDEA.md](docs/IDEA.md) | the idea from zero: staking, pools, the math |
| [ARCHITECTURE.md](docs/ARCHITECTURE.md) | containers, the step graph, data, deployment |
| [MODELS.md](docs/MODELS.md) | LLM, decision model, prompts, x402 |
| [PROOFS.md](docs/PROOFS.md) | the Lean theorems and the checker API |
| [TOOLS.md](docs/TOOLS.md) | tools, receipts, integer math |
| [INTERFACES.md](docs/INTERFACES.md) | MCP, A2A, read API, mHBAR deposits |
| [MercVault.md](docs/contracts/MercVault.md) | the contract, deployment, upgrades |
| [CONTRIBUTING.md](docs/CONTRIBUTING.md), [TESTING.md](docs/TESTING.md) | workflow and tests |
| [adr/](docs/adr/README.md) | decisions and why |

## Status

Hackathon build. The contracts are not audited. The mainnet vault holds the team's own funds only; outside deposits are not open. Nothing here is financial advice.

## License

[GNU GPL v3](LICENSE) (GPL-3.0-only).

## Acknowledgements

Thanks to [Hedera](https://hedera.com) for the network, the services Merc is built on (HTS, HCS, the schedule service, mirror nodes). Thanks to [ETHGlobal](https://ethglobal.com) and the Agentic Markets hackathon for the push to build it.
