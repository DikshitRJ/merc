-- Execute actions. (tick_id, step, call) is the idempotency key: a resumed session never sends twice.
create table actions (
    id uuid primary key,
    tick_id uuid not null references ticks (id) on delete cascade,
    plan_id uuid references plans (id),
    step text not null,
    call text not null check (call in ('set_bands', 'pull_buy_side', 'sign_quote', 'redeem',
        'mint_at_value', 'heartbeat', 'watchdog', 'schedule_guardian')),
    tx_id text,
    status text not null default 'pending' check (status in ('pending', 'sent', 'confirmed', 'failed')),
    created_at timestamptz not null default now(),
    updated_at timestamptz not null default now(),
    unique (tick_id, step, call)
);
create index actions_created_at_idx on actions (created_at desc);
