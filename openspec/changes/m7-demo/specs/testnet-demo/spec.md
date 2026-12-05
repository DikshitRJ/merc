## ADDED Requirements

### Requirement: Testnet story
The testnet run SHALL show a card on HCS before the fill it covers, a hedge redemption and a daily settle, each with a transaction id.

#### Scenario: Seller hits the band
- **WHEN** `sim_seller` sells into the live buy band
- **THEN** the HCS card sequence number is earlier than the fill's consensus time

### Requirement: Testnet stand-ins
The repo SHALL hold stand-ins that let the whole system run on Hedera testnet, where Stader has no deployment and the HBARX/WHBAR V2 pool is empty. The stand-ins SHALL never run on another chain.

#### Scenario: Stader stand-in mints and redeems on HTS
- **WHEN** an account stakes through `TestnetStader`, unstakes and withdraws after the delay
- **THEN** it gets HBARX (an HTS token) at R, the tokens are burned on unstake, and the HBAR paid is at the lower of R at unstake and R now

#### Scenario: Vault redeems through the stand-in
- **WHEN** MercVault stakes and redeems HBARX with `TestnetStader` as its staking target
- **THEN** the withdrawal id minus one is the request index at the stand-in, and `completeWithdrawal` collects the HBAR

#### Scenario: Setup refuses other chains
- **WHEN** `TestnetSetup` or `TestnetSell` runs on a chain id other than 296
- **THEN** the script reverts before it builds any transaction

#### Scenario: Operator commands are dry runs
- **WHEN** `ops.sh testnet-setup`, `sim-sell` or `topics` runs without `--execute`
- **THEN** nothing is sent, and with `--execute` it needs a keystore and chain id 296

#### Scenario: Topics print env lines
- **WHEN** `merc topics create --confirm` creates the five HCS topics
- **THEN** it prints one `HCS_TOPIC_*` line for each topic
