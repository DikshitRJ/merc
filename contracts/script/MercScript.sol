// SPDX-License-Identifier: GPL-3.0-only
pragma solidity 0.8.30;

import {Script} from "forge-std/Script.sol";

/// @title MercScript
/// @author Merc
/// @notice Shared helpers for the MercVault scripts: read Hedera ids and addresses from
/// deploy/.env names.
/// @dev Scripts never read private keys. The signer comes from the forge flags
/// (`--account`, `--ledger` or `--private-key`), and `vm.startBroadcast(address)` picks it.
abstract contract MercScript is Script {
    /// @notice A value is not a Hedera id (`0.0.N`) or a 20-byte EVM address.
    /// @param value The value that failed.
    error BadHederaId(string value);

    /// @notice A required environment variable is empty or a placeholder.
    /// @param name The variable name.
    error EnvNotSet(string name);

    /// @notice Parses `0.0.N` into its long-zero EVM address, or a `0x` address as is.
    /// @dev Only shard 0 and realm 0 exist on Hedera. Entity 0 is rejected.
    /// @param value The id or address.
    /// @return addr The EVM address.
    function parseHederaAddress(
        string memory value
    ) public pure returns (address addr) {
        bytes memory b = bytes(value);
        if (b.length == 42 && b[0] == "0" && b[1] == "x") return vm.parseAddress(value);
        string[] memory parts = vm.split(value, ".");
        if (parts.length != 3 || !_isZero(parts[0]) || !_isZero(parts[1]) || !_isDigits(parts[2])) {
            revert BadHederaId(value);
        }
        uint256 num = vm.parseUint(parts[2]);
        if (num == 0 || num > type(uint64).max) revert BadHederaId(value);
        return address(uint160(num));
    }

    /// @notice Reads a required Hedera id or EVM address from the environment.
    /// @param name The variable name.
    /// @return addr The EVM address.
    function _envHederaAddress(
        string memory name
    ) internal view returns (address addr) {
        addr = _envOptionalHederaAddress(name);
        if (addr == address(0)) revert EnvNotSet(name);
    }

    /// @notice Reads an optional Hedera id or EVM address. Empty, `0x`, `0.0.0` and the zero
    /// address mean "not set".
    /// @param name The variable name.
    /// @return addr The EVM address, or zero when not set.
    function _envOptionalHederaAddress(
        string memory name
    ) internal view returns (address addr) {
        string memory value = vm.envOr(name, string(""));
        bytes32 h = keccak256(bytes(value));
        if (h == keccak256("") || h == keccak256("0x") || h == keccak256("0.0.0")) {
            return address(0);
        }
        return parseHederaAddress(value);
    }

    /// @notice Whether `s` is exactly "0".
    /// @param s The string.
    /// @return True if it is "0".
    function _isZero(
        string memory s
    ) private pure returns (bool) {
        return keccak256(bytes(s)) == keccak256("0");
    }

    /// @notice Whether `s` is a non-empty run of decimal digits.
    /// @param s The string.
    /// @return ok True if only digits.
    function _isDigits(
        string memory s
    ) private pure returns (bool ok) {
        bytes memory b = bytes(s);
        if (b.length == 0) return false;
        for (uint256 i = 0; i < b.length; ++i) {
            if (b[i] < "0" || b[i] > "9") return false;
        }
        return true;
    }
}
