# PR #25 Review (`feat/8-vault-deployment-scripts-and-invariant`)

Verified with `forge clean && forge build --sizes && npx --yes solhint@6 --quiet 'src/**/*.sol' && forge test --no-match-path 'test/fork/**'` (107 passed, 0 failed, 0 skipped, including `test_validate_ozUpgradeSafety` and 256-run invariant suite). `initialize` cannot be front-run (`ERC1967Proxy` constructor) or re-run (`_disableInitializers`, `initializer`), roles go to `guardian`/`agent`, only `guardian` can upgrade (`_authorizeUpgrade`), script env names match `deploy/.env.example`, commits follow Conventional Commits, and docs/AGENTS.md contain no em dashes.

## Findings

1. **`contracts/test/unit/MercVault.Upgrade.t.sol:105-219` (`_fillState`, `_assertLayout`): Incomplete ERC-7201 storage layout pinning** (`minor`)
   - **What is wrong**: ADR 0025 (`docs/adr/0025-scripted-deploy-and-checked-upgrades.md:19`) and the test header (`MercVault.Upgrade.t.sol:14-18`) state that every field of `MercVaultStorage.Layout` is pinned to its slot. `_assertLayout` pins slots `0..11`, `14..16`, and `21..23`, but omits slots `12` (`withdrawQueue`), `13` (`entryPrice`), `17` (`settleSchedule`), `18` (`day`), and `19` (`dayStartNav`), and only asserts slot `20` (`stopped`, `windingDown`) equals `0`.
   - **Failure case**: Swapping `withdrawQueue` and `entryPrice`, reordering `settleSchedule`/`day`/`dayStartNav`, or swapping `stopped` and `windingDown` leaves all pinned slots unchanged, so `test_layout_fieldsArePinned` and `test_upgrade_keepsStateAndLayout` pass while M6 reads or `emergencyStop` state would be corrupted.

2. **`contracts/test/invariant/Handler.sol:276-280` (`strangerCall` fn 9/10): Role-escalation fuzzing omits `GUARDIAN_ROLE` and `DEFAULT_ADMIN_ROLE`** (`minor`)
   - **What is wrong**: `strangerCall` covers every implemented role-gated function on `MercVault` and `upgradeToAndCall`, but `grantRole` and `revokeRole` only target `AGENT_ROLE`, never `GUARDIAN_ROLE` or `DEFAULT_ADMIN_ROLE` (and `Handler` never attempts guardian-only calls as `agent`).
   - **Failure case**: If an upgrade altered the role admin of `GUARDIAN_ROLE` via `_setRoleAdmin` or lowered a guardian-only check to `AGENT_ROLE`, the invariant suite would stay green while `guardian` control could be bypassed or revoked.

3. **`docs/contracts/MercVault.md:242-249` (§9 Deployment flowchart): `record VAULT_ADDRESS` ordered after `Configure.s.sol`** (`minor`)
   - **What is wrong**: Node `G` ("record VAULT_ADDRESS in deploy/.env") appears after `E` (`Configure.s.sol runGuardian()`) and `F` (`runAgent()`), contradicting step 4 (`MercVault.md:256`) and `Configure.s.sol:30,52` which require `VAULT_ADDRESS` first.
   - **Failure case**: An operator following the diagram runs `Configure.s.sol` before updating `VAULT_ADDRESS`, reverting with `EnvNotSet("VAULT_ADDRESS")` or configuring a stale proxy address.

## Summary
- Blocker: 0
- Major: 0
- Minor: 3
