# 0031. Pooling, NAV and settle in a linked library

- Date: 2026-12-05
- Status: Accepted

## Context

- ADR 0018 chose mHBAR shares at NAV with a 20% performance fee. M6 builds it.
- MercVault was 23,562 of 24,576 bytes before M6.
- Holders cannot be listed on chain. The HTS token has no holder index.
- Pool prices of HBARX and xSAUCE can be moved by a trade.

## Decision

- Pooling, books, wind-down and the watchdog checks go in the external library `Pooling`, linked like the adapters. `Nav` holds the pure math.
- NAV counts HBARX and xSAUCE at the issuer rates. SAUCE counts at a 30 minute tick average of a SAUCE/WHBAR pool, which the guardian sets with `setSauceOracle`. A band position counts at the pool's spot split, with the token at its redemption value.
- NAV that cannot be read reverts `deposit`, `nav` and `fillQuote`, and sets watchdog bit 6.
- The guardian holds the mHBAR KYC key. The vault reads KYC with HTS `isKyc` in `deposit`. The first deposit mints 1:1. The deposit cap is on `supply × price`, and a cap of 0 blocks deposits.
- `requestWithdraw` moves shares into the vault. The queue is paid in order at one price per settle, 20 requests at most. A request waits when the vault has too little HBAR.
- Entry price is the weighted average of the prices paid. Fee = fee bps × gain above entry. ([ADR 0033](0033-dead-shares-and-entry-shares.md) limits it to shares bought by deposit and keeps dead shares in the first deposit.)
- `settle` is scheduled daily with HSS and also runs by hand. A wind-down removes bands, redeems inventory, and stops deposits. Holders then queue their own exits.
- The loss basis (`dayStartNav`) starts at the first deposit, grows with deposits, and resets at settle.
- New storage fields are appended: `lockedShares`, `pendingTokens`, `saucePool`, `sauceToken`, `settleDeadline`, `queueHead`.

## Consequences

- MercVault keeps about 1.2 KB of room. Further features go into libraries first.
- HBAR held before the first deposit goes to the first depositors.
- Pending Stader claims count at the current rate, so NAV can read high by about one day of yield.
- After a wind-down the vault cannot pay a holder who never calls `requestWithdraw`.
- Without a SAUCE oracle, a vault that holds SAUCE or xSAUCE has no NAV.
- NAV and the library are not audited.
