// SPDX-License-Identifier: MIT
pragma solidity 0.8.30;

import {IERC20} from "@openzeppelin/contracts/token/ERC20/IERC20.sol";
import {INonfungiblePositionManager as Npm} from "src/interfaces/INonfungiblePositionManager.sol";
import {FixedPoint} from "src/libraries/FixedPoint.sol";
import {RangeMath} from "src/libraries/RangeMath.sol";

/// @title MockPositionManager
/// @notice Position manager stand-in. Liquidity equals the amount put in; removal returns it.
contract MockPositionManager {
    struct Position {
        address owner;
        address token0;
        address token1;
        int24 tickLower;
        int24 tickUpper;
        uint128 liquidity;
        uint256 amount0;
        uint256 amount1;
        bool burned;
    }

    mapping(uint256 id => Position) public pos;
    mapping(uint256 id => uint128) public owed0Of;
    mapping(uint256 id => uint128) public owed1Of;
    uint256 public nextId;
    bool public failing;
    bool public emptyMints;
    Npm.MintParams internal _lastMint;

    /// Test helper: the position earned fees. Mint the tokens to this contract first.
    function accrueFees(
        uint256 id,
        uint128 owed0,
        uint128 owed1
    ) external {
        owed0Of[id] += owed0;
        owed1Of[id] += owed1;
    }

    /// Uniswap v3 `LiquidityAmounts` for a single-sided range, so the vault's position math
    /// reads back what was put in.
    function _liquidityFor(
        Npm.MintParams calldata p
    ) internal pure returns (uint128) {
        uint256 a = RangeMath.sqrtPriceAtTick(p.tickLower);
        uint256 b = RangeMath.sqrtPriceAtTick(p.tickUpper);
        if (p.amount0Desired > 0) {
            uint256 mid = FixedPoint.mulDivDown(a, b, 2 ** 96);
            return uint128(FixedPoint.mulDivDown(p.amount0Desired, mid, b - a));
        }
        return uint128(FixedPoint.mulDivDown(p.amount1Desired, 2 ** 96, b - a));
    }

    function setFailing(
        bool f
    ) external {
        failing = f;
    }

    function setEmptyMints(
        bool e
    ) external {
        emptyMints = e;
    }

    function lastMint() external view returns (Npm.MintParams memory) {
        return _lastMint;
    }

    function mint(
        Npm.MintParams calldata p
    ) external payable returns (uint256 id, uint128 liquidity, uint256, uint256) {
        require(!failing, "failing");
        require(p.tickLower < p.tickUpper, "ticks");
        require((p.amount0Desired == 0) != (p.amount1Desired == 0), "single-sided");
        if (p.amount0Desired > 0) {
            IERC20(p.token0).transferFrom(msg.sender, address(this), p.amount0Desired);
        }
        if (p.amount1Desired > 0) {
            IERC20(p.token1).transferFrom(msg.sender, address(this), p.amount1Desired);
        }
        id = ++nextId;
        liquidity = emptyMints ? 0 : _liquidityFor(p);
        pos[id] = Position(
            p.recipient,
            p.token0,
            p.token1,
            p.tickLower,
            p.tickUpper,
            liquidity,
            p.amount0Desired,
            p.amount1Desired,
            false
        );
        _lastMint = p;
        return (id, liquidity, p.amount0Desired, p.amount1Desired);
    }

    function positions(
        uint256 id
    )
        external
        view
        returns (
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
    {
        Position storage p = pos[id];
        require(p.owner != address(0), "no position");
        return (
            0,
            address(0),
            p.token0,
            p.token1,
            0,
            p.tickLower,
            p.tickUpper,
            p.liquidity,
            0,
            0,
            owed0Of[id],
            owed1Of[id]
        );
    }

    function decreaseLiquidity(
        Npm.DecreaseLiquidityParams calldata p
    ) external payable returns (uint256, uint256) {
        require(!failing, "failing");
        require(pos[p.tokenId].owner == msg.sender, "owner");
        pos[p.tokenId].liquidity -= p.liquidity;
        return (0, 0);
    }

    function collect(
        Npm.CollectParams calldata p
    ) external payable returns (uint256 a0, uint256 a1) {
        Position storage q = pos[p.tokenId];
        require(q.owner == msg.sender, "collect");
        // An open position pays only its fees. A closed one pays what it held, too.
        (a0, a1) = (owed0Of[p.tokenId], owed1Of[p.tokenId]);
        owed0Of[p.tokenId] = 0;
        owed1Of[p.tokenId] = 0;
        if (q.liquidity == 0) {
            a0 += q.amount0;
            a1 += q.amount1;
            q.amount0 = 0;
            q.amount1 = 0;
        }
        if (a0 > 0) IERC20(q.token0).transfer(p.recipient, a0);
        if (a1 > 0) IERC20(q.token1).transfer(p.recipient, a1);
    }

    function burn(
        uint256 id
    ) external payable {
        Position storage q = pos[id];
        require(
            q.owner == msg.sender && q.liquidity == 0 && q.amount0 == 0 && q.amount1 == 0
                && owed0Of[id] == 0 && owed1Of[id] == 0,
            "burn"
        );
        q.burned = true;
    }
}
