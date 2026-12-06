// SPDX-License-Identifier: GPL-3.0-only
pragma solidity 0.8.30;

import {MercScript} from "./MercScript.sol";
import {console} from "forge-std/console.sol";

/// @title TestnetBase
/// @author Merc
/// @notice Shared parts of the Hedera testnet scripts: the chain guard, the SaucerSwap testnet
/// addresses, and the way a step sends a call.
/// @dev Why every step sends low-level calls. Forge runs a script on a local EVM first. On
/// Hedera the system contracts (HTS at 0x167) and the HTS token facades have no usable code there
/// (the relay answers 0xfe), so a typed call into them reverts locally and kills the script, with
/// or without `--skip-simulation`. A low-level call that fails locally is still recorded as a
/// transaction, and Hedera runs it for real. So a step never branches on the result of such a
/// call, and it reads a value that only the chain knows (the HBARX token) in a later step.
/// Value units: a top-level transaction value is in weibars (1 HBAR = 1e18), and the same value
/// is tinybars (1 HBAR = 1e8) inside the EVM. `_weiOfHbar` and `_weiOfTinybars` convert.
abstract contract TestnetBase is MercScript {
    /// @notice Hedera testnet chain id.
    uint256 internal constant TESTNET_CHAIN_ID = 296;
    /// @notice Weibars in one tinybar.
    uint256 internal constant WEI_PER_TINYBAR = 1e10;
    /// @notice Weibars in one HBAR.
    uint256 internal constant WEI_PER_HBAR = 1e18;
    /// @notice The HTS system contract.
    address internal constant HTS = address(0x167);
    /// @notice SaucerSwap V2 factory, testnet 0.0.1197038.
    address internal constant FACTORY = address(uint160(1_197_038));
    /// @notice SaucerSwap V2 NonfungiblePositionManager, testnet 0.0.1308184.
    address internal constant NPM = address(uint160(1_308_184));
    /// @notice SaucerSwap V2 position NFT token, testnet 0.0.1310436.
    address internal constant LP_NFT = address(uint160(1_310_436));
    /// @notice SaucerSwap V2 SwapRouter, testnet 0.0.1414040.
    address internal constant ROUTER = address(uint160(1_414_040));
    /// @notice WHBAR contract, testnet 0.0.15057.
    address internal constant WHBAR_CONTRACT = address(uint160(15_057));
    /// @notice WHBAR token, testnet 0.0.15058.
    address internal constant WHBAR_TOKEN = address(uint160(15_058));
    /// @notice SAUCE token, testnet 0.0.1183558.
    address internal constant SAUCE = address(uint160(1_183_558));
    /// @notice The V2 fee tier of the HBARX/WHBAR pool, as on mainnet.
    uint24 internal constant POOL_FEE = 1500;

    /// @notice The connected chain is not Hedera testnet.
    /// @param chainId The chain id the script saw.
    error NotTestnet(uint256 chainId);

    /// @notice An address is not a long-zero Hedera entity address, so it has no `0.0.N` form.
    /// @param account The address.
    error NotLongZero(address account);

    /// @notice Reverts unless the chain id is 296.
    modifier onlyTestnet() {
        if (block.chainid != TESTNET_CHAIN_ID) revert NotTestnet(block.chainid);
        _;
    }

    /// @notice The `0.0.N` id of a long-zero address (every HTS token and system entity).
    /// @param account The address.
    /// @return The id as text.
    function hederaId(
        address account
    ) public pure returns (string memory) {
        uint256 n = uint256(uint160(account));
        if (n > type(uint64).max) revert NotLongZero(account);
        return string.concat("0.0.", vm.toString(n));
    }

    /// @notice Sends a call and logs the step. The local result is ignored, see the contract note.
    /// @param step What the call does, for the log.
    /// @param to The target.
    /// @param weiValue Value in weibars.
    /// @param data Call data.
    function _send(
        string memory step,
        address to,
        uint256 weiValue,
        bytes memory data
    ) internal {
        // The return value is ignored on purpose: see the contract note.
        // slither-disable-next-line unchecked-lowlevel,arbitrary-send-eth
        (bool ok,) = to.call{value: weiValue}(data);
        console.log(
            string.concat(step, ok ? ": sent" : ": sent (failed on the local EVM, expected)")
        );
    }

    /// @notice Sends `associateToken(account, token)` to HTS. The account is the sender.
    /// @param account The account that associates itself.
    /// @param token The HTS token.
    function _associate(
        address account,
        address token
    ) internal {
        _send(
            string.concat("associate ", hederaId(token)),
            HTS,
            0,
            abi.encodeWithSignature("associateToken(address,address)", account, token)
        );
    }

    /// @notice Whole HBAR as weibars.
    /// @param hbar Whole HBAR.
    /// @return The value for a top-level transaction.
    function _weiOfHbar(
        uint256 hbar
    ) internal pure returns (uint256) {
        return hbar * WEI_PER_HBAR;
    }

    /// @notice Tinybars as weibars.
    /// @param tinybars Amount in tinybars.
    /// @return The value for a top-level transaction.
    function _weiOfTinybars(
        uint256 tinybars
    ) internal pure returns (uint256) {
        return tinybars * WEI_PER_TINYBAR;
    }
}
