## ADDED Requirements

### Requirement: Band placement rules
`setBands` SHALL accept a call only from `AGENT_ROLE` (or a guardian-signed schedule above `guardianAbove`). It MUST revert with `BandWrongSide` when `buy.upper + minMargin > rate`, when `sell.lower <= rate` or when `lower >= upper`. It MUST revert with `BuySidePaused` for a non-zero buy amount while buying is paused.

#### Scenario: Buy band too close to the rate
- **WHEN** the agent sets a buy band with upper 129500000, minMargin 1000000 and rate 130000000
- **THEN** the call reverts with `BandWrongSide`

#### Scenario: Valid bands
- **WHEN** the agent sets bands on the correct sides inside the limits
- **THEN** the vault places the positions and emits `BandsSet` with the proof hash

### Requirement: Buy-side pull
`pullBuySide` SHALL remove the buy band, set `buyPaused` and keep the sell band. `address(0)` MUST pull every token. It MUST NOT revert on an empty band.

#### Scenario: Pull all
- **WHEN** the vault calls `pullBuySide(address(0))` through a schedule
- **THEN** every buy band is removed and `BuySidePulled` is emitted per token

### Requirement: Watchdog
`watchdog` SHALL check the eight invariants in docs/contracts/MercVault.md §6. On any failure it MUST pull buy sides and emit `WatchdogTripped(reasons)`. It MUST always schedule its next run through `HederaSchedule`.

#### Scenario: Rate fell
- **WHEN** Stader R is below the last recorded R
- **THEN** the returned reasons include `0x01` and buying is paused

### Requirement: Dead man's switch
`heartbeat` SHALL delete the previous switch schedule and schedule `pullBuySide(address(0))` at `now + deadManDelay`.

#### Scenario: Agent stops
- **WHEN** no heartbeat arrives before the deadline
- **THEN** the scheduled call pulls every buy band

### Requirement: System call checks
Every HTS (0x167) and schedule service (0x16b) call SHALL go through `HederaTokens` or `HederaSchedule` and MUST revert with `SystemCallReverted` on a response code other than SUCCESS (22).

#### Scenario: Schedule fails
- **WHEN** the mock schedule service returns a failure code
- **THEN** the call reverts with `SystemCallReverted(0x16b, code)`
