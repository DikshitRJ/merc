# Proofs

Lean 4 checks every plan before money moves. "No proof, no quote."

- What Lean proves: if the models' assumption holds, every fill profits (Theorem 1). If it breaks, the loss is capped (Theorem 2).
- What Lean does not prove: that the assumption is true. That is the models' bet, scored in public on HCS.
- Beginner explanation: [IDEA.md §13](IDEA.md#13-proofs-lean-proves-the-trade).

---

## 1. How a plan is checked

```mermaid
flowchart LR
    P["Plan + card<br/>(numbers with receipts)"] --> M{"proof attached?"}
    M -- "no" --> T["Template mode<br/>fill template with numbers"]
    M -- "yes" --> L["Proof mode<br/>fixed statement +<br/>LLM proof body"]
    T --> C["lean-checker<br/>lake env lean<br/>timeout 10 s"]
    L --> F{"forbidden tokens?"}
    F -- "yes" --> X["reject"]
    F -- "no" --> C
    C --> A{"#print axioms<br/>only standard?"}
    A -- "yes" --> OK["PASS + proof hash"]
    A -- "no" --> X
    C -- "error" --> E["FAIL + theorem,<br/>hypothesis, values"]
    E -. "back to Plan<br/>max 3 attempts" .-> P
```

- The general theorems are proven once in `proofs/Merc/` and compiled into the checker image.
- Template mode: the checker writes a small Lean file with the plan's concrete numbers and proves each side condition by `decide`. A failing condition names itself.
- Proof mode (hybrid): the LLM may send its own proof body for a registered statement. The statement is fixed; only the body comes from the LLM.

---

## 2. Units

- Prices: `Nat` scaled by 1e8, the same integers as Rust and Solidity (1.285 → 128500000).
- Amounts: token base units (8 decimals for HBAR and HBARX, 6 for SAUCE and xSAUCE).
- A cost is a sum of price × amount, so it carries a 1e8 factor. Both sides of every inequality carry the same factor, so the theorems need no division.
- Core Lean 4 only (`leanprover/lean4:v4.36.0`). No Mathlib, no Batteries.

---

## 3. Theorems

### Theorem 1, buy side (assumption holds → profit)

For any amount filled `q`, at any prices inside the band `[a, b]`:

```text
R ≥ r_min          (the models' assumption: the rate holds)
cost ≤ b · q       (every unit was bought at or below b)
r_min ≥ b + m      (the band sits at least m below r_min)
⇒  R · q ≥ cost + m · q
```

```lean
namespace Merc

/-- Theorem 1 (buy side). If the redemption rate `R` stays at or above `rmin`,
every fill inside a buy band whose top `b` is at least `m` below `rmin`
earns at least `m` per unit. -/
theorem buy_fill_profitable (q cost R rmin b m : Nat)
    (hcost : cost ≤ b * q)
    (hR : rmin ≤ R)
    (hgap : b + m ≤ rmin) :
    cost + m * q ≤ R * q := by
  have h1 : (b + m) * q ≤ R * q := Nat.mul_le_mul_right q (Nat.le_trans hgap hR)
  have h2 : (b + m) * q = b * q + m * q := Nat.add_mul b m q
  have h3 : cost + m * q ≤ b * q + m * q := Nat.add_le_add_right hcost (m * q)
  rw [h2] at h1
  exact Nat.le_trans h3 h1

end Merc
```

- RFQ: the same theorem with `b` = the quoted price. The contract also checks `price ≤ bound` and `bound + minMargin ≤ rate`. `Merc/Rfq.lean` states it with both checks as hypotheses:

```lean
theorem rfq_fill_profitable (q cost R rmin price bound m : Nat)
    (hcost : cost ≤ price * q)
    (hR : rmin ≤ R)
    (hprice : price ≤ bound)
    (hgap : bound + m ≤ rmin) :
    cost + m * q ≤ R * q
```
- Lemma names in core Lean change between versions. If a name breaks on a toolchain bump, fix the proof; never weaken the statement.

### Theorem 1s, sell side (no assumption needed)

```text
revenue ≥ a · q    (every unit was sold at or above a)
R + m ≤ a          (the band sits at least m above the mint rate)
⇒  R · q + m · q ≤ revenue
```

- Minting at R is guaranteed by the issuer at execution time. The contract rejects a sell band with `lower ≤ rate`, and `recenter` moves the band when R rises.

### Theorem 2, exit (assumption breaks → loss capped)

```text
exit fires by t + Δt                          (scheduled watchdog and dead man's switch)
proceeds · 10000 ≥ value · (10000 − s_bps)    (exit slippage at pool depth D is at most s)
fees ≤ c
⇒  (value + fees) · 10000 ≤ proceeds · 10000 + value · s_bps + c · 10000
   i.e. loss ≤ value · s + c
```

and the instance check:

```text
value · s_bps + c · 10000 ≤ L_max · 10000
```

In Lean (`Merc/ExitLoss.lean`), with `BPS = 10000`:

```lean
theorem exit_loss_bounded (value proceeds fees s c : Nat)
    (hexit : value * (BPS - s) ≤ proceeds * BPS)
    (hfee : fees ≤ c) :
    (value + fees) * BPS ≤ proceeds * BPS + value * s + c * BPS

theorem exit_loss_le_max (value proceeds fees s c lmax : Nat)
    (hexit : value * (BPS - s) ≤ proceeds * BPS)
    (hfee : fees ≤ c)
    (hloss : value * s + c * BPS ≤ lmax * BPS) :
    (value + fees) * BPS ≤ proceeds * BPS + lmax * BPS
```

- `exit_loss_le_max` adds the instance check `hloss`. The `exit` template proves `hloss` with `decide`.
- `BPS - s` is truncated subtraction. For `s > BPS` the hypothesis is trivially true and the theorem still holds.
- `value` is the position cost (Q_max in the abstract), `s` comes from `exit_loss_bound` (worst slippage within the watchdog interval), `c` is the fixed USD fee of the exit converted at a stated HBAR price.
- "Exit fires" is a hypothesis, not proven. Hedera's native schedules make it hold in practice (see [IDEA.md §27](IDEA.md#27-why-hedera)).

---

## 4. Template mode

The checker renders `proofs/checker/templates/<kind>.lean.tmpl`. Example, buy band:

```lean
import Merc.BuyFill
open Merc

-- rendered by lean-checker; card = {{card_id}}
def q : Nat := {{q}}
def cost : Nat := {{cost}}
def rmin : Nat := {{rmin}}
def b : Nat := {{b}}
def m : Nat := {{m}}

theorem hcost : cost ≤ b * q := by decide
theorem hgap : b + m ≤ rmin := by decide

/-- For every future rate R that satisfies the card's assumption, the band profits. -/
theorem t1 : ∀ R, rmin ≤ R → cost + m * q ≤ R * q :=
  fun R hR => buy_fill_profitable q cost R rmin b m hcost hR hgap
```

Template kinds. Every hole except `card_id` is a required parameter:

| Kind | Parameters | Side conditions (`decide`) | Main theorem |
|---|---|---|---|
| `buy_band` | `q`, `cost`, `rmin`, `b`, `m` | `hcost : cost ≤ b * q`, `hgap : b + m ≤ rmin` | `t1` (Theorem 1) |
| `sell_band` | `q`, `revenue`, `rate`, `a`, `m` | `hrev : a * q ≤ revenue`, `hgap : rate + m ≤ a` | `t1s` (Theorem 1s) |
| `rfq` | `q`, `cost`, `rmin`, `price`, `bound`, `m` | `hcost`, `hprice : price ≤ bound`, `hgap : bound + m ≤ rmin` | `t1` (RFQ theorem) |
| `exit` | `value`, `s` (bps), `c`, `lmax` | `hloss : value * s + c * BPS ≤ lmax * BPS` | `t2` (Theorem 2) |

- Every side condition is its own named theorem. The checker maps a Lean error to the theorem name (`hgap`) and returns the values.
- `decide` on `Nat` comparisons uses the kernel's GMP acceleration, so large numerals are fast. `native_decide` and `decide +native` are not allowed.

---

## 5. LLM proof bodies

Statements live in `proofs/checker/statements/<id>.lean` with a `{{PROOF}}` hole:

```lean
import Merc.BuyFill
open Merc
theorem stmt_buy_band_v1 (q cost R rmin b m : Nat)
    (hcost : cost ≤ b * q) (hR : rmin ≤ R) (hgap : b + m ≤ rmin) :
    cost + m * q ≤ R * q := by
  {{PROOF}}
```

Registered statements: `stmt_buy_band_v1`, `stmt_sell_band_v1`, `stmt_rfq_v1`, `stmt_exit_v1`. Each one restates the matching theorem of §3. The part after `stmt_` and before `_v<n>` names the template that also runs.

Rules the checker enforces:
- The LLM sends `{ "statement_id": "stmt_buy_band_v1", "body": "<tactics>" }`. It cannot send a statement.
- Rejected tokens in the body: `sorry`, `admit`, `axiom`, `unsafe`, `implemented_by`, `extern`, `native_decide`, `native` (as in `decide +native`), `bv_decide`, `ofReduce`, `trustCompiler`, `set_option`, `macro`, `syntax`, `elab`, `import`, `open ... in` with `private`, `#eval`, `#exit`.
- The checker also rejects: any `#` command, `run_tac` and other `run_` tactics, `IO`, attributes (`@[`), block comments (`/-`, `-/`), template holes, control characters, and command keywords that add a declaration (`theorem`, `def`, `instance`, `inductive`, `structure`, `class`, `where`, `namespace`, `end` and others). The full list is in `proofs/checker/src/guard.rs`.
- The body is at most 8192 bytes. Each body line is indented under the statement's `{{PROOF}}` hole.
- After it compiles, `#print axioms stmt_…` may list only `propext`, `Quot.sound`, `Classical.choice`. The checker reads only the reports that Lean prints for its own `#print axioms` lines at the end of the file. A message that the body prints (for example with `trace`) is ignored.
- Timeout `LEAN_TIMEOUT_SECS` (10 s). The checker kills Lean itself at the timeout. Lean's heartbeat limit also gives `timeout`. Memory and CPU are capped by the container.
- The template instance check still runs. The LLM proof adds a proof of the general statement; it never replaces the numeric side conditions.

---

## 6. lean-checker API

`POST /check`

```json
{
  "kind": "buy_band | sell_band | rfq | exit | proof",
  "card_id": "0192f3...",
  "params": { "q": 1000000000000, "cost": 1277478000000000000, "rmin": 130000000, "b": 128500000, "m": 1000000 },
  "proof": { "statement_id": "stmt_buy_band_v1", "body": "..." }
}
```

Response:

```json
{
  "status": "pass | fail | rejected | timeout",
  "theorems": ["hcost", "hgap", "t1"],
  "failed": { "theorem": "hgap", "detail": "b + m ≤ rmin with b = 129500000, m = 1000000, rmin = 130000000" },
  "proof_hash": "0x<sha256(rendered file || lean version || olean hash)>",
  "lean_version": "v4.36.0",
  "elapsed_ms": 41
}
```

- `params` values are natural numbers: a JSON integer up to 2^64 - 1, or a decimal string of at most 78 digits for larger values (`"128000000000000000000"`). Floats, negatives and other text give HTTP 400.
- `kind: "proof"` takes the template from the statement id. A template kind with a `proof` must match the statement (`buy_band` with `stmt_buy_band_v1`).
- `card_id` holds only `[A-Za-z0-9-_.:]`, at most 128 characters.
- `theorems` lists every theorem in the checked file, in order: the side conditions, the main theorem, then the statement in proof mode.
- `failed` is set unless the status is `pass`. For a template side condition, `detail` is the condition with its values. For other theorems it is Lean's error text. `failed.theorem` is the statement id for `rejected` bodies and for `timeout` in proof mode.
- `proof_hash` is set only on `pass`. It is `0x` + sha256 over the bytes of the file sent to Lean (with its `#print axioms` lines), the version text (`v4.36.0`) and the 32-byte library hash.
- A malformed request (unknown kind, field or parameter, a missing parameter, an unknown statement) gives HTTP 400 with `{"error": "..."}`. HTTP 500 means Lean could not start.

`GET /health`

```json
{ "status": "ok", "lean_version": "v4.36.0", "merc_hash": "0x<sha256 of every Merc .olean file>" }
```

Settings (environment):

| Variable | Default | Meaning |
|---|---|---|
| `LEAN_TIMEOUT_SECS` | 10 | wall-clock limit of one Lean run. In `docker-compose.yml` it is set from `LEAN_RUN_TIMEOUT_SECS`; the agent's own `LEAN_TIMEOUT_SECS` is its HTTP wait and must be longer (30 in `.env.example`) |
| `LEAN_MAX_JOBS` | 2 | Lean runs at the same time |
| `LEAN_CHECKER_ADDR` | `0.0.0.0:8090` | listen address |
| `MERC_PROOFS_DIR` | `.` | Lean project with the built `Merc` library |
| `LEAN_TEMPLATES_DIR` | `<proofs>/checker/templates` | template folder |
| `LEAN_STATEMENTS_DIR` | `<proofs>/checker/statements` | statement folder |

- At start the checker asks `lean` and `lake env` for the compiler path and `LEAN_PATH`. Each check then runs `lean --stdin --json` directly, which equals `lake env lean`. No temporary files are written, so the container can run with a read-only filesystem.
- The proof hash goes into the HCS card and into `setBands` / the quote as `proofHash`.

---

## 7. Layout

```text
proofs/
├── lean-toolchain            leanprover/lean4:v4.36.0
├── lakefile.toml             lib "Merc", core only
├── Merc.lean                 imports every module below
├── Merc/
│   ├── Units.lean            SCALE = 100000000, BPS = 10000
│   ├── BuyFill.lean          Theorem 1 (buy)
│   ├── SellFill.lean         Theorem 1s (sell)
│   ├── ExitLoss.lean         Theorem 2
│   └── Rfq.lean              Theorem 1 specialised to a quoted price
└── checker/
    ├── Cargo.toml, src/      HTTP server (Rust, axum)
    ├── tests/                integration tests against real Lean
    ├── Dockerfile            builds Merc + server, no network at run time
    ├── templates/            buy_band, sell_band, rfq, exit (.lean.tmpl)
    └── statements/           registered statements for LLM proof bodies
```

Coding standards for Lean: [CONTRIBUTING.md §7](CONTRIBUTING.md#7-lean-standards).
