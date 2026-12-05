### [major] HistoryQuery rejects decimal-string amounts and fails above u64::MAX
- Where: agent/crates/merc-domain/src/history.rs:88-95
- What is wrong: `HistoryQuery::min_amount` and `HistoryQuery::max_amount` are `Option<Amount>` with `#[schemars(with = "Option<u128>")]` and no string-aware serde helper. `Amount(u128)` (`agent/crates/merc-math/src/units.rs:78-79`) uses `#[serde(transparent)]`, so it rejects decimal strings and its JSON schema only permits `"integer"`. Because `query_history` parses tool arguments via `serde_json::from_value` (`agent/crates/merc-tools/src/read.rs:264`) and `serde_json::Value` parses integers above `u64::MAX` as `f64`, `HistoryQuery` cannot accept any amount above `u64::MAX` (neither as a string nor as a JSON number) and rejects the decimal-string money format required by `docs/TOOLS.md` §2 and ADR 0025.
- Failing case: `serde_json::from_value::<HistoryQuery>(serde_json::json!({"kind": "fill", "min_amount": "1000000000000"}))` fails with `invalid type: string "1000000000000", expected u128`, and parsing `{"kind":"fill","min_amount":20000000000000000000}` via `serde_json::Value` fails with `invalid type: floating point 2e19, expected u128`.

### [major] Plan and Cited<T> reject decimal-string tool outputs and fail Value serialization above u64::MAX
- Where: agent/crates/merc-domain/src/plan.rs:16-42
- What is wrong: `Cited<T>` (`Cited<Price>` and `Cited<Amount>` at `plan.rs:51-57, 92-95`) derives standard `Serialize`/`Deserialize` over `Price(u128)` / `Amount(u128)` (`#[serde(transparent)]`) and generates a schema with `"value": { "type": "integer", "minimum": 0 }` (`plan.rs:34-35`). However, every compute/simulate tool in `merc-tools` returns `u128` prices and amounts as decimal strings per `docs/TOOLS.md` §2 and ADR 0025, and `CloudflareLlm::plan` (`agent/crates/merc-models/src/compat.rs:337-352`) passes `schema_for!(Plan)` to the LLM and deserializes `Plan` from the output. Any plan that echoes a tool's decimal-string output is rejected on deserialization, and any plan with a bare integer above `u64::MAX` fails `serde_json::to_value(&new.plan)` in `Store::insert_plan` (`agent/crates/merc-store/src/plans.rs:180`) with `number out of range`.
- Failing case: Deserializing `Plan` with `"lower": {"value": "127747799", "receipt": "t8"}` fails `serde_json::from_str::<Plan>` (`invalid type: string "127747799", expected u128`), and serializing a `Plan` with `amount: Amount::new(20_000_000_000_000_000_000)` (`> u64::MAX`) via `serde_json::to_value(&plan)` fails with `number out of range`.

### [major] Observation, Card, and Fill serialize u128/i128 money as JSON numbers, failing Value serialization outside 64-bit range
- Where: agent/crates/merc-domain/src/observation.rs:31-63
- What is wrong: `Observation::rate`, `PoolState` (`price`, `reserve_token`, `reserve_underlying` at `observation.rs:52-63`), `SwapEvent` (`amount`, `price` at `observation.rs:88-93`), `Card::r_min` (`agent/crates/merc-domain/src/card.rs:106-108`), and `Fill` (`amount`, `avg_price`, `pnl` at `agent/crates/merc-domain/src/records.rs:178-190`) serialize `Price(u128)`, `Amount(u128)`, and `Option<Pnl(i128)>` as raw JSON numbers instead of decimal strings (unlike `SignedQuote`/`RfqReply` via `serde_util`). Because `Store::insert_observation` (`agent/crates/merc-store/src/observations.rs:23`) and `Env::plan` (`agent/crates/merc-graph/src/plan.rs:80, 84`) call `serde_json::to_value` on `Observation` and `Card`, and `serde_json::Value` cannot represent `u128 > u64::MAX` or `i128` outside `i64::MIN..=i64::MAX` (ADR 0025), any value outside 64-bit integer range causes `serde_json::to_value` to fail at runtime.
- Failing case: Calling `serde_json::to_value(&obs)` where `obs.pool.reserve_token = Amount::new(20_000_000_000_000_000_000)` (`> u64::MAX`) returns `Err(Error("number out of range"))` (likewise for `Card` with `r_min > u64::MAX` or `Fill` with `amount > u64::MAX` or `pnl < i64::MIN`).

