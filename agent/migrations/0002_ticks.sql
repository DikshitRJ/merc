-- One row per session (a market tick or an RFQ). graph-flow keeps its own session table.
create table ticks (
    id uuid primary key,
    kind text not null check (kind in ('tick', 'rfq')),
    started_at timestamptz not null default now(),
    ended_at timestamptz,
    outcome text not null default 'open' check (outcome in
        ('open', 'quiet', 'no_trade', 'pulled', 'executed', 'rejected', 'awaiting_guardian', 'failed'))
);
create index ticks_started_at_idx on ticks (started_at desc);
