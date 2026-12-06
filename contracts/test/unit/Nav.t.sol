// SPDX-License-Identifier: GPL-3.0-only
pragma solidity 0.8.30;

import {Test} from "forge-std/Test.sol";
import {FixedPoint} from "src/libraries/FixedPoint.sol";
import {Nav} from "src/libraries/Nav.sol";
import {RangeMath} from "src/libraries/RangeMath.sol";

/// @title NavTest
/// @notice The pure math of share price, share minting, the performance fee and band valuation.
/// Goldens come from docs/contracts/MercVault.md section 6.
contract NavTest is Test {
    function test_sharePrice_isParWithoutShares() external pure {
        assertEq(Nav.sharePrice(0, 0), 1e8);
        assertEq(Nav.sharePrice(123e8, 0), 1e8);
    }

    function test_sharePrice_isNavPerShareRoundedDown() external pure {
        assertEq(Nav.sharePrice(22_000e8, 20_000e8), 1.1e8);
        assertEq(Nav.sharePrice(10, 3), 333_333_333);
    }

    function test_sharesFor_firstDepositIsOneToOne() external pure {
        assertEq(Nav.sharesFor(20_000e8, 0, 0), 20_000e8);
    }

    function test_sharesFor_followsNav() external pure {
        assertEq(Nav.sharesFor(11_000e8, 22_000e8, 20_000e8), 10_000e8);
    }

    function test_payout_profitFeeGolden() external pure {
        // Price 1.00 to 1.10, fee 20%: 20% of 0.10 per share.
        (uint256 gross, uint256 fee) = Nav.payout(1000e8, 1.1e8, 1e8, 2000);
        assertEq(gross, 1100e8);
        assertEq(fee, 20e8);
    }

    function test_payout_noFeeWithoutGain() external pure {
        (, uint256 fee) = Nav.payout(1000e8, 1e8, 1e8, 2000);
        assertEq(fee, 0);
        (, fee) = Nav.payout(1000e8, 0.8e8, 1e8, 2000);
        assertEq(fee, 0);
    }

    function test_payout_unknownEntryCountsAsPar() external pure {
        (, uint256 fee) = Nav.payout(1000e8, 1.1e8, 0, 2000);
        assertEq(fee, 20e8);
    }

    function test_blendEntry_weightsByShares() external pure {
        assertEq(Nav.blendEntry(0, 0, 100e8, 1.2e8), 1.2e8, "first purchase");
        assertEq(Nav.blendEntry(10_000e8, 1e8, 10_000e8, 1.2e8), 1.1e8);
        assertEq(Nav.blendEntry(10_000e8, 0, 10_000e8, 1.2e8), 1.1e8, "unknown entry is par");
    }

    function test_dailyLoss_reportsLossAndCap() external pure {
        (uint256 loss, uint256 cap) = Nav.dailyLoss(10_000e8, 9700e8, 200);
        assertEq(loss, 300e8);
        assertEq(cap, 200e8);
        (loss,) = Nav.dailyLoss(10_000e8, 10_500e8, 200);
        assertEq(loss, 0, "a gain is no loss");
    }

    /// A band that the pool price has not reached holds only the input token.
    function test_positionAmounts_singleSidedRanges() external pure {
        int24 lower = 1200;
        int24 upper = 1500;
        uint128 liquidity = 1e18;
        (uint256 a0, uint256 a1) =
            Nav.positionAmounts(RangeMath.sqrtPriceAtTick(0), lower, upper, liquidity);
        assertGt(a0, 0);
        assertEq(a1, 0, "price below the range: token0 only");
        (a0, a1) = Nav.positionAmounts(RangeMath.sqrtPriceAtTick(2000), lower, upper, liquidity);
        assertEq(a0, 0);
        assertGt(a1, 0, "price above the range: token1 only");
        (a0, a1) = Nav.positionAmounts(RangeMath.sqrtPriceAtTick(1350), lower, upper, liquidity);
        assertGt(a0, 0);
        assertGt(a1, 0, "inside the range: both");
        (a0, a1) = Nav.positionAmounts(RangeMath.sqrtPriceAtTick(0), lower, upper, 0);
        assertEq(a0 + a1, 0);
    }

    /// Shares minted never claim more than was paid in.
    function testFuzz_sharesFor_neverFavoursTheDepositor(
        uint64 deposit,
        uint64 navBefore,
        uint64 supply
    ) external pure {
        vm.assume(deposit > 0 && navBefore > 0 && supply > 0);
        uint256 shares = Nav.sharesFor(deposit, navBefore, supply);
        // shares / (supply + shares) of (nav + deposit) must not exceed the deposit's share.
        assertLe(shares * uint256(navBefore), uint256(deposit) * supply);
    }

    /// The payout never exceeds the gross value, and the fee never exceeds the gain.
    function testFuzz_payout_isBounded(
        uint64 shares,
        uint64 price,
        uint64 entry,
        uint16 feeBps
    ) external pure {
        feeBps = uint16(bound(feeBps, 0, 10_000));
        (uint256 gross, uint256 fee) = Nav.payout(shares, price, entry, feeBps);
        assertLe(fee, gross);
        if (price > entry && entry != 0) {
            uint256 gain = FixedPoint.mulDivDown(shares, uint256(price) - entry, 1e8);
            assertLe(fee, gain);
        }
    }

    /// The blended entry price lies between the old entry and the new price.
    function testFuzz_blendEntry_staysBetween(
        uint64 held,
        uint64 oldEntry,
        uint64 shares,
        uint64 price
    ) external pure {
        vm.assume(held > 0 && shares > 0 && oldEntry > 0 && price > 0);
        uint256 e = Nav.blendEntry(held, oldEntry, shares, price);
        uint256 lo = oldEntry < price ? oldEntry : price;
        uint256 hi = oldEntry < price ? price : oldEntry;
        assertGe(e, lo);
        assertLe(e, hi);
    }
}
