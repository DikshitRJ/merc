# Code Review: contracts/script, contracts/test, docs/contracts

### [major] Configure env vars missing from deploy/.env.example
- Where: contracts/script/Configure.s.sol:27-29,56-58
- What is wrong: `Configure.s.sol` reads `GUARDIAN_KYC_PUBLIC_KEY` and `MHBAR_CREATE_FEE` (and `docs/contracts/MercVault.md:311` documents both), but neither variable exists in `deploy/.env.example` or in the Environment names table in `docs/contracts/MercVault.md:294-308`. When `GUARDIAN_KYC_PUBLIC_KEY` is non-empty and the vault has no share token yet, `Configure.runGuardian()` requires `MHBAR_CREATE_FEE` via `vm.envUint("MHBAR_CREATE_FEE")`.
- Failing case: Copy `deploy/.env.example` to `deploy/.env`, set `GUARDIAN_KYC_PUBLIC_KEY` to a 33-byte key, and run `scripts/ops.sh configure --role guardian`; `Configure.runGuardian()` reverts at line 58 because `MHBAR_CREATE_FEE` is missing from `deploy/.env`.

### [major] Pooling invariant disables price-drop check after first loss
- Where: contracts/test/invariant/PoolingHandler.sol:111-128
- What is wrong: In `PoolingHandler.lose()`, any call with `amount != 0` sets `lossHappened = true` permanently and sets `floorPrice = 0`. Because `_track()` starts with `if (lossHappened || token.totalSupply() == 0) return;`, `invariant_priceOnlyFallsAfterALoss` (`contracts/test/invariant/MercVault.Pooling.invariant.t.sol:102-104`) stops checking for non-loss share-price drops on every subsequent `deposit`, `requestWithdraw`, `settle`, and `gift` call in that run. Since `lose` is 1 of 5 equal-weight selectors in `MercVaultPoolingInvariantTest`, the check is silenced early in most invariant runs instead of resetting `floorPrice` to the post-loss `sharePrice()`.
- Failing case: During a 64-call `StdInvariant` run, `lose(amount > 0)` executes on call 3; if a bug in `deposit()` or `settle()` reduces `sharePrice()` on calls 4–64 without any further loss, `invariant_priceOnlyFallsAfterALoss` still passes because `_track()` exits immediately.

### [major] Pooling NAV oracle test configures a working oracle
- Where: contracts/test/unit/MercVault.Pooling.t.sol:358-362
- What is wrong: `test_nav_ignoresSauceWithoutHoldingsAndOracle` claims to prove that `nav()` and `sharePrice()` succeed when the vault holds no SAUCE/xSAUCE and has no SAUCE oracle. However, it uses `_newVault()` (`contracts/test/utils/VaultTestBase.sol:87-97`), which explicitly calls `fresh.setSauceOracle(address(sauce), address(saucePool))` with a healthy `saucePool`. The test never exercises a missing oracle or a failing oracle.
- Failing case: If `Pooling._valuation()` required `_twap()` to succeed even when SAUCE/xSAUCE holdings and band positions are zero, `test_nav_ignoresSauceWithoutHoldingsAndOracle` would still pass because `fresh` already has a working SAUCE oracle configured.

### [major] Deploy test for Configure never verifies SAUCE oracle
- Where: contracts/test/unit/MercVault.Deploy.t.sol:153-168
- What is wrong: `test_configure_createsTheShareTokenAndSetsTheSauceOracle` claims by name and docstring to verify that `Configure.runGuardian()` both sets the SAUCE oracle and creates the share token when their env vars are set. The test body checks `shareToken()`, `lastKycKey`, `lastValue`, and idempotency, but never checks `SauceOracleSet` or calls `vault.nav()` with SAUCE holdings to verify `setSauceOracle` ran.
- Failing case: Removing `vault.setSauceOracle(...)` from `contracts/script/Configure.s.sol:52-55` leaves `test_configure_createsTheShareTokenAndSetsTheSauceOracle` passing while deploying a vault with no SAUCE oracle.

### [minor] ABI reference lists nonexistent eip712Domain selector
- Where: docs/contracts/ABI.md:205
- What is wrong: The inherited OpenZeppelin selectors list includes `eip712Domain`, but `MercVault` (`contracts/src/MercVault.sol:38-44`) does not inherit `EIP712Upgradeable` or `IERC5267` and implements `_digest` manually. `forge inspect MercVault methodIdentifiers` confirms `eip712Domain()` is absent from the contract ABI.
- Failing case: An off-chain client calling `eip712Domain()` (`0x84b0196e`) on the `MercVault` proxy as documented in `docs/contracts/ABI.md:205` reverts.

### [minor] Invariant handler omits M5 and M6 role-gated functions
- Where: contracts/test/invariant/Handler.sol:236-333
- What is wrong: `docs/TESTING.md:142` states that strangers call every role-gated function and the agent calls every guardian-only function. `Handler.sol` only dispatches the M1 role-gated functions (`0..15`) and omits M5/M6 role-gated functions (`mintAtValue`, `redeem`, `windDown`, `createShareToken`, `setSauceOracle`, `settle`, `snapshot`), and `_guardedState()` (`contracts/test/invariant/Handler.sol:396-433`) does not hash their state (`shareToken`, `saucePool`, `sauceToken`, `day`, `dayStartNav`, `withdrawalCount`, `queueHead`).
- Failing case: Removing `onlyRole(GUARDIAN_ROLE)` from `windDown`, `createShareToken`, or `setSauceOracle`, or `onlyRole(AGENT_ROLE)` from `mintAtValue` or `redeem`, would not be caught by `MercVaultInvariantTest`.

### [minor] MercVault doc misstates Configure SAUCE_TOKEN_ID read
- Where: docs/contracts/MercVault.md:328
- What is wrong: `docs/contracts/MercVault.md:328` states: "With the pool empty, Configure does not read `XSAUCE_TOKEN_ID`, `SAUCE_TOKEN_ID` or `INFINITY_POOL_CONTRACT`." In `contracts/script/Configure.s.sol:52-55`, `SAUCERSWAP_V2_POOL_SAUCE_WHBAR` is checked independently of `SAUCERSWAP_V2_POOL_XSAUCE_SAUCE`, so when the xSAUCE pool is empty and `SAUCERSWAP_V2_POOL_SAUCE_WHBAR` is set, `Configure.runGuardian()` still reads `SAUCE_TOKEN_ID` via `_envHederaAddress("SAUCE_TOKEN_ID")`.
- Failing case: Running `Configure.runGuardian()` with `SAUCERSWAP_V2_POOL_XSAUCE_SAUCE=0x`, `SAUCERSWAP_V2_POOL_SAUCE_WHBAR=<pool>`, and `SAUCE_TOKEN_ID=0.0.0` reverts with `EnvNotSet("SAUCE_TOKEN_ID")`.

Counts: 0 blocker, 4 major, 3 minor
