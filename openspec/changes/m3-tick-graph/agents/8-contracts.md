---
issue: 8
branch: feat/8-vault-deployment-scripts-and-invariant
agent: claude
model: claude-opus-5-5 --effort high
name: contracts
started: 2026-12-04 21:34:54
---

# Prompt log for #8

Every message between the orchestrator and this subagent, in order. Written by tf (deterministic).

## 2026-12-04 21:34:54 - initial prompt (orchestrator -> contracts)

You are subagent "contracts". Complete GitHub issue #8 and nothing else.

# Issue #8: feat: Vault deployment scripts and invariant tests
**OpenSpec change:** m3-tick-graph (openspec/changes/m3-tick-graph/)
**Task:** 3.3
**Importance:** 3
**Depends on:** none

Vault deployment scripts and invariant tests

### Spec scenarios to satisfy
- tick-graph / Receipts for every number / Unreceipted number
- tick-graph / Commit before execute / Big seller tick
- tick-graph / Locked tools / Locked tool in scopes
- tick-graph / Quiet tick / Quiet market
- vault-deployment / Scripted deployment / Local deploy
- vault-deployment / Invariants / Unauthorised caller

### Definition of done
- [ ] Failing integration test written first (TDD), then passing
- [ ] Implementation, in small Conventional Commits (no breaking changes)
- [ ] Docstrings, module AGENTS.md and docs/ updated
- [ ] Task ticked in tasks.md (tf finish does it)
- [ ] PR into development opened with tf finish; CI green

_Managed by tf. Prompt log: openspec/changes/m3-tick-graph/agents/_

# Where you work
- Worktree: /mnt/Data/merc.worktrees/feat-8-vault-deployment-scripts-and-invariant (your current directory). Branch: feat/8-vault-deployment-scripts-and-invariant, created from origin/development.
- Read first: AGENTS.md, docs/AGENTS.md, docs/CONTRIBUTING.md, openspec/changes/m3-tick-graph/proposal.md, openspec/changes/m3-tick-graph/tasks.md and openspec/changes/m3-tick-graph/specs/.
- Never touch other worktrees or branches. Never push to development or main. Never run gh pr merge.

# How you work (mandatory)
1. Plan: write a short plan (goal, files, tests, done criteria) before you change anything.
2. TDD: write the integration test(s) for the scenarios first, run them, see them fail; then implement until they pass; then refactor. (For pure documentation tasks, the test is the docs checks: typedoc validation, dependency-cruiser, markdown links, Mermaid syntax.)
3. Commits: the PR is one feature with 1 to 5 commits. Each commit is one coherent step that builds and passes its tests; put tests, docstrings and docs in the commit of the code they describe. Use Conventional Commits ("type(scope): summary"). No breaking change in one commit. Fix review findings with git commit --fixup <sha>; tf finish squashes them. Do not commit the prompt log or the tasks.md tick: tf finish puts them in one "chore(openspec): record task #N" commit. The git hooks add commit bullets; review them with git show.
4. Documentation: header docstring in every file you touch (purpose, imports, exports, functions), a docstring on every function/class/component/exported type, the module AGENTS.md, and docs/ when structure or behaviour changes. ADR in docs/adr/ for significant decisions.
5. Long commands (installs, builds, test suites): tf task <job> --wait -- <command>.
6. Finish: run "tf finish". It makes the record commit, rebases on development with autosquash, runs scripts/verify.sh, ticks the task, pushes and opens the PR. Fix whatever it reports and rerun it.
7. Report: tf report contracts "<PR link and one-line summary>" when the PR is open, or "BLOCKED: <reason>" (and tf block 8 "<reason>") when you need a decision. Then wait: review feedback arrives as normal input.
8. Helpers: for a big, separate part of the task you may start a child agent with tf agent spawn <name> <claude|agy|opencode> "<task>" (at most max_depth 3 levels). Children report to you; stop each one with tf agent stop <name> when you have its result. Your own reports go to your parent. Ask before you make a taskboard: tf board request <change-id> "<reason>" (layer-1 agents only), then wait for the grant.


## 2026-12-04 21:35:41 - message (orchestrator -> contracts)

