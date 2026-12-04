## ADDED Requirements

### Requirement: Second look
When the raw probability is within `SECOND_LOOK_BAND` of 0.5, Judge SHALL run one second look and then go to Gate. It MUST NOT run a second look twice in one session.

#### Scenario: p equals 0.55
- **WHEN** Jev returns 0.55 twice
- **THEN** exactly one second look runs and the Gate pulls the buy side

### Requirement: Exploit label
A top label of `exploit_pattern` SHALL pull the buy side at once without a plan.

#### Scenario: Exploit
- **WHEN** Jev labels the seller `exploit_pattern`
- **THEN** the session calls `pull_buy_side` and makes no plan

### Requirement: Proof retries
A plan that fails Lean SHALL go back to Plan with the error, at most `PROVE_MAX_ATTEMPTS` times. After the last failure the session MUST NOT execute and MUST post the failure to the ops topic.

#### Scenario: Three failures
- **WHEN** lean-checker fails three times
- **THEN** no transaction is sent

### Requirement: Budget
Every paid call SHALL be recorded in `payments`. In Survival mode the graph MUST NOT call any model.

#### Scenario: Survival
- **WHEN** the budget left is below `MODE_SURVIVAL_BELOW_USD`
- **THEN** a tick makes no model call and the heartbeat still runs

### Requirement: Prompt reload
A prompt file that fails to load SHALL leave the previous prompts in use and log an error.

#### Scenario: Bad placeholder
- **WHEN** a step file has an unknown placeholder and SIGHUP arrives
- **THEN** the old prompt stays active
