-- Paid model and data calls. usd_micros is 1e-6 USD, an integer.
create table payments (
    id uuid primary key,
    tick_id uuid references ticks (id) on delete set null,
    kind text not null check (kind in ('llm', 'decision', 'embedding', 'data', 'topup')),
    model text not null,
    usd_micros bigint not null check (usd_micros >= 0),
    base_tx text,
    at timestamptz not null default now()
);
create index payments_at_idx on payments (at desc);
