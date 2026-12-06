## ADDED Requirements

### Requirement: Scaled integer units
The `merc-math` crate SHALL represent prices as `Price(u128)` scaled by 1e8, amounts as `Amount(u128)` in token base units, probabilities as `Prob(u32)` in parts per million and ratios as `Bps(u16)`. It MUST NOT use floating point in any money path.

#### Scenario: Price literal
- **WHEN** a caller builds the price 1.2775
- **THEN** the stored value is 127750000

#### Scenario: Overflow
- **WHEN** a product does not fit in `u128`
- **THEN** the function returns `MathError::Overflow` and does not panic or wrap

### Requirement: Rounding against Merc
Every division and square root SHALL name its rounding direction. Buy-side prices and costs MUST round up. Sell-side prices, revenue, profit, EV, `p_used` and Kelly size MUST round down. The loss bound and `p*` MUST round up.

#### Scenario: Buy average rounds up
- **WHEN** `avg_fill` runs on the buy band 127000000 to 128500000
- **THEN** it returns 127747799

#### Scenario: Sell average rounds down
- **WHEN** `avg_fill` runs on the sell band 130500000 to 132000000
- **THEN** it returns 131247857

### Requirement: Golden values
The crate SHALL reproduce every golden value in docs/TOOLS.md §4 in `tests/golden.rs`.

#### Scenario: Minimum confidence
- **WHEN** `min_confidence` runs with profit 1.76% and loss 5%
- **THEN** it returns 739700 ppm

#### Scenario: Kelly cap binds
- **WHEN** `kelly_size` runs with p 0.956, profit 1.76%, loss 5%, cap 30% and NAV 121200 HBAR
- **THEN** it returns 36360 HBAR

### Requirement: Property tests
The crate SHALL have proptest properties for rounding direction, `isqrt` bounds, non-positive buy profit when `b + m > r_min`, and no panic on any `u128` input.

#### Scenario: isqrt bound
- **WHEN** `isqrt` runs on any `u128` n
- **THEN** the root r satisfies r squared at most n and (r + 1) squared above n
