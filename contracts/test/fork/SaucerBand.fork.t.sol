// SPDX-License-Identifier: GPL-3.0-only
pragma solidity 0.8.30;

import {Test} from "forge-std/Test.sol";
import {SaucerV2Adapter} from "src/adapters/SaucerV2Adapter.sol";
import {INonfungiblePositionManager as Npm} from "src/interfaces/INonfungiblePositionManager.sol";
import {ISaucerV2Pool} from "src/interfaces/ISaucerV2Pool.sol";
import {FixedPoint} from "src/libraries/FixedPoint.sol";
import {RangeMath} from "src/libraries/RangeMath.sol";
import {SaucerMintFee} from "src/libraries/SaucerMintFee.sol";

/// @title MintProbe
/// @notice Does what the vault does for a buy band: associates itself with WHBAR, HBARX and the
/// LP NFT, wraps HBAR to WHBAR, approves the position manager and sends `multicall([mint,
/// refundETH])` with an HBAR fee. The fee comes from `SaucerMintFee`, the code the adapter runs.
/// It returns the result as its runtime code, so an eth_call contract creation on Hedera reports
/// it. Nothing is sent: eth_call changes no state.
/// @dev The simulation ends every full mint with INVALID_NFT_ID at the step that moves the new
/// LP NFT (see the fork test). A contract that calls the manager sees that as an empty revert.
contract MintProbe {
    constructor(
        address npm,
        address whbarContract,
        address whbar,
        address hbarx,
        address lpNft,
        int24 tickLower,
        int24 tickUpper,
        uint256 wrapTinybars,
        uint256 whbarAmount,
        int256 feeAdjust
    ) payable {
        _associate(whbar);
        _associate(hbarx);
        _associate(lpNft);
        uint256 baseFee = SaucerMintFee.base(npm);
        uint256 quoted = SaucerMintFee.withMargin(baseFee);
        // feeAdjust of type(int256).min means: send the quote with the margin, like the adapter.
        uint256 fee = feeAdjust == type(int256).min ? quoted : uint256(int256(baseFee) + feeAdjust);
        (bool wrapped,) =
            whbarContract.call{value: wrapTinybars}(abi.encodeWithSignature("deposit()"));
        (bool approved,) =
            whbar.call(abi.encodeWithSignature("approve(address,uint256)", npm, whbarAmount));
        // HBARX is token0 and WHBAR token1 in the pool, so the buy band holds only token1.
        bytes[] memory calls = new bytes[](2);
        calls[0] = abi.encodeCall(
            Npm.mint,
            (Npm.MintParams(
                    hbarx,
                    whbar,
                    1500,
                    tickLower,
                    tickUpper,
                    0,
                    whbarAmount,
                    0,
                    0,
                    address(this),
                    block.timestamp + 1 hours
                ))
        );
        calls[1] = abi.encodeCall(Npm.refundETH, ());
        (bool minted, bytes memory out) =
            npm.call{value: fee}(abi.encodeCall(Npm.multicall, (calls)));
        bytes memory ret = abi.encode(minted, out, wrapped, approved, baseFee, quoted);
        assembly ("memory-safe") {
            return(add(ret, 32), mload(ret))
        }
    }

    function _associate(
        address token
    ) private {
        (bool ok,) = address(0x167)
            .call(abi.encodeWithSignature("associateToken(address,address)", address(this), token));
        ok;
    }
}

