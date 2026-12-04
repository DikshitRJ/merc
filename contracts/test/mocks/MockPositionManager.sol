// SPDX-License-Identifier: MIT
pragma solidity 0.8.30;

import {IERC20} from "@openzeppelin/contracts/token/ERC20/IERC20.sol";
import {INonfungiblePositionManager as Npm} from "src/interfaces/INonfungiblePositionManager.sol";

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
    uint256 public nextId;
    bool public failing;
    bool public emptyMints;
    Npm.MintParams internal _lastMint;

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
        liquidity = emptyMints ? 0 : uint128(p.amount0Desired + p.amount1Desired);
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
        return
            (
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
                0,
                0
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
        require(q.owner == msg.sender && q.liquidity == 0, "collect");
        (a0, a1) = (q.amount0, q.amount1);
        q.amount0 = 0;
        q.amount1 = 0;
        if (a0 > 0) IERC20(q.token0).transfer(p.recipient, a0);
        if (a1 > 0) IERC20(q.token1).transfer(p.recipient, a1);
    }

    function burn(
        uint256 id
    ) external payable {
        Position storage q = pos[id];
        require(
            q.owner == msg.sender && q.liquidity == 0 && q.amount0 == 0 && q.amount1 == 0, "burn"
        );
        q.burned = true;
    }
}
