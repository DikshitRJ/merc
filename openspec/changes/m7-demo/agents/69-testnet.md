---
issue: 69
branch: feat/69-testnet-stand-ins-hts-stader-hbarx-whbar
agent: claude
model: sonnet --effort high
name: testnet
started: 2026-12-05 22:02:55
---

# Prompt log for #69

Every message between the orchestrator and this subagent, in order. Written by tf (deterministic).

## 2026-12-05 22:02:55 - initial prompt (orchestrator -> testnet)

You are subagent "testnet". Complete GitHub issue #69 and nothing else.

# Issue #69: Testnet stand-ins: HTS Stader, HBARX/WHBAR pool, seller and HCS topics
Option A from the owner: test the whole system on Hedera testnet with our own stand-ins, because Stader has no testnet deployment and the testnet HBARX/WHBAR V2 pool is empty (liquidity 0).

Facts (checked 2026-12-05):
- SaucerSwap testnet (docs.saucerswap.finance/developers/contracts): V2 factory 0.0.1197038, NonfungiblePositionManager 0.0.1308184, LP NFT 0.0.1310436, SwapRouter 0.0.1414040, QuoterV2 0.0.1390002, WHBAR contract 0.0.15057, WHBAR token 0.0.15058, WhbarHelper 0.0.5286055, SAUCE 0.0.1183558, xSAUCE 0.0.1418651, Mothership 0.0.1418650.
- No Stader contract on testnet. Testnet "HBARX" tokens are plain test tokens with no staking contract.
- contracts/test/mocks/MockStader.sol uses an ERC20. The vault associates HBARX as an HTS token, so the testnet stand-in must mint a real HTS token.
- scripts/README.md lists sim_seller, create_topics, measure_flow and fund_base, but none of them exists.

Do:
1. contracts/src/testnet/TestnetStader.sol: IStader on HTS. Creates its own fungible HTS token (8 decimals, treasury and supply key = the contract). stake() mints at R (1e8 scale, tinybars in) and sends to the caller; unStake(amount) takes the tokens (the vault approves the exact amount) and burns them; withdraw(index) pays native HBAR at min(R at unstake, R now) after a settable delay; getExchangeRate(); owner setRate, setDelay, fund. Keep the per-caller request index that the vault relies on (vault withdrawal id - 1).
2. contracts/script/TestnetSetup.s.sol: refuses any chain but 296. Deploys TestnetStader and its token, sets R, funds it, stakes to get test HBARX, wraps HBAR to WHBAR, creates and initializes an HBARX/WHBAR V2 pool (fee 1500) on the real testnet factory, adds a wide liquidity position, and prints the deploy/.env lines (STADER_STAKING_CONTRACT, HBARX_TOKEN_ID, WHBAR_TOKEN_ID, SAUCERSWAP_V2_* for testnet; xSAUCE left empty).
3. A seller for demos: swaps test HBARX to WHBAR through the testnet SwapRouter (exactInputSingle), with an amount.
4. HCS topics: a way to create the five topics in deploy/.env (merc subcommand with the hiero SDK already in merc-chain, or another small tool). Print the env lines.
5. ops.sh: testnet-setup, sim-sell and topics commands; dry run by default, --execute sends; testnet only (chain id 296), keystore only, same guards as deploy.
6. Tests: TestnetStader unit tests with MockHTS at 0x167 (stake, unstake, withdraw, rate, delay, owner checks), one test of MercVault redeeming through TestnetStader, ops_test.sh cases for the new commands. Ignored testnet end-to-end steps documented for when the key exists.
7. Docs: scripts/README.md matches reality (remove what does not exist), docs/TESTING.md testnet plan, and fix docs/TESTING.md line about fork tests: they read the real Stader rate and simulate stake, pool identity, tick math, NFT association and scheduleCall through eth_call; unStake, withdraw, position mint/collect/burn and Infinity Pool enter/leave are selector checks only. ADR 0037 for the testnet stand-ins.

Never send a transaction. No MercVault changes unless required (size limit 24,576). No floats.

# Where you work
- Worktree: /mnt/Data/merc.worktrees/feat-69-testnet-stand-ins-hts-stader-hbarx-whbar (your current directory). Branch: feat/69-testnet-stand-ins-hts-stader-hbarx-whbar, created from origin/development.
- Read first: AGENTS.md, docs/AGENTS.md, docs/CONTRIBUTING.md, openspec/changes/m7-demo/proposal.md, openspec/changes/m7-demo/tasks.md and openspec/changes/m7-demo/specs/.
- Never touch other worktrees or branches. Never push to development or main. Never run gh pr merge.

