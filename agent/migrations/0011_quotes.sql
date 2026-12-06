-- Signed RFQ quotes. The vault fills each nonce once; price never exceeds the bound.
create table quotes (
    id uuid primary key,
    rfq_id uuid not null references rfqs (id) on delete cascade,
    price_e8 numeric(39, 0) not null check (price_e8 >= 0),
    bound_e8 numeric(39, 0) not null check (bound_e8 >= 0),
    nonce bigint not null unique check (nonce >= 0),
    expiry timestamptz not null,
    signature bytea not null,
    proof_hash bytea not null check (octet_length(proof_hash) = 32),
    created_at timestamptz not null default now(),
    check (price_e8 <= bound_e8)
);
