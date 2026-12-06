# 0033. Dead shares and entry shares in the mHBAR pool

- Date: 2026-12-05
- Status: Accepted

## Context

- The review of PR 31 found that a first deposit of 1 tinybar plus a donation inflates the share price. A later depositor then gets one share for twice the value.
- After every holder left, retained fees stayed in the vault. The next depositor met supply 0 and took all of them.
- HTS transfers move mHBAR with no callback. A holder with a high entry price from a small deposit could receive shares and pay no fee on them.
- A payout that a holder refuses and that cannot return the shares dropped the request and locked the shares.

## Decision

- The first deposit must be at least 1 HBAR. The vault keeps `DEAD_SHARES` (1,000,000 units) of it for good, so the supply never returns to zero. This supersedes "the first deposit mints 1:1 to the depositor" in [ADR 0031](0031-pooling-nav-and-settle.md).
- A new storage field `entryShares` counts the shares a holder bought by deposit. The entry price applies to those shares only. Other shares in a request pay the fee from 1.00.
- A deposit first cuts `entryShares` to the holder's balance plus locked shares. An HTS transfer out does not call the vault, so without the cut a holder keeps the entry price of shares they no longer have.
- A failed payout and a failed share return put the request at the end of the queue. The shares stay locked and a later settle tries again.

## Consequences

- The first depositor loses 0.01 mHBAR to the vault. HBAR with no holder backs the dead shares and stays in the vault.
- A holder who received shares by transfer pays the fee from 1.00, also when their own entry price is higher. This can overcharge, never undercharge.
- A stuck request costs one queue slot at each settle. While one stays, a wind-down settle keeps its daily schedule.
- A holder who gives shares away and later receives other shares by transfer keeps the basis for the same amount. HTS has no transfer callback, so the vault cannot tell the shares apart. This needs two colluding accounts and is accepted.
- The layout grows by one field at the end: `entryShares`.
