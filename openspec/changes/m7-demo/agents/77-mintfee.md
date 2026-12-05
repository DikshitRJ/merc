---
issue: 77
branch: fix/77-real-saucerswap-v2-mints-need-the-hbar
agent: claude
model: sonnet --effort high
name: mintfee
started: 2026-12-06 00:56:27
---

# Prompt log for #77

Every message between the orchestrator and this subagent, in order. Written by tf (deterministic).

## 2026-12-06 00:56:27 - initial prompt (orchestrator -> mintfee)

You are subagent "mintfee". Complete GitHub issue #77 and nothing else.

# Issue #77: Real SaucerSwap V2 mints need the HBAR mint fee (MF revert)
Found by the #75 agent (PR #76) on a mainnet eth_call: SaucerSwap V2 NonfungiblePositionManager.mint reverts with "MF" when no HBAR fee is sent. MercVault sends 0, so every real band placement reverts.

Facts (docs.saucerswap.finance/developers/v2/liquidity/liquidity-position-fee and new-liquidity-position):
- factory.mintFee() returns the fee in US tinycents. Convert it to tinybars at the network exchange rate (in a contract: the exchange rate system contract 0x168, tinycentsToTinybars). Today the fee is between 1 and 2 HBAR.
- SaucerSwap's example sends value = fee (+ HBAR if HBAR is a pool input) with multicall([mint, refundETH]) so excess HBAR comes back. Adding liquidity to an existing position also pays the fee.
- The recipient must be associated with the LP NFT (the vault does it in initialize).
- From an EOA eth_call the relay takes value in weibars (1 tinybar = 1e10 weibar); inside a contract msg.value is tinybars.

Do:
1. SaucerV2Adapter (and any increaseLiquidity path): read mintFee, convert through 0x168 (with a small safety margin), send it with multicall([mint, refundETH]); clear error if the vault lacks HBAR for the fee. Account for the fee in NAV/daily-loss math only if it changes reported numbers (document either way). MercVault stays under 24,576 bytes.
2. Mocks: MockPositionManager requires the fee like the real one (revert "MF" when short) and supports multicall/refundETH; a MockExchangeRate at 0x168 for unit tests.
3. Agent: the gate/plan accounts for the fee per band (cost in HBAR) if it affects profitability checks; config for the margin if needed.
4. Fork test (eth_call probe on real Hedera mainnet, the same pattern as SaucerBand.fork.t.sol): a probe that mints a WHBAR-only band fully below the live price with the correct fee via multicall gets liquidity > 0. Un-skip test_bandBelowThePriceMintsWithLiquidity. PR #76 saw the simulated mint still revert with no reason after paying a fee: find out why (fee units, multicall vs direct mint, WHBAR allowance/association of the probe, refundETH, exchange rate) and record the answer.
5. Docs: MercVault.md, ABI.md, TOOLS.md if fees change the math, TESTING.md.

# Where you work
- Worktree: /mnt/Data/merc.worktrees/fix-77-real-saucerswap-v2-mints-need-the-hbar (your current directory). Branch: fix/77-real-saucerswap-v2-mints-need-the-hbar, created from origin/development.
- Read first: AGENTS.md, docs/AGENTS.md, docs/CONTRIBUTING.md, openspec/changes/m7-demo/proposal.md, openspec/changes/m7-demo/tasks.md and openspec/changes/m7-demo/specs/.
- Never touch other worktrees or branches. Never push to development or main. Never run gh pr merge.

