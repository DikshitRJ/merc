# 0043. Docker images build on main only

Date: 2026-12-06

Status: Accepted

## Context

ADR 0035 built and scanned both images on every push and pull request, and published them on pushes to `development` and `main`. Each run builds the Rust agent and the Lean checker, which is slow and uses CI minutes. The user asked that only `main` build images.

## Decision

- `images.yml` runs only on a push to `main`. It builds, scans, publishes and signs both images in that run.
- Pull requests and other branches, `development` included, build no image.
- The rest of ADR 0035 stands: pinned bases and actions, Trivy gates, SBOM, provenance and cosign.

## Consequences

- A Dockerfile mistake shows up only after the release PR merges into `main`. `scripts/tests/images_test.sh` still checks the Dockerfiles and compose files in CI phase 1 on every branch.
- Staging runs the `main` images ([ADR 0044](0044-compose-runs-the-ghcr-images.md)) or a local build with `deploy/docker-compose.build.yml`. There is no `development` image tag.
- This supersedes the trigger and publish rules of ADR 0035.
