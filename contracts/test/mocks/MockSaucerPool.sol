// SPDX-License-Identifier: MIT
pragma solidity 0.8.30;

/// @title MockSaucerPool
/// @notice SaucerSwap V2 pool stand-in with a settable sqrt price.
contract MockSaucerPool {
    address public token0;
    address public token1;
    uint24 public fee;
    int24 public tickSpacing;
    uint160 internal _sqrtPriceX96;

    /// Tokens are taken in the given order so tests can pick the orientation.
    constructor(
        address token0_,
        address token1_,
        uint24 fee_,
        int24 spacing
    ) {
        (token0, token1) = (token0_, token1_);
        fee = fee_;
        tickSpacing = spacing;
    }

    function setSqrtPrice(
        uint160 s
    ) external {
        _sqrtPriceX96 = s;
    }

    function slot0() external view returns (uint160, int24, uint16, uint16, uint16, uint8, bool) {
        return (_sqrtPriceX96, 0, 0, 1, 1, 0, true);
    }
}
