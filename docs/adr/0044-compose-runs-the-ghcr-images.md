# 0044. Compose runs the published GHCR images

Date: 2026-12-06

Status: Accepted

## Context

`deploy/docker-compose.yml` built the agent and lean-checker images on the host. The Rust and Lean builds are slow, and a host build is not the image that CI scanned and signed. `images.yml` publishes signed images to GHCR from `main` (ADR 0043).

## Decision

- The agent and lean-checker services pull `ghcr.io/dikshitrj/merc-agent` and `ghcr.io/dikshitrj/merc-lean-checker`, tag `latest` by default. The main compose file has no `build` section.
- `MERC_AGENT_IMAGE` and `MERC_LEAN_CHECKER_IMAGE` override the image, for example with a digest pin.
- `ops.sh run` starts the stack with `up -d --pull always`.
- `deploy/docker-compose.build.yml` adds the `build` sections back, tags `:local` images and sets `pull_policy: build`.
- `scripts/tests/deploy_test.sh` checks the GHCR default, the digest override and the build override.

## Consequences

- The host runs the same image that CI scanned, signed and attested.
- The images exist only after the first push to `main`. The GHCR packages must be public, or the host must run `docker login ghcr.io`.
- A change to a Dockerfile or to the agent code reaches a host only after it merges to `main`, unless the operator uses the build override.
- `latest` moves. Production pins a digest.
