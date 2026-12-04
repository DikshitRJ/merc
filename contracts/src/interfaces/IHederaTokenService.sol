// SPDX-License-Identifier: MIT
pragma solidity 0.8.30;

/// @title IHederaTokenService
/// @author Merc
/// @notice The part of the Hedera Token Service system contract (0x167) that MercVault calls.
/// @dev Signatures match hedera-smart-contracts `IHederaTokenService.sol`. Every function
/// returns a Hedera response code; 22 is SUCCESS. Calls go through `HederaTokens`.
interface IHederaTokenService {
    /// @notice A token key as HTS returns it. Exactly one field is set.
    /// @param inheritAccountKey True if the key is the calling account's key.
    /// @param contractId A contract id key.
    /// @param ed25519 An Ed25519 public key.
    /// @param ECDSA_secp256k1 An ECDSA secp256k1 public key.
    /// @param delegatableContractId A delegatable contract id key.
    struct KeyValue {
        bool inheritAccountKey;
        address contractId;
        bytes ed25519;
        // solhint-disable-next-line var-name-mixedcase
        bytes ECDSA_secp256k1;
        address delegatableContractId;
    }

    /// @notice Associates `token` with `account`. The caller must be `account`.
    /// @param account The account, here the vault itself.
    /// @param token The HTS token.
    /// @return responseCode The Hedera response code.
    function associateToken(
        address account,
        address token
    ) external returns (int64 responseCode);

    /// @notice Returns one key of `token`.
    /// @param token The HTS token.
    /// @param keyType Key bit: 1 admin, 2 KYC, 4 freeze, 8 wipe, 16 supply, 32 fee, 64 pause.
    /// @return responseCode The Hedera response code.
    /// @return key The key.
    function getTokenKey(
        address token,
        uint256 keyType
    ) external returns (int64 responseCode, KeyValue memory key);
}
