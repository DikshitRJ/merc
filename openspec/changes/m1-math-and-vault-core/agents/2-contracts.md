---
issue: 2
branch: feat/2-mercvault-core-libraries-storage-roles
agent: claude
model: claude-opus-5-5 --effort high
name: contracts
started: 2026-12-04 18:25:27
---

# Prompt log for #2

Every message between the orchestrator and this subagent, in order. Written by tf (deterministic).

## 2026-12-04 18:25:27 - initial prompt (orchestrator -> contracts)

You are subagent "contracts". Complete GitHub issue #2 and nothing else.

# Issue #2: feat: MercVault core: libraries, storage, roles, quoting and safety with mocks, unit, golden and fork tests
**OpenSpec change:** m1-math-and-vault-core (openspec/changes/m1-math-and-vault-core/)
**Task:** 1.2
**Importance:** 5
**Depends on:** none

MercVault core: libraries, storage, roles, quoting and safety with mocks, unit, golden and fork tests

### Spec scenarios to satisfy
- vault-core / Band placement rules / Buy band too close to the rate
- vault-core / Band placement rules / Valid bands
- vault-core / Buy-side pull / Pull all
- vault-core / Watchdog / Rate fell
- vault-core / Dead man's switch / Agent stops
- vault-core / System call checks / Schedule fails
- fixed-point-math / Scaled integer units / Price literal
- fixed-point-math / Scaled integer units / Overflow
- fixed-point-math / Rounding against Merc / Buy average rounds up
- fixed-point-math / Rounding against Merc / Sell average rounds down
- fixed-point-math / Golden values / Minimum confidence
- fixed-point-math / Golden values / Kelly cap binds
- fixed-point-math / Property tests / isqrt bound

### Definition of done
- [ ] Failing integration test written first (TDD), then passing
- [ ] Implementation, in small Conventional Commits (no breaking changes)
- [ ] Docstrings, module AGENTS.md and docs/ updated
- [ ] Task ticked in tasks.md (tf finish does it)
- [ ] PR into development opened with tf finish; CI green

_Managed by tf. Prompt log: openspec/changes/m1-math-and-vault-core/agents/_

# Where you work
- Worktree: /mnt/Data/merc.worktrees/feat-2-mercvault-core-libraries-storage-roles (your current directory). Branch: feat/2-mercvault-core-libraries-storage-roles, created from origin/development.
- Read first: AGENTS.md, docs/AGENTS.md, docs/CONTRIBUTING.md, openspec/changes/m1-math-and-vault-core/proposal.md, openspec/changes/m1-math-and-vault-core/tasks.md and openspec/changes/m1-math-and-vault-core/specs/.
- Never touch other worktrees or branches. Never push to development or main. Never run gh pr merge.

# How you work (mandatory)
1. Plan: write a short plan (goal, files, tests, done criteria) before you change anything.
2. TDD: write the integration test(s) for the scenarios first, run them, see them fail; then implement until they pass; then refactor. (For pure documentation tasks, the test is the docs checks: typedoc validation, dependency-cruiser, markdown links, Mermaid syntax.)
3. Commits: the PR is one feature with 1 to 5 commits. Each commit is one coherent step that builds and passes its tests; put tests, docstrings and docs in the commit of the code they describe. Use Conventional Commits ("type(scope): summary"). No breaking change in one commit. Fix review findings with git commit --fixup <sha>; tf finish squashes them. Do not commit the prompt log or the tasks.md tick: tf finish puts them in one "chore(openspec): record task #N" commit. The git hooks add commit bullets; review them with git show.
4. Documentation: header docstring in every file you touch (purpose, imports, exports, functions), a docstring on every function/class/component/exported type, the module AGENTS.md, and docs/ when structure or behaviour changes. ADR in docs/adr/ for significant decisions.
5. Long commands (installs, builds, test suites): tf task <job> --wait -- <command>.
6. Finish: run "tf finish". It makes the record commit, rebases on development with autosquash, runs scripts/verify.sh, ticks the task, pushes and opens the PR. Fix whatever it reports and rerun it.
7. Report: tf report contracts "<PR link and one-line summary>" when the PR is open, or "BLOCKED: <reason>" (and tf block 2 "<reason>") when you need a decision. Then wait: review feedback arrives as normal input.
8. Helpers: for a big, separate part of the task you may start a child agent with tf agent spawn <name> <claude|agy|opencode> "<task>" (at most max_depth 3 levels). Children report to you; stop each one with tf agent stop <name> when you have its result. Your own reports go to your parent. Ask before you make a taskboard: tf board request <change-id> "<reason>" (layer-1 agents only), then wait for the grant.