/// @title SaucerBandForkTest
/// @notice A one-sided band must sit on one side of the live pool tick, and a mint must carry the
/// HBAR fee, on the real SaucerSwap V2 position manager (issues 75 and 77). Ticks come from the
/// live `slot0`. Run with --fork-url https://mainnet.hashio.io/api. The mints run as eth_call, so
/// nothing is sent.
///
/// What the simulation can and cannot show (issue 77). The relay simulates a transaction with the
/// mirror node. It cannot see an NFT that the same call minted, so the last step of `mint`
/// (moving the new LP NFT to the recipient) always fails with INVALID_NFT_ID. A replay of real
/// mainnet mints ends the same way. A contract that calls the manager sees that as an empty
/// revert, which is the "no reason" revert of PR 76. It was not the fee, the units, the
/// multicall, the allowance or the association. Everything before that step runs: the fee check,
/// the pool mint and the token payment. So the tests prove the fee (MF at one tinybar below it,
/// no MF at the fee and at the adapter's quote), prove that the mint reaches the NFT step, and
/// prove the liquidity on the pool itself.
contract SaucerBandForkTest is Test {
    address internal constant HBARX = 0x00000000000000000000000000000000000cbA44;
    address internal constant WHBAR = 0x0000000000000000000000000000000000163B5a;
    /// WHBAR contract 0.0.1456985, the wrapper of the WHBAR token above.
    address internal constant WHBAR_CONTRACT = 0x0000000000000000000000000000000000163B59;
    address internal constant POOL = 0x7eed8ad5b0b83D24Bd4777C5a64E89E07F6Fb692;
    address internal constant NPM = 0x00000000000000000000000000000000003DDbb9;
    address internal constant LP_NFT = 0x00000000000000000000000000000000003dDC0B;
    /// Account 0.0.2 (network treasury), a stable large HBAR balance to simulate from.
    address internal constant FUNDED = 0x0000000000000000000000000000000000000002;
    /// Account 0.0.836838, a SaucerSwap liquidity provider. It holds SSV2-LP NFTs, so it is
    /// associated with the LP NFT and with WHBAR, as a recipient of a mint must be.
    address internal constant LP_HOLDER = 0x00000000000000000000000000000000000Cc4e6;
    /// Tinybars in one HBAR.
    uint256 internal constant HBAR = 1e8;
    /// One tinybar in weibars, the unit of the relay for the value of a call.
    uint256 internal constant WEI_PER_TINYBAR = 1e10;
    /// Native HBAR the probe gets: 15 HBAR in weibars (the relay takes at most 2^64 weibars).
    string internal constant VALUE_WEI = "0xd02ab486cedc0000";
    /// "Send the quote with the margin" in the probe.
    int256 internal constant QUOTE = type(int256).min;

    /// The real position manager asks for an HBAR fee on every mint: with none it reverts with
    /// `MF`, and one tinybar below the fee it still does.
    function test_positionManagerWantsAnHbarMintFee() external {
        (uint256 price, int24 tick) = _live();
        (int24 lower, int24 upper) = RangeMath.bandTicks(price * 98 / 100, price, true, 30);
        assertLe(upper, tick, "band top is at or below the live tick");
        (, bytes memory out, uint256 baseFee,) = _mint(lower, upper, -int256(_baseFee()));
        assertEq(_reason(out), "MF", "a mint without the fee is refused");
        assertGt(baseFee, HBAR / 2, "the fee is more than half an HBAR");
        assertLt(baseFee, 3 * HBAR, "the fee is below three HBAR");
        (, out,,) = _mint(lower, upper, -1);
        assertEq(_reason(out), "MF", "one tinybar below the fee is refused");
    }

    /// The fee that the adapter computes (the factory's tinycents at the 0x168 rate) is the fee the
    /// manager wants, but the system contract rounds down and the manager needs one tinybar more:
    /// the floor itself is refused, one more passes, and so does the quote with the margin. This
    /// is why the adapter adds a margin and takes the excess back with `refundETH`.
    function test_feeFromTheExchangeRateNeedsTheMargin() external {
        (uint256 price,) = _live();
        (int24 lower, int24 upper) = RangeMath.bandTicks(price * 98 / 100, price, true, 30);
        (, bytes memory out, uint256 baseFee, uint256 quoted) = _mint(lower, upper, 0);
        assertEq(_reason(out), "MF", "the rounded down fee is one tinybar short");
        assertGt(quoted, baseFee + 1, "the quote has a margin of more than one tinybar");
        (, out,,) = _mint(lower, upper, 1);
        assertTrue(keccak256(bytes(_reason(out))) != keccak256("MF"), "one more passes the check");
        (, out,,) = _mint(lower, upper, QUOTE);
        assertTrue(keccak256(bytes(_reason(out))) != keccak256("MF"), "the quote passes the check");
    }

    /// A WHBAR-only band wholly below the live price, paid with the fee, gets liquidity: the
    /// manager passes the fee check, the pool takes the mint (it reverts for zero liquidity) and
    /// the payment goes through. Only the move of the new LP NFT fails, because the simulation
    /// cannot see an NFT minted in the same call. The caller is an account, so the error text of
    /// the relay names that step. A full mint with a returned liquidity cannot be simulated.
    function test_bandBelowThePriceMintsWithLiquidity() external {
        (uint256 price,) = _live();
        (int24 lower, int24 upper) = RangeMath.bandTicks(price * 98 / 100, price, true, 30);
        assertGt(_liquidityForWhbar(lower, upper, 5 * HBAR), 0, "the band buys liquidity");
        (,, uint256 baseFee,) = _mint(lower, upper, 0);
        // HBAR pays the fee and the WHBAR leg, as the SaucerSwap app sends it.
        string memory err = _accountMint(lower, upper, baseFee + 1, 5 * HBAR);
        assertTrue(_contains(err, "INVALID_NFT_ID"), err);
        // With no HBAR for the WHBAR leg, the rounded down fee is refused first. One more tinybar
        // passes the fee check and stops at the payment, because the account holds no WHBAR.
        err = _accountMint(lower, upper, baseFee, 0);
        assertTrue(_contains(err, "MF"), err);
        err = _accountMint(lower, upper, baseFee + 1, 0);
        assertTrue(_contains(err, "INSUFFICIENT_TOKEN_BALANCE"), err);
    }

    /// A band that holds the live price needs both tokens, so a WHBAR-only deposit reverts. This is
    /// the flagship case: pool 1.281, buy band 1.270 to 1.285.
    function test_bandAcrossThePriceReverts() external {
        (uint256 price, int24 tick) = _live();
        (int24 lower, int24 upper) =
            RangeMath.bandTicks(price * 99 / 100, price * 1003 / 1000, true, 30);
        assertGt(upper, tick, "band top is above the live tick");
        (bool minted,,,) = _mint(lower, upper, QUOTE);
        assertFalse(minted, "the real position manager refuses a band that holds the price");
    }

    /// The adapter refuses the same band before it calls the position manager.
    function test_adapterAgreesWithTheLivePool() external view {
        (uint256 price, int24 tick) = _live();
        (, int24 below) = RangeMath.bandTicks(price * 98 / 100, price, true, 30);
        (, int24 across) = RangeMath.bandTicks(price * 99 / 100, price * 1003 / 1000, true, 30);
        assertTrue(below <= tick && across > tick);
        assertTrue(SaucerV2Adapter.matchesPool(POOL, HBARX, WHBAR));
    }

    /// The live Merc price (1e8 WHBAR per HBARX, rounded down) and tick of the pool.
    function _live() internal view returns (uint256 price, int24 tick) {
        bool ok;
        (ok, price) = SaucerV2Adapter.tryPoolPrice(POOL, HBARX);
        assertTrue(ok, "pool price");
        (, tick,,,,,) = ISaucerV2Pool(POOL).slot0();
    }

    /// The fee in tinybars, read through a probe (the exchange rate contract needs the relay).
    function _baseFee() internal returns (uint256 fee) {
        (uint256 price,) = _live();
        (int24 lower, int24 upper) = RangeMath.bandTicks(price * 98 / 100, price, true, 30);
        (,, fee,) = _mint(lower, upper, 0);
    }

    /// Runs the probe for a WHBAR-only band in `[lower, upper]`. The fee sent is the real fee plus
    /// `feeAdjust` tinybars, or the adapter's quote when `feeAdjust` is `QUOTE`.
    function _mint(
        int24 lower,
        int24 upper,
        int256 feeAdjust
    ) internal returns (bool minted, bytes memory out, uint256 baseFee, uint256 quoted) {
        bytes memory args = abi.encode(
            NPM, WHBAR_CONTRACT, WHBAR, HBARX, LP_NFT, lower, upper, 5 * HBAR, 5 * HBAR, feeAdjust
        );
        bool wrapped;
        bool approved;
        (minted, out, wrapped, approved, baseFee, quoted) = abi.decode(
            _create(abi.encodePacked(type(MintProbe).creationCode, args)),
            (bool, bytes, bool, bool, uint256, uint256)
        );
        assertTrue(wrapped && approved, "the probe wrapped HBAR and approved the position manager");
    }

    /// An eth_call that creates a contract and returns what its constructor returns. The `to` field
    /// is the zero address because the relay refuses a creation without one.
    function _create(
        bytes memory initcode
    ) internal returns (bytes memory) {
        string memory params = string.concat(
            '[{"from":"',
            vm.toString(FUNDED),
            '","to":"0x0000000000000000000000000000000000000000","data":"',
            vm.toString(initcode),
            '","value":"',
            VALUE_WEI,
            '","gas":"0x1c9c380"},"latest"]'
        );
        return vm.rpc("eth_call", params);
    }

    /// Simulates `multicall([mint, refundETH])` from an account that sends `fee + whbarHbar`
    /// tinybars, and returns the relay's error text ("" if the call did not fail).
    function _accountMint(
        int24 lower,
        int24 upper,
        uint256 fee,
        uint256 whbarHbar
    ) internal returns (string memory) {
        bytes[] memory calls = new bytes[](2);
        calls[0] = abi.encodeCall(
            Npm.mint,
            (Npm.MintParams(
                    HBARX,
                    WHBAR,
                    1500,
                    lower,
                    upper,
                    0,
                    5 * HBAR,
                    0,
                    0,
                    FUNDED,
                    block.timestamp + 1 hours
                ))
        );
        calls[1] = abi.encodeCall(Npm.refundETH, ());
        string memory params = string.concat(
            '[{"from":"',
            vm.toString(LP_HOLDER),
            '","to":"',
            vm.toString(NPM),
            '","data":"',
            vm.toString(abi.encodeCall(Npm.multicall, (calls))),
            '","value":"',
            vm.toString(bytes32((fee + whbarHbar) * WEI_PER_TINYBAR)),
            '","gas":"0x1c9c380"},"latest"]'
        );
        try this.rpcCall(params) {
            return "";
        } catch (bytes memory data) {
            // forge reports the relay's error text as an Error(string) or as raw text.
            if (data.length >= 4 && bytes4(data) == 0x08c379a0) {
                bytes memory body = new bytes(data.length - 4);
                for (uint256 i; i < body.length; ++i) {
                    body[i] = data[i + 4];
                }
                return abi.decode(body, (string));
            }
            return string(data);
        }
    }

    /// External so a test can catch the revert of `vm.rpc`.
    function rpcCall(
        string memory params
    ) external returns (bytes memory) {
        return vm.rpc("eth_call", params);
    }

    /// Liquidity that a deposit of `amount1` WHBAR buys in `[lower, upper]` below the price,
    /// rounded down (Uniswap v3 `LiquidityAmounts` for token1 only).
    function _liquidityForWhbar(
        int24 lower,
        int24 upper,
        uint256 amount1
    ) internal pure returns (uint128) {
        uint256 a = RangeMath.sqrtPriceAtTick(lower);
        uint256 b = RangeMath.sqrtPriceAtTick(upper);
        return uint128(FixedPoint.mulDivDown(amount1, 2 ** 96, b - a));
    }

    /// The text of an `Error(string)` revert, or "" for any other data.
    function _reason(
        bytes memory out
    ) internal pure returns (string memory) {
        if (out.length < 68) return "";
        bytes memory body = new bytes(out.length - 4);
        for (uint256 i; i < body.length; ++i) {
            body[i] = out[i + 4];
        }
        return abi.decode(body, (string));
    }

    /// Whether `hay` contains `needle`.
    function _contains(
        string memory hay,
        string memory needle
    ) internal pure returns (bool) {
        bytes memory h = bytes(hay);
        bytes memory n = bytes(needle);
        if (n.length > h.length) return false;
        for (uint256 i; i + n.length <= h.length; ++i) {
            bool same = true;
            for (uint256 j; j < n.length; ++j) {
                if (h[i + j] != n[j]) {
                    same = false;
                    break;
                }
            }
            if (same) return true;
        }
        return false;
    }
}
