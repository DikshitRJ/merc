# Post-merge Review of PR #31 (Issue #15)

- **PR:** `#31` (`feat: mHBAR pooling, NAV, settle, snapshot and wind-down`)
- **Commit range reviewed:** `064cc45..136ae5f` (`8353206`, `a63d524`) in `/mnt/Data/merc.worktrees/fix-33-fix-post-merge-review-findings-in-31`
- **Verification run:** `forge fmt --check`, `forge build --sizes` (`MercVault`: 23,292 B; `Pooling`: 17,307 B), `solhint 'src/**/*.sol'` (0 errors), `forge test --no-match-path 'test/fork/**'` (216 passed, 0 failed, 0 skipped, including `test_validate_ozUpgradeSafety`).

---

## Findings

### [blocker] First-depositor donation inflation attack and zero-supply fee capture

- **Location:** `contracts/src/libraries/Pooling.sol:146-151`, `contracts/src/libraries/Nav.sol:50-57`, `contracts/src/MercVault.sol:97`
- **What is wrong:** When `IERC20(token).totalSupply() == 0`, `Nav.sharesFor` mints `shares = deposit` (1:1) regardless of `navBefore`, with no minimum initial deposit, dead-share burn, or virtual share/asset offset. Meanwhile, `MercVault.receive()` accepts arbitrary native HBAR transfers from anyone, and earned performance fees stay in `address(vault)` after all shares are redeemed (`MercVault.Books.t.sol:82`).
- **Concrete failing scenarios:**
  1. *Donation inflation:* Starting from `supply == 0, nav == 0`, a KYC-allowed attacker calls `deposit{value: 1}()` to mint `1` share (`totalSupply = 1`), then sends `10_000e8` tinybars (`10_000 HBAR`) to `address(vault)` via `receive()`. Now `navBefore = 10_000e8 + 1` for `supply = 1`. When a victim deposits `19_999e8` tinybars (`19_999 HBAR`), `Nav.sharesFor(19_999e8, 10_000e8 + 1, 1)` computes `floor(19_999e8 * 1 / (10_000e8 + 1)) = 1` share. `totalSupply` is `2` and `nav` is `29_999e8 + 1` (`~14_999.5 HBAR` per share), transferring `~4_999.5 HBAR` from the victim to the attacker. Any subsequent deposit `<= 10_000 HBAR` reverts with `ZeroAmount()`.
  2. *Empty-pool fee capture:* After all existing holders redeem in `settle()`, retained performance fees remain in `address(vault)` while `totalSupply()` drops to `0` (e.g., `400e8` tinybars remaining in `MercVault.Books.t.sol:76`). The next depositor sending `value = 1` tinybar mints `1` share at 1:1 (`supply == 0`) and claims 100% of the retained performance fees (while also inflating `sharePrice` to `400e8 + 1`).

---

### [major] Performance fee bypass via HTS share transfer to a KYC'd account with a higher `entryPrice`

- **Location:** `contracts/src/libraries/Pooling.sol:155-156`, `contracts/src/libraries/Pooling.sol:539-540`, `contracts/src/libraries/Nav.sol:66-75`, `contracts/src/libraries/Nav.sol:86-98`
- **What is wrong:** `s.entryPrice[holder]` is only updated in `Pooling.deposit` and is never updated when `mHBAR` moves between holders via HTS transfers. `docs/contracts/MercVault.md:341` states: `"Shares moved between holders by HTS transfer carry no entry price. The fee counts from 1.00 for them."` In fact, if the recipient has already established a higher `s.entryPrice` via a tiny deposit at the current share price, `Nav.payout` applies that higher `s.entryPrice` to all transferred shares.
- **Concrete failing scenario:**
  1. Alice deposits `20_000e8` HBAR at `sharePrice = 1.00e8`; `s.entryPrice[alice] = 1.00e8`.
  2. Vault profits 50%, raising `sharePrice` to `1.50e8`. Alice holds `10_000e8` HBAR of unrealized profit (`2_000e8` HBAR fee owed at 20%).
  3. Bob (a second KYC-granted address) deposits `2` tinybars at `sharePrice = 1.50e8`, receiving `1` share and setting `s.entryPrice[bob] = 1.50e8`.
  4. Alice transfers her `20_000e8` mHBAR to Bob via HTS `transfer`. `s.entryPrice[bob]` stays `1.50e8`.
  5. Bob calls `requestWithdraw` and `settle()` pays `30_000e8` HBAR with `fee = 0` (`price == entry`), completely bypassing the `2_000e8` HBAR performance fee.

