## ADDED Requirements

### Requirement: Receipts for every number
Every tool call SHALL store a receipt with a SHA-256 hash of its canonical tool, input, output and snapshot. Guard MUST re-run compute and simulate receipts and reject a plan that has a number without a matching receipt.

#### Scenario: Unreceipted number
- **WHEN** a plan contains a number whose receipt id does not exist
- **THEN** Guard rejects the plan and nothing executes

### Requirement: Commit before execute
The Execute step SHALL NOT send a transaction before the card, plan and proof hash reach consensus on the HCS decisions topic.

#### Scenario: Big seller tick
- **WHEN** a tick with a big seller runs with fake models to the end
- **THEN** the HCS post happens before `setBands` and both are recorded

### Requirement: Locked tools
Locked tools SHALL be reachable only through the `LockedTools` handle that only Execute constructs. The scope loader MUST reject a scopes file that names a locked tool.

#### Scenario: Locked tool in scopes
- **WHEN** `scopes.json` lists `set_bands`
- **THEN** loading fails with an error

### Requirement: Quiet tick
A tick whose triage probability is below `TRIAGE_THRESHOLD` SHALL make no LLM call and change no band.

#### Scenario: Quiet market
- **WHEN** the fake decision model returns p 0.05
- **THEN** the session goes to Learn and records no action