### [minor] Hash32::parse accepts '+'-prefixed hex byte pairs
- Where: agent/crates/merc-domain/src/hash.rs:30-42
- What is wrong: `Hash32::parse` checks `hex.len() == 64` and parses each 2-byte chunk with `u8::from_str_radix(pair, 16)` without verifying `is_ascii_hexdigit()` on every byte (unlike `EvmAddress::parse` at `hash.rs:107`). In Rust, `u8::from_str_radix` accepts a leading `'+'` sign, so 2-byte chunks of the form `"+<hex>"` are accepted as valid bytes instead of returning `DomainError::InvalidHex`.
- Failing case: `Hash32::parse(&format!("0x+a{}", "00".repeat(31)))` returns `Ok(Hash32([0x0a, 0, ...]))` instead of `Err(DomainError::InvalidHex(...))`.

### [minor] Plan::validate accepts a zero lower band price
- Where: agent/crates/merc-domain/src/plan.rs:174-183
- What is wrong: `Plan::validate` checks `band.lower.value >= band.upper.value` and `band.amount.value.get() == 0`, but does not check `band.lower.value.get() == 0`. Both `merc_math::avg_fill` and `merc_math::range_amounts` (`agent/crates/merc-math/src/range.rs:20`) reject `lower == 0` with `MathError::InvalidRange`, so a plan with `lower = 0` passes `Plan::validate()` and only fails later during `Prove`.
- Failing case: A `Plan` with a band `{ side: Buy, lower: 0, upper: 128_500_000, amount: 1_000 }` passes `plan.validate()` with `Ok(())` and then fails `avg_fill` with `MathError::InvalidRange { lower: 0, upper: 128500000 }`.

### [minor] fill_profit understates loss pct_bps when exact notional is below 1 base unit
- Where: agent/crates/merc-math/src/range.rs:137-147
- What is wrong: When `profit < 0`, `fill_profit` computes `notional = div_down(exact_notional, PRICE_SCALE)?.max(1)` before dividing `profit * BPS` by `notional`. Whenever `0 < filled * avg < PRICE_SCALE` (exact notional below 1 base unit), `.max(1)` rounds the denominator up to `1` base unit instead of down, understating the magnitude of the negative percentage `pct_bps` against the rounding-against-Merc rule (`docs/TOOLS.md` §1 and §4) and the comment at `range.rs:135-136`.
- Failing case: `fill_profit(Side::Buy, Price::new(50_000_000), Price::new(50_000_000), Price::new(1), Amount::new(1), Amount::ZERO)` yields `profit = Pnl::new(-1)` on an exact notional of `0.5` base units (true return `-20_000` bps), but returns `pct_bps = -10_000`.

### [minor] simulate_swap does not reject a half-empty pool (reserve_in == 0, reserve_out > 0)
- Where: agent/crates/merc-math/src/simulate.rs:57-77
- What is wrong: `simulate_swap` computes `k = mul(reserve_in, reserve_out)?` without checking that both reserves are non-zero. When `reserve_in == 0` and `reserve_out > 0`, `k = 0`, `new_in = input_after_fee > 0`, `new_out = 0`, and `out = reserve_out`. On `Side::Sell`, `simulate_swap` returns `Ok` instead of `Err(MathError::DivisionByZero)` (violating its documented contract for empty pools) and claims a 1-unit sell drains the entire `reserve_out` at `price_after = 0`.
- Failing case: `simulate_swap(Reserves { token: Amount::ZERO, underlying: Amount::new(1_000_000_000) }, Side::Sell, Amount::new(1), Bps::ZERO)` returns `Ok(SwapResult { amount_out: Amount::new(1_000_000_000), avg_price: Price::new(100_000_000_000_000_000), price_after: Price::new(0) })` instead of `Err(MathError::DivisionByZero)`.

Counts: 0 blocker, 3 major, 4 minor

## Orchestrator notes

All seven findings are real. Fixed in PR for #47 (issue #50).

- [major] HistoryQuery decimal strings: fixed. `Price`, `Amount` and `Pnl` now read a JSON integer or a decimal string; schema is `Money` (ADR 0034). A bare JSON number above `u64::MAX` stays invalid, as ADR 0025 says.
- [major] Plan and Cited: fixed by the same change. `Cited` schema accepts a string, and a plan with a value above `u64::MAX` round-trips through `Value`.
- [major] Observation, Card, Fill: fixed by the same change. Values above 64 bits serialize as decimal strings; smaller values keep the integer form, so stored JSON does not change.
- [minor] Hash32::parse: fixed. Every character is checked as a hex digit first.
- [minor] Plan::validate zero lower: fixed. Rejected with `InvalidPlan`.
- [minor] fill_profit loss pct: fixed. A loss on a notional below 1 base unit divides by the exact notional.
- [minor] simulate_swap half-empty pool: fixed. Returns `DivisionByZero` when either reserve is zero.
