# 0022. Git branch model

- Date: 2026-12-04
- Status: Accepted

## Context

- Humans and agents commit in parallel.

## Decision

- `main` (production), `development` (staging), and `<type>/<issue>-<slug>` feature branches.
- PRs target `development`. Merge commits, never squash. Conventional Commits.
- A human merges the release PR into `main`.

## Consequences

- Readable history and a clear release gate.
- Feature branches must rebase often.