# How you work (mandatory)
1. Plan: write a short plan (goal, files, tests, done criteria) before you change anything.
2. TDD: write the integration test(s) for the scenarios first, run them, see them fail; then implement until they pass; then refactor. (For pure documentation tasks, the test is the docs checks: typedoc validation, dependency-cruiser, markdown links, Mermaid syntax.)
3. Commits: the PR is one feature with 1 to 5 commits. Each commit is one coherent step that builds and passes its tests; put tests, docstrings and docs in the commit of the code they describe. Use Conventional Commits ("type(scope): summary"). No breaking change in one commit. Fix review findings with git commit --fixup <sha>; tf finish squashes them. Do not commit the prompt log or the tasks.md tick: tf finish puts them in one "chore(openspec): record task #N" commit. The git hooks add commit bullets; review them with git show.
4. Documentation: header docstring in every file you touch (purpose, imports, exports, functions), a docstring on every function/class/component/exported type, the module AGENTS.md, and docs/ when structure or behaviour changes. ADR in docs/adr/ for significant decisions.
5. Long commands (installs, builds, test suites): tf task <job> --wait -- <command>.
6. Finish: run "tf finish". It makes the record commit, rebases on development with autosquash, runs scripts/verify.sh, ticks the task, pushes and opens the PR. Fix whatever it reports and rerun it.
7. Report: tf report mintfee "<PR link and one-line summary>" when the PR is open, or "BLOCKED: <reason>" (and tf block 77 "<reason>") when you need a decision. Then wait: review feedback arrives as normal input.
8. Helpers: for a big, separate part of the task you may start a child agent with tf agent spawn <name> <claude|agy|opencode> "<task>" (at most max_depth 3 levels). Children report to you; stop each one with tf agent stop <name> when you have its result. Your own reports go to your parent. Ask before you make a taskboard: tf board request <change-id> "<reason>" (layer-1 agents only), then wait for the grant.


## 2026-12-06 00:57:12 - message (orchestrator -> mintfee)

Orchestrator notes for layer-1 agent "mintfee" (they add to your task prompt):
1. Scope: you own contracts/src/adapters/, contracts/src/libraries/, contracts/test/, agent/ (only if fee changes the gate math), docs/. Do not edit other domains' folders. If you need a change there, tf report it to the orchestrator.
2. Read first: docs/AGENTS.md, docs/CODEBASE.md, docs/CONTRIBUTING.md, docs/TESTING.md, the module AGENTS.md files, and the OpenSpec change for your issue (proposal.md, tasks.md sub-steps, specs/). docs/ is the source of truth. Follow the standards exactly.
3. TDD: write the failing test first. Every spec scenario of your task maps to a test.
4. One PR for this issue, 1 to 5 commits grouped by step (Conventional Commits). Fix review findings with git commit --fixup. Update docs/ pages and module AGENTS.md in the same PR. Style: Simplified Technical English, no em or en dashes.
5. Helpers: you may spawn child agents with tf agent spawn for big separate parts. Give them --model sonnet (haiku for menial work), never opus. Keep children few; they merge into your branch.
6. Run slow commands with tf task <name> --wait -- <cmd>. Run scripts/verify.sh before tf finish. forge is in ~/.config/.foundry/bin, lake in ~/.elan/bin.
7. No testnet or mainnet transactions. Tests use mocks, fixtures or mainnet-fork reads; anything that needs a funded key is skipped or #[ignore].
8. GPG: sign normally; if signing fails because the key locked, commit with git -c commit.gpgsign=false commit ... (approved by the user).
9. When the PR is open and CI is green, tf report mintfee with the PR number and a short summary, including anything you could not do. Do not merge.
Task: issue #77 (gh issue view 77); it has the facts and the scope.
- Read contracts/test/fork/SaucerBand.fork.t.sol first (from PR #76): it already proves the MF revert. Fork tests: --fork-url https://mainnet.hashio.io/api. System contracts (0x167, 0x168, 0x16b) have no code on a Foundry fork: use eth_call probes on real Hedera as the existing fork tests do.
- Use the hts-system-contract skill and context7 (Uniswap v3 periphery multicall/refundETH; Hedera exchange rate system contract).
- Red first. Pace: quick and correct. scripts/verify.sh, tf finish, tf report mintfee with the PR number, whether a real mint with liquidity is proven, and the cause of the earlier no-reason revert. No review round; I merge on green CI.
Tools to use: load the Hedera skills with the Skill tool before writing system-contract code: system-contracts:hss-system-contract (scheduleCall, deleteSchedule) and system-contracts:hts-system-contract (HTS 0x167). Use the context7 MCP for OpenZeppelin and Foundry docs instead of guessing.
