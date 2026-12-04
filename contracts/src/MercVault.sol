// SPDX-License-Identifier: MIT
pragma solidity 0.8.30;

import {MercVaultStorage as S} from "./MercVaultStorage.sol";
import {InfinityPoolAdapter} from "./adapters/InfinityPoolAdapter.sol";
import {SaucerV2Adapter} from "./adapters/SaucerV2Adapter.sol";
import {StaderAdapter} from "./adapters/StaderAdapter.sol";
import {IMercVault} from "./interfaces/IMercVault.sol";
import {FixedPoint} from "./libraries/FixedPoint.sol";
import {HederaSchedule} from "./libraries/HederaSchedule.sol";
import {HederaTokens} from "./libraries/HederaTokens.sol";
import {
    AccessControlUpgradeable
} from "@openzeppelin/contracts-upgradeable/access/AccessControlUpgradeable.sol";
import {Initializable} from "@openzeppelin/contracts-upgradeable/proxy/utils/Initializable.sol";
import {UUPSUpgradeable} from "@openzeppelin/contracts-upgradeable/proxy/utils/UUPSUpgradeable.sol";
import {IERC20} from "@openzeppelin/contracts/token/ERC20/IERC20.sol";
import {SafeERC20} from "@openzeppelin/contracts/token/ERC20/utils/SafeERC20.sol";
import {ReentrancyGuardTransient} from "@openzeppelin/contracts/utils/ReentrancyGuardTransient.sol";
import {ECDSA} from "@openzeppelin/contracts/utils/cryptography/ECDSA.sol";
import {SafeCast} from "@openzeppelin/contracts/utils/math/SafeCast.sol";

