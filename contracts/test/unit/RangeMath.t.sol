// SPDX-License-Identifier: GPL-3.0-only
pragma solidity 0.8.30;

import {Test} from "forge-std/Test.sol";
import {FixedPoint} from "src/libraries/FixedPoint.sol";
import {RangeMath} from "src/libraries/RangeMath.sol";

/// @title RangeMathTest
/// @notice Tick math matches Uniswap v3 and band ticks round inward.
contract RangeMathTest is Test {
    uint160 internal constant Q96 = 2 ** 96;

    function test_sqrtPriceAtKnownTicks() external pure {
        assertEq(RangeMath.sqrtPriceAtTick(0), Q96);
        assertEq(RangeMath.sqrtPriceAtTick(RangeMath.MIN_TICK), 4_295_128_739);
        assertEq(
            RangeMath.sqrtPriceAtTick(RangeMath.MAX_TICK),
            1_461_446_703_485_210_103_287_273_052_203_988_822_378_723_970_342
        );
    }

    function test_tickOfLiveHbarxPool() external pure {
        // SaucerSwap V2 HBARX/WHBAR slot0 on 2026-12-04: sqrtPriceX96 and tick 3685.
        assertEq(RangeMath.tickAtSqrtPrice(95_260_110_800_356_940_772_202_334_910), 3685);
        uint256 p = RangeMath.priceFromSqrtPrice(95_260_110_800_356_940_772_202_334_910, false);
        assertEq(p, 144_564_945); // 1.4456 WHBAR per HBARX (python: (s * s // 2^64) * 1e8 // 2^128)
    }

    function testFuzz_tickRoundTrip(
        int24 tick
    ) external pure {
        tick = int24(bound(tick, RangeMath.MIN_TICK, RangeMath.MAX_TICK - 1));
        uint160 s = RangeMath.sqrtPriceAtTick(tick);
        assertEq(RangeMath.tickAtSqrtPrice(s), tick);
        assertEq(RangeMath.tickAtSqrtPrice(RangeMath.sqrtPriceAtTick(tick + 1) - 1), tick);
    }

    function test_priceConversionAtOne() external pure {
        assertEq(RangeMath.sqrtPriceFromPrice(1e8, false), Q96);
        assertEq(RangeMath.sqrtPriceFromPrice(1e8, true), Q96);
        assertEq(RangeMath.priceFromSqrtPrice(Q96, false), 1e8);
    }

    function testFuzz_priceConversionRounds(
        uint64 priceE8
    ) external pure {
        vm.assume(priceE8 > 1000);
        uint160 down = RangeMath.sqrtPriceFromPrice(priceE8, false);
        uint160 up = RangeMath.sqrtPriceFromPrice(priceE8, true);
        assertLe(down, up);
        assertLe(RangeMath.priceFromSqrtPrice(down, false), priceE8);
        assertGe(RangeMath.priceFromSqrtPrice(up, true), priceE8);
    }

    function test_poolPriceOrientation() external pure {
        uint160 s = 95_260_110_800_356_940_772_202_334_910;
        assertEq(RangeMath.poolPrice(s, true, false), 144_564_945);
        // Token is token1: price is the inverse, 0.6917 token0 per token1 (python: (1e8 * 2^192 //
        // s) // s).
        assertEq(RangeMath.poolPrice(s, false, false), 69_173_062);
    }

    function test_bandTicksRoundInwardWhenTokenIsToken0() external pure {
        (int24 lo, int24 hi) = RangeMath.bandTicks(127_000_000, 128_500_000, true, 30);
        assertEq(lo % 30, 0);
        assertEq(hi % 30, 0);
        assertGe(RangeMath.priceFromSqrtPrice(RangeMath.sqrtPriceAtTick(lo), false), 127_000_000);
        assertLe(RangeMath.priceFromSqrtPrice(RangeMath.sqrtPriceAtTick(hi), true), 128_500_000);
        assertLt(lo, hi);
    }

    function test_bandTicksRoundInwardWhenTokenIsToken1() external pure {
        (int24 lo, int24 hi) = RangeMath.bandTicks(127_000_000, 128_500_000, false, 60);
        assertEq(lo % 60, 0);
        assertEq(hi % 60, 0);
        // In pool terms the band is [1/upper, 1/lower]; prices in token terms stay inside.
        assertLe(RangeMath.poolPrice(RangeMath.sqrtPriceAtTick(lo), false, true), 128_500_000);
        assertGe(RangeMath.poolPrice(RangeMath.sqrtPriceAtTick(hi), false, false), 127_000_000);
        assertLt(lo, hi);
    }

    function test_bandTooNarrowForSpacingReverts() external {
        vm.expectRevert(
            abi.encodeWithSelector(
                RangeMath.RangeMathBandTooNarrow.selector, 127_000_000, 127_001_000
            )
        );
        this.bandTicksExt(127_000_000, 127_001_000, true, 60);
    }

    /// For token1 the lower sqrt bound comes from `upper`, so the error reports `upper`.
    function test_priceOutOfRangeReportsTheRightEdgeForToken1() external {
        vm.expectRevert(abi.encodeWithSelector(RangeMath.RangeMathPriceOutOfRange.selector, 1e50));
        this.bandTicksExt(1e8, 1e50, false, 60);
        // For token0 only a zero lower edge leaves the range; larger edges overflow first.
        vm.expectRevert(abi.encodeWithSelector(RangeMath.RangeMathPriceOutOfRange.selector, 0));
        this.bandTicksExt(0, 1e8, true, 60);
    }

    function test_poolPriceOfZeroRevertsWithDivisionByZero() external {
        vm.expectRevert(FixedPoint.FixedPointDivisionByZero.selector);
        this.poolPriceExt(0, false, false);
        vm.expectRevert(FixedPoint.FixedPointDivisionByZero.selector);
        this.poolPriceExt(0, false, true);
        assertEq(this.poolPriceExt(0, true, false), 0);
    }

    function poolPriceExt(
        uint160 sqrtPriceX96,
        bool token0,
        bool roundUp
    ) external pure returns (uint256) {
        return RangeMath.poolPrice(sqrtPriceX96, token0, roundUp);
    }

    function bandTicksExt(
        uint256 lower,
        uint256 upper,
        bool token0,
        int24 spacing
    ) external pure returns (int24, int24) {
        return RangeMath.bandTicks(lower, upper, token0, spacing);
    }
}
