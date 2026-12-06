---
issue: 79
branch: fix/79-jev-client-uses-a-guessed-wire-format
agent: claude
model: sonnet --effort high
name: jevfix
started: 2026-12-06 12:01:52
---

# Prompt log for #79

Every message between the orchestrator and this subagent, in order. Written by tf (deterministic).

## 2026-12-06 12:01:52 - initial prompt (orchestrator -> jevfix)

You are subagent "jevfix". Complete GitHub issue #79 and nothing else.

# Issue #79: Jev client uses a guessed wire format: match the real Cloudflare /ai/run API
The Jev client (`agent/crates/merc-models/src/jev.rs`) was written to a guessed wire format (docs/MODELS.md §9). Cloudflare now documents the real one. With real models, every Triage call fails, so the agent never places a band.

Facts (developers.cloudflare.com/ai-gateway/models/typesafe/jev/ and /ai-gateway/usage/rest-api/):
- Endpoint: `POST https://api.cloudflare.com/client/v4/accounts/{CF_ACCOUNT_ID}/ai/run`. Optional header `cf-aig-gateway-id: <CF_GATEWAY_ID>` routes it through our gateway for logs.
- Auth: `Authorization: Bearer <Cloudflare API token>`. The token needs Account > Workers AI > Read. Third-party models (Jev) are billed through Unified Billing credits, not x402.
- Request: `{"model": "typesafe/jev", "input": {"state": <string or JSON>, "questions": {...}}}`. Questions keep our shape (type, instructions, criteria).
- Response (documented):
```json
{"model":"jev-1.13.0","answers":{
  "is_urgent":{"type":"noul","noul":0.95},
  "department":{"type":"choice","choice":"billing","confidence":0.8,"probabilities":{"billing":0.87,"technical":0.13,"sales":0}},
  "frustration":{"type":"score","score":1.05,"confidence":0.93,"legend":{"0":"Calm","1":"Frustrated","2":"Very angry"},"probabilities":{"0":0,"1":0.95,"2":0.05}}},
 "usage":{"input_tokens":426,"output_tokens":73}}
```
  The Cloudflare v4 API can wrap bodies as `{"result": {...}, "success": true, "errors": []}`. Accept `answers` at the top level and under `result`. Treat `success: false` or a non-empty `errors` as a provider error.

What the code does today and must stop doing:
- posts `{model, state, questions}` (no `input` wrapper) to `{DECISION_BASE_URL}/decide`;
- sends no API key to the decision gateway (`agent/crates/merc/src/models.rs:203`, `None`);
- reads `noul` answers as `{p}` or a bare number, choice as `probs` (`/seller_label/probs`), score as an array `/urgency/probs`.

Do:
1. `JevClient`: wrap the body in `input`; read `noul` from `answer.noul`, choice and score from `probabilities` (score keys are level indexes `"0"`..`"n"`); accept both envelopes. Keep `ppm_of` (no floats). Drop the old `p`/`probs` shapes.
2. Auth: a `DECISION_API_KEY` setting (empty = falls back to `LLM_API_KEY`), passed as Bearer to the decision gateway. Send `cf-aig-gateway-id` when `CF_GATEWAY_ID` is set. x402 stays wired, unchanged.
3. Defaults: `DECISION_BASE_URL=https://api.cloudflare.com/client/v4/accounts/${CF_ACCOUNT_ID}`, `DECISION_PATH=/ai/run`. Update `deploy/.env.example`, `models.rs` defaults and the check-config tests.
4. Tests first: request shape (path, `input` wrapper, Bearer header, gateway header) against a local axum server; parsing of the documented response above, with and without the `result` envelope; `success:false` gives an error. Add one `#[ignore]` live test that calls the real Jev with `CF_ACCOUNT_ID` and `DECISION_API_KEY` from the environment and asserts triage returns a probability.
5. LLM and embeddings stay on `/compat` with `LLM_API_KEY` as Bearer (still supported). Do not change them.
6. Docs: docs/MODELS.md §2 wire format (now documented, remove the open item), §7 note that an API key replaces x402 for Cloudflare, ADR note (amend or supersede ADR 0029's wire-format line), agent/crates/merc-models/AGENTS.md if it mentions the format, docs/TESTING.md for the new tests.

Done when: `scripts/verify.sh` passes, the new tests pass, and no code path reads `/probs` or `"p"` from a Jev answer.

# Where you work
- Worktree: /mnt/Data/merc.worktrees/fix-79-jev-client-uses-a-guessed-wire-format (your current directory). Branch: fix/79-jev-client-uses-a-guessed-wire-format, created from origin/development.
- Read first: AGENTS.md, docs/AGENTS.md, docs/CONTRIBUTING.md, openspec/changes/m7-demo/proposal.md, openspec/changes/m7-demo/tasks.md and openspec/changes/m7-demo/specs/.
- Never touch other worktrees or branches. Never push to development or main. Never run gh pr merge.

# How you work (mandatory)
1. Plan: write a short plan (goal, files, tests, done criteria) before you change anything.
2. TDD: write the integration test(s) for the scenarios first, run them, see them fail; then implement until they pass; then refactor. (For pure documentation tasks, the test is the docs checks: typedoc validation, dependency-cruiser, markdown links, Mermaid syntax.)
3. Commits: the PR is one feature with 1 to 5 commits. Each commit is one coherent step that builds and passes its tests; put tests, docstrings and docs in the commit of the code they describe. Use Conventional Commits ("type(scope): summary"). No breaking change in one commit. Fix review findings with git commit --fixup <sha>; tf finish squashes them. Do not commit the prompt log or the tasks.md tick: tf finish puts them in one "chore(openspec): record task #N" commit. The git hooks add commit bullets; review them with git show.
4. Documentation: header docstring in every file you touch (purpose, imports, exports, functions), a docstring on every function/class/component/exported type, the module AGENTS.md, and docs/ when structure or behaviour changes. ADR in docs/adr/ for significant decisions.
5. Long commands (installs, builds, test suites): tf task <job> --wait -- <command>.
6. Finish: run "tf finish". It makes the record commit, rebases on development with autosquash, runs scripts/verify.sh, ticks the task, pushes and opens the PR. Fix whatever it reports and rerun it.
7. Report: tf report jevfix "<PR link and one-line summary>" when the PR is open, or "BLOCKED: <reason>" (and tf block 79 "<reason>") when you need a decision. Then wait: review feedback arrives as normal input.
8. Helpers: for a big, separate part of the task you may start a child agent with tf agent spawn <name> <claude|agy|opencode> "<task>" (at most max_depth 3 levels). Children report to you; stop each one with tf agent stop <name> when you have its result. Your own reports go to your parent. Ask before you make a taskboard: tf board request <change-id> "<reason>" (layer-1 agents only), then wait for the grant.

