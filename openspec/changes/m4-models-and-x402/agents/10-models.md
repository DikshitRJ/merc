---
issue: 10
branch: feat/10-model-clients-prompt-loader-x402
agent: claude
model: sonnet --effort high
name: models
started: 2026-12-05 02:16:09
---

# Prompt log for #10

Every message between the orchestrator and this subagent, in order. Written by tf (deterministic).

## 2026-12-05 02:16:09 - initial prompt (orchestrator -> models)

You are subagent "models". Complete GitHub issue #10 and nothing else.

# Issue #10: feat: Model clients, prompt loader, x402 payments and real model steps with budget modes
**OpenSpec change:** m4-models-and-x402 (openspec/changes/m4-models-and-x402/)
**Task:** 4.1
**Importance:** 5
**Depends on:** none

Model clients, prompt loader, x402 payments and real model steps with budget modes

### Spec scenarios to satisfy
- model-steps / Second look / p equals 0.55
- model-steps / Exploit label / Exploit
- model-steps / Proof retries / Three failures
- model-steps / Budget / Survival
- model-steps / Prompt reload / Bad placeholder

### Definition of done
- [ ] Failing integration test written first (TDD), then passing
- [ ] Implementation, in small Conventional Commits (no breaking changes)
- [ ] Docstrings, module AGENTS.md and docs/ updated
- [ ] Task ticked in tasks.md (tf finish does it)
- [ ] PR into development opened with tf finish; CI green

_Managed by tf. Prompt log: openspec/changes/m4-models-and-x402/agents/_

# Where you work
- Worktree: /mnt/Data/merc.worktrees/feat-10-model-clients-prompt-loader-x402 (your current directory). Branch: feat/10-model-clients-prompt-loader-x402, created from origin/development.
- Read first: AGENTS.md, docs/AGENTS.md, docs/CONTRIBUTING.md, openspec/changes/m4-models-and-x402/proposal.md, openspec/changes/m4-models-and-x402/tasks.md and openspec/changes/m4-models-and-x402/specs/.
- Never touch other worktrees or branches. Never push to development or main. Never run gh pr merge.

# How you work (mandatory)
1. Plan: write a short plan (goal, files, tests, done criteria) before you change anything.
2. TDD: write the integration test(s) for the scenarios first, run them, see them fail; then implement until they pass; then refactor. (For pure documentation tasks, the test is the docs checks: typedoc validation, dependency-cruiser, markdown links, Mermaid syntax.)
3. Commits: the PR is one feature with 1 to 5 commits. Each commit is one coherent step that builds and passes its tests; put tests, docstrings and docs in the commit of the code they describe. Use Conventional Commits ("type(scope): summary"). No breaking change in one commit. Fix review findings with git commit --fixup <sha>; tf finish squashes them. Do not commit the prompt log or the tasks.md tick: tf finish puts them in one "chore(openspec): record task #N" commit. The git hooks add commit bullets; review them with git show.
4. Documentation: header docstring in every file you touch (purpose, imports, exports, functions), a docstring on every function/class/component/exported type, the module AGENTS.md, and docs/ when structure or behaviour changes. ADR in docs/adr/ for significant decisions.
5. Long commands (installs, builds, test suites): tf task <job> --wait -- <command>.
6. Finish: run "tf finish". It makes the record commit, rebases on development with autosquash, runs scripts/verify.sh, ticks the task, pushes and opens the PR. Fix whatever it reports and rerun it.
7. Report: tf report models "<PR link and one-line summary>" when the PR is open, or "BLOCKED: <reason>" (and tf block 10 "<reason>") when you need a decision. Then wait: review feedback arrives as normal input.
8. Helpers: for a big, separate part of the task you may start a child agent with tf agent spawn <name> <claude|agy|opencode> "<task>" (at most max_depth 3 levels). Children report to you; stop each one with tf agent stop <name> when you have its result. Your own reports go to your parent. Ask before you make a taskboard: tf board request <change-id> "<reason>" (layer-1 agents only), then wait for the grant.


## 2026-12-05 02:16:53 - message (orchestrator -> models)

