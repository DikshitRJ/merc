-- Local mirror of messages that reached consensus on Merc's HCS topics.
create table hcs_messages (
    topic text not null,
    seq bigint not null check (seq >= 1),
    stream text not null check (stream in ('decisions', 'judgments', 'ledger', 'playbook', 'ops')),
    consensus_at timestamptz not null,
    body jsonb not null,
    primary key (topic, seq)
);
create index hcs_messages_stream_idx on hcs_messages (stream, consensus_at desc);
