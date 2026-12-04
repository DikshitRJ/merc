-- Assumption cards. hcs_seq is the sequence number on the decisions topic once posted.
create table cards (
    id uuid primary key,
    tick_id uuid not null references ticks (id) on delete cascade,
    judgment_id uuid references judgments (id),
    rfq_id uuid references rfqs (id),
    token text not null,
    r_min_e8 numeric(39, 0) not null check (r_min_e8 >= 0),
    horizon_h integer not null check (horizon_h > 0),
    watch jsonb not null default '[]',
    label text not null,
    p_used_ppm integer not null check (p_used_ppm between 0 and 1000000),
    prompt_hashes jsonb not null default '{}',
    hcs_seq bigint,
    created_at timestamptz not null default now()
);
create index cards_created_at_idx on cards (created_at desc);
