# Tasks
<!-- gh-tracking:#18 -->

## 7. Demo

- [ ] 7.1 [test] Operator scripts and ignored testnet end-to-end tests (importance: 3) (depends: 3.2, 5.2, 6.1) <!-- gh:#17 -->
  - `scripts/create_topics`, `scripts/sim_seller`, `scripts/measure_flow`
  - `scripts/ops.sh` (deploy, configure, upgrade, run, status) with `scripts/tests/ops_test.sh` is done
  - Skipped for now: `create_topics`, `sim_seller`, `measure_flow` and `testnet_tick.rs`, `testnet_rfq.rs` (`#[ignore]`). They need a funded testnet wallet. They are a follow-up.
  - TESTING.md §5 checklist as a runbook
