// SPDX-License-Identifier: GPL-3.0-only
pragma solidity 0.8.30;

/// @title IMercVault
/// @author Merc
/// @notice External interface of MercVault, the Hedera contract that holds all Merc funds,
/// places quote bands, settles RFQ quotes, hedges with the issuing protocols and issues mHBAR
/// shares to depositors.
/// @dev Units used everywhere in this interface:
/// - Prices are `uint256` fixed point with 8 decimals (`PRICE_SCALE = 1e8`). 1.2775 = 127_750_000.
///   A price is "underlying per token": HBAR per HBARX, or SAUCE per xSAUCE.
/// - Amounts are token base units (HBAR, HBARX, WHBAR, mHBAR: 8 decimals; SAUCE, xSAUCE: 6).
/// - Native HBAR inside the EVM is in tinybars (8 decimals). The JSON-RPC relay shows weibars
///   (1 tinybar = 1e10 weibar) to clients; contracts never see weibars.
/// - Basis points (`bps`) are parts of 10_000.
/// Roles: `AGENT_ROLE` (the Merc agent account), `GUARDIAN_ROLE` (human EOA), and the vault itself
/// (scheduled self-calls through the Hedera Schedule Service, HIP-1215).
/// Full reference: docs/contracts/ABI.md.
interface IMercVault {
    /*//////////////////////////////////////////////////////////////
                                 TYPES
    //////////////////////////////////////////////////////////////*/

    /// @notice One liquidity range on a SaucerSwap V2 pool.
    /// @param lower Lower price edge, 1e8 scale.
    /// @param upper Upper price edge, 1e8 scale. Must be greater than `lower`.
    /// @param amount Input amount the range holds: underlying for a buy band, token for a sell
    /// band. Zero removes the band.
    struct Band {
        uint128 lower;
        uint128 upper;
        uint256 amount;
    }

    /// @notice A firm RFQ quote signed by the agent key (EIP-712, domain "MercVault", version "1").
    /// @param seller The only address allowed to fill the quote.
    /// @param token The token Merc buys (HBARX or xSAUCE).
    /// @param amount Token amount Merc buys, base units.
    /// @param price Price Merc pays, 1e8 scale.
    /// @param bound Highest price Lean proved safe for this card. `price` must not exceed it.
    /// @param nonce Single-use quote number.
    /// @param expiry Unix time after which the quote is void.
    /// @param proofHash Hash of the card, plan and Lean result posted to HCS before signing.
    struct Quote {
        address seller;
        address token;
        uint256 amount;
        uint128 price;
        uint128 bound;
        uint64 nonce;
        uint64 expiry;
        bytes32 proofHash;
    }

    /// @notice Risk limits the guardian sets. The watchdog and every agent call check them.
    /// @param inventoryNavBps Largest token inventory as a share of NAV (3000 = 30%).
    /// @param dailyLossBps Largest loss in one settle period as a share of NAV.
    /// @param maxPoolDiscountBps Pool price below redemption value that trips the watchdog.
    /// @param performanceFeeBps Fee on depositor profit (2000 = 20%).
    /// @param minMargin Smallest margin `m` between a quote price and the redemption value, 1e8.
    /// @param guardianAbove Band or quote size (in HBAR value, 8 decimals) above which the
    /// guardian must approve.
    /// @param depositCap Largest total deposits from outside depositors, in HBAR (8 decimals).
    /// @param windDownFloor NAV below which the vault winds down by itself.
    /// @param heartbeatTimeout Seconds without a heartbeat before the watchdog trips.
    /// @param deadManDelay Seconds after a heartbeat at which the dead man's switch fires.
    /// @param watchdogInterval Seconds between scheduled watchdog runs.
    struct Limits {
        uint16 inventoryNavBps;
        uint16 dailyLossBps;
        uint16 maxPoolDiscountBps;
        uint16 performanceFeeBps;
        uint128 minMargin;
        uint256 guardianAbove;
        uint256 depositCap;
        uint256 windDownFloor;
        uint32 heartbeatTimeout;
        uint32 deadManDelay;
        uint32 watchdogInterval;
    }

