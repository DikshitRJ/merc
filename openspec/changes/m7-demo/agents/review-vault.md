# Code Review: contracts/src (vault)

### [major] The agent can clear the daily loss limit by calling settle at will
- Where: contracts/src/MercVault.sol:550-553 (`settle`), contracts/src/libraries/Pooling.sol:468-494
- What is wrong: `settle` accepts the agent at any time. Every settle sets `dayStartNav` to the current NAV, so the daily loss basis moves to the lower NAV. Both `fillQuote` (`DailyLossExceeded`) and the watchdog bit 7 compare NAV with that basis. The agent is the party that the on-chain limits restrain, so it should not hold the key to one of them. The docs (MercVault.md section 2) list "settle: daily" for the vault only.
- Failing case: A deposit of 10,000 HBAR sets the basis to 10,000. NAV falls to 9,700 (loss 300 above the 200 cap), the watchdog reports bit 7 and `fillQuote` reverts. The agent calls `settle()`: the basis becomes 9,700, bit 7 clears, `resume` passes and `fillQuote` works again, at once and without the guardian. Repeating the call every time gives an unlimited loss budget.

### [minor] Bps limits above 10,000 are accepted and can block the withdraw queue
- Where: contracts/src/MercVault.sol:120-137 (`initialize`) and 459-464 (`setLimits`), contracts/src/libraries/Nav.sol:86-98 (`payout`)
- What is wrong: `inventoryNavBps`, `dailyLossBps`, `maxPoolDiscountBps` and `performanceFeeBps` are `uint16` and unchecked. `_poolDiscounted` clamps the discount to 100%, but nothing else does. A `performanceFeeBps` above 10,000 makes `fee` larger than `gross` for a holder with a low entry price, so `gross - fee` in `_payQueue` underflows and `settle` reverts for every holder behind that request.
- Failing case: The guardian sets `performanceFeeBps = 30000` by mistake (or a typo in `LIMIT_PERFORMANCE_FEE_BPS`). A holder with entry price 0.50 and share price 1.50 requests a withdrawal. `fee` is 3.0 per share and `gross` is 1.5, so `settle` panics with an arithmetic underflow until the guardian fixes the limit; the queue is frozen meanwhile.

### [major] WHBAR counts in NAV but the vault cannot turn it into HBAR
- Where: contracts/src/libraries/Pooling.sol:354-377 (`_valuation`) and 574 (`_payQueue`); no WHBAR unwrap exists in contracts/src
- What is wrong: NAV adds the vault's WHBAR balance (and the underlying that comes back from a removed buy band), so the share price includes it. Payouts, wind-down and the HBARX sellers use native HBAR only, and no function unwraps WHBAR. The docs say the vault must hold native HBAR and that WHBAR is "only the pool token of the bands", but they do not say how WHBAR leaves the vault. After a band is pulled or filled the vault holds WHBAR that only a later band can use.
- Failing case: The vault holds 1,000 HBAR and 1,000 WHBAR (a pulled buy band). NAV is 2,000 and the only holder requests all shares. `out` is 2,000 and the balance is 1,000, so `_payQueue` breaks at the first request and `settle` pays nothing, also in wind-down. Only an HBAR transfer into the vault frees the request.

Counts: 0 blocker, 2 major, 1 minor
