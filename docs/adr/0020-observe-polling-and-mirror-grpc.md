# 0020. Observe by polling and mirror gRPC

- Date: 2026-12-04
- Status: Accepted

## Context

- Stader, SaucerSwap and HashScan offer no WebSocket streams.

## Decision

- Observe polls `eth_call` and mirror node REST every tick (45 s).
- HCS messages arrive through the mirror node gRPC subscription.
- Bands on-chain catch fills between ticks.

## Consequences

- Simple and reliable.
- Reaction time is one tick; the bands and the watchdog cover the gap.
