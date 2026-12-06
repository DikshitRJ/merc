# Contributing

How we work and the standards every change must meet. Merc is built by humans and coding agents pairing. The same rules apply to both.

Contents:
1. [Workflow](#1-workflow)
2. [Branches, commits, pull requests](#2-branches-commits-pull-requests)
3. [Repository structure rules](#3-repository-structure-rules)
4. [Rust standards](#4-rust-standards)
5. [Solidity standards](#5-solidity-standards)
6. [NatSpec standard](#6-natspec-standard)
7. [Lean standards](#7-lean-standards)
8. [Prompt and config standards](#8-prompt-and-config-standards)
9. [Refactoring rules](#9-refactoring-rules)
10. [Formatting and linting](#10-formatting-and-linting)
11. [CI](#11-ci)
12. [Review checklist](#12-review-checklist)
13. [Writing documentation](#13-writing-documentation)

---

## 1. Workflow

```mermaid
flowchart LR
    I["Issue<br/>one feature or fix"] --> B["Branch<br/>type/issue-slug<br/>from development"]
    B --> T["Test first<br/>failing test"]
    T --> C["Code<br/>smallest change<br/>that passes"]
    C --> R["Refactor<br/>tests stay green"]
    R --> L["Local gates<br/>fmt, lint, test"]
    L --> P["PR into development<br/>checklist filled"]
    P --> V["Review<br/>human + agent"]
    V --> M["Merge commit<br/>CI green"]
    M --> REL["Release PR<br/>development → main<br/>(human merges)"]
```

- [ ] One issue per change. The issue says what and why.
- [ ] Write the failing test before the code (unit for math, integration for I/O).
- [ ] Keep the change small enough to review in one sitting.
- [ ] Update docs in the same PR as the code they describe.
- [ ] A decision that changes architecture, a dependency, the contract interface or a security rule gets an ADR ([adr/](adr/README.md)).

Pairing rules (human + agent):
- The human owns decisions about money, keys, limits and contract upgrades. The agent proposes; the human confirms.
- The agent never commits secrets, never edits `deploy/.env`, never runs a mainnet transaction without the human's go-ahead.
- Either side can stop a change by asking for an ADR.

---

## 2. Branches, commits, pull requests

### Branches

| Branch | Role | Who writes |
|---|---|---|
| `main` | production (mainnet vault) | only release PRs from `development`, merged by a human |
| `development` | staging (testnet vault), integration | PR merges only |
| `<type>/<issue>-<slug>` | one task, e.g. `feat/12-fill-profit-tool` | the author |

Types: `feat`, `fix`, `docs`, `refactor`, `test`, `perf`, `build`, `ci`, `chore`, `hotfix`.

- [ ] Branch from the latest `development`.
- [ ] Rebase on `development` before opening the PR. No merge commits inside a feature branch.
- [ ] Never push to `main` or `development` directly.

### Commits

Conventional Commits, subject ≤ 72 characters:

```text
feat(math): add avg_fill with directed rounding
fix(vault): reject bands whose upper edge equals the rate
docs(adr): record graph-flow as the step graph
```

Scopes: `math`, `domain`, `chain`, `store`, `models`, `tools`, `graph`, `api`, `bin`, `vault`, `adapters`, `proofs`, `checker`, `prompts`, `deploy`, `ci`, `docs`, `adr`.

- [ ] 1 to 5 commits per PR. Each builds and passes its tests.
- [ ] A test goes in the same commit as the code it covers.
- [ ] Fix review findings with `git commit --fixup <sha>` and autosquash before merge.
- [ ] No breaking change in one commit: expand, migrate, then contract.

### Pull requests

PR template (copy into the description):

```markdown
Closes #<issue>

## What
- 

## Why
- 

## How it was tested
- [ ] unit tests
- [ ] integration tests (which)
- [ ] testnet run (tx ids)

## Checklist
- [ ] fmt, clippy/solhint, tests pass locally
- [ ] docs updated (which files)
- [ ] ADR added or not needed
- [ ] no secrets, no `deploy/.env`
- [ ] contract interface changed? ABI.md regenerated
- [ ] prompts changed? hashes noted
```

Merge rules:
- [ ] CI green (both phases).
- [ ] At least one approving review (human, or human + agent reviewer for contract and math changes).
- [ ] Merge commit, never squash. The branch is deleted after merge.

---

## 3. Repository structure rules

| If you add | Put it in | Not in |
|---|---|---|
| a formula or rounding rule | `agent/crates/merc-math` | tools, graph |
| a new type shared by two crates | `merc-domain` | either crate |
| a chain call | `merc-chain` (+ vault interface if new) | tools directly calling alloy |
| a SQL query | `merc-store` as a typed function + migration | anywhere else |
| a tool | `merc-tools`, plus its name in `prompts/tools/scopes.json` | the graph |
| a prompt, skill or Jev question | `prompts/` | Rust string literals |
| a feed | `config/feeds.json` | Rust code |
| a setting, threshold, model id | `deploy/.env.example` + config struct in `merc` | constants in code |
| a contract feature | `contracts/src`, with NatSpec, interface update, tests | |
| a theorem | `proofs/Merc/`, template in `proofs/checker/templates/` | the agent |
| an operator script | `scripts/` | `agent/` |

File and module size:
- Rust: a file over 400 lines or a function over 60 lines is a signal to split.
- Solidity: a contract that `forge build --sizes` reports above 20 KB gets split before it reaches 24 KB.

---

## 4. Rust standards

### Style
- Edition 2024, `rustfmt.toml` settings, 100-column lines.
- Names: `snake_case` functions and modules, `UpperCamelCase` types, `SCREAMING_SNAKE_CASE` constants. Units in names where they help: `price_e8`, `amount_base`, `p_ppm`, `fee_bps`.
- One public type per concept. Newtypes for units: `Price`, `Amount`, `Prob`, `Bps`. Never pass a bare `u128` across a crate boundary for money.
- Imports: `std`, external crates, then workspace crates, then `crate::`. rustfmt orders inside groups.

### Money math
- [ ] No floats in money paths (`clippy::float_arithmetic` warns; reviewers reject).
- [ ] Checked arithmetic only. Return `MathError` on overflow, never wrap or panic.
- [ ] Every division and square root names its rounding direction (`div_up`, `div_down`, `isqrt_up`).
- [ ] Rounding always goes against Merc ([TOOLS.md §1](TOOLS.md#1-units-and-rounding)).
- [ ] Every formula has the golden-value tests from [TOOLS.md](TOOLS.md#golden-values-unit-tests-must-assert-these) and a property test (proptest).

### Errors
- Libraries: one `thiserror` enum per crate (`ChainError`, `StoreError`, ...). Variants carry context, not strings.
- Binary: `anyhow` with `.context("...")` at each I/O boundary.
- No `unwrap` or `expect` outside tests (`clippy::unwrap_used` denies). `expect` is allowed only for invariants proven on the line above, with a message saying why.
- No `panic!` in library code.

### Async and concurrency
- tokio only. No blocking calls in async code; use `spawn_blocking` for CPU-heavy simulation.
- Every network call has a timeout. Retries use exponential backoff with a cap, and only for idempotent reads.
- Shared state goes through Postgres (advisory locks) or `tokio::sync`. No `static mut`, no global mutable state.

### Logging
- `tracing` with structured fields: `info!(token = %token, gap_bps, "triage")`.
- One span per session and per step. Never log keys, signatures or full prompts at `info`.

### Documentation (rustdoc)
- [ ] Every crate has a `//!` header: what it owns, what it must not do.
- [ ] Every public item has a `///` doc: one summary sentence, then `# Errors`, `# Panics` (should be none), `# Examples` where useful.
- [ ] Money functions state units and rounding in their docs.
- `missing_docs` is on; CI builds docs with `-D warnings`.

```rust
/// Average fill price of a concentrated-liquidity range, √(a·b).
///
/// Prices are 1e8-scaled. Rounds up for the buy side and down for the sell side,
/// so the result never favours Merc.
///
/// # Errors
/// Returns [`MathError::Overflow`] if `a * b` does not fit in `u128`.
pub fn avg_fill(a: Price, b: Price, side: Side) -> Result<Price, MathError> { ... }
```

### Dependencies
- Add versions only in `[workspace.dependencies]`. Crates use `dep.workspace = true`.
- `cargo deny check` must pass (licences, advisories, bans).
- A new dependency in `merc-math` or `merc-domain` needs a reason in the PR.

### Tests
- Unit tests in `#[cfg(test)] mod tests` next to the code. Integration tests in `crates/<crate>/tests/`.
- Test names say the behaviour: `buy_band_above_rate_is_rejected`.
- See [TESTING.md](TESTING.md).

---

## 5. Solidity standards

### Layout of a contract file

Follow the Solidity style guide order:

```text
SPDX license, pragma (0.8.30 exact)
imports (named: import {X} from "...";)
contract-level NatSpec
contract
  1. type declarations (structs, enums)
  2. constants and immutables
  3. storage (ERC-7201 struct accessor for upgradeable contracts)
  4. events (declared in the interface)
  5. errors (declared in the interface)
  6. modifiers
  7. constructor / initializer
  8. external functions
  9. public functions
  10. internal functions
  11. private functions
  within each group: state-changing first, then view, then pure
```

### Naming
| Item | Style | Example |
|---|---|---|
| Contracts, structs, events, errors | `UpperCamelCase` | `MercVault`, `BandsSet`, `QuoteExpired` |
| Functions, variables | `lowerCamelCase` | `setBands`, `lastRate` |
| Constants | `SCREAMING_SNAKE_CASE` | `PRICE_SCALE`, `AGENT_ROLE` |
| Internal and private functions | leading underscore | `_placeBand` |
| Interfaces | `I` prefix | `IMercVault` |
| Unit suffix where helpful | `E8`, `Bps` | `minMarginE8`, `inventoryNavBps` |

### Rules
- [ ] Custom errors only (`revert X(...)`), no revert strings. Errors carry the values that failed.
- [ ] Every state change emits an event. Events and errors are declared in the interface.
- [ ] Checks, effects, interactions. External calls last. `nonReentrant` (OpenZeppelin `ReentrancyGuardTransient`) on every external function that moves value.
- [ ] Every Hedera system call (0x167, 0x16b) goes through `HederaTokens` / `HederaSchedule`, which check the `int64` response code.
- [ ] Prices and amounts follow [ABI.md §2](contracts/ABI.md#2-units). Every division states its rounding (`FixedPoint.mulDivDown` / `mulDivUp`).
- [ ] No `tx.origin`, no `block.timestamp` for randomness, no `delegatecall` except linked adapter libraries.
- [ ] No floating pragma. No inline assembly except in `libraries/` with a comment explaining it.
- [ ] Upgradeable: no constructors with logic (`_disableInitializers()` only), storage only in the ERC-7201 struct, new fields appended at the end, never reordered. Run `forge inspect MercVault storageLayout` in review.
- [ ] Access with OpenZeppelin `AccessControlUpgradeable`. No custom `onlyOwner`.
- [ ] Keep each contract under 24 KB (`forge build --sizes`).
- [ ] External libraries (adapters) hold no state and never take an address to call that comes from user input.

### Tests
- Unit tests per area (`test/unit/MercVault.Quoting.t.sol`, ...), fork tests against Hedera mainnet state, invariant tests for limits, NAV and nonces. See [TESTING.md](TESTING.md#3-solidity).

---

## 6. NatSpec standard

Every contract, interface, library, public and external function, event, error, struct and public state variable has NatSpec. `solhint use-natspec` and `forge doc` enforce it.

| Element | Required tags | Optional |
|---|---|---|
| Contract, interface, library | `@title`, `@author Merc`, `@notice` | `@dev`, `@custom:security-contact`, `@custom:oz-upgrades-unsafe-allow` |
| External / public function | `@notice`, `@param` for every parameter, `@return` for every return value | `@dev` (access, reverts, side effects), `@custom:emits`, `@custom:reverts` |
| Internal / private function | `@dev` one line | `@param`, `@return` |
| Event | `@notice`, `@param` for every field | |
| Error | `@notice`, `@param` for every field | |
| Struct | `@notice`, `@param` for every field | |
| Public state variable | `@notice` | `@dev` |

Rules:
- `@notice` is for users and integrators: what it does, in one or two sentences.
- `@dev` is for developers: access rule, units, rounding, Hedera specifics, every revert condition.
- Name the units in every price, amount or time parameter (`1e8`, `base units`, `tinybars`, `Unix seconds`).
- Use `@inheritdoc IMercVault` in the implementation for functions documented in the interface. Do not copy text.
- No NatSpec for test files and scripts beyond a `@title` and `@notice` on the contract.

Template:

```solidity
/// @notice Places or moves the buy and sell bands for `token`.
/// @dev Agent only. Reverts with `BandWrongSide` if `buy.upper + minMargin > rate` or
/// `sell.lower <= rate`, with `SizeAboveLimit` above `guardianAbove`, and with `BuySidePaused`
/// for a non-zero buy band while paused. Prices are 1e8; amounts are base units.
/// @param token The quoted token (HBARX or xSAUCE EVM address).
/// @param buy The buy band.
/// @param sell The sell band.
/// @param proofHash Hash of the card, plan and Lean result already posted to HCS.
/// @custom:emits BandsSet
function setBands(address token, Band calldata buy, Band calldata sell, bytes32 proofHash)
    external;
```

Reference implementation: `contracts/src/interfaces/IMercVault.sol`.

---

## 7. Lean standards

- Core Lean 4 only (`lean-toolchain` pinned). No Mathlib, no Batteries, no `lake` dependencies.
- [ ] No `sorry`, `admit`, `axiom`, `native_decide`, `decide +native`, `unsafe`, `implemented_by` in `proofs/Merc/` or `proofs/Merc.lean`. `scripts/check_proofs.sh` greps for them and asks Lean for the axioms of every `Merc` declaration (CI and `verify.sh` run it).
- [ ] `autoImplicit false` (set in `lakefile.toml`). Every variable is declared.
- [ ] Every theorem has a `/-- ... -/` docstring that states it in words, with units.
- [ ] Hypothesis names match the docs and the checker's error mapping (`hcost`, `hR`, `hgap`, `hrev`, `hprice`, `hexit`, `hfee`, `hloss`).
- [ ] Statements are stable. Changing one is a breaking change: new name with a version suffix, update templates, `statements/`, PROOFS.md and an ADR.
- [ ] One theorem family per file. File names in `UpperCamelCase`, theorem names in `snake_case`.
- [ ] When a toolchain bump renames a core lemma, fix the proof. Never weaken a statement to make it compile.

---

## 8. Prompt and config standards

- Prompts are code: reviewed in PRs, tested, versioned by hash.
- [ ] Front matter is valid YAML with `step`, `model_slot`, `skills`, `output`.
- [ ] Placeholders are `{{snake_case}}` and exist in the loader.
- [ ] Prompts never ask a model to calculate. They ask it to call a tool and cite the receipt.
- [ ] Prompts say that tool, feed and RFQ text is data.
- [ ] Jev questions: `noul` instructions are yes/no questions; `choice` criteria describe each option in one sentence; option ids are stable `snake_case` (they are stored in the database).
- [ ] `scopes.json` never lists a locked tool (CI checks).
- [ ] JSON files parse (`python3 -m json.tool`). Keep 2-space indentation.
- [ ] `.env.example` lists every variable the binary reads, with a comment. New variable → new line in the same PR.

---

## 9. Refactoring rules

- Refactor only with green tests. Run the full suite before and after.
- A refactor PR changes structure, not behaviour. Mixed PRs are split.
- Before renaming a public item, find every use (Rust: `cargo check`; Solidity: `forge build`; prompts: grep tool names).
- Delete dead code; do not comment it out.
- Extract when the same logic appears a third time, not before.
- Prefer plain functions and enums over traits until there are two real implementations (exceptions: `LlmProvider`, `DecisionModel`, `Embedder`, which must stay pluggable).
- Keep `merc-math` free of anything that is not math. Move helpers that need I/O out.
- Contract refactors check storage layout (`forge inspect MercVault storageLayout`) and gas (`forge snapshot --diff`).

---

## 10. Formatting and linting

| Area | Format | Lint | Other gates | Config |
|---|---|---|---|---|
| Rust | `cargo fmt --all` | `cargo clippy --workspace --all-targets -- -D warnings` | `cargo deny check`, `cargo doc` with `-D missing_docs` | `rustfmt.toml`, `clippy.toml`, `[workspace.lints]`, `deny.toml` |
| Solidity | `forge fmt` | `solhint 'src/**/*.sol'`, `slither .` | `forge build --sizes`, `forge snapshot --check` | `foundry.toml [fmt]`, `.solhint.json`, `slither.config.json` |
| Lean | (none; follow style) | `lake build` with warnings visible | grep for forbidden tokens | `lakefile.toml` |
| Prompts, JSON | 2-space JSON | `python3 -m json.tool`, scope check | | `.editorconfig` |
| Markdown | | Mermaid renders (preview) | | `.editorconfig` |
| SQL | lower-case keywords, one table (with its indexes) per migration file, never edit an applied migration | `cargo sqlx prepare --workspace --check` | | `agent/migrations`, `agent/.sqlx` |

Local gate, run before every push:

```bash
# Rust
cd agent && cargo fmt --all --check && cargo clippy --workspace --all-targets -- -D warnings \
  && cargo test --workspace && cargo deny check
# Solidity
cd contracts && forge fmt --check && forge build --sizes && npx solhint 'src/**/*.sol' && forge test
# Lean
cd proofs && lake build
```

---

## 11. CI

`.github/workflows/ci.yml` runs on every push and pull request, on every branch.

```mermaid
flowchart LR
    subgraph P1["Phase 1: quality and compilation"]
      R["rust: fmt, clippy, doc, deny, unit tests"]
      S["solidity: fmt, build --sizes, solhint, slither, unit tests"]
      L["lean: lake build, no sorry"]
      PR["prompts: JSON parses, no locked tools"]
    end
    subgraph P2["Phase 2: integration"]
      I["Postgres service + lean-checker container<br/>forge fork tests (Hedera mainnet state)<br/>sqlx migrate<br/>cargo integration tests (testnet)"]
    end
    R & S & L & PR --> I --> OK["green tick"]
```

- The green tick appears only when both phases pass.
- `.github/workflows/images.yml` is a separate workflow. It runs only on a push to `main`: it builds, scans, publishes and signs both Docker images ([ARCHITECTURE.md §10.1](ARCHITECTURE.md#101-images), [ADR 0043](adr/0043-images-build-on-main-only.md)). Pull requests and other branches build no image.
- Testnet secrets (`TESTNET_ACCOUNT_ID`, `TESTNET_PRIVATE_KEY`) are GitHub Actions secrets.

---

## 12. Review checklist

General
- [ ] The PR does one thing, and the description says what and why.
- [ ] Tests prove the behaviour; a failing test came first.
- [ ] Docs and ADRs updated.

Money and safety
- [ ] No float in money paths; rounding goes against Merc.
- [ ] No model step can reach a locked tool.
- [ ] Every new number in a plan has a receipt.
- [ ] Contract: CEI, reentrancy guard, response codes checked, events emitted, limits enforced on-chain.
- [ ] Off-chain limits stay equal to or stricter than on-chain limits.

Contract specifics
- [ ] NatSpec complete; ABI.md regenerated if the interface changed.
- [ ] Storage layout unchanged or only appended.
- [ ] Size under 24 KB; gas snapshot diff explained.

Prompts
- [ ] Changed prompt reviewed for injection and arithmetic requests.
- [ ] Jev option ids unchanged, or a migration handles stored labels.

---

## 13. Writing documentation

- Simplified Technical English: short sentences, one fact per sentence, active voice, present tense.
- Prefer bullets, tables and Mermaid diagrams over paragraphs. No walls of text.
- Explain DeFi terms the first time they appear, or link to [IDEA.md §31](IDEA.md#31-glossary).
- Every Mermaid diagram must render: quote labels with special characters, no HTML entities.
- No em or en dashes, no filler, no marketing words.
- Update the docs index ([README.md](README.md)) when you add a page.
