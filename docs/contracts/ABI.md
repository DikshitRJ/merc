# MercVault ABI and RPC reference

How to call MercVault: every function, event and error, with selectors, access rules and JSON-RPC examples.

- Source of truth: `contracts/src/interfaces/IMercVault.sol` (compiled with solc 0.8.30).
- Selectors and topics below were generated from that file. Regenerate after any interface change (see [§9](#9-regenerating-this-page)).
- Contract behaviour and roles: [MercVault.md](MercVault.md).

---

## 1. Endpoints

| Network | Chain id | JSON-RPC relay (Hashio) | Mirror node REST |
|---|---|---|---|
| Hedera testnet | 296 | `https://testnet.hashio.io/api` | `https://testnet.mirrornode.hedera.com` |
| Hedera mainnet | 295 | `https://mainnet.hashio.io/api` | `https://mainnet.mirrornode.hedera.com` |

Hedera notes for RPC clients:
- `eth_call`, `eth_estimateGas`, `eth_sendRawTransaction`, `eth_getLogs` work as on Ethereum.
- `value` in a transaction is in weibars (1 tinybar = 1e10 weibar). The contract sees tinybars.
- Use ECDSA (secp256k1) accounts for EVM transactions. Their EVM address is the key's alias.
- Events can also be read from the mirror node: `GET /api/v1/contracts/{address}/results/logs?topic0=<topic>`.

---

## 2. Units

| Value | Encoding |
|---|---|
| Prices (`lower`, `upper`, `price`, `bound`, rates) | `uint`, 8 decimals (1.2775 → `127750000`) |
| Token amounts | base units (HBAR, HBARX, WHBAR, mHBAR: 8 dp; SAUCE, xSAUCE: 6 dp) |
| HBAR inside the contract | tinybars (8 dp) |
| Basis points | parts of 10,000 |
| Times | Unix seconds |

---

## 3. Types

```solidity
struct Band        { uint128 lower; uint128 upper; uint256 amount; }
struct Quote       { address seller; address token; uint256 amount; uint128 price; uint128 bound;
                     uint64 nonce; uint64 expiry; bytes32 proofHash; }
struct Limits      { uint16 inventoryNavBps; uint16 dailyLossBps; uint16 maxPoolDiscountBps;
                     uint16 performanceFeeBps; uint128 minMargin; uint256 guardianAbove;
                     uint256 depositCap; uint256 windDownFloor; uint32 heartbeatTimeout;
                     uint32 deadManDelay; uint32 watchdogInterval; }
struct TokenConfig { address underlying; address pool; address stakingTarget; bool instantRedeem; bool enabled; }
struct Withdrawal  { address token; uint256 amount; uint64 readyAt; address schedule; bool done; }
```

Role ids (OpenZeppelin `AccessControl`):

| Role | `bytes32` |
|---|---|
| `AGENT_ROLE` = `keccak256("AGENT_ROLE")` | `0xcab5a0bfe0b79d2c4b1c2e02599fa044d115b7511f9659307cb4276950967709` |
| `GUARDIAN_ROLE` = `keccak256("GUARDIAN_ROLE")` | `0x55435dd261a4b9b3364963f7738a7a662ad9c84396d64be3365284bb7f0a5041` |

### EIP-712 quote signing

| Field | Value |
|---|---|
| Domain | `name = "MercVault"`, `version = "1"`, `chainId = 295 or 296`, `verifyingContract = <proxy address>` |
| Domain typehash | `0x8b73c3c69bb8fe3d512ecc4cf759cc79239f7b179b0ffacaa9a75d522b39400f` |
| Type | `Quote(address seller,address token,uint256 amount,uint128 price,uint128 bound,uint64 nonce,uint64 expiry,bytes32 proofHash)` |
| Quote typehash | `0xf22461b08f1473a7bcf6c09200dd39a1db5be526bab9d8977e6c8ad59d0fd08f` |
| Digest | `keccak256(0x1901 ‖ domainSeparator ‖ keccak256(abi.encode(QUOTE_TYPEHASH, quote…)))`; also returned by `quoteDigest(quote)` |
| Signature | 65 bytes `r ‖ s ‖ v` by an `AGENT_ROLE` key |
| Test vector | `openspec/changes/m5-rfq-and-hedge/agents/eip712-quote-vector.json`. The contract test and `sign_quote` must both give its digest |

---

## 4. Functions

Access: A = agent, G = guardian, V = the vault itself (scheduled self-call), * = anyone.

M6 status: every function works. Pooling, NAV, settle, snapshot and wind-down are in the `Pooling` library, which the vault calls by DELEGATECALL.

### Quoting

| Function | Selector | Access | Mutability |
|---|---|---|---|
| `setBands(address token, Band buy, Band sell, bytes32 proofHash)` | `0x352c72ad` | A, G | nonpayable |
| `pullBuySide(address token)` | `0x90b6e29b` | A, G, V | nonpayable |
| `recenter(address token)` | `0x4fb05490` | A, V | nonpayable |

`setBands`
- Places or moves both bands. `amount = 0` removes a band.
- Reverts: `TokenNotEnabled`, `BandWrongSide`, `BuySidePaused`, `SizeAboveLimit`, `VaultStopped`, `SystemCallReverted`, `SaucerV2AdapterEmptyPosition`, `SaucerV2AdapterNoHbarForFee`, `SaucerMintFeeUnavailable`, `SaucerV2AdapterWrongPool`, `SaucerV2AdapterBandCrossesPrice`, `SaucerV2AdapterRemoveFailed`, `RangeMathPriceOutOfRange`, `RangeMathBandTooNarrow`, `FixedPointOverflow`, `FixedPointDivisionByZero`.
- Size is `buy.amount + sell.amount × rate / 1e8`, with the sell value rounded up.
- The guardian may also call it. Only the guardian may place a size above `guardianAbove`.
- Emits: `BandsSet`.

`pullBuySide`
- `token = address(0)` pulls every token's buy band. Never reverts on an empty band.
- Emits: `BuySidePulled(token, msg.sender, reasons)`.

`recenter`
- Moves both bands by the change in rate since the last centring, keeping their widths.
- Emits: `Recentered`.

### RFQ

| Function | Selector | Access | Mutability |
|---|---|---|---|
| `fillQuote(Quote quote, bytes signature) returns (uint256 paid)` | `0xd3669f06` | * (seller only) | nonpayable |
| `quoteDigest(Quote quote) returns (bytes32)` | `0xc12ff6f1` | * | view |
| `nonceUsed(uint64 nonce) returns (bool)` | `0x3c02a81e` | * | view |

`fillQuote`
- Before calling: associate the underlying token (SAUCE) if needed, and approve `quote.amount` of `quote.token` to the vault.
- Pays `amount × price / 1e8` of the underlying (native HBAR in tinybars for HBARX, SAUCE base units for xSAUCE), rounded down. The vault needs enough native HBAR for HBARX quotes.
- Check order: vault live, caller is the seller, not expired, nonce unused, amount above zero, `price ≤ bound`, token enabled and buy side not paused, `bound + minMargin ≤ rate`, signer has `AGENT_ROLE`, size at or below `guardianAbove`.
- Reverts: `QuoteNotAuthorized`, `QuoteExpired`, `QuoteNonceUsed`, `QuotePriceTooHigh`, `SizeAboveLimit`, `ZeroAmount`, `TokenNotEnabled`, `BuySidePaused`, `VaultStopped`, `NativeTransferFailed`.
- After the size check, `fillQuote` checks NAV: `InventoryCapExceeded` if the inventory after the fill is above `inventoryNavBps` of NAV, `DailyLossExceeded` if NAV fell more than `dailyLossBps` below its value at the start of the settle period, and `NavUnavailable` if NAV cannot be read.
- Emits: `QuoteFilled`.

### Hedging

| Function | Selector | Access | Mutability |
|---|---|---|---|
| `mintAtValue(address token, uint256 underlyingAmount) returns (uint256 tokensOut)` | `0x4fa2f5ab` | A | nonpayable |
| `redeem(address token, uint256 amount) returns (uint256 withdrawalId)` | `0x1e9a6950` | A | nonpayable |
| `completeWithdrawal(uint256 withdrawalId)` | `0x4f0cb5f3` | *, V | nonpayable |

- `mintAtValue`: HBARX stakes native HBAR at Stader. xSAUCE enters the Infinity Pool with SAUCE. Reverts with `SizeAboveLimit` above `guardianAbove`. Emits `Minted`.
- `redeem`: xSAUCE leaves the pool and SAUCE arrives at once (id 0). HBARX unstakes at Stader and schedules `completeWithdrawal(id)` at `readyAt + 1 hour`, where `readyAt = now + 1 day`. If the schedule fails, the call reverts. Emits `Redeemed`.
- `completeWithdrawal`: reverts with `WithdrawalNotReady` for an unknown id, before `readyAt`, or when done. Collects the HBAR from Stader. A call by anyone deletes the pending schedule. Emits `WithdrawalCompleted`.

### Safety

| Function | Selector | Access | Mutability |
|---|---|---|---|
| `watchdog() returns (uint256 reasons)` | `0x5ebad250` | *, V | nonpayable |
| `heartbeat()` | `0x3defb962` | A | nonpayable |
| `resume(address token, bytes32 proofHash)` | `0x388314c6` | A (small), G | nonpayable |
| `emergencyStop()` | `0x63a599a4` | G | nonpayable |
| `windDown()` | `0xb85c5145` | G, V | nonpayable |
| `setSauceOracle(address sauce, address pool)` | `0x008caa23` | G | nonpayable |
| `setLimits(Limits limits)` | `0x891f6d6b` | G | nonpayable |
| `setTokenConfig(address token, TokenConfig config)` | `0x5934da35` | G | nonpayable |

`watchdog` reason bits:

| Bit | Value | Reason |
|---|---|---|
| 0 | `0x01` | rate fell (HBARX R) |
| 1 | `0x02` | ratio fell (xSAUCE rho) |
| 2 | `0x04` | token keys or pause changed |
| 3 | `0x08` | watched code hash changed |
| 4 | `0x10` | pool price too far below the rate |
| 5 | `0x20` | heartbeat stale |
| 6 | `0x40` | inventory above the NAV cap |
| 7 | `0x80` | daily loss above the cap |

Bit 6 is also set when NAV cannot be read. Bit 7 needs a loss basis, which the first deposit or the first settle sets.

`resume` reverts with `InvariantsBroken(reasons)` while any watchdog check fails.

`heartbeat` reverts with `VaultStopped` after a stop. It deletes the old switch while it may still be pending, up to and including its deadline second. Codes 201, 212 and 213 (the switch is gone) do not revert; any other code reverts with `SystemCallReverted`.

`watchdog` schedules its next run only while the vault is live.

`windDown` is for the guardian, or for the vault itself when settle finds NAV below `windDownFloor` (reason 2). It sets the wind-down flag, removes every band, pauses buying, and redeems all HBARX and xSAUCE at their issuers. Each step is best effort, so a broken issuer cannot block it. Deposits and quoting stop. Holders call `requestWithdraw`, and each settle pays them as HBAR arrives. Emits `WindDownStarted`.

### Pooling

| Function | Selector | Access | Mutability |
|---|---|---|---|
| `createShareToken(bytes kycKey) returns (address token)` | `0x35706be2` | G | payable |
| `deposit() returns (uint256 shares)` | `0xd0e30db0` | * (KYC) | payable |
| `requestWithdraw(uint256 shares) returns (uint256 requestId)` | `0x745400c9` | * (holder) | nonpayable |
| `nav() returns (uint256)` | `0xc1590cd7` | * | view |
| `sharePrice() returns (uint256)` | `0x87269729` | * | view |
| `shareToken() returns (address)` | `0x6c9fa59e` | * | view |

- `createShareToken`: guardian only, once. Send HBAR for the HTS creation fee. `kycKey` is the compressed ECDSA public key (33 bytes) of the guardian. Emits `ShareTokenCreated`. Reverts with `ShareTokenExists` or `SystemCallReverted`.
- `setSauceOracle`: sets the SAUCE/WHBAR pool for the SAUCE price in NAV. The 30 minute tick average must be readable. Emits `SauceOracleSet`. Reverts with `NavUnavailable`.
- `deposit` sends no argument: the HBAR is `msg.value` (tinybars). It reverts with `ShareTokenNotCreated`, `VaultStopped`, `ZeroAmount`, `DepositTooSmall` (first deposit below 1 HBAR), `DepositNotAllowed` (no KYC on mHBAR, or the cap), `NavUnavailable`. Emits `Deposited`.
- `requestWithdraw` locks mHBAR in the vault. The holder approves the vault first. The request id is its queue index plus one. It works after a stop and during wind-down. Payment comes at the next `settle` (`WithdrawPaid`).
- `nav` and `sharePrice` revert with `NavUnavailable` when a rate, a position or the SAUCE price cannot be read.

### Books

| Function | Selector | Access | Mutability |
|---|---|---|---|
| `settle()` | `0x11da60b4` | A, G, V | nonpayable |
| `snapshot()` | `0x9711715a` | A, G, V | nonpayable |

- The agent may call `settle` only from the second of the pending scheduled run (`SettleNotDue(dueAt)` before it). The guardian and the vault may call it at any time. A settle moves the loss basis to the current NAV, so an early agent call would clear the daily loss limit.
- `settle` collects pool fees, pays up to 20 queued requests in order, burns the paid shares, resets the loss basis, emits `Settled` and `Snapshot`, starts the wind-down if NAV is below `windDownFloor`, and schedules the next settle one day later. It also works after a stop and during wind-down.
- `snapshot` emits `Snapshot` for the HCS ledger.

### Views

| Function | Selector |
|---|---|
| `rateOf(address token) returns (uint256 rate)` | `0xcbf09802` |
| `bandsOf(address token) returns (Band buy, Band sell)` | `0x859c278f` |
| `positionsOf(address token) returns (uint256 buyPosition, uint256 sellPosition)` | `0xf867d46b` |
| `buyPaused(address token) returns (bool)` | `0xc1445e8d` |
| `limits() returns (Limits)` | `0x860aefcf` |
| `withdrawalOf(uint256 withdrawalId) returns (Withdrawal)` | `0x65bd09e9` |
| `heartbeatInfo() returns (uint64 last, uint64 deadline)` | `0x8b1c66f7` |

Inherited from OpenZeppelin (standard selectors): `hasRole`, `grantRole`, `revokeRole`, `renounceRole`, `getRoleAdmin`, `upgradeToAndCall`, `proxiableUUID`. The vault does not implement EIP-5267 `eip712Domain`: it builds the RFQ domain by hand (section 3), and `quoteDigest` returns the digest that the agent signs.

---

## 5. Events

| Event | topic0 |
|---|---|
| `BandsSet(address indexed token, Band buy, Band sell, bytes32 indexed proofHash)` | `0xb938eeb9143ff022ddd640799bdaaae13b3037470b91dc5532ef3044ff460954` |
| `BuySidePulled(address indexed token, address indexed by, uint256 reasons)` | `0xa88631fc5aa03224b824f2a0f83999e94898130331f02bcc90b64a7bfae8486a` |
| `Recentered(address indexed token, uint256 oldRate, uint256 newRate)` | `0x81bdd691fcf4ad8a96ea7338881afabd6feeea49897f0abebe8cd87466873cf4` |
| `QuoteFilled(bytes32 indexed quoteHash, address indexed seller, address indexed token, uint256 amount, uint256 price, bytes32 proofHash)` | `0x159e3ea4d482d2887f90c28bacc438c9a39c9b2f8062aad3beb88c0a8a615f51` |
| `Minted(address indexed token, uint256 underlyingIn, uint256 tokensOut)` | `0x25b428dfde728ccfaddad7e29e4ac23c24ed7fd1a6e3e3f91894a9a073f5dfff` |
| `Redeemed(address indexed token, uint256 amount, uint256 indexed withdrawalId, uint256 underlyingOut)` | `0x484c40561359f3e3b8be9101897f8680aa82fbe1df9fd9038e0dbc6284032646` |
| `WithdrawalCompleted(uint256 indexed withdrawalId, uint256 underlyingOut)` | `0x19fa96afa1fdb8725e38d43cc1e54cd04c8b0c6d56327edbf1a68fcc97f5cf69` |
| `WatchdogTripped(uint256 reasons)` | `0xb0be4e99ca1ecb15097710dbb3deac2154b5ff1f26a60f9b0923f33f0740b005` |
| `Heartbeat(uint64 deadline, address schedule)` | `0xc92b0e9a286c393ce2f99a86962c861dd5544cf273a74efe6b824cf0a540108d` |
| `Resumed(address indexed token, bytes32 indexed proofHash, address indexed by)` | `0xc188129abde8a53619e00641f86a6132196106e8340769d23d7383aa1408ae2f` |
| `Deposited(address indexed depositor, uint256 hbarIn, uint256 sharesOut, uint256 sharePrice)` | `0x91ede45f04a37a7c170f5c1207df3b6bc748dc1e04ad5e917a241d0f52feada3` |
| `WithdrawRequested(address indexed holder, uint256 indexed requestId, uint256 shares)` | `0xd72eb5d043f24a0168ae744d5c44f9596fd673a26bf74d9646bff4b844882d14` |
| `WithdrawPaid(address indexed holder, uint256 indexed requestId, uint256 hbarOut, uint256 fee)` | `0x41a480172c20a37d6f48073305ad7d0f89a3ea540eff60c9d71ef464f0f7d51a` |
| `Settled(uint256 indexed day, uint256 nav, uint256 sharePrice, uint256 feesCollected)` | `0x0b88c5bd74fc625a4f651904bf835063c6a449220be319924685261fb7709dd5` |
| `Snapshot(uint256 indexed day, uint256 hbar, uint256 hbarx, uint256 pendingHbar, uint256 sauce, uint256 xsauce, uint256 positionsValue)` | `0x51cfde70404e502adb1e8340d812cce75b2b11359c7c844b31d3720770640100` |
| `LimitsUpdated(Limits limits)` | `0x37b5045667fd7ae77a822655ba298104cca7f5352c69e4e060298649db45e721` |
| `TokenConfigured(address indexed token, TokenConfig config)` | `0xab65e3d77d251d7958f9319fad815767adef71f0a7a2a6960d64c3b2e652d289` |
| `EmergencyStopped(address indexed by)` | `0x358687df329335d2b94012f022df715d42ab1ad58eb49868dbfbccb38d41700b` |
| `ShareTokenCreated(address indexed token)` | `0x1d74179f9b414e3adb2456591c7c30f548822901c1b873c0037250550b374c27` |
| `SauceOracleSet(address indexed sauce, address indexed pool)` | `0xe3b5d4db012915bb9685766c3bc2e82ab2ff1c2d7dc6196ab06c5f4aa21fa2e4` |
| `WindDownStarted(uint8 reason)` | `0xce4fc8cf0a7b9408793782a7a74ac2af81de765637bcf1c3ed9632adb7dca395` |
| `SystemCallFailed(address indexed target, int64 responseCode)` | `0xc6b32fa8ea4830b4e2a88abe9cf1d4e288587324fe42912bbede4bdf4ecaebb9` |

---

## 6. Errors

| Error | Selector | Meaning |
|---|---|---|
| `TokenNotEnabled(address token)` | `0xd334e6bd` | token not configured or disabled |
| `BandWrongSide(address token, bool isBuy, uint256 edge, uint256 rate)` | `0x44ba841c` | band on the wrong side of the rate, or `lower ≥ upper` |
| `SizeAboveLimit(uint256 size, uint256 max)` | `0x9f9098f2` | size needs the guardian, or exceeds a limit |
| `BuySidePaused(address token)` | `0x36a8d5c9` | buying is paused until `resume` |
| `QuoteExpired(uint64 expiry)` | `0x1f99570c` | quote past expiry |
| `QuoteNonceUsed(uint64 nonce)` | `0xe14a3677` | quote already filled |
| `QuotePriceTooHigh(uint256 price, uint256 bound)` | `0x3f48e6aa` | price above bound, or bound above rate − margin |
| `QuoteNotAuthorized()` | `0xc096c53c` | bad signature or wrong caller |
| `InventoryCapExceeded(uint256 inventory, uint256 cap)` | `0xd82d514a` | inventory above the NAV share |
| `DailyLossExceeded(uint256 loss, uint256 cap)` | `0x29030d7e` | daily loss cap hit |
| `WithdrawalNotReady(uint256 withdrawalId, uint64 readyAt)` | `0x2154d3e9` | unbonding not finished, or already done |
| `DepositNotAllowed(address depositor)` | `0x4f067ade` | no KYC on mHBAR, or deposit cap reached |
| `VaultStopped()` | `0xd52cfff4` | stopped or winding down |
| `ShareTokenNotCreated()` | `0x6e01093d` | the guardian has not created mHBAR yet |
| `ShareTokenExists(address token)` | `0xffbef966` | mHBAR exists already |
| `NavUnavailable()` | `0x27053676` | a rate, a position or the SAUCE price cannot be read |
| `DepositTooSmall(uint256 minimum)` | `0xef36cff9` | the first deposit is below the minimum |
| `ZeroAmount()` | `0x1f2a2005` | amount is zero |
| `InvariantsBroken(uint256 reasons)` | `0xc046b8ee` | a watchdog check fails, so buying cannot resume |
| `SettleNotDue(uint64 dueAt)` | `0x843e6fc2` | the agent called `settle` before the scheduled run is due |
| `LimitOutOfRange()` | `0x81f396b7` | a bps limit is above 10,000 |
| `SystemCallReverted(address target, int64 responseCode)` | `0x950e52d0` | HTS (0x167) or schedule service (0x16b) returned an error |

Errors outside the interface, which MercVault calls can bubble up:

| Error | Selector | Source | Meaning |
|---|---|---|---|
| `NativeTransferFailed(address to, uint256 amount)` | `0xa5b05eec` | MercVault | the vault could not send native HBAR to the seller (for example, too little HBAR) |
| `SaucerV2AdapterWrongPool(address pool, address token)` | `0x0b923c17` | SaucerV2Adapter | the pool does not hold the token |
| `SaucerV2AdapterBandCrossesPrice(address pool, int24 tick, int24 tickLower, int24 tickUpper)` | `0xf9369fa2` | SaucerV2Adapter | the pool tick is inside the band, or on the wrong side of it. A buy band that holds token0 needs `tick < tickLower`. A band that holds token1 needs `tickUpper <= tick` |
| `SaucerV2AdapterRemoveFailed(uint256 positionId)` | `0xff2a249d` | SaucerV2Adapter | an old position could not be removed (`setBands`, `recenter`) |
| `SaucerV2AdapterEmptyPosition(uint256 positionId)` | `0x86c949cc` | SaucerV2Adapter | the position manager added no liquidity |
| `SaucerV2AdapterNoHbarForFee(uint256 needed, uint256 balance)` | `0x2bffd2c2` | SaucerV2Adapter | the vault holds less native HBAR than the mint fee plus the 2% margin, in tinybars |
| `SaucerMintFeeUnavailable(address npm)` | `0x94f3cd5f` | SaucerMintFee | the position manager, its factory or the exchange rate system contract (0x168) did not answer |
| `RangeMathPriceOutOfRange(uint256 price)` | `0xadc1680d` | RangeMath | a band edge is outside the pool's price range |
| `RangeMathBandTooNarrow(uint256 lower, uint256 upper)` | `0x5bfcfa8e` | RangeMath | no whole tick spacing fits inside the band |
| `FixedPointOverflow()` | `0x076d4272` | FixedPoint | a result does not fit in 256 bits |
| `FixedPointDivisionByZero()` | `0x54489779` | FixedPoint | a zero divisor, for example a zero xSAUCE supply in `rateOf` |

OpenZeppelin errors you may also see: `AccessControlUnauthorizedAccount(address,bytes32)` (`0xe2517d3f`), `ReentrancyGuardReentrantCall()` (`0x3ee5aeb5`).

---

## 7. Calling it

### Read with `cast`

```bash
export RPC=https://testnet.hashio.io/api VAULT=0x...
cast call $VAULT "rateOf(address)(uint256)" $HBARX --rpc-url $RPC
cast call $VAULT "bandsOf(address)((uint128,uint128,uint256),(uint128,uint128,uint256))" $HBARX --rpc-url $RPC
cast call $VAULT "sharePrice()(uint256)" --rpc-url $RPC
```

### Raw JSON-RPC

```bash
curl -s $RPC -H 'content-type: application/json' -d '{
  "jsonrpc":"2.0","id":1,"method":"eth_call",
  "params":[{"to":"'$VAULT'","data":"0x87269729"},"latest"]}'
# 0x87269729 = sharePrice()
```

### Fill a quote (seller side, `cast`)

```bash
cast send $HBARX "approve(address,uint256)" $VAULT 2500000000000 --private-key $SELLER_KEY --rpc-url $RPC
cast send $VAULT "fillQuote((address,address,uint256,uint128,uint128,uint64,uint64,bytes32),bytes)" \
  "($SELLER,$HBARX,2500000000000,128000000,129000000,77,1765201327,$PROOF_HASH)" $SIG \
  --private-key $SELLER_KEY --rpc-url $RPC --gas-limit 900000
```

### Deposit (depositor side)

```bash
# value is in wei units for the relay: 20,000 HBAR = 20000 * 1e18 weibar
cast send $VAULT "deposit()" --value 20000ether --private-key $DEPOSITOR_KEY --rpc-url $RPC
```

### Rust (alloy, as used by `merc-chain`)

```rust
alloy::sol!(
    #[sol(rpc)]
    IMercVault,
    "../contracts/out/IMercVault.sol/IMercVault.json"
);

let vault = IMercVault::new(vault_address, provider.clone());
let rate = vault.rateOf(hbarx).call().await?;
let tx = vault
    .setBands(hbarx, buy, sell, proof_hash)
    .gas(1_500_000)
    .send()
    .await?
    .get_receipt()
    .await?;
```

### Events from the mirror node

```bash
curl -s "https://testnet.mirrornode.hedera.com/api/v1/contracts/$VAULT/results/logs?topic0=0x159e3ea4d482d2887f90c28bacc438c9a39c9b2f8062aad3beb88c0a8a615f51&order=desc&limit=25"
```

---

## 8. Gas guidance

| Call | Suggested gas limit |
|---|---|
| `setBands` | 1,500,000 (position mint or modify) |
| `fillQuote` | 900,000 |
| `redeem` (HBARX, schedules collection) | 800,000 |
| `watchdog` | 600,000 |
| `heartbeat` | 400,000 |
| `deposit` | 500,000 |
| `settle` | 2,000,000 |

Hedera charges at least 80% of the gas limit. Measure real usage on testnet and update this table.

---

## 9. Regenerating this page

```bash
cd contracts
forge build
forge inspect IMercVault methodIdentifiers   # function selectors
forge inspect IMercVault events              # event topics
forge inspect IMercVault errors              # error selectors
forge doc --out ../docs/contracts/generated  # NatSpec HTML/Markdown
```

Update the tables above in the same PR as the interface change.
