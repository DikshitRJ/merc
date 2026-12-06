## ADDED Requirements

### Requirement: Quote settlement
`fillQuote` SHALL pay `amount * price / 1e8` rounded down only when the caller is the seller, the signer has `AGENT_ROLE`, the quote is not expired, the nonce is unused, `price <= bound` and `bound + minMargin <= rate`.

#### Scenario: Replay
- **WHEN** a seller fills the same quote twice
- **THEN** the second call reverts with `QuoteNonceUsed`

#### Scenario: Expired quote
- **WHEN** a seller fills after expiry
- **THEN** the call reverts with `QuoteExpired`

### Requirement: Hedge by redemption
`redeem` for HBARX SHALL call Stader `unStake` and schedule `completeWithdrawal` after `readyAt`. For xSAUCE it MUST pay at once through Infinity Pool `leave`.

#### Scenario: Early completion
- **WHEN** anyone calls `completeWithdrawal` before `readyAt`
- **THEN** the call reverts with `WithdrawalNotReady`
