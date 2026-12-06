// SPDX-License-Identifier: GPL-3.0-only
pragma solidity 0.8.30;

import {IERC20} from "@openzeppelin/contracts/token/ERC20/IERC20.sol";
import {MercVault} from "src/MercVault.sol";
import {IMercVault} from "src/interfaces/IMercVault.sol";
import {TestnetStader} from "src/testnet/TestnetStader.sol";
import {MockHTS} from "test/mocks/MockHTS.sol";
import {MockSaucerPool} from "test/mocks/MockSaucerPool.sol";
import {VaultTestBase} from "test/utils/VaultTestBase.sol";

/// @title TestnetStaderVaultTest
/// @notice MercVault stakes and redeems HBARX through the testnet Stader stand-in, which keeps
/// the per-caller request index (vault withdrawal id minus one) that the vault relies on.
contract TestnetStaderVaultTest is VaultTestBase {
    TestnetStader internal tStader;
    IERC20 internal tHbarx;
    MockSaucerPool internal tPool;
    MercVault internal tVault;

    function setUp() public override {
        super.setUp();
        tStader = new TestnetStader(RATE, 1 hours);
        tStader.createToken{value: 20e8}();
        tStader.fund{value: 1_000_000e8}();
        tHbarx = IERC20(tStader.token());
        // The mock HTS wants a KYC grant before a token reaches a non-treasury account.
        MockHTS(HTS).setKyc(address(tHbarx), address(this), true);
        tPool = new MockSaucerPool(address(tHbarx), address(whbar), 1500, 30);
        _setPoolPrice(tPool, address(tHbarx), RATE);
        tVault = _newVault();
        MockHTS(HTS).setKyc(address(tHbarx), address(tVault), true);
        vm.deal(address(tVault), BASE_HBAR);
        whbar.mint(address(tVault), 1_000_000e8);
        sauce.mint(address(tVault), 1_000_000e6);
        vm.prank(guardian);
        tVault.setTokenConfig(
            address(tHbarx),
            IMercVault.TokenConfig({
                underlying: address(whbar),
                pool: address(tPool),
                stakingTarget: address(tStader),
                instantRedeem: false,
                enabled: true
            })
        );
    }

    /// Scenario: the vault stakes through the stand-in, redeems, and collects native HBAR at the
    /// lower rate once the delay has passed.
    function test_vaultStakesRedeemsAndCollectsThroughTestnetStader() external {
        vm.prank(agent);
        uint256 minted = tVault.mintAtValue(address(tHbarx), 1300e8);
        assertEq(minted, 1000e8, "1300 HBAR / R 1.30");
        assertEq(tHbarx.balanceOf(address(tVault)), 1000e8);

        vm.prank(agent);
        uint256 id = tVault.redeem(address(tHbarx), 600e8);
        assertEq(id, 1);
        assertEq(tStader.requestCount(address(tVault)), 1, "request index is id - 1");
        assertEq(tHbarx.balanceOf(address(tVault)), 400e8);
        assertEq(tHbarx.totalSupply(), 400e8, "the stand-in burned what it took");
        assertEq(tHbarx.allowance(address(tVault), address(tStader)), 0, "no allowance left");

        tStader.setRate(120_000_000); // R falls while unbonding
        IMercVault.Withdrawal memory w = tVault.withdrawalOf(id);
        vm.warp(w.readyAt);
        uint256 before = address(tVault).balance;
        tVault.completeWithdrawal(id);
        assertEq(address(tVault).balance - before, 720e8, "600 HBARX * min(R 1.30, R 1.20)");
        assertTrue(tVault.withdrawalOf(id).done);
    }
}
