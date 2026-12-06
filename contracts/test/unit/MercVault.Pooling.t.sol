// SPDX-License-Identifier: GPL-3.0-only
pragma solidity 0.8.30;

import {IAccessControl} from "@openzeppelin/contracts/access/IAccessControl.sol";
import {IERC20} from "@openzeppelin/contracts/token/ERC20/IERC20.sol";
import {MercVault} from "src/MercVault.sol";
import {IMercVault} from "src/interfaces/IMercVault.sol";
import {FixedPoint} from "src/libraries/FixedPoint.sol";
import {Pooling} from "src/libraries/Pooling.sol";
import {RangeMath} from "src/libraries/RangeMath.sol";
import {MockHSS} from "test/mocks/MockHSS.sol";
import {MockHTS} from "test/mocks/MockHTS.sol";
import {VaultTestBase} from "test/utils/VaultTestBase.sol";

/// @title MercVaultPoolingTest
/// @notice mHBAR share token, deposit, withdraw queue, NAV and share price (spec vault-pooling:
/// share minting, withdrawal request). Runs on a fresh vault with no balances, so the first
/// deposit starts from NAV 0.
contract MercVaultPoolingTest is VaultTestBase {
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
        baseVault = vault; // holds the xSAUCE that the base fixture minted
        vault = _newVault(); // no balances: NAV is zero
        vm.deal(guardian, 100e8);
        vm.deal(agent, 100e8);
        vm.prank(guardian);
        token = vault.createShareToken{value: 10e8}(KYC_KEY);
        _setCap(1_000_000e8);
        _allow(alice);
        _allow(bob);
        vm.deal(alice, 1_000_000e8);
        vm.deal(bob, 1_000_000e8);
    }

    // ---------------------------------------------------------------- share token

    function test_createShareToken_usesVaultAsTreasuryAndSupplyKey() external view {
        MockHTS hts = MockHTS(HTS);
        assertEq(vault.shareToken(), token);
        assertEq(hts.lastToken(), token);
        assertEq(hts.lastValue(), 10e8, "the whole value goes to HTS");
        assertEq(hts.lastKycKey(), KYC_KEY, "the guardian key is the KYC key");
        assertEq(hts.lastSupplyKeyContract(), address(vault));
        assertEq(hts.lastDecimals(), 8);
        assertEq(hts.treasuryOf(token), address(vault));
    }

    function test_createShareToken_isGuardianOnly() external {
        vm.expectRevert(
            abi.encodeWithSelector(
                IAccessControl.AccessControlUnauthorizedAccount.selector,
                agent,
                vault.GUARDIAN_ROLE()
            )
        );
        vm.prank(agent);
        vault.createShareToken{value: 1e8}(KYC_KEY);
    }

    function test_createShareToken_worksOnce() external {
        vm.expectRevert(abi.encodeWithSelector(IMercVault.ShareTokenExists.selector, token));
        vm.prank(guardian);
        vault.createShareToken{value: 1e8}(KYC_KEY);
    }

    function test_createShareToken_revertsWithoutFee() external {
        MercVault fresh = _newVault();
        vm.expectRevert(abi.encodeWithSelector(IMercVault.SystemCallReverted.selector, HTS, 9));
        vm.prank(guardian);
        fresh.createShareToken(KYC_KEY);
        assertEq(fresh.shareToken(), address(0));
    }

    function test_setSauceOracle_isGuardianOnlyAndNeedsAReadablePool() external {
        vm.expectRevert(
            abi.encodeWithSelector(
                IAccessControl.AccessControlUnauthorizedAccount.selector,
                agent,
                vault.GUARDIAN_ROLE()
            )
        );
        vm.prank(agent);
        vault.setSauceOracle(address(sauce), address(saucePool));
        saucePool.setOracleFails(true);
        vm.expectRevert(IMercVault.NavUnavailable.selector);
        vm.prank(guardian);
        vault.setSauceOracle(address(sauce), address(saucePool));
        saucePool.setOracleFails(false);
        vm.expectRevert(IMercVault.NavUnavailable.selector);
        vm.prank(guardian);
        vault.setSauceOracle(address(sauce), address(hbarxPool)); // SAUCE is not in that pool
    }

    // ---------------------------------------------------------------- deposit

    /// Scenario: First deposit. The first depositor sends 20000 HBAR and 20000 mHBAR are minted:
    /// 1:1, and the vault keeps `DEAD` of them for good.
    function test_deposit_firstDepositMintsOneToOne() external {
        vm.expectEmit(address(vault));
        emit IMercVault.Deposited(alice, 20_000e8, 20_000e8 - DEAD, 1e8);
        uint256 shares = _deposit(alice, 20_000e8);
        assertEq(shares, 20_000e8 - DEAD);
        assertEq(IERC20(token).balanceOf(alice), 20_000e8 - DEAD);
        assertEq(IERC20(token).balanceOf(address(vault)), DEAD, "the vault keeps the dead shares");
        assertEq(IERC20(token).totalSupply(), 20_000e8);
        assertEq(address(vault).balance, 20_000e8);
        assertEq(vault.nav(), 20_000e8);
        assertEq(vault.sharePrice(), 1e8);
    }

    /// Review blocker 1: a tiny first deposit plus a donation cannot make a later deposit round to
    /// nothing. A first deposit below the minimum reverts.
    function test_deposit_firstDepositBelowTheMinimumReverts() external {
        vm.expectRevert(
            abi.encodeWithSelector(IMercVault.DepositTooSmall.selector, Pooling.MIN_FIRST_DEPOSIT)
        );
        vm.prank(alice);
        vault.deposit{value: 1}();
        vm.expectRevert(
            abi.encodeWithSelector(IMercVault.DepositTooSmall.selector, Pooling.MIN_FIRST_DEPOSIT)
        );
        vm.prank(alice);
        vault.deposit{value: Pooling.MIN_FIRST_DEPOSIT - 1}();
        _deposit(alice, Pooling.MIN_FIRST_DEPOSIT); // the minimum itself works
    }

    /// Review blocker 1: the attacker deposits the minimum and donates 10000 HBAR. A victim who
    /// deposits 19999 HBAR still owns about 19999 HBAR of the pool.
    function test_deposit_donationCannotInflateThePriceAgainstALaterDepositor() external {
        _deposit(alice, Pooling.MIN_FIRST_DEPOSIT);
        vm.deal(address(vault), address(vault).balance + 10_000e8); // the donation
        uint256 shares = _deposit(bob, 19_999e8);
        assertGt(shares, 1e8, "the victim gets a fair number of shares, not 1");
        uint256 claim = shares * vault.nav() / IERC20(token).totalSupply();
        assertApproxEqAbs(claim, 19_999e8, 1e5, "rounding loss is below one share unit");
        assertLe(claim, 19_999e8, "and never in the depositor's favour");
    }

    function test_deposit_laterDepositMintsAtNav() external {
        _deposit(alice, 20_000e8);
        vm.deal(address(vault), address(vault).balance + 2000e8); // the vault earned 10%
        assertEq(vault.sharePrice(), 1.1e8);
        vm.expectEmit(address(vault));
        emit IMercVault.Deposited(bob, 11_000e8, 10_000e8, 1.1e8);
        uint256 shares = _deposit(bob, 11_000e8);
        assertEq(shares, 10_000e8, "d * N / NAV = 11000 * 20000 / 22000");
        assertEq(vault.sharePrice(), 1.1e8, "a deposit does not move the price");
    }

    function test_deposit_roundsSharesDown() external {
        _deposit(alice, 3e8);
        vm.deal(address(vault), address(vault).balance + 1e8); // NAV 4, supply 3
        vm.expectRevert(IMercVault.ZeroAmount.selector); // 1 * 3e8 / 4e8 = 0.75 -> 0 shares
        vm.prank(bob);
        vault.deposit{value: 1}();
        uint256 shares = _deposit(bob, 5); // 5 * 3e8 / 4e8 = 3.75
        assertEq(shares, 3, "rounds down");
    }

    function test_deposit_revertsForNoKyc() external {
        address carol = makeAddr("carol");
        vm.deal(carol, 100e8);
        vm.expectRevert(abi.encodeWithSelector(IMercVault.DepositNotAllowed.selector, carol));
        vm.prank(carol);
        vault.deposit{value: 100e8}();
        MockHTS(HTS).setKyc(token, alice, false);
        vm.expectRevert(abi.encodeWithSelector(IMercVault.DepositNotAllowed.selector, alice));
        vm.prank(alice);
        vault.deposit{value: 100e8}();
    }

    function test_deposit_revertsAboveCapAndAtZeroCap() external {
        _setCap(25_000e8);
        _deposit(alice, 20_000e8);
        vm.expectRevert(abi.encodeWithSelector(IMercVault.DepositNotAllowed.selector, bob));
        vm.prank(bob);
        vault.deposit{value: 5001e8}();
        _deposit(bob, 5000e8); // exactly at the cap
        _setCap(0);
        vm.expectRevert(abi.encodeWithSelector(IMercVault.DepositNotAllowed.selector, bob));
        vm.prank(bob);
        vault.deposit{value: 1e8}();
    }

    function test_deposit_capCountsTheSharePrice() external {
        _setCap(30_000e8);
        _deposit(alice, 20_000e8);
        vm.deal(address(vault), address(vault).balance + 4000e8); // price 1.2: alice holds 24000
        vm.expectRevert(abi.encodeWithSelector(IMercVault.DepositNotAllowed.selector, bob));
        vm.prank(bob);
        vault.deposit{value: 6001e8}();
        _deposit(bob, 6000e8);
    }

    function test_deposit_revertsForZeroAndMissingToken() external {
        vm.expectRevert(IMercVault.ZeroAmount.selector);
        vm.prank(alice);
        vault.deposit{value: 0}();
        MercVault fresh = _newVault();
        vm.expectRevert(IMercVault.ShareTokenNotCreated.selector);
        vm.prank(alice);
        fresh.deposit{value: 1e8}();
    }

    function test_deposit_revertsAfterStopAndDuringWindDown() external {
        vm.prank(guardian);
        vault.emergencyStop();
        vm.expectRevert(IMercVault.VaultStopped.selector);
        vm.prank(alice);
        vault.deposit{value: 1e8}();

        MercVault fresh = _newVault();
        vm.prank(guardian);
        fresh.windDown();
        vm.expectRevert(IMercVault.VaultStopped.selector);
        vm.prank(alice);
        fresh.deposit{value: 1e8}();
    }

    function test_deposit_revertsWhenNavCannotBeRead() external {
        sauce.mint(address(vault), 1e6); // SAUCE needs the oracle
        saucePool.setOracleFails(true);
        vm.expectRevert(IMercVault.NavUnavailable.selector);
        vm.prank(alice);
        vault.deposit{value: 1e8}();
    }

    function test_deposit_schedulesTheFirstSettleOnce() external {
        uint256 before = MockHSS(HSS).count();
        _deposit(alice, 1000e8);
        assertEq(MockHSS(HSS).count(), before + 1, "one schedule");
        MockHSS.Scheduled memory c = MockHSS(HSS).get(MockHSS(HSS).last());
        assertEq(c.to, address(vault));
        assertEq(c.data, abi.encodeCall(IMercVault.settle, ()));
        assertEq(c.second, block.timestamp + 1 days);
        _deposit(bob, 1000e8);
        assertEq(MockHSS(HSS).count(), before + 1, "no second schedule while one is pending");
    }

    // ---------------------------------------------------------------- withdraw queue

    function test_requestWithdraw_locksSharesInTheVault() external {
        _deposit(alice, 20_000e8);
        vm.startPrank(alice);
        IERC20(token).approve(address(vault), 5000e8);
        vm.expectEmit(address(vault));
        emit IMercVault.WithdrawRequested(alice, 1, 5000e8);
        uint256 id = vault.requestWithdraw(5000e8);
        vm.stopPrank();
        assertEq(id, 1);
        assertEq(IERC20(token).balanceOf(alice), 15_000e8 - DEAD);
        assertEq(IERC20(token).balanceOf(address(vault)), 5000e8 + DEAD);
        assertEq(IERC20(token).totalSupply(), 20_000e8, "locked shares stay in the supply");
        assertEq(vault.sharePrice(), 1e8, "and in the price");
    }

    function test_requestWithdraw_revertsForZeroNoApprovalAndNoToken() external {
        _deposit(alice, 1000e8);
        vm.startPrank(alice);
        vm.expectRevert(IMercVault.ZeroAmount.selector);
        vault.requestWithdraw(0);
        vm.expectRevert(); // no allowance
        vault.requestWithdraw(1e8);
        vm.stopPrank();
        MercVault fresh = _newVault();
        vm.expectRevert(IMercVault.ShareTokenNotCreated.selector);
        vm.prank(alice);
        fresh.requestWithdraw(1e8);
    }

    function test_requestWithdraw_worksAfterEmergencyStop() external {
        _deposit(alice, 1000e8);
        vm.prank(guardian);
        vault.emergencyStop();
        vm.startPrank(alice);
        IERC20(token).approve(address(vault), 1000e8 - DEAD);
        assertEq(vault.requestWithdraw(1000e8 - DEAD), 1);
        vm.stopPrank();
    }

    // ---------------------------------------------------------------- NAV

    function test_nav_sumsEveryAsset() external {
        // 1000 HBAR native, 500 WHBAR, 100 HBARX (R 1.30), 40 HBARX pending, 200 SAUCE and
        // 100 xSAUCE (rho 1.12) at the SAUCE price.
        vm.deal(address(vault), 1000e8);
        whbar.mint(address(vault), 500e8);
        hbarx.mint(address(vault), 100e8);
        sauce.mint(address(vault), 200e6);
        _giveXsauce(100e6);
        _unstake(40e8);
        // 40 HBARX moved out of the balance into the pending claim, so 60 HBARX are held
        uint256 sauceValue = (200e6 + FixedPoint.mulDivDown(100e6, RHO, 1e8)) * _saucePrice() / 1e8;
        uint256 expected = 1000e8 + 500e8 + 60e8 * 13 / 10 + 40e8 * 13 / 10 + sauceValue;
        assertApproxEqAbs(vault.nav(), expected, 5);
        assertGt(sauceValue, 0);
    }

    function test_nav_followsTheRedemptionValueNotThePoolPrice() external {
        hbarx.mint(address(vault), 100e8);
        uint256 before = vault.nav();
        assertEq(before, 130e8);
        _setPoolPrice(hbarxPool, address(hbarx), 40_000_000); // pool crashes to 0.40
        assertEq(vault.nav(), before, "spot price is not used");
        stader.setRate(150_000_000);
        assertEq(vault.nav(), 150e8, "the issuer rate is");
    }

    /// Setting bands moves value into positions, so NAV only falls by the mint fees.
    function test_nav_doesNotChangeWhenBandsAreSet() external {
        vm.deal(address(vault), 100_000e8);
        whbar.mint(address(vault), 100_000e8);
        hbarx.mint(address(vault), 50_000e8);
        sauce.mint(address(vault), 100_000e6);
        _giveXsauce(100_000e6);
        uint256 before = vault.nav();
        vm.startPrank(agent);
        vault.setBands(address(hbarx), _hbarxBuy(), _hbarxSell(), PROOF);
        vault.setBands(address(xsauce), _xsauceBuy(), _xsauceSell(), PROOF);
        vm.stopPrank();
        // Liquidity rounds down, so the position holds a little less than was put in. The four
        // mints also paid their HBAR fee, which leaves the vault (issue 77).
        assertEq(npm.feesPaid(), 4 * npm.lastFee());
        assertApproxEqRel(vault.nav() + npm.feesPaid(), before, 1e12);
        assertLe(vault.nav(), before);
    }

    function test_nav_countsFillsOfABandAtTheRedemptionValue() external {
        vm.deal(address(vault), 10e8); // HBAR for the mint fee
        whbar.mint(address(vault), 10_000e8);
        vm.prank(agent);
        vault.setBands(address(hbarx), _hbarxBuy(), _noBand(), PROOF);
        uint256 before = vault.nav();
        // The pool falls through the whole buy band: the position now holds HBARX only.
        _setPoolPrice(hbarxPool, address(hbarx), 120_000_000);
        // 10000 WHBAR bought HBARX at 1.27 to 1.285; those HBARX are worth R 1.30 each.
        assertGt(vault.nav(), before, "the discount is a gain");
        assertLt(vault.nav(), before * 105 / 100);
    }

    function test_nav_revertsWhenARateOrThePriceCannotBeRead() external {
        sauce.mint(address(vault), 1e6);
        saucePool.setOracleFails(true);
        vm.expectRevert(IMercVault.NavUnavailable.selector);
        vault.nav();
        saucePool.setOracleFails(false);
        stader.setBroken(true);
        vm.expectRevert(IMercVault.NavUnavailable.selector);
        vault.sharePrice();
    }

    /// Review finding (ops review): the vault here has no SAUCE oracle at all, so the test proves
    /// that NAV does not need one while no SAUCE or xSAUCE is held, and does need it after.
    function test_nav_ignoresSauceWithoutHoldingsAndOracle() external {
        MercVault fresh = _newVaultWithoutOracle();
        assertEq(fresh.nav(), 0);
        assertEq(fresh.sharePrice(), 1e8, "1.00 while there is no share");
        vm.deal(address(fresh), 100e8);
        hbarx.mint(address(fresh), 10e8);
        assertEq(fresh.nav(), 100e8 + 13e8, "HBAR and HBARX count, no oracle is read");
        sauce.mint(address(fresh), 1e6);
        vm.expectRevert(IMercVault.NavUnavailable.selector);
        fresh.nav();
    }

    // ---------------------------------------------------------------- helpers

    function _setCap(
        uint256 cap
    ) internal {
        IMercVault.Limits memory l = vault.limits();
        l.depositCap = cap;
        vm.prank(guardian);
        vault.setLimits(l);
    }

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

    /// SAUCE price at the mock oracle tick, in tinybars per SAUCE base unit, 1e8.
    function _saucePrice() internal pure returns (uint256) {
        return RangeMath.poolPrice(RangeMath.sqrtPriceAtTick(SAUCE_TICK), true, false);
    }

    /// Moves xSAUCE from the base vault, so the supply (and rho) stay the same.
    function _giveXsauce(
        uint256 amount
    ) internal {
        vm.prank(address(baseVault));
        xsauce.transfer(address(vault), amount);
    }

    /// The agent unstakes `amount` HBARX; Stader holds them and the claim is pending.
    function _unstake(
        uint256 amount
    ) internal {
        vm.deal(address(stader), 10_000_000e8);
        vm.prank(agent);
        vault.redeem(address(hbarx), amount);
    }
}
