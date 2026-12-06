// SPDX-License-Identifier: GPL-3.0-only
pragma solidity 0.8.30;

import {IERC20} from "@openzeppelin/contracts/token/ERC20/IERC20.sol";
import {Test} from "forge-std/Test.sol";
import {MercVault} from "src/MercVault.sol";

/// @title PoolingHandler
/// @notice Drives deposits, withdraw requests and settles on a vault that holds only native HBAR,
/// plus gifts and losses of HBAR. Ghost variables let the invariants check that no HBAR appears or
/// disappears, and that the share price only falls after a loss.
contract PoolingHandler is Test {
    MercVault internal immutable vault;
    IERC20 internal immutable token;
    address internal immutable guardian;

    /// The holders that the fuzzer picks from.
    address[3] public actors;
    /// HBAR deposited, paid out, given to the vault and lost, in tinybars.
    uint256 public totalIn;
    uint256 public totalOut;
    uint256 public gifts;
    uint256 public losses;
    /// Shares locked in the queue and not yet paid.
    uint256 public lockedShares;
    /// Highest share price seen while no loss had happened.
    uint256 public floorPrice = 1e8;
    /// Set when the price fell without a loss.
    bool public priceFellWithoutLoss;
    bool public lossHappened; // informational: set by the first loss, never read by the check
    /// Call counters.
    mapping(bytes32 action => uint256) public calls;

    constructor(
        MercVault vault_,
        address token_,
        address guardian_
    ) {
        vault = vault_;
        token = IERC20(token_);
        guardian = guardian_;
        actors = [makeAddr("holder1"), makeAddr("holder2"), makeAddr("holder3")];
    }

    /// A holder deposits. KYC is granted in the test setup.
    function deposit(
        uint256 seed,
        uint256 amount
    ) external {
        address actor = actors[seed % 3];
        amount = bound(amount, 1e6, 50_000e8);
        vm.deal(actor, amount);
        vm.prank(actor);
        try vault.deposit{value: amount}() returns (uint256) {
            totalIn += amount;
            ++calls["deposit.ok"];
        } catch {
            vm.deal(actor, 0);
            ++calls["deposit.revert"];
        }
        _track();
    }

    /// A holder locks part of their shares.
    function requestWithdraw(
        uint256 seed,
        uint256 bps
    ) external {
        address actor = actors[seed % 3];
        uint256 shares = token.balanceOf(actor) * bound(bps, 1, 10_000) / 10_000;
        if (shares == 0) return;
        vm.startPrank(actor);
        token.approve(address(vault), shares);
        try vault.requestWithdraw(shares) returns (uint256) {
            lockedShares += shares;
            ++calls["request.ok"];
        } catch {
            ++calls["request.revert"];
        }
        vm.stopPrank();
        _track();
    }

    /// The guardian settles (the agent may settle only when the scheduled run is due). Payouts
    /// are the balance gain of the holders.
    function settle() external {
        uint256 before = _holderBalance();
        uint256 supplyBefore = token.totalSupply();
        vm.prank(guardian);
        try vault.settle() {
            ++calls["settle.ok"];
        } catch {
            ++calls["settle.revert"];
        }
        totalOut += _holderBalance() - before;
        lockedShares -= supplyBefore - token.totalSupply(); // burned shares were locked ones
        _track();
    }

    /// Someone sends HBAR to the vault: the share price rises.
    function gift(
        uint256 amount
    ) external {
        amount = bound(amount, 0, 20_000e8);
        vm.deal(address(vault), address(vault).balance + amount);
        gifts += amount;
        ++calls["gift"];
        _track();
    }

    /// The vault loses HBAR: the share price may fall.
    function lose(
        uint256 amount
    ) external {
        amount = bound(amount, 0, address(vault).balance / 2);
        vm.deal(address(vault), address(vault).balance - amount);
        losses += amount;
        if (amount != 0) lossHappened = true;
        ++calls["lose"];
        // The loss explains this fall only. The floor restarts at the price after the loss, so
        // every later fall without a loss is still caught.
        if (token.totalSupply() != 0) floorPrice = vault.sharePrice();
    }

    /// Records a price fall that no loss explains.
    function _track() internal {
        if (token.totalSupply() == 0) return;
        uint256 price = vault.sharePrice();
        if (price < floorPrice) priceFellWithoutLoss = true;
        else floorPrice = price;
    }

    /// The HBAR the holders own now.
    function _holderBalance() internal view returns (uint256 sum) {
        for (uint256 i = 0; i < 3; ++i) {
            sum += actors[i].balance;
        }
    }
}
