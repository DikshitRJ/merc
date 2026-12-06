-- Lookups of the quotes of an RFQ and the time-ordered quote history.
create index quotes_rfq_idx on quotes (rfq_id, created_at desc);
create index quotes_created_idx on quotes (created_at desc);
