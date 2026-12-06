// SPDX-License-Identifier: GPL-3.0-only
pragma solidity 0.8.30;

import {Test} from "forge-std/Test.sol";
import {SaucerV2Adapter} from "src/adapters/SaucerV2Adapter.sol";
import {INonfungiblePositionManager as Npm} from "src/interfaces/INonfungiblePositionManager.sol";
import {ISaucerV2Pool} from "src/interfaces/ISaucerV2Pool.sol";
import {HederaTokens} from "src/libraries/HederaTokens.sol";
import {RangeMath} from "src/libraries/RangeMath.sol";

/// @title AssociateProbe
/// @notice Associates itself with `token` twice in its constructor, as MercVault does, and
/// returns both HTS response codes as its runtime code. An eth_call contract creation on Hedera
/// then reports the codes a real contract gets.
contract AssociateProbe {
    constructor(
        address token
    ) {
        bytes memory ret = abi.encode(_associate(token), _associate(token));
        assembly ("memory-safe") {
            return(add(ret, 32), mload(ret))
        }
    }

    function _associate(
        address token
    ) private returns (int256 rc) {
        (bool ok, bytes memory out) = address(0x167)
            .call(abi.encodeWithSignature("associateToken(address,address)", address(this), token));
        rc = ok && out.length == 32 ? abi.decode(out, (int256)) : int256(HederaTokens.UNKNOWN);
    }
}

/// @title SaucerV2ForkTest
/// @notice Checks the SaucerSwap V2 assumptions against mainnet state (Day-1 question: position
/// NFT association). Run with --fork-url https://mainnet.hashio.io/api.
contract SaucerV2ForkTest is Test {
    address internal constant HBARX = 0x00000000000000000000000000000000000cbA44;
    address internal constant WHBAR = 0x0000000000000000000000000000000000163B5a;
    address internal constant POOL = 0x7eed8ad5b0b83D24Bd4777C5a64E89E07F6Fb692;
    address internal constant NPM = 0x00000000000000000000000000000000003DDbb9;
    /// SSV2-LP, token 0.0.4054027.
    address internal constant LP_NFT = 0x00000000000000000000000000000000003dDC0B;

    function test_hbarxPoolIsHbarxWhbarAtFee1500() external view {
        assertEq(ISaucerV2Pool(POOL).token0(), HBARX);
        assertEq(ISaucerV2Pool(POOL).token1(), WHBAR);
        assertEq(ISaucerV2Pool(POOL).fee(), 1500);
        assertEq(ISaucerV2Pool(POOL).tickSpacing(), 30);
        assertTrue(SaucerV2Adapter.matchesPool(POOL, HBARX, WHBAR));
    }

    /// RangeMath gives the same tick as the live pool for its current sqrt price.
    function test_tickMathMatchesLivePool() external view {
        (uint160 sqrtPriceX96, int24 tick,,,,,) = ISaucerV2Pool(POOL).slot0();
        assertEq(RangeMath.tickAtSqrtPrice(sqrtPriceX96), tick);
        assertLe(RangeMath.sqrtPriceAtTick(tick), sqrtPriceX96);
        assertGt(RangeMath.sqrtPriceAtTick(tick + 1), sqrtPriceX96);
    }

    /// The position manager speaks the Uniswap v3 ABI the adapter uses.
    function test_positionManagerHasUniswapV3Selectors() external view {
        bytes memory code = NPM.code;
        assertTrue(_has(code, Npm.mint.selector), "mint");
        assertTrue(_has(code, Npm.positions.selector), "positions");
        assertTrue(_has(code, Npm.decreaseLiquidity.selector), "decreaseLiquidity");
        assertTrue(_has(code, Npm.collect.selector), "collect");
        assertTrue(_has(code, Npm.burn.selector), "burn");
    }

    /// SSV2-LP is a non-fungible HTS token, so the vault must be associated with it. A contract
    /// that calls associateToken for itself gets SUCCESS, then TOKEN_ALREADY_ASSOCIATED. Hedera
    /// answers both through eth_call: hedera-forking does not emulate this NFT.
    function test_contractCanAssociateItselfWithTheLpNft() external {
        bytes memory tokenType = _ethCall(
            '"to":"0x0000000000000000000000000000000000000167",',
            abi.encodeWithSignature("getTokenType(address)", LP_NFT)
        );
        (int64 rc, int32 kind) = abi.decode(tokenType, (int64, int32));
        assertEq(rc, int64(22));
        assertEq(kind, int32(1), "non-fungible");

        bytes memory codes =
            _ethCall("", abi.encodePacked(type(AssociateProbe).creationCode, abi.encode(LP_NFT)));
        (int256 first, int256 second) = abi.decode(codes, (int256, int256));
        assertEq(first, int256(HederaTokens.SUCCESS));
        assertEq(second, int256(HederaTokens.ALREADY_ASSOCIATED));
    }

    function _ethCall(
        string memory to,
        bytes memory data
    ) internal returns (bytes memory) {
        string memory params =
            string.concat("[{", to, '"data":"', vm.toString(data), '","gas":"0x2dc6c0"},"latest"]');
        return vm.rpc("eth_call", params);
    }

    function _has(
        bytes memory code,
        bytes4 selector
    ) internal pure returns (bool) {
        for (uint256 i = 0; i + 4 <= code.length; ++i) {
            if (
                code[i] == selector[0] && code[i + 1] == selector[1] && code[i + 2] == selector[2]
                    && code[i + 3] == selector[3]
            ) return true;
        }
        return false;
    }
}
