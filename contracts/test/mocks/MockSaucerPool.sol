// SPDX-License-Identifier: GPL-3.0-only
pragma solidity 0.8.30;

import {RangeMath} from "src/libraries/RangeMath.sol";

/// @title MockSaucerPool
/// @notice SaucerSwap V2 pool stand-in with a settable sqrt price. `slot0` reports the tick of that
/// price, like a real pool.
contract MockSaucerPool {
    address public token0;
    address public token1;
    uint24 public fee;
    int24 public tickSpacing;
    uint160 internal _sqrtPriceX96;
    int24 public twapTick;
    bool public oracleFails;

    function setTwapTick(
        int24 tick
    ) external {
        twapTick = tick;
    }

    function setOracleFails(
        bool f
    ) external {
        oracleFails = f;
    }

    /// Constant-tick oracle: the mean tick over any window is `twapTick`.
    function observe(
        uint32[] calldata secondsAgos
    ) external view returns (int56[] memory cum, uint160[] memory spl) {
        require(!oracleFails, "oracle");
        cum = new int56[](secondsAgos.length);
        spl = new uint160[](secondsAgos.length);
        for (uint256 i = 0; i < secondsAgos.length; ++i) {
            cum[i] =
                int56(twapTick) * (int56(uint56(secondsAgos[0])) - int56(uint56(secondsAgos[i])));
        }
    }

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
        int24 tick = _sqrtPriceX96 == 0 ? int24(0) : RangeMath.tickAtSqrtPrice(_sqrtPriceX96);
        return (_sqrtPriceX96, tick, 0, 1, 1, 0, true);
    }
}
