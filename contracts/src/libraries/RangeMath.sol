// SPDX-License-Identifier: GPL-3.0-only
pragma solidity 0.8.30;

import {FixedPoint} from "./FixedPoint.sol";

/// @title RangeMath
/// @author Merc
/// @notice Price and tick math for SaucerSwap V2 bands. Tick math is bit-exact with Uniswap v3.
/// @dev Merc prices are 1e8 "underlying per token". A V2 pool prices token1 per token0, so the
/// orientation flips when the quoted token is token1. Both pools Merc quotes pair tokens with
/// equal decimals (HBARX/WHBAR 8, xSAUCE/SAUCE 6), so no decimal shift is applied. Band edges
/// round inward: a band never reaches past the edges the agent proved safe. Matches
/// `merc-math::range` in the agent.
library RangeMath {
    /// @notice Lowest tick a V2 pool supports.
    int24 internal constant MIN_TICK = -887_272;
    /// @notice Highest tick a V2 pool supports.
    int24 internal constant MAX_TICK = 887_272;
    /// @notice `sqrtPriceAtTick(MIN_TICK)`.
    uint160 internal constant MIN_SQRT_PRICE = 4_295_128_739;
    /// @notice `sqrtPriceAtTick(MAX_TICK)`.
    uint160 internal constant MAX_SQRT_PRICE =
        1_461_446_703_485_210_103_287_273_052_203_988_822_378_723_970_342;

    uint256 private constant Q64 = 2 ** 64;
    uint256 private constant Q128 = 2 ** 128;
    uint256 private constant Q192 = 2 ** 192;

    /// @notice A price has no sqrt price inside the tick range.
    /// @param priceE8 The price, 1e8.
    error RangeMathPriceOutOfRange(uint256 priceE8);

    /// @notice A tick is outside `[MIN_TICK, MAX_TICK]`.
    /// @param tick The tick.
    error RangeMathTickOutOfRange(int24 tick);

    /// @notice A sqrt price is outside `[MIN_SQRT_PRICE, MAX_SQRT_PRICE)`.
    /// @param sqrtPriceX96 The sqrt price, Q64.96.
    error RangeMathSqrtPriceOutOfRange(uint160 sqrtPriceX96);

    /// @notice After rounding inward to the tick spacing, the band holds no full tick range.
    /// @param lower Lower edge, 1e8.
    /// @param upper Upper edge, 1e8.
    error RangeMathBandTooNarrow(uint256 lower, uint256 upper);

    /// @notice Average fill price of a range, `sqrt(lower * upper)`. Rounds up for a buy band and
    /// down for a sell band, so the result never favours Merc.
    /// @param lower Lower edge, 1e8.
    /// @param upper Upper edge, 1e8.
    /// @param isBuy True for the buy side.
    /// @return The average price, 1e8.
    function avgFill(
        uint256 lower,
        uint256 upper,
        bool isBuy
    ) internal pure returns (uint256) {
        uint256 product = FixedPoint.mul(lower, upper);
        return isBuy ? FixedPoint.isqrtUp(product) : FixedPoint.isqrt(product);
    }

    /// @notice Inward-rounded pool ticks for a band `[lower, upper]` in Merc price terms.
    /// @param lower Lower edge, 1e8 underlying per token.
    /// @param upper Upper edge, 1e8 underlying per token.
    /// @param tokenIsToken0 True if the quoted token is the pool's token0.
    /// @param spacing The pool's tick spacing.
    /// @return tickLower Lower pool tick, a multiple of `spacing`.
    /// @return tickUpper Upper pool tick, a multiple of `spacing`.
    function bandTicks(
        uint256 lower,
        uint256 upper,
        bool tokenIsToken0,
        int24 spacing
    ) internal pure returns (int24 tickLower, int24 tickUpper) {
        uint256 sqrtLow;
        uint256 sqrtHigh;
        // The Merc edge each pool bound comes from, for RangeMathPriceOutOfRange.
        uint256 lowEdge = tokenIsToken0 ? lower : upper;
        uint256 highEdge = tokenIsToken0 ? upper : lower;
        if (tokenIsToken0) {
            // Pool price is P: [lower, upper].
            sqrtLow = FixedPoint.isqrtUp(FixedPoint.mulDivUp(lower, Q192, FixedPoint.PRICE_SCALE));
            sqrtHigh = FixedPoint.isqrt(FixedPoint.mulDivDown(upper, Q192, FixedPoint.PRICE_SCALE));
        } else {
            // Pool price is 1 / P: [1 / upper, 1 / lower].
            sqrtLow = FixedPoint.isqrtUp(FixedPoint.mulDivUp(Q192, FixedPoint.PRICE_SCALE, upper));
            sqrtHigh = FixedPoint.isqrt(FixedPoint.mulDivDown(Q192, FixedPoint.PRICE_SCALE, lower));
        }
        tickLower = tickAtSqrtPrice(_toSqrtPrice(sqrtLow, lowEdge));
        if (sqrtPriceAtTick(tickLower) < sqrtLow) tickLower += 1;
        tickUpper = tickAtSqrtPrice(_toSqrtPrice(sqrtHigh, highEdge));
        tickLower = _ceilToSpacing(tickLower, spacing);
        tickUpper = _floorToSpacing(tickUpper, spacing);
        if (tickLower >= tickUpper) revert RangeMathBandTooNarrow(lower, upper);
    }

    /// @notice Merc price of a pool sqrt price: underlying per token, 1e8.
    /// @param sqrtPriceX96 The pool's sqrt price, Q64.96.
    /// @param tokenIsToken0 True if the quoted token is the pool's token0.
    /// @param roundUp Rounding direction.
    /// @return The price, 1e8.
    /// @dev Reverts with `FixedPointDivisionByZero` for a zero sqrt price when the token is token1.
    function poolPrice(
        uint160 sqrtPriceX96,
        bool tokenIsToken0,
        bool roundUp
    ) internal pure returns (uint256) {
        if (tokenIsToken0) return priceFromSqrtPrice(sqrtPriceX96, roundUp);
        // P = 1e8 * 2^192 / s^2, as two divisions in the same direction (exact for floor and ceil).
        uint256 numerator = FixedPoint.PRICE_SCALE * Q192;
        if (roundUp) {
            return
                FixedPoint.mulDivUp(
                    FixedPoint.mulDivUp(numerator, 1, sqrtPriceX96), 1, sqrtPriceX96
                );
        }
        return
            FixedPoint.mulDivDown(
                FixedPoint.mulDivDown(numerator, 1, sqrtPriceX96), 1, sqrtPriceX96
            );
    }

    /// @notice Pool price (token1 per token0) of a sqrt price, 1e8.
    /// @param sqrtPriceX96 The sqrt price, Q64.96.
    /// @param roundUp Rounding direction.
    /// @return The price, 1e8.
    function priceFromSqrtPrice(
        uint160 sqrtPriceX96,
        bool roundUp
    ) internal pure returns (uint256) {
        if (roundUp) {
            uint256 x128Up = FixedPoint.mulDivUp(sqrtPriceX96, sqrtPriceX96, Q64);
            return FixedPoint.mulDivUp(x128Up, FixedPoint.PRICE_SCALE, Q128);
        }
        uint256 x128 = FixedPoint.mulDivDown(sqrtPriceX96, sqrtPriceX96, Q64);
        return FixedPoint.mulDivDown(x128, FixedPoint.PRICE_SCALE, Q128);
    }

    /// @notice Sqrt price (Q64.96) of a pool price (token1 per token0, 1e8).
    /// @param priceE8 The pool price, 1e8.
    /// @param roundUp Rounding direction.
    /// @return The sqrt price.
    function sqrtPriceFromPrice(
        uint256 priceE8,
        bool roundUp
    ) internal pure returns (uint160) {
        uint256 s = roundUp
            ? FixedPoint.isqrtUp(FixedPoint.mulDivUp(priceE8, Q192, FixedPoint.PRICE_SCALE))
            : FixedPoint.isqrt(FixedPoint.mulDivDown(priceE8, Q192, FixedPoint.PRICE_SCALE));
        return _toSqrtPrice(s, priceE8);
    }

    /// @notice `sqrt(1.0001^tick) * 2^96`, rounded up. Bit-exact with Uniswap v3
    /// `TickMath.getSqrtRatioAtTick`. Each constant is `2^128 / sqrt(1.0001)^(2^i)`.
    /// @param tick The tick.
    /// @return The sqrt price, Q64.96.
    function sqrtPriceAtTick(
        int24 tick
    ) internal pure returns (uint160) {
        if (tick < MIN_TICK || tick > MAX_TICK) revert RangeMathTickOutOfRange(tick);
        // casting to 'uint256' is safe because the tick is range-checked and the sign is removed
        // forge-lint: disable-next-line(unsafe-typecast)
        uint256 a = tick < 0 ? uint256(-int256(tick)) : uint256(int256(tick));
        // The only division comes after every multiplication, as in Uniswap v3 TickMath.
        // slither-disable-start divide-before-multiply
        uint256 r = a & 0x1 != 0 ? 0xfffcb933bd6fad37aa2d162d1a594001 : Q128;
        if (a & 0x2 != 0) r = (r * 0xfff97272373d413259a46990580e213a) >> 128;
        if (a & 0x4 != 0) r = (r * 0xfff2e50f5f656932ef12357cf3c7fdcc) >> 128;
        if (a & 0x8 != 0) r = (r * 0xffe5caca7e10e4e61c3624eaa0941cd0) >> 128;
        if (a & 0x10 != 0) r = (r * 0xffcb9843d60f6159c9db58835c926644) >> 128;
        if (a & 0x20 != 0) r = (r * 0xff973b41fa98c081472e6896dfb254c0) >> 128;
        if (a & 0x40 != 0) r = (r * 0xff2ea16466c96a3843ec78b326b52861) >> 128;
        if (a & 0x80 != 0) r = (r * 0xfe5dee046a99a2a811c461f1969c3053) >> 128;
        if (a & 0x100 != 0) r = (r * 0xfcbe86c7900a88aedcffc83b479aa3a4) >> 128;
        if (a & 0x200 != 0) r = (r * 0xf987a7253ac413176f2b074cf7815e54) >> 128;
        if (a & 0x400 != 0) r = (r * 0xf3392b0822b70005940c7a398e4b70f3) >> 128;
        if (a & 0x800 != 0) r = (r * 0xe7159475a2c29b7443b29c7fa6e889d9) >> 128;
        if (a & 0x1000 != 0) r = (r * 0xd097f3bdfd2022b8845ad8f792aa5825) >> 128;
        if (a & 0x2000 != 0) r = (r * 0xa9f746462d870fdf8a65dc1f90e061e5) >> 128;
        if (a & 0x4000 != 0) r = (r * 0x70d869a156d2a1b890bb3df62baf32f7) >> 128;
        if (a & 0x8000 != 0) r = (r * 0x31be135f97d08fd981231505542fcfa6) >> 128;
        if (a & 0x10000 != 0) r = (r * 0x9aa508b5b7a84e1c677de54f3e99bc9) >> 128;
        if (a & 0x20000 != 0) r = (r * 0x5d6af8dedb81196699c329225ee604) >> 128;
        if (a & 0x40000 != 0) r = (r * 0x2216e584f5fa1ea926041bedfe98) >> 128;
        if (a & 0x80000 != 0) r = (r * 0x48a170391f7dc42444e8fa2) >> 128;
        if (tick > 0) r = type(uint256).max / r;
        // slither-disable-end divide-before-multiply
        // Q128.128 to Q64.96, rounded up.
        // casting to 'uint160' is safe because r < 2^192 for every tick in range
        // forge-lint: disable-next-line(unsafe-typecast)
        return uint160((r >> 32) + (r % (1 << 32) == 0 ? 0 : 1));
    }

    /// @notice Largest tick whose sqrt price is at or below `sqrtPriceX96` (binary search over
    /// `sqrtPriceAtTick`, about 21 steps). Same result as Uniswap v3 `getTickAtSqrtRatio`.
    /// @param sqrtPriceX96 The sqrt price, Q64.96.
    /// @return tick The tick.
    function tickAtSqrtPrice(
        uint160 sqrtPriceX96
    ) internal pure returns (int24 tick) {
        if (sqrtPriceX96 < MIN_SQRT_PRICE || sqrtPriceX96 >= MAX_SQRT_PRICE) {
            revert RangeMathSqrtPriceOutOfRange(sqrtPriceX96);
        }
        int24 low = MIN_TICK;
        int24 high = MAX_TICK; // sqrtPriceAtTick(low) <= s < sqrtPriceAtTick(high)
        while (high - low > 1) {
            // casting to 'int24' is safe because mid lies between two int24 values
            // forge-lint: disable-next-line(unsafe-typecast)
            int24 mid = int24((int256(low) + int256(high)) / 2);
            if (sqrtPriceAtTick(mid) <= sqrtPriceX96) low = mid;
            else high = mid;
        }
        return low;
    }

    /// @notice Narrows a root to uint160 inside the tick range.
    /// @param s The root.
    /// @param priceE8 The price it came from, for the error.
    /// @return The sqrt price.
    function _toSqrtPrice(
        uint256 s,
        uint256 priceE8
    ) private pure returns (uint160) {
        if (s < MIN_SQRT_PRICE || s >= MAX_SQRT_PRICE) revert RangeMathPriceOutOfRange(priceE8);
        // casting to 'uint160' is safe because s < MAX_SQRT_PRICE < 2^160
        // forge-lint: disable-next-line(unsafe-typecast)
        return uint160(s);
    }

    /// @notice Smallest multiple of `spacing` at or above `tick`.
    /// @param tick The tick.
    /// @param spacing The spacing, above zero.
    /// @return The aligned tick.
    function _ceilToSpacing(
        int24 tick,
        int24 spacing
    ) private pure returns (int24) {
        int24 rem = tick % spacing;
        if (rem == 0) return tick;
        return tick > 0 ? tick - rem + spacing : tick - rem;
    }

    /// @notice Largest multiple of `spacing` at or below `tick`.
    /// @param tick The tick.
    /// @param spacing The spacing, above zero.
    /// @return The aligned tick.
    function _floorToSpacing(
        int24 tick,
        int24 spacing
    ) private pure returns (int24) {
        int24 rem = tick % spacing;
        if (rem == 0) return tick;
        return tick > 0 ? tick - rem : tick - rem - spacing;
    }
}
