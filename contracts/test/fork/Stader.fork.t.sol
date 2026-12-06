// SPDX-License-Identifier: GPL-3.0-only
pragma solidity 0.8.30;

import {Test} from "forge-std/Test.sol";
import {StaderAdapter} from "src/adapters/StaderAdapter.sol";
import {IStader} from "src/interfaces/IStader.sol";
import {HederaTokens} from "src/libraries/HederaTokens.sol";

/// @title StakeProbe
/// @notice Does what the vault will do in M5: associates itself with HBARX, then stakes the HBAR
/// it was sent. Returns both call results, the association code, its HBARX balance and the stake
/// revert data as its runtime code, so an eth_call contract creation on Hedera reports them.
contract StakeProbe {
    constructor(
        address stader,
        address hbarx
    ) payable {
        (bool ok1, bytes memory a) = address(0x167)
            .call(abi.encodeWithSignature("associateToken(address,address)", address(this), hbarx));
        (bool ok2, bytes memory e) =
            stader.call{value: msg.value}(abi.encodeWithSignature("stake()"));
        (, bytes memory b) =
            hbarx.staticcall(abi.encodeWithSignature("balanceOf(address)", address(this)));
        bytes memory ret = abi.encode(
            ok1,
            a.length == 32 ? abi.decode(a, (int256)) : int256(-1),
            ok2,
            b.length == 32 ? abi.decode(b, (uint256)) : 0,
            e
        );
        assembly {
            return(add(ret, 32), mload(ret))
        }
    }
}

/// @title StaderForkTest
/// @notice Reads the real Stader contract on Hedera mainnet (Day-1 question: Stader from a
/// contract). Run with --fork-url https://mainnet.hashio.io/api.
contract StaderForkTest is Test {
    /// Stader HBARX staking contract 0.0.1412503 (treasury of HBARX 0.0.834116).
    address internal constant STADER = 0x0000000000000000000000000000000000158d97;
    /// HBARX, token 0.0.834116, 8 decimals.
    address internal constant HBARX = 0x00000000000000000000000000000000000cbA44;
    /// Account 0.0.2 (network treasury), a stable large HBAR balance to simulate from.
    address internal constant FUNDED = 0x0000000000000000000000000000000000000002;

    /// R read by Hedera itself (eth_call through the relay) is 1e8 scale and above 1.4.
    function test_rateOnHederaIsEightDecimals() external {
        uint256 live = _liveRate();
        assertGt(live, 140_000_000);
        assertLt(live, 300_000_000);
    }

    /// On a Foundry fork the same call reads 1e10 times higher: Stader divides its native
    /// balance, which the relay reports in weibars. Never trust R from a fork.
    function test_rateOnForkIsInflatedByWeibars() external {
        uint256 local = StaderAdapter.rate(STADER);
        assertApproxEqRel(local / 1e10, _liveRate(), 0.001e18);
    }

    /// A contract can stake: after it associates itself with HBARX, stake() mints HBARX to it at
    /// R. The relay takes eth_call value in weibars (1 HBAR = 1e18).
    function test_contractCanStakeAfterAssociating() external {
        uint256 rate = _liveRate();
        bytes memory data =
            abi.encodePacked(type(StakeProbe).creationCode, abi.encode(STADER, HBARX));
        string memory params = string.concat(
            '[{"from":"',
            vm.toString(FUNDED),
            '","data":"',
            vm.toString(data),
            '","value":"0x8ac7230489e80000","gas":"0x2dc6c0"},"latest"]'
        );
        (bool associated, int256 rc, bool staked, uint256 hbarx,) =
            abi.decode(vm.rpc("eth_call", params), (bool, int256, bool, uint256, bytes));
        assertTrue(associated);
        assertEq(rc, int256(HederaTokens.SUCCESS));
        assertTrue(staked);
        // 10 HBAR (1e9 tinybars) buys 1e9 * 1e8 / R HBARX base units.
        assertApproxEqRel(hbarx, uint256(10e8) * 1e8 / rate, 0.001e18);
    }

    /// The watchdog reads the deleted and paused flags from HTS getTokenInfo. The decoder reads
    /// the real HBARX TokenInfo from Hedera: not deleted, not paused.
    function test_tokenStatusDecodesRealTokenInfo() external {
        string memory params = string.concat(
            '[{"to":"0x0000000000000000000000000000000000000167","data":"',
            vm.toString(abi.encodeWithSelector(HederaTokens.GET_TOKEN_INFO, HBARX)),
            '","gas":"0x2dc6c0"},"latest"]'
        );
        (bool ok, bool deleted, bool paused) = HederaTokens.tokenStatus(vm.rpc("eth_call", params));
        assertTrue(ok);
        assertFalse(deleted);
        assertFalse(paused);
    }

    function _liveRate() internal returns (uint256) {
        string memory params = string.concat(
            '[{"to":"',
            vm.toString(STADER),
            '","data":"',
            vm.toString(abi.encodeCall(IStader.getExchangeRate, ())),
            '"},"latest"]'
        );
        return abi.decode(vm.rpc("eth_call", params), (uint256));
    }
}
