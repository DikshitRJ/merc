// SPDX-License-Identifier: GPL-3.0-only
pragma solidity 0.8.30;

import {IAccessControl} from "@openzeppelin/contracts/access/IAccessControl.sol";
import {IERC20} from "@openzeppelin/contracts/token/ERC20/IERC20.sol";
import {Vm} from "forge-std/Vm.sol";
import {MercVault} from "src/MercVault.sol";
import {IMercVault} from "src/interfaces/IMercVault.sol";
import {Nav} from "src/libraries/Nav.sol";
import {Pooling} from "src/libraries/Pooling.sol";
import {MockHSS} from "test/mocks/MockHSS.sol";
import {MockHTS} from "test/mocks/MockHTS.sol";
import {VaultTestBase} from "test/utils/VaultTestBase.sol";

/// @notice A holder that refuses HBAR, to show that one holder cannot stall the queue.
contract Rejecter {
    function deposit(
        MercVault v
    ) external payable {
        v.deposit{value: msg.value}();
    }

    function request(
        MercVault v,
        IERC20 token,
        uint256 shares
    ) external {
        token.approve(address(v), shares);
        v.requestWithdraw(shares);
    }

    receive() external payable {
        revert("no HBAR");
    }
}

/// @title MercVaultBooksTest
/// @notice settle, snapshot, wind-down, the scheduled settle and the NAV limits (spec
/// vault-pooling: withdrawal at settle; vault-safety: inventory and daily loss).
contract MercVaultBooksTest is VaultTestBase {
    bytes internal constant KYC_KEY =
        hex"02aabbccddeeff00112233445566778899aabbccddeeff00112233445566778899";

    address internal alice = makeAddr("alice");
    address internal bob = makeAddr("bob");
    address internal token;
    MercVault internal baseVault;
    /// Shares of the first deposit that stay in the vault for good.
    uint256 internal constant DEAD = Pooling.DEAD_SHARES;

    function setUp() public override {
        super.setUp();
        baseVault = vault;
        vault = _newVault();
        vm.deal(guardian, 100e8);
        vm.prank(guardian);
        token = vault.createShareToken{value: 10e8}(KYC_KEY);
        IMercVault.Limits memory l = vault.limits();
        l.depositCap = 10_000_000e8;
        vm.prank(guardian);
        vault.setLimits(l);
        _allow(alice);
        _allow(bob);
        vm.deal(alice, 1_000_000e8);
        vm.deal(bob, 1_000_000e8);
    }

    // ---------------------------------------------------------------- settle: payout and fee

    /// Scenario: Profit fee. The share price rose from 1.00 to 1.10 and the fee is 20%, so
    /// the holder pays 20% of the 0.10 gain per share.
    function test_settle_chargesThePerformanceFeeOnTheGain() external {
        _deposit(alice, 20_000e8);
        vm.deal(address(vault), address(vault).balance + 2000e8); // price 1.10
        _requestAll(alice);

        // Alice holds 20000 - DEAD shares. gross = shares * 1.10; gain = shares * 0.10; fee 20%.
        uint256 shares = 20_000e8 - DEAD;
        uint256 fee = (shares / 10) / 5;
        uint256 out = shares * 11 / 10 - fee;
        uint256 navAfter = 22_000e8 - out;
        vm.expectEmit(address(vault));
        emit IMercVault.WithdrawPaid(alice, 1, out, fee);
        vm.expectEmit(address(vault));
        emit IMercVault.Settled(1, navAfter, navAfter * 1e8 / DEAD, 0);
        vm.prank(guardian);
        vault.settle();

        assertEq(alice.balance, 1_000_000e8 - 20_000e8 + out);
        assertApproxEqAbs(fee, 400e8, 1e5);
        assertEq(address(vault).balance, navAfter, "the fee stays in the vault");
        assertEq(IERC20(token).totalSupply(), DEAD, "paid shares are burned");
        assertEq(IERC20(token).balanceOf(address(vault)), DEAD, "only the dead shares remain");
    }

    function test_settle_feeUsesTheWeightedEntryPrice() external {
        _deposit(alice, 10_000e8); // 10000 shares at 1.00
        vm.deal(address(vault), address(vault).balance + 2000e8); // price 1.20
        _deposit(alice, 12_000e8); // 10000 shares at 1.20: entry (1.00 + 1.20) / 2 = 1.10
        vm.deal(address(vault), address(vault).balance + 2000e8); // NAV 26000 for 20000 shares
        assertEq(vault.sharePrice(), 1.3e8);
        _requestAll(alice);
        // 10000 - DEAD shares at 1.00 and 10000 shares at 1.20, price now 1.30.
        uint256 entry = Nav.blendEntry(10_000e8 - DEAD, 1e8, 10_000e8, 1.2e8);
        (uint256 gross, uint256 fee) = Nav.payout(20_000e8 - DEAD, 1.3e8, entry, 2000);
        assertApproxEqAbs(fee, 800e8, 1e6, "20% of 0.20 * 20000");
        vm.expectEmit(address(vault));
        emit IMercVault.WithdrawPaid(alice, 1, gross - fee, fee);
        vm.prank(guardian);
        vault.settle();
    }

    function test_settle_noFeeAtOrBelowTheEntryPrice() external {
        _deposit(alice, 10_000e8);
        vm.deal(address(vault), 9000e8); // price 0.90
        _requestAll(alice);
        vm.expectEmit(address(vault));
        emit IMercVault.WithdrawPaid(alice, 1, (10_000e8 - DEAD) * 9 / 10, 0);
        vm.prank(guardian);
        vault.settle();
    }

    function test_settle_paysOnlyWhatWasRequestedAtOnePrice() external {
        _deposit(alice, 10_000e8);
        _deposit(bob, 10_000e8);
        vm.deal(address(vault), 30_000e8); // price 1.50
        vm.startPrank(alice);
        IERC20(token).approve(address(vault), 4000e8);
        vault.requestWithdraw(4000e8);
        vm.stopPrank();
        vm.prank(guardian);
        vault.settle();
        // 4000 * 1.5 = 6000, fee 20% of 2000 = 400
        assertEq(alice.balance, 1_000_000e8 - 10_000e8 + 5600e8);
        assertEq(IERC20(token).totalSupply(), 16_000e8);
        assertEq(vault.sharePrice(), (30_000e8 - 5600e8) * 1e8 / 16_000e8, "fee raises the price");
    }

    function test_settle_requestStaysQueuedWhenTheVaultHoldsTooLittleHbar() external {
        _deposit(alice, 20_000e8);
        // The vault parks 18000 HBAR in WHBAR: NAV is the same, liquid HBAR is not.
        vm.deal(address(vault), 2000e8);
        whbar.mint(address(vault), 18_000e8);
        _requestAll(alice);
        uint256 balance = alice.balance;
        vm.prank(guardian);
        vault.settle();
        assertEq(alice.balance, balance, "not paid yet");
        assertEq(IERC20(token).balanceOf(address(vault)), 20_000e8, "still locked");
        assertEq(IERC20(token).totalSupply(), 20_000e8);
        // Liquidity returns; the next settle pays.
        vm.deal(address(vault), 20_000e8);
        whbar.burn(address(vault), 18_000e8);
        vm.warp(block.timestamp + 1 days);
        vm.prank(guardian);
        vault.settle();
        assertEq(alice.balance, balance + 20_000e8 - DEAD);
        assertEq(IERC20(token).totalSupply(), DEAD);
    }

    function test_settle_paysInOrderAndInBatches() external {
        uint256 n = 25;
        for (uint256 i = 0; i < n; ++i) {
            address holder = makeAddr(string.concat("holder", vm.toString(i)));
            _allow(holder);
            vm.deal(holder, 100e8);
            vm.prank(holder);
            vault.deposit{value: 100e8}();
            _requestAll(holder);
        }
        vm.prank(guardian);
        vault.settle();
        assertEq(IERC20(token).totalSupply(), 5 * 100e8 + DEAD, "20 paid, 5 wait");
        assertEq(makeAddr("holder0").balance, 100e8 - DEAD, "first in, first paid");
        assertEq(makeAddr("holder19").balance, 100e8);
        assertEq(makeAddr("holder20").balance, 0);
        vm.warp(block.timestamp + 1 days);
        vm.prank(guardian);
        vault.settle();
        assertEq(IERC20(token).totalSupply(), DEAD);
        assertEq(makeAddr("holder24").balance, 100e8);
    }

    function test_settle_aHolderThatRefusesHbarGetsTheSharesBack() external {
        Rejecter r = new Rejecter();
        _allow(address(r));
        vm.deal(address(r), 1000e8);
        vm.prank(address(r));
        r.deposit{value: 1000e8}(vault);
        r.request(vault, IERC20(token), 1000e8 - DEAD);
        _deposit(alice, 1000e8);
        _requestAll(alice);
        vm.prank(guardian);
        vault.settle();
        assertEq(IERC20(token).balanceOf(address(r)), 1000e8 - DEAD, "shares returned");
        assertEq(alice.balance, 1_000_000e8, "the next request is still paid");
        assertEq(IERC20(token).totalSupply(), 1000e8);
    }

    function test_settle_worksAfterEmergencyStop() external {
        _deposit(alice, 1000e8);
        _requestAll(alice);
        vm.prank(guardian);
        vault.emergencyStop();
        vm.prank(guardian);
        vault.settle();
        assertEq(IERC20(token).totalSupply(), DEAD);
    }

    function test_settle_isRestricted() external {
        vm.expectRevert(
            abi.encodeWithSelector(
                IAccessControl.AccessControlUnauthorizedAccount.selector,
                stranger,
                vault.AGENT_ROLE()
            )
        );
        vm.prank(stranger);
        vault.settle();
        vm.prank(guardian);
        vault.settle();
        vm.prank(guardian);
        vault.settle();
        vm.prank(address(vault));
        vault.settle();
    }

    function test_settle_countsDaysAndSetsTheLossBasis() external {
        _deposit(alice, 1000e8);
        vm.deal(address(vault), 900e8);
        vm.expectEmit(address(vault));
        emit IMercVault.Settled(1, 900e8, 0.9e8, 0);
        vm.prank(guardian);
        vault.settle();
        vm.expectEmit(address(vault));
        emit IMercVault.Settled(2, 900e8, 0.9e8, 0);
        vm.prank(guardian);
        vault.settle();
    }

    // ---------------------------------------------------------------- scheduled settle

    function test_settle_isScheduledDailyAndRunsAsTheVault() external {
        _deposit(alice, 1000e8);
        address first = MockHSS(HSS).last();
        uint256 count = MockHSS(HSS).count();
        _requestAll(alice);
        _runSchedule(first); // the vault calls settle() at its second
        assertEq(IERC20(token).totalSupply(), DEAD, "the scheduled run paid the request");
        assertEq(MockHSS(HSS).count(), count + 1, "and scheduled the next day");
        MockHSS.Scheduled memory next = MockHSS(HSS).get(MockHSS(HSS).last());
        assertEq(next.second, block.timestamp + 1 days);
        assertEq(next.data, abi.encodeCall(IMercVault.settle, ()));
        assertEq(next.gasLimit, 2_000_000);
    }

    function test_settle_byHandDoesNotScheduleASecondRun() external {
        _deposit(alice, 1000e8);
        uint256 count = MockHSS(HSS).count();
        vm.prank(guardian);
        vault.settle();
        assertEq(MockHSS(HSS).count(), count, "one run is pending already");
    }

    function test_settle_survivesAFailedSchedule() external {
        MockHSS(HSS).setScheduleCode(-1);
        vm.expectEmit(address(vault));
        emit IMercVault.SystemCallFailed(HSS, -1);
        vm.prank(guardian);
        vault.settle();
    }

    /// Review finding (vault): the agent could call settle at will, which moved the loss basis to
    /// the current NAV and so cleared the daily loss limit. The agent may settle only when the
    /// scheduled run is due.
    function test_settle_agentCannotResetTheLossBasisBeforeTheRunIsDue() external {
        _deposit(alice, 10_000e8);
        uint64 due = uint64(MockHSS(HSS).get(MockHSS(HSS).last()).second);
        vm.deal(address(vault), 9700e8); // loss 300 > 2% of 10000
        assertEq(vault.watchdog() & vault.REASON_DAILY_LOSS(), vault.REASON_DAILY_LOSS());
        vm.expectRevert(abi.encodeWithSelector(IMercVault.SettleNotDue.selector, due));
        vm.prank(agent);
        vault.settle();
        assertEq(
            vault.watchdog() & vault.REASON_DAILY_LOSS(), vault.REASON_DAILY_LOSS(), "still tripped"
        );
    }

    function test_settle_agentMaySettleOnceTheRunIsDue() external {
        _deposit(alice, 10_000e8);
        vm.warp(MockHSS(HSS).get(MockHSS(HSS).last()).second);
        vm.prank(agent);
        vault.settle();
        assertEq(vault.watchdog() & vault.REASON_DAILY_LOSS(), 0);
    }

    function test_settle_guardianMaySettleAtAnyTime() external {
        _deposit(alice, 10_000e8);
        vm.prank(guardian);
        vault.settle();
    }

    // ---------------------------------------------------------------- fees and positions

    function test_settle_collectsPoolFeesAndKeepsTheBands() external {
        whbar.mint(address(vault), 10_000e8);
        hbarx.mint(address(vault), 6000e8); // 5000 go into the sell band
        vm.deal(address(vault), 20_000e8);
        vm.prank(agent);
        vault.setBands(address(hbarx), _hbarxBuy(), _hbarxSell(), PROOF);
        (uint256 buyId, uint256 sellId) = _positions(address(hbarx));
        whbar.mint(address(npm), 50e8);
        hbarx.mint(address(npm), 10e8);
        npm.accrueFees(buyId, 0, 50e8); // WHBAR is token1
        npm.accrueFees(sellId, 10e8, 0); // HBARX is token0
        uint256 navBefore = vault.nav();
        uint256 whbarBefore = whbar.balanceOf(address(vault));

        vm.expectEmit(address(vault));
        emit IMercVault.Settled(1, navBefore, 1e8, 50e8 + 13e8); // 10 HBARX * R 1.30
        vm.prank(guardian);
        vault.settle();

        assertEq(whbar.balanceOf(address(vault)), whbarBefore + 50e8);
        assertEq(
            hbarx.balanceOf(address(vault)), 1000e8 + 10e8, "only the fee, the band keeps its HBARX"
        );
        assertGt(_liquidity(buyId), 0, "the position stays open");
        assertEq(vault.nav(), navBefore, "collecting does not change NAV");
    }

    // ---------------------------------------------------------------- snapshot

    function test_snapshot_emitsTheBalances() external {
        vm.deal(address(vault), 1000e8);
        whbar.mint(address(vault), 500e8);
        hbarx.mint(address(vault), 100e8);
        sauce.mint(address(vault), 200e6);
        vm.prank(address(baseVault));
        xsauce.transfer(address(vault), 50e6);
        vm.expectEmit(address(vault));
        emit IMercVault.Snapshot(0, 1500e8, 100e8, 0, 200e6, 50e6, 0);
        vm.prank(agent);
        vault.snapshot();
        vm.prank(address(vault));
        vault.snapshot();
        vm.prank(guardian);
        vault.snapshot();
        vm.expectRevert(
            abi.encodeWithSelector(
                IAccessControl.AccessControlUnauthorizedAccount.selector,
                stranger,
                vault.AGENT_ROLE()
            )
        );
        vm.prank(stranger);
        vault.snapshot();
    }

    function test_snapshot_showsPendingWithdrawalsAndPositions() external {
        vm.deal(address(vault), 10_000e8);
        vm.deal(address(stader), 10_000e8);
        whbar.mint(address(vault), 10_000e8);
        hbarx.mint(address(vault), 1000e8);
        vm.startPrank(agent);
        vault.redeem(address(hbarx), 400e8);
        vault.setBands(address(hbarx), _hbarxBuy(), _noBand(), PROOF);
        vm.stopPrank();
        vm.recordLogs();
        vm.prank(agent);
        vault.snapshot();
        Vm.Log[] memory logs = vm.getRecordedLogs();
        assertEq(logs.length, 1);
        (uint256 hbar, uint256 hbarxHeld, uint256 pending,,, uint256 positions) =
            abi.decode(logs[0].data, (uint256, uint256, uint256, uint256, uint256, uint256));
        assertEq(
            hbar,
            10_000e8 - npm.feesPaid(),
            "native HBAR less the mint fee; the WHBAR went into the band"
        );
        assertEq(hbarxHeld, 600e8);
        assertEq(pending, 520e8, "400 HBARX at R 1.30");
        assertApproxEqAbs(positions, 10_000e8, 1e6, "the buy band");
    }

    // ---------------------------------------------------------------- NAV limits

    function test_watchdog_inventoryBit() external {
        _heartbeat();
        vm.deal(address(vault), 100e8);
        hbarx.mint(address(vault), 100e8); // 130 of 230 HBAR = 56% > 30%
        vm.prank(stranger);
        uint256 reasons = vault.watchdog();
        assertEq(reasons & vault.REASON_INVENTORY(), vault.REASON_INVENTORY());
        assertTrue(vault.buyPaused(address(hbarx)), "the buy side is pulled");
        // Back inside the limit: 30 HBARX = 39 of 139.
        hbarx.burn(address(vault), 70e8);
        vm.deal(address(vault), 300e8);
        vm.prank(guardian);
        vault.resume(address(hbarx), PROOF);
        assertEq(vault.watchdog() & vault.REASON_INVENTORY(), 0);
    }

    function test_watchdog_inventoryBitWhenNavCannotBeRead() external {
        _heartbeat();
        stader.setBroken(true);
        assertEq(vault.watchdog() & vault.REASON_INVENTORY(), vault.REASON_INVENTORY());
    }

    function test_watchdog_dailyLossBit() external {
        _heartbeat();
        _deposit(alice, 10_000e8); // the first deposit sets the loss basis: 10000
        assertEq(vault.watchdog() & vault.REASON_DAILY_LOSS(), 0);
        vm.deal(address(vault), 9801e8); // loss 199 <= 2% of 10000
        assertEq(vault.watchdog() & vault.REASON_DAILY_LOSS(), 0);
        vm.deal(address(vault), 9799e8); // loss 201 > 200
        assertEq(vault.watchdog() & vault.REASON_DAILY_LOSS(), vault.REASON_DAILY_LOSS());
    }

    function test_dailyLossBasisFollowsDepositsAndSettle() external {
        _deposit(alice, 10_000e8);
        _deposit(bob, 10_000e8); // basis 20000
        vm.deal(address(vault), 19_700e8); // loss 300 <= 2% of 20000 = 400
        _heartbeat();
        assertEq(vault.watchdog() & vault.REASON_DAILY_LOSS(), 0);
        vm.prank(guardian);
        vault.settle(); // the loss is booked: the basis is 19700
        vm.deal(address(vault), 19_400e8); // a further 300 > 2% of 19700 = 394? no: 300 < 394
        assertEq(vault.watchdog() & vault.REASON_DAILY_LOSS(), 0);
        vm.deal(address(vault), 19_200e8); // 500 > 394
        assertEq(vault.watchdog() & vault.REASON_DAILY_LOSS(), vault.REASON_DAILY_LOSS());
    }

    // ---------------------------------------------------------------- wind-down

    function test_windDown_isGuardianOnly() external {
        vm.expectRevert(
            abi.encodeWithSelector(
                IAccessControl.AccessControlUnauthorizedAccount.selector,
                agent,
                vault.GUARDIAN_ROLE()
            )
        );
        vm.prank(agent);
        vault.windDown();
    }

    function test_windDown_removesBandsRedeemsInventoryAndPaysAtSettle() external {
        // A vault with bands on both tokens and inventory in both.
        vm.deal(address(vault), 100_000e8);
        vm.deal(address(stader), 1_000_000e8);
        whbar.mint(address(vault), 20_000e8);
        hbarx.mint(address(vault), 10_000e8);
        sauce.mint(address(vault), 100_000e6);
        vm.prank(address(baseVault));
        xsauce.transfer(address(vault), 50_000e6);
        _deposit(alice, 50_000e8);
        vm.startPrank(agent);
        vault.setBands(address(hbarx), _hbarxBuy(), _hbarxSell(), PROOF);
        vault.setBands(address(xsauce), _xsauceBuy(), _xsauceSell(), PROOF);
        vm.stopPrank();
        (uint256 buyId,) = _positions(address(hbarx));
        uint256 navBefore = vault.nav();

        vm.expectEmit(address(vault));
        emit IMercVault.WindDownStarted(1);
        vm.prank(guardian);
        vault.windDown();

        assertTrue(_burned(buyId), "the band position is gone");
        (buyId,) = _positions(address(hbarx));
        assertEq(buyId, 0);
        assertTrue(vault.buyPaused(address(hbarx)));
        assertEq(hbarx.balanceOf(address(vault)), 0, "HBARX unstaked");
        assertEq(xsauce.balanceOf(address(vault)), 0, "xSAUCE left the Infinity Pool");
        IMercVault.Withdrawal memory w = vault.withdrawalOf(1);
        assertEq(w.token, address(hbarx));
        assertEq(w.amount, 10_000e8, "the sell band HBARX came back too");
        assertTrue(w.schedule != address(0), "completion is scheduled");
        assertApproxEqRel(vault.nav(), navBefore, 1e12, "NAV counts the claim at Stader");
        assertEq(vault.watchdog() & vault.REASON_INVENTORY(), 0, "a claim is not inventory");

        vm.expectRevert(IMercVault.VaultStopped.selector);
        vm.prank(bob);
        vault.deposit{value: 1e8}();
        vm.prank(agent);
        vm.expectRevert(IMercVault.VaultStopped.selector);
        vault.heartbeat();

        // The holder queues the exit. The unstake finishes, then settle pays.
        _requestAll(alice);
        _runSchedule(w.schedule);
        uint256 before = alice.balance;
        vm.prank(guardian);
        vault.settle();
        assertGt(alice.balance, before, "paid");
        assertEq(IERC20(token).totalSupply(), DEAD);
    }

    function test_windDown_startsWhenNavFallsBelowTheFloor() external {
        _deposit(alice, 5000e8);
        IMercVault.Limits memory l = vault.limits();
        l.windDownFloor = 10_000e8;
        vm.prank(guardian);
        vault.setLimits(l);
        vm.expectEmit(address(vault));
        emit IMercVault.WindDownStarted(2);
        vm.prank(guardian);
        vault.settle();
        vm.expectRevert(IMercVault.VaultStopped.selector);
        vm.prank(bob);
        vault.deposit{value: 1e8}();
    }

    function test_windDown_runsOnce() external {
        vm.startPrank(guardian);
        vault.windDown();
        vm.recordLogs();
        vault.windDown();
        vm.stopPrank();
        assertEq(vm.getRecordedLogs().length, 0, "no second event");
    }

    function test_windDown_theScheduledWatchdogStops() external {
        _heartbeat();
        vault.watchdog();
        uint256 count = MockHSS(HSS).count();
        vm.prank(guardian);
        vault.windDown();
        vault.watchdog();
        assertEq(MockHSS(HSS).count(), count, "no new watchdog schedule");
    }

    function test_windDown_aBrokenRateReadDoesNotBlockIt() external {
        hbarx.mint(address(vault), 1000e8);
        stader.setBroken(true); // NAV cannot be read; the wind-down needs no NAV
        vm.expectEmit(address(vault));
        emit IMercVault.WindDownStarted(1);
        vm.prank(guardian);
        vault.windDown();
        vm.expectRevert(IMercVault.VaultStopped.selector);
        vm.prank(alice);
        vault.deposit{value: 1e8}();
    }

    // ---------------------------------------------------------------- post-merge review of PR 31

    /// Review blocker 1: after every holder left, the retained fees back the dead shares. The next
    /// depositor does not get them.
    function test_settle_retainedFeesCannotBeCapturedByTheNextDepositor() external {
        _deposit(alice, 20_000e8);
        vm.deal(address(vault), address(vault).balance + 2000e8); // price 1.10
        _requestAll(alice);
        vm.prank(guardian);
        vault.settle();
        assertGt(address(vault).balance, 399e8, "the fee stays in the vault");
        uint256 shares = _deposit(bob, 1e8);
        assertGt(shares, 1000, "the new depositor gets shares at the fair price");
        uint256 claim = shares * vault.nav() / IERC20(token).totalSupply();
        assertLe(claim, 1e8, "and owns no part of the retained fees");
        assertApproxEqRel(claim, 1e8, 1e15);
    }

    /// Review major 1: a recipient with a higher entry price cannot lower the fee on shares that
    /// came by HTS transfer. Those shares pay the fee from 1.00.
    function test_settle_transferredSharesPayTheFeeDespiteTheRecipientEntryPrice() external {
        _deposit(alice, 20_000e8);
        vm.deal(address(vault), address(vault).balance + 10_000e8); // price 1.50
        assertEq(_deposit(bob, 2), 1, "bob buys one share at 1.50: entry 1.50");
        uint256 aliceShares = IERC20(token).balanceOf(alice);
        vm.prank(alice);
        IERC20(token).transfer(bob, aliceShares);
        _requestAll(bob);
        uint256 before = bob.balance;
        vm.prank(guardian);
        vault.settle();
        // gross 1.5 * 20000 = 30000; fee 20% of the 0.50 gain on alice's shares = 2000
        assertApproxEqAbs(bob.balance - before, 28_000e8, 2e6, "the fee was paid");
    }

    /// Review of PR 35, major: shares that a holder moved out by HTS transfer no longer count
    /// toward the entry price. A later deposit does not blend the old, higher price in.
    function test_settle_sharesTransferredAwayLeaveNoPhantomEntryPrice() external {
        address carol = makeAddr("carol");
        _allow(carol);
        _deposit(alice, 10_000e8);
        vm.deal(address(vault), address(vault).balance + 10_000e8); // price 2.00
        _deposit(bob, 20_000e8); // 10000 shares, entry 2.00
        vm.deal(address(vault), 20_000e8); // price 1.00
        uint256 moved = IERC20(token).balanceOf(bob);
        vm.prank(bob);
        IERC20(token).transfer(carol, moved);
        _requestAll(carol);
        vm.prank(guardian);
        vault.settle(); // carol leaves at 1.00 and pays no fee
        assertEq(IERC20(token).balanceOf(bob), 0, "bob holds nothing");

        uint256 shares = _deposit(bob, 10_000e8); // price 1.00: entry 1.00
        vm.deal(address(vault), IERC20(token).totalSupply() * 2); // price 2.00
        _requestAll(bob);
        (uint256 gross, uint256 fee) = Nav.payout(shares, 2e8, 1e8, 2000);
        assertEq(fee, 2000e8, "20% of the whole 1.00 gain");
        vm.warp(block.timestamp + 1 days);
        vm.expectEmit(address(vault));
        emit IMercVault.WithdrawPaid(bob, 2, gross - fee, fee);
        vm.prank(guardian);
        vault.settle();
    }

    /// Review major 2: a holder that refuses HBAR and cannot take the shares back keeps the
    /// request. The shares stay locked and come back at a later settle.
    function test_settle_sharesOfAHolderWhoLostKycAreNotTrapped() external {
        _deposit(alice, 1000e8);
        Rejecter r = new Rejecter();
        _allow(address(r));
        vm.deal(address(r), 1000e8);
        vm.prank(address(r));
        r.deposit{value: 1000e8}(vault);
        uint256 shares = IERC20(token).balanceOf(address(r));
        r.request(vault, IERC20(token), shares);
        MockHTS(HTS).setKyc(token, address(r), false); // the guardian revokes KYC

        vm.prank(guardian);
        vault.settle();
        assertEq(IERC20(token).balanceOf(address(r)), 0, "the transfer back failed");
        assertEq(IERC20(token).balanceOf(address(vault)), shares + DEAD, "the shares stay locked");
        assertEq(IERC20(token).totalSupply(), 2000e8, "nothing was burned");

        MockHTS(HTS).setKyc(token, address(r), true);
        vm.warp(block.timestamp + 1 days);
        vm.prank(guardian);
        vault.settle();
        assertEq(IERC20(token).balanceOf(address(r)), shares, "the request was kept and retried");
    }

    /// Review minor 1: the snapshot of a settle that starts the wind-down shows the vault after it.
    function test_settle_snapshotShowsTheVaultAfterAFloorWindDown() external {
        vm.deal(address(stader), 1_000_000e8);
        hbarx.mint(address(vault), 1000e8);
        _deposit(alice, 5000e8);
        IMercVault.Limits memory l = vault.limits();
        l.windDownFloor = 100_000e8;
        vm.prank(guardian);
        vault.setLimits(l);
        vm.recordLogs();
        vm.prank(guardian);
        vault.settle();
        Vm.Log[] memory logs = vm.getRecordedLogs();
        bool found;
        for (uint256 i = 0; i < logs.length; ++i) {
            if (logs[i].topics[0] != IMercVault.Snapshot.selector) continue;
            (, uint256 hbarxHeld, uint256 pending,,,) =
                abi.decode(logs[i].data, (uint256, uint256, uint256, uint256, uint256, uint256));
            assertEq(hbarxHeld, 0, "HBARX is unstaked");
            assertGt(pending, 0, "and counted as pending");
            found = true;
        }
        assertTrue(found, "snapshot emitted");
    }

    /// Review minor 2: the wind-down reports the SAUCE that xSAUCE redeemed, and a failed schedule.
    function test_windDown_reportsRedeemedSauceAndAFailedSchedule() external {
        vm.deal(address(stader), 1_000_000e8);
        hbarx.mint(address(vault), 1000e8);
        vm.prank(address(baseVault));
        xsauce.transfer(address(vault), 50_000e6);
        MockHSS(HSS).setScheduleCode(-1);
        uint256 sauceBefore = sauce.balanceOf(address(vault));
        vm.recordLogs();
        vm.prank(guardian);
        vault.windDown();
        uint256 gained = sauce.balanceOf(address(vault)) - sauceBefore;
        assertGt(gained, 0, "SAUCE arrived");
        Vm.Log[] memory logs = vm.getRecordedLogs();
        bool redeemed;
        bool failed;
        for (uint256 i = 0; i < logs.length; ++i) {
            bytes32 sig = logs[i].topics[0];
            if (
                sig == IMercVault.Redeemed.selector
                    && logs[i].topics[1] == bytes32(uint256(uint160(address(xsauce))))
            ) {
                (, uint256 out) = abi.decode(logs[i].data, (uint256, uint256));
                assertEq(out, gained, "underlyingOut is the SAUCE that came back");
                redeemed = true;
            }
            if (sig == IMercVault.SystemCallFailed.selector) failed = true;
        }
        assertTrue(redeemed, "xSAUCE redemption reported");
        assertTrue(failed, "the failed schedule is reported");
    }

    // ---------------------------------------------------------------- helpers

    function _allow(
        address user
    ) internal {
        MockHTS(HTS).setKyc(token, user, true);
    }

    function _deposit(
        address user,
        uint256 amount
    ) internal returns (uint256 shares) {
        vm.prank(user);
        return vault.deposit{value: amount}();
    }

    function _requestAll(
        address holder
    ) internal {
        uint256 shares = IERC20(token).balanceOf(holder);
        vm.startPrank(holder);
        IERC20(token).approve(address(vault), shares);
        vault.requestWithdraw(shares);
        vm.stopPrank();
    }
}
