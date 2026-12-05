# contracts/

MercVault: the Hedera smart contract that holds Merc's funds and enforces its limits. Foundry project.

## Public interface
- `src/interfaces/IMercVault.sol` is the ABI source of truth. Reference: [docs/contracts/ABI.md](../docs/contracts/ABI.md).

## Structure
- `src/MercVault.sol`, `src/MercVaultStorage.sol`: UUPS implementation and ERC-7201 storage.
- `src/adapters/`: Stader (rate, stake, unStake, withdraw), Infinity Pool (ratio, enter, leave), SaucerSwap V2 as external linked libraries.
- `src/libraries/`: FixedPoint, RangeMath, HederaTokens, HederaSchedule, Nav (pure NAV math) and Pooling (external library: share token, deposit, withdraw queue, NAV, settle, snapshot, wind-down, watchdog checks).
- `src/testnet/`: `TestnetStader.sol`, the Stader stand-in for Hedera testnet (own HTS HBARX token, settable R and delay). Testnet only: never a vault dependency and never deployed on mainnet ([ADR 0037](../docs/adr/0037-testnet-stand-ins.md)).
- `script/`: `TestnetSetup.s.sol` (three steps: Stader stand-in, HBARX/WHBAR pool and position, `.env` lines), `TestnetSell.s.sol` (demo seller) and `TestnetBase.sol`. They refuse any chain but 296 and send every system-contract call as a low-level call, because forge runs a script on a local EVM where HTS has no code. `Deploy.s.sol` (libraries and implementation, and the proxy creation code that `ops.sh` sends with `cast send --create`), `Configure.s.sol` (plans the token, share token, heartbeat and watchdog calls; `ops.sh` sends them with `cast send`, [ADR 0039](../docs/adr/0039-hts-calls-go-out-with-cast.md)), `Upgrade.s.sol`, and `MercScript.sol` (env helpers). Steps and env names: [MercVault.md §9](../docs/contracts/MercVault.md#9-deployment).
- `test/unit`: goldens from TOOLS.md, library tests, and vault suites on `test/utils/VaultTestBase.sol`. `MercVault.Rfq.t.sol` covers `fillQuote` and the EIP-712 vector. `MercVault.Hedging.t.sol` covers `mintAtValue`, `redeem` and `completeWithdrawal`. `MercVault.Pooling.t.sol` covers the share token, `deposit`, `requestWithdraw` and NAV. `MercVault.Books.t.sol` covers `settle`, `snapshot`, `windDown` and the NAV limits. `Nav.t.sol` covers the pure math.
- `test/unit/TestnetStader.t.sol` and `TestnetStader.Vault.t.sol` cover the stand-in on the mock HTS and one vault redeem through it. `TestnetScripts.t.sol` covers the testnet scripts with call recorders (`mocks/MockCallRecorder.sol`) etched at the SaucerSwap testnet addresses.
- `test/mocks`: HTS (with a share token and KYC table) and HSS mocks (etched at 0x167 and 0x16b), Stader and Infinity Pool (they mint, burn and pay), V2 pool and position manager. The mock pool returns the real tick in `slot0`. The mock position manager behaves like the real one: it refuses a one-sided mint that holds the pool tick (`no liquidity`), so register each pool with `setPool`. It also wants the HBAR mint fee (`MF` when short, priced through `MockExchangeRate` etched at 0x168 by `VaultTestBase`), and it has `multicall` and `refundETH` ([ADR 0040](../docs/adr/0040-bands-stay-on-one-side-of-the-pool-price.md)).
- `test/fork`: few, deterministic checks against Hedera mainnet. `SaucerBand.fork.t.sol` runs a probe contract as an `eth_call` creation with HBAR attached: it wraps HBAR, associates the tokens and sends `multicall([mint, refundETH])` for a WHBAR-only band to the real position manager. The simulation cannot show a full mint: it ends with `INVALID_NFT_ID` at the move of the new LP NFT ([TESTING.md](../docs/TESTING.md)). System contract and Stader answers come from `eth_call` through the relay, because a Foundry fork cannot run 0x16b and reads native balances in weibars.
- Pool rules from the PR 31 review ([ADR 0033](../docs/adr/0033-dead-shares-and-entry-shares.md)): the first deposit leaves `DEAD_SHARES` in the vault, the entry price covers `entryShares` only, and a request that cannot pay or return shares goes to the end of the queue.
- `test/invariant`: `Handler.sol` and `MercVault.invariant.t.sol` (roles, limits, band sides, value stays in the vault). `PoolingHandler.sol` and `MercVault.Pooling.invariant.t.sol` cover NAV: no HBAR appears or vanishes, shares never claim more than NAV, the price falls only after a loss.

## Rules
- Full NatSpec on every public item ([CONTRIBUTING.md §6](../docs/CONTRIBUTING.md#6-natspec-standard)).
- Every SaucerSwap `mint` needs an HBAR fee. `SaucerMintFee` (internal library) prices it: factory `mintFee()` in tinycents through the exchange rate system contract 0x168, plus a 2% margin. `placeBand` sends it with `multicall([mint, refundETH])` and keeps the vault above it (`SaucerV2AdapterNoHbarForFee`). Do not send a mint without the fee: the real manager reverts with `MF` ([ADR 0041](../docs/adr/0041-mint-fee-in-hbar.md)).
- `placeBand` refuses a band that holds the pool tick (`SaucerV2AdapterBandCrossesPrice`). Do not remove that check: the real position manager reverts without a clear reason.
- Custom errors only. Events for every state change. CEI and reentrancy guard.
- Check every HTS (0x167) and schedule service (0x16b) response code.
- A script never sends a call that reaches 0x167 or 0x16b through forge: forge runs it on a local EVM where they have no code. The script prints the call and `ops.sh` sends it with `cast send` (ADR 0039). `MercVault.Deploy.t.sol` runs each forge phase with nothing at those addresses.
- Storage only grows; never reorder. A new `Layout` field gets a slot pin in `test/unit/MercVault.Upgrade.t.sol`. Keep each contract under 24 KB.
- The vault holds native HBAR: it pays HBARX sellers and stakes with it. Keep `receive()`.
- The RFQ digest follows ABI.md §3. A change to the domain or the Quote type needs a new vector in `openspec/changes/m5-rfq-and-hedge/agents/eip712-quote-vector.json`.
- Pooling, books and the watchdog checks are in the `Pooling` library, called by DELEGATECALL. Library functions cannot be payable, so the vault passes `msg.sender` and `msg.value` as arguments. A new vault feature goes into a library first: MercVault has about 0.7 KB of room.
- `settle` moves the daily loss basis, so the agent may call it only when the scheduled run is due (`SettleNotDue`). The guardian and the vault may call it at any time. The four bps limits may not exceed 10,000 (`LimitOutOfRange`).
- NAV uses the issuer rates (never a pool price) and a SAUCE tick average. Every value rounds down.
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
[MercVault.md](../docs/contracts/MercVault.md), ADRs [0012](../docs/adr/0012-mercvault-uups-foundry.md), [0013](../docs/adr/0013-roles-agent-guardian.md), [0014](../docs/adr/0014-hedera-schedules.md), [0016](../docs/adr/0016-saucerswap-v2-bands.md), [0027](../docs/adr/0027-scripted-deploy-and-checked-upgrades.md), [0031](../docs/adr/0031-pooling-nav-and-settle.md), [0037](../docs/adr/0037-testnet-stand-ins.md), [0039](../docs/adr/0039-hts-calls-go-out-with-cast.md), [0041](../docs/adr/0041-mint-fee-in-hbar.md).
