// SPDX-License-Identifier: GPL-3.0-only
pragma solidity 0.8.30;

import {IERC20} from "@openzeppelin/contracts/token/ERC20/IERC20.sol";
import {Test} from "forge-std/Test.sol";
import {IMercVault} from "src/interfaces/IMercVault.sol";
import {TestnetStader} from "src/testnet/TestnetStader.sol";
import {MockHTS} from "test/mocks/MockHTS.sol";

/// @title TestnetStaderTest
/// @notice Unit tests of the testnet Stader stand-in on the mock HTS (etched at 0x167).
/// The mock HTS needs a KYC grant before a token can reach a non-treasury account. The real
/// stand-in token has no KYC key, so the grants below are a mock detail only.
contract TestnetStaderTest is Test {
    address internal constant HTS = address(0x167);
    uint256 internal constant RATE = 130_000_000; // R = 1.30
    uint256 internal constant DELAY = 1 hours;
    uint256 internal constant CREATE_FEE = 20e8;

    address internal owner = makeAddr("owner");
    address internal alice = makeAddr("alice");
    address internal bob = makeAddr("bob");

    TestnetStader internal stader;
    IERC20 internal hbarx;

    function setUp() public {
        vm.warp(1_765_000_000);
        vm.etch(HTS, address(new MockHTS()).code);
        vm.deal(owner, 10_000_000e8);
        vm.deal(alice, 10_000_000e8);
        vm.startPrank(owner);
        stader = new TestnetStader(RATE, DELAY);
        stader.createToken{value: CREATE_FEE}();
        stader.fund{value: 1_000_000e8}();
        vm.stopPrank();
        hbarx = IERC20(stader.token());
        MockHTS(HTS).setKyc(address(hbarx), alice, true);
        MockHTS(HTS).setKyc(address(hbarx), bob, true);
    }

    // ---------------------------------------------------------------- setup

    function test_constructor_setsOwnerRateAndDelay() external view {
        assertEq(stader.owner(), owner);
        assertEq(stader.getExchangeRate(), RATE);
        assertEq(stader.delay(), DELAY);
    }

    function test_constructor_revertsForZeroRateAndLongDelay() external {
        vm.expectRevert(TestnetStader.ZeroRate.selector);
        new TestnetStader(0, DELAY);
        uint256 max = 1 days;
        vm.expectRevert(abi.encodeWithSelector(TestnetStader.DelayTooLong.selector, max + 1));
        new TestnetStader(RATE, max + 1);
    }

    function test_createToken_makesAnHtsTokenWithTheContractAsTreasuryAndSupplyKey() external view {
        MockHTS hts = MockHTS(HTS);
        assertTrue(address(hbarx) != address(0));
        assertEq(hts.lastToken(), address(hbarx));
        assertEq(hts.treasuryOf(address(hbarx)), address(stader));
        assertEq(hts.lastSupplyKeyContract(), address(stader));
        assertEq(hts.lastDecimals(), 8);
        assertEq(hts.lastValue(), CREATE_FEE, "the whole call value goes to the creation fee");
    }

    function test_createToken_isOwnerOnlyAndRunsOnce() external {
        TestnetStader fresh;
        vm.startPrank(owner);
        fresh = new TestnetStader(RATE, DELAY);
        vm.stopPrank();
        vm.expectRevert(TestnetStader.NotOwner.selector);
        vm.prank(alice);
        fresh.createToken{value: CREATE_FEE}();
        vm.startPrank(owner);
        fresh.createToken{value: CREATE_FEE}();
        vm.expectRevert(TestnetStader.TokenExists.selector);
        fresh.createToken{value: CREATE_FEE}();
        vm.stopPrank();
    }

    function test_createToken_revertsWithTheHtsCodeWhenHtsRefuses() external {
        vm.startPrank(owner);
        TestnetStader fresh = new TestnetStader(RATE, DELAY);
        // No value: the mock answers INSUFFICIENT_TX_FEE (9).
        vm.expectRevert(
            abi.encodeWithSelector(IMercVault.SystemCallReverted.selector, HTS, int64(9))
        );
        fresh.createToken();
        vm.stopPrank();
    }

    function test_stake_beforeTheTokenExistsReverts() external {
        vm.startPrank(owner);
        TestnetStader fresh = new TestnetStader(RATE, DELAY);
        vm.stopPrank();
        vm.expectRevert(TestnetStader.TokenMissing.selector);
        vm.prank(alice);
        fresh.stake{value: 1e8}();
    }

    // ---------------------------------------------------------------- stake

    function test_stake_mintsAtRateAndSendsToTheCaller() external {
        vm.expectEmit(address(stader));
        emit TestnetStader.Staked(alice, 1300e8, 1000e8);
        vm.prank(alice);
        stader.stake{value: 1300e8}();
        assertEq(hbarx.balanceOf(alice), 1000e8, "1300 HBAR / R 1.30");
        assertEq(hbarx.totalSupply(), 1000e8);
        assertEq(hbarx.balanceOf(address(stader)), 0, "the treasury keeps nothing");
    }

    function test_stake_roundsDown() external {
        vm.prank(alice);
        stader.stake{value: 13}(); // 13 * 1e8 / 1.3e8 = 10.0, exact
        assertEq(hbarx.balanceOf(alice), 10);
        vm.prank(alice);
        stader.stake{value: 14}(); // 14 * 1e8 / 1.3e8 = 10.77, down to 10
        assertEq(hbarx.balanceOf(alice), 20);
    }

    function test_stake_revertsWhenNothingWouldBeMinted() external {
        vm.expectRevert(TestnetStader.ZeroAmount.selector);
        vm.prank(alice);
        stader.stake{value: 0}();
        vm.expectRevert(TestnetStader.ZeroAmount.selector);
        vm.prank(alice);
        stader.stake{value: 1}();
    }

    function test_stake_followsTheRateTheOwnerSets() external {
        vm.prank(owner);
        stader.setRate(200_000_000);
        vm.prank(alice);
        stader.stake{value: 1000e8}();
        assertEq(hbarx.balanceOf(alice), 500e8);
    }

    function test_stake_revertsWhenHtsMintFails() external {
        MockHTS(HTS).setMintCode(167); // any non-SUCCESS code
        vm.expectRevert(
            abi.encodeWithSelector(IMercVault.SystemCallReverted.selector, HTS, int64(167))
        );
        vm.prank(alice);
        stader.stake{value: 1300e8}();
    }

    // ---------------------------------------------------------------- unStake and withdraw

    function _stakeAndUnstake(
        address who,
        uint256 amount
    ) internal {
        vm.prank(who);
        stader.stake{value: amount * RATE / 1e8}();
        vm.startPrank(who);
        hbarx.approve(address(stader), amount);
        stader.unStake(amount);
        vm.stopPrank();
    }

    function test_unStake_takesTheTokensBurnsThemAndRecordsARequest() external {
        vm.prank(alice);
        stader.stake{value: 1300e8}();
        vm.startPrank(alice);
        hbarx.approve(address(stader), 400e8);
        vm.expectEmit(address(stader));
        emit TestnetStader.Unstaked(alice, 0, 400e8, block.timestamp + DELAY);
        stader.unStake(400e8);
        vm.stopPrank();
        assertEq(hbarx.balanceOf(alice), 600e8);
        assertEq(hbarx.balanceOf(address(stader)), 0, "burned, not kept");
        assertEq(hbarx.totalSupply(), 600e8, "supply fell by the burn");
        assertEq(stader.requestCount(alice), 1);
        assertEq(
            IERC20(address(hbarx)).allowance(alice, address(stader)), 0, "exact allowance used"
        );
    }

    function test_unStake_revertsWithoutAllowance() external {
        vm.prank(alice);
        stader.stake{value: 1300e8}();
        vm.expectRevert();
        vm.prank(alice);
        stader.unStake(1e8);
    }

    function test_unStake_revertsForZero() external {
        vm.expectRevert(TestnetStader.ZeroAmount.selector);
        vm.prank(alice);
        stader.unStake(0);
    }

    function test_withdraw_paysAtTheRateAfterTheDelay() external {
        _stakeAndUnstake(alice, 1000e8);
        vm.warp(block.timestamp + DELAY);
        uint256 before = alice.balance;
        vm.expectEmit(address(stader));
        emit TestnetStader.Withdrawn(alice, 0, 1300e8);
        vm.prank(alice);
        stader.withdraw(0);
        assertEq(alice.balance - before, 1300e8, "1000 HBARX * R 1.30");
    }

    function test_withdraw_revertsBeforeTheDelay() external {
        _stakeAndUnstake(alice, 1000e8);
        uint256 readyAt = block.timestamp + DELAY;
        vm.warp(readyAt - 1);
        vm.expectRevert(abi.encodeWithSelector(TestnetStader.NotReady.selector, readyAt));
        vm.prank(alice);
        stader.withdraw(0);
    }

    function test_withdraw_paysTheLowerOfTheTwoRates() external {
        _stakeAndUnstake(alice, 1000e8);
        vm.prank(owner);
        stader.setRate(120_000_000); // R fell while unbonding
        vm.warp(block.timestamp + DELAY);
        uint256 before = alice.balance;
        vm.prank(alice);
        stader.withdraw(0);
        assertEq(alice.balance - before, 1200e8);
    }

    function test_withdraw_doesNotPayAHigherRateLater() external {
        _stakeAndUnstake(alice, 1000e8);
        vm.prank(owner);
        stader.setRate(150_000_000); // R rose: the unstake-time rate still caps the payout
        vm.warp(block.timestamp + DELAY);
        uint256 before = alice.balance;
        vm.prank(alice);
        stader.withdraw(0);
        assertEq(alice.balance - before, 1300e8);
    }

    function test_withdraw_secondCallAndUnknownIndexRevert() external {
        _stakeAndUnstake(alice, 1000e8);
        vm.warp(block.timestamp + DELAY);
        vm.startPrank(alice);
        stader.withdraw(0);
        vm.expectRevert(TestnetStader.AlreadyPaid.selector);
        stader.withdraw(0);
        vm.expectRevert(abi.encodeWithSelector(TestnetStader.UnknownRequest.selector, 7));
        stader.withdraw(7);
        vm.stopPrank();
    }

    function test_withdraw_requestsAreCountedPerCaller() external {
        // The vault relies on this: its withdrawal id minus one is its index here.
        vm.deal(bob, 10_000e8);
        _stakeAndUnstake(alice, 10e8);
        _stakeAndUnstake(bob, 20e8);
        _stakeAndUnstake(alice, 30e8);
        assertEq(stader.requestCount(alice), 2);
        assertEq(stader.requestCount(bob), 1);
        vm.warp(block.timestamp + DELAY);
        uint256 before = alice.balance;
        vm.prank(alice);
        stader.withdraw(1); // her second request, 30 HBARX
        assertEq(alice.balance - before, 39e8);
        vm.expectRevert(abi.encodeWithSelector(TestnetStader.UnknownRequest.selector, 1));
        vm.prank(bob);
        stader.withdraw(1);
    }

    function test_withdraw_revertsWhenTheContractCannotPay() external {
        TestnetStader poor;
        vm.startPrank(owner);
        poor = new TestnetStader(RATE, DELAY);
        poor.createToken{value: CREATE_FEE}();
        vm.stopPrank();
        MockHTS(HTS).setKyc(poor.token(), alice, true);
        vm.startPrank(alice);
        poor.stake{value: 1300e8}();
        IERC20(poor.token()).approve(address(poor), 1000e8);
        poor.unStake(1000e8);
        vm.deal(address(poor), 0); // the stake HBAR left, so nothing can be paid
        vm.warp(block.timestamp + DELAY);
        vm.expectRevert(TestnetStader.PayFailed.selector);
        poor.withdraw(0);
        vm.stopPrank();
    }

    // ---------------------------------------------------------------- owner

    function test_ownerFunctionsRejectOthers() external {
        vm.startPrank(alice);
        vm.expectRevert(TestnetStader.NotOwner.selector);
        stader.setRate(1);
        vm.expectRevert(TestnetStader.NotOwner.selector);
        stader.setDelay(1);
        vm.expectRevert(TestnetStader.NotOwner.selector);
        stader.fund{value: 1e8}();
        vm.stopPrank();
    }

    function test_setRate_changesRThatTheVaultReadsAndRejectsZero() external {
        vm.startPrank(owner);
        vm.expectEmit(address(stader));
        emit TestnetStader.RateSet(140_000_000);
        stader.setRate(140_000_000);
        assertEq(stader.getExchangeRate(), 140_000_000);
        vm.expectRevert(TestnetStader.ZeroRate.selector);
        stader.setRate(0);
        vm.stopPrank();
    }

    function test_setDelay_changesNewRequestsOnlyAndIsCapped() external {
        _stakeAndUnstake(alice, 10e8);
        vm.startPrank(owner);
        stader.setDelay(0);
        vm.expectRevert(abi.encodeWithSelector(TestnetStader.DelayTooLong.selector, 1 days + 1));
        stader.setDelay(1 days + 1);
        vm.stopPrank();
        _stakeAndUnstake(alice, 10e8); // ready at once
        vm.prank(alice);
        stader.withdraw(1);
        vm.expectRevert(
            abi.encodeWithSelector(TestnetStader.NotReady.selector, block.timestamp + DELAY)
        );
        vm.prank(alice);
        stader.withdraw(0);
    }

    function test_fund_addsHbarForWithdrawals() external {
        uint256 before = address(stader).balance;
        vm.expectEmit(address(stader));
        emit TestnetStader.Funded(5e8);
        vm.prank(owner);
        stader.fund{value: 5e8}();
        assertEq(address(stader).balance - before, 5e8);
    }
}
