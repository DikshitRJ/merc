# 0034. Money in JSON: an integer, or a decimal string above 64 bits

- Date: 2026-12-05
- Status: Accepted

## Context

- `Price` and `Amount` are `u128`. `Pnl` is `i128` (ADR 0007).
- `serde_json::Value` holds integers only from `i64::MIN` to `u64::MAX`. A larger value fails with `number out of range`, or turns into a float when read.
- Observations, plans and cards are stored as `jsonb` through `Value`. P&L rows go to the read API through `Value`.
- ADR 0025 puts money in decimal strings for tool receipts and inputs. Models and tools also send `HistoryQuery` filters and plan citations that use the same strings.
- The phase 2 review (issues #50, #51) found that these types could not read the string form and could not write values above `u64::MAX`.

## Decision

- `Price`, `Amount` and `Pnl` write a JSON integer when the value fits in 64 bits. Above that, they write a decimal string.
- They read a JSON integer or a decimal string. They reject floats, signs on unsigned values, spaces and empty strings.
- JSON schemas of money fields use `Money` and `SignedMoney`: an integer or a digit string.
- A bare JSON number above `u64::MAX` is not valid input, as ADR 0025 says. Writers never produce one.

## Consequences

- Stored JSON and wire shapes stay the same for every value below `u64::MAX`. No migration and no snapshot change in other crates.
- `to_value` and `from_value` round-trip every `u128` and `i128`.
- A reader that parses money must accept both forms. A JavaScript client that needs exact values above 2^53 must use `BigInt` on the string form.
- The shape of one field depends on its value. The schema says so, and tests cover both sides of the boundary.
