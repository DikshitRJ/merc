// SPDX-License-Identifier: MIT
pragma solidity 0.8.30;

import {Initializable} from "@openzeppelin/contracts-upgradeable/proxy/utils/Initializable.sol";
import {ERC1967Utils} from "@openzeppelin/contracts/proxy/ERC1967/ERC1967Utils.sol";
import {Test} from "forge-std/Test.sol";
import {Vm} from "forge-std/Vm.sol";
import {Configure} from "script/Configure.s.sol";
import {Deploy} from "script/Deploy.s.sol";
import {MercScript} from "script/MercScript.sol";
import {MercVault} from "src/MercVault.sol";
import {IMercVault} from "src/interfaces/IMercVault.sol";
import {RangeMath} from "src/libraries/RangeMath.sol";
import {MockERC20} from "test/mocks/MockERC20.sol";
import {MockHSS} from "test/mocks/MockHSS.sol";
import {MockHTS} from "test/mocks/MockHTS.sol";
import {MockInfinityPool} from "test/mocks/MockInfinityPool.sol";
import {MockPositionManager} from "test/mocks/MockPositionManager.sol";
import {MockSaucerPool} from "test/mocks/MockSaucerPool.sol";
import {MockStader} from "test/mocks/MockStader.sol";

/// @title MercVaultDeployTest
/// @notice Runs Deploy.s.sol and Configure.s.sol from deploy/.env names against a local chain with
/// the HTS and HSS mocks etched at 0x167 and 0x16b (spec vault-deployment: scripted deployment).
contract MercVaultDeployTest is Test {
    address internal constant HTS = address(0x167);
    address internal constant HSS = address(0x16b);
    uint256 internal constant RATE = 130_000_000;
    bytes internal constant KYC_KEY =
        hex"02aabbccddeeff00112233445566778899aabbccddeeff00112233445566778899";

    address internal agent = makeAddr("agent");
    address internal guardian = makeAddr("guardian");
    address internal lpNft = address(4_054_027); // long-zero form of 0.0.4054027

    MockPositionManager internal npm;
    MockStader internal stader;
    MockInfinityPool internal infinity;
    MockERC20 internal hbarx;
    MockERC20 internal whbar;
    MockERC20 internal sauce;
    MockERC20 internal xsauce;
    MockSaucerPool internal hbarxPool;
    MockSaucerPool internal saucePool;
    Deploy internal deployer;
    Configure internal configure;

    function setUp() external {
        vm.warp(1_765_000_000);
        vm.etch(HTS, address(new MockHTS()).code);
        vm.etch(HSS, address(new MockHSS()).code);
        npm = new MockPositionManager();
        stader = new MockStader();
        stader.setRate(RATE);
        infinity = new MockInfinityPool();
        hbarx = new MockERC20("HBARX", 8);
        whbar = new MockERC20("WHBAR", 8);
        sauce = new MockERC20("SAUCE", 6);
        xsauce = new MockERC20("XSAUCE", 6);
        hbarxPool = new MockSaucerPool(address(hbarx), address(whbar), 1500, 30);
        hbarxPool.setSqrtPrice(RangeMath.sqrtPriceFromPrice(RATE, false));
        saucePool = new MockSaucerPool(address(sauce), address(whbar), 3000, 60);
        saucePool.setTwapTick(16_094);
        vm.deal(guardian, 100e8);
        deployer = new Deploy();
        configure = new Configure();
        // Every test sets the same values, so parallel tests never race on the environment.
        _setEnv();
    }

    /// Scenario: local deploy. The proxy reports the agent and guardian roles and the limits.
    function test_deploy_fromEnvSetsRolesAndLimits() external {
        (address proxy, address impl) = deployer.run();
        MercVault vault = MercVault(payable(proxy));

        assertTrue(vault.hasRole(vault.AGENT_ROLE(), agent));
        assertTrue(vault.hasRole(vault.GUARDIAN_ROLE(), guardian));
        assertTrue(vault.hasRole(vault.DEFAULT_ADMIN_ROLE(), guardian));
        assertFalse(vault.hasRole(vault.GUARDIAN_ROLE(), agent));
        assertFalse(vault.hasRole(vault.DEFAULT_ADMIN_ROLE(), agent));
        assertFalse(vault.hasRole(vault.DEFAULT_ADMIN_ROLE(), address(deployer)));

        IMercVault.Limits memory l = vault.limits();
        assertEq(l.inventoryNavBps, 3000);
        assertEq(l.dailyLossBps, 200);
        assertEq(l.maxPoolDiscountBps, 500);
        assertEq(l.performanceFeeBps, 2000);
        assertEq(l.minMargin, 1_000_000);
        assertEq(l.guardianAbove, 50_000e8);
        assertEq(l.depositCap, 1000e8);
        assertEq(l.windDownFloor, 10e8);
        assertEq(l.heartbeatTimeout, 600);
        assertEq(l.deadManDelay, 900);
        assertEq(l.watchdogInterval, 300);

        // The proxy points at a linked, locked implementation.
        bytes32 slot = vm.load(proxy, ERC1967Utils.IMPLEMENTATION_SLOT);
        assertEq(address(uint160(uint256(slot))), impl);
        vm.expectRevert(Initializable.InvalidInitialization.selector);
        MercVault(payable(impl)).initialize(agent, guardian, l, address(npm), lpNft);
        // initialize associated the vault with the position NFT token.
        assertTrue(MockHTS(HTS).associated(proxy, lpNft));
    }

    function test_deploy_rejectsAgentEqualToGuardian() external {
        Deploy.Params memory p = deployer.paramsFromEnv();
        p.agent = p.guardian;
        vm.expectRevert(abi.encodeWithSelector(Deploy.DeployBadParam.selector, "agent"));
        deployer.deploy(p);
    }

    function test_deploy_rejectsZeroAddresses() external {
        Deploy.Params memory p = deployer.paramsFromEnv();
        p.positionNft = address(0);
        vm.expectRevert(abi.encodeWithSelector(Deploy.DeployBadParam.selector, "positionNft"));
        deployer.deploy(p);
    }

    function test_deploy_rejectsBadLimits() external {
        Deploy.Params memory p = deployer.paramsFromEnv();
        p.limits.inventoryNavBps = 10_001;
        vm.expectRevert(abi.encodeWithSelector(Deploy.DeployBadParam.selector, "inventoryNavBps"));
        deployer.deploy(p);
        p = deployer.paramsFromEnv();
        p.limits.heartbeatTimeout = 0;
        vm.expectRevert(abi.encodeWithSelector(Deploy.DeployBadParam.selector, "heartbeatTimeout"));
        deployer.deploy(p);
    }

    /// Configure: HBARX is configured, xSAUCE is skipped without a pool, the switch and the
    /// watchdog schedule start.
    function test_configure_configuresTokensAndStartsSafety() external {
        (address proxy,) = deployer.run();
        MercVault vault = MercVault(payable(proxy));
        vm.setEnv("VAULT_ADDRESS", vm.toString(proxy));

        configure.run();

        assertEq(vault.rateOf(address(hbarx)), RATE);
        vm.expectRevert(
            abi.encodeWithSelector(IMercVault.TokenNotEnabled.selector, address(xsauce))
        );
        vault.rateOf(address(xsauce));

        (uint64 last, uint64 deadline) = vault.heartbeatInfo();
        assertEq(last, block.timestamp);
        assertEq(deadline, block.timestamp + 900);
        // One schedule for the switch, one for the next watchdog run.
        assertEq(MockHSS(HSS).count(), 2);
        assertFalse(vault.buyPaused(address(hbarx)));
    }

    /// Configure: the SAUCE oracle and the share token are created when their env names are set.
    function test_configure_createsTheShareTokenAndSetsTheSauceOracle() external {
        (address proxy,) = deployer.run();
        MercVault vault = MercVault(payable(proxy));
        vm.setEnv("VAULT_ADDRESS", vm.toString(proxy));
        bytes memory key = KYC_KEY;

        vm.recordLogs();
        configure.runGuardian();
        // Review finding (ops review): the oracle step must run, not only the token step.
        Vm.Log[] memory logs = vm.getRecordedLogs();
        uint256 oracleEvents;
        for (uint256 i = 0; i < logs.length; ++i) {
            if (logs[i].topics[0] != IMercVault.SauceOracleSet.selector) continue;
            ++oracleEvents;
            assertEq(logs[i].emitter, proxy);
            assertEq(address(uint160(uint256(logs[i].topics[1]))), address(sauce));
            assertEq(address(uint160(uint256(logs[i].topics[2]))), address(saucePool));
        }
        assertEq(oracleEvents, 1, "Configure set the SAUCE oracle once");

        assertEq(vault.shareToken(), MockHTS(HTS).lastToken());
        assertEq(MockHTS(HTS).lastKycKey(), key);
        assertEq(MockHTS(HTS).lastValue(), 10e8);
        // A second run does not create another token.
        address first = vault.shareToken();
        configure.runGuardian();
        assertEq(vault.shareToken(), first);
    }

    function test_configure_xsauceWhenPoolIsSet() external {
        (address proxy,) = deployer.run();
        MercVault vault = MercVault(payable(proxy));
        MockSaucerPool xsaucePool = new MockSaucerPool(address(sauce), address(xsauce), 1500, 30);
        sauce.mint(address(infinity), 1_120_000e6);
        xsauce.mint(address(0xdead), 1_000_000e6);
        IMercVault.TokenConfig memory cfg = configure.xsauceConfig();
        cfg.pool = address(xsaucePool);

        address token = configure.xsauceToken();
        vm.prank(guardian);
        vault.setTokenConfig(token, cfg);

        assertEq(vault.rateOf(address(xsauce)), 112_000_000);
    }

    function test_parseHederaAddress_acceptsEvmAndLongZeroForms() external view {
        assertEq(configure.parseHederaAddress("0.0.1412503"), address(1_412_503));
        assertEq(
            configure.parseHederaAddress("0x0000000000000000000000000000000000158D97"),
            address(0x158d97)
        );
    }

    function test_parseHederaAddress_rejectsBadIds() external {
        vm.expectRevert(abi.encodeWithSelector(MercScript.BadHederaId.selector, "0.1.5"));
        configure.parseHederaAddress("0.1.5");
        vm.expectRevert(abi.encodeWithSelector(MercScript.BadHederaId.selector, "5"));
        configure.parseHederaAddress("5");
        vm.expectRevert(abi.encodeWithSelector(MercScript.BadHederaId.selector, "0.0.0"));
        configure.parseHederaAddress("0.0.0");
    }

    function _setEnv() internal {
        vm.setEnv("AGENT_EVM_ADDRESS", vm.toString(agent));
        vm.setEnv("GUARDIAN_EVM_ADDRESS", vm.toString(guardian));
        vm.setEnv("SAUCERSWAP_V2_POSITION_MANAGER", vm.toString(address(npm)));
        vm.setEnv("SAUCERSWAP_V2_LP_NFT_TOKEN_ID", "0.0.4054027");
        vm.setEnv("LIMIT_INVENTORY_NAV_BPS", "3000");
        vm.setEnv("LIMIT_DAILY_LOSS_BPS", "200");
        vm.setEnv("LIMIT_MAX_POOL_DISCOUNT_BPS", "500");
        vm.setEnv("LIMIT_PERFORMANCE_FEE_BPS", "2000");
        vm.setEnv("MARGIN_M_E8", "1000000");
        vm.setEnv("LIMIT_GUARDIAN_ABOVE_HBAR", "50000");
        vm.setEnv("LIMIT_DEPOSIT_CAP_HBAR", "1000");
        vm.setEnv("LIMIT_WIND_DOWN_FLOOR_HBAR", "10");
        vm.setEnv("HEARTBEAT_TIMEOUT_SECS", "600");
        vm.setEnv("DEAD_MAN_DELAY_SECS", "900");
        vm.setEnv("WATCHDOG_INTERVAL_SECS", "300");
        vm.setEnv("HBARX_TOKEN_ID", vm.toString(address(hbarx)));
        vm.setEnv("WHBAR_TOKEN_ID", vm.toString(address(whbar)));
        vm.setEnv("SAUCE_TOKEN_ID", vm.toString(address(sauce)));
        vm.setEnv("XSAUCE_TOKEN_ID", vm.toString(address(xsauce)));
        vm.setEnv("STADER_STAKING_CONTRACT", vm.toString(address(stader)));
        vm.setEnv("INFINITY_POOL_CONTRACT", vm.toString(address(infinity)));
        vm.setEnv("SAUCERSWAP_V2_POOL_HBARX_WHBAR", vm.toString(address(hbarxPool)));
        vm.setEnv("SAUCERSWAP_V2_POOL_XSAUCE_SAUCE", "0x");
        vm.setEnv("SAUCERSWAP_V2_POOL_SAUCE_WHBAR", vm.toString(address(saucePool)));
        vm.setEnv("GUARDIAN_KYC_PUBLIC_KEY", vm.toString(KYC_KEY));
        vm.setEnv("MHBAR_CREATE_FEE", "1000000000");
    }
}
