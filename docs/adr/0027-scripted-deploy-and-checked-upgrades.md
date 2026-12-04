# 0027. Scripted deploy and checked upgrades for MercVault

- Date: 2026-12-04
- Status: Accepted

## Context

- MercVault is a UUPS proxy with three external adapter libraries (ADR [0012](0012-mercvault-uups-foundry.md)). A deploy has to deploy the libraries, link them, deploy the proxy and initialize it in one go.
- The guardian alone can upgrade (ADR [0013](0013-roles-agent-guardian.md)). A bad upgrade can corrupt storage or brick the proxy.
- The OpenZeppelin upgrade validator rejects linked external libraries unless told to allow them.
- The validator checks only ERC-7201 structs declared in the contract tree. The MercVault layout lives in the `MercVaultStorage` library, so the validator cannot see it.

## Decision

- We deploy with Foundry scripts in `contracts/script/`: `Deploy.s.sol`, `Configure.s.sol` and `Upgrade.s.sol`. Forge deploys and links the adapter libraries in the same run.
- Scripts read settings from deploy/.env names and never read a private key. The signer comes from the forge flags.
- `initialize` runs in the proxy constructor, so nobody can front-run it.
- `Upgrade.s.sol` runs the OpenZeppelin validator with `unsafeAllow = "external-library-linking"`. The adapters hold no state and take no call target from user input.
- `test/unit/MercVault.Upgrade.t.sol` pins every field of `MercVaultStorage.Layout` to its slot and checks the pins before and after an upgrade. This is the storage layout check.

## Consequences

- One command deploys a working vault, and a unit test runs the same script against mocks.
- A reordered or resized storage field fails a unit test before it can reach an upgrade.
- The OpenZeppelin check needs Node, the npm registry and a clean build (one build-info file). Its unit test skips on a stale local build. In CI (`CI` set) it fails instead of skipping.
- We review library changes by hand, because the validator does not inspect linked libraries.
- The validator does not compare the new code with the deployed version. The slot pins carry that check, so a reviewer must reject a change that edits a pin together with a field.
- A new storage field needs a new pin in the upgrade test.
