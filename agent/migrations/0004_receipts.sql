-- Every tool call with its SHA-256 hash (docs/TOOLS.md §2). short_id is t1, t2, ... per session.
create table receipts (
    id uuid primary key,
    tick_id uuid not null references ticks (id) on delete cascade,
    short_id text not null check (short_id ~ '^t[1-9][0-9]{0,8}$'),
    tool text not null,
    input jsonb not null,
    output jsonb not null,
    snapshot uuid references observations (id),
    hash bytea not null check (octet_length(hash) = 32),
    at timestamptz not null,
    unique (tick_id, short_id)
);
