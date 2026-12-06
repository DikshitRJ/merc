// SPDX-License-Identifier: GPL-3.0-only
pragma solidity 0.8.30;

import {ERC1967Proxy} from "@openzeppelin/contracts/proxy/ERC1967/ERC1967Proxy.sol";
import {Test} from "forge-std/Test.sol";
import {MercVault} from "src/MercVault.sol";
import {IMercVault} from "src/interfaces/IMercVault.sol";
import {FixedPoint} from "src/libraries/FixedPoint.sol";
import {RangeMath} from "src/libraries/RangeMath.sol";
import {MockERC20} from "test/mocks/MockERC20.sol";
import {MockExchangeRate} from "test/mocks/MockExchangeRate.sol";
import {MockHSS} from "test/mocks/MockHSS.sol";
import {MockHTS} from "test/mocks/MockHTS.sol";
import {MockInfinityPool} from "test/mocks/MockInfinityPool.sol";
import {MockPositionManager} from "test/mocks/MockPositionManager.sol";
import {MockSaucerPool} from "test/mocks/MockSaucerPool.sol";
import {MockStader} from "test/mocks/MockStader.sol";

/// @title VaultTestBase
/// @notice Deploys MercVault behind a proxy with mocks at 0x167 and 0x16b, an HBARX pool where
/// HBARX is token0 and an xSAUCE pool where xSAUCE is token1.
abstract contract VaultTestBase is Test {
    address internal constant HTS = address(0x167);
    address internal constant HSS = address(0x16b);
    address internal constant EXCHANGE_RATE = address(0x168);
    uint256 internal constant RATE = 130_000_000; // R = 1.30
    uint256 internal constant RHO = 112_000_000; // rho = 1.12
    bytes32 internal constant PROOF = keccak256("card, plan and Lean result");
    /// Mean tick of the SAUCE/WHBAR pool: 1.0001^16094 = 4.9998 tinybars per SAUCE base unit,
    /// which is 0.05 HBAR per SAUCE.
    int24 internal constant SAUCE_TICK = 16_094;
    /// Native HBAR the base vault holds, so the inventory limit (30% of NAV) holds.
    uint256 internal constant BASE_HBAR = 5_000_000e8;

    address internal agent = makeAddr("agent");
    address internal guardian = makeAddr("guardian");
    address internal stranger = makeAddr("stranger");
    address internal lpNft = makeAddr("SSV2-LP");

    MercVault internal vault;
    MockPositionManager internal npm;
    MockStader internal stader;
    MockInfinityPool internal infinity;
    MockERC20 internal hbarx;
    MockERC20 internal whbar;
    MockERC20 internal sauce;
    MockERC20 internal xsauce;
    MockSaucerPool internal hbarxPool;
    MockSaucerPool internal xsaucePool;
    MockSaucerPool internal saucePool;

    function setUp() public virtual {
        vm.warp(1_765_000_000);
        vm.etch(HTS, address(new MockHTS()).code);
        vm.etch(HSS, address(new MockHSS()).code);
        vm.etch(EXCHANGE_RATE, address(new MockExchangeRate()).code);

        hbarx = new MockERC20("HBARX", 8);
        whbar = new MockERC20("WHBAR", 8);
        sauce = new MockERC20("SAUCE", 6);
        xsauce = new MockERC20("XSAUCE", 6);
        stader = new MockStader();
        stader.setRate(RATE);
        stader.setToken(address(hbarx));
        infinity = new MockInfinityPool();
        infinity.setTokens(address(sauce), address(xsauce));
        sauce.mint(address(infinity), 1_120_000e6);
        // Total xSAUCE supply stays 1M (half outside, half for the vault), so rho = 1.12.
        xsauce.mint(address(0xdead), 500_000e6);
        xsauce.mint(address(this), 500_000e6);

        hbarxPool = new MockSaucerPool(address(hbarx), address(whbar), 1500, 30);
        xsaucePool = new MockSaucerPool(address(sauce), address(xsauce), 1500, 30);
        _setPoolPrice(hbarxPool, address(hbarx), RATE);
        _setPoolPrice(xsaucePool, address(xsauce), RHO);
        saucePool = new MockSaucerPool(address(sauce), address(whbar), 3000, 60);
        saucePool.setTwapTick(SAUCE_TICK);
        npm = new MockPositionManager();
        npm.setPool(address(hbarxPool));
        npm.setPool(address(xsaucePool));

        vault = _newVault();

        vm.deal(address(vault), BASE_HBAR);
        whbar.mint(address(vault), 1_000_000e8);
        hbarx.mint(address(vault), 1_000_000e8);
        sauce.mint(address(vault), 1_000_000e6);
        xsauce.transfer(address(vault), 500_000e6);
    }

    /// A fresh proxy with the two tokens and the SAUCE oracle configured and no balances.
    function _newVault() internal returns (MercVault fresh) {
        fresh = _newVaultWithoutOracle();
        vm.prank(guardian);
        fresh.setSauceOracle(address(sauce), address(saucePool));
    }

    /// @notice A fresh proxy with both tokens configured and no SAUCE price oracle.
    /// @return fresh The vault.
    function _newVaultWithoutOracle() internal returns (MercVault fresh) {
        MercVault impl = new MercVault();
        bytes memory init =
            abi.encodeCall(MercVault.initialize, (agent, guardian, _limits(), address(npm), lpNft));
        fresh = MercVault(payable(address(new ERC1967Proxy(address(impl), init))));
        vm.startPrank(guardian);
        fresh.setTokenConfig(address(hbarx), _hbarxConfig());
        fresh.setTokenConfig(address(xsauce), _xsauceConfig());
        vm.stopPrank();
    }

    function _limits() internal pure returns (IMercVault.Limits memory) {
        return IMercVault.Limits({
            inventoryNavBps: 3000,
            dailyLossBps: 200,
            maxPoolDiscountBps: 500,
            performanceFeeBps: 2000,
            minMargin: 1_000_000,
            guardianAbove: 50_000e8,
            depositCap: 0,
            windDownFloor: 0,
            heartbeatTimeout: 600,
            deadManDelay: 900,
            watchdogInterval: 300
        });
    }

    function _hbarxConfig() internal view returns (IMercVault.TokenConfig memory) {
        return IMercVault.TokenConfig({
            underlying: address(whbar),
            pool: address(hbarxPool),
            stakingTarget: address(stader),
            instantRedeem: false,
            enabled: true
        });
    }

    function _xsauceConfig() internal view returns (IMercVault.TokenConfig memory) {
        return IMercVault.TokenConfig({
            underlying: address(sauce),
            pool: address(xsaucePool),
            stakingTarget: address(infinity),
            instantRedeem: true,
            enabled: true
        });
    }

    function _band(
        uint256 lower,
        uint256 upper,
        uint256 amount
    ) internal pure returns (IMercVault.Band memory) {
        return IMercVault.Band(uint128(lower), uint128(upper), amount);
    }

    function _noBand() internal pure returns (IMercVault.Band memory b) {}

    function _hbarxBuy() internal pure returns (IMercVault.Band memory) {
        return _band(127_000_000, 128_500_000, 10_000e8);
    }

    function _hbarxSell() internal pure returns (IMercVault.Band memory) {
        return _band(130_500_000, 132_000_000, 5000e8);
    }

    function _xsauceBuy() internal pure returns (IMercVault.Band memory) {
        return _band(110_000_000, 111_000_000, 10_000e6);
    }

    function _xsauceSell() internal pure returns (IMercVault.Band memory) {
        return _band(112_500_000, 113_500_000, 5000e6);
    }

    function _setAllBands() internal {
        vm.startPrank(agent);
        vault.setBands(address(hbarx), _hbarxBuy(), _hbarxSell(), PROOF);
        vault.setBands(address(xsauce), _xsauceBuy(), _xsauceSell(), PROOF);
        vm.stopPrank();
    }

    function _setPoolPrice(
        MockSaucerPool pool,
        address token,
        uint256 priceE8
    ) internal {
        uint256 poolPx = pool.token0() == token ? priceE8 : FixedPoint.mulDivDown(1e8, 1e8, priceE8);
        pool.setSqrtPrice(RangeMath.sqrtPriceFromPrice(poolPx, false));
    }

    function _positions(
        address token
    ) internal view returns (uint256 buyId, uint256 sellId) {
        return vault.positionsOf(token);
    }

    function _liquidity(
        uint256 id
    ) internal view returns (uint128 liquidity) {
        (,,,,, liquidity,,,) = npm.pos(id);
    }

    function _burned(
        uint256 id
    ) internal view returns (bool burned) {
        (,,,,,,,, burned) = npm.pos(id);
    }

    function _heartbeat() internal returns (address schedule) {
        vm.prank(agent);
        vault.heartbeat();
        return MockHSS(HSS).last();
    }

    /// Runs a scheduled call the way Hedera does: at its second, from the payer (the vault).
    function _runSchedule(
        address schedule
    ) internal {
        MockHSS.Scheduled memory c = MockHSS(HSS).get(schedule);
        assertFalse(c.deleted, "schedule deleted");
        vm.warp(c.second);
        vm.prank(c.payer);
        (bool ok, bytes memory ret) = c.to.call{gas: c.gasLimit}(c.data);
        if (!ok) {
            assembly ("memory-safe") {
                revert(add(ret, 32), mload(ret))
            }
        }
    }
}
