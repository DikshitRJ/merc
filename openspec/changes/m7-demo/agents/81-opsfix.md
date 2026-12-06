---
issue: 81
branch: fix/81-ops-sh-merc-fallback-never-reaches-cargo
agent: claude
model: opus
name: opsfix
started: 2026-12-06 16:10:36
---

# Prompt log for #81

Every message between the orchestrator and this subagent, in order. Written by tf (deterministic).

## 2026-12-06 16:10:36 - initial prompt (orchestrator -> opsfix)

You are subagent "opsfix". Complete GitHub issue #81 and nothing else.

# Issue #81: ops.sh: merc fallback never reaches cargo, and run needs a --build option
Two `scripts/ops.sh` problems block the first testnet run.

1. `merc()` (ops.sh:175) checks `command -v merc`. That finds the `merc` shell function itself, so the script runs `command merc`, which skips functions and fails with "merc: command not found" when no merc binary is installed. `status`, `run` and `topics` all break. ops_test.sh misses it because it puts a stub merc on PATH. Fix: look only for a file on PATH (`type -P merc`), else `cargo run`. Test: a run without merc on PATH falls back to cargo (stub cargo).
2. `run` now starts the stack with `--pull always` (ADR 0044), but no GHCR image exists until the first release reaches main. Add `run --build`: adds `-f deploy/docker-compose.build.yml` and `up -d --build` instead of `--pull always`. Test both forms in ops_test.sh. Document in scripts/README.md and the ops.sh help.

# Where you work
- Worktree: /mnt/Data/merc.worktrees/fix-81-ops-sh-merc-fallback-never-reaches-cargo (your current directory). Branch: fix/81-ops-sh-merc-fallback-never-reaches-cargo, created from origin/development.
- Read first: AGENTS.md, docs/AGENTS.md, docs/CONTRIBUTING.md, openspec/changes/m7-demo/proposal.md, openspec/changes/m7-demo/tasks.md and openspec/changes/m7-demo/specs/.
- Never touch other worktrees or branches. Never push to development or main. Never run gh pr merge.

# How you work (mandatory)
1. Plan: write a short plan (goal, files, tests, done criteria) before you change anything.
2. TDD: write the integration test(s) for the scenarios first, run them, see them fail; then implement until they pass; then refactor. (For pure documentation tasks, the test is the docs checks: typedoc validation, dependency-cruiser, markdown links, Mermaid syntax.)
3. Commits: the PR is one feature with 1 to 5 commits. Each commit is one coherent step that builds and passes its tests; put tests, docstrings and docs in the commit of the code they describe. Use Conventional Commits ("type(scope): summary"). No breaking change in one commit. Fix review findings with git commit --fixup <sha>; tf finish squashes them. Do not commit the prompt log or the tasks.md tick: tf finish puts them in one "chore(openspec): record task #N" commit. The git hooks add commit bullets; review them with git show.
4. Documentation: header docstring in every file you touch (purpose, imports, exports, functions), a docstring on every function/class/component/exported type, the module AGENTS.md, and docs/ when structure or behaviour changes. ADR in docs/adr/ for significant decisions.
5. Long commands (installs, builds, test suites): tf task <job> --wait -- <command>.
6. Finish: run "tf finish". It makes the record commit, rebases on development with autosquash, runs scripts/verify.sh, ticks the task, pushes and opens the PR. Fix whatever it reports and rerun it.
7. Report: tf report opsfix "<PR link and one-line summary>" when the PR is open, or "BLOCKED: <reason>" (and tf block 81 "<reason>") when you need a decision. Then wait: review feedback arrives as normal input.
8. Helpers: for a big, separate part of the task you may start a child agent with tf agent spawn <name> <claude|agy|opencode> "<task>" (at most max_depth 3 levels). Children report to you; stop each one with tf agent stop <name> when you have its result. Your own reports go to your parent. Ask before you make a taskboard: tf board request <change-id> "<reason>" (layer-1 agents only), then wait for the grant.

