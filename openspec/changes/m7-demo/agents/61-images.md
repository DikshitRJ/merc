---
issue: 61
branch: ci/61-build-harden-and-publish-the-docker
agent: claude
model: sonnet --effort high
name: images
started: 2026-12-05 16:45:55
---

# Prompt log for #61

Every message between the orchestrator and this subagent, in order. Written by tf (deterministic).

## 2026-12-05 16:45:55 - initial prompt (orchestrator -> images)

You are subagent "images". Complete GitHub issue #61 and nothing else.

# Issue #61: Build, harden and publish the Docker images to GHCR
The repo is public. CI builds no agent image and publishes nothing.
Do:
- .github/workflows/images.yml: build the agent (deploy/Dockerfile.agent) and lean-checker (proofs/checker/Dockerfile) images. PRs build only; pushes to development and main push to ghcr.io/<owner>/merc-agent and ghcr.io/<owner>/merc-lean-checker with sha, branch and latest (main) tags. Permissions least privilege (contents: read, packages: write, id-token: write only where needed). Actions pinned by commit SHA.
- Trivy scans: vulnerabilities (fail on fixable HIGH/CRITICAL) and secrets (fail on any). SBOM and provenance attestations. cosign keyless signing of pushed digests.
- Root .dockerignore (exclude .git, **/target, **/.env*, keystore, secrets, *.pem, *.key, contracts/out, proofs/.lake, node_modules).
- Harden both Dockerfiles: base images pinned by digest; minimal non-root runtime (distroless/cc or debian slim with nothing extra); no curl/git/build tools in runtime; pinned elan installer (checksum) instead of curl | sh from master; OCI labels (source, revision).
- Harden compose: read_only, tmpfs, cap_drop ALL, security_opt no-new-privileges, healthchecks, depends_on healthy.
- Verify no secret is in any layer, ENV, ARG or label: docker history --no-trunc and a trivy secret scan; record the result in the PR.
- Docs: docs/ARCHITECTURE.md section 10 and an ADR for the image pipeline.

# Where you work
- Worktree: /mnt/Data/merc.worktrees/ci-61-build-harden-and-publish-the-docker (your current directory). Branch: ci/61-build-harden-and-publish-the-docker, created from origin/development.
- Read first: AGENTS.md, docs/AGENTS.md, docs/CONTRIBUTING.md, openspec/changes/m7-demo/proposal.md, openspec/changes/m7-demo/tasks.md and openspec/changes/m7-demo/specs/.
- Never touch other worktrees or branches. Never push to development or main. Never run gh pr merge.

# How you work (mandatory)
1. Plan: write a short plan (goal, files, tests, done criteria) before you change anything.
2. TDD: write the integration test(s) for the scenarios first, run them, see them fail; then implement until they pass; then refactor. (For pure documentation tasks, the test is the docs checks: typedoc validation, dependency-cruiser, markdown links, Mermaid syntax.)
3. Commits: the PR is one feature with 1 to 5 commits. Each commit is one coherent step that builds and passes its tests; put tests, docstrings and docs in the commit of the code they describe. Use Conventional Commits ("type(scope): summary"). No breaking change in one commit. Fix review findings with git commit --fixup <sha>; tf finish squashes them. Do not commit the prompt log or the tasks.md tick: tf finish puts them in one "chore(openspec): record task #N" commit. The git hooks add commit bullets; review them with git show.
4. Documentation: header docstring in every file you touch (purpose, imports, exports, functions), a docstring on every function/class/component/exported type, the module AGENTS.md, and docs/ when structure or behaviour changes. ADR in docs/adr/ for significant decisions.
5. Long commands (installs, builds, test suites): tf task <job> --wait -- <command>.
6. Finish: run "tf finish". It makes the record commit, rebases on development with autosquash, runs scripts/verify.sh, ticks the task, pushes and opens the PR. Fix whatever it reports and rerun it.
7. Report: tf report images "<PR link and one-line summary>" when the PR is open, or "BLOCKED: <reason>" (and tf block 61 "<reason>") when you need a decision. Then wait: review feedback arrives as normal input.
8. Helpers: for a big, separate part of the task you may start a child agent with tf agent spawn <name> <claude|agy|opencode> "<task>" (at most max_depth 3 levels). Children report to you; stop each one with tf agent stop <name> when you have its result. Your own reports go to your parent. Ask before you make a taskboard: tf board request <change-id> "<reason>" (layer-1 agents only), then wait for the grant.


## 2026-12-05 16:46:37 - message (orchestrator -> images)

Orchestrator notes for layer-1 agent "images" (they add to your task prompt):
1. Scope: you own .github/workflows/images.yml, .dockerignore, deploy/Dockerfile.agent, proofs/checker/Dockerfile, deploy/docker-compose*.yml, docs/ARCHITECTURE.md section 10, docs/adr. Do not edit other domains' folders. If you need a change there, tf report it to the orchestrator.
2. Read first: docs/AGENTS.md, docs/CODEBASE.md, docs/CONTRIBUTING.md, docs/TESTING.md, the module AGENTS.md files, and the OpenSpec change for your issue (proposal.md, tasks.md sub-steps, specs/). docs/ is the source of truth. Follow the standards exactly.
3. TDD: write the failing test first. Every spec scenario of your task maps to a test.
4. One PR for this issue, 1 to 5 commits grouped by step (Conventional Commits). Fix review findings with git commit --fixup. Update docs/ pages and module AGENTS.md in the same PR. Style: Simplified Technical English, no em or en dashes.
5. Helpers: you may spawn child agents with tf agent spawn for big separate parts. Give them --model sonnet (haiku for menial work), never opus. Keep children few; they merge into your branch.
6. Run slow commands with tf task <name> --wait -- <cmd>. Run scripts/verify.sh before tf finish. forge is in ~/.config/.foundry/bin, lake in ~/.elan/bin.
7. No testnet or mainnet transactions. Tests use mocks, fixtures or mainnet-fork reads; anything that needs a funded key is skipped or #[ignore].
8. GPG: sign normally; if signing fails because the key locked, commit with git -c commit.gpgsign=false commit ... (approved by the user).
9. When the PR is open and CI is green, tf report images with the PR number and a short summary, including anything you could not do. Do not merge.
Task: issue #61 (read it with gh issue view 61). Build, harden and publish the Docker images to GHCR; the repo is public, so no secret may reach any image, layer, ARG, ENV or label.
- Build both images locally (podman or docker) to prove they build; run docker history --no-trunc and a secret scan (install trivy into ~/.local/bin from its GitHub release if needed) and record the results in the PR body.
- The workflow must not push on pull_request events; it pushes on push to development and main only.
- Use context7 for docker/build-push-action, docker/metadata-action, aquasecurity/trivy-action, sigstore/cosign-installer options. Pin actions by commit SHA.
- Keep CI phases 1 and 2 untouched except where needed; images.yml is its own workflow.
Pace: quick and correct. scripts/verify.sh, tf finish, tf report images with the PR number and the verification results. No review round; I merge on green CI.

## 2026-12-05 17:06:00 - message (orchestrator -> images)

Verified on development c20c512: the agent image still does not build. podman build -f deploy/Dockerfile.agent . fails at cargo build with "failed to run custom build command for openssl-sys v0.9.118" (no libssl-dev in the build stage). Fix it in your PR (libssl-dev in build, libssl3 in runtime, or switch the dependency to rustls if that is a small change), and prove both images build and the agent image runs (merc --version) before tf finish. Put the build and run output in the PR body.
