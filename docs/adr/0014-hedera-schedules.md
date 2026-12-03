# 0014. Hedera schedules for safety and approvals

- Date: 2026-12-04
- Status: Accepted

## Context

- Safety must not depend on the agent being alive.

## Decision

- The vault schedules its own calls through the Hedera Schedule Service (HIP-1215 `scheduleCall`, 0x16b): watchdog, dead man's switch, Stader withdrawal completion, daily settle.
- Guardian approvals and deposit checkouts use native ScheduleCreate transactions.

## Consequences

- The exit in Theorem 2 fires without the agent.
- Each scheduled call costs a fee, and a second can be full; the wrapper retries the next second.
