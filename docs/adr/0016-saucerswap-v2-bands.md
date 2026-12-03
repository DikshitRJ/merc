# 0016. SaucerSwap V2 bands

- Date: 2026-12-04
- Status: Accepted

## Context

- Merc must be on the pool when a big seller arrives, without watching every block.

## Decision

- Merc places single-sided concentrated-liquidity ranges on SaucerSwap V2: a buy band below r_min − m, a sell band above the mint rate.
- The vault holds the position NFTs. `recenter` moves bands daily or when the rate moves.

## Consequences

- Fills happen even between ticks.
- Range math must match Uniswap v3 tick math exactly.
