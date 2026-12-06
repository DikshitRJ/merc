# Post-merge Review of PR #35 (Issue #33)

- **PR:** `#35` (`fix: Fix post-merge review findings in #31 (MercVault pooling)`)
- **Merged state reviewed:** `/mnt/Data/merc.worktrees/fix-41-fix-post-merge-review-findings-in-34-and` (`development` at `68192c2`), diff via `gh pr diff 35` and metadata via `gh pr view 35`
- **Issue #40 status:** All 6 findings from PR #31 are addressed in code and docs (`DEAD_SHARES` + `MIN_FIRST_DEPOSIT`, `entryShares` tracking, `_returnShares` + requeue in `_payQueue`, post-wind-down `Snapshot`, `_redeemAll` xSAUCE `underlyingOut` + `SystemCallFailed`, and NatSpec/library-linking updates), with one major residual defect in `entryShares` accounting and three minor documentation/spec defects below.
- **Verification run:** `forge fmt --check`, `forge build --sizes` (`MercVault`: 23,292 B; `Pooling`: 18,053 B), `npx --yes solhint@6 --quiet 'src/**/*.sol'` (0 errors), `forge test --no-match-path 'test/fork/**'` (14 suites, 223 passed, 0 failed, 0 skipped, including `test_validate_ozUpgradeSafety`, `test_layout_everyFieldIsPinnedByName`, and both invariant suites).

---

## Findings

### [major] Phantom `entryShares` after HTS transfer-out lets a holder evade performance fees on subsequent deposits

- **Location:** `contracts/src/libraries/Pooling.sol:170-172`, `contracts/src/MercVaultStorage.sol:73-74,107`
- **What is wrong:** `MercVaultStorage.sol:73-74` and `docs/contracts/MercVault.md:131` define `entryShares` as `"Shares each holder bought by deposit and still holds"`. However, HTS transfers out of a holder's account do not call `MercVault`, so `s.entryShares[depositor]` is never reduced when shares are transferred away. In `Pooling.deposit`, lines 170–172 pass the unclamped `s.entryShares[depositor]` directly into `Nav.blendEntry` and add `s.entryShares[depositor] += shares` without first clamping `s.entryShares[depositor]` to the holder's actual current holdings `IERC20(token).balanceOf(depositor) + s.lockedShares[depositor]`.
- **Concrete failing scenario:** Assume `performanceFeeBps = 2000` (20%).
  1. Alice deposits `10_000e8` tinybars at `sharePrice = 1.00e8`, receiving `10_000e8 - 1e6` shares (`totalSupply = 10_000e8`). The vault earns `10_000e8`, raising `sharePrice` to `2.00e8`.
  2. Bob deposits `20_000e8` tinybars at `sharePrice = 2.00e8`, receiving `10_000e8` shares. `s.entryShares[bob] = 10_000e8`, `s.entryPrice[bob] = 2.00e8`.
  3. The vault suffers a 50% loss (`sharePrice = 1.00e8`).
  4. Bob transfers all `10_000e8` mHBAR to Carol via HTS `transfer`. Carol calls `requestWithdraw(10_000e8)` and `settle()` pays `10_000e8` with `fee = 0` (`1.00e8 <= PAR`) and burns the `10_000e8` shares. Bob now holds `0` free shares and `0` locked shares, yet `s.entryShares[bob]` stays `10_000e8` at `s.entryPrice[bob] = 2.00e8`.
  5. Bob deposits `10_000e8` tinybars at `sharePrice = 1.00e8` (`shares = 10_000e8`). `Pooling.deposit` computes `Nav.blendEntry(10_000e8, 2.00e8, 10_000e8, 1.00e8) = 1.50e8` and sets `s.entryShares[bob] = 20_000e8`, blending `10_000e8` phantom shares that Bob already transferred away and that were burned.
  6. The vault profits back to `sharePrice = 2.00e8`. Bob calls `requestWithdraw(10_000e8)` and `settle()`. `_payQueue` takes `basis = min(20_000e8, 10_000e8) = 10_000e8` and calls `Nav.payout(10_000e8, 2.00e8, 1.50e8, 2000)`, charging `1_000e8` HBAR in fees instead of `2_000e8` HBAR (evading `1_000e8` HBAR, 50% of the performance fee on his `1.00 -> 2.00` deposit). Similarly, if in step 5 Alice instead transfers her `10_000e8 - 1e6` shares to Bob via HTS, Bob's un-cleared phantom `entryShares[bob] = 10_000e8` at `entryPrice[bob] = 2.00e8` shields Alice's shares for `fee = 0`, bypassing `~2_000e8` HBAR in fees.

