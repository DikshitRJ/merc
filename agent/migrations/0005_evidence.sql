-- Investigate's evidence summary. EMBEDDING_DIM is 1024; changing it needs a re-embed migration.
create table evidence (
    id uuid primary key,
    tick_id uuid not null unique references ticks (id) on delete cascade,
    summary text not null,
    receipt_ids text[] not null default '{}',
    embedding vector(1024),
    created_at timestamptz not null default now()
);
create index evidence_embedding_idx on evidence using hnsw (embedding vector_cosine_ops);
