## ADDED Requirements

### Requirement: Testnet story
The testnet run SHALL show a card on HCS before the fill it covers, a hedge redemption and a daily settle, each with a transaction id.

#### Scenario: Seller hits the band
- **WHEN** `sim_seller` sells into the live buy band
- **THEN** the HCS card sequence number is earlier than the fill's consensus time
