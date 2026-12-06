## ADDED Requirements

### Requirement: Exit loss theorem
`Merc/ExitLoss.lean` SHALL prove Theorem 2 of docs/PROOFS.md §3 over `Nat` with hypotheses named `hexit` and `hfee`. It MUST NOT use `sorry`, `admit`, `axiom` or `native_decide`.

#### Scenario: Build
- **WHEN** `lake build` runs
- **THEN** it succeeds and `#print axioms` lists only standard axioms

### Requirement: RFQ theorem
`Merc/Rfq.lean` SHALL state Theorem 1 specialised to a quoted price with `price <= bound` and `bound + m <= rmin`.

#### Scenario: Quoted price below bound
- **WHEN** the RFQ template is rendered with price 128000000, bound 129000000, m 1000000 and rmin 130000000
- **THEN** every side condition is proven by `decide`
