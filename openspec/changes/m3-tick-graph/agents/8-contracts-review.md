---
name: contracts-review
parent: contracts
depth: 2
agent: claude
started: 2026-12-04 22:27:04
---

# Prompt log for contracts-review (child of contracts)

## 2026-12-04 22:27:04 - initial prompt (contracts -> contracts-review)

Read-only code review of branch feat/8-vault-deployment-scripts-and-invariant in /mnt/Data/merc.worktrees/feat-8-vault-deployment-scripts-and-invariant. Do not edit files, commit or push.
Scope: git diff origin/development...HEAD (3 commits): contracts/script/{MercScript,Deploy,Configure,Upgrade}.s.sol, contracts/test/invariant/{Handler.sol,MercVault.invariant.t.sol}, contracts/test/unit/MercVault.{Deploy,Upgrade}.t.sol, contracts/test/mocks/MercVaultNext.sol, docs/contracts/MercVault.md section 9 and 10, docs/adr/0025, docs/TESTING.md section 3, deploy/.env.example.
Context: MercVault is a UUPS proxy (src/MercVault.sol) with ERC-7201 storage in src/MercVaultStorage.sol and external adapter libraries. Spec: openspec/changes/m3-tick-graph/specs/vault-deployment/spec.md. Rules: docs/CONTRIBUTING.md sections 5, 6 and 12.
Look for: correctness bugs in the scripts (env parsing, unit conversion of HBAR limits x1e8, signer handling, broadcast), wrong slot math in the Upgrade test pins, invariants that are vacuous or wrong, security problems (keys read from env, unsafe defaults), and doc statements that do not match the code. You may run: cd contracts && ~/.config/.foundry/bin/forge test --no-match-path 'test/fork/**'.
Write findings (file:line, problem, concrete failure scenario, severity) to /tmp/claude-1000/s/678458075278/scratchpad/review-8.md, then report: tf report contracts-review 'done: <n> findings, see /tmp/claude-1000/s/678458075278/scratchpad/review-8.md'.

## 2026-12-04 22:29:44 - message (contracts-review -> contracts)

done: 12 findings, see /tmp/claude-1000/s/678458075278/scratchpad/review-8.md