    /// @notice Configuration of one quoted token.
    /// @param underlying The asset the token redeems into (WHBAR for HBARX, SAUCE for xSAUCE).
    /// @param pool The SaucerSwap V2 pool where bands are placed.
    /// @param stakingTarget Stader staking contract or the Infinity Pool.
    /// @param instantRedeem True for xSAUCE (leave() pays at once), false for HBARX (about 1 day).
    /// @param enabled False stops all quoting for this token.
    struct TokenConfig {
        address underlying;
        address pool;
        address stakingTarget;
        bool instantRedeem;
        bool enabled;
    }

    /// @notice A pending HBARX unstake at Stader.
    /// @param token The token being redeemed.
    /// @param amount Token amount unstaked.
    /// @param readyAt Earliest time `completeWithdrawal` can succeed.
    /// @param schedule Address of the scheduled `completeWithdrawal` call.
    /// @param done True after the underlying was collected.
    struct Withdrawal {
        address token;
        uint256 amount;
        uint64 readyAt;
        address schedule;
        bool done;
    }

    /*//////////////////////////////////////////////////////////////
                                 EVENTS
    //////////////////////////////////////////////////////////////*/

    /// @notice Bands for `token` were placed or moved.
    /// @param token The quoted token.
    /// @param buy The new buy band.
    /// @param sell The new sell band.
    /// @param proofHash Hash of the card, plan and Lean result on HCS.
    event BandsSet(address indexed token, Band buy, Band sell, bytes32 indexed proofHash);

    /// @notice The buy band for `token` was removed.
    /// @param token The quoted token.
    /// @param by Caller: agent, guardian, or the vault itself (watchdog or dead man's switch).
    /// @param reasons Watchdog reason bitmask, 0 when pulled on purpose.
    event BuySidePulled(address indexed token, address indexed by, uint256 reasons);

    /// @notice Both bands moved to follow a new redemption value.
    /// @param token The quoted token.
    /// @param oldRate Redemption value at the previous centring, 1e8.
    /// @param newRate Redemption value now, 1e8.
    event Recentered(address indexed token, uint256 oldRate, uint256 newRate);

    /// @notice An RFQ quote was filled.
    /// @param quoteHash EIP-712 digest of the quote.
    /// @param seller The seller who filled it.
    /// @param token The token bought.
    /// @param amount Token amount bought.
    /// @param price Price paid, 1e8.
    /// @param proofHash The quote's proof hash.
    event QuoteFilled(
        bytes32 indexed quoteHash,
        address indexed seller,
        address indexed token,
        uint256 amount,
        uint256 price,
        bytes32 proofHash
    );

    /// @notice Fresh tokens were minted at the issuer at redemption value.
    /// @param token The token minted.
    /// @param underlyingIn Underlying spent.
    /// @param tokensOut Tokens received.
    event Minted(address indexed token, uint256 underlyingIn, uint256 tokensOut);

    /// @notice Tokens were redeemed at the issuer.
    /// @param token The token redeemed.
    /// @param amount Token amount redeemed.
    /// @param withdrawalId Id of the pending withdrawal, 0 for instant redemptions.
    /// @param underlyingOut Underlying received now (0 for HBARX, paid later).
    event Redeemed(
        address indexed token, uint256 amount, uint256 indexed withdrawalId, uint256 underlyingOut
    );

    /// @notice A pending withdrawal was collected.
    /// @param withdrawalId The withdrawal id.
    /// @param underlyingOut Underlying received.
    event WithdrawalCompleted(uint256 indexed withdrawalId, uint256 underlyingOut);

    /// @notice The watchdog found broken invariants.
    /// @param reasons Bitmask of `REASON_*` values.
    event WatchdogTripped(uint256 reasons);

    /// @notice The agent proved it is alive.
    /// @param deadline Time at which the dead man's switch now fires.
    /// @param schedule Address of the scheduled switch call.
    event Heartbeat(uint64 deadline, address schedule);

    /// @notice Buying was turned back on after a trip.
    /// @param token The quoted token.
    /// @param proofHash Hash of the fresh proof.
    /// @param by Agent or guardian.
    event Resumed(address indexed token, bytes32 indexed proofHash, address indexed by);

    /// @notice A depositor received mHBAR shares.
    /// @param depositor The depositor.
    /// @param hbarIn HBAR deposited, tinybars.
    /// @param sharesOut mHBAR minted.
    /// @param sharePrice Share price used, 1e8.
    event Deposited(
        address indexed depositor, uint256 hbarIn, uint256 sharesOut, uint256 sharePrice
    );

