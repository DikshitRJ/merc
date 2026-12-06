// SPDX-License-Identifier: GPL-3.0-only
pragma solidity 0.8.30;

import {IMercVault} from "./interfaces/IMercVault.sol";

/// @title MercVaultStorage
/// @author Merc
/// @notice ERC-7201 namespaced storage of MercVault (`merc.storage.MercVault`).
/// @dev Append new fields at the end of `Layout` only. Never reorder or remove a field.
/// Fields for later milestones (RFQ nonces, withdrawals, pooling, books) are declared now so the
/// layout stays stable. Check with `forge inspect MercVault storageLayout` in review.
library MercVaultStorage {
    /// @notice `keccak256(abi.encode(uint256(keccak256("merc.storage.MercVault")) - 1)) &
    /// ~bytes32(uint256(0xff))`.
    bytes32 internal constant SLOT =
        0xc529f06e919d3e10db5d53bd97a66ab9f30d4bea590e7dac1ca343c85455e300;

    /// @notice The live bands of one token and their SaucerSwap V2 positions.
    /// @param buy The buy band as the agent set it.
    /// @param sell The sell band as the agent set it.
    /// @param buyPosition Position NFT serial of the buy band, 0 if none.
    /// @param sellPosition Position NFT serial of the sell band, 0 if none.
    /// @param centerRate Redemption value when the bands were set or recentered, 1e8.
    struct BandState {
        IMercVault.Band buy;
        IMercVault.Band sell;
        uint256 buyPosition;
        uint256 sellPosition;
        uint256 centerRate;
    }

    /// @notice An mHBAR redemption waiting for the next settle (pooling, M6). Its id is its index
    /// plus one.
    /// @param holder The holder.
    /// @param shares mHBAR locked.
    struct WithdrawRequest {
        address holder;
        uint256 shares;
    }

    /// @notice All vault state. See docs/contracts/MercVault.md section 4.
    /// @param limits Risk limits (guardian).
    /// @param tokens Quoted tokens.
    /// @param bands Bands and positions per token.
    /// @param buyPaused Set by pulls and trips, cleared by `resume`.
    /// @param lastRate Last recorded R or rho per token, 1e8.
    /// @param watched Baselines: token-key hash per token, code hash per staking target and pool.
    /// @param nonceUsed RFQ nonces (M5).
    /// @param withdrawals Pending Stader unstakes (M5).
    /// @param withdrawQueue mHBAR redemption requests (M6).
    /// @param entryPrice Weighted entry share price per holder (M6).
    /// @param shareToken mHBAR HTS token (M6).
    /// @param lastHeartbeat Time of the last heartbeat.
    /// @param switchSchedule Pending dead man's switch schedule.
    /// @param switchDeadline Second at which the switch fires.
    /// @param watchdogSchedule Pending scheduled watchdog run.
    /// @param settleSchedule Pending scheduled settle (M6).
    /// @param day Settle counter (M6).
    /// @param dayStartNav NAV at the start of the settle period (M6).
    /// @param stopped Set by `emergencyStop`.
    /// @param windingDown Set by `windDown` (M6).
    /// @param tokenList Every token ever configured, in order.
    /// @param positionManager SaucerSwap V2 NonfungiblePositionManager.
    /// @param positionNft HTS token of the V2 position NFTs (SSV2-LP).
    /// @param watchdogDeadline Second at which the pending watchdog run fires.
    /// @param withdrawalCount Number of Stader unstakes started; the last id (M5, appended).
    /// @param lockedShares mHBAR each holder has locked in the withdraw queue (M6, appended).
    /// @param pendingTokens Token amount unstaked at the issuer and not yet collected (M6).
    /// @param saucePool SaucerSwap V2 SAUCE/WHBAR pool for the SAUCE price (M6, appended).
    /// @param sauceToken The SAUCE token that `saucePool` prices (M6, appended).
    /// @param settleDeadline Second of the pending scheduled settle (M6, appended).
    /// @param queueHead Index of the first unpaid request in `withdrawQueue` (M6, appended).
    /// @param entryShares Shares each holder bought by deposit and still holds. `entryPrice` covers
    /// only these (appended after M6 review).
    struct Layout {
        IMercVault.Limits limits;
        mapping(address token => IMercVault.TokenConfig) tokens;
        mapping(address token => BandState) bands;
        mapping(address token => bool) buyPaused;
        mapping(address token => uint256) lastRate;
        mapping(address target => bytes32) watched;
        mapping(uint64 nonce => bool) nonceUsed;
        mapping(uint256 id => IMercVault.Withdrawal) withdrawals;
        WithdrawRequest[] withdrawQueue;
        mapping(address holder => uint256) entryPrice;
        address shareToken;
        uint64 lastHeartbeat;
        address switchSchedule;
        uint64 switchDeadline;
        address watchdogSchedule;
        address settleSchedule;
        uint256 day;
        uint256 dayStartNav;
        bool stopped;
        bool windingDown;
        address[] tokenList;
        address positionManager;
        address positionNft;
        uint64 watchdogDeadline;
        uint64 withdrawalCount;
        mapping(address holder => uint256) lockedShares;
        mapping(address token => uint256) pendingTokens;
        address saucePool;
        address sauceToken;
        uint64 settleDeadline;
        uint256 queueHead;
        mapping(address holder => uint256) entryShares;
    }

    /// @notice The storage pointer.
    /// @return s The layout at `SLOT`.
    function layout() internal pure returns (Layout storage s) {
        bytes32 slot = SLOT;
        // Assembly is needed to point a storage reference at the ERC-7201 slot.
        assembly ("memory-safe") {
            s.slot := slot
        }
    }
}
