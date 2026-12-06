// SPDX-License-Identifier: GPL-3.0-only
pragma solidity 0.8.30;

/// @title IWhbar
/// @author Merc
/// @notice The WHBAR contract (testnet 0.0.15057): wraps native HBAR into the WHBAR token.
interface IWhbar {
    /// @notice Wraps the HBAR sent with the call and mints WHBAR to the caller.
    function deposit() external payable;
}

/// @title IV2Factory
/// @author Merc
/// @notice The part of the SaucerSwap V2 factory that the testnet scripts read.
interface IV2Factory {
    /// @notice The pool of two tokens and a fee tier, or zero.
    /// @param tokenA One token.
    /// @param tokenB The other token.
    /// @param fee Fee tier in hundredths of a bip.
    /// @return pool The pool address.
    function getPool(
        address tokenA,
        address tokenB,
        uint24 fee
    ) external view returns (address pool);
}

/// @title IV2PoolInitializer
/// @author Merc
/// @notice The pool creation and refund calls of the SaucerSwap V2 position manager (the
/// Uniswap V3 `PoolInitializer` and `PeripheryPayments` parts). Both take the HBAR fee as value.
interface IV2PoolInitializer {
    /// @notice Creates and initializes a pool when it does not exist yet.
    /// @param token0 The lower token address.
    /// @param token1 The higher token address.
    /// @param fee Fee tier.
    /// @param sqrtPriceX96 Start price as a Q64.96 square root of token1 per token0.
    /// @return pool The pool.
    function createAndInitializePoolIfNecessary(
        address token0,
        address token1,
        uint24 fee,
        uint160 sqrtPriceX96
    ) external payable returns (address pool);

    /// @notice Sends back the HBAR of the call that the position manager did not use.
    function refundETH() external payable;
}

/// @title ISwapRouterV2
/// @author Merc
/// @notice The single-hop swap of the SaucerSwap V2 router (Uniswap V3 layout, with a deadline).
interface ISwapRouterV2 {
    /// @notice Parameters of `exactInputSingle`.
    /// @param tokenIn The token sold.
    /// @param tokenOut The token bought.
    /// @param fee Fee tier of the pool.
    /// @param recipient Who gets `tokenOut`.
    /// @param deadline Unix seconds after which the swap reverts.
    /// @param amountIn Amount of `tokenIn`.
    /// @param amountOutMinimum Least `tokenOut` to accept.
    /// @param sqrtPriceLimitX96 Price limit, 0 for none.
    struct ExactInputSingleParams {
        address tokenIn;
        address tokenOut;
        uint24 fee;
        address recipient;
        uint256 deadline;
        uint256 amountIn;
        uint256 amountOutMinimum;
        uint160 sqrtPriceLimitX96;
    }

    /// @notice Swaps `amountIn` of one token for as much as possible of another.
    /// @param params The swap parameters.
    /// @return amountOut The amount received.
    function exactInputSingle(
        ExactInputSingleParams calldata params
    ) external payable returns (uint256 amountOut);
}
