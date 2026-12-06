// SPDX-License-Identifier: GPL-3.0-only
pragma solidity 0.8.30;

import {IERC20} from "@openzeppelin/contracts/token/ERC20/IERC20.sol";
import {INonfungiblePositionManager as Npm} from "src/interfaces/INonfungiblePositionManager.sol";
import {FixedPoint} from "src/libraries/FixedPoint.sol";
import {RangeMath} from "src/libraries/RangeMath.sol";

/// @title MockPositionManager
/// @notice Position manager stand-in. Removal returns what was put in.
/// @dev Like the real SaucerSwap V2 manager, `mint` needs an HBAR fee: the factory's `mintFee`
/// (tinycents) converted at the exchange rate system contract 0x168, and it reverts with `MF`
/// when `msg.value` is short. The fee goes to `FEE_SINK`. `multicall` and `refundETH` work as in
/// Uniswap v3 periphery, so the excess HBAR goes back to the caller. The mock is its own factory.
/// @dev Mints follow Uniswap v3: a deposit of token0 only works when the pool tick is below the
/// range, a deposit of token1 only when the tick is at or above the upper tick. Any other
/// one-sided deposit gives no liquidity and reverts, as the real pool does. Register each pool
/// with `setPool`; a pool that is not registered is refused.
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
    mapping(bytes32 key => address pool) public poolOf;
    /// Where the mint fee goes.
    address public constant FEE_SINK = address(0xFEE);
    /// The exchange rate system contract.
    address internal constant EXCHANGE_RATE = address(0x168);

    /// The factory's mint fee in tinycents (about 0.05 US dollars, as on mainnet).
    uint256 public mintFee = 500_000_000;
    /// Total HBAR fee received, in tinybars.
    uint256 public feesPaid;
    /// Fee of the last mint, in tinybars.
    uint256 public lastFee;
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

    /// Test helper: makes `pool` the pool of its token pair and fee tier.
    function setPool(
        address pool
    ) external {
        poolOf[
            _key(MockPoolView(pool).token0(), MockPoolView(pool).token1(), MockPoolView(pool).fee())
        ] = pool;
    }

    function _key(
        address t0,
        address t1,
        uint24 fee
    ) private pure returns (bytes32) {
        return keccak256(abi.encode(t0, t1, fee));
    }

    /// Reverts like the pool does when the deposit gets no liquidity.
    function _requireOneSide(
        Npm.MintParams calldata p
    ) internal view {
        address pool = poolOf[_key(p.token0, p.token1, p.fee)];
        require(pool != address(0), "no pool");
        (, int24 tick,,,,,) = MockPoolView(pool).slot0();
        bool ok = p.amount0Desired > 0 ? tick < p.tickLower : p.tickUpper <= tick;
        require(ok, "no liquidity");
    }

    /// Test helper: sets the factory's mint fee in tinycents.
    function setMintFee(
        uint256 tinycents
    ) external {
        mintFee = tinycents;
    }

    /// The factory is the mock itself.
    function factory() external view returns (address) {
        return address(this);
    }

    /// The mint fee in tinybars at the current exchange rate.
    function mintFeeTinybars() public returns (uint256) {
        (bool ok, bytes memory ret) =
            EXCHANGE_RATE.call(abi.encodeWithSignature("tinycentsToTinybars(uint256)", mintFee));
        require(ok && ret.length == 32, "rate");
        return abi.decode(ret, (uint256));
    }

    /// Runs each call on this contract with the same sender and value, like Uniswap v3 periphery.
    function multicall(
        bytes[] calldata data
    ) external payable returns (bytes[] memory results) {
        results = new bytes[](data.length);
        for (uint256 i; i < data.length; ++i) {
            (bool ok, bytes memory r) = address(this).delegatecall(data[i]);
            if (!ok) {
                if (r.length < 68) revert();
                assembly ("memory-safe") {
                    r := add(r, 0x04)
                }
                revert(abi.decode(r, (string)));
            }
            results[i] = r;
        }
    }

    /// Sends the HBAR balance to the caller.
    function refundETH() external payable {
        if (address(this).balance > 0) {
            (bool ok,) = msg.sender.call{value: address(this).balance}("");
            require(ok, "refund");
        }
    }

    receive() external payable {}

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
        uint256 fee = mintFeeTinybars();
        require(msg.value >= fee, "MF");
        feesPaid += fee;
        lastFee = fee;
        (bool paid,) = FEE_SINK.call{value: fee}("");
        require(paid, "fee");
        require(p.tickLower < p.tickUpper, "ticks");
        require((p.amount0Desired == 0) != (p.amount1Desired == 0), "single-sided");
        _requireOneSide(p);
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

/// The reads the mock makes on a pool.
interface MockPoolView {
    function token0() external view returns (address);
    function token1() external view returns (address);
    function fee() external view returns (uint24);
    function slot0() external view returns (uint160, int24, uint16, uint16, uint16, uint8, bool);
}
