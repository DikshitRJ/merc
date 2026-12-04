-- What Observe saw for one token. Prices are 1e8 integers in numeric, never float.
create table observations (
    id uuid primary key,
    tick_id uuid not null references ticks (id) on delete cascade,
    at timestamptz not null,
    token text not null,
    rate_e8 numeric(39, 0) not null check (rate_e8 >= 0),
    pool_price_e8 numeric(39, 0) not null check (pool_price_e8 >= 0),
    gap_bps integer not null,
    snapshot jsonb not null
);
create index observations_token_at_idx on observations (token, at desc);
create index observations_tick_idx on observations (tick_id);
