# 29. Adopt RMCP for agent communication

Date: 2026-12-05

## Status

Proposed

## Context

The system needs a robust protocol for agent-to-agent communication. The current setup lacks a standardized transport for these interactions.

## Decision

We will use the RMCP library with server and transport-streamable-http-server features.

## Consequences

Agents can communicate via a standardized protocol. Developers must learn the RMCP library patterns.
