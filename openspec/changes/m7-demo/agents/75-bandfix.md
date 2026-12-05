---
issue: 75
branch: fix/75-bands-that-cross-the-current-pool-price
agent: claude
model: sonnet --effort high
name: bandfix
started: 2026-12-05 23:43:46
---

# Prompt log for #75

Every message between the orchestrator and this subagent, in order. Written by tf (deterministic).

## 2026-12-05 23:43:46 - initial prompt (orchestrator -> bandfix)

You are subagent "bandfix". Complete GitHub issue #75 and nothing else.

# Issue #75: Bands that cross the current pool price revert on the real SaucerSwap
Reported by the owner, confirmed by the orchestrator.

- What is wrong: SaucerV2Adapter.placeBand (contracts/src/adapters/SaucerV2Adapter.sol:45) mints a one-sided position (amount0Desired or amount1Desired = 0, mins 0) without reading the pool price. On SaucerSwap V2 (Uniswap v3 style) a one-sided position is only valid when the whole range is on one side of the current tick: a WHBAR-only (token1) buy band needs tickUpper <= current tick; an HBARX-only (token0) sell band needs tickLower > current tick. When the current price is inside the band, liquidity is 0 and the mint reverts.
- Failing case: the flagship example. docs/IDEA.md:349 pool 1.281, docs/IDEA.md:385 setBands(HBARX, buy 1.270 to 1.285).
- Why tests miss it: contracts/test/mocks/MockPositionManager.sol:77 accepts any one-sided deposit regardless of price.

Fix:
1. Agent: wherever bands are planned, checked and executed, cap a buy band's top at the current pool price (aligned down to a tick boundary at or below the current tick) and a sell band's bottom at the current price (aligned up, above the current tick). If the capped band is empty, skip it with a reason. Re-read the pool price at Execute and cap again or abort, because the price moves between Plan and Execute. Lean proof params and the proof hash use the capped band.
2. Contract (defense in depth): placeBand reads slot0 and reverts with a clear error when the band crosses the current tick for its side. MercVault stays under 24,576 bytes.
3. MockPositionManager behaves like the real one: one-sided in range or on the wrong side gives no liquidity / reverts like Uniswap v3. Fix the tests that depended on the old mock.
4. Fork test that mints a real position on Hedera mainnet through eth_call (same probe pattern as Stader.fork.t.sol StakeProbe and SaucerV2.fork.t.sol AssociateProbe): a probe contract wraps HBAR to WHBAR, associates WHBAR, HBARX and the LP NFT, approves the position manager, pays any SaucerSwap mint fee, and mints a WHBAR-only band. Band fully below the live price: success with liquidity > 0. Band straddling the live price: reverts. Derive ticks from live slot0.
5. Docs: fix the IDEA.md example (band top at or below 1.281), TOOLS.md and any other doc that shows a band crossing the price.

# Where you work
- Worktree: /mnt/Data/merc.worktrees/fix-75-bands-that-cross-the-current-pool-price (your current directory). Branch: fix/75-bands-that-cross-the-current-pool-price, created from origin/development.
- Read first: AGENTS.md, docs/AGENTS.md, docs/CONTRIBUTING.md, openspec/changes/m7-demo/proposal.md, openspec/changes/m7-demo/tasks.md and openspec/changes/m7-demo/specs/.
- Never touch other worktrees or branches. Never push to development or main. Never run gh pr merge.

