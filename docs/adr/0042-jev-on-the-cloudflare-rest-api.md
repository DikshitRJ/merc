# 0042. Jev runs on the Cloudflare REST API with an API token

Date: 2026-12-06

Status: Accepted

## Context

ADR 0029 built `JevClient` on a guessed wire format: `POST {gateway}/decide` with `{model, state, questions}`, answers in `p` and `probs`, paid only with x402. Cloudflare now documents Jev (issue 79). The real request goes to `/client/v4/accounts/{id}/ai/run` with a Bearer token and `{model, input: {state, questions}}`. Answers hold `noul` and `probabilities`. With the old client every Triage call failed, so the agent never traded.

## Decision

- `DECISION_BASE_URL` defaults to `https://api.cloudflare.com/client/v4/accounts/${CF_ACCOUNT_ID}` and `DECISION_PATH` to `/ai/run`.
- The decision gateway sends `DECISION_API_KEY` as a Bearer token. An empty value falls back to `LLM_API_KEY`. `CF_GATEWAY_ID` goes out as `cf-aig-gateway-id`, so calls show in the gateway logs.
- `JevClient` reads `noul` answers from `noul`, and `choice` and `score` answers from `probabilities`. It accepts the bare answer and the v4 envelope. It no longer reads the old `p` and `probs` shapes.
- `Gateway::with_header` adds a fixed header to every request.
- The LLM and embeddings stay on the gateway `/compat` endpoint with `LLM_API_KEY`.

## Consequences

- Cloudflare bills Jev from Unified Billing credits. x402 stays wired but pays nothing while a token is set.
- This supersedes the wire-format line of ADR 0029. The rest of ADR 0029 stands.
- `jev_answers_on_cloudflare` (ignored) checks the live API with a real token.
- `DECISION_API=typesafe` sends TypeSafe's flat body instead (issue 83). Ollama serves the local Laya model that way, so tests run with no Cloudflare credits.
