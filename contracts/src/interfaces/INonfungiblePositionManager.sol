// SPDX-License-Identifier: GPL-3.0-only
pragma solidity 0.8.30;

/// @title INonfungiblePositionManager
/// @author Merc
/// @notice SaucerSwap V2 position manager (mainnet 0.0.4053945). Uniswap v3 ABI.
/// @dev Positions are HTS NFTs of token 0.0.4054027 (SSV2-LP), so the owner must be associated
/// with that token. Selectors `mint` 0x88316456, `positions` 0x99fbab88,
/// `decreaseLiquidity` 0x0c49ccbe, `collect` 0xfc6f7865 and `burn` 0x42966c68 exist in the
/// mainnet bytecode. `multicall` is 0xac9650d8 and `refundETH` is 0x12210e8a. `mint` and
/// `increaseLiquidity` need an HBAR fee, or they revert with `MF` ([SaucerMintFee]).
interface INonfungiblePositionManager {
    /// @notice Arguments of `mint`.
    /// @param token0 The pool's token0.
    /// @param token1 The pool's token1.
    /// @param fee The pool's fee tier.
    /// @param tickLower Lower tick.
    /// @param tickUpper Upper tick.
    /// @param amount0Desired token0 to add.
    /// @param amount1Desired token1 to add.
    /// @param amount0Min Least token0 accepted.
    /// @param amount1Min Least token1 accepted.
    /// @param recipient Owner of the new position.
    /// @param deadline Unix time limit.
    struct MintParams {
        address token0;
        address token1;
        uint24 fee;
        int24 tickLower;
        int24 tickUpper;
        uint256 amount0Desired;
        uint256 amount1Desired;
        uint256 amount0Min;
        uint256 amount1Min;
        address recipient;
        uint256 deadline;
    }

    /// @notice Arguments of `decreaseLiquidity`.
    /// @param tokenId The position.
    /// @param liquidity Liquidity to remove.
    /// @param amount0Min Least token0 accepted.
    /// @param amount1Min Least token1 accepted.
    /// @param deadline Unix time limit.
    struct DecreaseLiquidityParams {
        uint256 tokenId;
        uint128 liquidity;
        uint256 amount0Min;
        uint256 amount1Min;
        uint256 deadline;
    }

    /// @notice Arguments of `collect`.
    /// @param tokenId The position.
    /// @param recipient Receiver of the tokens.
    /// @param amount0Max Most token0 to collect.
    /// @param amount1Max Most token1 to collect.
    struct CollectParams {
        uint256 tokenId;
        address recipient;
        uint128 amount0Max;
        uint128 amount1Max;
    }

    /// @notice Creates a position.
    /// @param params The arguments.
    /// @return tokenId The new position NFT serial.
    /// @return liquidity Liquidity added.
    /// @return amount0 token0 used.
    /// @return amount1 token1 used.
    function mint(
        MintParams calldata params
    )
        external
        payable
        returns (uint256 tokenId, uint128 liquidity, uint256 amount0, uint256 amount1);

    /// @notice The factory of the pool. It holds the HBAR mint fee (`mintFee()`, US tinycents).
    /// @return The factory address.
    function factory() external view returns (address);

    /// @notice Runs several calls on the position manager in one transaction. `msg.value` stays
    /// available to each call, so a mint fee can be sent once.
    /// @dev Reverts with the reason of the first failing call.
    /// @param data The encoded calls, such as `mint` then `refundETH`.
    /// @return results The return data of each call.
    function multicall(
        bytes[] calldata data
    ) external payable returns (bytes[] memory results);

    /// @notice Sends the manager's HBAR balance to the caller. Despite its name it works in HBAR.
    function refundETH() external payable;

    /// @notice Data of a position.
    /// @param tokenId The position.
    /// @return nonce Permit nonce.
    /// @return operator Approved operator.
    /// @return token0 Pool token0.
    /// @return token1 Pool token1.
    /// @return fee Pool fee tier.
    /// @return tickLower Lower tick.
    /// @return tickUpper Upper tick.
    /// @return liquidity Liquidity held.
    /// @return feeGrowthInside0LastX128 Fee checkpoint for token0.
    /// @return feeGrowthInside1LastX128 Fee checkpoint for token1.
    /// @return tokensOwed0 token0 ready to collect.
    /// @return tokensOwed1 token1 ready to collect.
    function positions(
        uint256 tokenId
    )
        external
        view
        returns (
            uint96 nonce,
            address operator,
            address token0,
            address token1,
            uint24 fee,
            int24 tickLower,
            int24 tickUpper,
            uint128 liquidity,
            uint256 feeGrowthInside0LastX128,
            uint256 feeGrowthInside1LastX128,
            uint128 tokensOwed0,
            uint128 tokensOwed1
        );

    /// @notice Removes liquidity; the tokens become owed to the position.
    /// @param params The arguments.
    /// @return amount0 token0 freed.
    /// @return amount1 token1 freed.
    function decreaseLiquidity(
        DecreaseLiquidityParams calldata params
    ) external payable returns (uint256 amount0, uint256 amount1);

    /// @notice Sends owed tokens and fees to `params.recipient`.
    /// @param params The arguments.
    /// @return amount0 token0 sent.
    /// @return amount1 token1 sent.
    function collect(
        CollectParams calldata params
    ) external payable returns (uint256 amount0, uint256 amount1);

    /// @notice Burns an empty position NFT.
    /// @param tokenId The position.
    function burn(
        uint256 tokenId
    ) external payable;
}
