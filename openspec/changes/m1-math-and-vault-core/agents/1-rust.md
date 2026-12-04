---
issue: 1
branch: feat/1-merc-math-units-rounding-and-every-tools
agent: claude
model: claude-opus-5-5 --effort high
name: rust
started: 2026-12-04 18:19:06
---

# Prompt log for #1

Every message between the orchestrator and this subagent, in order. Written by tf (deterministic).

## 2026-12-04 18:19:06 - initial prompt (orchestrator -> rust)

You are subagent "rust". Complete GitHub issue #1 and nothing else.

# Issue #1: feat: merc-math: units, rounding and every TOOLS.md formula with golden and property tests
**OpenSpec change:** m1-math-and-vault-core (openspec/changes/m1-math-and-vault-core/)
**Task:** 1.1
**Importance:** 5
**Depends on:** none

merc-math: units, rounding and every TOOLS.md formula with golden and property tests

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
- Worktree: /mnt/Data/merc.worktrees/feat-1-merc-math-units-rounding-and-every-tools (your current directory). Branch: feat/1-merc-math-units-rounding-and-every-tools, created from origin/development.
- Read first: AGENTS.md, docs/AGENTS.md, docs/CONTRIBUTING.md, openspec/changes/m1-math-and-vault-core/proposal.md, openspec/changes/m1-math-and-vault-core/tasks.md and openspec/changes/m1-math-and-vault-core/specs/.
- Never touch other worktrees or branches. Never push to development or main. Never run gh pr merge.

# How you work (mandatory)
1. Plan: write a short plan (goal, files, tests, done criteria) before you change anything.
2. TDD: write the integration test(s) for the scenarios first, run them, see them fail; then implement until they pass; then refactor. (For pure documentation tasks, the test is the docs checks: typedoc validation, dependency-cruiser, markdown links, Mermaid syntax.)
3. Commits: the PR is one feature with 1 to 5 commits. Each commit is one coherent step that builds and passes its tests; put tests, docstrings and docs in the commit of the code they describe. Use Conventional Commits ("type(scope): summary"). No breaking change in one commit. Fix review findings with git commit --fixup <sha>; tf finish squashes them. Do not commit the prompt log or the tasks.md tick: tf finish puts them in one "chore(openspec): record task #N" commit. The git hooks add commit bullets; review them with git show.
4. Documentation: header docstring in every file you touch (purpose, imports, exports, functions), a docstring on every function/class/component/exported type, the module AGENTS.md, and docs/ when structure or behaviour changes. ADR in docs/adr/ for significant decisions.
5. Long commands (installs, builds, test suites): tf task <job> --wait -- <command>.
6. Finish: run "tf finish". It makes the record commit, rebases on development with autosquash, runs scripts/verify.sh, ticks the task, pushes and opens the PR. Fix whatever it reports and rerun it.
7. Report: tf report rust "<PR link and one-line summary>" when the PR is open, or "BLOCKED: <reason>" (and tf block 1 "<reason>") when you need a decision. Then wait: review feedback arrives as normal input.
8. Helpers: for a big, separate part of the task you may start a child agent with tf agent spawn <name> <claude|agy|opencode> "<task>" (at most max_depth 3 levels). Children report to you; stop each one with tf agent stop <name> when you have its result. Your own reports go to your parent. Ask before you make a taskboard: tf board request <change-id> "<reason>" (layer-1 agents only), then wait for the grant.


## 2026-12-04 18:26:25 - message (orchestrator -> rust)

Orchestrator notes for layer-1 agent "rust" (they add to your task prompt):
1. Scope: you own agent/ (Rust workspace), prompts/ and deploy/.env.example. Do not edit other domains' folders. If you need a change there, tf report it to the orchestrator.
2. Read first: docs/AGENTS.md, docs/CODEBASE.md, docs/CONTRIBUTING.md, docs/TESTING.md, the module AGENTS.md, and the OpenSpec change for your issue (proposal.md, the tasks.md sub-steps, specs/). docs/ is the source of truth. Follow the standards exactly: NatSpec/rustdoc on every public item, golden values copied from TOOLS.md, rounding against Merc, no floats in money paths, no unwrap, no revert strings, no sorry.
3. TDD: write the failing test first, then the code. Every spec scenario of your task maps to a test.
4. One PR for this issue, 1 to 5 commits grouped by step (Conventional Commits, scopes from CONTRIBUTING.md §2). Fix review findings with git commit --fixup. Update the matching docs/ pages and module AGENTS.md in the same PR. Style: Simplified Technical English, no em or en dashes.
5. Helpers: you may spawn child agents with tf agent spawn for big separate parts. Give them --model sonnet (or haiku for menial work), never opus. Keep children few. Children merge into your branch.
6. Run slow commands with tf task <name> --wait -- <cmd>. Run scripts/verify.sh before tf finish (tf finish runs it too). Toolchains: forge is in ~/.config/.foundry/bin, lake in ~/.elan/bin.
7. No testnet or mainnet transactions. deploy/.env does not exist yet. Fork tests may read public mainnet state through https://mainnet.hashio.io/api.
8. GPG: the key is unlocked; sign normally. If signing fails because the key locks again, commit with git -c commit.gpgsign=false commit ... (the user approved this).
9. When the PR is open and CI is green, tf report rust with the PR number and a short summary, including anything you could not do. If blocked, tf block the issue and report. Do not merge; the orchestrator reviews and merges.
Task specifics (#1, merc-math only):
- Change only agent/crates/merc-math (and docs/TOOLS.md if a doc fix is needed). Other crates come in M3.
- Newtypes Price, Amount, Prob, Bps live in merc-math (it may depend only on thiserror and serde); merc-domain re-exports them later.
- tests/golden.rs asserts every TOOLS.md §4 and §5 golden value exactly; proptest properties from TESTING.md §2.
- Do not change agent/deny.toml or CI; they are green now.

## 2026-12-04 19:04:37 - message (orchestrator -> rust)

Review of PR #21 (orchestrator + Gemini): approve after these fixes, as git commit --fixup into the commits they belong to, then rerun tf finish and report:
1. range.rs fill_profit: when profit < 0, pct_bps must round down (toward negative infinity). Rounding notional up shrinks the loss magnitude. Example: fill_profit(Buy, 100_000_001, 100_000_001, 100_000_000, 1, 0) gives pct_bps -5000; it must be -10000 (use notional rounded down for negative profit, or floor the signed division). Add this case as a unit test.
2. proptests.rs: add no-panic properties for mul_div_down, mul_div_up, Amount::from_whole, exit_within_cap, loss_bps, avg_fill(Sell) and fill_profit(Buy) (TESTING.md §2).
3. docs/TOOLS.md: make the display figures match the exact outputs: xSAUCE buy (1.35%), band too high (1.36%), expected_value 146.256 HBAR (or say "146.25, floored display").
4. simulate.rs: module Exports list must name exit_within_cap and loss_bps; loss_bps # Errors must list Overflow and BpsOutOfRange.
