# Tasks
<!-- gh-tracking:#11 -->

## 4. Models

- [ ] 4.1 [feat] Model clients, prompt loader, x402 payments and real model steps with budget modes (importance: 5) (depends: 3.2) <!-- gh:#10 -->
  - `LlmProvider`, `DecisionModel`, `Embedder` traits with Cloudflare and fake implementations
  - prompt loader: front matter, placeholders, skills, SHA-256 hashes, keep old prompts on error
  - x402-reqwest middleware, per-call cap, `payments` rows, ledger batches
  - Investigate, Second look, Judge, Plan with Lean retry, Learn; budget modes Healthy, Frugal, Survival
  - tests: `second_look_runs_once`, `low_confidence_pulls_buy_side`, `exploit_label_pulls_now`, `lean_fail_retries_then_stops`, `budget_survival_skips_llm`, `prompt_reload_keeps_old_on_error`, `injection.rs`
