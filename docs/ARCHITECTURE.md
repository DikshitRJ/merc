# Architecture

How Merc is built. For the idea and the DeFi concepts, read [IDEA.md](IDEA.md) first.

- Thinking happens off-chain, in one Rust binary that runs in Docker Compose.
- Money lives on Hedera, in the MercVault contract.
- The vault keeps working (watchdog, dead man's switch, settle) when the agent is down.

---

## 1. System context

```mermaid
flowchart LR
    subgraph EXT["Outside world"]
      TR["Traders<br/>swap in SaucerSwap pools"]
      AG["Other agents<br/>RFQ sellers, depositors, readers"]
      GU["Guardian<br/>human EOA"]
    end
    subgraph LOCAL["Local machine: docker compose"]
      M["merc (Rust binary)"]
      PG[("Postgres 18<br/>+ pgvector")]
      LC["lean-checker<br/>no network"]
    end
    subgraph CF["Cloudflare AI Gateway"]
      LLM["LLMs<br/>gpt-oss-120b / 20b"]
      JEV["Decision model<br/>typesafe/jev"]
      EMB["Embeddings<br/>bge-m3"]
    end
    subgraph HED["Hedera"]
      V["MercVault (UUPS proxy)"]
      PROT["Stader · Infinity Pool · SaucerSwap V2"]
      HCS["HCS topics"]
      MIR["Mirror nodes"]
      HSS["Schedule service"]
    end
    BASE["Base: USDC for x402"]
    SEP["Sepolia: merc.eth"]
    FEEDS["Feeds: RSS, APIs, paid x402"]

    M --> PG
    M --> LC
    M -- "x402 (USDC)" --> CF
    M --> V
    M --> HCS
    M --> MIR
    M --> FEEDS
    M --> SEP
    CF -. payments .-> BASE
    AG -- "MCP / A2A / read API (x402)" --> M
    AG -- "fillQuote, deposit" --> V
    TR --> PROT
    V --> PROT
    V --> HSS
    HSS --> V
    GU --> V
```

| Part | Runs where | Owns |
|---|---|---|
| `merc` binary | Docker, local | judgment, plans, proofs requests, HCS posts, agent-key transactions |
| Postgres + pgvector | Docker, local | graph sessions, receipts, history, playbook embeddings |
| lean-checker | Docker, local, no internet | Lean 4 checks of plans |
| Cloudflare AI Gateway | Cloudflare | LLM, decision model, embeddings (paid with x402) |
| MercVault | Hedera | all funds, mHBAR shares, limits, bands, RFQ settlement, watchdog |
| HCS topics | Hedera | the public record of every decision, label, ledger day and lesson |

---

## 2. Containers

```mermaid
flowchart TB
    subgraph compose["docker compose: deploy/docker-compose.yml"]
      subgraph agent["agent container"]
        BIN["merc run"]
        PR["/app/prompts (read-only mount)"]
        CFG["/app/config (read-only mount)"]
      end
      PG[("postgres<br/>internal network 'db', no port")]
      LC["lean-checker<br/>internal network 'lean', no port,<br/>read-only FS, 2 CPU, 1 GB"]
    end
    BIN -- "sqlx, scram-sha-256<br/>(internal network 'db')" --> PG
    BIN -- "HTTP POST /check<br/>(internal network 'lean')" --> LC
      CF["tunnel<br/>cloudflared, no port"]
    CF -- "http://agent:8080<br/>(network 'edge')" --> BIN
    NETC["Cloudflare edge<br/>TLS on your hostname"] -- "outbound tunnel" --- CF
    BIN -- "network 'egress'" --> NET["Hedera, models, Base, Sepolia"]
```

- `agent` reads prompts, skills and feeds from mounted folders. Editing a file on the host and sending `SIGHUP` reloads them.
- `lean-checker` sits on the internal `lean` network. It can answer the agent and nothing else.
- `postgres` sits on the internal `db` network. Only the agent reaches it, with a password (scram-sha-256). It has no host port and no internet.
- No container publishes a host port. Clients reach the agent through the Cloudflare Tunnel, which ends TLS at Cloudflare. For local use without the tunnel, `deploy/docker-compose.local.yml` publishes the agent on `API_PUBLISH` (`127.0.0.1:8080`).
- The agent alone joins `egress` for outbound calls. Only the tunnel shares `edge` with it.
- Models are the only service outside the machine (Cloudflare).

---

## 3. Inside the binary

```mermaid
flowchart BT
    MATH["merc-math<br/>pure integer math"]
    DOM["merc-domain<br/>types"]
    CHAIN["merc-chain<br/>hiero-sdk, alloy, mirror"]
    STORE["merc-store<br/>sqlx, pgvector"]
    MOD["merc-models<br/>LLM, Jev, embeddings, x402, prompts"]
    TOOLS["merc-tools<br/>rig tools + receipts"]
    GRAPH["merc-graph<br/>graph-flow steps"]
    API["merc-api<br/>MCP, A2A, read API, UCP"]
    BIN["merc (bin)<br/>config, wiring, loops"]
    DOM --> MATH
    CHAIN --> DOM
    STORE --> DOM
    MOD --> DOM
    TOOLS --> MATH
    TOOLS --> CHAIN
    TOOLS --> STORE
    TOOLS --> MOD
    GRAPH --> TOOLS
    API --> GRAPH
    API --> STORE
    BIN --> API
    BIN --> GRAPH
```

Arrows point from a crate to what it depends on. Rules are in [CODEBASE.md](CODEBASE.md#module-rules).

Three loops run inside the binary (tokio tasks):

| Loop | Cadence | Does |
|---|---|---|
| Tick loop | every `TICK_SECS` (45 s) | starts one tick session of the step graph |
| RFQ sessions | on each incoming RFQ | starts one RFQ session of the step graph, in parallel with ticks |
| Background jobs | timers | heartbeat (`HEARTBEAT_SECS`), feed polling, HCS mirror subscription, markout scoring, embedding backfill |
| API server | always | MCP, A2A, read API, UCP, agent card |

---

## 4. The step graph

Built on graph-flow. Each step is a graph-flow task. Edges are fixed in code; only the step contents use models. The session state is stored in Postgres after every step, so a crash resumes mid-tick.

### 4.1 Tick graph

```mermaid
flowchart TD
    START(["tick starts<br/>every 30 to 60 s"]) --> OBS["1 Observe<br/>plain code"]
    OBS --> TRI{"2 Triage<br/>Jev noul"}
    TRI -- "p below TRIAGE_THRESHOLD<br/>quiet" --> LRN
    TRI -- "worth a look" --> INV["3 Investigate<br/>LLM ⟲ read tools"]
    INV --> JDG{"4 Judge<br/>Jev: choice label + noul p<br/>then calibrate(p)"}
    JDG -- "p within 0.15 of 0.5<br/>and no second look yet" --> SL["Second look<br/>LLM ⟲ read tools"]
    SL --> JDG
    JDG -- "label = exploit_pattern" --> PULL
    JDG --> GATE{"Gate<br/>min_confidence tool:<br/>p ≥ p*?"}
    GATE -- "no" --> PULL["Pull buy side<br/>sell side keeps running"]
    PULL --> COM
    GATE -- "yes" --> PLAN["5 Plan<br/>LLM ⟲ compute + simulate tools"]
    PLAN --> PROVE{"6 Prove<br/>lean_check<br/>Theorems 1 and 2"}
    PROVE -- "fail, attempts left<br/>error goes back" --> PLAN
    PROVE -- "fail 3 times<br/>no quote" --> LRN
    PROVE -- "pass" --> GRD{"7 Guard<br/>re-run receipts,<br/>limits, budget"}
    GRD -- "receipt or limit fails" --> LRN
    GRD -- "big move" --> APR["Guardian approval<br/>scheduled tx, session waits"]
    APR -- "signed" --> COM
    APR -- "expired" --> LRN
    GRD -- "ok" --> COM["8a Commit<br/>card + plan + proof hash → HCS"]
    COM --> EXE["8b Execute<br/>setBands / pullBuySide /<br/>redeem / mintAtValue"]
    EXE --> LRN["9 Learn<br/>tools + cheap LLM"]
    LRN --> END(["tick ends"])
```

### 4.2 RFQ graph

Implemented in `merc-graph` (`rfq*.rs`). Negotiate is code: it offers at or below the bound and waits for the seller. A failed Prove declines. An RFQ above the guardian threshold is declined, because a quote cannot wait for a guardian. Guard and Execute of ticks and RFQs share one Postgres advisory lock. LLM-written reply text arrives with the model wiring (#10).

```mermaid
flowchart TD
    IN(["RFQ arrives<br/>MCP or A2A"]) --> INT["Intake<br/>validate, rate-limit,<br/>store transcript"]
    INT --> INV["Investigate (short)<br/>LLM ⟲ trace_wallet, simulate_swap"]
    INV --> JDG{"Judge<br/>Jev label + p"}
    JDG --> GATE{"Gate p ≥ p*?"}
    GATE -- "no" --> DEC["Decline politely"] --> LRN
    GATE -- "yes" --> BND["Bound<br/>rfq_bound + lean_check"]
    BND --> NEG["Negotiate<br/>LLM ⟲ compute + simulate,<br/>counter-offers ≤ bound,<br/>max RFQ_MAX_ROUNDS"]
    NEG -- "seller replies" --> NEG
    NEG -- "agreed" --> PROVE{"Prove<br/>Theorem 1 at the quoted price"}
    PROVE -- "fail" --> NEG
    PROVE -- "pass" --> GRD{"Guard<br/>inventory lock"}
    GRD --> COM["Commit<br/>card + quote + proof → HCS"]
    COM --> SIGN["Execute<br/>sign_quote (EIP-712), 60 s expiry"]
    SIGN --> WAIT["Seller calls fillQuote<br/>on MercVault"]
    WAIT --> LRN["Learn"]
    NEG -- "no deal" --> LRN
```

- RFQ sessions run in parallel with tick sessions.
- Guard and Execute take a Postgres advisory lock (`pg_advisory_xact_lock(inventory)`), so inventory and limit checks never race.
- A quote expires in 60 s on-chain. The seller pays gas for `fillQuote`.

### 4.3 Steps in detail

| # | Step | Who | Tools / output | Next |
|---|---|---|---|---|
| 1 | Observe | plain code | `get_rates`, `get_pool`, recent swaps, token keys, code hashes. Writes an `observations` row. If a key or code hash changed, calls `vault.watchdog()` so the contract pulls the buy side before anything thinks | Triage |
| 2 | Triage | Jev (`prompts/decisions/triage.json`) | `needs_decision` p and `urgency`. A gap of `TRIAGE_GAP_BPS` or more, a key/code change or an RFQ always reaches Triage. Costs fractions of a cent | Investigate if p ≥ `TRIAGE_THRESHOLD`, else Learn |
| 3 | Investigate | strong LLM ⟲ read tools | evidence summary, plain text, ≤ 250 words, facts with receipt ids | Judge |
| 4 | Judge | Jev (`prompts/decisions/judge.json`) | `seller_label` (6 options) and `rate_holds` p; then `calibrate(p)` → p_used. Near 50/50 (`SECOND_LOOK_BAND`) triggers one second look | Gate, Second look, or Pull |
| 4b | Gate | tool | `min_confidence(Π, L)` → p*. p_used < p*: pull the buy side, keep the sell side | Plan or Pull |
| 5 | Plan | strong LLM ⟲ compute + simulate tools | plan JSON (bands, size, pool, exit route), every number with a receipt. Plan then cuts each band to its side of the pool price with `cap_band`, and drops a band with no room | Prove |
| 5b | Negotiate | strong LLM ⟲ tools | counter-offers inside the bound (RFQ graph only) | Prove |
| 6 | Prove | `lean_check` | template check of Theorems 1 and 2, or the LLM's proof body. Fails go back to Plan, at most `PROVE_MAX_ATTEMPTS` (3) | Guard, Plan, or Learn |
| 7 | Guard | plain code | re-runs every receipt and compares hashes; checks limits (30% NAV, daily loss) and AI budget. Big moves (`LIMIT_GUARDIAN_ABOVE_HBAR`) create a native scheduled transaction for the guardian and pause the session | Commit, Approval, or Learn |
| 8 | Commit + Execute | plain code | reads the pool price again and stops if it moved onto a band. Then posts card, plan and proof hash to HCS first (waits for consensus). Then `setBands` / `pullBuySide` / `redeem` / `mintAtValue`, or signs the RFQ quote | Learn |
| 9 | Learn | tools + cheap LLM | markout, P&L, Brier. Post-mortem and playbook entry only when a fill happened, and only with cited evidence | end |

Running alongside the graph, scheduled on Hedera (not part of graph-flow):
- the dead man's switch, pushed forward by each heartbeat,
- the watchdog, every `watchdogInterval`,
- the daily recenter after the xSAUCE update,
- the daily settle and snapshot,
- HBARX withdrawal collection.

### 4.4 Session state

One struct per session, serialised to JSONB by graph-flow's Postgres session store.

```text
TickState {
  session_id, kind (Tick | Rfq), started_at,
  snapshot: Observation            // rates R, rho; pools; recent swaps; keys; code hashes
  triage: Option<TriageAnswer>     // p, urgency, reason
  evidence: Option<Evidence>       // summary text, receipt ids, embedding id
  judgment: Option<Judgment>       // label, label probs, p_raw, p_used, second_look_used
  gate: Option<GateResult>         // p_star, pass
  card: Option<AssumptionCard>     // token, r_min, horizon_h, watch list, label, p_used, prompt hashes
  plan: Option<Plan>               // bands, size, pool, exit route, number → receipt map
  prove: ProveState                // attempts, last error, proof hash
  guard: Option<GuardResult>       // receipts ok, limits ok, needs guardian
  rfq: Option<RfqContext>          // counterparty, transcript, bound, offer
  actions: Vec<ExecutedAction>     // tx ids
  receipts: Vec<ReceiptId>
  budget: BudgetSnapshot           // mode, spent today, remaining
}
```

### 4.5 Tool scopes

Set in `prompts/tools/scopes.json`. Locked tools are compiled only into the Execute step and can never be listed there.

| Step | Tools |
|---|---|
| Investigate, Second look | read tools: `get_rates`, `get_pool`, `recent_swaps`, `trace_wallet`, `token_info`, `contract_changes`, `protocol_feed`, `read_feed_item`, `playbook_search`, `query_history` |
| Plan | compute, simulate, `lean_check`, `playbook_search`, `query_history` |
| Negotiate | `trace_wallet`, `simulate_swap`, `rfq_bound`, `fill_profit`, `expected_value`, `kelly_size`, `query_history`, `lean_check` |
| Learn | `markout`, `pnl`, `brier`, `query_history`, `playbook_search`, `propose_lesson` |
| Execute only (locked) | `set_bands`, `pull_buy_side`, `sign_quote`, `redeem`, `mint_at_value`, `post_hcs`, `heartbeat` |

Full tool specifications: [TOOLS.md](TOOLS.md).

---

### 4.6 What M3 implements

The tick graph runs end to end with fake models ([ADR 0028](adr/0028-tick-graph-step-contract-and-fake-models.md)).

- Observe skips Triage when the gap is below `TRIAGE_GAP_BPS` and no key or code hash changed. The tick ends as `quiet` and no model runs.
- Gate: profit Π is the gap less the pool fee and the margin, in bps. Loss L is `GATE_LOSS_BPS` (500). `min_confidence(Π, L)` gives `p*`.
- Prove sends one `lean_check` per band and one for the exit loss. The card's proof hash is the single hash, or SHA-256 over the hashes in check order.
- Guard uses the stricter of the `LIMIT_*` settings and the vault limits. It reads NAV from the vault. A buy band above the inventory limit, or a loss bound above the daily loss limit, ends the tick as `rejected`.
- Gate ends in Pull when the gap leaves no edge after the pool fee and the margin (the margin rounds up).
- Prove also checks that the plan token and pool match the card, and that the `exit_loss_bound` receipt is for the plan pool and covers the whole bought position.
- A plan whose size is above `guardianAbove` is committed to HCS and then scheduled for the guardian. Size is the buy amount plus the sell amount at the rate, rounded up, as in `MercVault.setBands`. The tick ends as `awaiting_guardian`.
- M4 adds the AI budget check. Triage reads the budget mode. In Survival or Wind-down no model runs and the tick ends as `no_trade`. Learn stores the tick's x402 payments and posts them to the ledger topic.
- Not yet: the Postgres advisory lock for RFQ sessions (M5), post-mortems and Brier in Learn (M5).

---

## 5. Main flows

### 5.1 A seller hits the pool

```mermaid
sequenceDiagram
    autonumber
    participant T as Tick loop
    participant G as Step graph
    participant J as Jev
    participant L as LLM
    participant TL as Tools
    participant LC as lean-checker
    participant H as HCS
    participant V as MercVault
    T->>G: start tick session
    G->>TL: Observe: get_rates, get_pool, swaps
    G->>J: triage.json (snapshot)
    J-->>G: needs_decision p = 0.94
    G->>L: investigate.md + read tools
    loop tool rounds
      L->>TL: trace_wallet, token_info, contract_changes, playbook_search
      TL-->>L: data + receipt ids
    end
    L-->>G: evidence summary
    G->>J: judge.json (snapshot + summary)
    J-->>G: forced_liquidation, p = 0.97
    G->>TL: calibrate(0.97) → 0.956, min_confidence → p* 0.740
    G->>L: plan.md + compute tools
    L->>TL: fill_profit, exit_loss_bound, kelly_size
    L-->>G: plan (numbers cite receipts)
    G->>LC: POST /check
    LC-->>G: FAIL hgap
    G->>L: plan.md + Lean error
    L-->>G: plan' (lower band)
    G->>LC: POST /check
    LC-->>G: PASS T1, T2
    G->>TL: Guard re-runs receipts, checks limits
    G->>H: card + plan + proof hash (wait for consensus)
    G->>V: setBands(HBARX, buy, sell, proofHash)
    G->>G: Learn
```

### 5.2 RFQ

```mermaid
sequenceDiagram
    autonumber
    participant S as Seller agent
    participant API as merc-api (MCP/A2A)
    participant G as RFQ session
    participant L as LLM
    participant LC as lean-checker
    participant H as HCS
    participant V as MercVault
    S->>API: request_quote(HBARX, 25,000)
    API->>G: start RFQ session
    G->>L: investigate (short) + Jev judge + gate
    G->>LC: rfq_bound → 1.290 checked
    loop up to RFQ_MAX_ROUNDS
      G->>L: negotiate.md + transcript
      L-->>API: counter-offer ≤ bound
      API-->>S: offer
      S->>API: reply
    end
    G->>LC: Theorem 1 at 1.280
    G->>H: card + quote + proof hash
    G-->>API: signed EIP-712 quote (60 s)
    API-->>S: quote + signature
    S->>V: approve HBARX, fillQuote(quote, sig)
    V-->>S: 32,000 HBAR
    V->>V: redeem at Stader, schedule completeWithdrawal
```

### 5.3 Deposit and withdraw (mHBAR)

```mermaid
sequenceDiagram
    autonumber
    participant D as Depositor agent
    participant API as merc-api (UCP)
    participant HS as Hedera schedules
    participant V as MercVault
    D->>API: UCP checkout (amount)
    API->>HS: ScheduleCreate(ContractExecute deposit(), payer = depositor, expires 10 min)
    API-->>D: schedule id
    D->>HS: associate mHBAR, ScheduleSign
    HS->>V: deposit() with HBAR
    V-->>D: mHBAR at share price π
    Note over D,V: later
    D->>V: requestWithdraw(shares)
    V->>V: settle() (scheduled daily)
    V-->>D: HBAR = shares × π − fee on profit
```

- Depositors take the vault's result: their shares rise with profit and fall with loss.
- Depositors never touch bands, quotes or hedges.

### 5.4 Safety: watchdog and dead man's switch

```mermaid
sequenceDiagram
    autonumber
    participant A as Agent (heartbeat job)
    participant V as MercVault
    participant HSS as Schedule service (0x16b)
    A->>V: heartbeat()
    V->>HSS: deleteSchedule(old switch)
    V->>HSS: scheduleCall(pullBuySide(0), now + DEAD_MAN_DELAY)
    Note over A: agent crashes, no more heartbeats
    HSS->>V: pullBuySide(0) fires
    V->>V: remove all buy bands, pause buying
    loop every watchdogInterval
      HSS->>V: watchdog()
      V->>V: check invariants
      V->>HSS: scheduleCall(watchdog(), next)
    end
```

---

## 6. Data model

Postgres tables (sqlx migrations in `agent/migrations/`). graph-flow manages its own session table.

```mermaid
erDiagram
    ticks ||--o{ observations : has
    ticks ||--o{ receipts : records
    ticks ||--o| evidence : produces
    ticks ||--o| judgments : produces
    judgments ||--o| cards : "becomes"
    cards ||--o{ plans : "tried as"
    plans ||--o{ actions : "executed as"
    rfqs ||--o{ quotes : offers
    rfqs ||--o| cards : "uses"
    actions ||--o{ fills : "results in"
    quotes ||--o| fills : "filled as"
    fills ||--o{ markouts : "scored by"
    fills }o--o{ post_mortems : "cited by"
    post_mortems ||--o{ lessons : yields
    ticks ||--o{ payments : costs
    feeds ||--o{ feed_items : publishes
    hcs_messages }o--|| cards : mirrors

    ticks {
        uuid id PK
        text kind
        timestamptz started_at
        text outcome
    }
    observations {
        uuid id PK
        uuid tick_id FK
        text token
        numeric rate_e8
        numeric pool_price_e8
        int gap_bps
        jsonb snapshot
    }
    receipts {
        uuid id PK
        uuid tick_id FK
        text tool
        jsonb input
        jsonb output
        bytea hash
        timestamptz at
    }
    evidence {
        uuid id PK
        uuid tick_id FK
        text summary
        vector embedding
    }
    judgments {
        uuid id PK
        uuid tick_id FK
        text label
        jsonb label_probs
        int p_raw_ppm
        int p_used_ppm
        bool second_look
        bool held
        timestamptz resolved_at
    }
    cards {
        uuid id PK
        text token
        numeric r_min_e8
        int horizon_h
        jsonb watch
        jsonb prompt_hashes
        bigint hcs_seq
    }
    plans {
        uuid id PK
        uuid card_id FK
        jsonb body
        text proof_status
        bytea proof_hash
        int attempt
    }
    actions {
        uuid id PK
        uuid plan_id FK
        text call
        text tx_id
        text status
    }
    rfqs {
        uuid id PK
        text counterparty
        text token
        numeric amount
        jsonb transcript
        text status
    }
    quotes {
        uuid id PK
        uuid rfq_id FK
        numeric price_e8
        numeric bound_e8
        bigint nonce
        timestamptz expiry
        bytea signature
    }
    fills {
        uuid id PK
        text source
        text token
        text side
        numeric amount
        numeric avg_price_e8
        text tx_id
        text label
    }
    markouts {
        uuid fill_id FK
        int horizon_s
        int markout_bps
    }
    post_mortems {
        uuid id PK
        jsonb body
        vector embedding
    }
    lessons {
        uuid id PK
        text text
        uuid_array evidence_fills
        vector embedding
        bigint hcs_seq
    }
    payments {
        uuid id PK
        text kind
        text model
        bigint usd_micros
        text base_tx
    }
    feeds {
        text id PK
        text kind
        bool enabled
    }
    feed_items {
        uuid id PK
        text feed_id FK
        text title
        text body
        text summary
        vector embedding
    }
    hcs_messages {
        text topic
        bigint seq
        timestamptz consensus_at
        jsonb body
    }
```

- Money columns are `numeric(39, 0)` holding the exact integer (1e8 prices, base-unit amounts). Never `float`. `merc-store` reads them as text and parses `u128` or `i128`.
- USD costs are integer micro-USD (`usd_micros`).
- `actions` has the idempotency key (`tick_id`, `step`, `call`). A resumed session finds the row and does not send again.
- `post_mortem_fills` joins post-mortems and the fills they cite. A lesson needs at least one cited fill, and every cited fill must be closed.
- `judgments.held` fills in when the horizon ends. Brier and κ read the last 50 resolved rows.
- Vector columns are `vector(1024)` (`EMBEDDING_DIM`) with HNSW cosine indexes.
- Probabilities are stored as parts per million (`*_ppm`).
- The `query_history` tool maps typed filters onto fixed prepared statements over these tables. The LLM never writes SQL.

### HCS topics

| Topic env var | Messages | Written |
|---|---|---|
| `HCS_TOPIC_DECISIONS` | assumption cards, plans, proof hashes, RFQ quotes | before every trade |
| `HCS_TOPIC_JUDGMENTS` | triage answers, seller labels, p_raw, p_used | every Judge |
| `HCS_TOPIC_LEDGER` | daily books, x402 payments, Base top-ups | daily settle, each payment batch |
| `HCS_TOPIC_PLAYBOOK` | post-mortems, lessons | after fills |
| `HCS_TOPIC_OPS` | watchdog trips, mode changes, upgrades, resumes | on event |

Every message is JSON with `schema` (for example `merc.card.v1`), `ts`, and a body. Messages larger than 1 KB are chunked by hiero-sdk.

---

## 7. Budget modes

```mermaid
stateDiagram-v2
    [*] --> Healthy
    Healthy --> Frugal: budget left < MODE_FRUGAL_BELOW_USD
    Frugal --> Survival: budget left < MODE_SURVIVAL_BELOW_USD
    Survival --> WindDown: NAV < windDownFloor
    Frugal --> Healthy: budget restored
    Survival --> Frugal: budget restored
    WindDown --> [*]
    note right of Healthy: both sides, both tokens, strong LLM, tight bands
    note right of Frugal: cheap LLM for Investigate, fewer checks, wider and smaller bands
    note right of Survival: no models, sell side only
```

- Daily budget: B_t = min(B_max, B_floor + α × 7-day net profit). Set by `BUDGET_*` env vars.
- Every model call records its x402 cost in `payments`. Guard refuses a step that would pass the budget.

---

## 8. Configuration

| Source | Holds | Reload |
|---|---|---|
| `deploy/.env` (from `.env.example`) | network, keys, addresses, model IDs, limits, thresholds | restart |
| `prompts/` | step prompts, skills, Jev questions, tool scopes | `SIGHUP` |
| `config/feeds.json` | feed registry (RSS, JSON APIs, mirror, x402) | `SIGHUP` |
| MercVault `Limits` | on-chain limits (guardian sets) | `setLimits` |

- Off-chain limits in `.env` must be equal to or stricter than the on-chain `Limits`. Observe checks this at start-up and refuses to run otherwise.
- Changing models: set `LLM_STRONG_MODEL`, `LLM_CHEAP_MODEL`, `DECISION_MODEL`, `EMBEDDING_MODEL`. Any OpenAI-compatible endpoint works through `LLM_BASE_URL`.

---

## 9. Cross-cutting rules

- Numbers: integer fixed point (prices × 1e8, base-unit amounts). Rounding always goes against Merc. See [ADR 0007](adr/0007-tools-and-scaled-integer-math.md).
- Receipts: every tool call is stored with a SHA-256 hash of its canonical input and output.
- Commit before execute: no transaction leaves the agent before its card is on HCS.
- Idempotency: every action carries the session id and step. Execute checks `actions` before sending, so a resumed session never sends twice.
- Untrusted text: tool output, feed items and RFQ messages are wrapped as data in prompts. No model step can move money.
- Errors: library crates return `thiserror` enums; the binary uses `anyhow`. A failed step ends the tick and is retried next tick, never mid-transaction.
- Logs: `tracing` JSON to stdout, one span per session and per step.
- Time: UTC everywhere. Hedera consensus time is the source of truth for on-chain events.

---

## 10. Deployment and environments

| Environment | Branch | Hedera | Vault | Notes |
|---|---|---|---|---|
| Local dev | feature branches | testnet | dev vault | `docker compose up` |
| Staging | `development` | testnet | staging vault, pooling enabled | KYC allowlist, deposit caps |
| Production | `main` | mainnet | prod vault, small capital | pooling disabled on mainnet |

- ENS lives on Sepolia in every environment.
- x402 payments use Base mainnet USDC for production and Base Sepolia for staging.
- Each environment has its own agent key, guardian key, HCS topics and Base wallet.

### 10.1 Images

`.github/workflows/images.yml` builds, scans, publishes and signs the two images on a push to `main` only. See ADRs [0035](adr/0035-hardened-images-on-ghcr.md) and [0043](adr/0043-images-build-on-main-only.md).

```mermaid
flowchart LR
    E["push to main"] --> B["build both images"]
    B --> T["Trivy: fixable HIGH and CRITICAL,&lt;br/&gt;any secret"]
    T --> P["push to GHCR&lt;br/&gt;SBOM + provenance"]
    P --> C["cosign sign the digest"]
```

| Image | Dockerfile | Context | Runs |
|---|---|---|---|
| `ghcr.io/<owner>/merc-agent` | `deploy/Dockerfile.agent` | repository root | `merc run` as uid 10001 |
| `ghcr.io/<owner>/merc-lean-checker` | `proofs/checker/Dockerfile` | `proofs/` | `lean-checker` as uid 10001 |

- Tags: commit sha, `main`, and `latest`. Pull requests and other branches build no image.
- Verify a signature: `cosign verify ghcr.io/<owner>/merc-agent@<digest> --certificate-identity-regexp 'https://github.com/<owner>/merc/.github/workflows/images.yml@.*' --certificate-oidc-issuer https://token.actions.githubusercontent.com`.
- Base images and actions are pinned by digest or commit SHA. Bump them by hand.
- No secret enters an image. `.dockerignore` keeps `.env*`, keys and keystores out of the build context. Trivy and a `docker history` check fail the build if a secret appears.
- Compose runs every service with a read-only root, `tmpfs` (noexec, nosuid, nodev), no capabilities (Postgres keeps five), `no-new-privileges` and a health check. Compose runs the published GHCR images by default (`:latest` from `main`, [ADR 0044](adr/0044-compose-runs-the-ghcr-images.md)). Pin a digest with `MERC_AGENT_IMAGE` and `MERC_LEAN_CHECKER_IMAGE`. `deploy/docker-compose.build.yml` builds both images from the checkout instead.

### 10.2 Networks and the public endpoint

See ADR [0036](adr/0036-internal-networks-and-tls-front.md).

| Network | Internal | Members | Purpose |
|---|---|---|---|
| `egress` | no | agent | Hedera, models, Base, Sepolia |
| `edge` | no | agent, tunnel | Cloudflare Tunnel to `http://agent:8080` |
| `db` | yes | agent, postgres | SQL, scram-sha-256 |
| `lean` | yes | agent, lean-checker | `POST /check` |

- Public routes on 8080: `/mcp`, `/a2a`, `/.well-known/agent-card.json`, `/.well-known/agent-registration.json`, `/.well-known/ucp`, `/ucp/checkout`, `/v1/*`, `/openapi.json`. Nothing else listens.
- TLS ends at Cloudflare. The `tunnel` service (profile `tunnel`, `cloudflared` pinned by digest) keeps an outbound connection and forwards to `http://agent:8080`. The host opens no port.
- The tunnel token lives in `deploy/.env.tunnel` (`TUNNEL_TOKEN=...`, git-ignored). Only the tunnel container loads it. `ops.sh run` starts the tunnel when that file exists.
- Setup: Cloudflare Zero Trust, Networks, Tunnels, create a tunnel, copy its token, add a public hostname with service `http://agent:8080`. Set `API_PUBLIC_URL=https://<hostname>`.
- A `.eth` name gets no CA certificate. Serve HTTPS on a DNS name and point the ENS records (`url` text record, agent card, ERC-8004 registration) at that URL.
- Host-side tests reach Postgres and lean-checker only through `deploy/docker-compose.test.yml`.
- `ops.sh status` runs the live config check inside the agent container, because Postgres has no host port.

---

## 11. Decisions

All decisions are in [adr/](adr/README.md). The main ones:

| ADR | Decision |
|---|---|
| [0002](adr/0002-offchain-agent-onchain-vault.md) | Off-chain agent, on-chain vault that owns everything |
| [0003](adr/0003-rust-agent-on-rig-core.md) | Rust agent on rig-core |
| [0004](adr/0004-graph-flow-step-graph.md) | graph-flow for the fixed step graph |
| [0005](adr/0005-decision-model-for-triage-and-judge.md) | Jev decision model for Triage and Judge |
| [0007](adr/0007-tools-and-scaled-integer-math.md) | Tools compute every number, scaled integers |
| [0008](adr/0008-lean-proof-gate.md) | Lean proof gate |
| [0012](adr/0012-mercvault-uups-foundry.md) | MercVault: UUPS, Foundry, adapter libraries |
| [0014](adr/0014-hedera-schedules.md) | Hedera schedules for safety and settlement |