# How you work (mandatory)
1. Plan: write a short plan (goal, files, tests, done criteria) before you change anything.
2. TDD: write the integration test(s) for the scenarios first, run them, see them fail; then implement until they pass; then refactor. (For pure documentation tasks, the test is the docs checks: typedoc validation, dependency-cruiser, markdown links, Mermaid syntax.)
3. Commits: the PR is one feature with 1 to 5 commits. Each commit is one coherent step that builds and passes its tests; put tests, docstrings and docs in the commit of the code they describe. Use Conventional Commits ("type(scope): summary"). No breaking change in one commit. Fix review findings with git commit --fixup <sha>; tf finish squashes them. Do not commit the prompt log or the tasks.md tick: tf finish puts them in one "chore(openspec): record task #N" commit. The git hooks add commit bullets; review them with git show.
4. Documentation: header docstring in every file you touch (purpose, imports, exports, functions), a docstring on every function/class/component/exported type, the module AGENTS.md, and docs/ when structure or behaviour changes. ADR in docs/adr/ for significant decisions.
5. Long commands (installs, builds, test suites): tf task <job> --wait -- <command>.
6. Finish: run "tf finish". It makes the record commit, rebases on development with autosquash, runs scripts/verify.sh, ticks the task, pushes and opens the PR. Fix whatever it reports and rerun it.
7. Report: tf report testnet "<PR link and one-line summary>" when the PR is open, or "BLOCKED: <reason>" (and tf block 69 "<reason>") when you need a decision. Then wait: review feedback arrives as normal input.
8. Helpers: for a big, separate part of the task you may start a child agent with tf agent spawn <name> <claude|agy|opencode> "<task>" (at most max_depth 3 levels). Children report to you; stop each one with tf agent stop <name> when you have its result. Your own reports go to your parent. Ask before you make a taskboard: tf board request <change-id> "<reason>" (layer-1 agents only), then wait for the grant.


## 2026-12-05 22:03:43 - message (orchestrator -> testnet)

Orchestrator notes for layer-1 agent "testnet" (they add to your task prompt):
1. Scope: you own contracts/src/testnet/, contracts/script/, contracts/test/, scripts/, agent/ (only for the topics command), docs/. Do not edit other domains' folders. If you need a change there, tf report it to the orchestrator.
2. Read first: docs/AGENTS.md, docs/CODEBASE.md, docs/CONTRIBUTING.md, docs/TESTING.md, the module AGENTS.md files, and the OpenSpec change for your issue (proposal.md, tasks.md sub-steps, specs/). docs/ is the source of truth. Follow the standards exactly.
3. TDD: write the failing test first. Every spec scenario of your task maps to a test.
4. One PR for this issue, 1 to 5 commits grouped by step (Conventional Commits). Fix review findings with git commit --fixup. Update docs/ pages and module AGENTS.md in the same PR. Style: Simplified Technical English, no em or en dashes.
5. Helpers: you may spawn child agents with tf agent spawn for big separate parts. Give them --model sonnet (haiku for menial work), never opus. Keep children few; they merge into your branch.
6. Run slow commands with tf task <name> --wait -- <cmd>. Run scripts/verify.sh before tf finish. forge is in ~/.config/.foundry/bin, lake in ~/.elan/bin.
7. No testnet or mainnet transactions. Tests use mocks, fixtures or mainnet-fork reads; anything that needs a funded key is skipped or #[ignore].
8. GPG: sign normally; if signing fails because the key locked, commit with git -c commit.gpgsign=false commit ... (approved by the user).
9. When the PR is open and CI is green, tf report testnet with the PR number and a short summary, including anything you could not do. Do not merge.
Task: issue #69. Read it with gh issue view 69; it has the addresses and the full scope.
- Use the hts-system-contract and hss-system-contract skills and context7 for SaucerSwap/Uniswap v3 periphery ABIs. Hedera forge scripts that call HTS need --skip-simulation; document that.
- Do not touch deploy/docker-compose*.yml, deploy/.env.example API/tunnel lines or the networks: another change edits them now. You may add the new env names to deploy/.env.example in their own section.
- Pace: quick and correct. scripts/verify.sh, tf finish, tf report testnet with the PR number and what is tested and what waits for the key. No review round; I merge on green CI.
Tools to use: load the Hedera skills with the Skill tool before writing system-contract code: system-contracts:hss-system-contract (scheduleCall, deleteSchedule) and system-contracts:hts-system-contract (HTS 0x167). Use the context7 MCP for OpenZeppelin and Foundry docs instead of guessing.