    /// @notice A holder locked shares for withdrawal at the next settle.
    /// @param holder The holder.
    /// @param requestId Queue id.
    /// @param shares mHBAR locked.
    event WithdrawRequested(address indexed holder, uint256 indexed requestId, uint256 shares);

    /// @notice A withdrawal request was paid.
    /// @param holder The holder.
    /// @param requestId Queue id.
    /// @param hbarOut HBAR paid after the fee, tinybars.
    /// @param fee Performance fee kept, tinybars.
    event WithdrawPaid(
        address indexed holder, uint256 indexed requestId, uint256 hbarOut, uint256 fee
    );

    /// @notice The daily settle ran.
    /// @param day Settle number since deployment.
    /// @param nav Vault value after settle, HBAR (8 decimals).
    /// @param sharePrice Share price after settle, 1e8.
    /// @param feesCollected Pool trading fees collected, HBAR value.
    event Settled(uint256 indexed day, uint256 nav, uint256 sharePrice, uint256 feesCollected);

    /// @notice Balances for the HCS ledger.
    /// @param day Settle number.
    /// @param hbar HBAR and WHBAR held.
    /// @param hbarx HBARX held.
    /// @param pendingHbar HBAR value of pending HBARX withdrawals.
    /// @param sauce SAUCE held.
    /// @param xsauce xSAUCE held.
    /// @param positionsValue HBAR value of all pool positions.
    event Snapshot(
        uint256 indexed day,
        uint256 hbar,
        uint256 hbarx,
        uint256 pendingHbar,
        uint256 sauce,
        uint256 xsauce,
        uint256 positionsValue
    );

    /// @notice The guardian changed the limits.
    /// @param limits The new limits.
    event LimitsUpdated(Limits limits);

    /// @notice The guardian configured a token.
    /// @param token The token.
    /// @param config The new configuration.
    event TokenConfigured(address indexed token, TokenConfig config);

    /// @notice The guardian stopped all trading.
    /// @param by The guardian.
    event EmergencyStopped(address indexed by);

    /// @notice The vault started winding down.
    /// @param reason 1 = guardian, 2 = NAV below floor.
    event WindDownStarted(uint8 reason);

    /// @notice The guardian created the mHBAR share token.
    /// @param token The HTS token.
    event ShareTokenCreated(address indexed token);

    /// @notice The guardian set the SAUCE price oracle for NAV.
    /// @param sauce The SAUCE token.
    /// @param pool The SaucerSwap V2 pool whose tick oracle gives the SAUCE price in WHBAR.
    event SauceOracleSet(address indexed sauce, address indexed pool);

    /// @notice A Hedera system contract call returned an error code.
    /// @param target 0x167 (HTS) or 0x16b (schedule service).
    /// @param responseCode The Hedera response code.
    event SystemCallFailed(address indexed target, int64 responseCode);

    /*//////////////////////////////////////////////////////////////
                                 ERRORS
    //////////////////////////////////////////////////////////////*/

    /// @notice The token is not configured or is disabled.
    /// @param token The token.
    error TokenNotEnabled(address token);

    /// @notice A band sits on the wrong side of the redemption value or has `lower >= upper`.
    /// @param token The token.
    /// @param isBuy True for the buy band.
    /// @param edge The offending edge, 1e8.
    /// @param rate The redemption value, 1e8.
    error BandWrongSide(address token, bool isBuy, uint256 edge, uint256 rate);

    /// @notice A band or quote is above the size the caller may place.
    /// @param size Requested size, HBAR value.
    /// @param max Allowed size.
    error SizeAboveLimit(uint256 size, uint256 max);

    /// @notice Buying is paused for this token until `resume`.
    /// @param token The token.
    error BuySidePaused(address token);

    /// @notice The quote has expired.
    /// @param expiry The quote's expiry.
    error QuoteExpired(uint64 expiry);

    /// @notice The quote nonce was already used.
    /// @param nonce The nonce.
    error QuoteNonceUsed(uint64 nonce);

    /// @notice The quote price exceeds its proven bound, or the bound exceeds `rate - minMargin`.
    /// @param price The quote price.
    /// @param bound The highest allowed price.
    error QuotePriceTooHigh(uint256 price, uint256 bound);

    /// @notice The signature is not from the agent, or `msg.sender` is not the quote's seller.
    error QuoteNotAuthorized();

