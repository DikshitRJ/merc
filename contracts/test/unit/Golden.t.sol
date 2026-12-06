// SPDX-License-Identifier: GPL-3.0-only
pragma solidity 0.8.30;

import {Test} from "forge-std/Test.sol";
import {FixedPoint} from "src/libraries/FixedPoint.sol";
import {RangeMath} from "src/libraries/RangeMath.sol";

/// @title GoldenTest
/// @notice FixedPoint and RangeMath reproduce the golden values in docs/TOOLS.md section 4.
contract GoldenTest is Test {
    uint256 internal constant TOKENS_10K = 1_000_000_000_000; // 10,000 tokens, 8 dp
    uint256 internal constant XSAUCE_10K = 10_000_000_000; // 10,000 xSAUCE, 6 dp

    // ---------------------------------------------------------------- fixed-point-math: units

    function test_priceLiteral() external pure {
        assertEq(FixedPoint.price(12_775, 4), 127_750_000);
        assertEq(FixedPoint.PRICE_SCALE, 1e8);
    }

    function test_priceLiteral_revertsWhenDigitsAreLost() external {
        vm.expectRevert(abi.encodeWithSelector(FixedPoint.FixedPointPrecisionLoss.selector, 1, 9));
        this.priceExt(1, 9);
    }

    function test_overflow_revertsAndDoesNotWrap() external {
        vm.expectRevert(FixedPoint.FixedPointOverflow.selector);
        this.mulDivDownExt(type(uint256).max, 2, 1);
        vm.expectRevert(FixedPoint.FixedPointOverflow.selector);
        this.mulExt(type(uint256).max, 2);
    }

    // ---------------------------------------------------------------- rounding against Merc

    function test_buyAverageRoundsUp() external pure {
        assertEq(RangeMath.avgFill(127_000_000, 128_500_000, true), 127_747_799);
    }

    function test_sellAverageRoundsDown() external pure {
        assertEq(RangeMath.avgFill(130_500_000, 132_000_000, false), 131_247_857);
    }

    function test_goldenAverages() external pure {
        assertEq(RangeMath.avgFill(110_000_000, 111_000_000, true), 110_498_869);
        assertEq(RangeMath.avgFill(112_500_000, 113_500_000, false), 112_998_893);
        assertEq(RangeMath.avgFill(127_000_000, 129_500_000, true), 128_243_909);
    }

    function test_goldenProfits() external pure {
        // HBARX, 10,000 tokens at 8 dp. Profits in tinybars, rounded down.
        _assertProfit(TOKENS_10K, 127_000_000, 128_500_000, 130_000_000, true, 22_522_010_000, 176);
        _assertProfit(TOKENS_10K, 130_500_000, 132_000_000, 130_000_000, false, 12_478_570_000, 95);
        // xSAUCE, 10,000 tokens at 6 dp. Profits in SAUCE base units, rounded down.
        _assertProfit(XSAUCE_10K, 110_000_000, 111_000_000, 112_000_000, true, 150_113_100, 135);
        _assertProfit(XSAUCE_10K, 112_500_000, 113_500_000, 112_000_000, false, 99_889_300, 88);
        // HBARX buy, band too high.
        _assertProfit(TOKENS_10K, 127_000_000, 129_500_000, 130_000_000, true, 17_560_910_000, 136);
    }

    /// fill_profit: buy q(V - avg), sell q(avg - V), and pct_bps = profit / (q avg), all down.
    function _assertProfit(
        uint256 q,
        uint256 a,
        uint256 b,
        uint256 value,
        bool isBuy,
        uint256 profit,
        uint256 pctBps
    ) internal pure {
        uint256 avg = RangeMath.avgFill(a, b, isBuy);
        uint256 edge = isBuy ? value - avg : avg - value;
        uint256 got = FixedPoint.mulDivDown(q, edge, FixedPoint.PRICE_SCALE);
        assertEq(got, profit);
        uint256 cost = FixedPoint.mulDivUp(q, avg, FixedPoint.PRICE_SCALE);
        assertEq(FixedPoint.mulDivDown(got, FixedPoint.BPS, cost), pctBps);
    }

    // ---------------------------------------------------------------- golden values

    function test_minimumConfidence() external pure {
        // p* = L / (Pi + L) with Pi = 176 bps and L = 500 bps, rounded up at 1e-4: 0.7397.
        uint256 pStar = FixedPoint.mulDivUp(500, FixedPoint.BPS, 176 + 500) * 100;
        assertEq(pStar, 739_700); // ppm
    }

    function test_kellyCapBinds() external pure {
        uint256 pPpm = 956_000;
        uint256 profitBps = 176;
        uint256 lossBps = 500;
        uint256 fMaxPpm = 300_000;
        uint256 nav = 12_120_000_000_000; // 121,200 HBAR in tinybars
        uint256 win = FixedPoint.mulDivDown(pPpm, FixedPoint.BPS, lossBps);
        uint256 lose = FixedPoint.mulDivUp(FixedPoint.PPM - pPpm, FixedPoint.BPS, profitBps);
        uint256 raw = (win - lose) / 2;
        assertEq(raw, 8_310_000); // f = 8.31
        uint256 f = raw < fMaxPpm ? raw : fMaxPpm;
        assertEq(FixedPoint.mulDivDown(nav, f, FixedPoint.PPM), 3_636_000_000_000); // 36,360 HBAR
    }

    function test_expectedValue() external pure {
        // EV = size x (p x Pi - (1 - p) x L) = 146.256 HBAR, rounded down.
        uint256 size = TOKENS_10K;
        uint256 gain = FixedPoint.mulDivDown(size, 956_000 * 176, FixedPoint.PPM * FixedPoint.BPS);
        uint256 loss = FixedPoint.mulDivUp(size, 44_000 * 500, FixedPoint.PPM * FixedPoint.BPS);
        assertEq(gain - loss, 14_625_600_000);
    }

    function test_exitLossBoundRoundsUp() external pure {
        // 12,775 HBAR position, s = 5%, c = 0: 638.75 HBAR, exact in tinybars.
        assertEq(FixedPoint.mulDivUp(1_277_500_000_000, 500, FixedPoint.BPS), 63_875_000_000);
        // Inexact results round up.
        assertEq(FixedPoint.mulDivUp(12_775, 500, FixedPoint.BPS), 639);
    }

    function test_rfqBound() external pure {
        assertEq(FixedPoint.price(1300, 3) - FixedPoint.price(10, 3), FixedPoint.price(1290, 3));
    }

    // ---------------------------------------------------------------- property: isqrt bound

    function testFuzz_isqrtBound(
        uint256 n
    ) external pure {
        uint256 r = FixedPoint.isqrt(n);
        assertLe(r * r, n);
        if (r < type(uint128).max) assertGt((r + 1) * (r + 1), n);
    }

    function testFuzz_isqrtUpBound(
        uint256 n
    ) external pure {
        uint256 r = FixedPoint.isqrtUp(n);
        uint256 f = FixedPoint.isqrt(n);
        assertTrue(r == f || r == f + 1);
        if (r == f) assertEq(f * f, n);
    }

    // ---------------------------------------------------------------- external wrappers

    function priceExt(
        uint256 digits,
        uint256 decimals
    ) external pure returns (uint256) {
        return FixedPoint.price(digits, decimals);
    }

    function mulDivDownExt(
        uint256 x,
        uint256 y,
        uint256 d
    ) external pure returns (uint256) {
        return FixedPoint.mulDivDown(x, y, d);
    }

    function mulExt(
        uint256 x,
        uint256 y
    ) external pure returns (uint256) {
        return FixedPoint.mul(x, y);
    }
}