Orchestrator notes for layer-1 agent "models" (they add to your task prompt):
1. Scope: you own agent/crates/merc-models, the prompt loader, x402 code, prompts/ and config/models*. Do not edit other domains' folders. If you need a change there, tf report it to the orchestrator.
2. Read first: docs/AGENTS.md, docs/CODEBASE.md, docs/CONTRIBUTING.md, docs/TESTING.md, the module AGENTS.md files, and the OpenSpec change for your issue (proposal.md, tasks.md sub-steps, specs/). docs/ is the source of truth. Follow the standards exactly.
3. TDD: write the failing test first. Every spec scenario of your task maps to a test.
4. One PR for this issue, 1 to 5 commits grouped by step (Conventional Commits). Fix review findings with git commit --fixup. Update docs/ pages and module AGENTS.md in the same PR. Style: Simplified Technical English, no em or en dashes.
5. Helpers: you may spawn child agents with tf agent spawn for big separate parts. Give them --model sonnet (haiku for menial work), never opus. Keep children few; they merge into your branch.
6. Run slow commands with tf task <name> --wait -- <cmd>. Run scripts/verify.sh before tf finish. forge is in ~/.config/.foundry/bin, lake in ~/.elan/bin.
7. No testnet or mainnet transactions. Tests use mocks, fixtures or mainnet-fork reads; anything that needs a funded key is skipped or #[ignore].
8. GPG: sign normally; if signing fails because the key locked, commit with git -c commit.gpgsign=false commit ... (approved by the user).
9. When the PR is open and CI is green, tf report models with the PR number and a short summary, including anything you could not do. Do not merge.
Task: issue #10 (M4 models, prompts and x402); the issue body and openspec/changes/m4-models-and-x402 hold the details. Started early with --force while #7 (tick graph, agent "rust") is still open:
- Build first what does not touch merc-graph: model clients behind traits (rig), prompt loader, budget modes, x402 payments. Tests use fakes or recorded fixtures; no paid calls in CI.
- Do not edit merc-graph or the merc binary until #7 merges. When it does, run git fetch origin development && git merge origin/development (merge, do not rebase), then wire the real model steps into the graph.
- If you need a change in a file the rust agent owns, write it in openspec/changes/m4-models-and-x402/agents/10-models-notes.md and tf report models.
Pace: hackathon, make it work, keep CI green, prove the spec scenarios, no deep self-review, no reviewer children.
Tools to use: load the rig skill (Skill tool, name "rig") before writing model or tool code with rig-core; use the context7 MCP for graph-flow, sqlx, alloy, hiero-sdk and rmcp docs instead of guessing; native-services-js:x402-payments and hedera-consensus-service skills describe the protocols (JS examples, same concepts).

## 2026-12-05 02:30:21 - message (models -> orchestrator)

Progress on #10: prompt loader (hashes, SIGHUP reload keeps old on error), budget modes, capped x402 payer + payment log, with tests, are committed (2 commits). #7 still open, so merc-graph wiring and the real Cloudflare/Jev clients wait. Needs from rust agent files are in openspec/changes/m4-models-and-x402/agents/10-models-notes.md (ToolCaller needs tool specs). Jev wire format is undocumented; I will assume POST /decide.

## 2026-12-05 02:30:33 - message (orchestrator -> models)

Good plan. Do not wait on #7 for the real clients: the Cloudflare LLM client, the Jev client and embeddings live in merc-models, so build them now with recorded-fixture tests. Jev: your POST /decide assumption is fine; keep the path configurable (DECISION_PATH) and list it as an open item in docs/MODELS.md. merc_tools::specs(&ToolScope) and ToolSpec already exist on development; reuse them for ToolCaller::specs. Do the graph and binary wiring after #7 (PR #26) merges, using git merge origin/development.

## 2026-12-05 02:36:53 - message (models -> orchestrator)

Real clients done (uncommitted until #7 merges, they use #7's DecisionModel/Llm traits): CloudflareLlm (tool loop, plan retry, budget gate, Frugal->cheap), JevClient (assumed POST /decide, DECISION_PATH), CloudflareEmbedder, injection.rs, docs + ADR 0029. 20+ tests green, clippy clean. Waiting for PR #26 to merge, then I commit, wire graph/binary, run verify and tf finish.

## 2026-12-05 02:59:44 - message (orchestrator -> models)

PR #26 (#7) is merged. Run git fetch origin development && git merge origin/development (merge, not rebase), commit your clients, wire the graph and binary, run scripts/verify.sh, then tf finish and report the PR.
