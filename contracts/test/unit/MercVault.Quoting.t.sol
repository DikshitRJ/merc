// SPDX-License-Identifier: MIT
pragma solidity 0.8.30;

import {IAccessControl} from "@openzeppelin/contracts/access/IAccessControl.sol";
import {MercVault} from "src/MercVault.sol";
import {SaucerV2Adapter} from "src/adapters/SaucerV2Adapter.sol";
import {IMercVault} from "src/interfaces/IMercVault.sol";
import {INonfungiblePositionManager as Npm} from "src/interfaces/INonfungiblePositionManager.sol";
import {VaultTestBase} from "test/utils/VaultTestBase.sol";

/// @title MercVaultQuotingTest
/// @notice setBands, pullBuySide, recenter and rateOf (spec vault-core: band placement, pull).
contract MercVaultQuotingTest is VaultTestBase {
    // ---------------------------------------------------------------- band placement rules

    /// Scenario: buy band too close to the rate.
    function test_setBands_revertsWhenBuyBandTooCloseToRate() external {
        vm.expectRevert(
            abi.encodeWithSelector(
                IMercVault.BandWrongSide.selector, address(hbarx), true, 129_500_000, RATE
            )
        );
        vm.prank(agent);
        vault.setBands(
            address(hbarx), _band(127_000_000, 129_500_000, 10_000e8), _hbarxSell(), PROOF
        );
    }

    /// Scenario: valid bands.
    function test_setBands_placesPositionsAndEmitsProofHash() external {
        vm.expectEmit(address(vault));
        emit IMercVault.BandsSet(address(hbarx), _hbarxBuy(), _hbarxSell(), PROOF);
        vm.prank(agent);
        vault.setBands(address(hbarx), _hbarxBuy(), _hbarxSell(), PROOF);

        (uint256 buyId, uint256 sellId) = _positions(address(hbarx));
        assertGt(buyId, 0);
        assertGt(sellId, 0);
        (address owner,,,,,,,,) = npm.pos(buyId);
        assertEq(owner, address(vault));
        assertEq(_liquidity(buyId), 10_000e8);
        assertEq(_liquidity(sellId), 5000e8);
        // HBARX is token0: the buy band holds WHBAR (token1), the sell band holds HBARX.
        assertEq(whbar.balanceOf(address(npm)), 10_000e8);
        assertEq(hbarx.balanceOf(address(npm)), 5000e8);
        assertEq(whbar.allowance(address(vault), address(npm)), 0);

        (IMercVault.Band memory buy, IMercVault.Band memory sell) = vault.bandsOf(address(hbarx));
        assertEq(buy.upper, 128_500_000);
        assertEq(sell.lower, 130_500_000);
    }

    function test_setBands_ticksAreInsideTheEdges() external {
        vm.prank(agent);
        vault.setBands(address(hbarx), _hbarxBuy(), _noBand(), PROOF);
        Npm.MintParams memory p = npm.lastMint();
        assertEq(p.tickLower % 30, 0);
        assertEq(p.tickUpper % 30, 0);
        assertEq(p.amount0Desired, 0);
        assertEq(p.amount1Desired, 10_000e8);
        assertEq(p.recipient, address(vault));
        assertEq(p.fee, 1500);
    }

    function test_setBands_token1OrientationUsesToken0AsBuyInput() external {
        vm.prank(agent);
        vault.setBands(address(xsauce), _xsauceBuy(), _noBand(), PROOF);
        Npm.MintParams memory p = npm.lastMint();
        // xSAUCE is token1: the buy band holds SAUCE, which is token0.
        assertEq(p.amount0Desired, 10_000e6);
        assertEq(p.amount1Desired, 0);
    }

    function test_setBands_revertsWhenSellLowerAtRate() external {
        vm.expectRevert(
            abi.encodeWithSelector(
                IMercVault.BandWrongSide.selector, address(hbarx), false, RATE, RATE
            )
        );
        vm.prank(agent);
        vault.setBands(address(hbarx), _hbarxBuy(), _band(RATE, 132_000_000, 1e8), PROOF);
    }

    function test_setBands_revertsWhenLowerNotBelowUpper() external {
        vm.expectRevert(
            abi.encodeWithSelector(
                IMercVault.BandWrongSide.selector, address(hbarx), true, 128_000_000, RATE
            )
        );
        vm.prank(agent);
        vault.setBands(address(hbarx), _band(128_000_000, 128_000_000, 1e8), _noBand(), PROOF);
    }

    function testFuzz_setBands_buyEdgeRule(
        uint128 upper
    ) external {
        upper = uint128(bound(upper, 120_000_000, 140_000_000));
        IMercVault.Band memory buy = _band(110_000_000, upper, 1e8);
        vm.prank(agent);
        if (uint256(upper) + 1_000_000 > RATE) {
            vm.expectRevert(
                abi.encodeWithSelector(
                    IMercVault.BandWrongSide.selector, address(hbarx), true, upper, RATE
                )
            );
        }
        vault.setBands(address(hbarx), buy, _noBand(), PROOF);
    }

    function test_setBands_revertsWhenBuyingIsPaused() external {
        vm.prank(agent);
        vault.pullBuySide(address(hbarx));
        vm.expectRevert(abi.encodeWithSelector(IMercVault.BuySidePaused.selector, address(hbarx)));
        vm.prank(agent);
        vault.setBands(address(hbarx), _hbarxBuy(), _hbarxSell(), PROOF);
    }

    function test_setBands_allowsSellOnlyWhileBuyingIsPaused() external {
        vm.prank(agent);
        vault.pullBuySide(address(hbarx));
        vm.prank(agent);
        vault.setBands(address(hbarx), _noBand(), _hbarxSell(), PROOF);
        (, uint256 sellId) = _positions(address(hbarx));
        assertGt(sellId, 0);
    }

    function test_setBands_revertsForStranger() external {
        vm.expectRevert(
            abi.encodeWithSelector(
                IAccessControl.AccessControlUnauthorizedAccount.selector,
                stranger,
                vault.AGENT_ROLE()
            )
        );
        vm.prank(stranger);
        vault.setBands(address(hbarx), _hbarxBuy(), _hbarxSell(), PROOF);
    }

    function test_setBands_agentSizeAboveGuardianLimitReverts() external {
        IMercVault.Band memory big = _band(127_000_000, 128_500_000, 60_000e8);
        vm.expectRevert(
            abi.encodeWithSelector(IMercVault.SizeAboveLimit.selector, 60_000e8, 50_000e8)
        );
        vm.prank(agent);
        vault.setBands(address(hbarx), big, _noBand(), PROOF);
    }

    /// The sell value rounds up for the limit: down it would be exactly 50,000 HBAR.
    function test_setBands_sizeRoundsAgainstMerc() external {
        IMercVault.Band memory sell = _band(130_500_000, 132_000_000, 3_846_153_846_154);
        vm.expectRevert(
            abi.encodeWithSelector(
                IMercVault.SizeAboveLimit.selector, 5_000_000_000_001, 5_000_000_000_000
            )
        );
        vm.prank(agent);
        vault.setBands(address(hbarx), _noBand(), sell, PROOF);
    }

    function test_setBands_guardianMayPlaceAboveLimit() external {
        IMercVault.Band memory big = _band(127_000_000, 128_500_000, 60_000e8);
        vm.prank(guardian);
        vault.setBands(address(hbarx), big, _noBand(), PROOF);
        (uint256 buyId,) = _positions(address(hbarx));
        assertEq(_liquidity(buyId), 60_000e8);
    }

    function test_setBands_revertsWhenNoLiquidityIsAdded() external {
        npm.setEmptyMints(true);
        vm.expectRevert(
            abi.encodeWithSelector(SaucerV2Adapter.SaucerV2AdapterEmptyPosition.selector, 1)
        );
        vm.prank(agent);
        vault.setBands(address(hbarx), _hbarxBuy(), _noBand(), PROOF);
    }

    function test_setBands_revertsForUnknownToken() external {
        vm.expectRevert(abi.encodeWithSelector(IMercVault.TokenNotEnabled.selector, address(whbar)));
        vm.prank(agent);
        vault.setBands(address(whbar), _hbarxBuy(), _hbarxSell(), PROOF);
    }

    function test_setBands_replacesOldPositions() external {
        vm.startPrank(agent);
        vault.setBands(address(hbarx), _hbarxBuy(), _hbarxSell(), PROOF);
        (uint256 oldBuy, uint256 oldSell) = _positions(address(hbarx));
        vault.setBands(address(hbarx), _band(126_000_000, 127_500_000, 2000e8), _noBand(), PROOF);
        vm.stopPrank();
        assertTrue(_burned(oldBuy));
        assertTrue(_burned(oldSell));
        (uint256 newBuy, uint256 newSell) = _positions(address(hbarx));
        assertGt(newBuy, oldSell);
        assertEq(newSell, 0);
        assertEq(hbarx.balanceOf(address(vault)), 1_000_000e8);
    }

    // ---------------------------------------------------------------- buy-side pull

    /// Scenario: pull all.
    function test_pullBuySide_pullAllThroughSchedule() external {
        _setAllBands();
        (uint256 hBuy, uint256 hSell) = _positions(address(hbarx));
        (uint256 xBuy, uint256 xSell) = _positions(address(xsauce));

        vm.expectEmit(address(vault));
        emit IMercVault.BuySidePulled(address(hbarx), address(vault), 0);
        vm.expectEmit(address(vault));
        emit IMercVault.BuySidePulled(address(xsauce), address(vault), 0);
        vm.prank(address(vault));
        vault.pullBuySide(address(0));

        assertTrue(_burned(hBuy));
        assertTrue(_burned(xBuy));
        assertFalse(_burned(hSell));
        assertFalse(_burned(xSell));
        assertTrue(vault.buyPaused(address(hbarx)));
        assertTrue(vault.buyPaused(address(xsauce)));
        (IMercVault.Band memory buy, IMercVault.Band memory sell) = vault.bandsOf(address(hbarx));
        assertEq(buy.amount, 0);
        assertEq(sell.amount, 5000e8);
        (uint256 buyId, uint256 sellId) = _positions(address(hbarx));
        assertEq(buyId, 0);
        assertEq(sellId, hSell);
    }

    function test_pullBuySide_emptyBandDoesNotRevert() external {
        vm.prank(agent);
        vault.pullBuySide(address(hbarx));
        vm.prank(guardian);
        vault.pullBuySide(address(hbarx));
        assertTrue(vault.buyPaused(address(hbarx)));
    }

    function test_pullBuySide_revertsForStranger() external {
        vm.expectRevert(
            abi.encodeWithSelector(
                IAccessControl.AccessControlUnauthorizedAccount.selector,
                stranger,
                vault.AGENT_ROLE()
            )
        );
        vm.prank(stranger);
        vault.pullBuySide(address(0));
    }

    function test_pullBuySide_pausesEvenWhenRemovalFails() external {
        _setAllBands();
        (uint256 hBuy,) = _positions(address(hbarx));
        npm.setFailing(true);
        vm.prank(agent);
        vault.pullBuySide(address(hbarx));
        assertTrue(vault.buyPaused(address(hbarx)));
        (uint256 buyId,) = _positions(address(hbarx));
        assertEq(buyId, hBuy); // kept, so a later pull can retry
    }

    // ---------------------------------------------------------------- recenter

    function test_recenter_movesBandsWithTheRate() external {
        vm.prank(agent);
        vault.setBands(address(hbarx), _hbarxBuy(), _hbarxSell(), PROOF);
        (uint256 oldBuy,) = _positions(address(hbarx));
        stader.setRate(131_000_000);

        vm.expectEmit(address(vault));
        emit IMercVault.Recentered(address(hbarx), RATE, 131_000_000);
        vm.prank(agent);
        vault.recenter(address(hbarx));

        (IMercVault.Band memory buy, IMercVault.Band memory sell) = vault.bandsOf(address(hbarx));
        assertEq(buy.lower, 128_000_000);
        assertEq(buy.upper, 129_500_000);
        assertEq(sell.lower, 131_500_000);
        assertEq(sell.upper, 133_000_000);
        assertTrue(_burned(oldBuy));
    }

    function test_recenter_withoutRateChangeDoesNothing() external {
        vm.prank(agent);
        vault.setBands(address(hbarx), _hbarxBuy(), _hbarxSell(), PROOF);
        (uint256 buyId,) = _positions(address(hbarx));
        vm.prank(address(vault));
        vault.recenter(address(hbarx));
        (uint256 sameId,) = _positions(address(hbarx));
        assertEq(sameId, buyId);
    }

    // ---------------------------------------------------------------- views and later milestones

    function test_rateOf_readsIssuers() external view {
        assertEq(vault.rateOf(address(hbarx)), RATE);
        assertEq(vault.rateOf(address(xsauce)), RHO);
    }

    function test_laterMilestoneFunctionsRevert() external {
        IMercVault.Quote memory q;
        vm.expectRevert(MercVault.NotImplemented.selector);
        vault.fillQuote(q, "");
        vm.expectRevert(MercVault.NotImplemented.selector);
        vault.nav();
        vm.expectRevert(MercVault.NotImplemented.selector);
        vault.deposit{value: 0}();
        vm.expectRevert(MercVault.NotImplemented.selector);
        vault.settle();
    }
}
