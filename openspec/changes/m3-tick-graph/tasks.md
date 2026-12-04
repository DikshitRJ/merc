# Tasks
<!-- gh-tracking:#9 -->

## 3. Tick graph

- [x] 3.1 [feat] Agent data layer: domain types, migrations, store, chain clients and tools with receipts (importance: 5) (depends: 1.1) <!-- gh:#6 -->
  - `merc-domain`: Observation, Card, Plan, Receipt, Label, RfqReply with JSON schemas and insta snapshots
  - migrations for every ARCHITECTURE.md §6 table; `merc-store` typed repositories and `query_history` prepared statements; `.sqlx` cache
  - `merc-chain`: alloy `sol!` bindings, mirror REST client, HCS submit, FakeChain fixtures
  - `merc-tools`: receipt hashing, compute and simulate tools on merc-math, read tools, `lean_check`, learn tools, scopes loader, locked tools
- [x] 3.2 [feat] Tick graph and merc binary with fake models, Guard and commit before execute (importance: 5) (depends: 3.1) <!-- gh:#7 -->
  - graph-flow tasks for every step; Postgres session storage; FakeLlm and FakeDecisionModel
  - Guard re-runs receipts and checks limits; Commit waits for HCS consensus before Execute; idempotent actions
  - binary: config, `migrate`, `check-config`, `tick --once`, tick loop, heartbeat job; `.env.example` complete
  - graph tests from TESTING.md §2 that do not need real models
- [x] 3.3 [feat] Vault deployment scripts and invariant tests (importance: 3) (depends: 1.2) <!-- gh:#8 -->
  - `Deploy.s.sol`, `Configure.s.sol`, `Upgrade.s.sol` with linked adapters
  - `test/invariant/` handler and the invariants in TESTING.md §3
  - upgrade test and storage layout check
