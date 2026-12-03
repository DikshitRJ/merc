# 0009. Postgres, pgvector and sqlx

- Date: 2026-12-04
- Status: Accepted

## Context

- Merc stores sessions, receipts, fills, judgments, lessons and embeddings.
- The LLM must query history without writing SQL.

## Decision

- Postgres 18 with pgvector 0.8.7 in Docker. sqlx 0.9 with compile-time checked queries and migrations.
- `query_history` takes typed filters mapped to prepared statements. `playbook_search` uses HNSW vector search.

## Consequences

- One database for state, history and RAG.
- Changing the embedding dimension needs a migration and a re-embed.
