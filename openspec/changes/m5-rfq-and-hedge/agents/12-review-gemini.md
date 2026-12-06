# PR #27 Review (m5-rfq-and-hedge / task #12)

Verdict: **Changes requested** (1 blocker, 0 majors).

Spec scenarios in `openspec/changes/m5-rfq-and-hedge/specs/vault-rfq-hedge/spec.md` (`Replay`, `Expired quote`, `Early completion`) are proved by `MercVault.Rfq.t.sol` (21 tests) and `MercVault.Hedging.t.sol` (19 tests). All 148 non-fork Solidity tests (`forge test --no-match-path 'test/fork/**'`), `forge fmt --check`, `forge build --sizes` (`MercVault` 23,562 B < 24,576 B), `solhint`, `slither`, and OpenZeppelin upgrade-safety (`MercVault.Upgrade.t.sol`, slot 24 pinned) pass locally. Money math uses `FixedPoint.mulDivDown` for payouts and `FixedPoint.mulDivUp` for size checks, with CEI, `nonReentrant`, approval clearing in adapters, and EIP-712 hashes matching `docs/contracts/ABI.md` section 3 and `openspec/changes/m5-rfq-and-hedge/agents/eip712-quote-vector.json`. Docs (`MercVault.md`, `ABI.md`, `CODEBASE.md`, `TESTING.md`, `contracts/AGENTS.md`) are updated with zero em or en dashes, and commits follow Conventional Commits.

## Blockers

1. **`docs/adr/0028-rfq-settlement-and-hedging.md:1`, `docs/adr/README.md:34`, `docs/contracts/MercVault.md:217` (on PR #27): ADR number collision and merge conflict with `development`**
   - What is wrong: PR #27 (`origin/feat/12-fillquote-mint-and-redeem-with-scheduled`, commit `993ec7c`) adds ADR `0028`, which collides with `docs/adr/0028-tick-graph-step-contract-and-fake-models.md` already merged to `development` in PR #26. `gh pr view 27` reports `mergeable: CONFLICTING` (`mergeStateStatus: DIRTY`).
   - Concrete failure case: Merging PR #27 into `development` fails with a conflict in `docs/adr/README.md` and creates two distinct `0028-*` ADR files. (Local unpushed commits `26f2309` and `b67962f` already renumber the ADR to `0030` and merge `origin/development`; re-running `tf finish` to rebase/autosquash without the merge commit per `docs/CONTRIBUTING.md` section 2 and push will clear this.)
   - Severity: blocker
