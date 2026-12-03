# MercVault (Hedera Smart Contract Service)

MercVault holds all Merc money and enforces every rule, so a bad agent decision cannot drain funds.

- Language: Solidity 0.8.30, `evm_version = cancun`, Foundry.
- Network: Hedera Smart Contract Service (HSCS), an EVM that also exposes Hedera system contracts (tokens, schedules).
- Upgradeable: UUPS proxy (OpenZeppelin v5.7), upgraded by the guardian.
- Interface: `contracts/src/interfaces/IMercVault.sol`. Function-level reference: [ABI.md](ABI.md).
- Concepts for beginners: [IDEA.md §18 to §20](../IDEA.md#18-system-design).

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
| `setBands` | yes (≤ `guardianAbove`) | via guardian-signed schedule | | |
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
| `settle` | yes | | yes (daily) | |
| `snapshot` | yes | | yes (daily) | |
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
│   ├── IStader.sol                  stake(), unStake(uint256), withdraw(uint256), getExchangeRate()
│   ├── IInfinityPool.sol            enter(uint256), leave(uint256)
│   ├── ISaucerV2Pool.sol            slot0(), liquidity(), observe()
│   ├── INonfungiblePositionManager.sol  mint, increase/decreaseLiquidity, collect, burn
│   ├── IHederaTokenService.sol      HTS system contract at 0x167
│   └── IHederaScheduleService.sol   HSS system contract at 0x16b (HIP-755, HIP-1215)
├── adapters/                        external libraries, linked (run in the vault's context)
│   ├── StaderAdapter.sol            rate(), mint(), requestRedeem(), complete()
│   ├── InfinityPoolAdapter.sol      ratio(), mint(), redeem()
│   └── SaucerV2Adapter.sol          placeBand(), removeBand(), collect(), positionValue()
└── libraries/                       internal libraries
    ├── FixedPoint.sol               PRICE_SCALE = 1e8, mulDiv with rounding direction, isqrt
    ├── RangeMath.sol                price ↔ tick, amounts for a range (matches merc-math)
    ├── HederaTokens.sol             associate, transfer, mint/burn mHBAR, KYC; checks response codes
    ├── HederaSchedule.sol           scheduleCall / deleteSchedule wrappers with capacity retry
    └── Nav.sol                      NAV and share price from rates and SAUCE TWAP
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
| `setBands` | token enabled; not stopped; `buy.lower < buy.upper`; `buy.upper + minMargin ≤ rate`; `sell.lower > rate`; buy amount 0 if `buyPaused`; inventory after placing ≤ `inventoryNavBps` × NAV; size ≤ `guardianAbove` unless called through a guardian-signed schedule |
| `fillQuote` | `msg.sender == seller`; ECDSA signer has `AGENT_ROLE`; `block.timestamp ≤ expiry`; nonce unused; `price ≤ bound`; `bound + minMargin ≤ rate`; inventory and daily loss limits; then pull token in, pay underlying out, mark nonce |
| `mintAtValue` | agent; amount > 0; uses the issuer only (never the pool) |
| `redeem` | agent; xSAUCE pays at once; HBARX schedules `completeWithdrawal` |
| `watchdog` | see invariants below; on failure: pull buy sides, set `buyPaused`, emit `WatchdogTripped(reasons)`; always schedules the next run |
| `heartbeat` | agent; deletes the old switch schedule, schedules `pullBuySide(address(0))` at `now + deadManDelay` |
| `resume` | watchdog passes now; agent if buy size ≤ `guardianAbove`, else guardian |
| `deposit` | not stopped; depositor has KYC on mHBAR; total deposits ≤ `depositCap`; mints `d × N / NAV` (1:1 for the first deposit) |
| `settle` | collects fees from positions; pays the withdraw queue at the new share price minus `performanceFeeBps` of profit above entry; resets the daily loss basis; schedules the next settle |

### Watchdog invariants

| Bit | Name | Trips when |
|---|---|---|
| `1 << 0` | `REASON_RATE_FELL` | Stader R now < last recorded R |
| `1 << 1` | `REASON_RATIO_FELL` | Infinity Pool rho now < last recorded rho |
| `1 << 2` | `REASON_KEYS_CHANGED` | an HBARX/xSAUCE token key or pause state changed (HTS `getTokenKey`, `isPaused` style queries) |
| `1 << 3` | `REASON_CODE_CHANGED` | `extcodehash` of Stader, Infinity Pool or a watched pool changed |
| `1 << 4` | `REASON_POOL_DISCOUNT` | pool price more than `maxPoolDiscountBps` below the rate |
| `1 << 5` | `REASON_HEARTBEAT_STALE` | `now − lastHeartbeat > heartbeatTimeout` |
| `1 << 6` | `REASON_INVENTORY` | inventory > `inventoryNavBps` × NAV |
| `1 << 7` | `REASON_DAILY_LOSS` | NAV dropped more than `dailyLossBps` since the day started |

---

## 7. Hedera specifics

| Topic | Rule |
|---|---|
| HBAR units | Inside the EVM, `msg.value` and balances are tinybars (8 decimals). Through the JSON-RPC relay, clients send weibars (×1e10). Never mix them |
| Token association | The vault must be associated with HBARX, xSAUCE, SAUCE, WHBAR and mHBAR before it can hold them. `setTokenConfig` associates on first use through HTS (`associateToken`). Sellers and depositors must associate too |
| HTS calls | Go through `HederaTokens` and check the returned `int64` response code (`22` = SUCCESS). A failure reverts with `SystemCallReverted(0x167, code)` |
| mHBAR | Created by the vault through HTS `createFungibleToken` (the vault is treasury and supply key; the guardian holds the KYC key). Creation needs HBAR sent with the call, so it is a separate guardian call after `initialize` |
| Allowances | Sellers approve HBARX/xSAUCE to the vault (HTS allowance via the ERC-20 facade), then call `fillQuote` |
| Scheduled self-calls | HIP-1215 `scheduleCall(to, expirySecond, gasLimit, value, callData)` on 0x16b. The vault pays the scheduled fee. `HederaSchedule` checks `hasScheduleCapacity` and moves the second forward when a second is full. Max 62 days ahead |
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
| Stader (HBARX) | `stake()` payable, `unStake(amount)`, `withdraw(index)`, `getExchangeRate()` | Mint is instant at R. Unstake pays after about a day at min(R_unstake, R_finalize). Verify calls from a contract on day 1 |
| Infinity Pool (xSAUCE) | `enter(sauce)`, `leave(xsauce)` | rho = SAUCE in pool / xSAUCE supply. Both directions instant |
| SaucerSwap V2 | `NonfungiblePositionManager.mint / increaseLiquidity / decreaseLiquidity / collect / burn`; pool `slot0`, `observe` | Uniswap v3 style. Bands are single-sided ranges below (buy) or above (sell) the current price. Position NFTs are HTS NFTs: the vault must be associated with the NFT token |

---

## 9. Deployment

```mermaid
flowchart LR
    A["forge script Deploy.s.sol<br/>(guardian key)"] --> B["deploy adapter libraries"]
    B --> C["deploy MercVault implementation<br/>(linked)"]
    C --> D["deploy ERC1967Proxy<br/>initialize(agent, guardian, limits)"]
    D --> E["guardian: createShareToken() with HBAR"]
    E --> F["guardian: setTokenConfig(HBARX), setTokenConfig(xSAUCE)<br/>(associates tokens)"]
    F --> G["agent: heartbeat() starts the switch<br/>watchdog() starts its schedule"]
    G --> H["record addresses in deploy/.env"]
```

- RPC: `HEDERA_JSON_RPC_URL` (Hashio). Fund the deployer with HBAR first.
- Verify source on HashScan (Sourcify) after each deploy.
- Upgrades: `forge script Upgrade.s.sol` signed by the guardian; post the new implementation address to the HCS ops topic.

---

## 10. Known limits (hackathon scope)

- One guardian EOA and no timelock. A stolen guardian key can upgrade the vault.
- NAV uses on-chain rates and a SAUCE TWAP. It is not audited.
- Pooling runs on testnet only, with KYC allowlist and deposit caps.
- Stader withdrawals depend on Stader staying solvent; Theorem 2 caps the loss only while exits work.
