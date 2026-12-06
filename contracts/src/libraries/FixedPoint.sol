// SPDX-License-Identifier: GPL-3.0-only
pragma solidity 0.8.30;

import {Math} from "@openzeppelin/contracts/utils/math/Math.sol";

/// @title FixedPoint
/// @author Merc
/// @notice Checked integer math for 1e8 prices, basis points and parts per million.
/// @dev Every division names its rounding direction. Callers pick the direction that goes
/// against Merc (docs/TOOLS.md section 1). Overflow reverts with `FixedPointOverflow`; nothing
/// wraps. Products use 512-bit intermediates, so `x * y` may exceed 256 bits when the result
/// fits. Matches `merc-math` in the agent.
library FixedPoint {
    /// @notice Scale of every price: 1.0 is `1e8`.
    uint256 internal constant PRICE_SCALE = 1e8;
    /// @notice Basis points in 1.0.
    uint256 internal constant BPS = 10_000;
    /// @notice Parts per million in 1.0.
    uint256 internal constant PPM = 1_000_000;

    /// @notice A result does not fit in 256 bits.
    error FixedPointOverflow();

    /// @notice A division by zero was requested.
    error FixedPointDivisionByZero();

    /// @notice A decimal literal has more digits than a 1e8 price can hold.
    /// @param digits The literal without its decimal point.
    /// @param decimals The number of decimals in the literal.
    error FixedPointPrecisionLoss(uint256 digits, uint256 decimals);

    /// @notice Builds a 1e8 price from a decimal literal: `price(12_775, 4)` is 1.2775, which is
    /// `127_750_000`. Reverts if the literal has digits below 1e-8.
    /// @param digits The literal without its decimal point.
    /// @param decimals Digits after the decimal point.
    /// @return The price at 1e8 scale.
    function price(
        uint256 digits,
        uint256 decimals
    ) internal pure returns (uint256) {
        if (decimals > 38) revert FixedPointPrecisionLoss(digits, decimals);
        if (decimals <= 8) return mul(digits, 10 ** (8 - decimals));
        uint256 factor = 10 ** (decimals - 8);
        if (digits % factor != 0) revert FixedPointPrecisionLoss(digits, decimals);
        return digits / factor;
    }

    /// @notice `x * y` with an overflow check.
    /// @param x First factor.
    /// @param y Second factor.
    /// @return The product.
    function mul(
        uint256 x,
        uint256 y
    ) internal pure returns (uint256) {
        (bool ok, uint256 z) = Math.tryMul(x, y);
        if (!ok) revert FixedPointOverflow();
        return z;
    }

    /// @notice `floor(x * y / d)` with full precision.
    /// @param x First factor.
    /// @param y Second factor.
    /// @param d Divisor, not zero.
    /// @return The quotient, rounded down.
    function mulDivDown(
        uint256 x,
        uint256 y,
        uint256 d
    ) internal pure returns (uint256) {
        _checkMulDiv(x, y, d);
        return Math.mulDiv(x, y, d);
    }

    /// @notice `ceil(x * y / d)` with full precision.
    /// @param x First factor.
    /// @param y Second factor.
    /// @param d Divisor, not zero.
    /// @return The quotient, rounded up.
    function mulDivUp(
        uint256 x,
        uint256 y,
        uint256 d
    ) internal pure returns (uint256) {
        _checkMulDiv(x, y, d);
        uint256 z = Math.mulDiv(x, y, d);
        if (mulmod(x, y, d) == 0) return z;
        if (z == type(uint256).max) revert FixedPointOverflow();
        return z + 1;
    }

    /// @notice Integer square root, rounded down: `r * r <= n < (r + 1) * (r + 1)`.
    /// @param n The radicand.
    /// @return The root.
    function isqrt(
        uint256 n
    ) internal pure returns (uint256) {
        return Math.sqrt(n);
    }

    /// @notice Integer square root, rounded up: `isqrt(n)` plus 1 when the root is not exact.
    /// @param n The radicand.
    /// @return The root.
    function isqrtUp(
        uint256 n
    ) internal pure returns (uint256) {
        return Math.sqrt(n, Math.Rounding.Ceil);
    }

    /// @notice Reverts if `d` is zero or the quotient `x * y / d` needs more than 256 bits.
    /// @param x First factor.
    /// @param y Second factor.
    /// @param d Divisor.
    function _checkMulDiv(
        uint256 x,
        uint256 y,
        uint256 d
    ) private pure {
        if (d == 0) revert FixedPointDivisionByZero();
        // Only the high word matters: the quotient fits iff high < d.
        // slither-disable-next-line unused-return
        (uint256 high,) = Math.mul512(x, y);
        if (high >= d) revert FixedPointOverflow();
    }
}
