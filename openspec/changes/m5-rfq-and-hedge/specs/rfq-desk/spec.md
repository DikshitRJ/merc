## ADDED Requirements

### Requirement: Quotes within the proven bound
Every signed quote SHALL have a price at or below the bound, and the bound at or below `r_min - m`, with a passing Lean check at the quoted price.

#### Scenario: Agreed price
- **WHEN** the negotiation agrees on 1.280 with bound 1.290
- **THEN** the signed quote has price 128000000 and a proof hash from lean-checker

### Requirement: Shared inventory lock
RFQ sessions and ticks SHALL take the same Postgres advisory lock in Guard and Execute.

#### Scenario: Concurrent sessions
- **WHEN** a tick and an RFQ reach Execute at the same time
- **THEN** they execute one after the other

### Requirement: MCP desk
The MCP server SHALL expose `request_quote`, `reply_quote`, `get_quote` and `get_status` as in docs/INTERFACES.md §1, and treat seller text as data.

#### Scenario: Request a quote
- **WHEN** an MCP client calls `request_quote` for 25000 HBARX
- **THEN** it gets an `rfq_id` and a first reply
