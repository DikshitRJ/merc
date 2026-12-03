# 0001. Record architecture decisions

- Date: 2026-12-04
- Status: Accepted

## Context

- Merc is built by humans and coding agents pairing over a short hackathon.
- Agents start each session without memory of earlier choices.
- Without a record, the same questions get reopened.

## Decision

- We record each significant decision as an ADR in `docs/adr/`, in Michael Nygard's format.
- Significant means: a framework, library or service; architecture, data model, infrastructure, build or deployment; a new top-level module; a security-relevant rule; the contract interface.
- We never delete an ADR. A new ADR supersedes it.

## Consequences

- Agents and new contributors can read why the system looks the way it does.
- Every design PR carries a small extra file.
