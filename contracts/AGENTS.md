# contracts/

MercVault: the Hedera smart contract that holds Merc's funds and enforces its limits. Foundry project.

## Public interface
- `src/interfaces/IMercVault.sol` is the ABI source of truth. Reference: [docs/contracts/ABI.md](../docs/contracts/ABI.md).

## Structure
- `src/MercVault.sol`, `src/MercVaultStorage.sol`: UUPS implementation and ERC-7201 storage.
- `src/adapters/`: Stader, Infinity Pool, SaucerSwap V2 as external linked libraries.
- `src/libraries/`: FixedPoint, RangeMath, HederaTokens, HederaSchedule, Nav.
- `script/`: Deploy, Upgrade, Configure.
- `test/unit`, `test/fork`, `test/invariant`, `test/mocks`.

## Rules
- Full NatSpec on every public item ([CONTRIBUTING.md §6](../docs/CONTRIBUTING.md#6-natspec-standard)).
- Custom errors only. Events for every state change. CEI and reentrancy guard.
- Check every HTS (0x167) and schedule service (0x16b) response code.
- Storage only grows; never reorder. Keep each contract under 24 KB.
- Interface change → regenerate the ABI.md tables in the same PR.

## Test
```bash
forge test --no-match-path 'test/fork/*'
forge test --match-path 'test/fork/*' --fork-url https://mainnet.hashio.io/api
```

## Links
[MercVault.md](../docs/contracts/MercVault.md), ADRs [0012](../docs/adr/0012-mercvault-uups-foundry.md), [0013](../docs/adr/0013-roles-agent-guardian.md), [0014](../docs/adr/0014-hedera-schedules.md), [0016](../docs/adr/0016-saucerswap-v2-bands.md).