    /// @notice Inventory would exceed the NAV share limit.
    /// @param inventory Inventory after the action, HBAR value.
    /// @param cap The limit, HBAR value.
    error InventoryCapExceeded(uint256 inventory, uint256 cap);

    /// @notice The loss in this settle period exceeds the daily cap.
    /// @param loss The loss, HBAR value.
    /// @param cap The cap.
    error DailyLossExceeded(uint256 loss, uint256 cap);

    /// @notice The withdrawal is not ready or is already done.
    /// @param withdrawalId The id.
    /// @param readyAt Earliest completion time.
    error WithdrawalNotReady(uint256 withdrawalId, uint64 readyAt);

    /// @notice The deposit would exceed the deposit cap, or the depositor has no KYC on mHBAR.
    /// @param depositor The depositor.
    error DepositNotAllowed(address depositor);

    /// @notice The first deposit is below the minimum.
    /// @param minimum The smallest first deposit, tinybars.
    error DepositTooSmall(uint256 minimum);

    /// @notice The vault is stopped or winding down.
    error VaultStopped();

    /// @notice The mHBAR share token does not exist yet (the guardian calls `createShareToken`).
    error ShareTokenNotCreated();

    /// @notice The mHBAR share token exists already.
    /// @param token The existing token.
    error ShareTokenExists(address token);

    /// @notice NAV cannot be computed: a rate, a position or the SAUCE price is unreadable.
    error NavUnavailable();

    /// @notice An amount argument is zero.
    error ZeroAmount();

    /// @notice A watchdog invariant fails, so buying cannot resume.
    /// @param reasons Bitmask of `REASON_*` values that failed.
    error InvariantsBroken(uint256 reasons);

    /// @notice The agent called `settle` before the scheduled run is due. Only the guardian and
    /// the vault itself may settle early, because a settle resets the daily loss basis.
    /// @param dueAt Second from which the agent may settle.
    error SettleNotDue(uint64 dueAt);

    /// @notice A bps limit is above 10,000 (100%).
    error LimitOutOfRange();

    /// @notice A Hedera system contract call failed and the action cannot continue.
    /// @param target 0x167 or 0x16b.
    /// @param responseCode The Hedera response code.
    error SystemCallReverted(address target, int64 responseCode);

    /*//////////////////////////////////////////////////////////////
                                QUOTING
    //////////////////////////////////////////////////////////////*/

    /// @notice Places or moves the buy and sell bands for `token`.
    /// @dev Agent only. Reverts if the buy band's upper edge is not below the redemption value
    /// minus `minMargin`, if the sell band's lower edge is not above the redemption value, if
    /// sizes break the limits, or if buying is paused (a zero-amount buy band is always allowed).
    /// Sizes above `guardianAbove` must arrive as a scheduled transaction the guardian signed.
    /// @param token The quoted token.
    /// @param buy The buy band.
    /// @param sell The sell band.
    /// @param proofHash Hash of the card, plan and Lean result already posted to HCS.
    function setBands(
        address token,
        Band calldata buy,
        Band calldata sell,
        bytes32 proofHash
    ) external;

    /// @notice Removes the buy band for `token` and pauses buying until `resume`.
    /// @dev Callable by the agent, the guardian, or the vault itself (watchdog, dead man's switch).
    /// Never reverts on an already empty band.
    /// @param token The quoted token, or `address(0)` for every token.
    function pullBuySide(
        address token
    ) external;

    /// @notice Moves both bands so their distance to the redemption value stays the same.
    /// @dev Agent or the vault itself (scheduled daily after the xSAUCE ratio update).
    /// @param token The quoted token.
    function recenter(
        address token
    ) external;

    /*//////////////////////////////////////////////////////////////
                                  RFQ
    //////////////////////////////////////////////////////////////*/

    /// @notice Sells `quote.amount` of `quote.token` to the vault at `quote.price`, in one call.
    /// @dev Anyone can call; `msg.sender` must equal `quote.seller`. The seller must approve the
    /// token first (HTS allowance). Checks: agent signature, expiry, unused nonce,
    /// `price <= bound`, `bound <= rate - minMargin`, size and inventory limits.
    /// Pays HBAR (tinybars) for HBARX, or SAUCE for xSAUCE.
    /// @param quote The signed quote.
    /// @param signature 65-byte ECDSA signature of `quoteDigest(quote)` by an `AGENT_ROLE` key.
    /// @return paid Underlying paid to the seller.
    function fillQuote(
        Quote calldata quote,
        bytes calldata signature
    ) external returns (uint256 paid);

