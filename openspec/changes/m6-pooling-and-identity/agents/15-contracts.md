---
issue: 15
branch: feat/15-mhbar-pooling-nav-settle-snapshot-and
agent: claude
model: sonnet --effort high
name: contracts
started: 2026-12-05 07:02:02
---

# Prompt log for #15

Every message between the orchestrator and this subagent, in order. Written by tf (deterministic).

## 2026-12-05 07:02:02 - initial prompt (orchestrator -> contracts)

You are subagent "contracts". Complete GitHub issue #15 and nothing else.

# Issue #15: feat: mHBAR pooling, NAV, settle, snapshot and wind-down
**OpenSpec change:** m6-pooling-and-identity (openspec/changes/m6-pooling-and-identity/)
**Task:** 6.1
**Importance:** 4
**Depends on:** none

mHBAR pooling, NAV, settle, snapshot and wind-down

### Spec scenarios to satisfy
- vault-pooling / Share minting / First deposit
- vault-pooling / Withdrawal at settle / Profit fee
- agent-identity / Paid read API / Unpaid books
- agent-identity / UCP checkout / Checkout

### Definition of done
- [ ] Failing integration test written first (TDD), then passing
- [ ] Implementation, in small Conventional Commits (no breaking changes)
- [ ] Docstrings, module AGENTS.md and docs/ updated
- [ ] Task ticked in tasks.md (tf finish does it)
- [ ] PR into development opened with tf finish; CI green

_Managed by tf. Prompt log: openspec/changes/m6-pooling-and-identity/agents/_

# Where you work
- Worktree: /mnt/Data/merc.worktrees/feat-15-mhbar-pooling-nav-settle-snapshot-and (your current directory). Branch: feat/15-mhbar-pooling-nav-settle-snapshot-and, created from origin/development.
- Read first: AGENTS.md, docs/AGENTS.md, docs/CONTRIBUTING.md, openspec/changes/m6-pooling-and-identity/proposal.md, openspec/changes/m6-pooling-and-identity/tasks.md and openspec/changes/m6-pooling-and-identity/specs/.
- Never touch other worktrees or branches. Never push to development or main. Never run gh pr merge.

# How you work (mandatory)
1. Plan: write a short plan (goal, files, tests, done criteria) before you change anything.
2. TDD: write the integration test(s) for the scenarios first, run them, see them fail; then implement until they pass; then refactor. (For pure documentation tasks, the test is the docs checks: typedoc validation, dependency-cruiser, markdown links, Mermaid syntax.)
3. Commits: the PR is one feature with 1 to 5 commits. Each commit is one coherent step that builds and passes its tests; put tests, docstrings and docs in the commit of the code they describe. Use Conventional Commits ("type(scope): summary"). No breaking change in one commit. Fix review findings with git commit --fixup <sha>; tf finish squashes them. Do not commit the prompt log or the tasks.md tick: tf finish puts them in one "chore(openspec): record task #N" commit. The git hooks add commit bullets; review them with git show.
4. Documentation: header docstring in every file you touch (purpose, imports, exports, functions), a docstring on every function/class/component/exported type, the module AGENTS.md, and docs/ when structure or behaviour changes. ADR in docs/adr/ for significant decisions.
5. Long commands (installs, builds, test suites): tf task <job> --wait -- <command>.
6. Finish: run "tf finish". It makes the record commit, rebases on development with autosquash, runs scripts/verify.sh, ticks the task, pushes and opens the PR. Fix whatever it reports and rerun it.
7. Report: tf report contracts "<PR link and one-line summary>" when the PR is open, or "BLOCKED: <reason>" (and tf block 15 "<reason>") when you need a decision. Then wait: review feedback arrives as normal input.
8. Helpers: for a big, separate part of the task you may start a child agent with tf agent spawn <name> <claude|agy|opencode> "<task>" (at most max_depth 3 levels). Children report to you; stop each one with tf agent stop <name> when you have its result. Your own reports go to your parent. Ask before you make a taskboard: tf board request <change-id> "<reason>" (layer-1 agents only), then wait for the grant.


## 2026-12-05 07:02:46 - message (orchestrator -> contracts)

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
Task: issue #15; the issue body and the OpenSpec change hold the details. Pace: hackathon, make it work, keep CI green, prove the spec scenarios, no deep self-review, no reviewer children. Notes for other agents go in the change's agents/ folder.
Includes watchdog invariant bits 6 and 7 (inventory cap, daily loss) deferred from M1.
Tools to use: load the Hedera skills with the Skill tool before writing system-contract code: system-contracts:hss-system-contract (scheduleCall, deleteSchedule) and system-contracts:hts-system-contract (HTS 0x167). Use the context7 MCP for OpenZeppelin and Foundry docs instead of guessing.
Size: MercVault is 23,562 of 24,576 bytes after #12. Put pooling, NAV and settle logic in linked libraries (like the adapters) so the vault stays under the EIP-170 limit; check forge build --sizes. Also add the inventory and daily-loss checks in fillQuote that #12 skipped (they need NAV).
