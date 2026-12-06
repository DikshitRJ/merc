// SPDX-License-Identifier: GPL-3.0-only
pragma solidity 0.8.30;

import {Test} from "forge-std/Test.sol";
import {FixedPoint} from "src/libraries/FixedPoint.sol";

/// @title FixedPointTest
/// @notice Rounding direction and error behaviour of FixedPoint.
contract FixedPointTest is Test {
    function testFuzz_mulDivRoundsAgainstMerc(
        uint128 x,
        uint128 y,
        uint128 d
    ) external pure {
        vm.assume(d > 0);
        uint256 down = FixedPoint.mulDivDown(x, y, d);
        uint256 up = FixedPoint.mulDivUp(x, y, d);
        uint256 product = uint256(x) * y;
        assertLe(down * d, product);
        assertGe(up * d, product);
        assertLe(up - down, 1);
        if (product % d == 0) assertEq(up, down);
    }

    function test_mulDivKeepsFullPrecision() external pure {
        // x * y does not fit in 256 bits, but the result does.
        uint256 x = type(uint256).max / 3;
        assertEq(FixedPoint.mulDivDown(x, 6, 2), x * 3);
    }

    function test_divisionByZeroReverts() external {
        vm.expectRevert(FixedPoint.FixedPointDivisionByZero.selector);
        this.mulDivUpExt(1, 1, 0);
    }

    function test_isqrtExactSquares() external pure {
        assertEq(FixedPoint.isqrt(0), 0);
        assertEq(FixedPoint.isqrtUp(0), 0);
        assertEq(FixedPoint.isqrt(16), 4);
        assertEq(FixedPoint.isqrtUp(17), 5);
        assertEq(FixedPoint.isqrt(type(uint256).max), type(uint128).max);
    }

    function mulDivUpExt(
        uint256 x,
        uint256 y,
        uint256 d
    ) external pure returns (uint256) {
        return FixedPoint.mulDivUp(x, y, d);
    }
}
