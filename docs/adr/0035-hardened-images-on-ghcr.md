# 0035. Hardened images published to GHCR

- Date: 2026-12-05
- Status: Accepted

## Context

- The repository is public. CI built no agent image and published nothing.
- The Dockerfiles used floating base tags, ran `curl | sh` from the elan master branch and shipped curl and git in the lean-checker runtime.
- A public image must hold no secret in any layer, ENV, ARG or label.

## Decision

- `.github/workflows/images.yml` builds the agent and lean-checker images on every push and pull request. Pull requests build and scan only.
- A push to `development` or `main` publishes `ghcr.io/<owner>/merc-agent` and `ghcr.io/<owner>/merc-lean-checker`. Tags: the commit sha, the branch name, and `latest` on `main`. (Superseded: images build on `main` only, [ADR 0043](0043-images-build-on-main-only.md).)
- Trivy scans each image before the push. A fixable HIGH or CRITICAL vulnerability fails the job. Any secret fails the job.
- The publish job pushes with SBOM and provenance attestations and signs each pushed digest with keyless cosign. Only this job has `packages: write` and `id-token: write`.
- Every action is pinned by commit SHA. Both Dockerfiles pin base images by digest.
- Runtime images use Debian slim with a numeric non-root user. The agent adds only `ca-certificates`. The lean-checker runtime adds nothing: the Lean toolchain is copied from a build stage that also holds curl.
- The elan release is pinned by version and sha256. The Lean toolchain download is not checksummed by elan, so it stays a known gap.
- Health checks use bash `/dev/tcp`, so no curl is needed. Distroless was not chosen because it has no shell for this check.
- Compose sets `read_only`, `tmpfs`, `cap_drop: ALL`, `no-new-privileges` and health checks on all three services. Postgres keeps the five capabilities its entrypoint needs.
- Compose can run a published image: set `MERC_AGENT_IMAGE` or `MERC_LEAN_CHECKER_IMAGE` to a digest.

## Consequences

- Anyone can pull a signed image and verify it with `cosign verify`.
- Digest pins do not update themselves. A person bumps them, or a later change adds a bot.
- Trivy runs before the push on a local build. The pushed image comes from the same cached layers, but its digest is not scanned again.
- The images are linux/amd64 only, because the elan checksum is for that platform.
- The agent health check calls `/.well-known/agent-card.json`. A change to that route needs the check updated in both the Dockerfile and compose.
