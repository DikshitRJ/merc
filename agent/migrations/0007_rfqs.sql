-- RFQ sessions. amount is token base units.
create table rfqs (
    id uuid primary key,
    tick_id uuid references ticks (id) on delete set null,
    counterparty text not null,
    token text not null,
    amount numeric(39, 0) not null check (amount >= 0),
    transcript jsonb not null default '[]',
    status text not null default 'open' check (status in
        ('open', 'offer', 'quote', 'declined', 'expired', 'filled')),
    created_at timestamptz not null default now()
);
create index rfqs_created_at_idx on rfqs (created_at desc);
