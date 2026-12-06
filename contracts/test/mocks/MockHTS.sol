// SPDX-License-Identifier: GPL-3.0-only
pragma solidity 0.8.30;

import {IHederaTokenService as HtsFull} from "hedera-forking/IHederaTokenService.sol";
import {IHederaTokenService} from "src/interfaces/IHederaTokenService.sol";
import {MockShareToken} from "test/mocks/MockShareToken.sol";

/// @title MockHTS
/// @notice HTS stand-in etched at 0x167. Storage starts empty after `vm.etch`, so zero values
/// mean the default (SUCCESS).
contract MockHTS {
    mapping(address account => mapping(address token => bool)) public associated;
    mapping(address token => uint256) public keyVersion;
    int64 public associateCode;
    mapping(address token => bool) public paused;
    mapping(address token => mapping(address account => bool)) public kyc;
    mapping(address token => address) public treasuryOf;
    /// The last token the vault created, and what the call carried.
    address public lastToken;
    uint256 public lastValue;
    bytes public lastKycKey;
    address public lastSupplyKeyContract;
    int64 public lastDecimals;
    int64 public mintCode;

    function setMintCode(
        int64 code
    ) external {
        mintCode = code;
    }

    /// Test helper: the guardian grants or revokes KYC through a native transaction.
    function setKyc(
        address token,
        address account,
        bool granted
    ) external {
        kyc[token][account] = granted;
    }

    function createFungibleToken(
        IHederaTokenService.HederaToken memory token,
        int64,
        int32 decimals
    ) external payable returns (int64, address) {
        if (msg.value == 0) return (9, address(0)); // INSUFFICIENT_TX_FEE
        MockShareToken t = new MockShareToken(address(this), token.treasury);
        lastToken = address(t);
        lastValue = msg.value;
        lastDecimals = decimals;
        treasuryOf[address(t)] = token.treasury;
        kyc[address(t)][token.treasury] = true;
        for (uint256 i = 0; i < token.tokenKeys.length; ++i) {
            if (token.tokenKeys[i].keyType == 2) {
                lastKycKey = token.tokenKeys[i].key.ECDSA_secp256k1;
            }
            if (token.tokenKeys[i].keyType == 16) {
                lastSupplyKeyContract = token.tokenKeys[i].key.contractId;
            }
        }
        return (22, address(t));
    }

    function mintToken(
        address token,
        int64 amount,
        bytes[] memory
    ) external returns (int64, int64, int64[] memory serials) {
        if (mintCode != 0) return (mintCode, 0, serials);
        if (msg.sender != lastSupplyKeyContract) return (7, 0, serials); // INVALID_SIGNATURE
        MockShareToken(token).mintTreasury(uint256(uint64(amount)));
        return (22, int64(int256(MockShareToken(token).totalSupply())), serials);
    }

    function burnToken(
        address token,
        int64 amount,
        int64[] memory
    ) external returns (int64, int64) {
        if (msg.sender != lastSupplyKeyContract) return (7, 0);
        MockShareToken(token).burnTreasury(uint256(uint64(amount)));
        return (22, int64(int256(MockShareToken(token).totalSupply())));
    }

    function isKyc(
        address token,
        address account
    ) external view returns (int64, bool) {
        return (22, kyc[token][account]);
    }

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
