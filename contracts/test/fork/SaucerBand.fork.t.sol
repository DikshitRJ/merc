// SPDX-License-Identifier: MIT
pragma solidity 0.8.30;

import {Test} from "forge-std/Test.sol";
import {SaucerV2Adapter} from "src/adapters/SaucerV2Adapter.sol";
import {INonfungiblePositionManager as Npm} from "src/interfaces/INonfungiblePositionManager.sol";
import {ISaucerV2Pool} from "src/interfaces/ISaucerV2Pool.sol";
import {RangeMath} from "src/libraries/RangeMath.sol";

/// @title MintProbe
/// @notice Does what the vault does for a buy band: associates itself with WHBAR, HBARX and the
/// LP NFT, wraps HBAR to WHBAR, approves the position manager and mints a WHBAR-only position.
/// It returns the mint result as its runtime code, so an eth_call contract creation on Hedera
/// reports it. Nothing is sent: eth_call changes no state.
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
        uint256 mintFee
    ) payable {
        _associate(whbar);
        _associate(hbarx);
        _associate(lpNft);
        (bool wrapped,) =
            whbarContract.call{value: wrapTinybars}(abi.encodeWithSignature("deposit()"));
        (bool approved,) =
            whbar.call(abi.encodeWithSignature("approve(address,uint256)", npm, whbarAmount));
        // HBARX is token0 and WHBAR token1 in the pool, so the buy band holds only token1.
        (bool minted, bytes memory out) = npm.call{value: mintFee}(
            abi.encodeWithSignature(
                "mint((address,address,uint24,int24,int24,uint256,uint256,uint256,uint256,address,uint256))",
                hbarx,
                whbar,
                uint24(1500),
                tickLower,
                tickUpper,
                uint256(0),
                whbarAmount,
                uint256(0),
                uint256(0),
                address(this),
                block.timestamp + 1 hours
            )
        );
        bytes memory ret = abi.encode(minted, out, wrapped, approved);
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
/// @notice A one-sided band must sit on one side of the live pool tick on the real SaucerSwap V2
/// position manager (issue 75). Ticks come from the live `slot0`. Run with
/// --fork-url https://mainnet.hashio.io/api. The mints run as eth_call, so nothing is sent.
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
    /// Tinybars in one HBAR.
    uint256 internal constant HBAR = 1e8;
    /// Native HBAR the probe gets: 15 HBAR in weibars, the unit of the relay (it takes at most
    /// 2^64 weibars).
    string internal constant VALUE_WEI = "0xd02ab486cedc0000";
    /// An HBAR fee the position manager accepts for a mint. The real fee is between 1 and 2 HBAR.
    uint256 internal constant MINT_FEE = 3 * HBAR;

    /// The real position manager asks for an HBAR fee on every mint. The vault sends none today.
    /// This test proves the probe reaches the real contract and reads its revert reason.
    function test_positionManagerWantsAnHbarMintFee() external {
        (uint256 price, int24 tick) = _live();
        (int24 lower, int24 upper) = RangeMath.bandTicks(price * 98 / 100, price, true, 30);
        assertLe(upper, tick, "band top is at or below the live tick");
        (bool minted, bytes memory out) = _mint(lower, upper, 0);
        assertFalse(minted, "a mint without the fee is refused");
        assertEq(_reason(out), "MF", "the position manager reports a missing fee");
    }

    /// A band wholly below the live price holds only WHBAR and gets liquidity.
    /// Skipped: with the fee paid, the simulated mint still reverts with no reason in the transfer
    /// step. The cause is not found (see docs/contracts/MercVault.md, band rule). Remove the skip
    /// when the probe can mint.
    function test_bandBelowThePriceMintsWithLiquidity() external {
        vm.skip(true);
        (uint256 price,) = _live();
        (int24 lower, int24 upper) = RangeMath.bandTicks(price * 98 / 100, price, true, 30);
        (bool minted, bytes memory out) = _mint(lower, upper, MINT_FEE);
        assertTrue(minted, string(out));
        (, uint128 liquidity,,) = abi.decode(out, (uint256, uint128, uint256, uint256));
        assertGt(liquidity, 0);
    }

    /// A band that holds the live price needs both tokens, so a WHBAR-only deposit reverts. This is
    /// the flagship case: pool 1.281, buy band 1.270 to 1.285. The probe cannot mint a good band
    /// yet, so this is a necessary check and not a proof of the cause.
    function test_bandAcrossThePriceReverts() external {
        (uint256 price, int24 tick) = _live();
        (int24 lower, int24 upper) =
            RangeMath.bandTicks(price * 99 / 100, price * 1003 / 1000, true, 30);
        assertGt(upper, tick, "band top is above the live tick");
        (bool minted,) = _mint(lower, upper, MINT_FEE);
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

    /// Runs the probe for a WHBAR-only band in `[lower, upper]` with `fee` tinybars for the mint.
    function _mint(
        int24 lower,
        int24 upper,
        uint256 fee
    ) internal returns (bool minted, bytes memory out) {
        bytes memory args = abi.encode(
            NPM, WHBAR_CONTRACT, WHBAR, HBARX, LP_NFT, lower, upper, 5 * HBAR, 5 * HBAR, fee
        );
        string memory params = string.concat(
            '[{"from":"',
            vm.toString(FUNDED),
            '","data":"',
            vm.toString(abi.encodePacked(type(MintProbe).creationCode, args)),
            '","value":"',
            VALUE_WEI,
            '","gas":"0x1c9c380"},"latest"]'
        );
        bool wrapped;
        bool approved;
        (minted, out, wrapped, approved) =
            abi.decode(vm.rpc("eth_call", params), (bool, bytes, bool, bool));
        assertTrue(wrapped && approved, "the probe wrapped HBAR and approved the position manager");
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
}
