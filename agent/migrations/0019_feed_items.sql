-- Feed items. Tools return headlines and summaries first; read_feed_item pages the body.
create table feed_items (
    id uuid primary key,
    feed_id text not null references feeds (id) on delete cascade,
    url text not null,
    title text not null,
    body text not null,
    summary text not null default '',
    tags text[] not null default '{}',
    published_at timestamptz not null,
    embedding vector(1024),
    unique (feed_id, url)
);
create index feed_items_published_idx on feed_items (published_at desc);
create index feed_items_embedding_idx on feed_items using hnsw (embedding vector_cosine_ops);
