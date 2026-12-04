// SPDX-License-Identifier: MIT
pragma solidity 0.8.30;

import {INonfungiblePositionManager as Npm} from "../interfaces/INonfungiblePositionManager.sol";
import {ISaucerV2Pool} from "../interfaces/ISaucerV2Pool.sol";
import {RangeMath} from "../libraries/RangeMath.sol";
import {IERC20} from "@openzeppelin/contracts/token/ERC20/IERC20.sol";
import {SafeERC20} from "@openzeppelin/contracts/token/ERC20/utils/SafeERC20.sol";

/// @title SaucerV2Adapter
/// @author Merc
/// @notice Places and removes single-sided SaucerSwap V2 bands for MercVault.
/// @dev External library, linked into MercVault and run with DELEGATECALL, so positions and
/// tokens stay in the vault. Holds no state. The pool and position manager come from the
/// guardian's token config, never from the agent. A buy band holds only the underlying and sits
/// below the rate; a sell band holds only the token and sits above it. Edges round inward
/// (`RangeMath.bandTicks`). Removal uses zero minimums: Hedera orders transactions by
/// consensus time and has no public mempool, so a removal cannot be sandwiched.
library SaucerV2Adapter {
    using SafeERC20 for IERC20;

    /// @notice `token` is not one of the pool's two tokens.
    /// @param pool The pool.
    /// @param token The token.
    error SaucerV2AdapterWrongPool(address pool, address token);

    /// @notice The position manager added no liquidity.
    /// @param positionId The position NFT serial.
    error SaucerV2AdapterEmptyPosition(uint256 positionId);

    /// @notice A position could not be removed.
    /// @param positionId The position NFT serial.
    error SaucerV2AdapterRemoveFailed(uint256 positionId);

    /// @notice Mints a single-sided position for a band.
    /// @param npm The position manager.
    /// @param pool The pool.
    /// @param token The quoted token (HBARX or xSAUCE).
    /// @param isBuy True for a buy band (holds the underlying).
    /// @param lower Lower edge, 1e8 underlying per token.
    /// @param upper Upper edge, 1e8 underlying per token.
    /// @param amount Input amount, base units of the input token.
    /// @return positionId The new position NFT serial.
    function placeBand(
        address npm,
        address pool,
        address token,
        bool isBuy,
        uint256 lower,
        uint256 upper,
        uint256 amount
    ) external returns (uint256 positionId) {
        ISaucerV2Pool p = ISaucerV2Pool(pool);
        address t0 = p.token0();
        address t1 = p.token1();
        bool tokenIs0 = t0 == token;
        if (!tokenIs0 && t1 != token) revert SaucerV2AdapterWrongPool(pool, token);
        (int24 tickLower, int24 tickUpper) =
            RangeMath.bandTicks(lower, upper, tokenIs0, p.tickSpacing());
        // A buy band puts in the underlying (the other token); a sell band puts in the token.
        bool inputIs0 = isBuy != tokenIs0;
        IERC20 input = IERC20(inputIs0 ? t0 : t1);
        input.forceApprove(npm, amount);
        uint128 liquidity;
        // The amounts used are not needed: a single-sided range takes exactly the input.
        // slither-disable-next-line unused-return
        (positionId, liquidity,,) = Npm(npm)
            .mint(
                Npm.MintParams({
                    token0: t0,
                    token1: t1,
                    fee: p.fee(),
                    tickLower: tickLower,
                    tickUpper: tickUpper,
                    amount0Desired: inputIs0 ? amount : 0,
                    amount1Desired: inputIs0 ? 0 : amount,
                    amount0Min: 0,
                    amount1Min: 0,
                    recipient: address(this),
                    deadline: block.timestamp
                })
            );
        // Exact check on mint's own return value, not on a balance an attacker can move.
        // slither-disable-next-line incorrect-equality
        if (liquidity == 0) revert SaucerV2AdapterEmptyPosition(positionId);
        input.forceApprove(npm, 0);
    }

    /// @notice Removes a position and collects its tokens into the vault; reverts on failure.
    /// @param npm The position manager.
    /// @param positionId The position NFT serial.
    function removeBand(
        address npm,
        uint256 positionId
    ) external {
        if (!_remove(npm, positionId)) revert SaucerV2AdapterRemoveFailed(positionId);
    }

    /// @notice Same as `removeBand`, but returns false instead of reverting. Safety paths use it
    /// so a broken position manager cannot block a pull.
    /// @param npm The position manager.
    /// @param positionId The position NFT serial.
    /// @return ok True if the position is gone.
    function tryRemoveBand(
        address npm,
        uint256 positionId
    ) external returns (bool ok) {
        return _remove(npm, positionId);
    }

    /// @notice Whether `pool` pairs exactly `token` and `underlying`.
    /// @param pool The pool.
    /// @param token The quoted token.
    /// @param underlying The underlying.
    /// @return True if the pair matches in either order.
    function matchesPool(
        address pool,
        address token,
        address underlying
    ) external view returns (bool) {
        (bool ok0, address t0) = _readAddress(pool, abi.encodeCall(ISaucerV2Pool.token0, ()));
        (bool ok1, address t1) = _readAddress(pool, abi.encodeCall(ISaucerV2Pool.token1, ()));
        if (!ok0 || !ok1) return false;
        return (t0 == token && t1 == underlying) || (t0 == underlying && t1 == token);
    }

    /// @notice Spot pool price of `token` in Merc terms, rounded down. Never reverts.
    /// @param pool The pool.
    /// @param token The quoted token.
    /// @return ok True if the reads worked.
    /// @return priceE8 Underlying per token, 1e8.
    function tryPoolPrice(
        address pool,
        address token
    ) external view returns (bool ok, uint256 priceE8) {
        (bool ok0, address t0) = _readAddress(pool, abi.encodeCall(ISaucerV2Pool.token0, ()));
        bytes memory ret;
        (ok, ret) = pool.staticcall(abi.encodeCall(ISaucerV2Pool.slot0, ()));
        if (!ok0 || !ok || ret.length < 32) return (false, 0);
        uint160 sqrtPriceX96 = abi.decode(ret, (uint160));
        if (sqrtPriceX96 < RangeMath.MIN_SQRT_PRICE || sqrtPriceX96 >= RangeMath.MAX_SQRT_PRICE) {
            return (false, 0);
        }
        return (true, RangeMath.poolPrice(sqrtPriceX96, t0 == token, false));
    }

    /// @notice Decreases all liquidity, collects and burns. Never reverts on a failed call.
    /// @param npm The position manager.
    /// @param positionId The position NFT serial.
    /// @return True if every step worked.
    function _remove(
        address npm,
        uint256 positionId
    ) private returns (bool) {
        (bool ok, bytes memory ret) = npm.staticcall(abi.encodeCall(Npm.positions, (positionId)));
        if (!ok || ret.length < 384) return false;
        (,,,,,,, uint128 liquidity,,,,) = abi.decode(
            ret,
            (
                uint96,
                address,
                address,
                address,
                uint24,
                int24,
                int24,
                uint128,
                uint256,
                uint256,
                uint128,
                uint128
            )
        );
        if (liquidity != 0) {
            (ok,) = npm.call(
                abi.encodeCall(
                    Npm.decreaseLiquidity,
                    (Npm.DecreaseLiquidityParams(positionId, liquidity, 0, 0, block.timestamp))
                )
            );
            if (!ok) return false;
        }
        (ok,) = npm.call(
            abi.encodeCall(
                Npm.collect,
                (Npm.CollectParams(positionId, address(this), type(uint128).max, type(uint128).max))
            )
        );
        if (!ok) return false;
        (ok,) = npm.call(abi.encodeCall(Npm.burn, (positionId)));
        return ok;
    }

    /// @notice Static call that returns one address.
    /// @param target The contract.
    /// @param data The call data.
    /// @return ok True if the call worked.
    /// @return value The address.
    function _readAddress(
        address target,
        bytes memory data
    ) private view returns (bool ok, address value) {
        bytes memory ret;
        (ok, ret) = target.staticcall(data);
        if (!ok || ret.length < 32) return (false, address(0));
        return (true, abi.decode(ret, (address)));
    }
}