---

### [major] Permanently trapped shares and unchecked ERC-20 return value in `Pooling._payQueue`

- **Location:** `contracts/src/libraries/Pooling.sol:543-555`
- **What is wrong:** `_payQueue` deletes `s.withdrawQueue[head]` and decrements `s.lockedShares[r.holder]` before sending HBAR (`r.holder.call{value: out, gas: PAYOUT_GAS}("")`). When `sent` is `false`, line 553 attempts a best-effort `s.shareToken.call(abi.encodeCall(IERC20.transfer, (r.holder, r.shares)))` and only checks `(bool back,)` without decoding a `bool` return value. If the token transfer reverts (`!back`), `s.lockedShares[r.holder] += r.shares` is restored, but the withdraw request was already deleted and `s.queueHead` advances past `head` (line 557). There is no function anywhere in `MercVault` or `Pooling` to re-queue, unlock, or burn `lockedShares`, permanently trapping the shares and their share of NAV. Additionally, if `shareToken.transfer` returns `(true, abi.encode(false))`, `back` is `true`, leaving `lockedShares` at zero while the shares stay in the vault unburned.
- **Concrete failing scenario:**
  1. A smart-contract holder `H` whose `receive()` reverts or uses `> 50_000` gas (`PAYOUT_GAS`) deposits `1_000e8` HBAR and calls `requestWithdraw(1_000e8)`.
  2. Before `settle()`, the guardian revokes `H`'s KYC on `mHBAR` (or `mHBAR` is paused).
  3. At `settle()`, `H.call{value: out, gas: PAYOUT_GAS}("")` returns `sent = false`, and `s.shareToken.call(transfer(H, 1_000e8))` reverts (`back = false` due to missing KYC, as modeled in `MockShareToken._update` line 56).
  4. `s.withdrawQueue[head]` is deleted and `s.queueHead` advances past `head`, leaving `1_000e8` mHBAR permanently locked in `address(vault)` and still counted in `totalSupply()`.

---

### [minor] `settle()` emits a stale `Snapshot` when `v.nav < windDownFloor` triggers `_windDown(s, 2)`

- **Location:** `contracts/src/libraries/Pooling.sol:460-467`
- **What is wrong:** `settle()` runs `if (floor != 0 && v.nav < floor) _windDown(s, 2);` at line 465, which removes all bands and unstakes/redeems all HBARX and xSAUCE, and then calls `_emitSnapshot(s, v)` at line 467 with the stale `Valuation memory v` computed before `_windDown`.
- **Concrete failing scenario:** Vault holds `10_000e8` WHBAR in a buy band and `1_000e8` HBARX (`1_300e8` HBAR), with `windDownFloor = 15_000e8` (`v.nav = 11_300e8 < 15_000e8`). `settle()` triggers `_windDown(s, 2)` (moving `positions` to `0`, `hbarx` to `0`, and `pending` to `1_300e8`), then emits `Snapshot` with the pre-wind-down figures (`hbarx = 1_000e8`, `pendingHbar = 0`, `positionsValue = 10_000e8`).

---

### [minor] `_redeemAll` emits `underlyingOut = 0` for xSAUCE and omits `SystemCallFailed` on schedule failure

