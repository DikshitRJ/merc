-- Post-mortems written after fills.
create table post_mortems (
    id uuid primary key,
    body jsonb not null,
    embedding vector(1024),
    created_at timestamptz not null default now()
);
create index post_mortems_embedding_idx on post_mortems using hnsw (embedding vector_cosine_ops);
