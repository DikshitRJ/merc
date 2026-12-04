## ADDED Requirements

### Requirement: Scripted deployment
`Deploy.s.sol` SHALL deploy the adapter libraries, the linked implementation and the ERC1967 proxy, then call `initialize(agent, guardian, limits)`.

#### Scenario: Local deploy
- **WHEN** the deploy script runs against a local fork
- **THEN** the proxy reports the agent and guardian roles and the limits

### Requirement: Invariants
The invariant suite SHALL check the invariants in docs/TESTING.md §3 that apply to implemented functions.

#### Scenario: Unauthorised caller
- **WHEN** a random caller calls any role-gated function
- **THEN** bands, limits and roles do not change
