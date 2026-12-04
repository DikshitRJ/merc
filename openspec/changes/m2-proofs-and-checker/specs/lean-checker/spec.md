## ADDED Requirements

### Requirement: Check endpoint
lean-checker SHALL serve `POST /check` for kinds `buy_band`, `sell_band`, `rfq`, `exit` and `proof`, and return the response in docs/PROOFS.md §6.

#### Scenario: Good buy band
- **WHEN** a buy band with b 128500000, m 1000000 and rmin 130000000 is checked
- **THEN** the status is `pass` with a proof hash

#### Scenario: Band too high
- **WHEN** a buy band with b 129500000, m 1000000 and rmin 130000000 is checked
- **THEN** the status is `fail` and `failed.theorem` is `hgap` with the values

### Requirement: Untrusted proof bodies
The checker SHALL reject a proof body that contains any forbidden token from docs/PROOFS.md §5 before Lean runs. It MUST stop Lean after `LEAN_TIMEOUT_SECS` and reject a result whose axioms are not standard.

#### Scenario: sorry in body
- **WHEN** a body contains `sorry`
- **THEN** the status is `rejected` and Lean does not run

#### Scenario: Loop
- **WHEN** a body does not finish in time
- **THEN** the status is `timeout`

### Requirement: Health
`GET /health` SHALL return the Lean version and the hash of the compiled Merc library.

#### Scenario: Health check
- **WHEN** a client calls `GET /health`
- **THEN** the response contains `v4.36.0`
