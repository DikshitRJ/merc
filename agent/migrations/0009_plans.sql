-- Plans tried for a card. body is the docs/TOOLS.md §9 JSON. One row per Prove attempt.
create table plans (
    id uuid primary key,
    card_id uuid not null references cards (id) on delete cascade,
    tick_id uuid not null references ticks (id) on delete cascade,
    body jsonb not null,
    proof_status text not null default 'pending' check (proof_status in
        ('pending', 'pass', 'fail', 'rejected', 'timeout')),
    proof_hash bytea check (proof_hash is null or octet_length(proof_hash) = 32),
    attempt integer not null check (attempt >= 1),
    created_at timestamptz not null default now(),
    unique (card_id, attempt)
);
