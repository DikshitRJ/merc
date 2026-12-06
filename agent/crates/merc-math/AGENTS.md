# merc-math

Pure fixed-point math for Merc. Every number a plan uses comes from a function here.

## Public interface
- Units: `Price` (1e8), `Amount` (base units), `Pnl` (signed base units), `Prob` (ppm), `Bps`, `Side`, `Token`, `MathError`.
- Rounding: `div_down`, `div_up`, `mul_div_down`, `mul_div_up`, `isqrt`, `isqrt_up`.
- Range: `avg_fill`, `range_amounts`, `fill_profit`, `cap_band` (cuts a band to its side of the pool price; `Edges` is its result).
- Decision: `expected_value`, `min_confidence`, `kelly_size`, `calibrate`, `brier`, `kappa`.
- Forecast: `ratio_forecast`, `rfq_bound`.
- Simulate: `simulate_swap` (x·y = k), `slippage_bps`, `exit_loss_bound`, `exit_within_cap`, `loss_bps`.

## Structure
| File | Holds |
|---|---|
| `src/units.rs` | newtypes, scales, token decimals |
| `src/rounding.rs` | checked arithmetic with a named rounding direction |
| `src/range.rs` | concentrated-liquidity range math |
| `src/decision.rs` | EV, p*, half-Kelly, Brier score and κ |
| `src/forecast.rs` | xSAUCE ratio forecast, RFQ bound |
| `src/simulate.rs` | constant-product swap, exit loss bound |
| `src/proptests.rs` | property tests (TESTING.md §2) |
| `tests/golden.rs` | every golden value in TOOLS.md §1, §4 and §5 |

## Rules
- No I/O, no async, no floats, no other merc crate. Dependencies: `thiserror` and `serde` only.
- `Price`, `Amount` and `Pnl` serialize as a JSON integer up to 64 bits and as a decimal string above, and read both (ADR 0034). Never add a bare `u128` to a JSON type.
- `simulate_swap` rejects a pool with one empty side. `fill_profit` never understates a loss, even on less than 1 base unit.
- Checked arithmetic only. Overflow returns `MathError::Overflow`. No `unwrap` or `panic!` outside tests.
- Every division and square root names its direction. Rounding goes against Merc (TOOLS.md §1).
- A new formula needs a golden test, a property test and a TOOLS.md row in the same change.

## Test
```bash
cd agent
cargo test -p merc-math          # unit, property and golden tests
cargo clippy -p merc-math --all-targets -- -D warnings
```

## Links
[docs/TOOLS.md](../../../docs/TOOLS.md), [docs/TESTING.md](../../../docs/TESTING.md#2-rust), [docs/PROOFS.md](../../../docs/PROOFS.md), [ADR 0007](../../../docs/adr/0007-tools-and-scaled-integer-math.md).
