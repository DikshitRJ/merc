// SPDX-License-Identifier: GPL-3.0-only
pragma solidity 0.8.30;

import {ISwapRouterV2} from "./ISaucerTestnet.sol";
import {TestnetBase} from "./TestnetBase.sol";
import {IERC20} from "@openzeppelin/contracts/token/ERC20/IERC20.sol";

/// @title TestnetSell
/// @author Merc
/// @notice Demo seller: swaps test HBARX for WHBAR through the SaucerSwap V2 testnet router, so
/// the price moves into the buy band of the vault. Refuses any chain except Hedera testnet (296).
/// @dev Run it with `scripts/ops.sh sim-sell --amount N`, or by hand:
/// `forge script script/TestnetSell.s.sol --rpc-url hedera_testnet --account NAME
/// --skip-simulation`. Settings: HBARX_TOKEN_ID, SELL_HBARX (whole HBARX, not zero),
/// SELL_MIN_WHBAR_OUT (WHBAR base
/// units, default 0), SAUCERSWAP_V2_SWAP_ROUTER and WHBAR_TOKEN_ID (defaults: the testnet ones).
/// The sender needs the HBARX (the setup step stakes some for it) and must have associated WHBAR.
contract TestnetSell is TestnetBase {
    /// @notice `SELL_HBARX` is zero.
    error ZeroSell();

    /// @notice Associates WHBAR, approves the router and sells the HBARX.
    function run() external onlyTestnet {
        address hbarx = _envHederaAddress("HBARX_TOKEN_ID");
        address whbar = _envOptionalHederaAddress("WHBAR_TOKEN_ID");
        if (whbar == address(0)) whbar = WHBAR_TOKEN;
        address router = _envOptionalHederaAddress("SAUCERSWAP_V2_SWAP_ROUTER");
        if (router == address(0)) router = ROUTER;
        sellFor(
            hbarx,
            whbar,
            router,
            vm.envUint("SELL_HBARX"),
            vm.envOr("SELL_MIN_WHBAR_OUT", uint256(0))
        );
    }

    /// @notice The sale for given tokens and router. `run` reads them from the environment.
    /// @param hbarx The HBARX token.
    /// @param whbar The WHBAR token.
    /// @param router The V2 swap router.
    /// @param hbarxWhole Whole HBARX to sell. Must not be zero.
    /// @param minOut Least WHBAR to accept, base units.
    function sellFor(
        address hbarx,
        address whbar,
        address router,
        uint256 hbarxWhole,
        uint256 minOut
    ) public onlyTestnet {
        uint256 amount = hbarxWhole * 1e8;
        if (amount == 0) revert ZeroSell();
        vm.startBroadcast();
        (, address me,) = vm.readCallers();
        _associate(me, whbar);
        _send("approve HBARX", hbarx, 0, abi.encodeCall(IERC20.approve, (router, amount)));
        _send(
            "swap HBARX for WHBAR",
            router,
            0,
            swapCall(hbarx, whbar, me, block.timestamp + 1 hours, amount, minOut)
        );
        vm.stopBroadcast();
    }

    /// @notice The `exactInputSingle` call data of the seller.
    /// @param tokenIn HBARX.
    /// @param tokenOut WHBAR.
    /// @param recipient Who gets the WHBAR.
    /// @param deadline Unix seconds after which the swap reverts.
    /// @param amountIn HBARX to sell, base units.
    /// @param minOut Least WHBAR to accept, base units.
    /// @return The call data, fee tier 1500 and no price limit.
    function swapCall(
        address tokenIn,
        address tokenOut,
        address recipient,
        uint256 deadline,
        uint256 amountIn,
        uint256 minOut
    ) public pure returns (bytes memory) {
        return abi.encodeCall(
            ISwapRouterV2.exactInputSingle,
            (ISwapRouterV2.ExactInputSingleParams(
                    tokenIn, tokenOut, POOL_FEE, recipient, deadline, amountIn, minOut, 0
                ))
        );
    }
}