    /// @notice EIP-712 digest the agent signs for `quote`.
    /// @param quote The quote.
    /// @return digest The typed-data hash.
    function quoteDigest(
        Quote calldata quote
    ) external view returns (bytes32 digest);

    /// @notice Whether a quote nonce was used.
    /// @param nonce The nonce.
    /// @return used True if used.
    function nonceUsed(
        uint64 nonce
    ) external view returns (bool used);

    /*//////////////////////////////////////////////////////////////
                                HEDGING
    //////////////////////////////////////////////////////////////*/

    /// @notice Mints fresh tokens at the issuer at redemption value to restock the sell side.
    /// @dev Agent only. HBARX: stake HBAR at Stader. xSAUCE: enter the Infinity Pool.
    /// @param token The token to mint.
    /// @param underlyingAmount Underlying to spend.
    /// @return tokensOut Tokens received.
    function mintAtValue(
        address token,
        uint256 underlyingAmount
    ) external returns (uint256 tokensOut);

    /// @notice Redeems tokens at the issuer.
    /// @dev Agent only. xSAUCE: leave the Infinity Pool, paid at once. HBARX: unstake at Stader
    /// and schedule `completeWithdrawal` for `readyAt` plus a buffer.
    /// @param token The token to redeem.
    /// @param amount Token amount.
    /// @return withdrawalId Pending withdrawal id, 0 if paid at once.
    function redeem(
        address token,
        uint256 amount
    ) external returns (uint256 withdrawalId);

    /// @notice Collects a finished HBARX unstake.
    /// @dev Anyone can call after `readyAt`; normally the scheduled call does it.
    /// @param withdrawalId The id returned by `redeem`.
    function completeWithdrawal(
        uint256 withdrawalId
    ) external;

    /*//////////////////////////////////////////////////////////////
                                 SAFETY
    //////////////////////////////////////////////////////////////*/

    /// @notice Checks every invariant, pulls the buy side if one fails, and schedules itself again.
    /// @dev Anyone can call. Invariants: rate and ratio never fall, token keys/pause and watched
    /// code hashes unchanged, pool price not more than `maxPoolDiscountBps` below the rate,
    /// heartbeat fresh, inventory and daily loss within limits.
    /// @return reasons Bitmask of failed invariants, 0 if all hold.
    function watchdog() external returns (uint256 reasons);

    /// @notice Proves the agent is alive and moves the dead man's switch forward.
    /// @dev Agent only. Deletes the pending switch schedule and creates a new one at
    /// `block.timestamp + deadManDelay`.
    function heartbeat() external;

    /// @notice Turns buying back on for `token` after a pull or a watchdog trip.
    /// @dev Agent if the token's buy size is at or below `guardianAbove`, otherwise guardian.
    /// The watchdog must pass at the time of the call; otherwise it reverts with
    /// `InvariantsBroken`.
    /// @param token The token.
    /// @param proofHash Hash of the fresh proof on HCS.
    function resume(
        address token,
        bytes32 proofHash
    ) external;

    /// @notice Stops all trading at once. Guardian only.
    function emergencyStop() external;

    /// @notice Starts the wind-down: pulls all bands, redeems inventory, pays all holders at the
    /// next settle. Guardian, or the vault itself when NAV falls below `windDownFloor`.
    function windDown() external;

    /// @notice Sets the risk limits. Guardian only. Reverts with `LimitOutOfRange` when a bps
    /// limit is above 10,000.
    /// @param limits The new limits.
    function setLimits(
        Limits calldata limits
    ) external;

    /// @notice Adds or changes a quoted token. Guardian only. Associates the token with the
    /// vault through HTS on first use.
    /// @param token The token.
    /// @param config Its configuration.
    function setTokenConfig(
        address token,
        TokenConfig calldata config
    ) external;

    /*//////////////////////////////////////////////////////////////
                                POOLING
    //////////////////////////////////////////////////////////////*/

