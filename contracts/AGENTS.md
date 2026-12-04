# contracts/

MercVault: the Hedera smart contract that holds Merc's funds and enforces its limits. Foundry project.

## Public interface
- `src/interfaces/IMercVault.sol` is the ABI source of truth. Reference: [docs/contracts/ABI.md](../docs/contracts/ABI.md).

## Structure
- `src/MercVault.sol`, `src/MercVaultStorage.sol`: UUPS implementation and ERC-7201 storage.
- `src/adapters/`: Stader, Infinity Pool, SaucerSwap V2 as external linked libraries.
- `src/libraries/`: FixedPoint, RangeMath, HederaTokens, HederaSchedule, Nav.
- `script/`: `Deploy.s.sol` (libraries, implementation, proxy), `Configure.s.sol` (tokens, first heartbeat and watchdog), `Upgrade.s.sol`, and `MercScript.sol` (env helpers). Steps and env names: [MercVault.md §9](../docs/contracts/MercVault.md#9-deployment).
- `test/unit`: goldens from TOOLS.md, library tests, and vault suites on `test/utils/VaultTestBase.sol`.
- `test/mocks`: HTS and HSS mocks (etched at 0x167 and 0x16b), Stader, Infinity Pool, V2 pool and position manager.
- `test/fork`: few, deterministic checks against Hedera mainnet. System contract and Stader answers come from `eth_call` through the relay, because a Foundry fork cannot run 0x16b and reads native balances in weibars.
- `test/invariant`: `Handler.sol` and `MercVault.invariant.t.sol` (roles, limits, band sides, value stays in the vault). Nonce, inventory and NAV invariants arrive with M5 and M6.

## Rules
- Full NatSpec on every public item ([CONTRIBUTING.md §6](../docs/CONTRIBUTING.md#6-natspec-standard)).
- Custom errors only. Events for every state change. CEI and reentrancy guard.
- Check every HTS (0x167) and schedule service (0x16b) response code.
- Storage only grows; never reorder. A new `Layout` field gets a slot pin in `test/unit/MercVault.Upgrade.t.sol`. Keep each contract under 24 KB.
- Later-milestone functions revert with `NotImplemented()`, declared in `MercVault`, not in the interface.
- solhint `use-natspec` checks internal and private functions too, so they carry `@notice`.
- Interface change → regenerate the ABI.md tables in the same PR.

## Test
```bash
forge test --no-match-path 'test/fork/**'
forge test --match-path 'test/fork/**' --fork-url https://mainnet.hashio.io/api
forge clean && forge build && forge test --mt test_validate_ozUpgradeSafety   # OZ check needs one build-info file
forge fmt --check && forge build --sizes && npx --yes solhint@6 --quiet 'src/**/*.sol'
```

## Links
[MercVault.md](../docs/contracts/MercVault.md), ADRs [0012](../docs/adr/0012-mercvault-uups-foundry.md), [0013](../docs/adr/0013-roles-agent-guardian.md), [0014](../docs/adr/0014-hedera-schedules.md), [0016](../docs/adr/0016-saucerswap-v2-bands.md), [0027](../docs/adr/0027-scripted-deploy-and-checked-upgrades.md).
