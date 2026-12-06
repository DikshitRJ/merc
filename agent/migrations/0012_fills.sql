-- Fills. amount is token base units, avg_price_e8 is 1e8, pnl is signed base units of the underlying.
create table fills (
    id uuid primary key,
    source text not null check (source in ('band', 'quote', 'exit')),
    action_id uuid references actions (id),
    quote_id uuid references quotes (id),
    token text not null,
    side text not null check (side in ('buy', 'sell')),
    amount numeric(39, 0) not null check (amount >= 0),
    avg_price_e8 numeric(39, 0) not null check (avg_price_e8 >= 0),
    tx_id text not null unique,
    label text,
    pnl numeric(39, 0),
    at timestamptz not null,
    closed_at timestamptz
);
create index fills_at_idx on fills (at desc);
create index fills_token_at_idx on fills (token, at desc);
