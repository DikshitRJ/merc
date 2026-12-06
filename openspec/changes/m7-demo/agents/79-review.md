---
issue: 79
reviewer: gemini-reviewer
---

# Review prompt for PR #80

Review PR #80 in /mnt/Data/merc (branch fix/79-jev-client-uses-a-guessed-wire-format, worktree /mnt/Data/merc.worktrees/fix-79-jev-client-uses-a-guessed-wire-format). Diff: git -C <worktree> diff origin/development...HEAD. Issue #79 (gh issue view 79) has the spec.

Goal: JevClient (agent/crates/merc-models/src/jev.rs) must match the documented Cloudflare REST API for typesafe/jev: POST {base}/ai/run, Bearer token, body {model, input:{state, questions}}, answers {type:"noul", noul}, {type:"choice", probabilities:{...}}, {type:"score", probabilities:{"0":..}}, bare or inside the v4 envelope {success, errors, result}. Settings in agent/crates/merc/src/models.rs: DECISION_API_KEY falls back to LLM_API_KEY, CF_GATEWAY_ID is sent as cf-aig-gateway-id, default path /ai/run.

Check: correctness of parsing (including edge cases: errors present but success true, result null, missing urgency), that no float is used for probabilities, that API keys never reach Debug/error text, and that docs match the code. Report only blockers and majors (hackathon pace; skip minors and style). Output a short verdict line APPROVE or CHANGES, then the findings with file:line.
