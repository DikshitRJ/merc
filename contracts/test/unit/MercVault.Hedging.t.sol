// SPDX-License-Identifier: GPL-3.0-only
pragma solidity 0.8.30;

import {IAccessControl} from "@openzeppelin/contracts/access/IAccessControl.sol";
import {MercVault} from "src/MercVault.sol";
import {IMercVault} from "src/interfaces/IMercVault.sol";
import {MockHSS} from "test/mocks/MockHSS.sol";
import {VaultTestBase} from "test/utils/VaultTestBase.sol";

/// @title MercVaultHedgingTest
/// @notice mintAtValue, redeem and completeWithdrawal (spec vault-rfq-hedge: hedge by redemption).
contract MercVaultHedgingTest is VaultTestBase {
    uint256 internal constant HBAR_FUND = 5_000_000e8;

    function setUp() public override {
        super.setUp();
        vm.deal(address(vault), HBAR_FUND);
        vm.deal(address(stader), HBAR_FUND); // pays withdrawals
    }

    // ---------------------------------------------------------------- mintAtValue

    function test_mintAtValue_stakesHbarAtStader() external {
        uint256 hbarBefore = address(vault).balance;
        uint256 tokensBefore = hbarx.balanceOf(address(vault));
        vm.expectEmit(address(vault));
        emit IMercVault.Minted(address(hbarx), 1300e8, 1000e8);
        vm.prank(agent);
        uint256 out = vault.mintAtValue(address(hbarx), 1300e8);
        assertEq(out, 1000e8, "1300 HBAR / R 1.30");
        assertEq(hbarx.balanceOf(address(vault)) - tokensBefore, 1000e8);
        assertEq(hbarBefore - address(vault).balance, 1300e8);
    }

    function test_mintAtValue_entersInfinityPoolForXsauce() external {
        uint256 before = xsauce.balanceOf(address(vault));
        vm.prank(agent);
        uint256 out = vault.mintAtValue(address(xsauce), 1120e6);
        assertEq(out, 1000e6, "1120 SAUCE / rho 1.12");
        assertEq(xsauce.balanceOf(address(vault)) - before, 1000e6);
        assertEq(sauce.allowance(address(vault), address(infinity)), 0, "no allowance left");
    }

    function test_mintAtValue_isAgentOnly() external {
        vm.expectRevert(
            abi.encodeWithSelector(
                IAccessControl.AccessControlUnauthorizedAccount.selector,
                stranger,
                vault.AGENT_ROLE()
            )
        );
        vm.prank(stranger);
        vault.mintAtValue(address(hbarx), 1e8);
    }

    function test_mintAtValue_revertsForZeroUnknownAndAboveLimit() external {
        vm.startPrank(agent);
        vm.expectRevert(IMercVault.ZeroAmount.selector);
        vault.mintAtValue(address(hbarx), 0);
        vm.expectRevert(abi.encodeWithSelector(IMercVault.TokenNotEnabled.selector, whbar));
        vault.mintAtValue(address(whbar), 1);
        vm.expectRevert(
            abi.encodeWithSelector(IMercVault.SizeAboveLimit.selector, 50_001e8, 50_000e8)
        );
        vault.mintAtValue(address(hbarx), 50_001e8);
        vm.stopPrank();
    }

    function test_mintAtValue_revertsAfterEmergencyStop() external {
        vm.prank(guardian);
        vault.emergencyStop();
        vm.expectRevert(IMercVault.VaultStopped.selector);
        vm.prank(agent);
        vault.mintAtValue(address(hbarx), 1e8);
    }

    // ---------------------------------------------------------------- redeem

    function test_redeem_xsaucePaysAtOnce() external {
        uint256 before = sauce.balanceOf(address(vault));
        vm.expectEmit(address(vault));
        emit IMercVault.Redeemed(address(xsauce), 1000e6, 0, 1120e6);
        vm.prank(agent);
        uint256 id = vault.redeem(address(xsauce), 1000e6);
        assertEq(id, 0, "no pending withdrawal");
        assertEq(sauce.balanceOf(address(vault)) - before, 1120e6, "1000 * rho 1.12");
    }

    function test_redeem_hbarxUnstakesAndSchedulesCompletion() external {
        vm.prank(agent);
        uint256 id = vault.redeem(address(hbarx), 1000e8);
        assertEq(id, 1);
        IMercVault.Withdrawal memory w = vault.withdrawalOf(id);
        assertEq(w.token, address(hbarx));
        assertEq(w.amount, 1000e8);
        assertEq(w.readyAt, block.timestamp + 1 days);
        assertFalse(w.done);
        assertEq(stader.requestCount(address(vault)), 1);
        assertEq(hbarx.balanceOf(address(stader)), 1000e8, "HBARX left the vault");

        MockHSS.Scheduled memory c = MockHSS(HSS).get(w.schedule);
        assertEq(c.to, address(vault));
        assertEq(c.payer, address(vault));
        assertEq(c.second, w.readyAt + 1 hours, "readyAt plus buffer");
        assertEq(c.data, abi.encodeCall(IMercVault.completeWithdrawal, (id)));
    }

    function test_redeem_emitsRedeemedWithId() external {
        vm.expectEmit(true, true, false, true, address(vault));
        emit IMercVault.Redeemed(address(hbarx), 1000e8, 1, 0);
        vm.prank(agent);
        vault.redeem(address(hbarx), 1000e8);
    }

    function test_redeem_idsCount() external {
        vm.startPrank(agent);
        assertEq(vault.redeem(address(hbarx), 1e8), 1);
        assertEq(vault.redeem(address(hbarx), 2e8), 2);
        vm.stopPrank();
        assertEq(vault.withdrawalOf(2).amount, 2e8);
    }

    function test_redeem_isAgentOnly() external {
        vm.expectRevert(
            abi.encodeWithSelector(
                IAccessControl.AccessControlUnauthorizedAccount.selector,
                stranger,
                vault.AGENT_ROLE()
            )
        );
        vm.prank(stranger);
        vault.redeem(address(hbarx), 1e8);
    }

    function test_redeem_revertsForZeroAndAboveLimit() external {
        vm.startPrank(agent);
        vm.expectRevert(IMercVault.ZeroAmount.selector);
        vault.redeem(address(hbarx), 0);
        vm.expectRevert(
            abi.encodeWithSelector(IMercVault.SizeAboveLimit.selector, 52_000e8, 50_000e8)
        );
        vault.redeem(address(hbarx), 40_000e8);
        vm.stopPrank();
    }

    function test_redeem_revertsAndKeepsNoStateWhenScheduleFails() external {
        MockHSS(HSS).setScheduleCode(307); // SCHEDULE_EXPIRY_IS_BUSY
        vm.expectRevert(
            abi.encodeWithSelector(IMercVault.SystemCallReverted.selector, HSS, int64(307))
        );
        vm.prank(agent);
        vault.redeem(address(hbarx), 1000e8);
        assertEq(hbarx.balanceOf(address(stader)), 0, "unstake undone");
        assertEq(vault.withdrawalOf(1).amount, 0);
    }

    // ---------------------------------------------------------------- completeWithdrawal

    /// Scenario: Early completion.
    function test_completeWithdrawal_revertsBeforeReadyAt() external {
        vm.prank(agent);
        uint256 id = vault.redeem(address(hbarx), 1000e8);
        uint64 readyAt = vault.withdrawalOf(id).readyAt;
        vm.warp(readyAt - 1);
        vm.expectRevert(abi.encodeWithSelector(IMercVault.WithdrawalNotReady.selector, id, readyAt));
        vm.prank(stranger);
        vault.completeWithdrawal(id);
    }

    function test_completeWithdrawal_scheduledRunCollectsHbar() external {
        vm.prank(agent);
        uint256 id = vault.redeem(address(hbarx), 1000e8);
        address schedule = vault.withdrawalOf(id).schedule;
        uint256 before = address(vault).balance;
        vm.expectEmit(address(vault));
        emit IMercVault.WithdrawalCompleted(id, 1300e8);
        _runSchedule(schedule);
        assertEq(address(vault).balance - before, 1300e8, "1000 HBARX * R 1.30");
        assertTrue(vault.withdrawalOf(id).done);
    }

    function test_completeWithdrawal_paysTheLowerRate() external {
        vm.prank(agent);
        uint256 id = vault.redeem(address(hbarx), 1000e8);
        stader.setRate(120_000_000); // R fell while unbonding
        uint256 before = address(vault).balance;
        vm.warp(vault.withdrawalOf(id).readyAt);
        vault.completeWithdrawal(id);
        assertEq(address(vault).balance - before, 1200e8);
    }

    function test_completeWithdrawal_anyoneCanCallAtReadyAtAndDeletesTheSchedule() external {
        vm.prank(agent);
        uint256 id = vault.redeem(address(hbarx), 1000e8);
        IMercVault.Withdrawal memory w = vault.withdrawalOf(id);
        vm.warp(w.readyAt);
        vm.prank(stranger);
        vault.completeWithdrawal(id);
        assertTrue(MockHSS(HSS).get(w.schedule).deleted, "late scheduled call is not paid for");
    }

    function test_completeWithdrawal_secondCallReverts() external {
        vm.prank(agent);
        uint256 id = vault.redeem(address(hbarx), 1000e8);
        uint64 readyAt = vault.withdrawalOf(id).readyAt;
        vm.warp(readyAt);
        vault.completeWithdrawal(id);
        vm.expectRevert(abi.encodeWithSelector(IMercVault.WithdrawalNotReady.selector, id, readyAt));
        vault.completeWithdrawal(id);
    }

    function test_completeWithdrawal_unknownIdReverts() external {
        vm.expectRevert(abi.encodeWithSelector(IMercVault.WithdrawalNotReady.selector, 9, 0));
        vault.completeWithdrawal(9);
    }

    function test_completeWithdrawal_secondWithdrawalUsesItsOwnStaderIndex() external {
        vm.startPrank(agent);
        vault.redeem(address(hbarx), 1000e8);
        vault.redeem(address(hbarx), 500e8);
        vm.stopPrank();
        vm.warp(block.timestamp + 1 days);
        uint256 before = address(vault).balance;
        vault.completeWithdrawal(2);
        assertEq(address(vault).balance - before, 650e8);
        vault.completeWithdrawal(1);
        assertEq(address(vault).balance - before, 1950e8);
    }
}
