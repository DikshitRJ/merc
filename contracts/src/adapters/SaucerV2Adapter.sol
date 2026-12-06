// SPDX-License-Identifier: GPL-3.0-only
pragma solidity 0.8.30;

import {INonfungiblePositionManager as Npm} from "../interfaces/INonfungiblePositionManager.sol";
import {ISaucerV2Pool} from "../interfaces/ISaucerV2Pool.sol";
import {Nav} from "../libraries/Nav.sol";
import {RangeMath} from "../libraries/RangeMath.sol";
import {SaucerMintFee} from "../libraries/SaucerMintFee.sol";
import {IERC20} from "@openzeppelin/contracts/token/ERC20/IERC20.sol";
import {SafeERC20} from "@openzeppelin/contracts/token/ERC20/utils/SafeERC20.sol";

/// @title SaucerV2Adapter
/// @author Merc
/// @notice Places and removes single-sided SaucerSwap V2 bands for MercVault.
/// @dev External library, linked into MercVault and run with DELEGATECALL, so positions and
/// tokens stay in the vault. Holds no state. The pool and position manager come from the
/// guardian's token config, never from the agent. Every mint pays an HBAR fee (`SaucerMintFee`),
/// sent with `multicall([mint, refundETH])`, so the vault must hold native HBAR. A buy band holds
/// only the underlying and sits below the rate; a sell band holds only the token and sits above it.
/// Edges round inward (`RangeMath.bandTicks`). Removal uses zero minimums: Hedera orders
/// transactions by consensus time and has no public mempool, so a removal cannot be sandwiched.
library SaucerV2Adapter {
    using SafeERC20 for IERC20;

    /// @notice `token` is not one of the pool's two tokens.
    /// @param pool The pool.
    /// @param token The token.
    error SaucerV2AdapterWrongPool(address pool, address token);

    /// @notice The band is not on one side of the pool price, so a one-sided deposit has no
    /// liquidity.
    /// @dev A deposit of token1 only needs `tickUpper <= tick`. A deposit of token0 only needs
    /// `tick < tickLower`. The agent caps the band at the pool price, so this is a second line.
    /// @param pool The pool.
    /// @param tick The pool's current tick.
    /// @param tickLower The band's lower tick.
    /// @param tickUpper The band's upper tick.
    error SaucerV2AdapterBandCrossesPrice(
        address pool, int24 tick, int24 tickLower, int24 tickUpper
    );

    /// @notice The vault holds less HBAR than a mint needs for its fee.
    /// @param needed The fee plus margin, in tinybars.
    /// @param balance The vault's HBAR balance, in tinybars.
    error SaucerV2AdapterNoHbarForFee(uint256 needed, uint256 balance);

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
        _requireOneSide(pool, inputIs0, tickLower, tickUpper);
        IERC20 input = IERC20(inputIs0 ? t0 : t1);
        input.forceApprove(npm, amount);
        // Every mint pays an HBAR fee, or the position manager reverts with "MF".
        uint256 fee = SaucerMintFee.quote(npm);
        if (address(this).balance < fee) {
            revert SaucerV2AdapterNoHbarForFee(fee, address(this).balance);
        }
        uint128 liquidity;
        (positionId, liquidity) = _mintWithFee(
            npm,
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
            }),
            fee
        );
        // Exact check on mint's own return value, not on a balance an attacker can move.
        // slither-disable-next-line incorrect-equality
        if (liquidity == 0) revert SaucerV2AdapterEmptyPosition(positionId);
        input.forceApprove(npm, 0);
    }

    /// @notice Calls `multicall([mint, refundETH])` with `fee` HBAR, so the excess comes back.
    /// @dev `refundETH` sends the position manager's whole HBAR balance to the caller (the vault,
    /// which accepts it in `receive`). A failed mint reverts with the reason of the position
    /// manager.
    /// @param npm The position manager.
    /// @param params The mint arguments.
    /// @param fee HBAR to send, in tinybars: the mint fee plus the margin.
    /// @return positionId The new position NFT serial.
    /// @return liquidity The liquidity added.
    function _mintWithFee(
        address npm,
        Npm.MintParams memory params,
        uint256 fee
    ) private returns (uint256 positionId, uint128 liquidity) {
        bytes[] memory calls = new bytes[](2);
        calls[0] = abi.encodeCall(Npm.mint, (params));
        calls[1] = abi.encodeCall(Npm.refundETH, ());
        // The position manager is the guardian's configured address, never the agent's input.
        // slither-disable-next-line arbitrary-send-eth
        bytes[] memory results = Npm(npm).multicall{value: fee}(calls);
        // The amounts used are not needed: a single-sided range takes exactly the input.
        (positionId, liquidity,,) = abi.decode(results[0], (uint256, uint128, uint256, uint256));
    }

    /// @notice Reverts unless a one-sided deposit into `[tickLower, tickUpper)` gets liquidity.
    /// @dev Uniswap v3 rule: token0 only works when the tick is below the range, token1 only when
    /// the tick is at or above the upper tick. Reads the tick from the pool's `slot0`.
    /// @param pool The pool.
    /// @param inputIs0 True when the deposit is token0.
    /// @param tickLower The band's lower tick.
    /// @param tickUpper The band's upper tick.
    function _requireOneSide(
        address pool,
        bool inputIs0,
        int24 tickLower,
        int24 tickUpper
    ) private view {
        // Only the tick is needed from slot0.
        // slither-disable-next-line unused-return
        (, int24 tick,,,,,) = ISaucerV2Pool(pool).slot0();
        bool ok = inputIs0 ? tick < tickLower : tickUpper <= tick;
        if (!ok) revert SaucerV2AdapterBandCrossesPrice(pool, tick, tickLower, tickUpper);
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

    /// @notice Time-weighted average pool price of `token` over `window` seconds. Never reverts.
    /// @dev Uses the pool's tick oracle (`observe`): the mean tick is rounded toward negative
    /// infinity, then converted to a price. The raw price is in base units of the other token per
    /// base unit of `token`, so decimals are not applied.
    /// @param pool The pool.
    /// @param token The quoted token, one of the pool's two tokens.
    /// @param window Averaging window in seconds, not zero.
    /// @return ok True if the pool answered and `token` is one of its tokens.
    /// @return priceE8 Other-token base units per base unit of `token`, 1e8, rounded down.
    function tryTwapPrice(
        address pool,
        address token,
        uint32 window
    ) external view returns (bool ok, uint256 priceE8) {
        (bool ok0, address t0) = _readAddress(pool, abi.encodeCall(ISaucerV2Pool.token0, ()));
        (bool ok1, address t1) = _readAddress(pool, abi.encodeCall(ISaucerV2Pool.token1, ()));
        if (!ok0 || !ok1 || window == 0 || (token != t0 && token != t1)) return (false, 0);
        uint32[] memory ago = new uint32[](2);
        ago[0] = window;
        bytes memory ret;
        (ok, ret) = pool.staticcall(abi.encodeCall(ISaucerV2Pool.observe, (ago)));
        if (!ok || ret.length < 128) return (false, 0);
        (int56[] memory cum,) = abi.decode(ret, (int56[], uint160[]));
        if (cum.length != 2) return (false, 0);
        int256 delta = int256(cum[1]) - int256(cum[0]);
        int256 mean = delta / int256(uint256(window));
        if (delta < 0 && delta % int256(uint256(window)) != 0) --mean;
        if (mean < RangeMath.MIN_TICK || mean > RangeMath.MAX_TICK) return (false, 0);
        // casting to 'int24' is safe because the mean is range-checked above
        // forge-lint: disable-next-line(unsafe-typecast)
        uint160 sqrtPrice = RangeMath.sqrtPriceAtTick(int24(mean));
        if (sqrtPrice < RangeMath.MIN_SQRT_PRICE) return (false, 0);
        return (true, RangeMath.poolPrice(sqrtPrice, t0 == token, false));
    }

    /// @notice What a position holds now: liquidity at the pool's spot price, plus owed fees.
    /// @dev The split between the two tokens follows the spot price, so a trade can move it.
    /// The caller values the token at its redemption value, so a trade against the band
    /// can only raise the total (the band sells above and buys below that value). Never reverts.
    /// @param npm The position manager.
    /// @param pool The pool of the band.
    /// @param positionId The position NFT serial.
    /// @return ok True if both reads worked.
    /// @return token0 The pool's token0.
    /// @return amount0 Token0 base units.
    /// @return amount1 Token1 base units.
    function tryPositionAmounts(
        address npm,
        address pool,
        uint256 positionId
    ) external view returns (bool ok, address token0, uint256 amount0, uint256 amount1) {
        bytes memory ret;
        (ok, ret) = npm.staticcall(abi.encodeCall(Npm.positions, (positionId)));
        if (!ok || ret.length < 384) return (false, address(0), 0, 0);
        int24 lower;
        int24 upper;
        uint128 liquidity;
        uint128 owed0;
        uint128 owed1;
        (,, token0,,, lower, upper, liquidity,,, owed0, owed1) = abi.decode(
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
        (ok, ret) = pool.staticcall(abi.encodeCall(ISaucerV2Pool.slot0, ()));
        if (!ok || ret.length < 32) return (false, address(0), 0, 0);
        uint160 sqrtPrice = abi.decode(ret, (uint160));
        if (sqrtPrice < RangeMath.MIN_SQRT_PRICE || sqrtPrice >= RangeMath.MAX_SQRT_PRICE) {
            return (false, address(0), 0, 0);
        }
        (amount0, amount1) = Nav.positionAmounts(sqrtPrice, lower, upper, liquidity);
        amount0 += owed0;
        amount1 += owed1;
    }

    /// @notice Collects the fees a position earned into the vault and keeps the position open.
    /// @dev Never reverts. The position manager updates the owed fees before it pays.
    /// @param npm The position manager.
    /// @param positionId The position NFT serial.
    /// @return ok True if the collect worked.
    /// @return token0 The pool's token0.
    /// @return amount0 Token0 base units collected.
    /// @return amount1 Token1 base units collected.
    function tryCollectFees(
        address npm,
        uint256 positionId
    ) external returns (bool ok, address token0, uint256 amount0, uint256 amount1) {
        bytes memory ret;
        (ok, ret) = npm.staticcall(abi.encodeCall(Npm.positions, (positionId)));
        if (!ok || ret.length < 384) return (false, address(0), 0, 0);
        (,, token0,,,,,,,,,) = abi.decode(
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
        (ok, ret) = npm.call(
            abi.encodeCall(
                Npm.collect,
                (Npm.CollectParams(positionId, address(this), type(uint128).max, type(uint128).max))
            )
        );
        if (!ok || ret.length < 64) return (false, address(0), 0, 0);
        (amount0, amount1) = abi.decode(ret, (uint256, uint256));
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
