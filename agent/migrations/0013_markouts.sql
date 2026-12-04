-- Markouts of a fill at fixed horizons (5 min, 1 h, 24 h), in signed bps.
create table markouts (
    fill_id uuid not null references fills (id) on delete cascade,
    horizon_s integer not null check (horizon_s > 0),
    markout_bps integer not null,
    primary key (fill_id, horizon_s)
);
