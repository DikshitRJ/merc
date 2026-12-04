// SPDX-License-Identifier: MIT
pragma solidity 0.8.30;

import {IHederaTokenService} from "../interfaces/IHederaTokenService.sol";
import {IMercVault} from "../interfaces/IMercVault.sol";

/// @title HederaTokens
/// @author Merc
/// @notice Checked wrappers for the Hedera Token Service system contract at 0x167.
/// @dev HTS returns an `int64` response code instead of reverting. Every state-changing call
/// checks it and reverts with `SystemCallReverted(0x167, code)` unless it is SUCCESS (22). A
/// call that reverts or returns no data counts as UNKNOWN (21).
library HederaTokens {
    /// @notice The HTS system contract.
    address internal constant HTS = address(0x167);
    /// @notice Hedera response code SUCCESS.
    int64 internal constant SUCCESS = 22;
    /// @notice Hedera response code UNKNOWN, used when the call gives no code.
    int64 internal constant UNKNOWN = 21;
    /// @notice Hedera response code TOKEN_ALREADY_ASSOCIATED_TO_ACCOUNT.
    int64 internal constant ALREADY_ASSOCIATED = 194;
    /// @notice Key types the watchdog hashes: admin, KYC, freeze, wipe, supply, fee, pause.
    uint256 internal constant KEY_TYPES = 7;
    /// @notice Selector of HTS `getTokenInfo(address)`, which returns `(int64, TokenInfo)`.
    bytes4 internal constant GET_TOKEN_INFO = 0x1f69565f;

    /// @notice Associates `token` with this contract. An existing association counts as done.
    /// @param token The HTS token.
    function associate(
        address token
    ) internal {
        bytes memory data =
            abi.encodeCall(IHederaTokenService.associateToken, (address(this), token));
        int64 rc = _call(data);
        if (rc != SUCCESS && rc != ALREADY_ASSOCIATED) {
            revert IMercVault.SystemCallReverted(HTS, rc);
        }
    }

    /// @notice Hash of every key of `token`, with the response codes, and of its deleted and
    /// paused flags. Never reverts.
    /// @dev The flags come from `getTokenInfo`. The rest of TokenInfo is left out, because the
    /// total supply changes with every mint.
    /// @param token The HTS token.
    /// @return h The hash.
    function keysHash(
        address token
    ) internal returns (bytes32 h) {
        for (uint256 i = 0; i < KEY_TYPES; ++i) {
            (bool ok, bytes memory ret) =
                HTS.call(abi.encodeCall(IHederaTokenService.getTokenKey, (token, uint256(1) << i)));
            h = keccak256(abi.encode(h, ok, ret));
        }
        (bool called, bytes memory info) = HTS.call(abi.encodeWithSelector(GET_TOKEN_INFO, token));
        (bool read, bool deleted, bool paused) = tokenStatus(called ? info : bytes(""));
        h = keccak256(abi.encode(h, read, deleted, paused));
    }

    /// @notice Reads the deleted and paused flags from `getTokenInfo` return data.
    /// @dev Layout: word 0 is the response code, word 1 the offset of TokenInfo. In TokenInfo,
    /// word 2 is `deleted` and word 4 is `pauseStatus`.
    /// @param ret The return data.
    /// @return ok False if the data is short, the code is not SUCCESS or a flag is not a bool.
    /// @return deleted The token is deleted.
    /// @return paused The token is paused.
    function tokenStatus(
        bytes memory ret
    ) internal pure returns (bool ok, bool deleted, bool paused) {
        if (ret.length < 64) return (false, false, false);
        uint256 code;
        uint256 offset;
        assembly ("memory-safe") {
            code := mload(add(ret, 32))
            offset := mload(add(ret, 64))
        }
        if (code != uint256(int256(SUCCESS)) || offset > ret.length || ret.length - offset < 160) {
            return (false, false, false);
        }
        uint256 d;
        uint256 p;
        assembly ("memory-safe") {
            let info := add(add(ret, 32), offset)
            d := mload(add(info, 64))
            p := mload(add(info, 128))
        }
        if (d > 1 || p > 1) return (false, false, false);
        return (true, d == 1, p == 1);
    }

    /// @notice Calls HTS and reads the response code.
    /// @param data The call data.
    /// @return rc The response code, or UNKNOWN if the call failed.
    function _call(
        bytes memory data
    ) private returns (int64 rc) {
        (bool ok, bytes memory ret) = HTS.call(data);
        if (!ok || ret.length < 32) return UNKNOWN;
        return abi.decode(ret, (int64));
    }
}
