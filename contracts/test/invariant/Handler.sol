// SPDX-License-Identifier: GPL-3.0-only
pragma solidity 0.8.30;

import {Test} from "forge-std/Test.sol";
import {MercVault} from "src/MercVault.sol";
import {MercVaultStorage} from "src/MercVaultStorage.sol";
import {IMercVault} from "src/interfaces/IMercVault.sol";
import {FixedPoint} from "src/libraries/FixedPoint.sol";
import {RangeMath} from "src/libraries/RangeMath.sol";
import {MockERC20} from "test/mocks/MockERC20.sol";
import {MockSaucerPool} from "test/mocks/MockSaucerPool.sol";
import {MockStader} from "test/mocks/MockStader.sol";

/// @title Handler
/// @notice Drives MercVault for the invariant suite: the agent and the guardian act within their
/// roles, the market moves the rates and the clock, and strangers call every role-gated function.
/// Ghost variables record what the invariants compare against.
contract Handler is Test {
    MercVault internal immutable vault;
    MockStader internal immutable stader;
    MockERC20 internal immutable sauce;
    address internal immutable infinity;
    address internal immutable agent;
    address internal immutable guardian;
    address[2] internal tokens;
    MockSaucerPool[2] internal pools;

    /// Strangers that the fuzzer picks from, plus one fuzzed address per call.
    address[3] public strangers;

    /// The limits the guardian last set.
    IMercVault.Limits internal _ghostLimits;
    /// minMargin when the token's bands were last set or recentered.
    mapping(address token => uint256) public ghostMargin;
    /// Set when a stranger call changed bands, limits, roles or the implementation.
    bool public strangerChangedState;
    /// Set when the agent changed guarded state through a guardian-only function.
    bool public agentChangedGuardianState;
    /// The unauthorized call that changed state, for the failure message.
    string public strangerBreach;

    /// Call counters, printed by the invariant test.
    mapping(bytes32 action => uint256) public calls;

    constructor(
        MercVault vault_,
        MockStader stader_,
        MockERC20 sauce_,
        address infinity_,
        address hbarx,
        address xsauce,
        MockSaucerPool[2] memory pools_,
        address agent_,
        address guardian_
    ) {
        vault = vault_;
        stader = stader_;
        sauce = sauce_;
        infinity = infinity_;
        tokens = [hbarx, xsauce];
        pools = pools_;
        agent = agent_;
        guardian = guardian_;
        strangers = [makeAddr("stranger1"), makeAddr("stranger2"), makeAddr("stranger3")];
        _ghostLimits = vault_.limits();
    }

    // ------------------------------------------------------------------ agent

    /// The agent places bands near the rate. Some are on the wrong side on purpose.
    function setBands(
        uint256 tokenSeed,
        uint256 buyGap,
        uint256 buyWidth,
        uint256 buyAmount,
        uint256 sellGap,
        uint256 sellWidth,
        uint256 sellAmount
    ) external {
        address token = _token(tokenSeed);
        (bool ok, uint256 rate) = _rate(token);
        if (!ok) return;
        uint256 unit = token == tokens[0] ? 1e8 : 1e6;
        // Gaps from 0 to 3% of the rate, so edges sometimes break the margin.
        buyGap = bound(buyGap, 0, rate * 3 / 100);
        sellGap = bound(sellGap, 0, rate * 3 / 100);
        buyWidth = bound(buyWidth, rate / 200, rate / 50);
        sellWidth = bound(sellWidth, rate / 200, rate / 50);
        buyAmount = bound(buyAmount, 0, 30_000) * unit;
        sellAmount = bound(sellAmount, 0, 30_000) * unit;
        if (buyGap + buyWidth >= rate) return;
        IMercVault.Band memory buy =
            IMercVault.Band(uint128(rate - buyGap - buyWidth), uint128(rate - buyGap), buyAmount);
        IMercVault.Band memory sell = IMercVault.Band(
            uint128(rate + sellGap), uint128(rate + sellGap + sellWidth), sellAmount
        );
        vm.prank(agent);
        try vault.setBands(token, buy, sell, keccak256("proof")) {
            ghostMargin[token] = vault.limits().minMargin;
            calls["setBands.ok"]++;
        } catch {
            calls["setBands.revert"]++;
        }
    }

    /// The agent or the guardian pulls the buy side of one token or of all tokens.
    function pullBuySide(
        uint256 tokenSeed,
        bool byGuardian,
        bool all
    ) external {
        vm.prank(byGuardian ? guardian : agent);
        try vault.pullBuySide(all ? address(0) : _token(tokenSeed)) {
            calls["pullBuySide.ok"]++;
        } catch {
            calls["pullBuySide.revert"]++;
        }
    }

    /// The agent moves both bands after the rate moved.
    function recenter(
        uint256 tokenSeed
    ) external {
        address token = _token(tokenSeed);
        uint256 before = centerRate(token);
        vm.prank(agent);
        try vault.recenter(token) {
            // recenter returns early when the rate has not moved; then the bands keep their
            // old margin.
            if (centerRate(token) != before) ghostMargin[token] = vault.limits().minMargin;
            calls["recenter.ok"]++;
        } catch {
            calls["recenter.revert"]++;
        }
    }

    /// The agent proves it is alive.
    function heartbeat() external {
        vm.prank(agent);
        try vault.heartbeat() {
            calls["heartbeat.ok"]++;
        } catch {
            calls["heartbeat.revert"]++;
        }
    }

    /// The agent or the guardian turns buying back on.
    function resume(
        uint256 tokenSeed,
        bool byGuardian
    ) external {
        vm.prank(byGuardian ? guardian : agent);
        try vault.resume(_token(tokenSeed), keccak256("fresh proof")) {
            calls["resume.ok"]++;
        } catch {
            calls["resume.revert"]++;
        }
    }

    /// Anyone runs the watchdog. It is public by design, so it is not a stranger action.
    function watchdog(
        uint256 callerSeed
    ) external {
        vm.prank(_stranger(callerSeed));
        try vault.watchdog() {
            calls["watchdog.ok"]++;
        } catch {
            calls["watchdog.revert"]++;
        }
    }

    // ------------------------------------------------------------------ guardian

    /// The guardian changes the margin and the size limit.
    function setLimits(
        uint256 minMargin,
        uint256 guardianAbove
    ) external {
        IMercVault.Limits memory l = vault.limits();
        l.minMargin = uint128(bound(minMargin, 0, 3_000_000));
        l.guardianAbove = bound(guardianAbove, 1000e8, 100_000e8);
        vm.prank(guardian);
        vault.setLimits(l);
        _ghostLimits = l;
        calls["setLimits.ok"]++;
    }

    /// The guardian stops the vault, rarely, so most runs keep trading.
    function emergencyStop(
        uint256 seed
    ) external {
        if (seed % 64 != 0) return;
        vm.prank(guardian);
        vault.emergencyStop();
        calls["emergencyStop.ok"]++;
    }

    // ------------------------------------------------------------------ market and time

    /// Moves R (HBARX) or rho (xSAUCE) by up to 2% either way. The pool price follows the rate
    /// three times in four, so the watchdog sees both a healthy and a discounted pool.
    function moveRate(
        uint256 tokenSeed,
        uint256 bps,
        bool up
    ) external {
        bps = bound(bps, 1, 200);
        if (_token(tokenSeed) == tokens[0]) {
            uint256 r = stader.rate();
            uint256 next = up ? r + r * bps / 10_000 : r - r * bps / 10_000;
            stader.setRate(bound(next, 100_000_000, 200_000_000));
        } else {
            uint256 bal = sauce.balanceOf(infinity);
            uint256 delta = bal * bps / 10_000;
            // Keep rho between about 1.0 and 1.5 (supply is 1M xSAUCE).
            if (up && bal + delta < 1_500_000e6) sauce.mint(infinity, delta);
            if (!up && bal - delta > 1_000_000e6) sauce.burn(infinity, delta);
        }
        uint256 i = tokenSeed % 2;
        (bool ok, uint256 rate) = _rate(tokens[i]);
        if (ok && bps % 4 != 0) _setPoolPrice(pools[i], tokens[i], rate);
        calls["moveRate"]++;
    }

    /// Moves the clock forward by up to 10 minutes.
    function warp(
        uint256 secs
    ) external {
        vm.warp(block.timestamp + bound(secs, 1, 600));
        calls["warp"]++;
    }

    // ------------------------------------------------------------------ strangers

    /// A caller without a role calls one role-gated function. Nothing it guards may change.
    function strangerCall(
        uint256 callerSeed,
        uint256 fnSeed,
        uint256 tokenSeed,
        uint256 amount
    ) external {
        address caller = _stranger(callerSeed);
        uint256 fn = fnSeed % 23;
        if (_unauthorizedCall(caller, fn, _token(tokenSeed), amount, "strangerCall")) {
            strangerChangedState = true;
            strangerBreach = string.concat("fn ", vm.toString(fn), " by ", vm.toString(caller));
        }
    }

    /// The agent calls a guardian-only function: limits, token config, stop, upgrade, or a
    /// grant or revoke of any role. Nothing it guards may change.
    function agentGuardianOnlyCall(
        uint256 fnSeed,
        uint256 tokenSeed,
        uint256 amount
    ) external {
        uint8[12] memory guardianOnly = [6, 7, 8, 9, 11, 12, 13, 14, 15, 16, 17, 18];
        uint256 fn = guardianOnly[fnSeed % 12];
        if (_unauthorizedCall(agent, fn, _token(tokenSeed), amount, "agentGuardianOnly")) {
            agentChangedGuardianState = true;
            strangerBreach = string.concat("agent fn ", vm.toString(fn));
        }
    }

    /// Calls role-gated function `fn` as `caller` and reports whether guarded state changed.
    function _unauthorizedCall(
        address caller,
        uint256 fn,
        address token,
        uint256 amount,
        bytes32 label
    ) internal returns (bool changed) {
        bytes32 before = _guardedState(caller);
        bytes memory data = _callData(fn, caller, token, amount);
        // createShareToken (17) needs the HTS fee, or it reverts before any role check could
        // matter.
        uint256 value = fn == 17 ? 10e8 : 0;
        vm.deal(caller, value);
        vm.prank(caller);
        (bool ok,) = address(vault).call{value: value}(data);
        calls[keccak256(abi.encode(label, ok))]++;
        return _guardedState(caller) != before;
    }

    /// Call data for role-gated function `fn` (0 to 22). 16 to 18 are guardian only (M6: wind-down,
    /// share token, SAUCE oracle). 19 and 20 are agent only (M5 hedging). 21 and 22 need the agent,
    /// the guardian or the vault (M6 books).
    function _callData(
        uint256 fn,
        address caller,
        address token,
        uint256 amount
    ) internal returns (bytes memory) {
        if (fn == 0) {
            IMercVault.Band memory none;
            IMercVault.Band memory sell = IMercVault.Band(
                uint128(vault.rateOf(token) + 1e6),
                uint128(vault.rateOf(token) + 2e6),
                bound(amount, 1, 1000e6)
            );
            return abi.encodeCall(IMercVault.setBands, (token, none, sell, bytes32(0)));
        }
        if (fn == 1) return abi.encodeCall(IMercVault.pullBuySide, (token));
        if (fn == 2) return abi.encodeCall(IMercVault.pullBuySide, (address(0)));
        if (fn == 3) return abi.encodeCall(IMercVault.recenter, (token));
        if (fn == 4) return abi.encodeCall(IMercVault.heartbeat, ());
        if (fn == 5) return abi.encodeCall(IMercVault.resume, (token, bytes32(0)));
        if (fn == 6) return abi.encodeCall(IMercVault.emergencyStop, ());
        if (fn == 7) {
            IMercVault.Limits memory l = vault.limits();
            l.guardianAbove = type(uint256).max;
            l.minMargin = 0;
            return abi.encodeCall(IMercVault.setLimits, (l));
        }
        if (fn == 8) {
            // A config setTokenConfig accepts (disabled, so no pool check): only the role
            // check stops it.
            IMercVault.TokenConfig memory cfg;
            cfg.underlying = address(sauce);
            return abi.encodeCall(IMercVault.setTokenConfig, (token, cfg));
        }
        if (fn == 9) return _roleCall("grantRole", vault.AGENT_ROLE(), caller);
        if (fn == 10) return _roleCall("revokeRole", vault.AGENT_ROLE(), agent);
        if (fn == 11) return _roleCall("grantRole", vault.GUARDIAN_ROLE(), caller);
        if (fn == 12) return _roleCall("grantRole", vault.DEFAULT_ADMIN_ROLE(), caller);
        if (fn == 13) return _roleCall("revokeRole", vault.GUARDIAN_ROLE(), guardian);
        if (fn == 14) return _roleCall("revokeRole", vault.DEFAULT_ADMIN_ROLE(), guardian);
        if (fn == 15) {
            return abi.encodeWithSignature(
                "upgradeToAndCall(address,bytes)", address(new MercVault()), ""
            );
        }
        if (fn == 16) return abi.encodeCall(IMercVault.windDown, ());
        if (fn == 17) {
            return abi.encodeCall(
                IMercVault.createShareToken,
                (hex"02aabbccddeeff00112233445566778899aabbccddeeff00112233445566778899")
            );
        }
        if (fn == 18) {
            return abi.encodeCall(IMercVault.setSauceOracle, (address(sauce), address(sauce)));
        }
        if (fn == 19) {
            return abi.encodeCall(IMercVault.mintAtValue, (token, bound(amount, 1, 1e6)));
        }
        if (fn == 20) return abi.encodeCall(IMercVault.redeem, (token, bound(amount, 1, 1e6)));
        if (fn == 21) return abi.encodeCall(IMercVault.settle, ());
        return abi.encodeCall(IMercVault.snapshot, ());
    }

    /// `grantRole` or `revokeRole` call data.
    function _roleCall(
        string memory name,
        bytes32 role,
        address account
    ) internal pure returns (bytes memory) {
        return abi.encodeWithSignature(string.concat(name, "(bytes32,address)"), role, account);
    }

    // ------------------------------------------------------------------ views for invariants

    /// The two quoted tokens.
    function tokenList() external view returns (address[2] memory) {
        return tokens;
    }

    /// The limits the guardian last set.
    function ghostLimits() external view returns (IMercVault.Limits memory) {
        return _ghostLimits;
    }

    /// The rate recorded with the token's live bands (BandState.centerRate).
    function centerRate(
        address token
    ) public view returns (uint256) {
        bytes32 bandsSlot = bytes32(uint256(MercVaultStorage.SLOT) + 6);
        bytes32 base = keccak256(abi.encode(token, bandsSlot));
        return uint256(vm.load(address(vault), bytes32(uint256(base) + 6)));
    }

    // ------------------------------------------------------------------ internals

    function _token(
        uint256 seed
    ) internal view returns (address) {
        return tokens[seed % 2];
    }

    /// A caller with no role: one of three fixed strangers or a fuzzed address.
    function _stranger(
        uint256 seed
    ) internal view returns (address s) {
        if (seed % 4 < 3) return strangers[seed % 4];
        s = address(uint160(uint256(keccak256(abi.encode(seed)))));
        if (s == agent || s == guardian || s == address(vault)) s = strangers[0];
    }

    /// Sets the pool price to `priceE8` (underlying per token) in the pool's own orientation.
    function _setPoolPrice(
        MockSaucerPool pool,
        address token,
        uint256 priceE8
    ) internal {
        uint256 poolPx = pool.token0() == token ? priceE8 : FixedPoint.mulDivDown(1e8, 1e8, priceE8);
        pool.setSqrtPrice(RangeMath.sqrtPriceFromPrice(poolPx, false));
    }

    function _rate(
        address token
    ) internal view returns (bool, uint256) {
        try vault.rateOf(token) returns (uint256 r) {
            return (true, r);
        } catch {
            return (false, 0);
        }
    }

    /// Hash of everything a role guards: limits, heartbeat, bands, positions, pause flags, token
    /// configs, rate and watch baselines, stop flags, position manager and NFT, the roles of
    /// the known actors and of `caller`, and the implementation.
    function _guardedState(
        address caller
    ) internal view returns (bytes32 h) {
        (uint64 last, uint64 deadline) = vault.heartbeatInfo();
        h = keccak256(abi.encode(vault.limits(), last, deadline));
        for (uint256 i = 0; i < 2; ++i) {
            address t = tokens[i];
            (IMercVault.Band memory b, IMercVault.Band memory s) = vault.bandsOf(t);
            (uint256 bp, uint256 sp) = vault.positionsOf(t);
            h = keccak256(abi.encode(h, b, s, bp, sp, vault.buyPaused(t), centerRate(t)));
            bytes32 cfg = _mapSlot(t, 5);
            h = keccak256(
                abi.encode(
                    h,
                    _load(cfg),
                    _load(bytes32(uint256(cfg) + 1)),
                    _load(bytes32(uint256(cfg) + 2)),
                    _load(_mapSlot(t, 8)),
                    _load(_mapSlot(t, 9))
                )
            );
        }
        // stopped and windingDown (20), positionManager (22), positionNft (23)
        h = keccak256(abi.encode(h, _load(_slot(20)), _load(_slot(22)), _load(_slot(23))));
        // M5 and M6 state: shareToken (14), day (18), dayStartNav (19), withdrawalCount (24),
        // saucePool (27), sauceToken and settleDeadline (28), queueHead (29).
        h = keccak256(
            abi.encode(h, _load(_slot(14)), _load(_slot(18)), _load(_slot(19)), _load(_slot(24)))
        );
        h = keccak256(abi.encode(h, _load(_slot(27)), _load(_slot(28)), _load(_slot(29))));
        address[6] memory actors =
            [agent, guardian, strangers[0], strangers[1], strangers[2], caller];
        bytes32[3] memory roles = [vault.AGENT_ROLE(), vault.GUARDIAN_ROLE(), bytes32(0)];
        for (uint256 i = 0; i < 6; ++i) {
            for (uint256 j = 0; j < 3; ++j) {
                h = keccak256(abi.encode(h, vault.hasRole(roles[j], actors[i])));
            }
        }
        for (uint256 j = 0; j < 3; ++j) {
            h = keccak256(abi.encode(h, vault.getRoleAdmin(roles[j])));
        }
        bytes32 implSlot = 0x360894a13ba1a3210667c828492db98dca3e2076cc3735a920a3ca505d382bbc;
        h = keccak256(abi.encode(h, vm.load(address(vault), implSlot)));
    }

    /// A field of MercVaultStorage.Layout by index.
    function _slot(
        uint256 field
    ) internal pure returns (bytes32) {
        return bytes32(uint256(MercVaultStorage.SLOT) + field);
    }

    /// The entry of `key` in the mapping at Layout field `field`.
    function _mapSlot(
        address key,
        uint256 field
    ) internal pure returns (bytes32) {
        return keccak256(abi.encode(key, _slot(field)));
    }

    function _load(
        bytes32 slot
    ) internal view returns (bytes32) {
        return vm.load(address(vault), slot);
    }
}
