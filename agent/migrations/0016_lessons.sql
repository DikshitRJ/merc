-- Playbook lessons. Stored only when every cited fill exists and is closed (merc-store checks).
create table lessons (
    id uuid primary key,
    text text not null,
    evidence_fills uuid[] not null check (cardinality(evidence_fills) > 0),
    embedding vector(1024),
    hcs_seq bigint,
    created_at timestamptz not null default now()
);
create index lessons_embedding_idx on lessons using hnsw (embedding vector_cosine_ops);
