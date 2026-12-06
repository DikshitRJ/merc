# Review of feat/8-vault-deployment-scripts-and-invariant

Run: forge test --no-match-path 'test/fork/**' -> 106 passed, 0 failed. test_validate_ozUpgradeSafety SKIPPED here (stale build-info); I could not confirm the OZ validator passes. Slot pins 0-4, 5-11, 14-16, 20-23 re-derived from MercVaultStorage.Layout and are correct.

## Findings

1. **Medium** - contracts/test/invariant/Handler.sol (_guardedState, ~L330) - strangerChangedState is blind to much guarded state. The hash omits `tokens` config, `stopped`/`windingDown`, `positionManager`/`positionNft`, `lastRate`, `watched`, schedules. Scenario: a stranger's setTokenConfig(token, emptyCfg) (fn 8) or emergencyStop (fn 6, when buy side already pulled) succeeds and flips state; the invariant stays green. A missing onlyRole on those would not be caught.

2. **Medium** - Handler.sol (_guardedState actors, strangerCall fn 9/10) - role check only covers agent, guardian and strangers[0..2]. _stranger() returns a fuzzed address 1 time in 4, and fn 9 does grantRole(AGENT_ROLE, caller). A successful grant to a fuzzed address is not in `actors`, so it is not detected (invariant_rolesStayPut also checks only the 3 fixed strangers). Fix: hash hasRole for `caller` in strangerCall.

3. **Low/Medium** - Configure.s.sol:runGuardian (~L26) - `xsauceConfig()` is called unconditionally, so SAUCE_TOKEN_ID and INFINITY_POOL_CONTRACT are required even when xSAUCE is skipped. .env.example ships INFINITY_POOL_CONTRACT=0x, which reads as not set -> EnvNotSet revert before any tx. Docs (MercVault.md section 9, "leave pool empty, Configure quotes HBARX only") do not mention this. Fix: read the staking target and SAUCE lazily, only when pool != 0.

4. **Low** - contracts/test/invariant/MercVault.invariant.t.sol invariant_valueStaysInVaultOrPositions + docs/TESTING.md row - near vacuous in M1: no M1 call moves tokens out, and vault+npm balances are summed so moves into positions cancel. The TESTING.md row claims "no call path sends value to an address other than ..." but the test only proves vault+npm totals are constant (infinity/stader balances are not tracked). Mark it partial or narrow the doc text.

5. **Low** - Upgrade.s.sol:validate (~L45) - Upgrades.validateImplementation has no referenceContract / reference build, so it compares nothing with the deployed version. Real layout safety rests only on the repo's slot pins; if a pin is edited together with a reorder, an upgrade passes. Upgrade.run also never compares the new layout against the on-chain implementation.

6. **Low** - Upgrade.s.sol:upgrade (~L66) - the post-check reads vm.load(proxy, IMPLEMENTATION_SLOT) from the local simulation. With --broadcast the real tx can still revert or never land (Hedera relay), and the check still passes. Re-check with cast storage after broadcast (add to the doc steps).

7. **Low** - MercVault.Upgrade.t.sol test_validate_ozUpgradeSafety - skips when out/build-info has >1 file. .github/workflows/ci.yml has no `forge clean` and does `forge build --sizes` then `forge test`; a cache of out/ or two compiles would make the skip silent. ADR 0025 says "CI runs it". Fix: assert non-skip in CI (e.g. fail if CI env set and files > 1), or `forge clean` first.

8. **Low** - Configure.s.sol / docs step 6 - `--private-key $HEDERA_AGENT_PRIVATE_KEY` puts the raw key on the command line (visible in ps and shell history). Prefer `--account agent` (keystore) for the agent step as for the guardian. Contradicts the "unsafe defaults" goal, though the scripts themselves read no keys (OK). Also Configure.run() needs two broadcasters in one run; docs only describe the split path.

9. **Low** - Deploy.s.sol:_check - validates only addresses. Limits are not sanity-checked and MercVault.initialize does not validate them either (no zero/upper-bound checks): HEARTBEAT_TIMEOUT_SECS=0, WATCHDOG_INTERVAL_SECS=0, bps >10000, or DEAD_MAN_DELAY_SECS=0 deploy fine. Placeholders (.env.example) for the uint vars are not an issue, but an empty LIMIT_* var reverts with a raw forge env error. Add range checks in _check.

10. **Low** - Deploy.s.sol / MercScript - AGENT_EVM_ADDRESS=0x and GUARDIAN_EVM_ADDRESS=0x (the .env.example placeholders) go through vm.envAddress and give a raw parse error, not EnvNotSet/DeployBadParam. Cosmetic.

11. **Info** - MercVault.md section 9 "Both paths ran on a local anvil chain" is not reproducible from the repo (no test or log). Soften or link evidence. HBAR x1e8 unit conversion, SafeCast on the bps/uint32 fields and Hedera-id parsing (0.0.N, 0x, empty, 0.0.0) look correct.

12. **Info** - Handler.sol test_handlerExploresRealPaths loop never calls setLimits or emergencyStop, so those paths are exercised only in the fuzzer run, not in the deterministic smoke test.
