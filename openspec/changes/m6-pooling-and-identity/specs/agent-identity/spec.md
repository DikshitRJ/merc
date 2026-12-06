## ADDED Requirements

### Requirement: Paid read API
Read routes other than `/v1/status` and `/openapi.json` SHALL return 402 with x402 details when unpaid.

#### Scenario: Unpaid books
- **WHEN** a client calls `GET /v1/books` without payment
- **THEN** the status is 402

### Requirement: UCP checkout
`deposit_checkout` SHALL return a scheduled transaction id for `deposit()` with the depositor as payer and a 10-minute expiry.

#### Scenario: Checkout
- **WHEN** a depositor asks to deposit 20000 HBAR
- **THEN** the response holds a schedule id and an expiry