# How you work (mandatory)
1. Plan: write a short plan (goal, files, tests, done criteria) before you change anything.
2. TDD: write the integration test(s) for the scenarios first, run them, see them fail; then implement until they pass; then refactor. (For pure documentation tasks, the test is the docs checks: typedoc validation, dependency-cruiser, markdown links, Mermaid syntax.)
3. Commits: the PR is one feature with 1 to 5 commits. Each commit is one coherent step that builds and passes its tests; put tests, docstrings and docs in the commit of the code they describe. Use Conventional Commits ("type(scope): summary"). No breaking change in one commit. Fix review findings with git commit --fixup <sha>; tf finish squashes them. Do not commit the prompt log or the tasks.md tick: tf finish puts them in one "chore(openspec): record task #N" commit. The git hooks add commit bullets; review them with git show.
4. Documentation: header docstring in every file you touch (purpose, imports, exports, functions), a docstring on every function/class/component/exported type, the module AGENTS.md, and docs/ when structure or behaviour changes. ADR in docs/adr/ for significant decisions.
5. Long commands (installs, builds, test suites): tf task <job> --wait -- <command>.
6. Finish: run "tf finish". It makes the record commit, rebases on development with autosquash, runs scripts/verify.sh, ticks the task, pushes and opens the PR. Fix whatever it reports and rerun it.
7. Report: tf report bandfix "<PR link and one-line summary>" when the PR is open, or "BLOCKED: <reason>" (and tf block 75 "<reason>") when you need a decision. Then wait: review feedback arrives as normal input.
8. Helpers: for a big, separate part of the task you may start a child agent with tf agent spawn <name> <claude|agy|opencode> "<task>" (at most max_depth 3 levels). Children report to you; stop each one with tf agent stop <name> when you have its result. Your own reports go to your parent. Ask before you make a taskboard: tf board request <change-id> "<reason>" (layer-1 agents only), then wait for the grant.


## 2026-12-05 23:44:28 - message (orchestrator -> bandfix)

Orchestrator notes for layer-1 agent "bandfix" (they add to your task prompt):
1. Scope: you own agent/ (merc-tools, merc-graph, merc-math as needed), contracts/src/adapters/, contracts/src/libraries/RangeMath.sol, contracts/test/, proofs/checker templates only if params change, docs/. Do not edit other domains' folders. If you need a change there, tf report it to the orchestrator.
2. Read first: docs/AGENTS.md, docs/CODEBASE.md, docs/CONTRIBUTING.md, docs/TESTING.md, the module AGENTS.md files, and the OpenSpec change for your issue (proposal.md, tasks.md sub-steps, specs/). docs/ is the source of truth. Follow the standards exactly.
3. TDD: write the failing test first. Every spec scenario of your task maps to a test.
4. One PR for this issue, 1 to 5 commits grouped by step (Conventional Commits). Fix review findings with git commit --fixup. Update docs/ pages and module AGENTS.md in the same PR. Style: Simplified Technical English, no em or en dashes.
5. Helpers: you may spawn child agents with tf agent spawn for big separate parts. Give them --model sonnet (haiku for menial work), never opus. Keep children few; they merge into your branch.
6. Run slow commands with tf task <name> --wait -- <cmd>. Run scripts/verify.sh before tf finish. forge is in ~/.config/.foundry/bin, lake in ~/.elan/bin.
7. No testnet or mainnet transactions. Tests use mocks, fixtures or mainnet-fork reads; anything that needs a funded key is skipped or #[ignore].
8. GPG: sign normally; if signing fails because the key locked, commit with git -c commit.gpgsign=false commit ... (approved by the user).
9. When the PR is open and CI is green, tf report bandfix with the PR number and a short summary, including anything you could not do. Do not merge.
Task: issue #75 (gh issue view 75); it has the full scope.
- Find where bands are planned and executed in the agent (Plan/Gate/Execute steps, the set_bands tool, the gate's fill_profit checks) and where the pool tick/price is read (merc-chain pool reads, tryPoolPrice in the adapter).
- Use context7 for Uniswap v3 NonfungiblePositionManager/LiquidityAmounts semantics; SaucerSwap V2 mainnet addresses are in docs/contracts/MercVault.md and SaucerV2.fork.t.sol. Fork tests run with --fork-url https://mainnet.hashio.io/api; never trust Stader R from a Foundry fork (see Stader.fork.t.sol).
- Red first: a test that shows the crossing band reverts with the realistic mock, and an agent test that shows the plan caps at the pool price.
- Pace: quick and correct. scripts/verify.sh, tf finish, tf report bandfix with the PR number and what is tested. No review round; I merge on green CI.
Tools to use: load the Hedera skills with the Skill tool before writing system-contract code: system-contracts:hss-system-contract (scheduleCall, deleteSchedule) and system-contracts:hts-system-contract (HTS 0x167). Use the context7 MCP for OpenZeppelin and Foundry docs instead of guessing.Tools to use: load the rig skill (Skill tool, name "rig") before writing model or tool code with rig-core; use the context7 MCP for graph-flow, sqlx, alloy, hiero-sdk and rmcp docs instead of guessing; native-services-js:x402-payments and hedera-consensus-service skills describe the protocols (JS examples, same concepts).