---

### [minor] Duplicate ADR number `0032` in `docs/adr/` and `docs/adr/README.md`

- **Location:** `docs/adr/README.md:38-39`, `docs/adr/0032-dead-shares-and-entry-shares.md`
- **What is wrong:** PR #35 added `docs/adr/0032-dead-shares-and-entry-shares.md` and, in merge commit `ecd07e3` (resolving the conflict with PR #34's `docs/adr/0032-read-api-gating-and-ucp-checkout.md`), kept both entries numbered `0032` in `docs/adr/README.md:38-39`.
- **Concrete failing scenario:** Two distinct accepted ADRs (`0032-dead-shares-and-entry-shares.md` and `0032-read-api-gating-and-ucp-checkout.md`) share identifier `0032` in `docs/adr/` and `docs/adr/README.md`.

---

### [minor] Stale Deployment Mermaid diagram and out-of-order storage table in `docs/contracts/MercVault.md`

- **Location:** `docs/contracts/MercVault.md:130-133,268`
- **What is wrong:**
  1. While PR #35 updated `docs/contracts/MercVault.md:288,290` to include `Pooling` among the four linked external libraries, the §9 Deployment Mermaid flowchart at `docs/contracts/MercVault.md:268` still states `deploy StaderAdapter, InfinityPoolAdapter, SaucerV2Adapter`, omitting `Pooling`.
  2. In the §4 State table (`docs/contracts/MercVault.md:130-133`), `entryShares` is placed between `saucePool, sauceToken` and `settleDeadline` / `queueHead`, even though in `contracts/src/MercVaultStorage.sol:104-107` and `contracts/test/unit/MercVault.Upgrade.t.sol:113-115`, `sauceToken` and `settleDeadline` share slot 28, `queueHead` is at slot 29, and `entryShares` is appended at slot 30.
- **Concrete failing scenario:** An operator following the §9 Deployment diagram misses linking `Pooling`, and a developer reading the §4 State table sees `entryShares` listed ahead of `settleDeadline` and `queueHead` contrary to the actual ERC-7201 layout.

---

### [minor] Stale `First deposit` scenario in `openspec/changes/m6-pooling-and-identity/specs/vault-pooling/spec.md`

- **Location:** `openspec/changes/m6-pooling-and-identity/specs/vault-pooling/spec.md:4-8`
- **What is wrong:** The spec requirement and scenario still state: `"deposit SHALL mint d * N / NAV rounded down, or 1:1 for the first deposit"` and `"WHEN the first depositor sends 20000 HBAR THEN they receive 20000 mHBAR"`. PR #35 updated `Pooling.deposit` (`contracts/src/libraries/Pooling.sol:160-163`), `docs/contracts/MercVault.md:194`, `docs/adr/0032-dead-shares-and-entry-shares.md:15`, and `test_deposit_firstDepositMintsOneToOne` (`contracts/test/unit/MercVault.Pooling.t.sol:108-119`) so the first depositor receives `20_000e8 - DEAD_SHARES` (`19_999.99 mHBAR`), leaving the spec delta out of sync with the implementation and tests.
- **Concrete failing scenario:** Comparing `test_deposit_firstDepositMintsOneToOne` (`assertEq(shares, 20_000e8 - DEAD)`) against `specs/vault-pooling/spec.md:6-8` (`receive 20000 mHBAR`) produces a `DEAD_SHARES` (`1_000_000` units) discrepancy.

---

Counts: 0 blocker, 1 major, 3 minor

## Orchestrator notes

Checked by fix41 (issue #41) against the code at `68192c2`. All four findings are real and fixed.

- Major, fixed. `Pooling.deposit` cuts `entryShares` to the holder's balance plus locked shares before it blends. Test: `test_settle_sharesTransferredAwayLeaveNoPhantomEntryPrice` (fails without the cut). One part of the finding stays: a holder who gives shares away and later receives other shares by HTS transfer keeps the basis for the same amount, because HTS has no transfer callback and the vault cannot tell the shares apart. ADR 0033 records it.
- Duplicate ADR number, fixed. The dead-shares ADR is now 0033.
- Stale deployment diagram and storage table order, fixed in `docs/contracts/MercVault.md`.
- Stale first-deposit scenario, fixed in the `vault-pooling` spec.
