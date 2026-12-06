// SPDX-License-Identifier: GPL-3.0-only
pragma solidity 0.8.30;

import {IAccessControl} from "@openzeppelin/contracts/access/IAccessControl.sol";
import {ERC1967Utils} from "@openzeppelin/contracts/proxy/ERC1967/ERC1967Utils.sol";
import {Upgrade} from "script/Upgrade.s.sol";
import {MercVaultStorage} from "src/MercVaultStorage.sol";
import {IMercVault} from "src/interfaces/IMercVault.sol";
import {LayoutProbe} from "test/mocks/LayoutProbe.sol";
import {MercVaultNext} from "test/mocks/MercVaultNext.sol";
import {MockHSS} from "test/mocks/MockHSS.sol";
import {VaultTestBase} from "test/utils/VaultTestBase.sol";

/// @title MercVaultUpgradeTest
/// @notice Upgrade.s.sol, the OpenZeppelin upgrade-safety check, and the storage layout check:
/// every ERC-7201 field sits at a pinned slot before and after an upgrade.
/// @dev The OpenZeppelin validator does not see the layout, because it lives in a library
/// (`MercVaultStorage`). The slot pins here are the layout check. A reordered, removed or
/// resized field moves a slot and fails `test_layout_everyFieldIsPinnedByName`, which pins every
/// field through `LayoutProbe`. `_assertLayout` checks the live proxy before and after an
/// upgrade.
contract MercVaultUpgradeTest is VaultTestBase {
    bytes32 internal constant BASE = MercVaultStorage.SLOT;
    uint256 internal constant U64 = type(uint64).max;
    uint256 internal constant U128 = type(uint128).max;
    uint64 internal constant NONCE = 77;
    uint256 internal constant WITHDRAWAL = 5;
    address internal constant SHARE_TOKEN = address(0x5AA2E);

    Upgrade internal upgrader;

    function setUp() public override {
        super.setUp();
        upgrader = new Upgrade();
        _fillState();
    }

    /// Storage layout check: each field of MercVaultStorage.Layout sits at its pinned slot.
    function test_layout_fieldsArePinned() external view {
        _assertLayout();
    }

    /// Storage layout check for every field: a probe writes each Layout field by name, and
    /// each value must sit at its pinned slot and bit offset. This covers the fields without a
    /// view (withdrawQueue, entryPrice, settleSchedule, day, dayStartNav, windingDown).
    function test_layout_everyFieldIsPinnedByName() external {
        LayoutProbe probe = new LayoutProbe();
        address token = address(0xA0);
        address holder = address(0xB0);
        probe.writeAll(token, holder);
        address p = address(probe);
        uint256 k = uint256(uint160(token));
        // 0 to 4: limits
        assertEq(_at(p, _slot(0)), 1 | (2 << 16) | (3 << 32) | (4 << 48) | (5 << 64), "0");
        assertEq(_at(p, _slot(1)), 6, "1 guardianAbove");
        assertEq(_at(p, _slot(2)), 7, "2 depositCap");
        assertEq(_at(p, _slot(3)), 8, "3 windDownFloor");
        assertEq(_at(p, _slot(4)), 9 | (10 << 32) | (11 << 64), "4 timeouts");
        // 5: tokens
        bytes32 t = _map(k, 5);
        assertEq(_at(p, t), 0x11, "5 underlying");
        assertEq(_at(p, _add(t, 1)), 0x12, "5 pool");
        assertEq(_at(p, _add(t, 2)), 0x13 | (1 << 160) | (1 << 168), "5 target, flags");
        // 6: bands
        bytes32 b = _map(k, 6);
        assertEq(_at(p, b), 21 | (22 << 128), "6 buy edges");
        assertEq(_at(p, _add(b, 1)), 23, "6 buy amount");
        assertEq(_at(p, _add(b, 2)), 24 | (25 << 128), "6 sell edges");
        assertEq(_at(p, _add(b, 3)), 26, "6 sell amount");
        assertEq(_at(p, _add(b, 4)), 27, "6 buyPosition");
        assertEq(_at(p, _add(b, 5)), 28, "6 sellPosition");
        assertEq(_at(p, _add(b, 6)), 29, "6 centerRate");
        // 7 to 10: mappings
        assertEq(_at(p, _map(k, 7)), 1, "7 buyPaused");
        assertEq(_at(p, _map(k, 8)), 31, "8 lastRate");
        assertEq(_at(p, _map(k, 9)), 32, "9 watched");
        assertEq(_at(p, _map(33, 10)), 1, "10 nonceUsed");
        // 11: withdrawals (token, amount, readyAt | schedule | done)
        bytes32 w = _map(34, 11);
        assertEq(_at(p, w), 0x35, "11 token");
        assertEq(_at(p, _add(w, 1)), 36, "11 amount");
        assertEq(_at(p, _add(w, 2)), 37 | (0x38 << 64) | (1 << 224), "11 packed");
        // 12: withdrawQueue (length, then holder and shares per entry)
        assertEq(_at(p, _slot(12)), 1, "12 length");
        bytes32 q = keccak256(abi.encode(_slot(12)));
        assertEq(_at(p, q), uint160(holder), "12 holder");
        assertEq(_at(p, _add(q, 1)), 39, "12 shares");
        // 13: entryPrice
        assertEq(_at(p, _map(uint256(uint160(holder)), 13)), 40, "13 entryPrice");
        // 14 to 19
        assertEq(_at(p, _slot(14)), 0x41 | (42 << 160), "14 shareToken, lastHeartbeat");
        assertEq(_at(p, _slot(15)), 0x43 | (44 << 160), "15 switchSchedule, deadline");
        assertEq(_at(p, _slot(16)), 0x45, "16 watchdogSchedule");
        assertEq(_at(p, _slot(17)), 0x46, "17 settleSchedule");
        assertEq(_at(p, _slot(18)), 47, "18 day");
        assertEq(_at(p, _slot(19)), 48, "19 dayStartNav");
        // 20: stopped (byte 0) and windingDown (byte 1), set one at a time
        assertEq(_at(p, _slot(20)), 0, "20 flags clear");
        probe.setFlags(true, false);
        assertEq(_at(p, _slot(20)), 1, "20 stopped");
        probe.setFlags(false, true);
        assertEq(_at(p, _slot(20)), 1 << 8, "20 windingDown");
        // 21 to 23
        assertEq(_at(p, _slot(21)), 1, "21 tokenList length");
        assertEq(_at(p, keccak256(abi.encode(_slot(21)))), k, "21 tokenList[0]");
        assertEq(_at(p, _slot(22)), 0x49, "22 positionManager");
        assertEq(_at(p, _slot(23)), 0x50 | (51 << 160), "23 positionNft, watchdogDeadline");
        assertEq(_at(p, _slot(24)), 52, "24 withdrawalCount");
        // 25 to 29: pooling fields appended in M6
        assertEq(_at(p, _map(uint256(uint160(holder)), 25)), 53, "25 lockedShares");
        assertEq(_at(p, _map(k, 26)), 54, "26 pendingTokens");
        assertEq(_at(p, _slot(27)), 0x55, "27 saucePool");
        assertEq(_at(p, _slot(28)), 0x56 | (57 << 160), "28 sauceToken, settleDeadline");
        assertEq(_at(p, _slot(29)), 58, "29 queueHead");
        assertEq(_at(p, _map(uint256(uint160(holder)), 30)), 59, "30 entryShares");
    }

    /// The guardian upgrades through the script. State and slots survive, the new code runs.
    function test_upgrade_keepsStateAndLayout() external {
        MercVaultNext next = new MercVaultNext();
        (IMercVault.Band memory buyBefore, IMercVault.Band memory sellBefore) =
            vault.bandsOf(address(hbarx));

        upgrader.upgrade(address(vault), guardian, address(next), "");

        assertEq(MercVaultNext(payable(address(vault))).version(), 2);
        assertEq(_implementation(), address(next));
        (IMercVault.Band memory buy, IMercVault.Band memory sell) = vault.bandsOf(address(hbarx));
        assertEq(abi.encode(buy, sell), abi.encode(buyBefore, sellBefore));
        assertTrue(vault.hasRole(vault.AGENT_ROLE(), agent));
        assertTrue(vault.hasRole(vault.GUARDIAN_ROLE(), guardian));
        _assertLayout();
    }

    /// Only the guardian can upgrade, also through the script.
    function test_upgrade_agentCannotUpgrade() external {
        address before = _implementation();
        MercVaultNext next = new MercVaultNext();
        vm.expectRevert(
            abi.encodeWithSelector(
                IAccessControl.AccessControlUnauthorizedAccount.selector,
                agent,
                vault.GUARDIAN_ROLE()
            )
        );
        upgrader.upgrade(address(vault), agent, address(next), "");
        assertEq(_implementation(), before);
    }

    /// An implementation without UUPS support is refused, so a wrong address cannot brick the
    /// proxy.
    function test_upgrade_rejectsNonUupsImplementation() external {
        address before = _implementation();
        vm.expectRevert(
            abi.encodeWithSelector(ERC1967Utils.ERC1967InvalidImplementation.selector, address(npm))
        );
        upgrader.upgrade(address(vault), guardian, address(npm), "");
        assertEq(_implementation(), before);
    }

    /// The OpenZeppelin upgrade-safety check passes with linked adapter libraries allowed.
    /// Runs the upgrades-core npm package through ffi, so it needs Node and the npm
    /// registry.
    /// The validator refuses a build-info folder with two copies of MercVault, which
    /// incremental local builds leave behind. CI builds once, so CI always runs the check, and
    /// the test fails instead of skipping when `CI` is set.
    /// Locally: `forge clean && forge build`, then run this test.
    function test_validate_ozUpgradeSafety() external {
        uint256 files = vm.readDir("out/build-info").length;
        if (files > 1) {
            // CI builds once; more files there mean the check would never run.
            assertFalse(vm.envOr("CI", false), "CI build has more than one build-info file");
            emit log_named_uint("skipped: build-info files, run forge clean first", files);
            vm.skip(true);
        }
        upgrader.validate();
    }

    // ------------------------------------------------------------------ helpers

    /// Puts a known, non-zero value into as many fields as the M1 functions can reach, and
    /// writes the later-milestone fields that have a view.
    function _fillState() internal {
        IMercVault.Limits memory l = _limits();
        l.depositCap = 7e8;
        l.windDownFloor = 9e8;
        vm.prank(guardian);
        vault.setLimits(l);
        _heartbeat();
        _setAllBands();
        vault.watchdog();
        vm.prank(agent);
        vault.pullBuySide(address(xsauce));
        // Later-milestone fields, written where the layout says they live.
        vm.store(address(vault), _map(uint256(NONCE), 10), bytes32(uint256(1)));
        bytes32 w = _map(WITHDRAWAL, 11);
        vm.store(address(vault), w, bytes32(uint256(uint160(address(hbarx)))));
        vm.store(address(vault), _add(w, 1), bytes32(uint256(123e8)));
        uint256 packed = uint256(1_800_000_000) | (uint256(uint160(address(0x5C4E))) << 64)
            | (uint256(1) << 224);
        vm.store(address(vault), _add(w, 2), bytes32(packed));
        uint256 slot14 = uint256(vm.load(address(vault), _slot(14)));
        vm.store(
            address(vault),
            _slot(14),
            bytes32((slot14 & ~uint256(type(uint160).max)) | uint160(SHARE_TOKEN))
        );
    }

    /// Reads every pinned slot and compares it with the views.
    function _assertLayout() internal view {
        IMercVault.Limits memory l = vault.limits();
        // limits: slots 0 to 4
        uint256 s0 = _word(_slot(0));
        assertEq(s0 & 0xffff, l.inventoryNavBps, "inventoryNavBps");
        assertEq((s0 >> 16) & 0xffff, l.dailyLossBps, "dailyLossBps");
        assertEq((s0 >> 32) & 0xffff, l.maxPoolDiscountBps, "maxPoolDiscountBps");
        assertEq((s0 >> 48) & 0xffff, l.performanceFeeBps, "performanceFeeBps");
        assertEq((s0 >> 64) & U128, l.minMargin, "minMargin");
        assertEq(_word(_slot(1)), l.guardianAbove, "guardianAbove");
        assertEq(_word(_slot(2)), 7e8, "depositCap");
        assertEq(_word(_slot(3)), 9e8, "windDownFloor");
        uint256 s4 = _word(_slot(4));
        assertEq(s4 & 0xffffffff, l.heartbeatTimeout, "heartbeatTimeout");
        assertEq((s4 >> 32) & 0xffffffff, l.deadManDelay, "deadManDelay");
        assertEq((s4 >> 64) & 0xffffffff, l.watchdogInterval, "watchdogInterval");

        // tokens: slot 5
        bytes32 t = _map(uint256(uint160(address(xsauce))), 5);
        assertEq(_word(t), uint160(address(sauce)), "tokens.underlying");
        assertEq(_word(_add(t, 1)), uint160(address(xsaucePool)), "tokens.pool");
        uint256 t2 = _word(_add(t, 2));
        assertEq(t2 & type(uint160).max, uint160(address(infinity)), "tokens.stakingTarget");
        assertEq((t2 >> 160) & 0xff, 1, "tokens.instantRedeem");
        assertEq((t2 >> 168) & 0xff, 1, "tokens.enabled");

        // bands: slot 6 (buy, sell, buyPosition, sellPosition, centerRate)
        (IMercVault.Band memory buy, IMercVault.Band memory sell) = vault.bandsOf(address(hbarx));
        (uint256 buyId, uint256 sellId) = vault.positionsOf(address(hbarx));
        bytes32 b = _map(uint256(uint160(address(hbarx))), 6);
        assertEq(_word(b), uint256(buy.lower) | (uint256(buy.upper) << 128), "bands.buy edges");
        assertEq(_word(_add(b, 1)), buy.amount, "bands.buy amount");
        assertEq(_word(_add(b, 2)), uint256(sell.lower) | (uint256(sell.upper) << 128), "sell");
        assertEq(_word(_add(b, 3)), sell.amount, "bands.sell amount");
        assertEq(_word(_add(b, 4)), buyId, "bands.buyPosition");
        assertEq(_word(_add(b, 5)), sellId, "bands.sellPosition");
        assertEq(_word(_add(b, 6)), RATE, "bands.centerRate");
        assertGt(buy.amount, 0);

        // buyPaused 7, lastRate 8, watched 9
        assertEq(_word(_map(uint256(uint160(address(xsauce))), 7)), 1, "buyPaused");
        assertTrue(vault.buyPaused(address(xsauce)));
        assertEq(_word(_map(uint256(uint160(address(hbarx))), 8)), RATE, "lastRate");
        assertEq(
            vm.load(address(vault), _map(uint256(uint160(address(stader))), 9)),
            address(stader).codehash,
            "watched"
        );

        // nonceUsed 10, withdrawals 11 (written in _fillState, read through the views)
        assertTrue(vault.nonceUsed(NONCE), "nonceUsed");
        IMercVault.Withdrawal memory wd = vault.withdrawalOf(WITHDRAWAL);
        assertEq(wd.token, address(hbarx), "withdrawals.token");
        assertEq(wd.amount, 123e8, "withdrawals.amount");
        assertEq(wd.readyAt, 1_800_000_000, "withdrawals.readyAt");
        assertEq(wd.schedule, address(0x5C4E), "withdrawals.schedule");
        assertTrue(wd.done, "withdrawals.done");

        // shareToken + lastHeartbeat 14, switchSchedule + switchDeadline 15, watchdogSchedule 16
        (uint64 last, uint64 deadline) = vault.heartbeatInfo();
        uint256 s14 = _word(_slot(14));
        assertEq(address(uint160(s14)), SHARE_TOKEN, "shareToken");
        assertEq(vault.shareToken(), SHARE_TOKEN);
        assertEq((s14 >> 160) & U64, last, "lastHeartbeat");
        uint256 s15 = _word(_slot(15));
        assertEq(MockHSS(HSS).get(address(uint160(s15))).payer, address(vault), "switchSchedule");
        assertTrue(address(uint160(s15)) != address(0), "switchSchedule set");
        assertEq((s15 >> 160) & U64, deadline, "switchDeadline");
        assertTrue(_word(_slot(16)) != 0, "watchdogSchedule");

        // stopped + windingDown 20 (both false)
        assertEq(_word(_slot(20)), 0, "stopped, windingDown");
        // tokenList 21
        assertEq(_word(_slot(21)), 2, "tokenList length");
        bytes32 list = keccak256(abi.encode(_slot(21)));
        assertEq(_word(list), uint160(address(hbarx)), "tokenList[0]");
        assertEq(_word(_add(list, 1)), uint160(address(xsauce)), "tokenList[1]");
        // positionManager 22, positionNft + watchdogDeadline 23
        assertEq(_word(_slot(22)), uint160(address(npm)), "positionManager");
        uint256 s23 = _word(_slot(23));
        assertEq(address(uint160(s23)), lpNft, "positionNft");
        assertEq(
            (s23 >> 160) & U64,
            MockHSS(HSS).get(address(uint160(_word(_slot(16))))).second,
            "watchdogDeadline"
        );
    }

    function _implementation() internal view returns (address) {
        return address(uint160(_word(ERC1967Utils.IMPLEMENTATION_SLOT)));
    }

    function _word(
        bytes32 slot
    ) internal view returns (uint256) {
        return _at(address(vault), slot);
    }

    function _at(
        address target,
        bytes32 slot
    ) internal view returns (uint256) {
        return uint256(vm.load(target, slot));
    }

    function _slot(
        uint256 i
    ) internal pure returns (bytes32) {
        return bytes32(uint256(BASE) + i);
    }

    function _add(
        bytes32 slot,
        uint256 i
    ) internal pure returns (bytes32) {
        return bytes32(uint256(slot) + i);
    }

    function _map(
        uint256 key,
        uint256 field
    ) internal pure returns (bytes32) {
        return keccak256(abi.encode(key, _slot(field)));
    }
}
