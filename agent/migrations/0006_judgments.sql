-- Judge answers. Probabilities in ppm. held and resolved_at fill in when the horizon ends (Brier).
create table judgments (
    id uuid primary key,
    tick_id uuid not null references ticks (id) on delete cascade,
    label text not null check (label in ('forced_liquidation', 'holder_leaving', 'arbitrage_bot',
        'market_panic', 'unknown_fresh_wallet', 'exploit_pattern')),
    label_probs jsonb not null,
    p_raw_ppm integer not null check (p_raw_ppm between 0 and 1000000),
    p_used_ppm integer not null check (p_used_ppm between 0 and 1000000),
    second_look boolean not null default false,
    at timestamptz not null default now(),
    held boolean,
    resolved_at timestamptz
);
create index judgments_resolved_idx on judgments (resolved_at desc) where resolved_at is not null;
create index judgments_at_idx on judgments (at desc);
