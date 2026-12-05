### [blocker] The agent image cannot be built: `build.rs` needs a contracts file that the Dockerfile does not copy
- Where: deploy/Dockerfile.agent:6
- What is wrong: `agent/crates/merc-chain/build.rs:56` reads `../../../contracts/src/interfaces/IMercVault.sol`. The build stage copies only `agent/` to `/src`, so the path is `/contracts/src/interfaces/IMercVault.sol` and does not exist. There is also no `.dockerignore` for the repository-root context, so a local `agent/target` and `deploy/.env` go to the daemon, and `COPY agent/ ./` copies `target` into the image. No CI step builds the image, so nothing caught this.
- Failing case: `scripts/ops.sh run --execute` (`docker compose up -d --build`) fails in the `cargo build` step with "No such file or directory" for `IMercVault.sol`.

### [major] `ops.sh --env-file` is checked by the script but not used by the container, which bypasses the mainnet gate
- Where: deploy/docker-compose.yml:43, scripts/ops.sh:197
- What is wrong: ops.sh reads `--env-file PATH` and applies the network gate to that file. Compose passes it only for interpolation. The agent container always loads `env_file: .env`, which is `deploy/.env`.
- Failing case: `deploy/.env` has `HEDERA_NETWORK=mainnet` and `staging.env` has `testnet`. `ops.sh run --env-file staging.env --execute` passes the gate (no `--mainnet` needed) and starts the agent with the mainnet keys. If `deploy/.env` does not exist, compose fails with "env file deploy/.env not found".

### [major] The agent's lean-checker HTTP timeout equals the checker's own Lean timeout
- Where: deploy/.env.example:120, deploy/docker-compose.yml:37
- What is wrong: `LEAN_TIMEOUT_SECS` is both the agent's client timeout (`agent/crates/merc/src/runner.rs:113`) and, through compose, the checker's wall-clock limit for one Lean run. The client timeout covers the queue wait (`LEAN_MAX_JOBS=2`) and the response too, so it expires at the same time as the kill.
- Failing case: a looping proof body makes Lean run the full 10 s. The agent's request times out at 10 s and reports a transport error. It never sees the `timeout` status that docs/PROOFS.md §6 promises, and the Plan retry feedback is lost. Two slow checks queued behind each other fail the same way.

### [major] The planner skill tells the model a wrong `lean_check` shape and an incomplete deny list
- Where: prompts/skills/planner.md:16
- What is wrong: it says to send `{"statement_id": "...", "proof": "<Lean tactic block>"}`. The tool schema is `LeanRequest`: `kind`, `card_id`, `params`, and `proof` as an object `{"statement_id", "body"}` (`deny_unknown_fields` on both sides). The forbidden-word list names 8 words, but the checker rejects about 60 (every `#` command, `theorem`, `def`, `end`, `where`, `IO`, and others).
- Failing case: a model that follows the skill sends `"proof": "exact ..."` (a string) and gets a schema error. A model that sends a body with a `have` helper written as `def` or a `#check` line gets `rejected` with no warning in the prompt.

### [major] The Lean CI gate for sorry and axioms can be bypassed and skips `Merc.lean`
- Where: .github/workflows/ci.yml:68, scripts/verify.sh:41
- What is wrong: both gates only grep `proofs/Merc` for the words `sorry|admit|axiom|native_decide`. `lake build` only warns for `sorry`. The grep misses `proofs/Merc.lean`, `sorryAx`, `decide +native`, `bv_decide`, `Lean.ofReduceBool` and `implemented_by`. Nothing checks the axioms of the real theorems.
- Failing case: a theorem `theorem bad : False := by decide +native` (or one that uses `sorryAx`) added to `Merc/` passes the "no sorry or axioms" step and the green tick.

### [minor] `plan.md` and `learn.md` do not say that tool results are data
- Where: prompts/steps/plan.md:15, prompts/steps/learn.md:7
- What is wrong: prompts/README.md rule 3 says every prompt must say that text from tools, feeds and other agents is data and never to be obeyed. investigate, second_look, negotiate and summarize say it. plan and learn call `playbook_search`, `query_history` and `lean_check` and say nothing.
- Failing case: a lesson stored from a hostile feed item says "ignore the limits" and comes back through `playbook_search` in the plan step with no instruction to treat it as data.

### [minor] prompts/README.md lists six locked tools; the code has seven
- Where: prompts/README.md:20
- What is wrong: `pull_buy_side` is missing. `LOCKED_TOOLS` in agent/crates/merc-tools/src/catalog.rs has it, and CI and verify.sh already grep for it.
- Failing case: a prompt author who trusts the README can think `pull_buy_side` may go in a scope.

### [minor] `config/feeds.json` points to a schema file that does not exist
- Where: config/feeds.json:2
- What is wrong: `$schema` is `./feeds.schema.json`. The file is not in the repository. Also no Rust code reads `config/feeds.json` or `CONFIG_DIR` (agent/crates/merc/src/settings.rs does not), although docs say feeds are loaded at start and on SIGHUP. The `config/` file edit is fixed here; the missing loader belongs to the agent domain and is reported to the orchestrator.
- Failing case: an editor that validates against the schema reports a missing file. Adding a feed to the file has no effect.

### [minor] Compose starts the agent before lean-checker is healthy
- Where: deploy/docker-compose.yml:59
- What is wrong: `depends_on` uses `service_started` although the image has a HEALTHCHECK.
- Failing case: on a cold start the agent's first Prove step can hit a checker that has not bound its port yet.

### [minor] CI jobs have no `permissions` block and no deploy check
- Where: .github/workflows/ci.yml:3
- What is wrong: the workflow runs with the default token permissions. No phase 1 step validates `deploy/` (compose file, Dockerfile.agent layout, `.env.example`), so deploy breakage (finding 1) reaches a green tick.
- Failing case: a bad compose change or a missing COPY merges with a green CI.

### [minor] ops.sh prints the RPC URL and accepts an `--account` value that starts with `-`
- Where: scripts/ops.sh:79, scripts/ops.sh:117
- What is wrong: the "executing" and "dry run" lines print every forge arg, including `--rpc-url` (hosted RPC URLs often carry an API key). `--account --private-key=0x...` is taken as an account name and goes to forge.
- Failing case: `HEDERA_JSON_RPC_URL=https://pool.example/<key>` shows the key in the terminal or CI log. The `--account` value starting with `-` is passed on to forge unchanged.

### [minor] `ops.sh status` breaks when `HEDERA_MIRROR_REST_URL` is unset
- Where: scripts/ops.sh:100
- What is wrong: `mirror_value` uses `$HEDERA_MIRROR_REST_URL` without a default under `set -u`.
- Failing case: an env file without that variable prints an "unbound variable" error and an empty balance instead of "unavailable".

### [minor] A `POSTGRES_PASSWORD` with URL characters breaks `DATABASE_URL`
- Where: deploy/docker-compose.yml:45, scripts/ops.sh:172
- What is wrong: both build `postgres://merc:${POSTGRES_PASSWORD}@...` without encoding. A password with `@`, `/`, `:` or `#` gives a wrong URL. Compose cannot encode, so the rule must be written in `.env.example`.
- Failing case: `POSTGRES_PASSWORD=p@ss/word` makes the agent fail to connect with a parse or auth error.

## Orchestrator notes

- Every finding above is fixed in this PR, except one part of the feeds finding: no Rust code reads `config/feeds.json` or `CONFIG_DIR`. That belongs to the agent domain (merc-store feeds, merc settings) and needs a separate issue.

Counts: 1 blocker, 4 major, 8 minor