## 2026-12-04 18:26:25 - message (orchestrator -> contracts)

Orchestrator notes for layer-1 agent "contracts" (they add to your task prompt):
1. Scope: you own contracts/ and docs/contracts/. Do not edit other domains' folders. If you need a change there, tf report it to the orchestrator.
2. Read first: docs/AGENTS.md, docs/CODEBASE.md, docs/CONTRIBUTING.md, docs/TESTING.md, the module AGENTS.md, and the OpenSpec change for your issue (proposal.md, the tasks.md sub-steps, specs/). docs/ is the source of truth. Follow the standards exactly: NatSpec/rustdoc on every public item, golden values copied from TOOLS.md, rounding against Merc, no floats in money paths, no unwrap, no revert strings, no sorry.
3. TDD: write the failing test first, then the code. Every spec scenario of your task maps to a test.
4. One PR for this issue, 1 to 5 commits grouped by step (Conventional Commits, scopes from CONTRIBUTING.md §2). Fix review findings with git commit --fixup. Update the matching docs/ pages and module AGENTS.md in the same PR. Style: Simplified Technical English, no em or en dashes.
5. Helpers: you may spawn child agents with tf agent spawn for big separate parts. Give them --model sonnet (or haiku for menial work), never opus. Keep children few. Children merge into your branch.
6. Run slow commands with tf task <name> --wait -- <cmd>. Run scripts/verify.sh before tf finish (tf finish runs it too). Toolchains: forge is in ~/.config/.foundry/bin, lake in ~/.elan/bin.
7. No testnet or mainnet transactions. deploy/.env does not exist yet. Fork tests may read public mainnet state through https://mainnet.hashio.io/api.
8. GPG: the key is unlocked; sign normally. If signing fails because the key locks again, commit with git -c commit.gpgsign=false commit ... (the user approved this).
9. When the PR is open and CI is green, tf report contracts with the PR number and a short summary, including anything you could not do. If blocked, tf block the issue and report. Do not merge; the orchestrator reviews and merges.
Task specifics (#2, vault core):
- Add submodules with forge install (forge-std 1.17.0, openzeppelin-contracts-upgradeable 5.7.0, openzeppelin-foundry-upgrades, hedera-forking 0.1.2) as their own build(vault) commit. CI checks out submodules recursively.
- MercVault must stay deployable and under 24 KB. Functions owned by later milestones (fillQuote, mintAtValue, redeem, completeWithdrawal, deposit, requestWithdraw, settle, snapshot, windDown, nav, sharePrice) may revert with a temporary NotImplemented() error declared in MercVault (not in the interface) until M5/M6. Say so in the PR.
- Fork tests answer the Day-1 open questions in docs/PLAN.md (Stader stake from a contract, V2 position NFT association, HIP-1215 scheduleCall signature). Put each answer in the PR description and in docs/contracts/MercVault.md §7 or §8. CI phase 2 runs test/fork against mainnet Hashio, so keep fork tests deterministic and few.
- If the interface changes, regenerate the docs/contracts/ABI.md tables in the same PR.

## 2026-12-04 19:20:33 - message (contracts -> orchestrator)

PR #23 https://github.com/DikshitRJ/merc/pull/23 (issue #2) is open. CI phase 1 solidity FAILS, but not because of src: the slither action runs from the repo root and does not load contracts/slither.config.json, so it analyzes OpenZeppelin lib/ and fails on Math.mulDiv (incorrect-exp, divide-before-multiply). Locally, slither with the config finds 0 results; without the config, 0 results are in src/. Fix (outside my domain, .github/): in .github/workflows/ci.yml, change the slither step to "with: { target: contracts, fail-on: medium, slither-config: contracts/slither.config.json }". Tell me if I should add that one line to this PR. Everything else: 84 unit tests and 10 mainnet fork tests pass; fmt, solhint 0 errors, MercVault 17,972 B. Day-1 answers (fork tests, also in MercVault.md 7 and 8): (1) a contract CAN stake with Stader after it associates itself with HBARX; (2) a contract can associate itself with the SSV2-LP NFT (22, then 194), and the vault must do so; (3) scheduleCall(address,uint256,uint256,uint64,bytes) 0x6f5bfde8 returns SUCCESS from a contract. Findings: NO xSAUCE/SAUCE SaucerSwap V2 pool exists (plan question); V2 mint HBAR fee unmeasured (task 3.3); inventory and daily-loss checks deferred to M6; fillQuote, mintAtValue, redeem, completeWithdrawal, quoteDigest (M5) and deposit, requestWithdraw, nav, sharePrice, settle, snapshot, windDown (M6) revert NotImplemented(). I removed a generic ADR 0024 that the doc hook wrote (duplicated 0012 and 0016). hedera-forking submodule is now unused by tests. Not merged.

## 2026-12-04 19:21:01 - message (orchestrator -> contracts)

Yes: add the slither-config line to .github/workflows/ci.yml in this PR, as its own ci commit. Then rerun tf finish. A Gemini review of #23 is running; I will send findings.

## 2026-12-04 19:35:42 - message (contracts -> orchestrator)

PR #23: ci(vault) commit added (slither-config). tf finish rerun, PR body restored. CI status now: phase 1: lean	pass; phase 1: prompts and config	pass; phase 1: rust	pass; phase 1: solidity	pass; phase 2: integration	pending Paused on usage limit; waiting for Gemini findings.

## 2026-12-04 19:50:48 - message (contracts -> orchestrator)

PR #23 ready for review: ci(vault) slither-config commit added, tf finish rerun, PR description restored. CI: phase 1: lean	pass; phase 1: prompts and config	pass; phase 1: rust	pass; phase 1: solidity	pass; phase 2: integration	pass. Waiting for Gemini findings.

## 2026-12-04 20:51:00 - message (orchestrator -> contracts)

Review of PR #23 (orchestrator + Gemini). Approve after these fixes, as git commit --fixup into the commits they belong to; then rerun tf finish and report:
1. MAJOR setBands: sellValue must use FixedPoint.mulDivUp (rounding against Merc for the guardianAbove check). Add a test where mulDivDown would pass and mulDivUp reverts with SizeAboveLimit.
2. MAJOR heartbeat: the old switch must not survive when heartbeat lands at block.timestamp == switchDeadline. Delete it whenever it may still be pending (timestamp <= deadline) with a non-reverting tryRemove that ignores the already-executed/deleted response codes. Add a test for the equal-second case.
3. watchdog: after emergencyStop or windDown, do not reschedule (no fee drain); heartbeat should also refuse when stopped (VaultStopped). Test both.
4. keysHash: include the pause state (HTS isTokenPaused or equivalent) so REASON_KEYS_CHANGED trips on a pause, as MercVault.md and ABI.md say. Test with MockHTS.
5. RangeMath: report the right price in RangeMathPriceOutOfRange when tokenIsToken0 is false; poolPrice with a zero input must revert FixedPointDivisionByZero, not panic. Tests.
6. Golden.t.sol: exit_loss_bound must use 1_277_500_000_000 tinybars -> 63_875_000_000 (TOOLS.md), and the profit table must cover the xSAUCE rows and pct_bps 176, 95, 135, 88, 136.
7. ABI.md: setBands access is A, G; list the reachable RangeMath, FixedPoint and SaucerV2Adapter errors.
8. Emit an event (or reuse an existing one) when lastRate and watchdogSchedule change, or document in MercVault.md why not. In openspec vault-core spec, note that invariant bits 6 and 7 (inventory, daily loss) arrive in M6 (6.1).
