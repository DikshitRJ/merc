# Merc: the idea

Merc is an AI market maker for Hedera's staking tokens.
It thinks like a trader, calculates with exact math tools, and proves every trade in Lean before it makes it.

This page mirrors the original idea abstract ([`Merc Abstract.pdf`](../Merc%20Abstract.pdf), 35 pages; it still uses the old name Ballast) and explains every DeFi concept from zero.
The build differs from the abstract in a few places. The section [What changed since the abstract](#what-changed-since-the-abstract) lists them.

- Event: ETHGlobal Agentic Markets, Hedera track, December 2026
- Stack: Hedera (contract, HTS, HCS, schedules), Rust agent (rig-core + graph-flow), decision model (Jev), Lean 4 proofs
- Markets: SaucerSwap, Stader, Infinity Pool

---

## Contents

1. [The idea in one picture](#1-the-idea-in-one-picture)
2. [Basics: staking and liquid staking tokens](#2-basics-staking-and-liquid-staking-tokens)
3. [Basics: Stader and HBARX](#3-basics-stader-and-hbarx)
4. [Basics: SaucerSwap, WHBAR and xSAUCE](#4-basics-saucerswap-whbar-and-xsauce)
5. [Basics: pools, ranges, market making and arbitrage](#5-basics-pools-ranges-market-making-and-arbitrage)
6. [The opportunity: why staking tokens trade away from their true value](#6-the-opportunity)
7. [How Merc makes money](#7-how-merc-makes-money)
8. [The AI's role: the models are the trader, tools do the math](#8-the-ais-role)
9. [The toolbox](#9-the-toolbox)
10. [One decision, start to finish](#10-one-decision-start-to-finish)
11. [The math: how a range buys and sells](#11-the-math-how-a-range-buys-and-sells)
12. [The math: turning confidence into a decision](#12-the-math-turning-confidence-into-a-decision)
13. [Proofs: Lean proves the trade](#13-proofs-lean-proves-the-trade)
14. [Job 2, the Detective: who is on the other side?](#14-the-detective)
15. [Jobs 3 and 4, the Forecaster and the Auditor](#15-the-forecaster-and-the-auditor)
16. [Job 5, the Negotiator: the RFQ desk](#16-the-negotiator-the-rfq-desk)
17. [Job 6, the Student: learning from every trade](#17-the-student)
18. [System design](#18-system-design)
19. [Scheduled transactions: six jobs that run on their own](#19-scheduled-transactions)
20. [What happens after a fill](#20-what-happens-after-a-fill)
21. [Who talks to Merc](#21-who-talks-to-merc)
22. [Identity](#22-identity)
23. [Pooling: other agents invest in Merc](#23-pooling)
24. [Self-funding: Merc pays for its own thinking](#24-self-funding)
25. [Proving the books](#25-proving-the-books)
26. [What each Hedera service does](#26-hedera-services)
27. [Why Hedera](#27-why-hedera)
28. [Checklist and prize targets](#28-checklist-and-prize-targets)
29. [Demo and build plan](#29-demo-and-build-plan)
30. [Risks](#30-risks)
31. [Glossary](#31-glossary)
32. [What changed since the abstract](#what-changed-since-the-abstract)

---

## 1. The idea in one picture

The one-line version: know the true value, quote around it, let the issuing protocol hedge.

- Most market makers guess what a token is worth.
- For HBARX and xSAUCE, the worth is written in a contract. Merc quotes around that number.
- Merc buys a little below the true value and sells a little above it.
- Every fill is hedged with the issuer itself: Merc mints new tokens when it sells, and redeems tokens when it buys.

```mermaid
flowchart LR
    A["1. Read the true value<br/>Stader: 1 HBARX = 1.30 HBAR<br/>Infinity Pool: 1 xSAUCE = 1.12 SAUCE"] --> B["2. Quote around it<br/>SELL 1.305 to 1.320<br/>BUY 1.270 to 1.285"]
    B --> C["3. Models judge, Lean proves<br/>'Seller is a forced liquidation,<br/>the rate will hold' p = 0.97<br/>No proof, no quote"]
    C --> D["4. Fills hedge themselves<br/>someone buys: mint at 1.30, +0.96%<br/>someone sells: redeem at 1.30, +1.76%"]
```

The price band picture:

```mermaid
flowchart TB
    S["SELL BAND: a little above value<br/>someone buys from Merc: profit"]
    T["TRUE VALUE: the redemption rate"]
    B["BUY BAND: a little below value<br/>someone sells to Merc: profit"]
    S --- T --- B
```

Key idea:
- The protocols always let you mint at the true value and redeem at the true value.
- So any fill above it (sell side) or below it (buy side) is profit.
- The real risks are the backing failing, or trading with someone who knows it is failing.
- Judging those risks is the AI's job.

---

## 2. Basics: staking and liquid staking tokens

### Staking: lending your coins to secure the network

```mermaid
flowchart LR
    H["Your HBAR"] -- "stake to a node" --> N["Hedera node<br/>helps run the network"]
    N -- "pays rewards" --> R["+ HBAR rewards"]
```

- On Hedera, staking has no lock-up and no slashing.
- Staked HBAR stays liquid and is never fined.

### Liquid staking: a receipt you can trade

```mermaid
flowchart LR
    D["100 HBAR deposited"] --> S["Staking service<br/>stakes the HBAR,<br/>collects rewards,<br/>adds them to the pool"]
    S --> T["Receipt token: 76.9 HBARX<br/>tradeable, worth more HBAR over time"]
```

- Instead of staking yourself, you give coins to a staking service.
- It stakes them for you and gives you a receipt token.
- The receipt is a liquid staking token (LST). You can trade it while it keeps earning.
- Think of a coat-check ticket that slowly grows in value. Hand it back and you get your coins plus rewards.

Redemption value = what the receipt can be swapped back for at the issuer.
It is the token's "true value". The whole strategy is about trading the receipt near that number.

---

## 3. Basics: Stader and HBARX

Stader is the largest liquid staking service on Hedera. HBARX is its receipt token for staked HBAR.

```mermaid
flowchart LR
    M["STAKE (mint)<br/>give 130 HBAR<br/>get 100 HBARX, instantly"] --> C["Stader contract<br/>rate R = total HBAR / total HBARX<br/>R = 1.30 (example)"]
    C --> U["UNSTAKE (redeem)<br/>give 100 HBARX<br/>get 130 HBAR after about 1 day<br/>no unstaking fee"]
```

- HBARX true value: R = total HBAR in the Stader pool / total HBARX in circulation.
- R only goes up: rewards are added to the pool, so each HBARX is worth more over time.
- What you get when you unstake: HBAR out = HBARX × min(R at unstake, R at finalize). Stader uses the lower of the two rates.

Why this matters for Merc:
- Minting is instant at R, so Merc can always create HBARX at true value.
- Unstaking returns R a day later, so Merc can always cash in at true value, if Stader stays healthy.

The one real risk:
- Stader's own risk page lists "exchange rate manipulation".
- If R were corrupted or withdrawals stopped, the true value would be wrong.
- Judging that is the AI's job.

---

## 4. Basics: SaucerSwap, WHBAR and xSAUCE

SaucerSwap is Hedera's main exchange. xSAUCE is its own staking receipt, and the second token Merc trades.

| Venue | How it works | Merc's use |
|---|---|---|
| V1 pools | Classic pools. Price = ratio of two token piles. Liquidity spread across all prices | none |
| V2 pools (concentrated) | Liquidity providers pick a price range | where Merc places its buy and sell bands |
| V3 order book | A list of buy and sell orders, launched June 2026 | a second venue, later |

WHBAR:
- HBAR is Hedera's native coin, not a token. Pools trade tokens.
- So HBAR is wrapped 1:1 into WHBAR to trade.
- Merc's HBARX market is the HBARX/WHBAR pool.

xSAUCE: staked SAUCE in the Infinity Pool

```mermaid
flowchart LR
    S["SAUCE<br/>SaucerSwap's token"] -- "stake (instant)" --> I["Infinity Pool<br/>ratio rho = SAUCE in pool / xSAUCE in circulation<br/>rho = 1.12 (example)"]
    I -- "unstake (instant)" --> S
    I --> X["xSAUCE<br/>receipt, rho grows"]
```

- rho rises once a day. It is funded by SaucerSwap swap fees, order-book fees and WHBAR staking rewards.
- HBARX and xSAUCE can both be minted and redeemed at true value.
- The difference is time:
  - xSAUCE redeems instantly (simpler, lower risk).
  - HBARX redeems in about a day (more judgment needed, often wider gaps).

---

## 5. Basics: pools, ranges, market making and arbitrage

### Why big trades move pool prices

```mermaid
flowchart LR
    B["Before<br/>1.00M HBARX, 1.30M HBAR<br/>price 1.300"] -- "someone dumps 50,000 HBARX" --> A["After<br/>1.05M HBARX, 1.24M HBAR<br/>price 1.179 (9.3% below 1.30)"]
    A -.-> V["True value unchanged<br/>Stader still pays 1.30 per HBARX<br/>the pool price is just wrong"]
```

- Simulated on a pool sized like Hedera's real HBARX/HBAR pool (about $236k).
- A sale of about $5,800 opens a 9.3% gap.

### A range works like a ladder of orders

- A V2 range holding HBAR between 1.270 and 1.285 buys HBARX at every price in that band, as sellers push the price down.
- The whole range must sit on one side of the pool price. A buy band ends at or below the pool price and a sell band starts above it. A band that holds the price needs both tokens, and SaucerSwap refuses it.
- It also earns the pool's trading fee.

```mermaid
flowchart TB
    P1["1.285: buy order"] --> P2["1.282: buy order"] --> P3["1.279: buy order"] --> P4["1.276: buy order"] --> P5["1.273: buy order"] --> P6["1.270: buy order"]
```

### Four words to know

- Market making: always offering to buy a bit lower and sell a bit higher, earning the gap.
- Spread: the gap between your buy and sell prices.
- Arbitrage: buying something cheap and immediately cashing it in somewhere at its higher value.
- Discount / premium: trading below / above true value.

Merc is both at once: a market maker whose "somewhere else" is the issuing protocol. Every fill is backed at once by a mint or a redeem.

---

## 6. The opportunity

Why staking tokens trade away from their true value. The reason behind each gap decides whether it is free money or a trap.

| # | Cause | What happens | Example |
|---|---|---|---|
| 1 | Waiting costs money | Selling is instant, redeeming takes time. Impatient sellers pay a discount for speed. Fair gap ≈ interest × wait time | |
| 2 | Forced sellers | Funds facing margin calls must sell now, at any price | Celsius and 3AC, 2022 |
| 3 | Thin pools | A big sale moves a small pool's price, even though the true value did not change | main cause on Hedera |
| 4 | Risk premium | Holders price in contract bugs and protocol risk. This part of a gap is fair, not free | |
| 5 | Premiums close fast | Anyone can mint at true value, so premiums vanish. Discounts need patient buyers. They last | |
| 6 | Panic spreads | An exploit nearby makes people dump anything related | Bonzo exploit, July 2026 |

Real examples:

| Token | When | Gap | What it really was | Right move |
|---|---|---|---|---|
| Lido stETH | June 2022 | about 7% below | Liquidity panic, backing untouched | buy |
| Coinbase cbETH | Sept 2022 | 3.6% below | Normal waiting and risk discount | buy, sized |
| Ankr aBNBc | Dec 2022 | −99% ($303 → $1.54) | Infinite-mint hack, backing destroyed | never buy |

The trap is why this needs an AI:
- On a price chart, stETH and aBNBc looked the same: "far below backing".
- Only reading what was actually happening tells them apart.
- A script that buys every gap buys aBNBc all the way to zero.

---

## 7. How Merc makes money

Two sides, both hedged by the protocol. Merc earns from ordinary daily trading, not only from panics. Panics are its best days.

```mermaid
flowchart TB
    subgraph SELL["SELL band 1.305 to 1.320"]
      S1["A trader buys 10,000 HBARX<br/>Merc receives 13,124.8 HBAR<br/>it mints 10,000 HBARX at Stader for 13,000 HBAR<br/>+124.8 HBAR (+0.96%), risk-free"]
    end
    R["R = 1.30"]
    subgraph BUY["BUY band 1.270 to 1.285"]
      B1["A trader sells 10,000 HBARX<br/>Merc pays 12,774.8 HBAR<br/>it redeems at Stader: 13,000 HBAR in about 1 day<br/>+225.2 HBAR (+1.76%), if the judgment holds"]
    end
    SELL --- R --- BUY
```

- Same structure for xSAUCE, but redeeming is instant.
- Both bands also earn the pool's trading fee on every fill.

A day in the books (illustrative):

| Event | Detail | Profit |
|---|---|---|
| HBARX sell fill | 2,000 HBARX at avg 1.3125, minted at 1.30 | +25.0 HBAR |
| HBARX buy fill | 3,000 HBARX at avg 1.2775, redeemed at 1.30 next day | +67.5 HBAR |
| xSAUCE buy fill | 5,000 xSAUCE at avg 1.105, redeemed instantly at 1.12 | +75 SAUCE |
| xSAUCE sell fill | 4,000 xSAUCE at avg 1.130, minted at 1.12 | +40 SAUCE |
| Pool fees earned | share of trading fees on filled ranges | ≈ +$0.60 |
| Revenue | at HBAR $0.09, SAUCE $0.014 | ≈ $10.54 |
| Costs | models $0.40 and data $0.15 (paid via x402), Hedera fees $0.30 | ≈ −$0.85 |
| Net | paid from the agent's own account, logged to HCS | ≈ +$9.69 |

- Real numbers depend on flow, and flow is thin and uneven.
- About $1.5k of HBARX traded across all SaucerSwap markets on 3 Dec 2026, against $45k to $105k on most September days (CoinGecko).
- That is why Merc also runs an RFQ desk for big sellers, and why measuring flow is task one of the build.

---

## 8. The AI's role

The models do the judgment work of a human trading desk. They never do arithmetic in their heads: every number comes from a deterministic tool, and Lean checks the plan before any money moves.

```mermaid
flowchart LR
    D["Models decide<br/>who, why, what to quote,<br/>what to ask the tools<br/>(judgment)"] --> T["Math tools compute<br/>exact answers,<br/>every number has a receipt<br/>(arithmetic)"]
    T --> L["Lean checks<br/>plan provably profitable<br/>if the judgment is right?<br/>(proof)"]
    L --> C["Contract enforces<br/>limits, bounds and exits,<br/>even if the models are wrong<br/>(money)"]
    L -. "proof fails: Lean's reason goes back, the plan is fixed" .-> D
```

Two kinds of model work together (this is a change from the abstract):
- A decision model (Jev) answers typed questions with probabilities. It is fast and cheap. It decides "is this worth a look?", "who is the seller?" and "how confident are we?".
- An LLM gathers evidence and writes plans with tools.

Six jobs the models do:

| # | Job | What it does |
|---|---|---|
| 1 | Planner | Places every band: where, how wide, how much, in which pool, when to move it, and how to unload what it bought (redeem, sell back or hold) |
| 2 | Detective | Works out who is selling and why before buying more from them. A forced liquidation and an exploit dump look the same on a price chart |
| 3 | Forecaster | Predicts tomorrow's jump in xSAUCE's value from fees and governance decisions, so it can quote closer to what the token will be worth |
| 4 | Auditor | When a contract or a token's keys change, reads what actually changed and decides whether the backing is touched |
| 5 | Negotiator | Runs an RFQ desk: agrees prices with agents that want to sell big blocks without crashing a thin pool |
| 6 | Student | Scores every trade with tools, writes a short post-mortem and keeps a playbook it reads before its next decision |

- Why a script cannot do this: every job means reading messy evidence (wallet histories, code changes, governance posts, another agent's messages) and weighing it. The part a script does well, the arithmetic, is exactly the part Merc hands to tools.
- Why the models cannot wreck it: they can only propose. A number without a tool receipt is rejected, a plan without a Lean proof is rejected, and the contract refuses anything outside its limits.

---

## 9. The toolbox

Each tool is a plain Rust function registered as a rig-core tool. The model picks the tool and the inputs; the tool returns an exact answer. Like a quant who reasons in words and calculates in code.

| Group | Tool | What it returns |
|---|---|---|
| Read (live data) | `get_rates()` | R and rho from Stader and the Infinity Pool |
| | `get_pool(pool)` | price, liquidity by range, fee, recent swaps |
| | `trace_wallet(acct, hops)` | age, where its tokens came from, linked events |
| | `token_info(token)` | keys, pause status, supply history |
| | `contract_changes(c)` | code history, function and source diffs |
| | `protocol_feed(src)` | announcements, governance (paid ones via x402) |
| | `playbook_search(q)` | its own past lessons |
| Compute (pure math) | `avg_fill(a, b)` | average fill price √(ab) |
| | `range_amounts(L, a, b)` | tokens bought, coins spent |
| | `fill_profit(side, a, b, V, q)` | profit in coins and % |
| | `expected_value(p, Π, L, C)` | EV after all costs |
| | `min_confidence(Π, L)` | p*, the confidence needed |
| | `kelly_size(p, Π, L, cap, nav)` | largest sensible size |
| | `calibrate(p)` | p adjusted by its past Brier score |
| | `ratio_forecast(rev, σ, P, X)` | tomorrow's rho, low to high |
| | `rfq_bound(r_min, m)` | highest price Merc may pay |
| Simulate | `simulate_swap(pool, q)` | average price, price left behind |
| | `exit_loss_bound(q, pool, Δt)` | worst-case loss L, input to Theorem 2 |
| | `backtest(plan, days)` | fills and P&L on real history |
| | `markout(fill, h)` | how the price moved h after a fill |
| Prove | `lean_check(card, plan)` | pass, or the exact step that fails |
| Locked | `set_bands`, `sign_quote`, `redeem`, `post_hcs` | move money: only the Execute step runs these, after Prove and Guard |

Three rules keep it honest:
- Receipts: every tool call gets an ID, and every number in a plan must point to one. Guard re-runs the calls and rejects any number that has no receipt or does not match.
- Same units as Lean: tools use exact integer math in the same units as the theorems, so a tool's answer and Lean's check agree to the last digit.
- Scoped tools: each model step holds only the tools it needs. No model step holds a tool that moves money.

Full specifications: [TOOLS.md](TOOLS.md).

---

## 10. One decision, start to finish

A seller hits the HBARX pool. This is the sequence of steps and tool calls, including a plan Lean rejects. `→` is a call, `←` is the answer.

```text
14:02:07  HBARX/WHBAR pool: 1.300 -> 1.281 · Stader R = 1.3000
          0.0.48…13 sold 8,000 HBARX
TRIAGE    Jev: needs_decision p = 0.94                                  -> worth a look
INVESTIGATE  LLM + read tools
-> trace_wallet("0.0.48…13", hops=2)                               [t1]
<- 14 months old · Bonzo liquidation event 2 min ago · no fresh mints
-> token_info("HBARX")                                             [t2]
<- not paused · keys unchanged since 2024
-> contract_changes("stader")                                      [t3]
<- no changes in 90 days
-> playbook_search("bonzo liquidation HBARX")                      [t4]
<- "liquidations arrive in 2 to 4 chunks within an hour"
LLM evidence summary: forced seller, backing untouched, more chunks likely.
JUDGE     Jev: seller_label = forced_liquidation (0.91) · rate_holds p = 0.97
-> calibrate(0.97)                                                 [t5]
<- p_used = 0.956  (kappa = 0.97 from its Brier score)
GATE      min_confidence -> p* = 0.723, 0.956 >= 0.723                -> plan
PLAN      LLM + compute, simulate and prove tools
-> fill_profit("buy", 1.270, 1.295, V=1.300, q=10000)              [t6]
<- avg 1.28244 · +175.6 HBAR (1.37%)
-> lean_check(card, plan)                                          [t7]
<- FAIL Theorem 1, hgap: r_min >= b + m  ->  1.300 >= 1.295 + 0.010 is false
LLM: top of the band leaves no room for the 0.010 margin. Lower it. The pool is at 1.281,
     and a buy band may not rise above the pool price, so the top is 1.281.
-> fill_profit("buy", 1.270, 1.281, V=1.300, q=10000)              [t8]
<- avg 1.27549 · +245.1 HBAR (1.92%)
-> exit_loss_bound(q=10000, pool="v2", dt="5m")                    [t9]
<- L = 5.0% · at most 638 HBAR
-> min_confidence(0.0192, 0.050)                                   [t10]
<- p* = 0.723  (it has 0.956)
-> kelly_size(0.956, 0.0176, 0.050, cap=0.30, nav=121200)          [t11]
<- cap binds: up to 36,360 HBAR
LLM: use 12,755 HBAR (10,000 HBARX) now, keep room for the next chunks.
-> lean_check(card, plan')                                         [t12]
<- PASS Theorem 1 · PASS Theorem 2 (loss <= 638 HBAR)
GUARD     receipts t1 to t12 re-run and match · limits OK
COMMIT    card + plan + proof hash -> HCS, before the trade
EXECUTE   setBands(HBARX, buy 1.270 to 1.281, 12,755 HBAR, proofHash)
          (Execute reads the pool price again first. If it moved onto the band, it stops.)
```

| Who | Decided |
|---|---|
| Decision model (Jev) | that it was worth a look, who the seller was, and how sure to be |
| LLM | what evidence to gather, where the band goes and how much to commit |
| Tools | every number: averages, profit, loss bound, p* and the size cap |
| Lean | whether the plan was allowed, and exactly why the first one was not |

---

## 11. The math: how a range buys and sells

SaucerSwap V2 uses Uniswap v3-style concentrated liquidity. A few formulas describe exactly what a range does. Each one is a tool.

| Quantity | Formula | Tool |
|---|---|---|
| True value | V_HBARX = R HBAR, V_xSAUCE = rho SAUCE | `get_rates` |
| Tokens a range buys (liquidity L between prices a and b) | Δx = L (1/√a − 1/√b) | `range_amounts` |
| Coins it spends (price falls through the whole range) | Δy = L (√b − √a) | `range_amounts` |
| Average fill price (L cancels) | p̄ = Δy / Δx = √(a b) | `avg_fill` |
| Buy-side profit (needs b < R) | Π_buy = Δx (R − p̄) − c | `fill_profit` |
| Sell-side profit (needs a > R) | Π_sell = Δx (p̄ − R) − c | `fill_profit` |

c = fixed network fees.

Worked examples (10,000 tokens per range):

| Range | Band | Average √(ab) | True value | Profit | When realized |
|---|---|---|---|---|---|
| HBARX buy | 1.270 to 1.281 | 1.27549 | 1.30 | +245.1 HBAR (1.92%) | about 1 day (unbonding) |
| HBARX sell | 1.305 to 1.320 | 1.31248 | 1.30 | +124.8 HBAR (0.96%) | instant (mint) |
| xSAUCE buy | 1.100 to 1.110 | 1.10499 | 1.12 | +150.1 SAUCE (1.36%) | instant (redeem) |
| xSAUCE sell | 1.125 to 1.135 | 1.12999 | 1.12 | +99.9 SAUCE (0.89%) | instant (mint) |

- These rows assume the pool price is at or above the buy band and below the sell band. The flagship example in section 10 has the pool at 1.281, so its buy band stops at 1.281.
- Pool trading fees earned on each fill come on top.
- Partial fills work the same way: every unit bought inside a buy band was bought at or below b, which is below true value.

```mermaid
flowchart LR
    B["buy band 1.270 to 1.281<br/>avg 1.2755"] --> R["R = 1.30"] --> S["sell band 1.305 to 1.320<br/>avg 1.3125"]
```

---

## 12. The math: turning confidence into a decision

Lean proves the profit Π if the assumption holds and the loss cap L if it breaks. The decision model supplies the confidence p. Tools turn the three into a decision.

| Quantity | Formula | Tool | Meaning |
|---|---|---|---|
| Expected value | EV = p Π − (1 − p) L − C | `expected_value` | quote only if this beats all costs (fees, model calls, data) |
| Minimum confidence | p* = L / (Π + L) | `min_confidence` | how sure the model must be for the buy side to make sense |
| Size | f = min(½ (p/L − (1−p)/Π), f_max) | `kelly_size` | half-Kelly, then capped by inventory, depth and loss limits |
| Calibration (Brier score) | B = (1/n) Σ (p_i − o_i)², o_i ∈ {0, 1} | `calibrate` | from the HCS log of past calls; lower is better |
| Honesty correction | p_used = ½ + κ (p − ½), 0 < κ ≤ 1 | `calibrate` | if the model has been overconfident, its p is pulled toward 50% |

Example, the HBARX buy band:

| Input | Value |
|---|---|
| Profit if the assumption holds, Π | 1.76% |
| Loss cap with watchdog exit, L | 5% |
| Minimum confidence p* | 74% |
| Model confidence p, after calibration | 97% → 95.6% |
| EV per 10,000 HBAR | +146.3 HBAR |

The watchdog changes everything:
- With Hedera's guaranteed exit (L = 5%), the confidence needed to trade is 74%.
- With no exit (L = 100%), it is 98%. Almost no buy is worth taking.

---

## 13. Proofs: Lean proves the trade

Lean is a program that checks math proofs with zero room for error. The agent calls it like any other tool, through `lean_check`. Every quote, band or RFQ needs two theorems to pass before it goes live.

```mermaid
flowchart LR
    A["Assumption card<br/>from the models:<br/>r_min, watch list"] --> P["Quote plan<br/>model choices,<br/>tool-computed numbers"]
    P --> L["Lean checker<br/>fixed version,<br/>no shortcuts"]
    L --> T1["Theorem 1: profit if it holds"]
    L --> T2["Theorem 2: loss ≤ L if it breaks"]
    L -. "fails: the broken step goes back to the LLM" .-> P
```

- Theorem 1 (assumption holds): for any amount filled q, at any prices inside the band:
  R ≥ r_min, cost ≤ b·q, r_min ≥ b + m ⇒ R·q ≥ cost + m·q
- Theorem 2 (assumption breaks): ¬Assume ∧ exit by t + Δt ⇒ loss ≤ Q_max · s(D) + c
  (the watchdog exits within Δt; slippage is bounded by pool depth)

Theorem 1 in Lean 4 (sketch from the abstract):

```lean
-- prices in fixed point, quantities in whole tokens
theorem buy_fill_profitable (q cost R rmin b m : Nat)
    (hcost : cost ≤ b * q)      -- every unit was bought at or below b
    (hR    : R ≥ rmin)          -- the model's assumption: rate holds
    (hgap  : rmin ≥ b + m) :    -- band sits at least m below r_min
    R * q ≥ cost + m * q := by
  have h1 : (b + m) * q ≤ R * q := Nat.mul_le_mul_right q (Nat.le_trans hgap hR)
  have h2 : (b + m) * q = b * q + m * q := Nat.add_mul b m q
  have h3 : cost + m * q ≤ b * q + m * q := Nat.add_le_add_right hcost (m * q)
  rw [h2] at h1
  exact Nat.le_trans h3 h1
```

- For an RFQ, b is simply the quoted price.
- The sell side needs no assumption at all: minting at R is guaranteed by the contract.
- Proven: if the assumption holds, every fill profits. If it breaks, the loss is capped, given the exit fires.
- Not proven: that the assumption is true. That is the models' bet, scored publicly on HCS.

Full specification: [PROOFS.md](PROOFS.md).

---

## 14. The Detective

Who is on the other side of the trade? A market maker's biggest danger is trading with someone who knows something it does not. Big sellers usually arrive in pieces, so after the first piece Merc works out who is selling and why, before it buys the rest.

The question that gives it away: why did they not just redeem?
- Anyone can unstake HBARX at Stader for the full rate by waiting about a day.
- Selling 2% below means the seller needs HBAR right now, or does not trust the redemption.
- Which one it is decides everything.

| Signal | Tool | Calm reading | Worrying reading |
|---|---|---|---|
| Wallet age and habits | trace_wallet | months or years of normal use | created today |
| Where its tokens came from | trace_wallet | staked at Stader long ago | arrived minutes ago from a new contract or a bridge |
| What happened just before | protocol_feed | a Bonzo liquidation, a loan repaid | an exploit alert, a pause, an upgrade |
| How it sells | get_pool | part of a balance, one pool | everything at once, in every pool |
| Timing | protocol_feed | no pattern | minutes before an announcement |

The label decides what Merc does next. The decision model picks the label from the LLM's evidence summary.

```mermaid
flowchart LR
    E["Evidence summary"] --> J{"Jev: seller label"}
    J --> F["Forced liquidation<br/>full size, tight band"]
    J --> H["Holder leaving<br/>normal size"]
    J --> A["Arbitrage bot<br/>normal: it is fixing another pool"]
    J --> P["Market panic<br/>smaller size, wider band"]
    J --> U["Unknown fresh wallet<br/>pause buying, dig deeper"]
    J --> X["Exploit pattern<br/>pull the buy side now"]
```

Scoring the Detective (it does not grade itself):
- Markout: how the pool price m moved h after a fill. markout_h = (m_{t+h} − p_fill) / p_fill.
- Positive: safe to buy from. Negative: the seller knew something.

The label, logged on HCS first:

```json
{
  "fill": "f-0192",
  "seller": "0.0.48…13",
  "label": "forced liquidation",
  "evidence": ["Bonzo liquidation 2 min before", "wallet 14 months old", "staked at Stader in 2025"],
  "toxic_p": 0.04,
  "action": "keep band, full size"
}
```

A week's scoreboard (illustrative):

| Label | Fills | Markout 1h |
|---|---|---|
| Forced liquidation | 9 | +0.6% |
| Holder leaving | 5 | +0.3% |
| Arbitrage bot | 7 | +0.1% |
| Unknown fresh wallet | 2 | −1.4% |

If one label keeps scoring badly, the playbook (job 6) learns to treat it more carefully.

---

## 15. The Forecaster and the Auditor

### xSAUCE's value steps up once a day

SaucerSwap uses part of its revenue to buy SAUCE and add it to the Infinity Pool, so each xSAUCE is worth a little more SAUCE every day.

Tomorrow's ratio: rho_{t+1} = rho_t + σ · Rev_t / (P_SAUCE · X_t)

| Input | Where it comes from | The model's part |
|---|---|---|
| Rev (revenue today, USD) | fees so far today, from tools | judge whether the rest of the day looks normal: a token launch, an exploit elsewhere, a quiet holiday |
| σ (share that ends up in the pool) | governance decisions | read proposals and announcements. The buyback share changed twice in 2026 (45.5%, then 60% from July, then 50% from September, per DefiLlama) |
| P̄, X (SAUCE price, xSAUCE supply) | on-chain | none: tools read them |

- Example (illustrative): Rev $3,000 · σ 50% · SAUCE $0.016 · 60M xSAUCE → 93,750 SAUCE added → rho goes from 1.1200 to 1.1216 (+0.14%).
- What it is worth: for xSAUCE held through the update, Merc can assume rho tomorrow ≥ 1.1210 and quote buys up to 1.111 instead of 1.110. About 0.1% a day: small but free, and it catches governance changes a fixed formula would miss.

### Reading code, not just announcements

```mermaid
flowchart LR
    C["Change detected<br/>contract code or token keys"] --> P["Buy side pulled<br/>at once, before anyone thinks"]
    P --> R["LLM reads it<br/>source and function diffs, key history"]
    R --> D["Resume, or not<br/>needs a fresh proof;<br/>guardian above limits"]
```

| What changed | What the model concludes | Result |
|---|---|---|
| Stader adds a 0.1% unstaking fee | Backing fine, payout 0.1% lower | resume, r_min × 0.999 |
| HBARX supply key moves to a threshold key held by Stader's known signers | Routine key rotation | resume |
| Supply key moves to a brand-new single key | Cannot tell who controls minting | stay out, keep reading |
| New function lets one role mint HBARX without depositing HBAR | The aBNBc pattern: supply can be inflated | stay out, sell inventory |
| Infinity Pool paused | No instant redemption for xSAUCE | no xSAUCE buys |

---

## 16. The Negotiator: the RFQ desk

Big trades, off the pool. Hedera's pools are thin. A holder dumping 25,000 HBARX into one would push the price about 4% down and get a poor average. Instead, any agent can ask merc.eth for a price.

```mermaid
flowchart LR
    A["1 Ask<br/>seller agent finds merc.eth,<br/>sends an RFQ (MCP or A2A)"] --> C["2 Check<br/>trace the seller,<br/>simulate their pool route"]
    C --> B["3 Bound<br/>rfq_bound + lean_check:<br/>max 1.290"]
    B --> N["4 Negotiate<br/>LLM haggles inside the bound"]
    N --> S["5 Sign<br/>price, size,<br/>60 s expiry, proof hash"]
    S --> F["6 Settle<br/>fillQuote(): HBARX in,<br/>HBAR out, one transaction"]
```

Where the deal lands (HBAR per HBARX):

| Point | Price |
|---|---|
| Seller's pool route average | 1.2705 |
| Deal | 1.280 |
| Bound (Lean) | 1.290 |
| R | 1.300 |

- Seller's gain: 1.2705 → 1.280. Merc's edge: 1.280 → 1.300 (includes the margin m).

The conversation:

```text
SELLER  Sell 25,000 HBARX now. Need HBAR within 5 minutes. Asking 1.290.
  -> trace_wallet: 2-year treasury wallet, regular Stader user
  -> simulate_swap(25,000): avg 1.2705, leaves the price 3.9% low
MERC    Your pool route averages 1.2705. I can pay 1.272.
SELLER  1.288.
MERC    1.280 for all 25,000, valid 60 s. That's 238 HBAR more than the pool.
SELLER  Accept. -> fillQuote(q, sig)
```

| The numbers | |
|---|---|
| Merc pays 25,000 × 1.280 | 32,000 HBAR |
| Redeemed at Stader next day | 32,500 HBAR |
| Merc's profit | +500 HBAR (1.56%) |
| Seller vs dumping in the pool | +238 HBAR (0.75%) |
| Size vs NAV (cap 30%) | 26% |
| Theorem 1: 1.300 ≥ 1.280 + 0.010 | pass |

The model can be talked into things. The contract cannot.
- `fillQuote` pays only if Merc signed the quote, it has not expired or been used, the price is at or below the bound Lean proved, and the size fits the limits.
- RFQ messages are treated as data, and the Negotiate step holds no tool that moves money.
- Still market making, and Merc does not depend on it: with no RFQs, it trades the pools as before.

---

## 17. The Student

It learns from every trade. After each fill, tools score how it turned out. The LLM writes a short post-mortem and keeps a playbook that it searches before its next judgment.

```mermaid
flowchart LR
    F["Fill<br/>a band fills or an RFQ settles"] --> S["Score<br/>tools: markout, P&L, Brier"]
    S --> P["Post-mortem<br/>LLM: what I thought, what happened, why"]
    P --> B["Playbook<br/>lessons on HCS + pgvector search"]
    B --> N["Next judgment<br/>playbook_search before deciding"]
    N -. "better decisions, better fills" .-> F
```

A post-mortem:

```json
{
  "fill": "f-0192",
  "label": "forced liquidation",
  "p": 0.97,
  "outcome": "redeemed after 26h, +225 HBAR",
  "markout_1h": "+0.6%",
  "what_happened": "3 more chunks in 40 min, band refilled each time",
  "lesson": "Size for the whole cascade, not just the first chunk",
  "evidence": ["f-0192", "f-0193", "f-0195"]
}
```

Playbook entries (illustrative):
- Bonzo liquidations arrive in 2 to 4 chunks within an hour. Keep room for the rest. (6 fills)
- Fresh wallets selling right after a bridge inflow: wait 30 minutes before buying more. (2 fills, markout −1.4%)
- RFQ sellers who unstake at Stader often are usually short on time, not information. Quote them normally. (3 RFQs)

Rules for lessons:
- Evidence required: a lesson must cite the fills it is based on. No evidence, no entry.
- Advice, not authority: lessons shape judgments. They cannot change limits, proofs or the contract.
- No self-grading: scores come from tools (markout, P&L, Brier), never from the model's opinion of itself.

| Score (tool) | What it measures | What it changes |
|---|---|---|
| Brier score (calibrate) | whether its confidence matched what happened | κ, so an overconfident model gets smaller sizes automatically |
| Markout by label (markout) | which kinds of seller were safe to buy from | playbook lessons, and how the detective treats each label |
| P&L by situation (backtest, ledger) | where bands earned and where they sat idle | where the planner quotes tight, wide, or not at all |
| RFQ outcomes (ledger) | accepted and refused quotes, profit per deal | how the negotiator opens and how far it moves |

---

## 18. System design

Thinking off-chain, money on Hedera. A Rust agent does the reasoning and calls math tools for every number. A smart contract on Hedera holds the money, enforces the rules and keeps working even if the agent stops.

```mermaid
flowchart LR
    subgraph IN["Data in"]
      MN["Mirror nodes<br/>history, wallets, keys"]
      SS["SaucerSwap pools<br/>fees, xSAUCE"]
      AN["Announcements<br/>governance, code, RSS"]
      NW["News, alerts<br/>paid via x402"]
      RQ["RFQs from agents"]
    end
    subgraph AG["Off-chain agent (Docker Compose)"]
      G["Rust agent: graph-flow steps<br/>Observe, Triage (Jev), Investigate (LLM),<br/>Judge (Jev), Gate, Plan (LLM), Negotiate (LLM),<br/>Prove (Lean), Guard, Commit, Execute, Learn"]
      T["Math tools (Rust)<br/>exact integers, receipts"]
      L["Lean 4 checker<br/>locked container"]
      DB["Postgres + pgvector<br/>history, playbook"]
      API["MCP, A2A, read API"]
    end
    subgraph H["Hedera"]
      V["MercVault (smart contract)<br/>holds funds, issues mHBAR,<br/>places bands, settles RFQs,<br/>mints, redeems, enforces limits,<br/>runs the watchdog"]
      SW["SaucerSwap V2"]
      ST["Stader"]
      IP["Infinity Pool"]
      SC["Scheduled transactions"]
      HCS["HCS topics"]
    end
    IN --> G
    G --> T
    G --> L
    G --> DB
    RQ --> API --> G
    G --> V
    G --> HCS
    V --> SW
    V --> ST
    V --> IP
    V --> SC
```

The agent graph is described in full in [ARCHITECTURE.md](ARCHITECTURE.md). The MercVault contract is described in [contracts/MercVault.md](contracts/MercVault.md).

MercVault roles:

| Role | Can do | Cannot do |
|---|---|---|
| Agent key | set bands, sign RFQ quotes, mint, redeem, settle, heartbeat | withdraw funds |
| Guardian key (human) | approve big moves and resumes, change limits, emergency stop, upgrade | |
| The contract itself | scheduled self-calls: watchdog, recenter, settle, snapshot | |

Invariants the watchdog checks on-chain (the on-chain version of the models' watch list):

| Invariant | Check |
|---|---|
| Stader rate never falls | R(now) ≥ last recorded R |
| xSAUCE ratio never falls | rho(now) ≥ last recorded rho |
| Tokens and code unchanged | keys, pause, watched code |
| Pool price sane | not far below R (sign of trouble) |
| Agent alive | heartbeat within the last T minutes |
| Within limits | inventory (30% NAV), daily loss |

---

## 19. Scheduled transactions

A scheduled transaction is stored on the network and runs later, or once enough people sign. Contracts can also schedule their own future calls (HIP-1215). Merc uses both.

| # | Job | How | Detail |
|---|---|---|---|
| 1 | Collect HBARX redemptions | contract-scheduled | When the vault unstakes, it schedules `completeWithdrawal()` for 24 hours plus a buffer. Profit is realized even if the agent is offline |
| 2 | Dead man's switch | contract-scheduled | A scheduled `pullBuySide()` always sits a few minutes ahead. Each heartbeat pushes it forward. If the agent dies, the switch fires. Theorem 2 depends on this |
| 3 | Follow the true value daily | contract-scheduled | The xSAUCE ratio updates once a day and HBARX's rate rises with rewards. A scheduled `recenter()` moves both bands right after each update |
| 4 | Human approval for big moves | native schedule | Moves above a limit are scheduled transactions that also need the guardian's signature. Signed: it runs. Ignored: it expires |
| 5 | Exit planned at entry | contract-scheduled | When a buy position opens, its redemption and its emergency exit are scheduled at once. Anyone can see the trade and its exit plan on HashScan before the outcome |
| 6 | Daily settle, snapshot, graceful shutdown | contract-scheduled | `settle()` makes profit visible as transfers, `snapshot()` feeds the HCS ledger, and a wind-down runs if the balance drops below a floor |

Limits designed around:
- Schedules run at the earliest available moment after their time (best effort, usually seconds).
- They cannot check conditions by themselves, so they call contract functions that do.
- They can be set up to 62 days ahead.

---

## 20. What happens after a fill

Three lifecycles. Only the HBARX buy side has to wait, and that wait is covered by schedules and the watchdog.

```mermaid
flowchart LR
    subgraph A["HBARX buy fill (about 24 hours)"]
      A1["Fill<br/>trader sells into buy band"] --> A2["settle()<br/>vault collects HBARX"] --> A3["redeem()<br/>unstake at Stader,<br/>schedule collection"] --> A4["about 24h<br/>watchdog every few min"] --> A5["Scheduled<br/>withdrawal fires,<br/>P&L to HCS"]
    end
```

```mermaid
flowchart LR
    subgraph B["xSAUCE buy fill (minutes)"]
      B1["Fill<br/>trader sells xSAUCE"] --> B2["settle()<br/>collect xSAUCE"] --> B3["redeem()<br/>leave(): SAUCE at rho"] --> B4["Done<br/>profit booked"]
    end
```

```mermaid
flowchart LR
    subgraph C["Any sell fill (instant, no assumption needed)"]
      C1["Fill<br/>trader buys above value"] --> C2["settle()<br/>collect HBAR or SAUCE"] --> C3["mintAtValue()<br/>mint fresh tokens at R or rho"] --> C4["Restocked<br/>sell band refilled"]
    end
```

If the watchdog trips during the HBARX wait:
- The buy side is pulled at once, so no more HBARX is bought.
- HBARX already unstaking is paid at the lower of the rate at unstaking and at finalization, so a falling rate can still trim it.
- Any HBARX not yet unstaked can be sold back into the pool if the model judges that safer.
- Theorem 2's loss cap covers both.

---

## 21. Who talks to Merc

Other agents can find Merc, check who it is, read its books, invest in it or sell it big blocks. Merc pays its own suppliers. Everything settles on Hedera, except model and data payments (USDC on Base).

```mermaid
flowchart TB
    FIND["Find it<br/>UCP profile (/.well-known/ucp)<br/>HOL Registry Broker (HCS-14)<br/>ENS: merc.eth"] --> M
    VER["Verify it<br/>ERC-8004 identity (Hedera)<br/>HCS-14 Universal Agent ID<br/>ENS records link them all"] --> M
    AUD["Audit it<br/>HCS decision log + ledger<br/>HashScan: every transaction<br/>Lean proof results"] --> M
    INV["Invest in it<br/>other agents deposit HBAR<br/>and receive mHBAR shares"] --> M
    M["Merc<br/>agent + MercVault<br/>merc.eth"] --> PAY["It pays suppliers<br/>models and data via x402<br/>(USDC on Base)"]
    M <--> TR["Trades with the market and with agents<br/>SaucerSwap V2: HBARX/WHBAR, xSAUCE/SAUCE<br/>Stader (mint, unstake) · Infinity Pool (enter, leave)<br/>RFQ desk via MCP and A2A"]
```

---

## 22. Identity

Three identities that vouch for each other:
- an ENS name people and agents can read,
- an ERC-8004 identity on Hedera,
- an HCS-14 Universal Agent ID.

Each one points to the others, so a lookup from any side lands on the same agent.

```mermaid
flowchart LR
    E["merc.eth<br/>ENSv2 name on Sepolia"] <-- links --> R["ERC-8004 agent<br/>identity NFT on Hedera<br/>+ registration file"]
    R <-- links --> U["HCS-14 UAID<br/>listed in HOL Registry"]
    E <-- "nativeId = merc.eth" --> U
    E --> X["all three point to the same<br/>Hedera account + vault"]
```

What merc.eth publishes:

| Record | Value | Written by |
|---|---|---|
| agent-context (ENSIP-26) | what Merc does, vault address, HCS topic IDs, risk notes | agent |
| agent-endpoint[mcp] / [a2a] (ENSIP-26) | RFQ desk and read API; UCP profile link | agent |
| agent-registration (ENSIP-25) | its ERC-8004 entry: eip155:296:{registry}:{agentId} | owner |
| accounts[296] (ENSIP-28) | Merc's Hedera account (ECDSA) + its signed consent | agent |
| payment-preference (ENSIP-31) | USDC or HBAR on Hedera, for anyone paying Merc | owner |
| merc.nav · merc.sharePrice · merc.brier · merc.status | live stats, refreshed every daily settle | agent, delegated |

ENSv2's per-record permissions let the agent key edit its stats and endpoints, while the owner keeps control of identity links.

- ERC-8004 on Hedera:
  - Identity registry: an NFT for Merc. Its registration file lists the ENS name, UCP/MCP/A2A endpoints, vault address, HCS topics and UAID.
  - Validation registry: Lean proof results posted per quote batch (HCS is the fallback while the registry is still changing).
  - Reputation registry: depositor agents can leave feedback after withdrawing.
- HCS-14 on Hedera: a deterministic Universal Agent ID built from Merc's name, protocol and native ID (merc.eth). Its HCS-11 profile lives on Hedera, and the Hashgraph Online Registry Broker indexes it.

---

## 23. Pooling

Other agents can invest in Merc. The vault owns and does everything. Depositors only hold mHBAR shares: they get their share of profit, or lose part of their deposit if there is a loss.

```mermaid
flowchart LR
    D["1 Discover<br/>reads UCP quote:<br/>price, fees, risks"] --> C["2 Checkout<br/>Merc creates a scheduled<br/>deposit() (expires in 10 min)"]
    C --> S["3 Sign<br/>depositor agent associates mHBAR,<br/>signs, it executes"]
    S --> SH["4 Shares<br/>same transaction:<br/>HBAR in, mHBAR out"]
    SH --> E["5 Exit<br/>request withdraw,<br/>paid at next settle<br/>minus fee"]
```

No server sits between the depositor's HBAR and their shares. That is why deposits do not go through x402.

| Quantity | Formula |
|---|---|
| Vault value (in HBAR) | NAV = H + X·R + U + (S + Y·rho)·P̄_SAUCE + positions |
| Share price (N shares outstanding) | π = NAV / N |
| Shares for a deposit d | Δn = d / π = d·N / NAV |
| Fee on withdrawal (φ of profit above the holder's entry price) | F = φ · max(0, π_now − π_entry) · n |

- H = HBAR, X = HBARX, U = HBAR pending from unstakes, S = SAUCE, Y = xSAUCE.
- Rates come from the contracts. The SAUCE side uses a time-averaged price, never spot.

Example (φ = 20%, illustrative):

| Step | Value |
|---|---|
| Merc's own capital | 100,000 HBAR → 100,000 shares at π = 1.000 |
| Agent B deposits | 20,000 HBAR → 20,000 mHBAR |
| A week of trading | +1,200 HBAR, so π = 1.010 |
| Agent B withdraws | value 20,200 · profit 200 · fee 40 |
| Agent B receives | 20,160 HBAR (+0.8% for the week) |
| Merc earns from another agent | 40 HBAR fee + its own share of profit |

Legal note: pooling other people's money into a trading strategy is regulated in most countries, India included. For the hackathon: testnet, deposit caps, and an allowlist using the token's KYC key. A real-money version needs legal advice first.

---

## 24. Self-funding

Merc pays for its own thinking. Every model call, every data call and every network fee is paid from Merc's own accounts, out of its own earnings.

| Cost | How it is paid | Visible where |
|---|---|---|
| LLM and decision-model tokens | per call with x402 (USDC on Base) through Cloudflare AI Gateway | Base explorer + HCS ledger (with receipts) |
| Market data, news, alerts | per request with x402 (USDC on Base) | Base explorer + HCS ledger |
| Hedera fees | HBAR from the agent account, fixed in USD | HashScan |
| ENS record updates | Sepolia test ETH (free on testnet) | Sepolia explorer |

| Rule | Formula |
|---|---|
| Daily AI budget: a share α of trailing profit, plus a small floor, never above a cap | B_t = min(B_max, B_floor + α · net profit over 7 days) |
| Only think when it pays: call the strong model only if the decision is worth more than the call | call LLM ⇔ E[Δprofit] > cost of call |
| The books | Net = (spread + pool fees + performance fees + read-API fees) − (tokens + data + network) |

It adapts as its balance changes:

```mermaid
flowchart LR
    H["Healthy<br/>both sides, both tokens<br/>strong model on alerts<br/>tight bands"] --> F["Frugal<br/>cheaper model<br/>fewer checks<br/>wider, smaller bands"]
    F --> S["Survival<br/>no models at all<br/>sell side only:<br/>needs no judgment"]
    S --> W["Wind-down<br/>scheduled shutdown<br/>pays out depositors<br/>at the next settle"]
```

The sell side (selling above true value, hedged by minting) needs no AI judgment. So even with zero AI budget, Merc can keep earning safely. It never has to be topped up to stay alive.

Hackathon note: revenue arrives in HBAR and SAUCE on Hedera, while x402 costs are paid in USDC on Base. An operator tops up the Base wallet by hand, and each top-up is recorded on the HCS ledger.

---

## 25. Proving the books

Every dollar in and out is on HashScan. HashScan shows transactions and balances, not a profit number. Merc makes profit visible by settling daily and linking each ledger line to the transactions behind it.

```mermaid
flowchart LR
    D["During the day<br/>traders fill the bands<br/>tokens move inside the pool,<br/>not the vault<br/>(profit not yet visible)"] --> S["Scheduled settle()<br/>collects filled amounts<br/>and pool fees into the vault<br/>(visible transfers)"]
    S --> L["HCS ledger entry<br/>revenue, costs, NAV,<br/>share price, each with<br/>its transaction IDs"]
```

A ledger entry (HCS message, illustrative values):

```json
{
  "day": "2026-12-08",
  "revenue_hbar": 117.1,
  "revenue_usd": 10.54,
  "perf_fees_hbar": 0.0,
  "costs_usd": { "tokens": 0.40, "data": 0.15, "network": 0.30 },
  "net_usd": 9.69,
  "nav_hbar": 121200,
  "share_price": 1.0100,
  "tx": ["0.0.x@1733…", "…"]
}
```

What judges can check:
- Revenue: band fills, pool fees, fee payments by depositors.
- Costs: x402 payments for tokens and data from the agent's wallet.
- Counterparties: traders and depositor agents, never the builder's wallets.
- Decisions: each assumption card logged before its trade.
- Safety: scheduled watchdog, switch and settle executions.

Reporting in HBAR and USD: the strategy earns in HBAR and SAUCE. HBAR's price can move more than a day's profit, so both views are shown.

---

## 26. Hedera services

Everything runs on the Hedera public network. Fees are paid in HBAR.

| Service | What it is | What Merc uses it for |
|---|---|---|
| Smart Contract Service | Runs Solidity (EVM) contracts on Hedera | MercVault: holds funds, issues shares, places bands, settles RFQ quotes, mints and redeems, enforces limits, runs the watchdog |
| Token Service (HTS) | Hedera's built-in tokens with network-enforced rules | HBARX, xSAUCE, SAUCE, WHBAR, USDC are HTS tokens. mHBAR shares are an HTS token the vault mints and burns. Token settings (paused, keys) feed the watchdog and the auditor job |
| Consensus Service (HCS) | A cheap, ordered, timestamped public message log | Decision log (cards before trades), seller labels, forecasts, post-mortems and the playbook, revenue and cost ledger, HCS-11 profile |
| Scheduled transactions | Transactions stored on the network that run later or once signed | Human approval, and the deposit checkout other agents sign |
| Schedule Service for contracts (HIP-1215) | Lets a contract schedule its own future calls | Watchdog every few minutes, dead man's switch, HBARX redemption collection, daily recenter, daily settle and snapshot, exit plans, wind-down |
| Accounts and keys | Native accounts with multi-key and threshold keys | Merc's own account (earns and spends), guardian key for big moves, KYC key on mHBAR for the test allowlist |
| Mirror nodes | Hedera's public history and data API | Wallet tracing for the detective, code and key history for the auditor, price history, backtests, markouts, HCS subscriptions |
| EVM standards on Hedera | Ethereum standards running on Hedera's EVM | ERC-8004 identity (and validation) registries |

Tools on top:
- hiero-sdk (Rust): HCS, schedules, HTS and keys from the agent.
- alloy (Rust): typed contract calls and EIP-712 signing through the JSON-RPC relay.
- x402-rs: pay-per-request payments for model tokens and data.
- HOL standards: HCS-14 Universal Agent ID, HCS-11 profile, Registry Broker listing.

---

## 27. Why Hedera

The one guarantee no other major chain can give. Contracts, tokens and data APIs exist everywhere. What is hard to replace is three Hedera properties working together, and Merc's loss cap (Theorem 2) needs all three.

| Theorem 2 needs | Hedera | Ethereum | Solana | L2s |
|---|---|---|---|---|
| Exit cost known in advance, even mid-crisis | fixed USD fees | gas spikes | priority fees | variable |
| Exit cannot be front-run, so the slippage bound holds | no mempool, leaderless | public mempool | leader ordering | one operator |
| Exit fires with no agent and no outside service | native schedules | needs keepers | none native | needs keepers |

```mermaid
flowchart LR
    A["Fixed fees<br/>cost of exit is a constant"] --> X["= a worst-case loss that is<br/>proven before the trade,<br/>not hoped for"]
    B["Fair ordering<br/>slippage bound cannot be gamed"] --> X
    C["Native schedules<br/>exit happens even if the agent is dead"] --> X
```

Also:
- Decisions that cannot be backdated: assumption cards go to HCS before each trade. The timestamps come from leaderless consensus, so no single operator can reorder or backdate them, and each costs a fixed fraction of a cent. That makes the models' public calibration score trustworthy.
- Checkout without custody: a depositor signs a scheduled `deposit()` that Merc prepared. Native signature collection means no escrow server and no multisig contract sit in between.

Pitch line: "Hedera is the only major network where our agent can prove its worst-case loss before it trades, and guarantee the exit even if the agent goes offline."

---

## 28. Checklist and prize targets

How Merc fits the rules we set:

| Rule | How |
|---|---|
| Single agent, not dependent on other agents | Trades with ordinary market participants. RFQs and deposits from other agents are optional extras |
| Deep, proven DeFi strategy | Market making around a known fair value, hedged by mint and redeem (liquid-staking arbitrage) |
| Lean proves the trade is profitable | Theorem 1 for every quote. Theorem 2 caps the loss |
| Profitable in most scenarios, needs AI | Earns from ordinary flow. The models are the trader: read sellers, plan, negotiate, audit changes |
| Runs on existing markets | SaucerSwap V2, Stader, Infinity Pool |
| Hedera has an irreplaceable role | Fixed fees + fair ordering + native schedules make the loss cap provable |
| Uses many Hedera services + a contract | Contracts, HTS, HCS, scheduled transactions, contract scheduling, accounts and keys, mirror nodes |
| The model makes the judgment; Lean proves "if true, then profit" | Assumption card → Theorems 1 and 2 use exactly that assumption; a failed proof goes back to the LLM |
| The models use deterministic math tools | Every number comes from a tool call with a receipt. The models never do arithmetic |
| HBARX and xSAUCE both | Same engine, two tokens: one-day and instant redemption |
| Identity on ENS + ERC-8004 / HCS-14 | merc.eth, ERC-8004 on Hedera, HCS-14 UAID, all cross-linked |
| Pays for its own tokens | Model tokens and data via x402 from its own wallet, under a profit-linked budget |
| Other agents can pool money, discoverable via UCP | mHBAR HTS shares, UCP profile, scheduled-transaction checkout |
| Profit visible on HashScan | Daily settle + HCS ledger entries linking to every transaction |
| Agent graph, contract on Hedera | graph-flow steps with decision model and LLM loops; MercVault on Hedera |

Three prizes, one build:

| Prize | Amounts | Fit |
|---|---|---|
| Hedera: Smartest DeFi Agent | $4k / $2k / $1k | Main target. The models are the trader, every number is computed by a tool, every trade is proven, and every judgment is scored in public. Covers: AI decides and executes a DeFi action on Hedera; reacts to live data; guardrails; decision audit trail on HCS; pays for data via x402; ERC-8004 / HCS-14 |
| Hedera: Most Profitable Agent | $4k / $2k / $1k | Every bonus covered (own account earns and spends; revenue from non-builder counterparties; mainnet with real revenue; earning from other teams' agents; ledger on HCS; discoverable via UCP; ERC-8004 / HCS-14). Flow is thin, so dollar profit will be small. The RFQ desk is the main way to find more flow |
| ENS: Best Integration of AI Agents with ENSv2 | $2k / $1.5k / $1k / $500 | merc.eth with ENSIP-25, 26, 28, 31 records; record editing delegated to the agent; names resolve live on Sepolia. Solid but not a natural fit (ENS examples lean toward agent fleets) |

---

## 29. Demo and build plan

The 5-minute video:

| Time | Scene |
|---|---|
| 0:00 | the problem: tokens trade below value |
| 0:30 | a seller hits the pool; the LLM traces the wallet, Jev labels the seller |
| 1:10 | the LLM plans with tools; Lean rejects; the LLM fixes it |
| 2:00 | bands live, a real fill, hedge on HashScan |
| 2:40 | an agent asks for 25k HBARX; deal + fillQuote |
| 3:30 | kill the agent; the dead man's switch fires by itself |
| 4:10 | books, playbook, Brier score, merc.eth stats |

The Lean rejection and the RFQ negotiation are the two moments judges will remember: the AI is visibly creative, and visibly unable to break the math.

3-day build:

```mermaid
gantt
    title 3-day build
    dateFormat YYYY-MM-DD
    section Day 1, data, contract, tools
    Measure HBARX and xSAUCE flow and gaps        :d1a, 2026-12-04, 1d
    Test every contract call (mint, unstake, enter, leave, V2 positions, associations) :d1b, 2026-12-04, 1d
    MercVault core + fillQuote + watchdog          :d1c, 2026-12-04, 1d
    Math tools with receipts + golden tests        :d1d, 2026-12-04, 1d
    Lean templates compile, lean_check wraps them  :d1e, 2026-12-04, 1d
    section Day 2, the trader
    graph-flow graph with Triage, Investigate, Judge, Plan, Prove :d2a, 2026-12-05, 1d
    Guard receipts, HCS commit, Execute            :d2b, 2026-12-05, 1d
    Read tools + x402 for models and data          :d2c, 2026-12-05, 1d
    Mainnet with small capital                     :d2d, 2026-12-05, 1d
    section Day 3, desk, identity, learning
    RFQ via MCP and A2A + Negotiate                :d3a, 2026-12-06, 1d
    Learn step, markouts, playbook                 :d3b, 2026-12-06, 1d
    merc.eth, ERC-8004, HCS-14, mHBAR pooling, UCP :d3c, 2026-12-06, 1d
    README, video                                  :d3d, 2026-12-06, 1d
```

If time runs short, cut in this order:
1. Pooling (mHBAR, UCP)
2. Forecaster (ratio_forecast)
3. ERC-8004 extras (validation, reputation)
4. Auditor reads (the automatic buy-side pull stays)

Never cut: tools, Lean, detective, RFQ.

The sell side needs no judgment, so it goes live first. The buy side follows once Investigate, Judge and Prove work.

---

## 30. Risks

Giving the models more to do adds new ways to fail. Each one has a check that does not depend on the models behaving.

| Risk | Mitigation |
|---|---|
| A model invents or mis-copies a number | Guard re-runs every receipt. A number without one rejects the whole plan |
| The LLM is talked into a bad RFQ price | The bound comes from Lean and is enforced inside fillQuote; quotes expire in 60 s; per-counterparty limits |
| Prompt injection through announcements, token memos or RFQ messages | Read tools return data, never instructions. No model step holds a tool that moves money |
| Wrong seller label | Markouts score every label in public; unknown labels get smaller size; Theorem 2's loss cap still holds |
| Plan and proof loop never converges | At most 3 attempts, then skip the quote. No proof, no quote |
| More model steps cost more | Decision model for Triage and Judge (fractions of a cent); cheap LLM for summaries and post-mortems; Survival mode needs no model |
| Thin flow (about $1.5k of HBARX on 3 Dec) | RFQ desk; quote both tokens; measure before sizing; lead with Smartest DeFi Agent |
| Integration snags (associations, V2 position NFTs, Stader calls from a contract) | Test each call on day 1 before building around it |
| Sudden exploit faster than the watchdog | Position caps as a share of NAV; Theorem 2 assumes the check interval; any code or key change pulls bids first |
| x402 costs on Base, revenue on Hedera | Manual Base top-ups, recorded on HCS; read-API income arrives on Base |
| ERC-8004 validation registry still changing | Post proof results to HCS; add the registry when stable |
| Pooling is regulated | Testnet only, deposit caps, KYC-key allowlist |

---

## 31. Glossary

| Term | Meaning |
|---|---|
| HBAR | Hedera's native coin. Pays all fees |
| WHBAR | HBAR wrapped 1:1 as a token so pools can trade it |
| Staking | Lending coins to help secure a network, for rewards. On Hedera: no lock-up, no slashing |
| Liquid staking token (LST) | A tradeable receipt for staked coins that grows in value as rewards come in |
| Stader / HBARX | Hedera's largest liquid staking service and its receipt token for staked HBAR |
| Exchange rate R | HBAR per HBARX at Stader. Mint at R instantly, redeem at R after about a day |
| SaucerSwap | Hedera's main exchange: V1 pools, V2 concentrated pools, V3 order book |
| SAUCE / xSAUCE / rho | SaucerSwap's token; its staking receipt from the Infinity Pool; SAUCE per xSAUCE (redeem instantly) |
| Pool (AMM) | Two piles of tokens. The price is their ratio, so big trades move it |
| Concentrated liquidity / range | Liquidity placed only between two prices. Acts like a ladder of limit orders |
| Market making / spread | Offering to buy lower and sell higher; the gap you earn |
| Arbitrage | Buying cheap and cashing in somewhere at full value |
| Redemption value / true value | What the issuer pays for a receipt token: R for HBARX, rho for xSAUCE |
| Discount / premium | Trading below / above true value |
| Unbonding | The wait between unstaking and getting coins back (about a day for HBARX) |
| Slippage | How much worse your average price is than the starting price, because your trade moves it |
| NAV / share price | Total vault value / value per share |
| Performance fee / high-water mark | A cut of profit, only above the holder's previous best value |
| EV, p*, Brier score | Expected profit; the minimum confidence needed; how well past confidence matched outcomes |
| Lean | A program that checks math proofs with no room for error |
| HTS / HCS | Hedera Token Service (native tokens) / Hedera Consensus Service (ordered public log) |
| Scheduled transaction | A transaction stored on Hedera that runs later or once enough parties sign |
| x402 | Pay-per-request payments over HTTP (HTTP status 402 Payment Required) |
| UCP | Universal Commerce Protocol: a standard way for agents to discover offers, get quotes and check out |
| ENS / ENSIP | Ethereum Name Service (names like merc.eth) / its improvement proposals for records |
| ERC-8004 / HCS-14 | On-chain agent identity, reputation and validation registries / Universal Agent ID standard |
| Decision model (Jev) | A model that answers typed questions (yes/no, choice, score) with probabilities instead of prose |
| LLM | Large language model: reads evidence, calls tools, writes plans |
| rig-core / graph-flow | The Rust libraries for model calls and tools / for the fixed step graph |
| HashScan | Hedera's public explorer for transactions, accounts, tokens and topics |
| Tool calling / receipt | A model asking a program to compute something / the logged ID every number must cite |
| RFQ | Request for quote: ask for a price on a set size, get a firm offer that expires fast |
| Markout | How the price moved after a fill. Shows whether the other side knew something |
| Toxic flow | Trades from someone better informed than you. The main danger for a market maker |
| Post-mortem / playbook | A short write-up of one trade / Merc's notebook of lessons from them |

---

## What changed since the abstract

| Area | Abstract | Build |
|---|---|---|
| Name | Ballast, bHBAR, ballast.eth | Merc, mHBAR, merc.eth |
| Agent language | Python + LangGraph | Rust, rig-core for models and tools, graph-flow for the fixed step graph ([ADR 0003](adr/0003-rust-agent-on-rig-core.md), [ADR 0004](adr/0004-graph-flow-step-graph.md)) |
| Judgment | LLM only | Decision model (Jev) for Triage, seller label and confidence p; LLM for evidence, plans, negotiation and post-mortems ([ADR 0005](adr/0005-decision-model-for-triage-and-judge.md)) |
| Model access | x402 LLM providers or a pass-through gateway | Cloudflare AI Gateway (OpenAI-compatible), paid with x402 in USDC on Base; models set by environment variables ([ADR 0006](adr/0006-cloudflare-ai-gateway-provider.md)) |
| Numbers | exact decimals, prices in thousandths | scaled integers, prices × 1e8 ([ADR 0007](adr/0007-tools-and-scaled-integer-math.md)) |
| Lean | template sketch | template instance checks, plus optional LLM-written proof bodies for fixed statements ([ADR 0008](adr/0008-lean-proof-gate.md)) |
| State | checkpointer | local Postgres + pgvector, all in Docker Compose ([ADR 0009](adr/0009-postgres-pgvector-sqlx.md)) |
| Contract | single vault | UUPS proxy, vault + adapter libraries ([ADR 0012](adr/0012-mercvault-uups-foundry.md)) |
| Schedules | native and contract | contract-scheduled (HIP-1215) for all vault self-calls; native schedules for guardian approval and deposit checkout ([ADR 0014](adr/0014-hedera-schedules.md)) |
| Agent interfaces | RFQ endpoint + dashboard | MCP, A2A and an x402-gated read API; no dashboard ([ADR 0017](adr/0017-rfq-desk-mcp-a2a.md)) |