Orchestrator notes for layer-1 agent "contracts" (they add to your task prompt):
1. Scope: you own contracts/ and docs/contracts/. Do not edit other domains' folders. If you need a change there, tf report it to the orchestrator.
2. Read first: docs/AGENTS.md, docs/CODEBASE.md, docs/CONTRIBUTING.md, docs/TESTING.md, the module AGENTS.md files, and the OpenSpec change for your issue (proposal.md, tasks.md sub-steps, specs/). docs/ is the source of truth. Follow the standards exactly.
3. TDD: write the failing test first. Every spec scenario of your task maps to a test.
4. One PR for this issue, 1 to 5 commits grouped by step (Conventional Commits). Fix review findings with git commit --fixup. Update docs/ pages and module AGENTS.md in the same PR. Style: Simplified Technical English, no em or en dashes.
5. Helpers: you may spawn child agents with tf agent spawn for big separate parts. Give them --model sonnet (haiku for menial work), never opus. Keep children few; they merge into your branch.
6. Run slow commands with tf task <name> --wait -- <cmd>. Run scripts/verify.sh before tf finish. forge is in ~/.config/.foundry/bin, lake in ~/.elan/bin.
7. No testnet or mainnet transactions. Tests use mocks, fixtures or mainnet-fork reads; anything that needs a funded key is skipped or #[ignore].
8. GPG: sign normally; if signing fails because the key locked, commit with git -c commit.gpgsign=false commit ... (approved by the user).
9. When the PR is open and CI is green, tf report contracts with the PR number and a short summary, including anything you could not do. Do not merge.
Task specifics (#8, M3 deploy scripts and invariants):
- Deploy.s.sol: deploy adapter libraries, the linked implementation, ERC1967Proxy, initialize(agent, guardian, limits) from env (deploy/.env.example names; add missing ones to your report so the rust agent adds them to .env.example, or add them yourself if only contracts reads them). Configure.s.sol: createShareToken only if implemented, else skip; setTokenConfig for HBARX and xSAUCE; first heartbeat and watchdog. Upgrade.s.sol: guardian upgrade with openzeppelin-foundry-upgrades validation (unsafeAllow external-library-linking).
- A test that runs Deploy against a local fork or anvil-like setup and asserts roles and limits (vault-deployment spec).
- test/invariant: Handler + MercVault.invariant.t.sol for every TESTING.md section 3 invariant that applies to implemented functions (roles, band sides vs rate, nonces later). Keep runtime reasonable for CI.
- Upgrade test with a storage layout check.
- Record in MercVault.md section 9 the exact deploy steps and env names. Note the reviewer finding from #23: there is no xSAUCE/SAUCE SaucerSwap V2 pool on mainnet; document how xSAUCE quoting is configured (pool address in TokenConfig) and what is open.

## 2026-12-04 22:31:01 - message (orchestrator -> contracts)

Rule from the user, effective now: do not use the scratchpad or /tmp for anything another agent must read. All communication with subagents (task notes, review findings, handoffs, child reports) goes in OpenSpec: write it to openspec/changes/<change-id>/agents/<issue>-<name>-<topic>.md in your worktree and commit it with the task (tf already logs tells and reports there). Tell your child agents the same. Move any existing review file (for example the contracts-review findings in a scratchpad) into openspec/changes/<change-id>/agents/ now.

## 2026-12-04 22:54:26 - message (contracts -> orchestrator)

PR #25 https://github.com/DikshitRJ/merc/pull/25 open, CI green (both phases; OZ upgrade check ran in CI, 107 tests, 0 skipped). Adds Deploy/Configure/Upgrade scripts, 6 handler invariants, slot-pinned upgrade test, ADR 0025, MercVault.md sec 9/10. Sonnet review: 12 findings, 11 fixed, #5 documented (in agents/8-contracts-review-findings.md). Not done/notes: tick-graph scenarios belong to #6/#7; nonce/inventory/NAV invariants wait for M5/M6; no testnet deploy (scripts run on local anvil only; Hedera CREATE2 deployer presence unverified, forge falls back to CREATE); new contract-only env names added to deploy/.env.example (AGENT_EVM_ADDRESS, SAUCERSWAP_V2_LP_NFT_TOKEN_ID, LIMIT_MAX_POOL_DISCOUNT_BPS, LIMIT_PERFORMANCE_FEE_BPS, LIMIT_DEPOSIT_CAP_HBAR, LIMIT_WIND_DOWN_FLOOR_HBAR, HEARTBEAT_TIMEOUT_SECS, WATCHDOG_INTERVAL_SECS), may conflict with rust #7; ADR number 0025 may collide; finding: setLimits does not re-check live bands when minMargin rises (documented, no contract change).

## 2026-12-04 22:54:56 - message (orchestrator -> contracts)

Thanks. ADR 0025 and 0026 are taken by PR #24 (rust). Renumber your ADR to 0027 (file name, title, docs/adr/README.md, every link) as a fixup. A Gemini review of #25 is running; its findings will be written to openspec/changes/m3-tick-graph/agents/8-review-gemini.md in your worktree. Wait for my message before rerunning tf finish.

## 2026-12-04 23:01:22 - message (orchestrator -> contracts)

Gemini review of #25 is in openspec/changes/m3-tick-graph/agents/8-review-gemini.md (0 blocker, 0 major, 3 minor). Commit that file with the task. Fix all three as fixups: (1) pin every Layout slot in the upgrade test, including 12, 13, 17, 18, 19 and the packed stopped/windingDown bits; (2) handler: fuzz grantRole/revokeRole for GUARDIAN_ROLE and DEFAULT_ADMIN_ROLE, and guardian-only calls made as the agent; (3) MercVault.md section 9: record VAULT_ADDRESS before Configure. Make sure the ADR is 0027. Then rerun tf finish and report.

## 2026-12-04 23:03:16 - message (orchestrator -> contracts)

Pace change from the user (hackathon build): go faster. Fix blockers and major bugs only; skip minor findings unless they take a minute. Do not run your own extra review rounds or reviewer children; one Gemini review per PR from the orchestrator is enough. Keep tests that prove the spec scenarios and keep CI green, but do not chase exhaustive coverage. If you are mid-way through minor fixes, finish only what is nearly done, then tf finish and report.

## 2026-12-05 01:41:38 - message (orchestrator -> contracts)

PR #25 conflicts with development (PR #24 merged). Your worktree was re-created from origin at the same path; cd into it again. Rebase on origin/development, resolve conflicts (likely deploy/.env.example and docs/adr/README.md; keep both sides), rerun tf finish, and report. Tools to use: load the Hedera skills with the Skill tool before writing system-contract code: system-contracts:hss-system-contract (scheduleCall, deleteSchedule) and system-contracts:hts-system-contract (HTS 0x167). Use the context7 MCP for OpenZeppelin and Foundry docs instead of guessing.