    /// @notice Creates the mHBAR HTS share token. Guardian only, once.
    /// @dev The vault is treasury and supply key. The guardian's key is the KYC key, so only the
    /// guardian can allow depositors. Send HBAR for the creation fee; HTS keeps what it needs.
    /// After the call, the guardian grants KYC to the vault natively if HTS reports it missing.
    /// @param kycKey Compressed ECDSA secp256k1 public key (33 bytes) of the guardian.
    /// @return token The new share token.
    function createShareToken(
        bytes calldata kycKey
    ) external payable returns (address token);

    /// @notice Sets the pool whose tick oracle prices SAUCE for NAV. Guardian only.
    /// @dev The pool must pair `sauce` with WHBAR. The 30 minute average must be readable now.
    /// @param sauce The SAUCE token (the underlying of xSAUCE).
    /// @param pool The SaucerSwap V2 SAUCE/WHBAR pool.
    function setSauceOracle(
        address sauce,
        address pool
    ) external;

    /// @notice Deposits HBAR and mints mHBAR shares at the current share price.
    /// @dev The depositor needs KYC on mHBAR (testnet allowlist) and the deposit cap must allow
    /// it. Usually reached through a scheduled transaction the depositor signs (UCP checkout).
    /// @return shares mHBAR minted.
    function deposit() external payable returns (uint256 shares);

    /// @notice Locks `shares` for payout at the next settle.
    /// @param shares mHBAR to redeem.
    /// @return requestId Queue id.
    function requestWithdraw(
        uint256 shares
    ) external returns (uint256 requestId);

    /// @notice Vault value in HBAR (8 decimals): HBAR + HBARX*R + pending + (SAUCE + xSAUCE*rho)
    /// * SAUCE TWAP + positions. Never uses spot pool prices for HBARX or xSAUCE.
    /// @return value NAV in HBAR base units.
    function nav() external view returns (uint256 value);

    /// @notice NAV per mHBAR share, 1e8.
    /// @return price The share price.
    function sharePrice() external view returns (uint256 price);

    /// @notice The mHBAR HTS token address.
    /// @return token The share token.
    function shareToken() external view returns (address token);

    /*//////////////////////////////////////////////////////////////
                                 BOOKS
    //////////////////////////////////////////////////////////////*/

    /// @notice Collects fills and pool fees into the vault, pays queued withdrawals and charges
    /// performance fees. Scheduled daily by the vault. The guardian may call it at any time; the
    /// agent only when the scheduled run is due (`SettleNotDue`), because a settle resets the
    /// daily loss basis.
    function settle() external;

    /// @notice Emits `Snapshot` with all balances for the HCS ledger. Agent or the vault itself.
    function snapshot() external;

    /*//////////////////////////////////////////////////////////////
                                 VIEWS
    //////////////////////////////////////////////////////////////*/

    /// @notice Redemption value of `token` read from the issuer, 1e8, rounded down.
    /// @param token HBARX or xSAUCE.
    /// @return rate R for HBARX, rho for xSAUCE.
    function rateOf(
        address token
    ) external view returns (uint256 rate);

    /// @notice Current bands of `token`.
    /// @param token The token.
    /// @return buy The buy band.
    /// @return sell The sell band.
    function bandsOf(
        address token
    ) external view returns (Band memory buy, Band memory sell);

    /// @notice SaucerSwap V2 position NFT serials (SSV2-LP) that hold the bands of `token`.
    /// @param token The token.
    /// @return buyPosition Serial of the buy band position, 0 if none.
    /// @return sellPosition Serial of the sell band position, 0 if none.
    function positionsOf(
        address token
    ) external view returns (uint256 buyPosition, uint256 sellPosition);

    /// @notice Whether buying is paused for `token`.
    /// @param token The token.
    /// @return paused True if paused.
    function buyPaused(
        address token
    ) external view returns (bool paused);

    /// @notice The current limits.
    /// @return current The limits.
    function limits() external view returns (Limits memory current);

    /// @notice A pending or finished withdrawal.
    /// @param withdrawalId The id.
    /// @return withdrawal Its data.
    function withdrawalOf(
        uint256 withdrawalId
    ) external view returns (Withdrawal memory withdrawal);

    /// @notice Time of the last heartbeat and of the pending dead man's switch.
    /// @return last Last heartbeat time.
    /// @return deadline Switch fire time.
    function heartbeatInfo() external view returns (uint64 last, uint64 deadline);
}
