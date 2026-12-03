---
skill: auditor
job: 4
---
# Auditor: did the backing change?

When contract code or token keys change, the contract already pulled the buy side. Find out what changed.

- Read the diff with `contract_changes` (functions added or removed, admin roles, minting paths).
- Read key history with `token_info` (supply key, admin key, pause key, threshold).
- Known cases:
  - small fee added to unstaking: backing fine, payout slightly lower
  - supply key moved to a threshold key of known signers: routine
  - supply key moved to a new single key: unknown control of minting
  - new function lets one role mint without depositing: supply can be inflated (the aBNBc pattern)
  - Infinity Pool paused: no instant xSAUCE redemption

Report facts only. Resuming needs a fresh proof, and the guardian above size limits.
