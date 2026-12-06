// SPDX-License-Identifier: GPL-3.0-only
pragma solidity 0.8.30;

import {Initializable} from "@openzeppelin/contracts-upgradeable/proxy/utils/Initializable.sol";
import {IAccessControl} from "@openzeppelin/contracts/access/IAccessControl.sol";
import {ERC1967Proxy} from "@openzeppelin/contracts/proxy/ERC1967/ERC1967Proxy.sol";
import {MercVault} from "src/MercVault.sol";
import {MercVaultStorage} from "src/MercVaultStorage.sol";
import {IMercVault} from "src/interfaces/IMercVault.sol";
import {MockERC20} from "test/mocks/MockERC20.sol";
import {MockHSS} from "test/mocks/MockHSS.sol";
import {MockHTS} from "test/mocks/MockHTS.sol";
import {VaultTestBase} from "test/utils/VaultTestBase.sol";

/// @title MercVaultSafetyTest
/// @notice watchdog, heartbeat, dead man's switch, resume, emergencyStop, system call checks,
/// admin functions and upgrades (spec vault-core: watchdog, switch, system calls).
contract MercVaultSafetyTest is VaultTestBase {
    uint256 internal constant RATE_FELL = 1 << 0;
    uint256 internal constant RATIO_FELL = 1 << 1;
    uint256 internal constant KEYS_CHANGED = 1 << 2;
    uint256 internal constant CODE_CHANGED = 1 << 3;
    uint256 internal constant POOL_DISCOUNT = 1 << 4;
    uint256 internal constant HEARTBEAT_STALE = 1 << 5;

    // ---------------------------------------------------------------- watchdog

    function test_watchdog_passesWhenEverythingHolds() external {
        _heartbeat();
        _setAllBands();
        assertEq(vault.watchdog(), 0);
        assertFalse(vault.buyPaused(address(hbarx)));
        (uint256 buyId,) = _positions(address(hbarx));
        assertFalse(_burned(buyId));
    }

    /// Scenario: rate fell.
    function test_watchdog_rateFell() external {
        _heartbeat();
        _setAllBands();
        (uint256 hBuy, uint256 hSell) = _positions(address(hbarx));
        stader.setRate(RATE - 1);

        vm.expectEmit(address(vault));
        emit IMercVault.BuySidePulled(address(hbarx), stranger, RATE_FELL);
        vm.expectEmit(address(vault));
        emit IMercVault.WatchdogTripped(RATE_FELL);
        vm.prank(stranger);
        uint256 reasons = vault.watchdog();

        assertEq(reasons & RATE_FELL, RATE_FELL);
        assertTrue(vault.buyPaused(address(hbarx)));
        assertTrue(vault.buyPaused(address(xsauce)));
        assertTrue(_burned(hBuy));
        assertFalse(_burned(hSell));
    }

    function test_watchdog_rateReadFailureCountsAsFall() external {
        _heartbeat();
        stader.setBroken(true);
        assertEq(vault.watchdog() & RATE_FELL, RATE_FELL);
    }

    function test_watchdog_ratioFell() external {
        _heartbeat();
        sauce.burn(address(infinity), 1e6);
        assertEq(vault.watchdog(), RATIO_FELL);
    }

    function test_watchdog_keysChanged() external {
        _heartbeat();
        MockHTS(HTS).setKeyVersion(address(hbarx), 1);
        assertEq(vault.watchdog(), KEYS_CHANGED);
    }

    function test_watchdog_pauseTripsKeysChanged() external {
        _heartbeat();
        vm.warp(block.timestamp + 1); // total supply moves; only the pause state counts
        assertEq(vault.watchdog(), 0);
        MockHTS(HTS).setPaused(address(hbarx), true);
        assertEq(vault.watchdog(), KEYS_CHANGED);
    }

    function test_watchdog_doesNotRescheduleAfterStop() external {
        vm.prank(guardian);
        vault.emergencyStop();
        vm.warp(block.timestamp + 1000);
        uint256 before = MockHSS(HSS).count();
        vault.watchdog();
        assertEq(MockHSS(HSS).count(), before);
    }

    function test_heartbeat_revertsWhenStopped() external {
        vm.prank(guardian);
        vault.emergencyStop();
        vm.expectRevert(IMercVault.VaultStopped.selector);
        vm.prank(agent);
        vault.heartbeat();
    }

    function test_watchdog_codeChanged() external {
        _heartbeat();
        vm.etch(address(stader), bytes.concat(address(stader).code, hex"00"));
        assertEq(vault.watchdog(), CODE_CHANGED);
    }

    function test_watchdog_poolDiscount() external {
        _heartbeat();
        _setPoolPrice(hbarxPool, address(hbarx), 123_000_000); // 5.4% below R, limit 5%
        assertEq(vault.watchdog(), POOL_DISCOUNT);
        _setPoolPrice(hbarxPool, address(hbarx), 124_000_000); // 4.6% below R
        assertEq(vault.watchdog(), 0);
    }

    function test_watchdog_heartbeatStale() external {
        _heartbeat();
        vm.warp(block.timestamp + 601);
        assertEq(vault.watchdog(), HEARTBEAT_STALE);
    }

    function test_watchdog_schedulesItsNextRunOnce() external {
        _heartbeat();
        uint256 before = MockHSS(HSS).count();
        vault.watchdog();
        address next = MockHSS(HSS).last();
        MockHSS.Scheduled memory c = MockHSS(HSS).get(next);
        assertEq(c.to, address(vault));
        assertEq(c.second, block.timestamp + 300);
        assertEq(c.data, abi.encodeCall(IMercVault.watchdog, ()));
        assertEq(MockHSS(HSS).count(), before + 1);

        vault.watchdog(); // a manual run while one is pending does not add another
        assertEq(MockHSS(HSS).count(), before + 1);

        vm.prank(agent);
        vault.heartbeat();
        _runSchedule(next); // the scheduled run books the next one
        assertEq(
            MockHSS(HSS).get(MockHSS(HSS).last()).data, abi.encodeCall(IMercVault.watchdog, ())
        );
    }

    function test_watchdog_pullsEvenWhenSchedulingFails() external {
        _heartbeat();
        _setAllBands();
        stader.setRate(RATE - 1);
        MockHSS(HSS).setScheduleCode(10);
        vm.expectEmit(address(vault));
        emit IMercVault.SystemCallFailed(HSS, 10);
        uint256 reasons = vault.watchdog();
        assertEq(reasons, RATE_FELL);
        assertTrue(vault.buyPaused(address(hbarx)));
    }

    // ---------------------------------------------------------------- heartbeat and switch

    function test_heartbeat_schedulesTheSwitch() external {
        uint64 deadline = uint64(block.timestamp + 900);
        vm.expectEmit(address(vault));
        emit IMercVault.Heartbeat(deadline, address(uint160(0x5C4ED001)));
        address s = _heartbeat();
        MockHSS.Scheduled memory c = MockHSS(HSS).get(s);
        assertEq(c.to, address(vault));
        assertEq(c.second, deadline);
        assertEq(c.payer, address(vault));
        assertEq(c.data, abi.encodeCall(IMercVault.pullBuySide, (address(0))));
        (uint64 last, uint64 fire) = vault.heartbeatInfo();
        assertEq(last, block.timestamp);
        assertEq(fire, deadline);
    }

    function test_heartbeat_deletesThePreviousSwitch() external {
        address first = _heartbeat();
        vm.warp(block.timestamp + 60);
        address second = _heartbeat();
        assertTrue(MockHSS(HSS).get(first).deleted);
        assertFalse(MockHSS(HSS).get(second).deleted);
    }

    /// A heartbeat in the deadline second still deletes the old switch, which may be pending.
    function test_heartbeat_deletesTheSwitchAtItsDeadline() external {
        address first = _heartbeat();
        (, uint64 deadline) = vault.heartbeatInfo();
        vm.warp(deadline);
        address second = _heartbeat();
        assertTrue(MockHSS(HSS).get(first).deleted);
        assertFalse(MockHSS(HSS).get(second).deleted);
    }

    /// A switch that already ran or was deleted does not block the next heartbeat.
    function test_heartbeat_ignoresASpentSwitch() external {
        int64[3] memory gone = [int64(201), int64(212), int64(213)];
        for (uint256 i = 0; i < gone.length; ++i) {
            _heartbeat();
            (, uint64 deadline) = vault.heartbeatInfo();
            vm.warp(deadline);
            MockHSS(HSS).setDeleteCode(gone[i]);
            _heartbeat();
            MockHSS(HSS).setDeleteCode(0);
        }
    }

    function test_heartbeat_movesToTheNextFreeSecond() external {
        MockHSS(HSS).setFull(block.timestamp + 900, true);
        MockHSS(HSS).setFull(block.timestamp + 901, true);
        _heartbeat();
        (, uint64 fire) = vault.heartbeatInfo();
        assertEq(fire, block.timestamp + 902);
    }

    function test_heartbeat_revertsForStranger() external {
        vm.expectRevert(
            abi.encodeWithSelector(
                IAccessControl.AccessControlUnauthorizedAccount.selector,
                stranger,
                vault.AGENT_ROLE()
            )
        );
        vm.prank(stranger);
        vault.heartbeat();
    }

    /// Scenario: agent stops.
    function test_deadManSwitch_pullsEveryBuyBand() external {
        address s = _heartbeat();
        _setAllBands();
        (uint256 hBuy, uint256 hSell) = _positions(address(hbarx));
        (uint256 xBuy,) = _positions(address(xsauce));

        _runSchedule(s); // no heartbeat arrived before the deadline

        assertTrue(_burned(hBuy));
        assertTrue(_burned(xBuy));
        assertFalse(_burned(hSell));
        assertTrue(vault.buyPaused(address(hbarx)));
        assertTrue(vault.buyPaused(address(xsauce)));
    }

    function test_heartbeat_afterTheSwitchFiredStartsANewOne() external {
        address s = _heartbeat();
        _runSchedule(s);
        MockHSS(HSS).setDeleteCode(201); // deleting a spent schedule would fail
        address next = _heartbeat();
        assertTrue(next != s);
    }

    // ---------------------------------------------------------------- system call checks

    /// Scenario: schedule fails.
    function test_heartbeat_revertsWhenScheduleFails() external {
        MockHSS(HSS).setScheduleCode(10);
        vm.expectRevert(
            abi.encodeWithSelector(IMercVault.SystemCallReverted.selector, HSS, int64(10))
        );
        vm.prank(agent);
        vault.heartbeat();
    }

    function test_heartbeat_revertsWhenDeleteFails() external {
        _heartbeat();
        MockHSS(HSS).setDeleteCode(10);
        vm.expectRevert(
            abi.encodeWithSelector(IMercVault.SystemCallReverted.selector, HSS, int64(10))
        );
        vm.prank(agent);
        vault.heartbeat();
    }

    function test_setTokenConfig_revertsWhenAssociationFails() external {
        MockERC20 other = new MockERC20("OTHER", 8);
        MockHTS(HTS).setAssociateCode(184);
        IMercVault.TokenConfig memory cfg = _hbarxConfig();
        vm.expectRevert(
            abi.encodeWithSelector(IMercVault.SystemCallReverted.selector, HTS, int64(184))
        );
        vm.prank(guardian);
        vault.setTokenConfig(address(other), cfg);
    }

    function test_associatesTokensAndPositionNft() external view {
        assertTrue(MockHTS(HTS).associated(address(vault), lpNft));
        assertTrue(MockHTS(HTS).associated(address(vault), address(hbarx)));
        assertTrue(MockHTS(HTS).associated(address(vault), address(whbar)));
        assertTrue(MockHTS(HTS).associated(address(vault), address(xsauce)));
        assertTrue(MockHTS(HTS).associated(address(vault), address(sauce)));
    }

    function test_setTokenConfig_reconfigureAcceptsExistingAssociation() external {
        vm.expectEmit(address(vault));
        emit IMercVault.TokenConfigured(address(hbarx), _hbarxConfig());
        vm.prank(guardian);
        vault.setTokenConfig(address(hbarx), _hbarxConfig());
    }

    function test_setTokenConfig_revertsWhenPoolDoesNotMatch() external {
        IMercVault.TokenConfig memory cfg = _hbarxConfig();
        cfg.pool = address(xsaucePool);
        vm.expectRevert(abi.encodeWithSelector(IMercVault.TokenNotEnabled.selector, address(hbarx)));
        vm.prank(guardian);
        vault.setTokenConfig(address(hbarx), cfg);
    }

    function test_setTokenConfig_disabledTokenStopsQuoting() external {
        IMercVault.TokenConfig memory cfg = _hbarxConfig();
        cfg.enabled = false;
        vm.prank(guardian);
        vault.setTokenConfig(address(hbarx), cfg);
        vm.expectRevert(abi.encodeWithSelector(IMercVault.TokenNotEnabled.selector, address(hbarx)));
        vm.prank(agent);
        vault.setBands(address(hbarx), _hbarxBuy(), _hbarxSell(), PROOF);
    }

    // ---------------------------------------------------------------- resume

    function test_resume_afterTripWithFreshProof() external {
        _heartbeat();
        stader.setRate(RATE - 1);
        vault.watchdog();
        assertTrue(vault.buyPaused(address(hbarx)));

        bytes32 fresh = keccak256("fresh proof");
        vm.expectEmit(address(vault));
        emit IMercVault.Resumed(address(hbarx), fresh, agent);
        vm.prank(agent);
        vault.resume(address(hbarx), fresh);
        assertFalse(vault.buyPaused(address(hbarx)));
    }

    function test_resume_revertsWhileAnInvariantFails() external {
        _heartbeat();
        vm.prank(agent);
        vault.pullBuySide(address(hbarx));
        vm.warp(block.timestamp + 601);
        vm.expectRevert(
            abi.encodeWithSelector(IMercVault.InvariantsBroken.selector, HEARTBEAT_STALE)
        );
        vm.prank(agent);
        vault.resume(address(hbarx), PROOF);
    }

    function test_resume_bigBuySideNeedsTheGuardian() external {
        _heartbeat();
        vm.prank(guardian);
        vault.setBands(address(hbarx), _band(127_000_000, 128_500_000, 60_000e8), _noBand(), PROOF);
        npm.setFailing(true); // the pull cannot remove the band, so its size stays
        vm.prank(agent);
        vault.pullBuySide(address(hbarx));
        npm.setFailing(false);

        vm.expectRevert(
            abi.encodeWithSelector(IMercVault.SizeAboveLimit.selector, 60_000e8, 50_000e8)
        );
        vm.prank(agent);
        vault.resume(address(hbarx), PROOF);

        vm.prank(guardian);
        vault.resume(address(hbarx), PROOF);
        assertFalse(vault.buyPaused(address(hbarx)));
    }

    function test_resume_revertsForStranger() external {
        vm.expectRevert(
            abi.encodeWithSelector(
                IAccessControl.AccessControlUnauthorizedAccount.selector,
                stranger,
                vault.AGENT_ROLE()
            )
        );
        vm.prank(stranger);
        vault.resume(address(hbarx), PROOF);
    }

    // ---------------------------------------------------------------- emergency stop

    function test_emergencyStop_removesAllBandsAndStops() external {
        _setAllBands();
        (uint256 hBuy, uint256 hSell) = _positions(address(hbarx));
        vm.expectEmit(address(vault));
        emit IMercVault.EmergencyStopped(guardian);
        vm.prank(guardian);
        vault.emergencyStop();
        assertTrue(_burned(hBuy));
        assertTrue(_burned(hSell));

        vm.expectRevert(IMercVault.VaultStopped.selector);
        vm.prank(agent);
        vault.setBands(address(hbarx), _noBand(), _hbarxSell(), PROOF);
        vm.expectRevert(IMercVault.VaultStopped.selector);
        vm.prank(guardian);
        vault.resume(address(hbarx), PROOF);
    }

    function test_emergencyStop_guardianOnly() external {
        vm.expectRevert(
            abi.encodeWithSelector(
                IAccessControl.AccessControlUnauthorizedAccount.selector,
                agent,
                vault.GUARDIAN_ROLE()
            )
        );
        vm.prank(agent);
        vault.emergencyStop();
    }

    // ---------------------------------------------------------------- admin and upgrades

    /// Review finding (vault): a share above 100% in a bps limit is not a limit. A performance
    /// fee above 100% makes the payout `gross - fee` underflow, so settle reverts for the queue.
    function test_setLimits_rejectsBpsAbove100Percent() external {
        IMercVault.Limits memory l = vault.limits();
        l.performanceFeeBps = 10_001;
        vm.prank(guardian);
        vm.expectRevert(IMercVault.LimitOutOfRange.selector);
        vault.setLimits(l);
        l = vault.limits();
        l.inventoryNavBps = 10_001;
        vm.prank(guardian);
        vm.expectRevert(IMercVault.LimitOutOfRange.selector);
        vault.setLimits(l);
        l = vault.limits();
        l.dailyLossBps = 10_001;
        vm.prank(guardian);
        vm.expectRevert(IMercVault.LimitOutOfRange.selector);
        vault.setLimits(l);
        l = vault.limits();
        l.maxPoolDiscountBps = 10_001;
        vm.prank(guardian);
        vm.expectRevert(IMercVault.LimitOutOfRange.selector);
        vault.setLimits(l);
        l = vault.limits();
        l.performanceFeeBps = 10_000;
        vm.prank(guardian);
        vault.setLimits(l);
    }

    function test_initialize_rejectsBpsAbove100Percent() external {
        IMercVault.Limits memory l = vault.limits();
        l.dailyLossBps = 10_001;
        address impl = address(new MercVault());
        vm.expectRevert(IMercVault.LimitOutOfRange.selector);
        new ERC1967Proxy(
            impl, abi.encodeCall(MercVault.initialize, (agent, guardian, l, address(npm), lpNft))
        );
    }

    function test_setLimits_guardianOnly() external {
        IMercVault.Limits memory l = _limits();
        l.minMargin = 2_000_000;
        vm.expectRevert(
            abi.encodeWithSelector(
                IAccessControl.AccessControlUnauthorizedAccount.selector,
                agent,
                vault.GUARDIAN_ROLE()
            )
        );
        vm.prank(agent);
        vault.setLimits(l);

        vm.expectEmit(address(vault));
        emit IMercVault.LimitsUpdated(l);
        vm.prank(guardian);
        vault.setLimits(l);
        assertEq(vault.limits().minMargin, 2_000_000);
    }

    function test_upgrade_guardianOnly() external {
        MercVault next = new MercVault();
        vm.expectRevert(
            abi.encodeWithSelector(
                IAccessControl.AccessControlUnauthorizedAccount.selector,
                agent,
                vault.GUARDIAN_ROLE()
            )
        );
        vm.prank(agent);
        vault.upgradeToAndCall(address(next), "");

        vm.prank(guardian);
        vault.upgradeToAndCall(address(next), "");
        assertEq(vault.rateOf(address(hbarx)), RATE); // state survives
    }

    function test_initialize_onlyOnce() external {
        vm.expectRevert(Initializable.InvalidInitialization.selector);
        vault.initialize(agent, guardian, _limits(), address(npm), lpNft);
        MercVault impl = new MercVault();
        vm.expectRevert(Initializable.InvalidInitialization.selector);
        impl.initialize(agent, guardian, _limits(), address(npm), lpNft);
    }

    function test_roles() external view {
        assertTrue(vault.hasRole(vault.AGENT_ROLE(), agent));
        assertTrue(vault.hasRole(vault.GUARDIAN_ROLE(), guardian));
        assertTrue(vault.hasRole(vault.DEFAULT_ADMIN_ROLE(), guardian));
        assertFalse(vault.hasRole(vault.DEFAULT_ADMIN_ROLE(), agent));
        assertEq(vault.AGENT_ROLE(), keccak256("AGENT_ROLE"));
        assertEq(vault.GUARDIAN_ROLE(), keccak256("GUARDIAN_ROLE"));
    }

    function test_storageSlotIsErc7201() external pure {
        bytes32 expected = keccak256(abi.encode(uint256(keccak256("merc.storage.MercVault")) - 1))
            & ~bytes32(uint256(0xff));
        assertEq(MercVaultStorage.SLOT, expected);
    }
}
