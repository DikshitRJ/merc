// SPDX-License-Identifier: MIT
pragma solidity 0.8.30;

import {IHederaTokenService as HtsFull} from "hedera-forking/IHederaTokenService.sol";
import {IHederaTokenService} from "src/interfaces/IHederaTokenService.sol";

/// @title MockHTS
/// @notice HTS stand-in etched at 0x167. Storage starts empty after `vm.etch`, so zero values
/// mean the default (SUCCESS).
contract MockHTS {
    mapping(address account => mapping(address token => bool)) public associated;
    mapping(address token => uint256) public keyVersion;
    int64 public associateCode;
    mapping(address token => bool) public paused;

    function setPaused(
        address token,
        bool isPaused
    ) external {
        paused[token] = isPaused;
    }

    /// Real TokenInfo ABI from hedera-forking, so the vault decodes the real layout.
    function getTokenInfo(
        address token
    ) external view returns (int64, HtsFull.TokenInfo memory info) {
        info.totalSupply = int64(int256(block.timestamp)); // changes all the time, never hashed
        info.pauseStatus = paused[token];
        return (22, info);
    }

    function setAssociateCode(
        int64 code
    ) external {
        associateCode = code;
    }

    function setKeyVersion(
        address token,
        uint256 version
    ) external {
        keyVersion[token] = version;
    }

    function associateToken(
        address account,
        address token
    ) external returns (int64) {
        if (associateCode != 0) return associateCode;
        if (account != msg.sender) return 7; // INVALID_SIGNATURE
        if (associated[account][token]) return 194;
        associated[account][token] = true;
        return 22;
    }

    function getTokenKey(
        address token,
        uint256 keyType
    ) external view returns (int64, IHederaTokenService.KeyValue memory key) {
        key.contractId =
            address(uint160(uint256(keccak256(abi.encode(token, keyType, keyVersion[token])))));
        return (22, key);
    }
}
