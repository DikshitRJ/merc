// SPDX-License-Identifier: GPL-3.0-only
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

    /// @notice Token expiry and auto-renew settings.
    /// @param second Expiry second, 0 to let the auto-renew period decide.
    /// @param autoRenewAccount The account that pays renewals.
    /// @param autoRenewPeriod Renewal period in seconds.
    struct Expiry {
        int64 second;
        address autoRenewAccount;
        int64 autoRenewPeriod;
    }

    /// @notice A key of a token to create.
    /// @param keyType Bit mask of key types (1 admin, 2 KYC, 4 freeze, 8 wipe, 16 supply, 32 fee,
    /// 64 pause).
    /// @param key The key.
    struct TokenKey {
        uint256 keyType;
        KeyValue key;
    }

    /// @notice The properties of a token to create.
    /// @param name Token name.
    /// @param symbol Token symbol.
    /// @param treasury Treasury account.
    /// @param memo Token memo.
    /// @param tokenSupplyType True for a finite supply.
    /// @param maxSupply Largest supply when finite.
    /// @param freezeDefault True to freeze new associations.
    /// @param tokenKeys The keys.
    /// @param expiry Expiry and auto-renew settings.
    struct HederaToken {
        string name;
        string symbol;
        address treasury;
        string memo;
        bool tokenSupplyType;
        int64 maxSupply;
        bool freezeDefault;
        TokenKey[] tokenKeys;
        Expiry expiry;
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

    /// @notice Creates a fungible token. The call needs HBAR for the creation fee.
    /// @param token The token properties.
    /// @param initialTotalSupply Supply minted to the treasury.
    /// @param decimals Decimals of the token.
    /// @return responseCode The Hedera response code.
    /// @return tokenAddress The new token.
    function createFungibleToken(
        HederaToken memory token,
        int64 initialTotalSupply,
        int32 decimals
    ) external payable returns (int64 responseCode, address tokenAddress);

    /// @notice Mints fungible tokens to the treasury. The caller needs the supply key.
    /// @param token The HTS token.
    /// @param amount Amount to mint.
    /// @param metadata Empty for a fungible token.
    /// @return responseCode The Hedera response code.
    /// @return newTotalSupply Supply after the mint.
    /// @return serialNumbers Empty for a fungible token.
    function mintToken(
        address token,
        int64 amount,
        bytes[] memory metadata
    ) external returns (int64 responseCode, int64 newTotalSupply, int64[] memory serialNumbers);

    /// @notice Burns fungible tokens from the treasury. The caller needs the supply key.
    /// @param token The HTS token.
    /// @param amount Amount to burn.
    /// @param serialNumbers Empty for a fungible token.
    /// @return responseCode The Hedera response code.
    /// @return newTotalSupply Supply after the burn.
    function burnToken(
        address token,
        int64 amount,
        int64[] memory serialNumbers
    ) external returns (int64 responseCode, int64 newTotalSupply);

    /// @notice Whether KYC was granted to `account` for `token`.
    /// @param token The HTS token.
    /// @param account The account.
    /// @return responseCode The Hedera response code.
    /// @return kycGranted True if KYC is granted.
    function isKyc(
        address token,
        address account
    ) external returns (int64 responseCode, bool kycGranted);
}
