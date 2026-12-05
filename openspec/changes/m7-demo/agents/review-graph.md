### [major] RFQ replies are not limited by the session TTL
- Where: agent/crates/merc-graph/src/rfq_engine.rs:243-295 (reply_rfq), :183-188 (start_rfq)
- What is wrong: start_rfq treats an RFQ older than session_ttl_secs as not open, so the same seller can start a new one. reply_rfq never checks the age. The old RFQ stays in status offer and accepts replies for ever.
- Failing case: a seller starts RFQ A, waits past RFQ_SESSION_TTL_SECS, starts RFQ B (the open check passes), then replies to A and B in turn. The seller holds several live negotiations with a stale card, bound and pool average. Only the later rfq_limits check against the live rate protects the vault. The per-seller single open RFQ rule and the daily size cap (counted at intake only) are bypassed.

### [minor] Resumed Execute can send setBands where the first try scheduled it for the guardian
- Where: agent/crates/merc-graph/src/execute.rs:199-224 and :241-245
- What is wrong: needs_guardian is read from state.guard and OR-ed with the live check only when no Execute action exists. The first run can set it to true at Execute (the vault limits changed after Guard) and then fail in schedule_set_bands. The state is not saved on an error. On resume an action row exists, so the live check is skipped and needs_guardian is false again.
- Failing case: Guard sees size below guardianAbove. The guardian limit drops. Execute commits, picks ScheduleGuardian, and the call fails (action marked Failed). resume_tick runs Execute again, picks call SetBands (a different key, so no stored action is found) and sends setBands directly, skipping the guardian path that the first run chose. Also, a limit breach that appears between the failed try and the resume is no longer checked.

### [minor] A failed start_rfq setup leaves an open RFQ that blocks the seller
- Where: agent/crates/merc-graph/src/rfq_engine.rs:197-235
- What is wrong: after insert_rfq succeeds, a failure of append_rfq_message, the context set or storage.save returns an error with no cleanup. The RFQ row stays open and the tick row stays open. If insert_rfq itself fails, the tick row from start_tick stays open.
- Failing case: a transient Postgres error at storage.save. The seller gets an error, but open_rfq_of finds the open row, so every retry returns SellerBusy until RFQ_SESSION_TTL_SECS passes (600 s by default).

Counts: 0 blocker, 1 major, 2 minor

## Orchestrator notes
- All three findings were real and are fixed: reply_rfq now expires a session past its TTL, Execute keeps the guardian path on resume, and start_rfq closes the RFQ when its setup fails.
