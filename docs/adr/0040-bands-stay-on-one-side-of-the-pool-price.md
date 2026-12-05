# 0040. Bands stay on one side of the pool price

Date: 2026-12-05

Status: Accepted

## Context

A SaucerSwap V2 position that holds one token has liquidity only when its whole range is on one side of the pool tick. A buy band holds WHBAR (token1 in the HBARX pool) and needs `tickUpper <= tick`. A sell band holds HBARX (token0) and needs `tick < tickLower`. The flagship example had a buy band 1.270 to 1.285 while the pool stood at 1.281. The real position manager reverts that mint with no clear reason. The mock position manager accepted it, so no test showed the fault (issue 75).

## Decision

- The agent cuts a buy band at the pool price and starts a sell band one price unit above it. The pure tool `cap_band` does this. Plan runs it in code, not through a model scope, so the new edges cite its receipt and Guard can re-run it.
- Plan drops a band with no room left and writes the reason in `plan.notes`. A plan with no band is a no-trade.
- Execute reads the pool price again. If it moved onto a band, Execute rejects the tick. It does not cut the band again, because the proof hash and the HCS record belong to the edges Plan chose.
- The cap works on prices (1e8), not on ticks. The adapter rounds the edges inward to the tick spacing, so a capped edge can only move away from the price.
- `SaucerV2Adapter.placeBand` reads `slot0` and reverts with `SaucerV2AdapterBandCrossesPrice` when the band holds the tick. The vault stays under 24,576 bytes.
- The mock pool returns the real tick. The mock position manager refuses a one-sided mint that holds the tick.

## Consequences

- A tick that cannot place a band ends as a no-trade or a rejected tick. No HCS post and no transaction follow.
- A pool that moves between Execute and the vault call is still refused by the contract.
- A pool quoted in the other token and a price on a tick boundary can still reach the contract check. The revert is the safety net.
- `recenter` can revert when the pool moved. The agent must read the price again and retry.
- The real `mint` asks for an HBAR fee between 1 and 2 HBAR, and the vault sends none. This is a separate defect and stays open.
- The mainnet fork test proves the missing fee and the adapter's agreement with the live tick. It cannot yet prove a mint with liquidity, because the simulated mint with the fee paid reverts with no reason.
