# 0030. RFQ settlement and hedging in native HBAR

- Date: 2026-12-05
- Status: Accepted

## Context

- Sellers fill agent-signed quotes. The vault must pay them, and it must hedge by staking and unstaking HBARX at Stader and by entering and leaving the Infinity Pool.
- Stader takes and pays native HBAR, not WHBAR. Stader keeps a list of unstake requests for each caller.
- NAV is not built yet (M6), so inventory and daily loss checks cannot run.

## Decision

- `fillQuote` follows the EIP-712 type in ABI.md §3. The domain separator uses the live chain id and the proxy address. It pays native HBAR for HBARX and SAUCE for xSAUCE.
- The vault has a `receive()` function and must hold native HBAR. WHBAR stays the token of the pool bands.
- `redeem` for HBARX unstakes at Stader and schedules `completeWithdrawal(id)` one hour after `readyAt`. If the schedule fails, `redeem` reverts, so no unstake exists without a collection.
- Withdrawal `id` maps to Stader request `id - 1`, because the vault is the only account that unstakes. A counter `withdrawalCount` is appended to the storage layout.
- Quote, mint and redeem sizes are checked against `guardianAbove`. The inventory and daily loss checks wait for M6.
- Adapters approve the exact amount before a call and clear it after.

## Consequences

- The guardian must fund the vault with HBAR before the desk quotes HBARX.
- The index mapping breaks if another account unstakes for the vault or if two non-instant tokens use different Stader contracts. Add an index field then.
- Stader behaviour from a contract is checked on testnet later. The fork tests only prove that the selectors exist.
- Quote sizes count underlying base units, which is exact only for HBAR-based tokens until M6.
