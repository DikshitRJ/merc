---
issue: 73
branch: fix/73-forge-scripts-cannot-send-vault-calls
agent: claude
model: sonnet --effort high
name: htsfix
started: 2026-12-05 23:10:57
---

# Prompt log for #73

Every message between the orchestrator and this subagent, in order. Written by tf (deterministic).

## 2026-12-05 23:10:57 - initial prompt (orchestrator -> htsfix)

You are subagent "htsfix". Complete GitHub issue #73 and nothing else.

# Issue #73: Forge scripts cannot send vault calls that touch HTS (local run hits empty 0x167)
Found by the testnet agent in PR #72.

- What is wrong: forge script runs every call in its local EVM before it broadcasts. 0x167 (HTS) has no code there, so any vault call that reaches HTS reverts locally and the script stops. --skip-simulation does not help: it skips the on-chain simulation, not the local run.
- Affected: Configure.s.sol (createShareToken creates mHBAR through HTS; token association when adding HBARX, WHBAR and the LP NFT) and any other script call into HTS.
- Not affected: TestnetSetup and TestnetSell (#72) already use phased low-level calls.
- Fix options: (a) emulate HTS in the scripts with hedera-forking (htsSetup) so the local run passes and the real transaction is broadcast; (b) send the HTS-touching calls with cast send, which estimates gas on the Hedera relay. Prefer (b) for createShareToken, which needs the real HTS fee.
- Verify on testnet when the funded key exists.

# Where you work
- Worktree: /mnt/Data/merc.worktrees/fix-73-forge-scripts-cannot-send-vault-calls (your current directory). Branch: fix/73-forge-scripts-cannot-send-vault-calls, created from origin/development.
- Read first: AGENTS.md, docs/AGENTS.md, docs/CONTRIBUTING.md, openspec/changes/m7-demo/proposal.md, openspec/changes/m7-demo/tasks.md and openspec/changes/m7-demo/specs/.
- Never touch other worktrees or branches. Never push to development or main. Never run gh pr merge.

# How you work (mandatory)
1. Plan: write a short plan (goal, files, tests, done criteria) before you change anything.
2. TDD: write the integration test(s) for the scenarios first, run them, see them fail; then implement until they pass; then refactor. (For pure documentation tasks, the test is the docs checks: typedoc validation, dependency-cruiser, markdown links, Mermaid syntax.)
3. Commits: the PR is one feature with 1 to 5 commits. Each commit is one coherent step that builds and passes its tests; put tests, docstrings and docs in the commit of the code they describe. Use Conventional Commits ("type(scope): summary"). No breaking change in one commit. Fix review findings with git commit --fixup <sha>; tf finish squashes them. Do not commit the prompt log or the tasks.md tick: tf finish puts them in one "chore(openspec): record task #N" commit. The git hooks add commit bullets; review them with git show.
4. Documentation: header docstring in every file you touch (purpose, imports, exports, functions), a docstring on every function/class/component/exported type, the module AGENTS.md, and docs/ when structure or behaviour changes. ADR in docs/adr/ for significant decisions.
5. Long commands (installs, builds, test suites): tf task <job> --wait -- <command>.
6. Finish: run "tf finish". It makes the record commit, rebases on development with autosquash, runs scripts/verify.sh, ticks the task, pushes and opens the PR. Fix whatever it reports and rerun it.
7. Report: tf report htsfix "<PR link and one-line summary>" when the PR is open, or "BLOCKED: <reason>" (and tf block 73 "<reason>") when you need a decision. Then wait: review feedback arrives as normal input.
8. Helpers: for a big, separate part of the task you may start a child agent with tf agent spawn <name> <claude|agy|opencode> "<task>" (at most max_depth 3 levels). Children report to you; stop each one with tf agent stop <name> when you have its result. Your own reports go to your parent. Ask before you make a taskboard: tf board request <change-id> "<reason>" (layer-1 agents only), then wait for the grant.


## 2026-12-05 23:11:41 - message (orchestrator -> htsfix)

Orchestrator notes for layer-1 agent "htsfix" (they add to your task prompt):
1. Scope: you own contracts/script/, scripts/ops.sh, scripts/tests/, contracts/test/ (script tests), docs/. Do not edit other domains' folders. If you need a change there, tf report it to the orchestrator.
2. Read first: docs/AGENTS.md, docs/CODEBASE.md, docs/CONTRIBUTING.md, docs/TESTING.md, the module AGENTS.md files, and the OpenSpec change for your issue (proposal.md, tasks.md sub-steps, specs/). docs/ is the source of truth. Follow the standards exactly.
3. TDD: write the failing test first. Every spec scenario of your task maps to a test.
4. One PR for this issue, 1 to 5 commits grouped by step (Conventional Commits). Fix review findings with git commit --fixup. Update docs/ pages and module AGENTS.md in the same PR. Style: Simplified Technical English, no em or en dashes.
5. Helpers: you may spawn child agents with tf agent spawn for big separate parts. Give them --model sonnet (haiku for menial work), never opus. Keep children few; they merge into your branch.
6. Run slow commands with tf task <name> --wait -- <cmd>. Run scripts/verify.sh before tf finish. forge is in ~/.config/.foundry/bin, lake in ~/.elan/bin.
7. No testnet or mainnet transactions. Tests use mocks, fixtures or mainnet-fork reads; anything that needs a funded key is skipped or #[ignore].
8. GPG: sign normally; if signing fails because the key locked, commit with git -c commit.gpgsign=false commit ... (approved by the user).
9. When the PR is open and CI is green, tf report htsfix with the PR number and a short summary, including anything you could not do. Do not merge.
Task: issue #73 (gh issue view 73). Make the deploy and configure path work on Hedera although forge runs every script call in its local EVM first, where 0x167 (HTS) has no code.

Known HTS touch points: MercVault.initialize associates the LP position NFT (HederaTokens.associate), so the ERC1967Proxy constructor in Deploy.s.sol reverts locally; Configure.s.sol createShareToken creates mHBAR through HTS; adding tokens associates them. Find every other script call that reaches 0x167 or 0x16b (HSS) the same way.

Approach (preferred): split each script so that forge broadcasts only calls that never reach HTS/HSS, and send the HTS-touching calls with cast (cast send / cast send --create), which estimates gas on the Hedera relay where HTS is real. Example: forge deploys the implementation and prints the initialize calldata; ops.sh then creates the proxy with cast send --create (ERC1967Proxy bytecode + abi-encoded (impl, initData)); createShareToken and token adds go through cast send with --value where needed. Use the same keystore account (--account) and the same guards as today (testnet default, --mainnet rules, chain id check, no --private-key, dry run unless --execute: in dry run print the cast commands instead of running them). Read the deployed addresses from the broadcast JSON or the cast receipt, never from local results.
See how PR #72 handled this in contracts/script/TestnetSetup.s.sol (phased low-level calls) and reuse its pattern where it fits.

Tests: a forge test (or a forge script run with no RPC) proving each forge phase now runs with nothing at 0x167 and 0x16b; ops_test.sh cases with stub cast/forge proving the order of steps, that dry run sends nothing, that --execute calls cast with --account and never --private-key, and that the proxy address comes from the receipt. Keep every existing test green. MercVault must not change.
Docs: scripts/README.md deploy steps, docs/contracts/MercVault.md deploy section, docs/TESTING.md, ADR only if the deploy flow decision is significant (next free number after 0038).
Never send a transaction. Pace: quick and correct. scripts/verify.sh, tf finish, tf report htsfix with the PR number. No review round; I merge on green CI.
Tools to use: load the Hedera skills with the Skill tool before writing system-contract code: system-contracts:hss-system-contract (scheduleCall, deleteSchedule) and system-contracts:hts-system-contract (HTS 0x167). Use the context7 MCP for OpenZeppelin and Foundry docs instead of guessing.