/// @title MercVault
/// @author Merc
/// @notice Holds all Merc funds on Hedera, places SaucerSwap V2 quote bands for the agent and
/// enforces every safety rule on-chain: band sides, size limits, the watchdog and the dead man's
/// switch.
/// @dev UUPS proxy with ERC-7201 storage (`MercVaultStorage`). Protocol calls go through linked
/// adapter libraries; Hedera system calls go through `HederaTokens` and `HederaSchedule`.
/// This version holds the M1 and M5 scope: roles, limits, token config, quoting, safety, RFQ
/// settlement and hedging. Pooling and books (M6) revert with `NotImplemented`. The inventory
/// and daily loss checks (watchdog bits 6 and 7, and the same limits in `fillQuote`) need NAV
/// and arrive with M6. Until then the size checks count a quote or band in underlying base
/// units, which is exact for HBAR-based tokens only.
/// @custom:security-contact security@merc.invalid
contract MercVault is
    IMercVault,
    Initializable,
    AccessControlUpgradeable,
    UUPSUpgradeable,
    ReentrancyGuardTransient
{
    /// @notice Role of the Merc agent account: trade, set bands, heartbeat.
    bytes32 public constant AGENT_ROLE = keccak256("AGENT_ROLE");
    /// @notice Role of the human guardian: limits, tokens, large actions, stop, upgrade.
    bytes32 public constant GUARDIAN_ROLE = keccak256("GUARDIAN_ROLE");

    /// @notice Watchdog bit: Stader R is below the last recorded R.
    uint256 public constant REASON_RATE_FELL = 1 << 0;
    /// @notice Watchdog bit: Infinity Pool rho is below the last recorded rho.
    uint256 public constant REASON_RATIO_FELL = 1 << 1;
    /// @notice Watchdog bit: a token key of a quoted token changed.
    uint256 public constant REASON_KEYS_CHANGED = 1 << 2;
    /// @notice Watchdog bit: the code of a staking target or pool changed.
    uint256 public constant REASON_CODE_CHANGED = 1 << 3;
    /// @notice Watchdog bit: the pool price is more than `maxPoolDiscountBps` below the rate.
    uint256 public constant REASON_POOL_DISCOUNT = 1 << 4;
    /// @notice Watchdog bit: no heartbeat for more than `heartbeatTimeout`.
    uint256 public constant REASON_HEARTBEAT_STALE = 1 << 5;
    /// @notice Watchdog bit: inventory above `inventoryNavBps` of NAV (checked from M6).
    uint256 public constant REASON_INVENTORY = 1 << 6;
    /// @notice Watchdog bit: daily loss above `dailyLossBps` (checked from M6).
    uint256 public constant REASON_DAILY_LOSS = 1 << 7;

    /// @notice Gas limit of the scheduled watchdog run.
    uint256 public constant WATCHDOG_GAS = 1_000_000;
    /// @notice Gas limit of the scheduled dead man's switch.
    uint256 public constant SWITCH_GAS = 1_000_000;
    /// @notice Gas limit of the scheduled `completeWithdrawal`.
    uint256 public constant COMPLETE_GAS = 1_000_000;
    /// @notice Seconds Stader needs to finish an unstake (about one day).
    uint256 public constant WITHDRAW_DELAY = 1 days;
    /// @notice Seconds added to `readyAt` before the scheduled completion runs.
    uint256 public constant WITHDRAW_BUFFER = 1 hours;

    /// @notice EIP-712 domain type hash.
    bytes32 public constant DOMAIN_TYPEHASH = keccak256(
        "EIP712Domain(string name,string version,uint256 chainId,address verifyingContract)"
    );
    /// @notice EIP-712 type hash of an RFQ quote.
    bytes32 public constant QUOTE_TYPEHASH = keccak256(
        "Quote(address seller,address token,uint256 amount,uint128 price,uint128 bound,"
        "uint64 nonce,uint64 expiry,bytes32 proofHash)"
    );
    /// @notice EIP-712 domain name hash ("MercVault").
    bytes32 private constant _NAME_HASH = keccak256("MercVault");
    /// @notice EIP-712 domain version hash ("1").
    bytes32 private constant _VERSION_HASH = keccak256("1");

    /// @notice The function belongs to a later milestone (M6) and is not built yet.
    error NotImplemented();

    /// @notice The vault could not send native HBAR to `to`.
    /// @param to The receiver.
    /// @param amount The amount, tinybars.
    error NativeTransferFailed(address to, uint256 amount);

    /// @notice Accepts native HBAR (tinybars), for example from Stader withdrawals.
    receive() external payable {}

    /// @notice Locks the implementation; only the proxy is initialized.
    /// @custom:oz-upgrades-unsafe-allow constructor
    constructor() {
        _disableInitializers();
    }

    /*//////////////////////////////////////////////////////////////
                                 SETUP
    //////////////////////////////////////////////////////////////*/

    /// @notice Sets roles, limits and the SaucerSwap V2 position manager, and associates the
    /// vault with the position NFT token.
    /// @dev Called once through the proxy. The guardian also gets `DEFAULT_ADMIN_ROLE`, so it
    /// can rotate the agent key.
    /// @param agent The Merc agent account (ECDSA).
    /// @param guardian The human guardian EOA (ECDSA).
    /// @param initialLimits The first risk limits.
    /// @param positionManager SaucerSwap V2 NonfungiblePositionManager.
    /// @param positionNft HTS token of the V2 position NFTs (SSV2-LP).
    /// @custom:emits LimitsUpdated
    function initialize(
        address agent,
        address guardian,
        Limits calldata initialLimits,
        address positionManager,
        address positionNft
    ) external initializer {
        __AccessControl_init();
        _grantRole(DEFAULT_ADMIN_ROLE, guardian);
        _grantRole(GUARDIAN_ROLE, guardian);
        _grantRole(AGENT_ROLE, agent);
        S.Layout storage s = S.layout();
        s.limits = initialLimits;
        s.positionManager = positionManager;
        s.positionNft = positionNft;
        HederaTokens.associate(positionNft);
        emit LimitsUpdated(initialLimits);
    }

    /*//////////////////////////////////////////////////////////////
                                QUOTING
    //////////////////////////////////////////////////////////////*/

    /// @inheritdoc IMercVault
    /// @dev The guardian may also call it; a guardian-signed scheduled transaction arrives with
    /// the guardian as `msg.sender`, and only then may the size exceed `guardianAbove`.
    function setBands(
        address token,
        Band calldata buy,
        Band calldata sell,
        bytes32 proofHash
    ) external nonReentrant {
        bool isGuardian = hasRole(GUARDIAN_ROLE, msg.sender);
        if (!isGuardian) _checkRole(AGENT_ROLE);
        S.Layout storage s = S.layout();
        _requireLive(s);
        TokenConfig memory cfg = _enabledConfig(s, token);
        uint256 rate = _rate(token, cfg);
        _checkBands(s, token, buy, sell, rate);
        uint256 sellValue = FixedPoint.mulDivUp(sell.amount, rate, FixedPoint.PRICE_SCALE);
        uint256 size = buy.amount + sellValue;
        if (!isGuardian && size > s.limits.guardianAbove) {
            revert SizeAboveLimit(size, s.limits.guardianAbove);
        }
        _replaceBands(s, token, cfg, buy, sell, rate);
        emit BandsSet(token, buy, sell, proofHash);
    }

    /// @inheritdoc IMercVault
    function pullBuySide(
        address token
    ) external nonReentrant {
        _checkAgentGuardianOrSelf();
        S.Layout storage s = S.layout();
        if (token != address(0)) {
            _pullBuy(s, token, 0);
            return;
        }
        uint256 n = s.tokenList.length;
        for (uint256 i = 0; i < n; ++i) {
            _pullBuy(s, s.tokenList[i], 0);
        }
    }

    /// @inheritdoc IMercVault
    /// @dev Shifts every edge by `newRate - oldRate`, so each band keeps its width and its
    /// distance to the rate. Does nothing when the rate has not moved.
    function recenter(
        address token
    ) external nonReentrant {
        if (msg.sender != address(this)) _checkRole(AGENT_ROLE);
        S.Layout storage s = S.layout();
        _requireLive(s);
        TokenConfig memory cfg = _enabledConfig(s, token);
        S.BandState storage b = s.bands[token];
        uint256 oldRate = b.centerRate;
        uint256 newRate = _rate(token, cfg);
        if (oldRate == 0 || newRate == oldRate) return;
        Band memory buy = _shift(b.buy, oldRate, newRate);
        Band memory sell = _shift(b.sell, oldRate, newRate);
        _checkBands(s, token, buy, sell, newRate);
        _replaceBands(s, token, cfg, buy, sell, newRate);
        emit Recentered(token, oldRate, newRate);
    }

    /*//////////////////////////////////////////////////////////////
                                  RFQ
    //////////////////////////////////////////////////////////////*/

    /// @inheritdoc IMercVault
    /// @dev Checks in this order: vault live, caller is the seller, not expired, nonce unused,
    /// amount above zero, `price <= bound`, token enabled and not paused, `bound + minMargin <=
    /// rate`, signer has `AGENT_ROLE`, size within `guardianAbove`. Then it marks the nonce, pulls
    /// the token and pays `amount * price / 1e8`, rounded down: native HBAR for HBARX, SAUCE for
    /// xSAUCE. The inventory and daily loss limits need NAV and arrive with M6.
    function fillQuote(
        Quote calldata quote,
        bytes calldata signature
    ) external nonReentrant returns (uint256 paid) {
        S.Layout storage s = S.layout();
        _requireLive(s);
        if (msg.sender != quote.seller) revert QuoteNotAuthorized();
        if (block.timestamp > quote.expiry) revert QuoteExpired(quote.expiry);
        if (s.nonceUsed[quote.nonce]) revert QuoteNonceUsed(quote.nonce);
        if (quote.amount == 0) revert ZeroAmount();
        if (quote.price > quote.bound) revert QuotePriceTooHigh(quote.price, quote.bound);
        TokenConfig memory cfg = _enabledConfig(s, quote.token);
        if (s.buyPaused[quote.token]) revert BuySidePaused(quote.token);
        uint256 rate = _rate(quote.token, cfg);
        uint256 maxBound = rate > s.limits.minMargin ? rate - s.limits.minMargin : 0;
        if (quote.bound > maxBound) revert QuotePriceTooHigh(quote.bound, maxBound);
        bytes32 digest = _digest(quote);
        // slither-disable-next-line unused-return
        (address signer, ECDSA.RecoverError err,) = ECDSA.tryRecover(digest, signature);
        if (err != ECDSA.RecoverError.NoError || !hasRole(AGENT_ROLE, signer)) {
            revert QuoteNotAuthorized();
        }
        _checkSize(s, FixedPoint.mulDivUp(quote.amount, rate, FixedPoint.PRICE_SCALE));
        s.nonceUsed[quote.nonce] = true;
        paid = FixedPoint.mulDivDown(quote.amount, quote.price, FixedPoint.PRICE_SCALE);
        // The caller is the seller (checked above), so the vault only pulls from the caller.
        SafeERC20.safeTransferFrom(IERC20(quote.token), msg.sender, address(this), quote.amount);
        if (cfg.instantRedeem) {
            SafeERC20.safeTransfer(IERC20(cfg.underlying), quote.seller, paid);
        } else {
            (bool ok,) = quote.seller.call{value: paid}("");
            if (!ok) revert NativeTransferFailed(quote.seller, paid);
        }
        emit QuoteFilled(
            digest, quote.seller, quote.token, quote.amount, quote.price, quote.proofHash
        );
    }

    /// @inheritdoc IMercVault
    /// @dev The domain is "MercVault", version "1", the current chain id and the proxy address.
    function quoteDigest(
        Quote calldata quote
    ) external view returns (bytes32) {
        return _digest(quote);
    }

    /// @inheritdoc IMercVault
    function nonceUsed(
        uint64 nonce
    ) external view returns (bool) {
        return S.layout().nonceUsed[nonce];
    }

    /*//////////////////////////////////////////////////////////////
                                HEDGING
    //////////////////////////////////////////////////////////////*/

    /// @inheritdoc IMercVault
    /// @dev HBARX stakes native HBAR at Stader, xSAUCE enters the Infinity Pool with SAUCE. The
    /// amount may not exceed `guardianAbove`. `tokensOut` is the change in the vault's balance.
    function mintAtValue(
        address token,
        uint256 underlyingAmount
    ) external nonReentrant onlyRole(AGENT_ROLE) returns (uint256 tokensOut) {
        if (underlyingAmount == 0) revert ZeroAmount();
        S.Layout storage s = S.layout();
        _requireLive(s);
        TokenConfig memory cfg = _enabledConfig(s, token);
        _checkSize(s, underlyingAmount);
        uint256 before = IERC20(token).balanceOf(address(this));
        if (cfg.instantRedeem) {
            InfinityPoolAdapter.enter(cfg.stakingTarget, cfg.underlying, underlyingAmount);
        } else {
            StaderAdapter.stake(cfg.stakingTarget, underlyingAmount);
        }
        tokensOut = IERC20(token).balanceOf(address(this)) - before;
        emit Minted(token, underlyingAmount, tokensOut);
    }

    /// @inheritdoc IMercVault
    /// @dev xSAUCE leaves the Infinity Pool and SAUCE arrives at once. HBARX is unstaked at
    /// Stader as request number `id - 1` (the vault is the only caller, so Stader's list for the
    /// vault grows in step with the ids), and `completeWithdrawal(id)` is scheduled at
    /// `readyAt + WITHDRAW_BUFFER`. If the schedule fails, the whole call reverts.
    function redeem(
        address token,
        uint256 amount
    ) external nonReentrant onlyRole(AGENT_ROLE) returns (uint256 withdrawalId) {
        if (amount == 0) revert ZeroAmount();
        S.Layout storage s = S.layout();
        _requireLive(s);
        TokenConfig memory cfg = _enabledConfig(s, token);
        _checkSize(s, FixedPoint.mulDivUp(amount, _rate(token, cfg), FixedPoint.PRICE_SCALE));
        if (cfg.instantRedeem) {
            uint256 before = IERC20(cfg.underlying).balanceOf(address(this));
            InfinityPoolAdapter.leave(cfg.stakingTarget, token, amount);
            emit Redeemed(
                token, amount, 0, IERC20(cfg.underlying).balanceOf(address(this)) - before
            );
            return 0;
        }
        withdrawalId = ++s.withdrawalCount;
        StaderAdapter.unStake(cfg.stakingTarget, token, amount);
        uint64 readyAt = SafeCast.toUint64(block.timestamp + WITHDRAW_DELAY);
        // slither-disable-next-line unused-return
        (address schedule,) = HederaSchedule.schedule(
            address(this),
            uint256(readyAt) + WITHDRAW_BUFFER,
            COMPLETE_GAS,
            abi.encodeCall(IMercVault.completeWithdrawal, (withdrawalId))
        );
        s.withdrawals[withdrawalId] = Withdrawal(token, amount, readyAt, schedule, false);
        emit Redeemed(token, amount, withdrawalId, 0);
    }

    /// @inheritdoc IMercVault
    /// @dev Reverts with `WithdrawalNotReady` for an unknown id, a finished withdrawal or a
    /// call before `readyAt`. Stader pays native HBAR to the vault; the event reports the change
    /// in the vault's balance. A call that does not come from the schedule deletes the schedule,
    /// so the vault pays no fee for a run that would find nothing to do.
    function completeWithdrawal(
        uint256 withdrawalId
    ) external nonReentrant {
        S.Layout storage s = S.layout();
        Withdrawal storage w = s.withdrawals[withdrawalId];
        if (w.token == address(0) || w.done || block.timestamp < w.readyAt) {
            revert WithdrawalNotReady(withdrawalId, w.readyAt);
        }
        w.done = true;
        // The delete is best effort: a schedule that already ran or expired is fine.
        // slither-disable-next-line unused-return
        if (msg.sender != address(this)) HederaSchedule.tryRemove(w.schedule);
        uint256 before = address(this).balance;
        StaderAdapter.withdraw(s.tokens[w.token].stakingTarget, withdrawalId - 1);
        emit WithdrawalCompleted(withdrawalId, address(this).balance - before);
    }

    /*//////////////////////////////////////////////////////////////
                                 SAFETY
    //////////////////////////////////////////////////////////////*/

    /// @inheritdoc IMercVault
    /// @dev Checks bits 0 to 5 (bits 6 and 7 need NAV, M6). A rate that cannot be read counts as
    /// a fall, and a pool that cannot be read counts as a discount. After the checks it records
    /// the current R and rho. A run is scheduled when none is pending and the vault is live. If
    /// scheduling fails, the watchdog emits `SystemCallFailed` and still returns, so a pull is
    /// never undone. It emits no event for a new R, rho or schedule (see MercVault.md section 6).
    function watchdog() external nonReentrant returns (uint256 reasons) {
        S.Layout storage s = S.layout();
        reasons = _checkInvariants(s, true);
        if (reasons != 0) {
            uint256 n = s.tokenList.length;
            for (uint256 i = 0; i < n; ++i) {
                _pullBuy(s, s.tokenList[i], reasons);
            }
            emit WatchdogTripped(reasons);
        }
        // A stopped vault keeps no schedule running, so it pays no more schedule fees.
        if (!s.stopped && !s.windingDown) _scheduleWatchdog(s);
    }

    /// @inheritdoc IMercVault
    /// @dev Deletes the old switch while it may still be pending (up to and including its
    /// deadline second). A switch that already ran or was deleted counts as gone. Any other
    /// refusal, of the delete or of the new schedule, reverts with
    /// `SystemCallReverted(0x16b, code)`. Reverts with `VaultStopped` after a stop.
    function heartbeat() external nonReentrant onlyRole(AGENT_ROLE) {
        S.Layout storage s = S.layout();
        _requireLive(s);
        if (s.switchSchedule != address(0) && block.timestamp <= s.switchDeadline) {
            int64 rc = HederaSchedule.tryRemove(s.switchSchedule);
            if (rc != HederaSchedule.SUCCESS && !HederaSchedule.isGone(rc)) {
                revert SystemCallReverted(HederaSchedule.HSS, rc);
            }
        }
        (address schedule, uint256 second) = HederaSchedule.schedule(
            address(this),
            block.timestamp + s.limits.deadManDelay,
            SWITCH_GAS,
            abi.encodeCall(IMercVault.pullBuySide, (address(0)))
        );
        uint64 deadline = SafeCast.toUint64(second);
        s.lastHeartbeat = SafeCast.toUint64(block.timestamp);
        s.switchSchedule = schedule;
        s.switchDeadline = deadline;
        emit Heartbeat(deadline, schedule);
    }

    /// @inheritdoc IMercVault
    function resume(
        address token,
        bytes32 proofHash
    ) external nonReentrant {
        S.Layout storage s = S.layout();
        if (!hasRole(GUARDIAN_ROLE, msg.sender)) {
            _checkRole(AGENT_ROLE);
            uint256 size = s.bands[token].buy.amount;
            if (size > s.limits.guardianAbove) revert SizeAboveLimit(size, s.limits.guardianAbove);
        }
        _requireLive(s);
        _enabledConfig(s, token);
        uint256 reasons = _checkInvariants(s, false);
        if (reasons != 0) revert InvariantsBroken(reasons);
        s.buyPaused[token] = false;
        emit Resumed(token, proofHash, msg.sender);
    }

    /// @inheritdoc IMercVault
    /// @dev Pulls every buy band, removes every sell band and blocks quoting. Only an upgrade
    /// can undo it.
    function emergencyStop() external nonReentrant onlyRole(GUARDIAN_ROLE) {
        S.Layout storage s = S.layout();
        s.stopped = true;
        uint256 n = s.tokenList.length;
        for (uint256 i = 0; i < n; ++i) {
            address token = s.tokenList[i];
            _pullBuy(s, token, 0);
            S.BandState storage b = s.bands[token];
            if (b.sellPosition == 0) {
                delete b.sell;
            } else if (SaucerV2Adapter.tryRemoveBand(s.positionManager, b.sellPosition)) {
                b.sellPosition = 0;
                delete b.sell;
            }
        }
        emit EmergencyStopped(msg.sender);
    }

    /// @inheritdoc IMercVault
    /// @dev Not built yet (M6).
    function windDown() external pure {
        revert NotImplemented();
    }

    /// @inheritdoc IMercVault
    function setLimits(
        Limits calldata newLimits
    ) external onlyRole(GUARDIAN_ROLE) {
        S.layout().limits = newLimits;
        emit LimitsUpdated(newLimits);
    }

    /// @inheritdoc IMercVault
    /// @dev Associates `token` and `config.underlying` every time (an existing association
    /// counts as done). For an enabled token it checks that `config.pool` pairs the two tokens
    /// and records the watchdog baselines: the rate, the token-key hash and the code hashes of
    /// the staking target and the pool.
    function setTokenConfig(
        address token,
        TokenConfig calldata config
    ) external nonReentrant onlyRole(GUARDIAN_ROLE) {
        if (token == address(0) || config.underlying == address(0)) revert TokenNotEnabled(token);
        S.Layout storage s = S.layout();
        HederaTokens.associate(token);
        HederaTokens.associate(config.underlying);
        if (s.tokens[token].underlying == address(0)) s.tokenList.push(token);
        if (config.enabled) {
            if (!SaucerV2Adapter.matchesPool(config.pool, token, config.underlying)) {
                revert TokenNotEnabled(token);
            }
            s.lastRate[token] = _rate(token, config);
            s.watched[token] = HederaTokens.keysHash(token);
            s.watched[config.stakingTarget] = config.stakingTarget.codehash;
            s.watched[config.pool] = config.pool.codehash;
        }
        s.tokens[token] = config;
        emit TokenConfigured(token, config);
    }

    /*//////////////////////////////////////////////////////////////
                                POOLING
    //////////////////////////////////////////////////////////////*/

    /// @inheritdoc IMercVault
    /// @dev Not built yet (M6). Reverts, so no HBAR can be sent.
    function deposit() external payable returns (uint256) {
        revert NotImplemented();
    }

    /// @inheritdoc IMercVault
    /// @dev Not built yet (M6).
    function requestWithdraw(
        uint256
    ) external pure returns (uint256) {
        revert NotImplemented();
    }

    /// @inheritdoc IMercVault
    /// @dev Not built yet (M6).
    function nav() external pure returns (uint256) {
        revert NotImplemented();
    }

    /// @inheritdoc IMercVault
    /// @dev Not built yet (M6).
    function sharePrice() external pure returns (uint256) {
        revert NotImplemented();
    }

    /// @inheritdoc IMercVault
    function shareToken() external view returns (address) {
        return S.layout().shareToken;
    }

    /*//////////////////////////////////////////////////////////////
                                 BOOKS
    //////////////////////////////////////////////////////////////*/

    /// @inheritdoc IMercVault
    /// @dev Not built yet (M6).
    function settle() external pure {
        revert NotImplemented();
    }

    /// @inheritdoc IMercVault
    /// @dev Not built yet (M6).
    function snapshot() external pure {
        revert NotImplemented();
    }

    /*//////////////////////////////////////////////////////////////
                                 VIEWS
    //////////////////////////////////////////////////////////////*/

    /// @inheritdoc IMercVault
    function rateOf(
        address token
    ) external view returns (uint256) {
        TokenConfig memory cfg = S.layout().tokens[token];
        if (cfg.underlying == address(0)) revert TokenNotEnabled(token);
        return _rate(token, cfg);
    }

    /// @inheritdoc IMercVault
    function bandsOf(
        address token
    ) external view returns (Band memory buy, Band memory sell) {
        S.BandState storage b = S.layout().bands[token];
        return (b.buy, b.sell);
    }

    /// @inheritdoc IMercVault
    function positionsOf(
        address token
    ) external view returns (uint256 buyPosition, uint256 sellPosition) {
        S.BandState storage b = S.layout().bands[token];
        return (b.buyPosition, b.sellPosition);
    }

    /// @inheritdoc IMercVault
    function buyPaused(
        address token
    ) external view returns (bool) {
        return S.layout().buyPaused[token];
    }

    /// @inheritdoc IMercVault
    function limits() external view returns (Limits memory) {
        return S.layout().limits;
    }

    /// @inheritdoc IMercVault
    function withdrawalOf(
        uint256 withdrawalId
    ) external view returns (Withdrawal memory) {
        return S.layout().withdrawals[withdrawalId];
    }

    /// @inheritdoc IMercVault
    function heartbeatInfo() external view returns (uint64 last, uint64 deadline) {
        S.Layout storage s = S.layout();
        return (s.lastHeartbeat, s.switchDeadline);
    }

    /*//////////////////////////////////////////////////////////////
                               INTERNALS
    //////////////////////////////////////////////////////////////*/

    /// @notice Upgrades are guardian only.
    /// @param newImplementation The new implementation (unused).
    function _authorizeUpgrade(
        address newImplementation
    ) internal override onlyRole(GUARDIAN_ROLE) {}

    /// @notice The EIP-712 digest of `quote` for this vault on this chain.
    /// @param quote The quote.
    /// @return The typed-data hash `keccak256(0x1901 ‖ domainSeparator ‖ structHash)`.
    function _digest(
        Quote calldata quote
    ) private view returns (bytes32) {
        bytes32 domain = keccak256(
            abi.encode(DOMAIN_TYPEHASH, _NAME_HASH, _VERSION_HASH, block.chainid, address(this))
        );
        bytes32 structHash = keccak256(
            abi.encode(
                QUOTE_TYPEHASH,
                quote.seller,
                quote.token,
                quote.amount,
                quote.price,
                quote.bound,
                quote.nonce,
                quote.expiry,
                quote.proofHash
            )
        );
        return keccak256(abi.encodePacked("\x19\x01", domain, structHash));
    }

    /// @notice Reverts if `size` is above `guardianAbove`.
    /// @param s Storage.
    /// @param size Size in underlying base units (HBAR value for HBARX).
    function _checkSize(
        S.Layout storage s,
        uint256 size
    ) private view {
        if (size > s.limits.guardianAbove) revert SizeAboveLimit(size, s.limits.guardianAbove);
    }

    /// @notice Removes the buy band of `token` (best effort) and pauses buying.
    /// @dev Never reverts. If the position cannot be removed, its id stays so a later pull can
    /// retry, and buying is still paused.
    /// @param s Storage.
    /// @param token The token.
    /// @param reasons Watchdog bits, 0 for a pull on purpose.
    function _pullBuy(
        S.Layout storage s,
        address token,
        uint256 reasons
    ) private {
        S.BandState storage b = s.bands[token];
        s.buyPaused[token] = true;
        uint256 id = b.buyPosition;
        if (id == 0) {
            delete b.buy;
        } else if (SaucerV2Adapter.tryRemoveBand(s.positionManager, id)) {
            b.buyPosition = 0;
            delete b.buy;
        }
        emit BuySidePulled(token, msg.sender, reasons);
    }

    /// @notice Removes the current positions of `token` and places `buy` and `sell`.
    /// @param s Storage.
    /// @param token The token.
    /// @param cfg Its configuration.
    /// @param buy The new buy band (amount 0 for none).
    /// @param sell The new sell band (amount 0 for none).
    /// @param rate The rate the bands were checked against, 1e8.
    function _replaceBands(
        S.Layout storage s,
        address token,
        TokenConfig memory cfg,
        Band memory buy,
        Band memory sell,
        uint256 rate
    ) private {
        S.BandState storage b = s.bands[token];
        address npm = s.positionManager;
        if (b.buyPosition != 0) SaucerV2Adapter.removeBand(npm, b.buyPosition);
        if (b.sellPosition != 0) SaucerV2Adapter.removeBand(npm, b.sellPosition);
        b.buyPosition = buy.amount == 0
            ? 0
            : SaucerV2Adapter.placeBand(
                npm, cfg.pool, token, true, buy.lower, buy.upper, buy.amount
            );
        b.sellPosition = sell.amount == 0
            ? 0
            : SaucerV2Adapter.placeBand(
                npm, cfg.pool, token, false, sell.lower, sell.upper, sell.amount
            );
        b.buy = buy;
        b.sell = sell;
        b.centerRate = rate;
    }

    /// @notice Schedules the next watchdog run unless one is pending.
    /// @param s Storage.
    function _scheduleWatchdog(
        S.Layout storage s
    ) private {
        if (block.timestamp < s.watchdogDeadline) return;
        (int64 rc, address schedule, uint256 second) = HederaSchedule.trySchedule(
            address(this),
            block.timestamp + s.limits.watchdogInterval,
            WATCHDOG_GAS,
            abi.encodeCall(IMercVault.watchdog, ())
        );
        if (rc != HederaSchedule.SUCCESS) {
            emit SystemCallFailed(HederaSchedule.HSS, rc);
            return;
        }
        s.watchdogSchedule = schedule;
        s.watchdogDeadline = SafeCast.toUint64(second);
    }

    /// @notice Runs the watchdog checks for every enabled token.
    /// @param s Storage.
    /// @param record True to store the current rates as the new baseline.
    /// @return reasons Bitmask of failed invariants.
    function _checkInvariants(
        S.Layout storage s,
        bool record
    ) private returns (uint256 reasons) {
        uint256 n = s.tokenList.length;
        for (uint256 i = 0; i < n; ++i) {
            address token = s.tokenList[i];
            TokenConfig memory cfg = s.tokens[token];
            if (!cfg.enabled) continue;
            (bool ok, uint256 rate) = _tryRate(token, cfg);
            if (!ok || rate < s.lastRate[token]) {
                reasons |= cfg.instantRedeem ? REASON_RATIO_FELL : REASON_RATE_FELL;
            }
            if (ok && record) s.lastRate[token] = rate;
            if (HederaTokens.keysHash(token) != s.watched[token]) reasons |= REASON_KEYS_CHANGED;
            if (
                cfg.stakingTarget.codehash != s.watched[cfg.stakingTarget]
                    || cfg.pool.codehash != s.watched[cfg.pool]
            ) reasons |= REASON_CODE_CHANGED;
            if (ok && _poolDiscounted(s, token, cfg.pool, rate)) reasons |= REASON_POOL_DISCOUNT;
        }
        if (block.timestamp - s.lastHeartbeat > s.limits.heartbeatTimeout) {
            reasons |= REASON_HEARTBEAT_STALE;
        }
    }

    /// @notice Whether the pool price is more than `maxPoolDiscountBps` below `rate`.
    /// @dev The pool price rounds down and the floor rounds up, so the check trips early.
    /// @param s Storage.
    /// @param token The token.
    /// @param pool Its pool.
    /// @param rate The redemption value, 1e8.
    /// @return True if discounted or unreadable.
    function _poolDiscounted(
        S.Layout storage s,
        address token,
        address pool,
        uint256 rate
    ) private view returns (bool) {
        (bool ok, uint256 price) = SaucerV2Adapter.tryPoolPrice(pool, token);
        if (!ok) return true;
        uint256 discount = s.limits.maxPoolDiscountBps;
        if (discount > FixedPoint.BPS) discount = FixedPoint.BPS;
        return price < FixedPoint.mulDivUp(rate, FixedPoint.BPS - discount, FixedPoint.BPS);
    }

    /// @notice Checks the band rules against `rate`.
    /// @param s Storage.
    /// @param token The token.
    /// @param buy The buy band.
    /// @param sell The sell band.
    /// @param rate The redemption value, 1e8.
    function _checkBands(
        S.Layout storage s,
        address token,
        Band memory buy,
        Band memory sell,
        uint256 rate
    ) private view {
        if (buy.amount != 0) {
            if (s.buyPaused[token]) revert BuySidePaused(token);
            if (buy.lower >= buy.upper) revert BandWrongSide(token, true, buy.lower, rate);
            if (uint256(buy.upper) + s.limits.minMargin > rate) {
                revert BandWrongSide(token, true, buy.upper, rate);
            }
        }
        if (sell.amount != 0) {
            if (sell.lower >= sell.upper) revert BandWrongSide(token, false, sell.lower, rate);
            if (sell.lower <= rate) revert BandWrongSide(token, false, sell.lower, rate);
        }
    }

    /// @notice Moves both edges of `band` by `newRate - oldRate`.
    /// @param band The band.
    /// @param oldRate The rate it was set at, 1e8.
    /// @param newRate The rate now, 1e8.
    /// @return moved The moved band (unchanged when empty).
    function _shift(
        Band memory band,
        uint256 oldRate,
        uint256 newRate
    ) private pure returns (Band memory moved) {
        if (band.amount == 0) return band;
        moved.amount = band.amount;
        if (newRate >= oldRate) {
            uint256 up = newRate - oldRate;
            moved.lower = SafeCast.toUint128(band.lower + up);
            moved.upper = SafeCast.toUint128(band.upper + up);
        } else {
            uint256 down = oldRate - newRate;
            // A fall larger than the edge leaves a zero edge, which the tick math rejects.
            moved.lower = band.lower > down ? SafeCast.toUint128(band.lower - down) : 0;
            moved.upper = band.upper > down ? SafeCast.toUint128(band.upper - down) : 0;
        }
    }

    /// @notice The redemption value of `token`, read from its issuer, 1e8, rounded down.
    /// @param token The token.
    /// @param cfg Its configuration.
    /// @return R for HBARX, rho for xSAUCE.
    function _rate(
        address token,
        TokenConfig memory cfg
    ) private view returns (uint256) {
        if (cfg.instantRedeem) {
            return InfinityPoolAdapter.ratio(cfg.stakingTarget, cfg.underlying, token);
        }
        return StaderAdapter.rate(cfg.stakingTarget);
    }

    /// @notice Same as `_rate`, but never reverts.
    /// @param token The token.
    /// @param cfg Its configuration.
    /// @return ok True if the read worked.
    /// @return rate The value, 1e8.
    function _tryRate(
        address token,
        TokenConfig memory cfg
    ) private view returns (bool ok, uint256 rate) {
        if (cfg.instantRedeem) {
            (ok, rate) = InfinityPoolAdapter.tryRatio(cfg.stakingTarget, cfg.underlying, token);
        } else {
            (ok, rate) = StaderAdapter.tryRate(cfg.stakingTarget);
        }
    }

    /// @notice Reverts unless the caller is the agent, the guardian or the vault itself.
    function _checkAgentGuardianOrSelf() private view {
        if (
            msg.sender == address(this) || hasRole(AGENT_ROLE, msg.sender)
                || hasRole(GUARDIAN_ROLE, msg.sender)
        ) return;
        revert AccessControlUnauthorizedAccount(msg.sender, AGENT_ROLE);
    }

    /// @notice Reverts with `VaultStopped` after an emergency stop or during wind-down.
    /// @param s Storage.
    function _requireLive(
        S.Layout storage s
    ) private view {
        if (s.stopped || s.windingDown) revert VaultStopped();
    }

    /// @notice The configuration of an enabled token.
    /// @param s Storage.
    /// @param token The token.
    /// @return cfg The configuration.
    function _enabledConfig(
        S.Layout storage s,
        address token
    ) private view returns (TokenConfig memory cfg) {
        cfg = s.tokens[token];
        if (!cfg.enabled) revert TokenNotEnabled(token);
    }
}