- **Location:** `contracts/src/libraries/Pooling.sol:645-649`, `contracts/src/libraries/Pooling.sol:659-664`
- **What is wrong:** When `cfg.instantRedeem` is true (`xSAUCE`), `_redeemAll` emits `Redeemed(token, amount, 0, 0)` with `underlyingOut` hardcoded to `0` instead of measuring the `SAUCE` balance delta returned by `InfinityPoolAdapter.leave` (unlike `MercVault.redeem` at `MercVault.sol:310-314`). Also, when `HederaSchedule.trySchedule` fails at line 659, it discards `rc` without emitting `SystemCallFailed(HederaSchedule.HSS, rc)` (unlike `_scheduleSettle` at line 574 and `MercVault._scheduleWatchdog` at line 729).
- **Concrete failing scenario:** Calling `windDown()` while holding `50_000e6` xSAUCE (as in `MercVault.Books.t.sol:409-428`) redeems `~56_000e6` SAUCE from the Infinity Pool, yet emits `Redeemed(xsauce, 50_000e6, 0, 0)`. If HSS refuses scheduling on line 659, no `SystemCallFailed` event is emitted.

---

### [minor] Stale M6-pending NatSpec comments and incomplete library-linking docs

- **Location:** `contracts/src/MercVault.sol:31-35, 61-64, 213, 360`, `docs/contracts/MercVault.md:286-290`, `contracts/script/Deploy.s.sol:17-18`, `contracts/script/Upgrade.s.sol:19-20`
- **What is wrong:** `MercVault.sol` NatSpec still states that pooling/books revert with `NotImplemented`, that `fillQuote` NAV checks `"arrive with M6"`, and that `watchdog` `"Checks bits 0 to 5"`. Meanwhile, `MercVault.md`, `Deploy.s.sol`, and `Upgrade.s.sol` still say Forge links `"the three adapter libraries"` (`StaderAdapter`, `InfinityPoolAdapter`, `SaucerV2Adapter`), omitting `Pooling` which is now a fourth linked external library.
- **Concrete failing scenario:** An operator following `docs/contracts/MercVault.md:289` (`--libraries` for only the three adapter libraries) to link against pre-deployed libraries will omit `src/libraries/Pooling.sol:Pooling:<address>`.

---

Counts: 1 blocker, 2 major, 3 minor

## Orchestrator notes

Checked by fixvault for issue #33. All six findings are real. None was rejected.

- **Blocker, first depositor inflation and empty-pool fee capture:** fixed. The first deposit needs at least 1 HBAR and leaves `DEAD_SHARES` in the vault, so the supply never returns to zero. Tests: `test_deposit_firstDepositBelowTheMinimumReverts`, `test_deposit_donationCannotInflateThePriceAgainstALaterDepositor`, `test_settle_retainedFeesCannotBeCapturedByTheNextDepositor`, `invariant_supplyNeverReturnsToZero`.
- **Major, fee bypass by HTS transfer:** fixed with the new `entryShares` field. The entry price applies to deposited shares only. Test: `test_settle_transferredSharesPayTheFeeDespiteTheRecipientEntryPrice`.
- **Major, trapped shares and unchecked return value:** fixed. `_returnShares` checks the call and the decoded `bool`. A failed return puts the request at the end of the queue. Test: `test_settle_sharesOfAHolderWhoLostKycAreNotTrapped`.
- **Minor, stale snapshot:** fixed. `settle` reads the valuation again after the wind-down. Test: `test_settle_snapshotShowsTheVaultAfterAFloorWindDown`.
- **Minor, `_redeemAll` event and schedule failure:** fixed. The xSAUCE event reports the SAUCE balance change, and a failed schedule emits `SystemCallFailed`. Test: `test_windDown_reportsRedeemedSauceAndAFailedSchedule`.
- **Minor, stale NatSpec and library linking docs:** fixed in `MercVault.sol`, `Deploy.s.sol`, `Upgrade.s.sol` and `docs/contracts/MercVault.md`.
