// SPDX-License-Identifier: GPL-3.0-only
pragma solidity 0.8.30;

import {SaucerV2Adapter} from "src/adapters/SaucerV2Adapter.sol";
import {INonfungiblePositionManager as Npm} from "src/interfaces/INonfungiblePositionManager.sol";
import {VaultTestBase} from "test/utils/VaultTestBase.sol";

/// @title MercVaultBandSideTest
/// @notice A one-sided band must sit on one side of the pool price (issue 75). One test per
/// orientation and side, for a band that crosses the price, one that touches it and one that
/// sits clear of it.
contract MercVaultBandSideTest is VaultTestBase {
    /// The flagship example of docs/IDEA.md: pool 1.281, buy band 1.270 to 1.285.
    function test_hbarxBuyBandAcrossPoolPriceReverts() external {
        _setPoolPrice(hbarxPool, address(hbarx), 128_100_000);
        vm.expectPartialRevert(SaucerV2Adapter.SaucerV2AdapterBandCrossesPrice.selector);
        vm.prank(agent);
        vault.setBands(address(hbarx), _band(127_000_000, 128_500_000, 10_000e8), _noBand(), PROOF);
    }

    /// A buy band whose top equals the pool price holds only WHBAR and gets liquidity.
    function test_hbarxBuyBandCappedAtPoolPriceIsPlaced() external {
        _setPoolPrice(hbarxPool, address(hbarx), 128_100_000);
        vm.prank(agent);
        vault.setBands(address(hbarx), _band(127_000_000, 128_100_000, 10_000e8), _noBand(), PROOF);
        (uint256 buyId,) = _positions(address(hbarx));
        assertGt(_liquidity(buyId), 0);
    }

    function test_hbarxSellBandAcrossPoolPriceReverts() external {
        _setPoolPrice(hbarxPool, address(hbarx), 131_000_000);
        vm.expectPartialRevert(SaucerV2Adapter.SaucerV2AdapterBandCrossesPrice.selector);
        vm.prank(agent);
        vault.setBands(address(hbarx), _noBand(), _band(130_500_000, 132_000_000, 5000e8), PROOF);
    }

    function test_hbarxSellBandAbovePoolPriceIsPlaced() external {
        _setPoolPrice(hbarxPool, address(hbarx), 131_000_000);
        vm.prank(agent);
        vault.setBands(address(hbarx), _noBand(), _band(131_100_000, 132_000_000, 5000e8), PROOF);
        (, uint256 sellId) = _positions(address(hbarx));
        assertGt(_liquidity(sellId), 0);
    }

    /// xSAUCE is token1, so a buy band holds token0 and must sit above the pool tick.
    function test_xsauceBuyBandAcrossPoolPriceReverts() external {
        _setPoolPrice(xsaucePool, address(xsauce), 110_500_000);
        vm.expectPartialRevert(SaucerV2Adapter.SaucerV2AdapterBandCrossesPrice.selector);
        vm.prank(agent);
        vault.setBands(address(xsauce), _xsauceBuy(), _noBand(), PROOF);
    }

    function test_xsauceBuyBandBelowPoolPriceIsPlaced() external {
        _setPoolPrice(xsaucePool, address(xsauce), 111_000_000);
        vm.prank(agent);
        vault.setBands(address(xsauce), _band(110_000_000, 110_900_000, 10_000e6), _noBand(), PROOF);
        (uint256 buyId,) = _positions(address(xsauce));
        assertGt(_liquidity(buyId), 0);
    }

    function test_xsauceSellBandAcrossPoolPriceReverts() external {
        _setPoolPrice(xsaucePool, address(xsauce), 113_000_000);
        vm.expectPartialRevert(SaucerV2Adapter.SaucerV2AdapterBandCrossesPrice.selector);
        vm.prank(agent);
        vault.setBands(address(xsauce), _noBand(), _xsauceSell(), PROOF);
    }

    function test_xsauceSellBandAbovePoolPriceIsPlaced() external {
        _setPoolPrice(xsaucePool, address(xsauce), 113_000_000);
        vm.prank(agent);
        vault.setBands(address(xsauce), _noBand(), _band(113_100_000, 114_000_000, 5000e6), PROOF);
        (, uint256 sellId) = _positions(address(xsauce));
        assertGt(_liquidity(sellId), 0);
    }

    /// The mock refuses what the real position manager refuses: a one-sided deposit into a range
    /// that holds the price gives no liquidity. The tick of 1.281 is about 2480.
    function test_mockRefusesAnInRangeOneSidedMint() external {
        _setPoolPrice(hbarxPool, address(hbarx), 128_100_000);
        whbar.mint(address(this), 1e8);
        whbar.approve(address(npm), 1e8);
        vm.deal(address(this), 10e8);
        vm.expectRevert(bytes("no liquidity"));
        npm.mint{value: 2e8}(_mint(2400, 2520));
        // Below the price the same deposit works.
        (uint256 id,,,) = npm.mint{value: 2e8}(_mint(2100, 2400));
        assertGt(_liquidity(id), 0);
    }

    function _mint(
        int24 lower,
        int24 upper
    ) private view returns (Npm.MintParams memory) {
        return Npm.MintParams(
            address(hbarx),
            address(whbar),
            1500,
            lower,
            upper,
            0,
            1e8,
            0,
            0,
            address(this),
            block.timestamp
        );
    }
}
