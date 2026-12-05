# 0041. The mint fee is paid in HBAR through multicall

Date: 2026-12-06

Status: Accepted

## Context

A real SaucerSwap V2 `mint` reverts with `MF` when it gets no HBAR fee. MercVault sent none, so every real band placement reverted (issue 77, found by the fork test of issue 75). The factory's `mintFee()` is in US tinycents. Today it is 500,000,000, about 1.08 HBAR. The same fee applies to `increaseLiquidity`.

Findings on mainnet:
- The exchange rate system contract at 0x168 converts tinycents to tinybars (`tinycentsToTinybars`, selector 0x2e3cff6a).
- The manager wants one tinybar more than the rounded down conversion. The floor reverts with `MF`.
- Real mints use `multicall([mint, refundETH, ...])` with the HBAR as value. The manager gives the excess back.
- The relay simulation of a full mint always ends with `INVALID_NFT_ID` at the move of the new LP NFT, for real mainnet mints too. A contract caller sees an empty revert. That was the "no reason" revert of PR 76. The fee, its units, the multicall, the allowance and the association were all correct.

## Decision

- `SaucerMintFee` (internal library) reads the factory fee through `factory()` of the manager, converts it at 0x168 and adds a margin of 2% (`MARGIN_BPS`).
- `SaucerV2Adapter.placeBand` checks that the vault holds that much native HBAR (`SaucerV2AdapterNoHbarForFee`) and sends `multicall([mint, refundETH])` with the fee as value. A failed read reverts with `SaucerMintFeeUnavailable`.
- The margin is a constant, not a setting. The vault gets the excess back, so the net cost is the exact fee.
- NAV and the daily loss need no new math. NAV counts native HBAR, so a placement lowers NAV by one fee. This is a real cost and counts toward the daily loss. The agent has no profit gate for bands, so it needs no change.
- The mock position manager wants the fee (`MF`) and has `multicall` and `refundETH`. `MockExchangeRate` stands in at 0x168.
- The fork test proves the fee and the steps before the NFT move. It does not prove a returned liquidity, because the simulator cannot.

## Consequences

- A vault with no spare HBAR cannot place bands. It needs about 1.1 HBAR per band for the call and gets the excess back.
- Each `setBands` with two bands and each `recenter` costs two fees. About 2.2 HBAR now. The agent should not re-quote more often than the edge pays for.
- `increaseLiquidity` is not used by the vault. If it is added, it must pay the same fee.
- The vault stays at 23,849 bytes: the logic lives in the external adapter library.
- A full mint is proven only on testnet or mainnet.
