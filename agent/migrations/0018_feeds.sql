-- Feed registry, loaded from config/feeds.json.
create table feeds (
    id text primary key,
    kind text not null,
    enabled boolean not null default true,
    config jsonb not null default '{}'
);
