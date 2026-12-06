-- Fills a post-mortem cites (many to many).
create table post_mortem_fills (
    post_mortem_id uuid not null references post_mortems (id) on delete cascade,
    fill_id uuid not null references fills (id),
    primary key (post_mortem_id, fill_id)
);
