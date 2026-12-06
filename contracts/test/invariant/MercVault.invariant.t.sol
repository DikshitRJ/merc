// SPDX-License-Identifier: GPL-3.0-only
pragma solidity 0.8.30;

import {StdInvariant} from "forge-std/StdInvariant.sol";
import {IMercVault} from "src/interfaces/IMercVault.sol";
import {Handler} from "test/invariant/Handler.sol";
import {MockERC20} from "test/mocks/MockERC20.sol";
import {VaultTestBase} from "test/utils/VaultTestBase.sol";

/// @title MercVaultInvariantTest
/// @notice The docs/TESTING.md section 3 invariants that apply to the M1 functions (spec
/// vault-deployment: invariants). The nonce, inventory, NAV and payout invariants wait for M5
/// and M6, where fillQuote, NAV and deposits exist.
contract MercVaultInvariantTest is StdInvariant, VaultTestBase {
    Handler internal handler;
    MockERC20[4] internal assets;
    uint256[4] internal assetTotals;
    uint256 internal nativeStart;

    function setUp() public override {
        super.setUp();
        _heartbeat();
        handler = new Handler(
            vault,
            stader,
            sauce,
            address(infinity),
            address(hbarx),
            address(xsauce),
            [hbarxPool, xsaucePool],
            agent,
            guardian
        );
        assets = [whbar, hbarx, sauce, xsauce];
        nativeStart = address(vault).balance;
        for (uint256 i = 0; i < 4; ++i) {
            assetTotals[i] = _held(assets[i]);
        }
        targetContract(address(handler));
        bytes4[] memory selectors = new bytes4[](12);
        selectors[0] = Handler.setBands.selector;
        selectors[1] = Handler.pullBuySide.selector;
        selectors[2] = Handler.recenter.selector;
        selectors[3] = Handler.heartbeat.selector;
        selectors[4] = Handler.resume.selector;
        selectors[5] = Handler.watchdog.selector;
        selectors[6] = Handler.setLimits.selector;
        selectors[7] = Handler.emergencyStop.selector;
        selectors[8] = Handler.moveRate.selector;
        selectors[9] = Handler.warp.selector;
        selectors[10] = Handler.strangerCall.selector;
        selectors[11] = Handler.agentGuardianOnlyCall.selector;
        targetSelector(FuzzSelector({addr: address(handler), selectors: selectors}));
    }

    /// The handler reaches the real success paths, so the invariants are not checked on a
    /// vault that only reverts. Drives 600 pseudo-random calls, then checks every invariant.
    function test_handlerExploresRealPaths() external {
        for (uint256 i = 0; i < 600; ++i) {
            uint256 s = uint256(keccak256(abi.encode(i)));
            uint256 a = s % 11;
            if (a == 0 || a == 1 || a == 2) {
                handler.setBands(s, s >> 8, s >> 16, s >> 24, s >> 32, s >> 40, s >> 48);
            } else if (a == 3) {
                handler.pullBuySide(s, (s >> 8) % 2 == 0, (s >> 9) % 5 == 0);
            } else if (a == 4) {
                handler.recenter(s);
            } else if (a == 5) {
                handler.heartbeat();
            } else if (a == 6) {
                handler.resume(s, (s >> 8) % 2 == 0);
            } else if (a == 7) {
                handler.watchdog(s);
            } else if (a == 8) {
                handler.moveRate(s, s >> 8, (s >> 16) % 2 == 0);
            } else if (a == 9) {
                if ((s >> 8) % 4 == 0) handler.setLimits(s >> 16, s >> 32);
                else handler.warp(s % 120);
            } else if ((s >> 8) % 3 == 0) {
                handler.agentGuardianOnlyCall(s >> 16, s >> 24, s >> 32);
            } else {
                handler.strangerCall(s, s >> 8, s >> 16, s >> 24);
            }
        }
        assertGt(handler.calls("setBands.ok"), 0, "setBands never succeeded");
        assertGt(handler.calls("setBands.revert"), 0, "setBands never reverted");
        assertGt(handler.calls("recenter.ok"), 0, "recenter never succeeded");
        assertGt(handler.calls("resume.ok"), 0, "resume never succeeded");
        assertGt(
            handler.calls(keccak256(abi.encode(bytes32("strangerCall"), false))), 0, "strangers"
        );
        assertGt(
            handler.calls(keccak256(abi.encode(bytes32("agentGuardianOnly"), false))), 0, "agent"
        );
        assertGt(handler.calls("setLimits.ok"), 0, "setLimits never ran");
        this.invariant_strangersChangeNothing();
        this.invariant_agentCannotDoGuardianWork();
        this.invariant_rolesStayPut();
        this.invariant_limitsOnlyFromGuardian();
        this.invariant_buyBandBelowRecordedRate();
        this.invariant_sellBandAboveRecordedRate();
        this.invariant_valueStaysInVaultOrPositions();
    }

    /// Scenario: unauthorised caller. No caller without a role changes bands, limits or roles.
    function invariant_strangersChangeNothing() external view {
        assertFalse(handler.strangerChangedState(), handler.strangerBreach());
    }

    /// The agent cannot change limits, token configs, the stop flag, roles or the
    /// implementation through a guardian-only function.
    function invariant_agentCannotDoGuardianWork() external view {
        assertFalse(handler.agentChangedGuardianState(), handler.strangerBreach());
    }

    /// Roles never move: the agent and the guardian keep theirs, strangers never get one.
    function invariant_rolesStayPut() external view {
        assertTrue(vault.hasRole(vault.AGENT_ROLE(), agent));
        assertTrue(vault.hasRole(vault.GUARDIAN_ROLE(), guardian));
        assertTrue(vault.hasRole(vault.DEFAULT_ADMIN_ROLE(), guardian));
        for (uint256 i = 0; i < 3; ++i) {
            address s = handler.strangers(i);
            assertFalse(vault.hasRole(vault.AGENT_ROLE(), s));
            assertFalse(vault.hasRole(vault.GUARDIAN_ROLE(), s));
            assertFalse(vault.hasRole(vault.DEFAULT_ADMIN_ROLE(), s));
        }
    }

    /// The limits are exactly what the guardian last set.
    function invariant_limitsOnlyFromGuardian() external view {
        assertEq(abi.encode(vault.limits()), abi.encode(handler.ghostLimits()));
    }

    /// A live buy band's upper edge plus minMargin is never above the recorded rate.
    /// @dev minMargin is the value when the band was placed: setLimits does not move live bands.
    function invariant_buyBandBelowRecordedRate() external view {
        address[2] memory tokens = handler.tokenList();
        for (uint256 i = 0; i < 2; ++i) {
            (IMercVault.Band memory buy,) = vault.bandsOf(tokens[i]);
            if (buy.amount == 0) continue;
            assertLt(buy.lower, buy.upper);
            assertLe(
                uint256(buy.upper) + handler.ghostMargin(tokens[i]), handler.centerRate(tokens[i])
            );
        }
    }

    /// A live sell band's lower edge is never at or below the recorded rate.
    function invariant_sellBandAboveRecordedRate() external view {
        address[2] memory tokens = handler.tokenList();
        for (uint256 i = 0; i < 2; ++i) {
            (, IMercVault.Band memory sell) = vault.bandsOf(tokens[i]);
            if (sell.amount == 0) continue;
            assertLt(sell.lower, sell.upper);
            assertGt(sell.lower, handler.centerRate(tokens[i]));
        }
    }

    /// No call path sends value out: every token stays in the vault or in its positions, and
    /// the native HBAR balance falls only by the mint fees the position manager took (the handler
    /// never deposits or settles).
    function invariant_valueStaysInVaultOrPositions() external view {
        for (uint256 i = 0; i < 4; ++i) {
            assertEq(_held(assets[i]), assetTotals[i]);
        }
        assertEq(address(vault).balance + npm.feesPaid(), nativeStart);
    }

    function _held(
        MockERC20 asset
    ) internal view returns (uint256) {
        return asset.balanceOf(address(vault)) + asset.balanceOf(address(npm));
    }
}
