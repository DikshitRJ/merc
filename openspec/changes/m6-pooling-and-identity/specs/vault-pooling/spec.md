## ADDED Requirements

### Requirement: Share minting
`deposit` SHALL mint `d * N / NAV` shares rounded down, or 1:1 for the first deposit. It MUST revert with `DepositNotAllowed` for a depositor without KYC or above the cap.

#### Scenario: First deposit
- **WHEN** the first depositor sends 20000 HBAR
- **THEN** they receive 20000 mHBAR

### Requirement: Withdrawal at settle
`requestWithdraw` SHALL lock shares. `settle` MUST pay `shares * sharePrice` minus `performanceFeeBps` of the profit above the holder's entry price, and burn the shares.

#### Scenario: Profit fee
- **WHEN** the share price rose from 1.00 to 1.10 and the fee is 20%
- **THEN** the holder pays 20% of the 0.10 gain per share
