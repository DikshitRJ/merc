# 0006. Cloudflare AI Gateway as model provider

- Date: 2026-12-04
- Status: Accepted

## Context

- Merc pays for its own thinking and must keep model choice open.

## Decision

- All model calls go through Cloudflare AI Gateway's OpenAI-compatible endpoint, paid per call with x402.
- Defaults: `@cf/openai/gpt-oss-120b` (strong), `@cf/openai/gpt-oss-20b` (cheap), `typesafe/jev` (decisions), `@cf/baai/bge-m3` (embeddings, 1024 dims).
- Every model id and base URL is an environment variable. Provider traits keep any OpenAI-compatible provider pluggable.

## Consequences

- One billing path and one place for logs and caching.
- Gateway outage stops thinking. Safety jobs do not depend on models.
