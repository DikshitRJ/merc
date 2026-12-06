// SPDX-License-Identifier: GPL-3.0-only
pragma solidity 0.8.30;

import {MercVaultStorage as S} from "src/MercVaultStorage.sol";
import {IMercVault} from "src/interfaces/IMercVault.sol";

/// @title LayoutProbe
/// @notice Writes every field of MercVaultStorage.Layout by name, through the real library
/// accessor, so a test can pin each field to its slot with vm.load. Covers the fields that
/// MercVault has no view or setter for yet.
contract LayoutProbe {
    /// Writes a distinct value into every field except the two stop flags.
    function writeAll(
        address token,
        address holder
    ) external {
        S.Layout storage s = S.layout();
        s.limits = IMercVault.Limits(1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11);
        s.tokens[token] =
            IMercVault.TokenConfig(address(0x11), address(0x12), address(0x13), true, true);
        S.BandState storage b = s.bands[token];
        b.buy = IMercVault.Band(21, 22, 23);
        b.sell = IMercVault.Band(24, 25, 26);
        b.buyPosition = 27;
        b.sellPosition = 28;
        b.centerRate = 29;
        s.buyPaused[token] = true;
        s.lastRate[token] = 31;
        s.watched[token] = bytes32(uint256(32));
        s.nonceUsed[33] = true;
        s.withdrawals[34] = IMercVault.Withdrawal(address(0x35), 36, 37, address(0x38), true);
        s.withdrawQueue.push(S.WithdrawRequest(holder, 39));
        s.entryPrice[holder] = 40;
        s.shareToken = address(0x41);
        s.lastHeartbeat = 42;
        s.switchSchedule = address(0x43);
        s.switchDeadline = 44;
        s.watchdogSchedule = address(0x45);
        s.settleSchedule = address(0x46);
        s.day = 47;
        s.dayStartNav = 48;
        s.tokenList.push(token);
        s.positionManager = address(0x49);
        s.positionNft = address(0x50);
        s.watchdogDeadline = 51;
        s.withdrawalCount = 52;
        s.lockedShares[holder] = 53;
        s.pendingTokens[token] = 54;
        s.saucePool = address(0x55);
        s.sauceToken = address(0x56);
        s.settleDeadline = 57;
        s.queueHead = 58;
        s.entryShares[holder] = 59;
    }

    /// Sets the two packed stop flags, so a test can tell them apart.
    function setFlags(
        bool stopped,
        bool windingDown
    ) external {
        S.Layout storage s = S.layout();
        s.stopped = stopped;
        s.windingDown = windingDown;
    }
}
