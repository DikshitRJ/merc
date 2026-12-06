// SPDX-License-Identifier: GPL-3.0-only
pragma solidity 0.8.30;

/// @title ISaucerV2Pool
/// @author Merc
/// @notice A SaucerSwap V2 pool (Uniswap v3 style). Only the reads MercVault uses.
interface ISaucerV2Pool {
    /// @notice The pool's first token (lower address).
    /// @return token The token.
    function token0() external view returns (address token);

    /// @notice The pool's second token.
    /// @return token The token.
    function token1() external view returns (address token);

    /// @notice The fee tier in hundredths of a basis point (1500 = 0.15%).
    /// @return fee The fee.
    function fee() external view returns (uint24 fee);

    /// @notice Ticks a position edge must be a multiple of.
    /// @return spacing The spacing.
    function tickSpacing() external view returns (int24 spacing);

    /// @notice Current pool state.
    /// @return sqrtPriceX96 sqrt(token1 per token0) as Q64.96.
    /// @return tick The current tick.
    /// @return observationIndex Latest oracle observation.
    /// @return observationCardinality Oracle slots in use.
    /// @return observationCardinalityNext Oracle slots to grow to.
    /// @return feeProtocol Protocol fee setting.
    /// @return unlocked Reentrancy flag.
    function slot0()
        external
        view
        returns (
            uint160 sqrtPriceX96,
            int24 tick,
            uint16 observationIndex,
            uint16 observationCardinality,
            uint16 observationCardinalityNext,
            uint8 feeProtocol,
            bool unlocked
        );

    /// @notice Cumulative ticks at `secondsAgos` seconds before now (Uniswap v3 oracle).
    /// @param secondsAgos Offsets in seconds from now.
    /// @return tickCumulatives Cumulative tick at each offset.
    /// @return secondsPerLiquidityCumulativeX128s Cumulative seconds per liquidity (unused).
    function observe(
        uint32[] calldata secondsAgos
    )
        external
        view
        returns (
            int56[] memory tickCumulatives,
            uint160[] memory secondsPerLiquidityCumulativeX128s
        );
}
