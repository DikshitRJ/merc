# Tasks
<!-- gh-tracking:#3 -->

## 1. Math and vault core

- [x] 1.1 [feat] merc-math: units, rounding and every TOOLS.md formula with golden and property tests (importance: 5) <!-- gh:#1 -->
  - `Price`, `Amount`, `Prob`, `Bps`, `Side`, `MathError`; checked ops; `div_up`, `div_down`, `isqrt`, `isqrt_up`
  - `avg_fill`, `range_amounts`, `fill_profit`, `expected_value`, `min_confidence`, `kelly_size`, `calibrate` (+ Brier, kappa), `ratio_forecast`, `rfq_bound`
  - `simulate_swap` constant product and `exit_loss_bound` math
  - `tests/golden.rs` with every TOOLS.md golden value; proptest properties from TESTING.md §2
  - Rust CI phase 1 stays green (`scripts/verify.sh`)
- [x] 1.2 [feat] MercVault core: libraries, storage, roles, quoting and safety with mocks, unit, golden and fork tests (importance: 5) <!-- gh:#2 -->
  - submodules: forge-std, openzeppelin-contracts-upgradeable, openzeppelin-foundry-upgrades, hedera-forking
  - `FixedPoint`, `RangeMath`, `HederaTokens`, `HederaSchedule`, `MercVaultStorage`
  - `initialize`, roles, `setLimits`, `setTokenConfig`, `setBands`, `pullBuySide`, `recenter`, `watchdog`, `heartbeat`, `resume`, `emergencyStop`, views
  - `SaucerV2Adapter`, `StaderAdapter.rate`, `InfinityPoolAdapter.ratio`
  - mocks at 0x167 and 0x16b, `MercVault.Quoting.t.sol`, `MercVault.Safety.t.sol`, `Golden.t.sol`
  - fork tests: Stader `stake` from a contract, V2 position NFT association, HIP-1215 `scheduleCall` signature
  - Solidity CI phase 1 green
