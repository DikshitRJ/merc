---
issue: 83
branch: feat/83-decision-client-support-the-flat
agent: claude
model: opus
name: laya
started: 2026-12-06 16:41:22
---

# Prompt log for #83

Every message between the orchestrator and this subagent, in order. Written by tf (deterministic).

## 2026-12-06 16:41:22 - initial prompt (orchestrator -> laya)

You are subagent "laya". Complete GitHub issue #83 and nothing else.

# Issue #83: Decision client: support the flat TypeSafe body for local Laya on Ollama
Laya (Convai Innovations, `ollama pull laya`, Ollama 0.40+) is a local decision model. Ollama serves it at `POST /v1/systemone` with TypeSafe's native Jev body: `{model, state, questions}`, answered by the same `answers` shapes as Cloudflare (`noul`, `probabilities`). Cloudflare's `/ai/run` wraps `state` and `questions` in `input` (#79).

Do: a `DECISION_API` setting, `cloudflare` (default, `input` wrapper) or `typesafe` (flat body, for Laya on Ollama and TypeSafe's own API). `JevConfig` gains the flag. Test both bodies against the mock gateway. Document in deploy/.env.example (with the local Laya values), docs/MODELS.md and ADR 0042.

# Where you work
- Worktree: /mnt/Data/merc.worktrees/feat-83-decision-client-support-the-flat (your current directory). Branch: feat/83-decision-client-support-the-flat, created from origin/development.
- Read first: AGENTS.md, docs/AGENTS.md, docs/CONTRIBUTING.md, openspec/changes/m7-demo/proposal.md, openspec/changes/m7-demo/tasks.md and openspec/changes/m7-demo/specs/.
- Never touch other worktrees or branches. Never push to development or main. Never run gh pr merge.

# How you work (mandatory)
1. Plan: write a short plan (goal, files, tests, done criteria) before you change anything.
2. TDD: write the integration test(s) for the scenarios first, run them, see them fail; then implement until they pass; then refactor. (For pure documentation tasks, the test is the docs checks: typedoc validation, dependency-cruiser, markdown links, Mermaid syntax.)
3. Commits: the PR is one feature with 1 to 5 commits. Each commit is one coherent step that builds and passes its tests; put tests, docstrings and docs in the commit of the code they describe. Use Conventional Commits ("type(scope): summary"). No breaking change in one commit. Fix review findings with git commit --fixup <sha>; tf finish squashes them. Do not commit the prompt log or the tasks.md tick: tf finish puts them in one "chore(openspec): record task #N" commit. The git hooks add commit bullets; review them with git show.
4. Documentation: header docstring in every file you touch (purpose, imports, exports, functions), a docstring on every function/class/component/exported type, the module AGENTS.md, and docs/ when structure or behaviour changes. ADR in docs/adr/ for significant decisions.
5. Long commands (installs, builds, test suites): tf task <job> --wait -- <command>.
6. Finish: run "tf finish". It makes the record commit, rebases on development with autosquash, runs scripts/verify.sh, ticks the task, pushes and opens the PR. Fix whatever it reports and rerun it.
7. Report: tf report laya "<PR link and one-line summary>" when the PR is open, or "BLOCKED: <reason>" (and tf block 83 "<reason>") when you need a decision. Then wait: review feedback arrives as normal input.
8. Helpers: for a big, separate part of the task you may start a child agent with tf agent spawn <name> <claude|agy|opencode> "<task>" (at most max_depth 3 levels). Children report to you; stop each one with tf agent stop <name> when you have its result. Your own reports go to your parent. Ask before you make a taskboard: tf board request <change-id> "<reason>" (layer-1 agents only), then wait for the grant.

