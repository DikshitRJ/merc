// SPDX-License-Identifier: GPL-3.0-only
pragma solidity 0.8.30;

import {MercVaultStorage as S} from "../MercVaultStorage.sol";
import {InfinityPoolAdapter} from "../adapters/InfinityPoolAdapter.sol";
import {SaucerV2Adapter} from "../adapters/SaucerV2Adapter.sol";
import {StaderAdapter} from "../adapters/StaderAdapter.sol";
import {IMercVault} from "../interfaces/IMercVault.sol";
import {FixedPoint} from "./FixedPoint.sol";
import {HederaSchedule} from "./HederaSchedule.sol";
import {HederaTokens} from "./HederaTokens.sol";
import {Nav} from "./Nav.sol";
import {IERC20} from "@openzeppelin/contracts/token/ERC20/IERC20.sol";
import {SafeERC20} from "@openzeppelin/contracts/token/ERC20/utils/SafeERC20.sol";
import {SafeCast} from "@openzeppelin/contracts/utils/math/SafeCast.sol";

/// @title Pooling
/// @author Merc
/// @notice The mHBAR pool of MercVault: share token, deposits, the withdraw queue, NAV, the
/// daily settle, the snapshot and the wind-down.
/// @dev External library, linked into MercVault and run with DELEGATECALL, so storage, balances
/// and `address(this)` are the vault's. The vault checks roles and holds the reentrancy guard;
/// this library trusts its caller. Library functions cannot be payable, so the vault passes
/// `msg.sender` and `msg.value` as arguments. NAV values HBARX and xSAUCE at their redemption
/// value, never at a pool price, and SAUCE at a 30 minute tick average (docs/contracts/MercVault.md
/// section 6).
library Pooling {
    using SafeERC20 for IERC20;

    /// @notice Seconds between scheduled settles.
    uint256 public constant SETTLE_DELAY = 1 days;
    /// @notice Gas limit of the scheduled settle.
    uint256 public constant SETTLE_GAS = 2_000_000;
    /// @notice Gas limit of a scheduled `completeWithdrawal` started by a wind-down.
    uint256 public constant COMPLETE_GAS = 1_000_000;
    /// @notice Gas given to the HBAR transfer of one payout, so a holder contract cannot stall
    /// the queue.
    uint256 public constant PAYOUT_GAS = 50_000;
    /// @notice Shares of the first deposit that the vault keeps for good. They keep the supply
    /// above zero, so a donation cannot inflate the share price of a near-empty pool and retained
    /// fees cannot be claimed through a deposit into an empty pool. 0.01 mHBAR.
    uint256 public constant DEAD_SHARES = 1e6;
    /// @notice Smallest first deposit, tinybars: 1 HBAR.
    uint256 public constant MIN_FIRST_DEPOSIT = 1e8;
    /// @notice Most requests one settle pays.
    uint256 public constant MAX_PAYOUTS = 20;
    /// @notice Window of the SAUCE price average, in seconds.
    uint32 public constant TWAP_WINDOW = 1800;
    /// @notice Seconds Stader needs to finish an unstake (as in MercVault).
    uint256 public constant WITHDRAW_DELAY = 1 days;
    /// @notice Seconds added to `readyAt` before a scheduled completion runs.
    uint256 public constant WITHDRAW_BUFFER = 1 hours;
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
    /// @notice Watchdog bit: inventory above `inventoryNavBps` of NAV.
    uint256 public constant REASON_INVENTORY = 1 << 6;
    /// @notice Watchdog bit: loss above `dailyLossBps` since the settle period began.
    uint256 public constant REASON_DAILY_LOSS = 1 << 7;

    /// @notice The vault's value and its parts, all in HBAR base units unless noted.
    /// @param ok False if a rate, a position or the SAUCE price could not be read.
    /// @param nav Total value.
    /// @param inventory Value of the token inventory (HBARX and xSAUCE, held and in bands).
    /// @param hbar Native HBAR plus WHBAR held.
    /// @param hbarx HBARX held, token units.
    /// @param pending HBAR value of HBARX unstaked and not yet collected.
    /// @param sauce SAUCE held, token units.
    /// @param xsauce xSAUCE held, token units.
    /// @param positions HBAR value of the underlying in bands plus the tokens in bands.
    struct Valuation {
        bool ok;
        uint256 nav;
        uint256 inventory;
        uint256 hbar;
        uint256 hbarx;
        uint256 pending;
        uint256 sauce;
        uint256 xsauce;
        uint256 positions;
    }

    /*//////////////////////////////////////////////////////////////
                              SHARE TOKEN
    //////////////////////////////////////////////////////////////*/

    /// @notice Creates the mHBAR token.
    /// @param kycKey Compressed ECDSA public key of the guardian (the KYC key).
    /// @param value HBAR sent with the call, forwarded to HTS for the creation fee.
    /// @return token The new token.
    function createShareToken(
        bytes calldata kycKey,
        uint256 value
    ) external returns (address token) {
        S.Layout storage s = S.layout();
        if (s.shareToken != address(0)) revert IMercVault.ShareTokenExists(s.shareToken);
        token = HederaTokens.createShareToken(kycKey, value);
        s.shareToken = token;
        emit IMercVault.ShareTokenCreated(token);
    }

    /// @notice Sets the SAUCE price oracle.
    /// @param sauce The SAUCE token.
    /// @param pool The V2 pool that pairs SAUCE with WHBAR.
    function setSauceOracle(
        address sauce,
        address pool
    ) external {
        (bool ok,) = SaucerV2Adapter.tryTwapPrice(pool, sauce, TWAP_WINDOW);
        if (!ok) revert IMercVault.NavUnavailable();
        S.Layout storage s = S.layout();
        s.saucePool = pool;
        s.sauceToken = sauce;
        emit IMercVault.SauceOracleSet(sauce, pool);
    }

    /*//////////////////////////////////////////////////////////////
                           DEPOSIT AND WITHDRAW
    //////////////////////////////////////////////////////////////*/

    /// @notice Mints shares for `value` tinybars that the vault already received.
    /// @dev Checks, in order: vault live, amount above zero, share token exists, KYC on mHBAR,
    /// NAV readable, shares above zero, deposit cap. The depositor's value after the deposit,
    /// `(supply * price) + deposit`, may not exceed `depositCap`. The first deposit must be at
    /// least `MIN_FIRST_DEPOSIT`, and `DEAD_SHARES` of it stay in the vault for good. Then it
    /// mints to the vault (treasury), sends the shares to the depositor and records the weighted
    /// entry price over the shares that the depositor bought and still holds (balance plus
    /// locked shares).
    /// @param depositor The depositor.
    /// @param value The deposit, tinybars.
    /// @return shares mHBAR sent to the depositor.
    function deposit(
        address depositor,
        uint256 value
    ) external returns (uint256 shares) {
        S.Layout storage s = S.layout();
        if (s.stopped || s.windingDown) revert IMercVault.VaultStopped();
        if (value == 0) revert IMercVault.ZeroAmount();
        address token = s.shareToken;
        if (token == address(0)) revert IMercVault.ShareTokenNotCreated();
        if (!HederaTokens.isKycGranted(token, depositor)) {
            revert IMercVault.DepositNotAllowed(depositor);
        }
        Valuation memory v = _valuation(s);
        if (!v.ok) revert IMercVault.NavUnavailable();
        uint256 supply = IERC20(token).totalSupply();
        uint256 navBefore = v.nav - value;
        if (supply != 0 && navBefore == 0) revert IMercVault.DepositNotAllowed(depositor);
        uint256 price = Nav.sharePrice(navBefore, supply);
        shares = Nav.sharesFor(value, navBefore, supply);
        uint256 minted = shares;
        if (supply == 0) {
            if (value < MIN_FIRST_DEPOSIT) revert IMercVault.DepositTooSmall(MIN_FIRST_DEPOSIT);
            shares -= DEAD_SHARES;
        }
        if (shares == 0) revert IMercVault.ZeroAmount();
        uint256 outside = FixedPoint.mulDivUp(supply, price, FixedPoint.PRICE_SCALE) + value;
        if (outside > s.limits.depositCap) revert IMercVault.DepositNotAllowed(depositor);

        // The entry price covers only shares that the holder bought here and still holds. An HTS
        // transfer out does not call the vault, so the recorded amount may exceed the holdings.
        // Cut it to the holdings before it blends with the new shares. Shares that arrive by HTS
        // transfer carry no entry price (see `_payQueue`).
        uint256 kept = s.entryShares[depositor];
        uint256 held = IERC20(token).balanceOf(depositor) + s.lockedShares[depositor];
        if (kept > held) kept = held;
        s.entryPrice[depositor] = Nav.blendEntry(kept, s.entryPrice[depositor], shares, price);
        s.entryShares[depositor] = kept + shares;
        // The loss basis grows with the deposit; the first deposit starts it.
        s.dayStartNav = s.dayStartNav == 0 ? v.nav : s.dayStartNav + value;
        HederaTokens.mint(token, minted);
        IERC20(token).safeTransfer(depositor, shares);
        _scheduleSettle(s);
        emit IMercVault.Deposited(depositor, value, shares, price);
    }

    /// @notice Locks `shares` of `holder` in the queue for payout at the next settle.
    /// @dev The holder approves the vault first. The shares stay in circulation (they count in
    /// the share price) until `settle` burns them.
    /// @param holder The holder.
    /// @param shares mHBAR to lock.
    /// @return requestId The request id: its queue index plus one.
    function requestWithdraw(
        address holder,
        uint256 shares
    ) external returns (uint256 requestId) {
        if (shares == 0) revert IMercVault.ZeroAmount();
        S.Layout storage s = S.layout();
        address token = s.shareToken;
        if (token == address(0)) revert IMercVault.ShareTokenNotCreated();
        s.lockedShares[holder] += shares;
        s.withdrawQueue.push(S.WithdrawRequest(holder, shares));
        requestId = s.withdrawQueue.length;
        IERC20(token).safeTransferFrom(holder, address(this), shares);
        emit IMercVault.WithdrawRequested(holder, requestId, shares);
    }

    /*//////////////////////////////////////////////////////////////
                                   NAV
    //////////////////////////////////////////////////////////////*/

    /// @notice Vault value in tinybars; reverts with `NavUnavailable` when it cannot be read.
    /// @return value The NAV.
    function navOrRevert() external view returns (uint256 value) {
        Valuation memory v = _valuation(S.layout());
        if (!v.ok) revert IMercVault.NavUnavailable();
        return v.nav;
    }

    /// @notice NAV per share, 1e8; reverts with `NavUnavailable` when NAV cannot be read.
    /// @return price The share price.
    function sharePriceOrRevert() external view returns (uint256 price) {
        S.Layout storage s = S.layout();
        Valuation memory v = _valuation(s);
        if (!v.ok) revert IMercVault.NavUnavailable();
        return Nav.sharePrice(v.nav, _supply(s));
    }

    /// @notice Runs the watchdog checks (bits 0 to 7) for every enabled token.
    /// @dev A rate that cannot be read counts as a fall, and a pool that cannot be read counts as
    /// a discount. With `record`, it stores the current rates as the new baseline.
    /// @param record True to store the current rates as the new baseline.
    /// @return reasons Bitmask of failed invariants, 0 if all hold.
    function checkInvariants(
        bool record
    ) external returns (uint256 reasons) {
        S.Layout storage s = S.layout();
        uint256 n = s.tokenList.length;
        for (uint256 i = 0; i < n; ++i) {
            address token = s.tokenList[i];
            IMercVault.TokenConfig memory cfg = s.tokens[token];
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
        reasons |= _navBits(s);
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

    /// @notice The watchdog bits that NAV decides: inventory and daily loss.
    /// @dev An unreadable NAV sets `REASON_INVENTORY`. The loss check needs a basis, which the
    /// first deposit or settle sets. Never reverts.
    /// @param s Storage.
    /// @return reasons `REASON_INVENTORY` and `REASON_DAILY_LOSS` as they apply.
    function _navBits(
        S.Layout storage s
    ) private view returns (uint256 reasons) {
        Valuation memory v = _valuation(s);
        if (!v.ok) return REASON_INVENTORY;
        if (v.inventory > _inventoryCap(s, v.nav)) reasons |= REASON_INVENTORY;
        (uint256 loss, uint256 cap) = Nav.dailyLoss(s.dayStartNav, v.nav, s.limits.dailyLossBps);
        if (s.dayStartNav != 0 && loss > cap) reasons |= REASON_DAILY_LOSS;
    }

    /// @notice Reverts if buying `underlyingValue` of `token` would break the inventory or
    /// daily loss limits. `fillQuote` calls it.
    /// @dev Checked against NAV before the fill. A fill pays less than the redemption value, so
    /// NAV after the fill is not lower, and the check errs on the safe side.
    /// @param token The token bought.
    /// @param underlyingValue Redemption value of the amount bought, in the underlying's base
    /// units (HBAR for HBARX, SAUCE for xSAUCE).
    function checkFill(
        address token,
        uint256 underlyingValue
    ) external view {
        S.Layout storage s = S.layout();
        Valuation memory v = _valuation(s);
        if (!v.ok) revert IMercVault.NavUnavailable();
        uint256 add = underlyingValue;
        if (s.tokens[token].instantRedeem) {
            (bool okT, uint256 price) = _twap(s, s.tokens[token].underlying);
            if (!okT) revert IMercVault.NavUnavailable();
            add = Nav.valueAt(underlyingValue, price);
        }
        uint256 after_ = v.inventory + add;
        uint256 cap = _inventoryCap(s, v.nav);
        if (after_ > cap) revert IMercVault.InventoryCapExceeded(after_, cap);
        uint16 lossBps = s.limits.dailyLossBps;
        (uint256 loss, uint256 lossCap) = Nav.dailyLoss(s.dayStartNav, v.nav, lossBps);
        if (s.dayStartNav != 0 && loss > lossCap) {
            revert IMercVault.DailyLossExceeded(loss, lossCap);
        }
    }

    /// @notice Prices the whole vault. Never reverts.
    /// @dev Sums native HBAR, the underlying and token balances of every configured token, the
    /// tokens pending at the issuer, and the two band positions of each token. Tokens count at
    /// their redemption value; SAUCE counts at the tick average. `ok` is false if any read
    /// fails, so the caller can refuse to act on a partial number.
    /// @return v The valuation.
    function valuation() external view returns (Valuation memory v) {
        return _valuation(S.layout());
    }

    /// @notice See `valuation`.
    /// @param s Storage.
    /// @return v The valuation.
    function _valuation(
        S.Layout storage s
    ) private view returns (Valuation memory v) {
        v.ok = true;
        v.hbar = address(this).balance;
        v.nav = v.hbar;
        uint256 n = s.tokenList.length;
        for (uint256 i = 0; i < n; ++i) {
            address token = s.tokenList[i];
            IMercVault.TokenConfig memory cfg = s.tokens[token];
            (bool okRate, uint256 rate) = _tryRate(token, cfg);
            (bool okPos, uint256 posToken, uint256 posUnder) = _inBands(s, token, cfg);
            if (!okRate || !okPos) {
                v.ok = false;
                continue;
            }
            uint256 held = IERC20(token).balanceOf(address(this));
            uint256 under = IERC20(cfg.underlying).balanceOf(address(this));
            uint256 pending = Nav.valueAt(s.pendingTokens[token], rate);
            uint256 tokenInBands = Nav.valueAt(posToken, rate);
            uint256 inUnder = Nav.valueAt(held, rate);
            uint256 total = under + inUnder + pending + tokenInBands + posUnder;
            uint256 price = FixedPoint.PRICE_SCALE;
            if (cfg.instantRedeem) {
                bool okT;
                (okT, price) = _twap(s, cfg.underlying);
                if (!okT) {
                    if (total != 0) v.ok = false;
                    continue;
                }
                v.sauce += under;
                v.xsauce += held;
            } else {
                v.hbar += under;
                v.hbarx += held;
            }
            v.nav += Nav.valueAt(total, price);
            v.inventory += Nav.valueAt(inUnder + tokenInBands, price);
            v.pending += Nav.valueAt(pending, price);
            v.positions += Nav.valueAt(tokenInBands + posUnder, price);
        }
        // The native HBAR and WHBAR sums are in `hbar`; WHBAR was added to NAV with the rest.
    }

    /// @notice Token and underlying inside the two band positions of `token`.
    /// @param s Storage.
    /// @param token The token.
    /// @param cfg Its configuration.
    /// @return ok False if a position could not be read.
    /// @return tokenAmount Token units in the positions.
    /// @return underlyingAmount Underlying units in the positions.
    function _inBands(
        S.Layout storage s,
        address token,
        IMercVault.TokenConfig memory cfg
    ) private view returns (bool ok, uint256 tokenAmount, uint256 underlyingAmount) {
        S.BandState storage b = s.bands[token];
        uint256[2] memory ids = [b.buyPosition, b.sellPosition];
        for (uint256 j = 0; j < 2; ++j) {
            if (ids[j] == 0) continue;
            (bool okP, address t0, uint256 a0, uint256 a1) =
                SaucerV2Adapter.tryPositionAmounts(s.positionManager, cfg.pool, ids[j]);
            if (!okP) return (false, 0, 0);
            (uint256 tokenSide, uint256 underlyingSide) = t0 == token ? (a0, a1) : (a1, a0);
            tokenAmount += tokenSide;
            underlyingAmount += underlyingSide;
        }
        return (true, tokenAmount, underlyingAmount);
    }

    /// @notice The SAUCE price in HBAR base units per SAUCE base unit, 1e8.
    /// @param s Storage.
    /// @param sauce The SAUCE token (must be the one the oracle prices).
    /// @return ok True if the oracle is set for `sauce` and answered.
    /// @return price The price.
    function _twap(
        S.Layout storage s,
        address sauce
    ) private view returns (bool ok, uint256 price) {
        if (s.saucePool == address(0) || s.sauceToken != sauce) return (false, 0);
        return SaucerV2Adapter.tryTwapPrice(s.saucePool, sauce, TWAP_WINDOW);
    }

    /// @notice Largest inventory allowed at `nav`.
    /// @param s Storage.
    /// @param nav The NAV.
    /// @return The cap, rounded down.
    function _inventoryCap(
        S.Layout storage s,
        uint256 nav
    ) private view returns (uint256) {
        return FixedPoint.mulDivDown(nav, s.limits.inventoryNavBps, FixedPoint.BPS);
    }

    /// @notice Shares in circulation (zero before the token exists).
    /// @param s Storage.
    /// @return Total supply.
    function _supply(
        S.Layout storage s
    ) private view returns (uint256) {
        return s.shareToken == address(0) ? 0 : IERC20(s.shareToken).totalSupply();
    }

    /// @notice Redemption value of `token` from its issuer, or a failed read.
    /// @param token The token.
    /// @param cfg Its configuration.
    /// @return ok True if the read worked.
    /// @return rate The value, 1e8.
    function _tryRate(
        address token,
        IMercVault.TokenConfig memory cfg
    ) private view returns (bool ok, uint256 rate) {
        if (cfg.underlying == address(0)) return (false, 0);
        if (cfg.instantRedeem) {
            return InfinityPoolAdapter.tryRatio(cfg.stakingTarget, cfg.underlying, token);
        }
        return StaderAdapter.tryRate(cfg.stakingTarget);
    }

    /*//////////////////////////////////////////////////////////////
                                  BOOKS
    //////////////////////////////////////////////////////////////*/

    /// @notice The daily settle: collects pool fees, pays the withdraw queue, burns the paid
    /// shares, resets the loss basis, emits the snapshot and schedules the next run.
    /// @dev Requests are paid in order at one share price, taken from NAV when the settle starts.
    /// The fee is `performanceFeeBps` of the gain per share above the holder's entry price. A
    /// request waits (with all later ones) when the vault holds too little HBAR. A holder that
    /// refuses HBAR gets the shares back. If NAV is below `windDownFloor`, the wind-down starts.
    /// If NAV cannot be read, only the scheduling and the snapshot run.
    /// @param timed True when the caller is the agent: the run must be due then, because a settle
    /// resets the daily loss basis.
    /// @custom:reverts SettleNotDue
    function settle(
        bool timed
    ) external {
        S.Layout storage s = S.layout();
        if (timed && block.timestamp < s.settleDeadline) {
            revert IMercVault.SettleNotDue(s.settleDeadline);
        }
        uint256 fees = _collectFees(s);
        Valuation memory v = _valuation(s);
        uint256 supply = _supply(s);
        if (v.ok && supply != 0) {
            uint256 burned = _payQueue(s, Nav.sharePrice(v.nav, supply));
            if (burned != 0) {
                HederaTokens.burn(s.shareToken, burned);
                v = _valuation(s);
                supply -= burned;
            }
        }
        uint256 day = ++s.day;
        if (v.ok) {
            s.dayStartNav = v.nav;
            emit IMercVault.Settled(day, v.nav, Nav.sharePrice(v.nav, supply), fees);
            uint256 floor = s.limits.windDownFloor;
            if (floor != 0 && v.nav < floor) {
                _windDown(s, 2);
                v = _valuation(s); // the snapshot shows the vault after the wind-down
            }
        }
        _emitSnapshot(s, v);
        bool queueEmpty = s.queueHead >= s.withdrawQueue.length;
        if (!(s.windingDown && queueEmpty)) _scheduleSettle(s);
    }

    /// @notice Emits `Snapshot` with the balances for the HCS ledger.
    function snapshot() external {
        S.Layout storage s = S.layout();
        _emitSnapshot(s, _valuation(s));
    }

    /// @notice Emits the snapshot of `v` for the current settle day.
    /// @param s Storage.
    /// @param v The valuation.
    function _emitSnapshot(
        S.Layout storage s,
        Valuation memory v
    ) private {
        emit IMercVault.Snapshot(s.day, v.hbar, v.hbarx, v.pending, v.sauce, v.xsauce, v.positions);
    }

    /// @notice Collects the fees of every band position into the vault.
    /// @param s Storage.
    /// @return value Fees collected, in HBAR base units.
    function _collectFees(
        S.Layout storage s
    ) private returns (uint256 value) {
        uint256 n = s.tokenList.length;
        for (uint256 i = 0; i < n; ++i) {
            address token = s.tokenList[i];
            IMercVault.TokenConfig memory cfg = s.tokens[token];
            (bool okRate, uint256 rate) = _tryRate(token, cfg);
            S.BandState storage b = s.bands[token];
            uint256[2] memory ids = [b.buyPosition, b.sellPosition];
            uint256 tokenFees;
            uint256 underFees;
            for (uint256 j = 0; j < 2; ++j) {
                if (ids[j] == 0) continue;
                (bool ok, address t0, uint256 a0, uint256 a1) =
                    SaucerV2Adapter.tryCollectFees(s.positionManager, ids[j]);
                if (!ok) continue;
                (uint256 tokenSide, uint256 underlyingSide) = t0 == token ? (a0, a1) : (a1, a0);
                tokenFees += tokenSide;
                underFees += underlyingSide;
            }
            if (!okRate || (tokenFees == 0 && underFees == 0)) continue;
            uint256 price = FixedPoint.PRICE_SCALE;
            if (cfg.instantRedeem) {
                bool okT;
                (okT, price) = _twap(s, cfg.underlying);
                if (!okT) continue;
            }
            value += Nav.valueAt(underFees + Nav.valueAt(tokenFees, rate), price);
        }
    }

    /// @notice Pays queued requests in order until the batch limit or the vault's HBAR runs out.
    /// @dev State changes come before each transfer. Returns the shares to burn. The entry price
    /// applies only to the holder's `entryShares` (shares bought by deposit); the rest of the
    /// request pays the fee from 1.00, so shares moved in by HTS transfer cannot borrow a higher
    /// entry price. If the holder refuses HBAR, the shares go back to the holder. If that fails
    /// too (for example the holder lost KYC), the request joins the end of the queue and its
    /// shares stay locked, so it is tried again at a later settle.
    /// @param s Storage.
    /// @param price Share price for this settle, 1e8.
    /// @return burned Shares to burn.
    function _payQueue(
        S.Layout storage s,
        uint256 price
    ) private returns (uint256 burned) {
        uint256 head = s.queueHead;
        uint256 end = s.withdrawQueue.length;
        if (end - head > MAX_PAYOUTS) end = head + MAX_PAYOUTS;
        uint256 feeBps = s.limits.performanceFeeBps;
        for (; head < end; ++head) {
            S.WithdrawRequest memory r = s.withdrawQueue[head];
            uint256 basis = s.entryShares[r.holder];
            if (basis > r.shares) basis = r.shares;
            (uint256 gross, uint256 fee) = Nav.payout(basis, price, s.entryPrice[r.holder], feeBps);
            (uint256 gross2, uint256 fee2) = Nav.payout(r.shares - basis, price, 0, feeBps);
            gross += gross2;
            fee += fee2;
            uint256 out = gross - fee;
            if (out > address(this).balance) break;
            delete s.withdrawQueue[head];
            s.lockedShares[r.holder] -= r.shares;
            s.entryShares[r.holder] -= basis;
            (bool sent,) = r.holder.call{value: out, gas: PAYOUT_GAS}("");
            if (sent) {
                burned += r.shares;
                emit IMercVault.WithdrawPaid(r.holder, head + 1, out, fee);
                continue;
            }
            // The holder refused HBAR: the shares and their entry price go back to the holder.
            s.entryShares[r.holder] += basis;
            if (!_returnShares(s.shareToken, r.holder, r.shares)) {
                s.lockedShares[r.holder] += r.shares;
                s.withdrawQueue.push(r);
            }
        }
        s.queueHead = head;
    }

    /// @notice Sends shares back to a holder. Never reverts.
    /// @param token The share token.
    /// @param to The holder.
    /// @param shares Amount.
    /// @return True only if the token call succeeded and returned `true`.
    function _returnShares(
        address token,
        address to,
        uint256 shares
    ) private returns (bool) {
        (bool ok, bytes memory ret) = token.call(abi.encodeCall(IERC20.transfer, (to, shares)));
        return ok && ret.length >= 32 && abi.decode(ret, (bool));
    }

    /// @notice Schedules the next settle unless one is pending. A failure emits
    /// `SystemCallFailed` and does not revert.
    /// @param s Storage.
    function _scheduleSettle(
        S.Layout storage s
    ) private {
        if (block.timestamp < s.settleDeadline) return;
        (int64 rc, address schedule, uint256 second) = HederaSchedule.trySchedule(
            address(this),
            block.timestamp + SETTLE_DELAY,
            SETTLE_GAS,
            abi.encodeCall(IMercVault.settle, ())
        );
        if (rc != HederaSchedule.SUCCESS) {
            emit IMercVault.SystemCallFailed(HederaSchedule.HSS, rc);
            return;
        }
        s.settleSchedule = schedule;
        s.settleDeadline = SafeCast.toUint64(second);
    }

    /*//////////////////////////////////////////////////////////////
                                WIND-DOWN
    //////////////////////////////////////////////////////////////*/

    /// @notice Starts the wind-down.
    /// @param reason 1 = guardian, 2 = NAV below the floor.
    function windDown(
        uint8 reason
    ) external {
        _windDown(S.layout(), reason);
    }

    /// @notice Blocks deposits and quoting, removes every band, and redeems all inventory.
    /// @dev Holders then call `requestWithdraw`; settles pay them as HBAR arrives. Each step is
    /// best effort, so a broken issuer cannot block the wind-down. HBARX unstakes are recorded
    /// with their schedule, or with none when scheduling fails (anyone can then complete them).
    /// @param s Storage.
    /// @param reason 1 = guardian, 2 = NAV below the floor.
    function _windDown(
        S.Layout storage s,
        uint8 reason
    ) private {
        if (s.windingDown) return;
        s.windingDown = true;
        uint256 n = s.tokenList.length;
        for (uint256 i = 0; i < n; ++i) {
            address token = s.tokenList[i];
            _removeBands(s, token);
            _redeemAll(s, token);
        }
        emit IMercVault.WindDownStarted(reason);
    }

    /// @notice Removes both bands of `token` and pauses buying. Never reverts.
    /// @param s Storage.
    /// @param token The token.
    function _removeBands(
        S.Layout storage s,
        address token
    ) private {
        S.BandState storage b = s.bands[token];
        s.buyPaused[token] = true;
        if (b.buyPosition == 0 || SaucerV2Adapter.tryRemoveBand(s.positionManager, b.buyPosition)) {
            b.buyPosition = 0;
            delete b.buy;
        }
        if (b.sellPosition == 0 || SaucerV2Adapter.tryRemoveBand(s.positionManager, b.sellPosition))
        {
            b.sellPosition = 0;
            delete b.sell;
        }
        emit IMercVault.BuySidePulled(token, msg.sender, 0);
    }

    /// @notice Redeems the vault's whole balance of `token` at the issuer. Never reverts.
    /// @param s Storage.
    /// @param token The token.
    function _redeemAll(
        S.Layout storage s,
        address token
    ) private {
        IMercVault.TokenConfig memory cfg = s.tokens[token];
        uint256 amount = IERC20(token).balanceOf(address(this));
        if (amount == 0 || cfg.underlying == address(0)) return;
        if (cfg.instantRedeem) {
            uint256 before = IERC20(cfg.underlying).balanceOf(address(this));
            try InfinityPoolAdapter.leave(cfg.stakingTarget, token, amount) {
                uint256 out = IERC20(cfg.underlying).balanceOf(address(this)) - before;
                emit IMercVault.Redeemed(token, amount, 0, out);
            } catch {}
            return;
        }
        uint256 id = uint256(s.withdrawalCount) + 1;
        try StaderAdapter.unStake(cfg.stakingTarget, token, amount) {}
        catch {
            return;
        }
        s.withdrawalCount = SafeCast.toUint64(id);
        s.pendingTokens[token] += amount;
        uint64 readyAt = SafeCast.toUint64(block.timestamp + WITHDRAW_DELAY);
        (int64 rc, address schedule,) = HederaSchedule.trySchedule(
            address(this),
            uint256(readyAt) + WITHDRAW_BUFFER,
            COMPLETE_GAS,
            abi.encodeCall(IMercVault.completeWithdrawal, (id))
        );
        if (rc != HederaSchedule.SUCCESS) emit IMercVault.SystemCallFailed(HederaSchedule.HSS, rc);
        s.withdrawals[id] = IMercVault.Withdrawal(token, amount, readyAt, schedule, false);
        emit IMercVault.Redeemed(token, amount, id, 0);
    }
}
