# Plan

Hackathon build plan. Update "Current focus" and the done log as work lands.

## Goals

- A working Merc on Hedera testnet: vault, agent loop, Lean gate, HCS log, RFQ desk.
- One full public trade story: a seller hits the band, the card is on HCS before the fill, the hedge redeems, the books settle.
- Small-capital mainnet run if testnet is stable.

Non-goals: audited contracts, multiple guardians, a web UI, more tokens than HBARX and xSAUCE.

---

## Milestones

| # | Milestone | Done when |
|---|---|---|
| M0 | Scaffold | workspace compiles, CI green, docs and ADRs merged |
| M1 | Math + vault core | `merc-math` golden tests pass; `setBands`, `pullBuySide`, `watchdog`, `heartbeat` pass unit + fork tests |
| M2 | Proofs | Theorems 1, 1s, 2 build; lean-checker serves `/check` for all template kinds |
| M3 | Tick graph | Observe → Execute runs on testnet with fake models; HCS commit before execute |
| M4 | Models | Jev triage and judge, LLM investigate and plan, x402 payments on Base |
| M5 | RFQ + hedge | MCP RFQ desk, `fillQuote`, Stader redeem with scheduled completion |
| M6 | Pooling + identity | mHBAR deposit and withdraw via UCP, merc.eth records, ERC-8004 registration |
| M7 | Demo | end-to-end testnet run recorded, release PR open |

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

M1 and M2, in parallel:

- [ ] `merc-math`: `Price`, `Amount`, `Prob`, `Bps`; `avg_fill`, `fill_profit`, `ev`, `kelly`, `calibrate`, `p_star` with golden tests.
- [ ] Contracts: `FixedPoint`, `RangeMath`, `HederaTokens`, `HederaSchedule`; `MercVault` quoting and safety; mocks; fork test for Stader `stake` from a contract.
- [ ] Proofs: `ExitLoss.lean`, `Rfq.lean`; checker server with `buy_band` template.
- [ ] Day-1 checks against live testnet (see open questions).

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
| Cloudflare AI Gateway x402 support for Jev and Workers AI models | one paid call from `merc-models` | agent |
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
