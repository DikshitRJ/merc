# 0011. Editable prompts, skills and feeds

- Date: 2026-12-04
- Status: Accepted

## Context

- Prompts change more often than code. The user asked for them in files, not in Rust.

## Decision

- Step prompts, skills, Jev questions and tool scopes live in `prompts/`. Feeds live in `config/feeds.json`.
- They load at start and on SIGHUP. Each file's SHA-256 is recorded in every card on HCS.

## Consequences

- Prompt changes need no rebuild and stay traceable.
- Prompts need their own review and CI checks (no locked tools in scopes).
