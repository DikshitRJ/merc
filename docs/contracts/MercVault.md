# MercVault (Hedera Smart Contract Service)

MercVault holds all Merc money and enforces every rule, so a bad agent decision cannot drain funds.

- Language: Solidity 0.8.30, `evm_version = cancun`, Foundry.
- Network: Hedera Smart Contract Service (HSCS), an EVM that also exposes Hedera system contracts (tokens, schedules).
- Upgradeable: UUPS proxy (OpenZeppelin v5.7), upgraded by the guardian.
- Interface: `contracts/src/interfaces/IMercVault.sol`. Function-level reference: [ABI.md](ABI.md).
- Concepts for beginners: [IDEA.md §18 to §20](../IDEA.md#18-system-design).
- Build status: M1, M5 and M6 build roles, limits, token config, quoting, safety, RFQ settlement, hedging, pooling (mHBAR), NAV, settle, snapshot and wind-down. Pooling, books, wind-down and the watchdog checks live in the linked library `Pooling`, because the vault is close to the 24,576 byte limit.

---

## 1. What it does

```mermaid
flowchart TB
    subgraph V["MercVault (proxy → implementation)"]
      Q["Quoting<br/>setBands, pullBuySide, recenter"]
      R["RFQ<br/>fillQuote"]
      H["Hedging<br/>mintAtValue, redeem, completeWithdrawal"]
      S["Safety<br/>watchdog, heartbeat, resume,<br/>emergencyStop, windDown"]
      P["Pooling<br/>deposit, requestWithdraw, nav, sharePrice"]
      B["Books<br/>settle, snapshot"]
    end
    Q --> SAU["SaucerV2Adapter → SaucerSwap V2<br/>position NFTs held by the vault"]
    H --> STA["StaderAdapter → Stader<br/>stake, unStake, withdraw"]
    H --> INF["InfinityPoolAdapter → Infinity Pool<br/>enter, leave"]
    P --> HTS["HTS 0x167<br/>mHBAR mint, burn, KYC"]
    S --> HSS["Schedule service 0x16b<br/>scheduleCall, deleteSchedule"]
    B --> HSS
```

The vault owns everything:
- all HBAR, WHBAR, HBARX, SAUCE and xSAUCE,
- every SaucerSwap V2 position NFT (the bands),
- every pending Stader withdrawal.

Depositors hold only mHBAR shares. Their value follows NAV: up with profit, down with loss.

---

## 2. Roles

| Action | Agent (`AGENT_ROLE`) | Guardian (`GUARDIAN_ROLE`) | Vault itself (scheduled) | Anyone |
|---|---|---|---|---|
| `setBands` | yes (≤ `guardianAbove`) | yes, any size (directly or through a guardian-signed schedule) | | |
| `pullBuySide` | yes | yes | yes (watchdog, dead man's switch) | |
| `recenter` | yes | | yes (daily) | |
| `fillQuote` | | | | yes, if `msg.sender == quote.seller` and the quote is signed by the agent |
| `mintAtValue`, `redeem` | yes | | | |
| `completeWithdrawal` | | | yes (scheduled) | yes, after `readyAt` |
| `watchdog` | | | yes (every `watchdogInterval`) | yes |
| `heartbeat` | yes | | | |
| `resume` | yes (≤ `guardianAbove`) | yes | | |
| `emergencyStop`, `setLimits`, `setTokenConfig` | | yes | | |
| `windDown` | | yes | yes (NAV < floor) | |
| `deposit`, `requestWithdraw` | | | | yes (KYC on mHBAR, under cap) |
| `settle` | yes, when the scheduled run is due | yes | yes (daily) | |
| `snapshot` | yes | yes | yes (daily) | |
| `upgradeToAndCall` | | yes | | |
| withdraw funds to an address | never | only via `windDown` payouts to holders | | |

- Agent key: the Merc agent's ECDSA account. It trades but cannot withdraw.
- Guardian key: one human ECDSA EOA (hackathon choice, no timelock). It can pause, change limits and upgrade.
- "Vault itself" means a call scheduled by the vault through the Hedera Schedule Service; `msg.sender` is the vault's own address.

---

## 3. Contract layout

```text
contracts/src/
├── MercVault.sol                    UUPS implementation: roles, limits, quoting, RFQ, safety, pooling, books
├── MercVaultStorage.sol             ERC-7201 namespaced storage struct (merc.storage.MercVault)
├── interfaces/
│   ├── IMercVault.sol               public interface (the ABI source of truth)
│   ├── IStader.sol                  stake(), getExchangeRate(), unStake(amount), withdraw(index)
│   ├── IInfinityPool.sol            enter(uint256), leave(uint256)
│   ├── ISaucerV2Pool.sol            token0(), token1(), fee(), tickSpacing(), slot0()
│   ├── INonfungiblePositionManager.sol  mint, positions, decreaseLiquidity, collect, burn
│   ├── IHederaTokenService.sol      HTS system contract at 0x167: associateToken, getTokenKey
│   └── IHederaScheduleService.sol   HSS system contract at 0x16b (HIP-1215): scheduleCall, deleteSchedule, hasScheduleCapacity
├── adapters/                        external libraries, linked (run in the vault's context)
│   ├── StaderAdapter.sol            rate(), tryRate(), stake(), unStake(), withdraw()
│   ├── InfinityPoolAdapter.sol      ratio(), tryRatio(), enter(), leave()
│   └── SaucerV2Adapter.sol          placeBand(), removeBand(), tryRemoveBand(), matchesPool(), tryPoolPrice() (M1); tryTwapPrice(), tryPositionAmounts(), tryCollectFees() (M6)
└── libraries/                       internal libraries
    ├── FixedPoint.sol               PRICE_SCALE = 1e8, mulDiv with rounding direction, isqrt
    ├── RangeMath.sol                price ↔ tick, band ticks, average fill (matches merc-math)
    ├── HederaTokens.sol             associate, token-key hash (M1); create, mint and burn mHBAR, KYC check (M6); checks response codes
    ├── HederaSchedule.sol           scheduleCall / deleteSchedule wrappers with capacity retry
    └── Nav.sol                      pure math: share price, shares, entry price, fee, daily loss, band amounts (M6)
    └── Pooling.sol                  external library: share token, deposit, withdraw queue, NAV, settle, snapshot, wind-down, watchdog checks (M6)
```

- Adapters are external libraries so the vault stays under Hedera's 24 KB contract size limit while funds never leave the vault.
- `forge build --sizes` runs in CI and fails above 24,576 bytes.
- OpenZeppelin upgrade validation flags linked libraries; they are allowed with `unsafeAllow: external-library-linking`, because adapters hold no state.

---

## 4. State

One ERC-7201 struct at `keccak256(abi.encode(uint256(keccak256("merc.storage.MercVault")) - 1)) & ~bytes32(uint256(0xff))`.

| Field | Type | Meaning |
|---|---|---|
| `limits` | `Limits` | risk limits (guardian) |
| `tokens` | `mapping(address => TokenConfig)` | quoted tokens |
| `bands` | `mapping(address => BandState)` | buy and sell bands, position NFT ids |
| `buyPaused` | `mapping(address => bool)` | set by pulls and trips, cleared by `resume` |
| `lastRate` | `mapping(address => uint256)` | last recorded R or rho (watchdog: never falls) |
| `watched` | `mapping(address => bytes32)` | code hashes and token-key hashes the watchdog compares |
| `nonceUsed` | `mapping(uint64 => bool)` | RFQ nonces |
| `withdrawals` | `mapping(uint256 => Withdrawal)` | pending Stader unstakes |
| `withdrawQueue` | `WithdrawRequest[]` | mHBAR redemption requests until the next settle |
| `entryPrice` | `mapping(address => uint256)` | each holder's weighted entry share price (fee basis) |
| `shareToken` | `address` | mHBAR HTS token |
| `lastHeartbeat`, `switchSchedule`, `switchDeadline` | `uint64`, `address`, `uint64` | dead man's switch |
| `watchdogSchedule`, `settleSchedule` | `address` | pending self-calls |
| `day`, `dayStartNav` | `uint256` | settle counter and daily loss basis |
| `stopped`, `windingDown` | `bool` | global states |
| `tokenList` | `address[]` | every configured token, for loops (appended in M1) |
| `positionManager`, `positionNft` | `address` | SaucerSwap V2 position manager and its HTS NFT token (appended in M1) |
| `watchdogDeadline` | `uint64` | second of the pending watchdog run; no new run is scheduled before it (appended in M1) |
| `withdrawalCount` | `uint64` | number of Stader unstakes started; the last withdrawal id (appended in M5) |
| `lockedShares` | `mapping(address => uint256)` | mHBAR each holder has locked in the queue (appended in M6) |
| `pendingTokens` | `mapping(address => uint256)` | token amount unstaked and not yet collected, valued in NAV (appended in M6) |
| `saucePool`, `sauceToken` | `address` | SAUCE/WHBAR V2 pool and the SAUCE token it prices (appended in M6) |
| `settleDeadline` | `uint64` | second of the pending scheduled settle (appended in M6) |
| `queueHead` | `uint256` | index of the first unpaid request in `withdrawQueue` (appended in M6) |
| `entryShares` | `mapping(address => uint256)` | shares each holder bought by deposit and still holds; `entryPrice` covers only these; a deposit cuts it to the balance plus locked shares first (appended last, after the PR 31 review) |

---

## 5. Lifecycles

### Band

```mermaid
stateDiagram-v2
    [*] --> Empty
    Empty --> Live: setBands (agent, proofHash)
    Live --> Live: setBands / recenter
    Live --> Pulled: pullBuySide (agent, guardian, watchdog, switch)
    Pulled --> Live: resume (fresh proof) + setBands
    Live --> Empty: setBands with amount 0
    Pulled --> Stopped: emergencyStop / windDown
    Live --> Stopped: emergencyStop / windDown
    Stopped --> [*]
```

- Pulling affects the buy side only. The sell side needs no judgment and keeps running unless the vault is stopped.

### HBARX withdrawal

```mermaid
stateDiagram-v2
    [*] --> Requested: redeem() → Stader unStake, scheduleCall(completeWithdrawal, readyAt + buffer)
    Requested --> Ready: Stader unbonding done (about 24 h)
    Ready --> Done: completeWithdrawal() (scheduled or anyone)
    Done --> [*]
```

- Stader pays `amount × min(R at unstake, R at finalize)`.

### mHBAR share

```mermaid
stateDiagram-v2
    [*] --> Held: deposit() mints at π
    Held --> Queued: requestWithdraw(shares) locks shares
    Queued --> Paid: settle() pays shares × π − fee, burns shares
    Paid --> [*]
```

---

## 6. Rules each function enforces

| Function | Checks |
|---|---|
| `setBands` | token enabled; not stopped; `buy.lower < buy.upper`; `buy.upper + minMargin ≤ rate`; `sell.lower > rate`; buy amount 0 if `buyPaused`; size ≤ `guardianAbove` unless called through a guardian-signed schedule. Size is `buy.amount + sell.amount × rate / 1e8`, with the sell value rounded up in underlying base units. This is exact for HBARX only. The inventory limit is not checked here: the watchdog checks it and pulls the buy side |
| `fillQuote` | vault live; `msg.sender == seller`; `block.timestamp ≤ expiry`; nonce unused; amount > 0; `price ≤ bound`; token enabled, buy side not paused; `bound + minMargin ≤ rate`; ECDSA signer has `AGENT_ROLE`; size ≤ `guardianAbove`; then mark nonce, pull token in, pay `amount × price / 1e8` out (native HBAR for HBARX, SAUCE for xSAUCE). Then NAV checks: inventory after the fill ≤ `inventoryNavBps` × NAV (`InventoryCapExceeded`), and the loss since the settle period began ≤ `dailyLossBps` (`DailyLossExceeded`). NAV that cannot be read reverts with `NavUnavailable` |
| `mintAtValue` | agent; amount > 0; size ≤ `guardianAbove`; uses the issuer only (never the pool) |
| `redeem` | agent; amount > 0; size ≤ `guardianAbove`; xSAUCE pays at once; HBARX unstakes and schedules `completeWithdrawal`, and reverts if it cannot schedule |
| `completeWithdrawal` | known id, not done, `now ≥ readyAt`; anyone may call; collects the HBAR from Stader |
| `watchdog` | see invariants below; on failure: pull buy sides, set `buyPaused`, emit `WatchdogTripped(reasons)`; schedules the next run while the vault is live (not after a stop or during wind-down) |
| `heartbeat` | agent; not stopped; deletes the old switch while it may still be pending (`now ≤ deadline`), where codes 201, 212 and 213 mean it is already gone; schedules `pullBuySide(address(0))` at `now + deadManDelay` |
| `resume` | watchdog passes now, else `InvariantsBroken(reasons)`; agent if buy size ≤ `guardianAbove`, else guardian |
| `createShareToken` | guardian; no share token yet; HBAR sent for the HTS fee |
| `setSauceOracle` | guardian; the 30 minute tick average of the pool is readable |
| `deposit` | not stopped or winding down; amount > 0; share token exists; depositor has KYC on mHBAR (HTS `isKyc`); NAV readable; shares > 0; `supply × price + deposit ≤ depositCap` (a cap of 0 blocks deposits); mints `d × N / NAV` rounded down (1:1 for the first deposit, which must be at least 1 HBAR and leaves 1,000,000 share units, `DEAD_SHARES`, in the vault for good, so the supply never returns to zero; error `DepositTooSmall`); records the weighted entry price over the shares the depositor bought and still holds (balance plus locked shares); starts the loss basis at the first deposit and adds the deposit to it later; schedules the first settle |
| `requestWithdraw` | amount > 0; share token exists; the holder approved the vault; moves the shares into the vault and queues the request. Allowed after a stop and in wind-down. The shares stay in the supply, so they stay in the share price until settle burns them |
| `settle` | agent (only when the scheduled run is due, else `SettleNotDue`, because a settle resets the loss basis), guardian or the vault. Collects the fees of the band positions into the vault (the positions stay open). Takes the share price once, from NAV. Pays up to 20 requests in order from `queueHead` at `shares × price` minus `performanceFeeBps` of `shares × (price − entry)` when the price is above the holder's entry price. Stops at the first request that the vault's HBAR cannot pay. A holder that refuses HBAR gets the shares back. If the share transfer fails too (for example the holder lost KYC), the request moves to the end of the queue and the shares stay locked until a later settle succeeds. Burns the paid shares once. Sets the loss basis to the new NAV, increments the day, emits `Settled` and `Snapshot`, starts the wind-down if NAV < `windDownFloor`, and schedules the next settle unless one is pending or the wind-down is done. If NAV cannot be read, it only emits the snapshot and schedules |
| `snapshot` | agent, guardian or the vault. Emits `Snapshot` |
| `windDown` | guardian or the vault. Once. Removes every band, pauses buying, unstakes or redeems all HBARX and xSAUCE (best effort), blocks deposits and quoting. `settle` and `requestWithdraw` still work |

### Watchdog invariants

| Bit | Name | Trips when |
|---|---|---|
| `1 << 0` | `REASON_RATE_FELL` | Stader R now < last recorded R |
| `1 << 1` | `REASON_RATIO_FELL` | Infinity Pool rho now < last recorded rho |
| `1 << 2` | `REASON_KEYS_CHANGED` | an HBARX/xSAUCE token key, or its deleted or paused flag, changed (HTS `getTokenKey` for 7 key types, and `getTokenInfo`) |
| `1 << 3` | `REASON_CODE_CHANGED` | `extcodehash` of Stader, Infinity Pool or a watched pool changed |
| `1 << 4` | `REASON_POOL_DISCOUNT` | pool price more than `maxPoolDiscountBps` below the rate |
| `1 << 5` | `REASON_HEARTBEAT_STALE` | `now − lastHeartbeat > heartbeatTimeout` |
| `1 << 6` | `REASON_INVENTORY` | inventory > `inventoryNavBps` × NAV, or NAV cannot be read |
| `1 << 7` | `REASON_DAILY_LOSS` | NAV dropped more than `dailyLossBps` below `dayStartNav`. Needs a basis: the first deposit or settle sets it |

- A rate that cannot be read counts as a fall. A pool that cannot be read counts as a discount.
- The pool price rounds down and the discount floor rounds up, so the check trips early.
- The watchdog records the new R and rho after each run. If scheduling the next run fails, it emits `SystemCallFailed(0x16b, code)` and keeps the pull.
- A pull never reverts. If a position cannot be removed, buying still pauses and the position id stays for a retry.
- New R, rho and watchdog schedules emit no event. R and rho can only rise without a trip, and a fall emits `WatchdogTripped`; `rateOf` gives the current value. Each watchdog schedule is a ScheduleCreate record of the vault on the mirror node, and a failure emits `SystemCallFailed`. Events here would cost gas on every run and add nothing that an observer cannot read.

### NAV and share price

- NAV in HBAR base units = native HBAR + WHBAR + HBARX × R + pending HBARX × R + (SAUCE + xSAUCE × rho) × SAUCE price + band positions.
- R and rho come from the issuers (Stader, Infinity Pool), never from a pool. The SAUCE price is the 30 minute tick average of the SAUCE/WHBAR pool (`setSauceOracle`).
- A band position holds token and underlying in the split that its liquidity and the pool's spot price give. The token part counts at its redemption value. A trade against a band can only raise NAV, because bands buy below and sell above that value.
- Inventory is the value of HBARX and xSAUCE, held and inside bands. Pending Stader claims are not inventory.
- Every value rounds down. Share price = NAV × 1e8 / supply, rounded down, and 1.00 while no share exists.
- `NavUnavailable`: a rate, a position or the SAUCE price cannot be read. With no SAUCE or xSAUCE held, the SAUCE oracle is not needed.
- Fee at settle = `performanceFeeBps` × shares × (price − entry) / 1e8 / 1e4, for price above entry. Entry price is the weighted average of the prices paid. It applies to the holder's `entryShares` only. Other shares in a request pay the fee from 1.00. Entry 0 counts as 1.00.

---

## 7. Hedera specifics

| Topic | Rule |
|---|---|
| HBAR units | Inside the EVM, `msg.value` and balances are tinybars (8 decimals). Through the JSON-RPC relay, clients send weibars (×1e10). Never mix them. A Foundry fork also reports native balances in weibars, so Stader R on a fork reads 1e10 times too high (fork test `test_rateOnForkIsInflatedByWeibars`). Never trust R from a fork |
| Token association | The vault must be associated with HBARX, xSAUCE, SAUCE, WHBAR and mHBAR before it can hold them. `setTokenConfig` associates the token and its underlying through HTS (`associateToken`). `initialize` associates the V2 position NFT token. `TOKEN_ALREADY_ASSOCIATED` (194) counts as done. Recent mainnet contracts have no free automatic associations, so the vault associates explicitly. Sellers and depositors must associate too |
| HTS calls | Go through `HederaTokens` and check the returned `int64` response code (`22` = SUCCESS). A failure reverts with `SystemCallReverted(0x167, code)` |
| mHBAR | Created by `createShareToken` through HTS `createFungibleToken`: 8 decimals, no initial supply, the vault is treasury, supply key and auto-renew account, the guardian's public key is the KYC key. Creation needs HBAR sent with the call, so it is a separate guardian call after `initialize`. The guardian grants KYC to each depositor with a native transaction. `deposit` reads it through HTS `isKyc`. If HTS shows the vault itself without KYC, the guardian grants it too |
| Native HBAR | The vault pays HBARX sellers in native HBAR, stakes native HBAR at Stader and receives Stader withdrawals as native HBAR. So it has a `receive()` function and must hold HBAR. WHBAR is only the pool token of the bands. Funding comes from the guardian and from `deposit` ([ADR 0030](../adr/0030-rfq-settlement-and-hedging.md), [ADR 0031](../adr/0031-pooling-nav-and-settle.md)) |
| Allowances | Sellers approve HBARX/xSAUCE to the vault (HTS allowance via the ERC-20 facade), then call `fillQuote` |
| Scheduled self-calls | HIP-1215 `scheduleCall(address,uint256,uint256,uint64,bytes)` (`0x6f5bfde8`) on 0x16b returns `(int64 responseCode, address schedule)` and does not revert. `deleteSchedule(address)` is `0x72d42394`, `hasScheduleCapacity(uint256,uint256)` is `0xdfb4a999`. The vault pays the scheduled fee. `HederaSchedule` checks `hasScheduleCapacity` and moves the second forward, up to 8 tries, when a second is full. Max 62 days ahead. A Foundry fork cannot run 0x16b, so the fork tests ask Hedera through `eth_call` |
| Native schedules | Guardian approvals and deposit checkouts are `ScheduleCreate` transactions built by the agent (hiero-sdk), not by the contract |
| Signatures | The agent and guardian use ECDSA secp256k1 keys, so `ecrecover` works for EIP-712 quotes |
| Fees | Hedera gas is priced in USD-fixed HBAR. Hedera charges at least 80% of the gas limit, so set realistic gas limits |
| Contract size | 24,576 bytes per contract, as on Ethereum |
| Ordering | No public mempool. Transactions are ordered by consensus timestamp, so quotes and exits cannot be front-run |

Function signatures of 0x16b follow the Hedera docs for HIP-755 and HIP-1215. Check them against `hedera-smart-contracts` on day 1 and pin the interface file.

---

## 8. External integrations

| Protocol | Calls | Notes |
|---|---|---|
| Stader (HBARX) | `stake()` payable, `unStake(amount)`, `withdraw(index)`, `getExchangeRate()` | Staking contract 0.0.1412503 (`0x…158d97`). `getExchangeRate()` returns R at 1e8. Mint is instant at R. Unstake pays after about a day at min(R_unstake, R_finalize). A contract can stake: it must first associate itself with HBARX, then `stake()` mints HBARX to it at R (fork test `test_contractCanStakeAfterAssociating`). The selectors `unStake(uint256)` and `withdraw(uint256)` exist in the mainnet bytecode (fork test `test_stader_hasUnstakeAndWithdrawSelectors`). Their behaviour from a contract is not checked on a funded account yet (testnet). The vault is the only account that unstakes, so request `id - 1` in Stader's list is withdrawal `id` |
| Infinity Pool (xSAUCE) | `enter(sauce)`, `leave(xsauce)` | rho = SAUCE in pool / xSAUCE supply. Both directions instant. Selectors checked on mainnet (fork test `test_infinityPool_hasEnterAndLeaveSelectors`). The vault approves the amount before each call and clears the allowance after it |
| SaucerSwap V2 | `NonfungiblePositionManager.mint / increaseLiquidity / decreaseLiquidity / collect / burn`; pool `slot0`, `observe` | Uniswap v3 style, same selectors. Position manager 0.0.4053945 (`0x…3ddbb9`). Bands are single-sided ranges below (buy) or above (sell) the current price, with edges rounded inward to the tick spacing. A one-sided deposit has liquidity only when the whole range is on one side of the pool tick (token0 only: `tick < tickLower`; token1 only: `tickUpper <= tick`). `placeBand` reads `slot0` and reverts with `SaucerV2AdapterBandCrossesPrice` otherwise, so the vault never calls the position manager with a band that holds the price (issue 75). The agent cuts bands to their side before it sends them Position NFTs are the HTS NFT SSV2-LP 0.0.4054027. A contract that associates itself with it gets SUCCESS (fork test `test_contractCanAssociateItselfWithTheLpNft`). HBARX/WHBAR pool `0x7eed…b692`: fee 1500, tick spacing 30, token0 HBARX. No xSAUCE/SAUCE V2 pool exists (fees 100, 500, 1500, 3000, 10000 checked). Every `mint` (and `increaseLiquidity`) pays an HBAR fee: the factory's `mintFee()` in US tinycents (500,000,000 today), converted to tinybars by the exchange rate system contract `0x168` (`tinycentsToTinybars`). That is about 1.08 HBAR now. `placeBand` reads it, adds a 2% margin (`SaucerMintFee.MARGIN_BPS`), checks that the vault holds that much native HBAR (`SaucerV2AdapterNoHbarForFee` otherwise) and calls `multicall([mint, refundETH])` with the fee as value. `refundETH` returns the excess, so a band costs the exact fee. The rounded down conversion is one tinybar short of what the manager wants (the floor reverts with `MF`), so the margin is needed. If 0x168 or the factory cannot answer, `SaucerMintFeeUnavailable` reverts. The fee leaves the vault, so NAV (which counts native HBAR) falls by it at each placement: that is a real cost, it counts toward the daily loss, and a `setBands` or `recenter` of two bands costs two fees (issue 77, [ADR 0041](../adr/0041-mint-fee-in-hbar.md)). The recipient must be associated with the LP NFT; `initialize` does it |

---

## 9. Deployment

Scripts live in `contracts/script/`. They read the deploy/.env names below and never read a private key. The signer is a Foundry keystore (`--account`). Use `scripts/ops.sh`: it runs the steps below in order ([ADR 0039](../adr/0039-hts-calls-go-out-with-cast.md)).

Forge runs each script call on a local EVM first, and there 0x167 (HTS) and 0x16b (HSS) have no code. So forge sends only the libraries and the implementation. `cast send` sends every call that reaches HTS or HSS: the proxy (its `initialize` associates the position NFT), `setTokenConfig`, `createShareToken`, `heartbeat` and `watchdog`.

```mermaid
flowchart LR
    A["forge: Deploy.s.sol<br/>(deployer or guardian key)"] --> B["deploy StaderAdapter, InfinityPoolAdapter,<br/>SaucerV2Adapter, Pooling"]
    B --> C["deploy MercVault implementation<br/>(linked)"]
    C --> R["read the implementation address<br/>from the broadcast receipt"]
    R --> D["cast send --create: ERC1967Proxy<br/>initialize(agent, guardian, limits,<br/>positionManager, positionNft)"]
    D --> G["record VAULT_ADDRESS in deploy/.env<br/>(printed from the cast receipt)"]
    G --> E["forge plans, cast sends: guardian<br/>setTokenConfig(HBARX), setTokenConfig(xSAUCE),<br/>setSauceOracle, createShareToken"]
    E --> F["forge plans, cast sends: agent<br/>heartbeat(), watchdog()"]
```

Steps (testnet; mainnet needs the human's go-ahead):

1. Fill in deploy/.env. Fund the deployer, the guardian and the agent with HBAR.
2. Import each key once into a Foundry keystore (`cast wallet import NAME --interactive`), so a key never appears on a command line.
3. `scripts/ops.sh deploy --execute --account deployer`. Forge deploys the libraries and the implementation. The script reads the implementation address from the broadcast receipt, builds the proxy creation code (`Deploy.printProxyCreationCode`) and sends it with `cast send --create`.
4. Copy the proxy address that the script prints from the cast receipt into `VAULT_ADDRESS`.
5. `scripts/ops.sh configure --role guardian --execute --account guardian`. Forge prints the calls (`Configure.printGuardianCalls`). Cast sends each one in order: `setTokenConfig` for HBARX and xSAUCE, `setSauceOracle`, `createShareToken` with `MHBAR_CREATE_FEE` as the value.
6. `scripts/ops.sh configure --role agent --execute --account agent`. Cast sends `heartbeat()` then `watchdog()`.
- Every command is a dry run without `--execute`: it prints the cast commands and sends nothing. The dry run of `deploy` uses a placeholder implementation address.
- The keystore must belong to the role (the deployer, the guardian or the agent). A wrong signer fails at the gas estimate, on the role check.
7. Check the vault: `cast call $VAULT_ADDRESS "limits()"` and `hasRole` for both roles.
8. Verify the source on HashScan (Sourcify).

Library linking:
- Forge deploys the four external libraries (the three adapters and `Pooling`) in the same run and links their addresses into the implementation.
- When the chain has the deterministic CREATE2 deployer (`0x4e59…956C`), forge deploys the libraries through it. Otherwise it deploys them with CREATE from the sender. Both paths were checked by hand on a local anvil chain while building PR #25; no automated test covers them.
- To reuse libraries that already exist, pass `--libraries src/adapters/StaderAdapter.sol:StaderAdapter:<address>` for each one. Do not forget `src/libraries/Pooling.sol:Pooling:<address>`.

Environment names:

| Script | Name | Meaning |
|---|---|---|
| Deploy | `AGENT_EVM_ADDRESS` | agent account EVM alias, gets `AGENT_ROLE` |
| Deploy | `GUARDIAN_EVM_ADDRESS` | guardian EOA, gets `GUARDIAN_ROLE` and `DEFAULT_ADMIN_ROLE` |
| Deploy | `SAUCERSWAP_V2_POSITION_MANAGER` | NonfungiblePositionManager |
| Deploy | `SAUCERSWAP_V2_LP_NFT_TOKEN_ID` | SSV2-LP position NFT token (mainnet 0.0.4054027) |
| Deploy | `LIMIT_INVENTORY_NAV_BPS`, `LIMIT_DAILY_LOSS_BPS`, `LIMIT_MAX_POOL_DISCOUNT_BPS`, `LIMIT_PERFORMANCE_FEE_BPS` | limits in bps |
| Deploy | `MARGIN_M_E8` | `minMargin`, 1e8 |
| Deploy | `LIMIT_GUARDIAN_ABOVE_HBAR`, `LIMIT_DEPOSIT_CAP_HBAR`, `LIMIT_WIND_DOWN_FLOOR_HBAR` | whole HBAR; the script multiplies by 1e8 |
| Deploy | `HEARTBEAT_TIMEOUT_SECS`, `DEAD_MAN_DELAY_SECS`, `WATCHDOG_INTERVAL_SECS` | seconds |
| Configure | `VAULT_ADDRESS` | the proxy |
| Configure | `HBARX_TOKEN_ID`, `WHBAR_TOKEN_ID`, `XSAUCE_TOKEN_ID`, `SAUCE_TOKEN_ID` | tokens |
| Configure | `STADER_STAKING_CONTRACT`, `INFINITY_POOL_CONTRACT` | issuers |
| Configure | `SAUCERSWAP_V2_POOL_HBARX_WHBAR` | HBARX band pool |
| Configure | `SAUCERSWAP_V2_POOL_XSAUCE_SAUCE` | xSAUCE band pool; empty or `0x` skips xSAUCE |
| Configure | `SAUCERSWAP_V2_POOL_SAUCE_WHBAR` | optional; sets the SAUCE price oracle (reads `SAUCE_TOKEN_ID` too) |
| Configure | `GUARDIAN_KYC_PUBLIC_KEY` | optional; hex, 33 bytes; creates mHBAR when the vault has no share token |
| Configure | `MHBAR_CREATE_FEE` | value sent with `createShareToken`, in the unit of the RPC; needed when `GUARDIAN_KYC_PUBLIC_KEY` is set |

- Ids can be `0.0.N` (read as the long-zero address) or a 20-byte `0x` address.
- Configure runs two optional M6 steps. `SAUCERSWAP_V2_POOL_SAUCE_WHBAR` sets the SAUCE price oracle (`setSauceOracle`). `GUARDIAN_KYC_PUBLIC_KEY` (hex, 33 bytes) creates mHBAR with `MHBAR_CREATE_FEE` as the call value, in the unit of the RPC (weibars on the Hedera relay). Both are untested on a live network. A vault with xSAUCE needs the oracle: without it NAV cannot be read.
- Deploy rejects zero addresses, an agent equal to the guardian, a bps limit above 10000 and a zero time limit before it sends a transaction.
- `Configure` has two plans, `planGuardian()` and `planAgent()`, because the two roles sign with different keys. `createShareToken` is planned only while the vault has no share token, so a second run does not create another.

Upgrades (guardian only; mainnet needs the human's go-ahead):

1. Run the unit tests on a clean build: `forge clean && forge build && forge test --no-match-path 'test/fork/**'`. `MercVault.Upgrade.t.sol` checks the storage slots and runs the OpenZeppelin upgrade-safety check.
2. `forge script script/Upgrade.s.sol --rpc-url hedera_testnet --account guardian --sender $GUARDIAN_EVM_ADDRESS --broadcast` (or `scripts/ops.sh upgrade`). It stays on forge: the implementation constructor and `upgradeToAndCall` with empty data never reach HTS. It validates, deploys the new implementation with its libraries, calls `upgradeToAndCall`, and checks the ERC-1967 implementation slot.
3. Confirm on the network: `cast storage $VAULT_ADDRESS 0x360894a13ba1a3210667c828492db98dca3e2076cc3735a920a3ca505d382bbc --rpc-url hedera_testnet` returns the printed implementation. The script's own check reads the forge simulation only.
4. Post the new implementation address to the HCS ops topic.

- The OpenZeppelin check allows the linked adapter libraries (`external-library-linking`). It checks the new code alone and does not compare it with the deployed version. It cannot see the ERC-7201 layout in `MercVaultStorage`, so the slot pins in the upgrade test are the layout check ([ADR 0027](../adr/0027-scripted-deploy-and-checked-upgrades.md)).
- A new storage field goes at the end of `Layout` and gets a pin in the upgrade test.

xSAUCE quoting:
- The pool for xSAUCE bands is `TokenConfig.pool`. The guardian sets it with `setTokenConfig`, and the vault checks that the pool pairs xSAUCE with SAUCE.
- No xSAUCE/SAUCE SaucerSwap V2 pool exists on mainnet (fees 100, 500, 1500, 3000 and 10000 checked). Until one exists, leave `SAUCERSWAP_V2_POOL_XSAUCE_SAUCE` empty. Configure then quotes HBARX only.
- With the pool empty, Configure does not read `XSAUCE_TOKEN_ID` or `INFINITY_POOL_CONTRACT`. It still reads `SAUCE_TOKEN_ID` when `SAUCERSWAP_V2_POOL_SAUCE_WHBAR` is set, because the SAUCE price oracle needs it.
- Open: create the pool (it needs SaucerSwap's pool factory and a first liquidity deposit), or choose another venue. Either path is a guardian decision with an ADR.

---

## 10. Known limits (hackathon scope)

- One guardian EOA and no timelock. A stolen guardian key can upgrade the vault.
- NAV uses on-chain rates and a SAUCE TWAP. It is not audited.
- Pooling runs on testnet only, with KYC allowlist and deposit caps.
- Holders cannot be listed on chain. After a wind-down each holder must call `requestWithdraw`.
- HBAR in the vault before the first deposit goes to the first depositor, because the first deposit mints 1:1. Fund the gas reserve after it. Later, HBAR that the vault holds with no holder (retained fees after all holders left) backs the dead shares and stays in the vault.
- Pending Stader claims count at the current rate, not at the rate of the unstake. NAV can read high by one day of staking yield.
- A deposit moves no price, but NAV moves when a band is filled: the position is valued at the pool's spot split with the token at its redemption value. A trade against a band can only raise NAV.
- Shares moved between holders by HTS transfer carry no entry price. The fee counts from 1.00 for them, also when the recipient has a higher entry price from a deposit.
- A request that a holder refuses and that cannot return the shares stays in the queue. While one stays, a wind-down settle is scheduled every day.
- `settle` pays 20 requests at most. Run it again for the rest.
- Stader withdrawals depend on Stader staying solvent; Theorem 2 caps the loss only while exits work.
- The size check counts underlying base units, which undercounts xSAUCE bands in SAUCE. The NAV checks (inventory, daily loss) use the right units.
- M1: no xSAUCE/SAUCE V2 pool exists on mainnet, so xSAUCE bands need a new pool or another venue (section 9).
- `setLimits` and `initialize` revert with `LimitOutOfRange` when `inventoryNavBps`, `dailyLossBps`, `maxPoolDiscountBps` or `performanceFeeBps` is above 10,000. A fee above 100% would make the payout underflow and block the queue.
- `setLimits` does not re-check live bands. If the guardian raises `minMargin`, a live buy band keeps the old margin until the next `setBands` or `recenter`. To apply a new margin at once, pull the buy side first.
