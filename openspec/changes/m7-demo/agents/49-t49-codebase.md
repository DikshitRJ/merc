---
issue: 49
branch: fix/49-codebase-review-fix-findings-in-proofs
agent: claude
model: opus
name: t49-codebase
started: 2026-12-05 12:01:14
---

# Prompt log for #49

Every message between the orchestrator and this subagent, in order. Written by tf (deterministic).

## 2026-12-05 12:01:14 - initial prompt (orchestrator -> t49-codebase)

You are subagent "t49-codebase". Complete GitHub issue #49 and nothing else.

# Issue #49: Codebase review: fix findings in proofs/, prompts/, config/, scripts/, deploy/, CI
Phase 2 of the end-of-project review: Gemini 4 Hydrogen reviewers read this part of the codebase. Their findings are filed as post-merge-review issues and fixed here. Findings: openspec/changes/m7-demo/agents/review-*.md on this branch.

# Where you work
- Worktree: /mnt/Data/merc.worktrees/fix-49-codebase-review-fix-findings-in-proofs (your current directory). Branch: fix/49-codebase-review-fix-findings-in-proofs, created from origin/development.
- Read first: AGENTS.md, docs/AGENTS.md, docs/CONTRIBUTING.md, openspec/changes/m7-demo/proposal.md, openspec/changes/m7-demo/tasks.md and openspec/changes/m7-demo/specs/.
- Never touch other worktrees or branches. Never push to development or main. Never run gh pr merge.

# How you work (mandatory)
1. Plan: write a short plan (goal, files, tests, done criteria) before you change anything.
2. TDD: write the integration test(s) for the scenarios first, run them, see them fail; then implement until they pass; then refactor. (For pure documentation tasks, the test is the docs checks: typedoc validation, dependency-cruiser, markdown links, Mermaid syntax.)
3. Commits: the PR is one feature with 1 to 5 commits. Each commit is one coherent step that builds and passes its tests; put tests, docstrings and docs in the commit of the code they describe. Use Conventional Commits ("type(scope): summary"). No breaking change in one commit. Fix review findings with git commit --fixup <sha>; tf finish squashes them. Do not commit the prompt log or the tasks.md tick: tf finish puts them in one "chore(openspec): record task #N" commit. The git hooks add commit bullets; review them with git show.
4. Documentation: header docstring in every file you touch (purpose, imports, exports, functions), a docstring on every function/class/component/exported type, the module AGENTS.md, and docs/ when structure or behaviour changes. ADR in docs/adr/ for significant decisions.
5. Long commands (installs, builds, test suites): tf task <job> --wait -- <command>.
6. Finish: run "tf finish". It makes the record commit, rebases on development with autosquash, runs scripts/verify.sh, ticks the task, pushes and opens the PR. Fix whatever it reports and rerun it.
7. Report: tf report t49-codebase "<PR link and one-line summary>" when the PR is open, or "BLOCKED: <reason>" (and tf block 49 "<reason>") when you need a decision. Then wait: review feedback arrives as normal input.
8. Helpers: for a big, separate part of the task you may start a child agent with tf agent spawn <name> <claude|agy|opencode> "<task>" (at most max_depth 3 levels). Children report to you; stop each one with tf agent stop <name> when you have its result. Your own reports go to your parent. Ask before you make a taskboard: tf board request <change-id> "<reason>" (layer-1 agents only), then wait for the grant.

