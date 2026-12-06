# Plan

Hackathon build plan. Update "Current focus" and the done log as work lands.

## Goals

- A working Merc on Hedera testnet: vault, agent loop, Lean gate, HCS log, RFQ desk.
- One full public trade story: a seller hits the band, the card is on HCS before the fill, the hedge redeems, the books settle.
- Small-capital mainnet run if testnet is stable.

Non-goals: audited contracts, multiple guardians, a web UI, more tokens than HBARX and xSAUCE.

---

## Milestones

Each milestone is one OpenSpec change in `openspec/changes/` and one GitHub milestone. Each task is one PR from one domain agent into `development`.

| # | Milestone | OpenSpec change | Tasks (agent) | Done when |
|---|---|---|---|---|
| M0 | Scaffold | none | orchestrator | workspace compiles, CI green, docs and ADRs merged |
| M1 | Math + vault core | `m1-math-and-vault-core` | 1.1 math (rust), 1.2 vault core (contracts) | `merc-math` golden tests pass; `setBands`, `pullBuySide`, `watchdog`, `heartbeat` pass unit + fork tests |
| M2 | Proofs | `m2-proofs-and-checker` | 2.1 theorems and checker (lean) | Theorems 1, 1s, 2 build; lean-checker serves `/check` for all template kinds |
| M3 | Tick graph | `m3-tick-graph` | 3.1 data layer, 3.2 graph and binary (rust); 3.3 deploy scripts (contracts) | Observe → Execute runs with fake models; HCS commit before execute |
| M4 | Models | `m4-models-and-x402` | 4.1 models and x402 (rust) | Jev triage and judge, LLM investigate and plan, x402 payments on Base |
| M5 | RFQ + hedge | `m5-rfq-and-hedge` | 5.1 fillQuote and hedge (contracts); 5.2 RFQ desk (rust) | MCP RFQ desk, `fillQuote`, Stader redeem with scheduled completion |
| M6 | Pooling + identity | `m6-pooling-and-identity` | 6.1 pooling (contracts); 6.2 read API, UCP, identity (rust) | mHBAR deposit and withdraw via UCP, merc.eth records, ERC-8004 registration |
| M7 | Demo | `m7-demo` | 7.1 scripts and testnet tests (orchestrator), 7.2 testnet stand-ins (issue 69) | end-to-end testnet run recorded, release PR open |

Agents:

| Agent | Owns | Model |
|---|---|---|
| orchestrator | `development`, reviews, merges, CI, docs/PLAN.md | Claude |
| `rust` | `agent/`, `prompts/`, `deploy/.env.example` | Claude Opus (its own helpers: Sonnet or Haiku) |
| `contracts` | `contracts/` | Claude Opus (its own helpers: Sonnet or Haiku) |
| `lean` | `proofs/` (theorems and lean-checker) | Claude Opus (its own helpers: Sonnet or Haiku) |
| reviewer | second review of every PR | Antigravity (Gemini) |

```mermaid
flowchart LR
    M1R["1.1 math"] --> M3A["3.1 data layer"] --> M3B["3.2 graph"] --> M4["4.1 models"] --> M5R["5.2 RFQ desk"] --> M6R["6.2 API, identity"]
    M1C["1.2 vault core"] --> M3C["3.3 deploy"] --> M5C["5.1 fillQuote, hedge"] --> M6C["6.1 pooling"]
    M2["2.1 proofs, checker"] --> M3B
    M6C --> M7["7.1 demo"]
    M6R --> M7
```

---

## Timeline

```mermaid
gantt
    title Merc hackathon build
    dateFormat YYYY-MM-DD
    axisFormat %d %b
    section Day 1
    M0 scaffold and docs           :done, m0, 2026-12-04, 1d
    M1 math crate                  :m1a, 2026-12-04, 1d
    M1 vault core and fork tests   :m1b, 2026-12-04, 2d
    M2 Lean theorems and checker   :m2, 2026-12-04, 1d
    section Day 2
    M3 tick graph on testnet       :m3, 2026-12-05, 1d
    M4 models and x402             :m4, 2026-12-05, 1d
    section Day 3
    M5 RFQ desk and hedge          :m5, 2026-12-06, 1d
    M6 pooling and identity        :m6, 2026-12-06, 1d
    M7 demo and release PR         :m7, 2026-12-06, 1d
```

---

## Current focus

M1 and M2, in parallel (sub-steps are in each change's `tasks.md`):

- [ ] 1.1 `merc-math`: units, rounding and every TOOLS.md formula with golden and property tests (rust).
- [ ] 1.2 MercVault core: libraries, storage, roles, quoting, safety, mocks, unit and fork tests (contracts).
- [ ] 2.1 Theorem 2, RFQ theorem, templates and lean-checker (lean).
- [ ] Day-1 questions: answered by mainnet-fork tests now; live testnet checks wait for a funded `deploy/.env`.

---

## Cut order (if time runs out)

Cut from the bottom first:

1. ERC-8004 reputation and validation (keep identity only).
2. HCS-14 UAID and HOL listing.
3. A2A endpoint (keep MCP).
4. mHBAR pooling (vault runs on operator capital).
5. LLM proof bodies (keep templates only).
6. xSAUCE (keep HBARX only).

Never cut: the watchdog, the dead man's switch, commit-before-execute, the Lean gate, on-chain limits.

---

## Open questions

| Question | How to answer | Owner |
|---|---|---|
| Does Stader `stake()` and `unStake()` work when called from a contract? | fork test on day 1 | contracts |
| Exact HIP-1215 `scheduleCall` signature and fee on testnet | read `hedera-smart-contracts`, test call | contracts |
| Do SaucerSwap V2 position NFTs need explicit association by the vault? | fork test | contracts |
| Cloudflare AI Gateway x402 support for Jev and Workers AI models | answered for Jev: an API token on the REST API, no x402 ([ADR 0042](adr/0042-jev-on-the-cloudflare-rest-api.md)). Live check: `jev_answers_on_cloudflare` | agent |
| graph-flow 0.8 session storage with JSONB size limits | integration test with a large TickState | agent |
| Real HBARX sell flow size and frequency | `scripts/measure_flow` over the mirror node | research |

---

## Done log

| Date | What |
|---|---|
| 2026-12-04 | Repository scaffold: Cargo workspace (9 crates), Foundry config, Lean project, Docker Compose, CI, prompts and feeds |
| 2026-12-04 | `IMercVault.sol` interface with full NatSpec (compiles with solc 0.8.30) |
| 2026-12-04 | Lean Theorems 1 and 1s proven and building on v4.36.0 |
| 2026-12-04 | Documentation set and ADRs 0001 to 0023 |
| 2026-12-04 | taskflow and OpenSpec set up; changes M1 to M7 planned; CI phase 1 gates fixed (cargo-deny config, forge fmt) |
