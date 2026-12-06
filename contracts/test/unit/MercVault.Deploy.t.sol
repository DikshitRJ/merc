// SPDX-License-Identifier: GPL-3.0-only
pragma solidity 0.8.30;

import {Initializable} from "@openzeppelin/contracts-upgradeable/proxy/utils/Initializable.sol";
import {ERC1967Proxy} from "@openzeppelin/contracts/proxy/ERC1967/ERC1967Proxy.sol";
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
/// Forge runs only the implementation deploy. The proxy creation and the configure calls go out
/// with cast, so the tests replay the planned calls the way cast sends them (issue 73).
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

    /// Creates the proxy the way `ops.sh deploy` does: the forge phase deploys the
    /// implementation, then the planned creation code is sent as a plain contract creation.
    function _deployProxy() internal returns (address proxy, address impl) {
        impl = deployer.run();
        bytes memory code = deployer.proxyCreationCode(impl);
        assembly {
            proxy := create(0, add(code, 0x20), mload(code))
        }
        require(proxy != address(0), "proxy creation failed");
    }

    /// Replays planned calls from `from`, the way `cast send` sends them.
    function _send(
        address from,
        Configure.Call[] memory calls
    ) internal {
        for (uint256 i = 0; i < calls.length; ++i) {
            vm.deal(from, from.balance + calls[i].value);
            vm.prank(from);
            (bool ok,) = calls[i].to.call{value: calls[i].value}(calls[i].data);
            assertTrue(ok, "planned call failed");
        }
    }

    /// Scenario: local deploy. The proxy reports the agent and guardian roles and the limits.
    function test_deploy_fromEnvSetsRolesAndLimits() external {
        (address proxy, address impl) = _deployProxy();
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
        deployer.deployImplementation(p);
    }

    function test_deploy_rejectsZeroAddresses() external {
        Deploy.Params memory p = deployer.paramsFromEnv();
        p.positionNft = address(0);
        vm.expectRevert(abi.encodeWithSelector(Deploy.DeployBadParam.selector, "positionNft"));
        deployer.deployImplementation(p);
    }

    function test_deploy_rejectsBadLimits() external {
        Deploy.Params memory p = deployer.paramsFromEnv();
        p.limits.inventoryNavBps = 10_001;
        vm.expectRevert(abi.encodeWithSelector(Deploy.DeployBadParam.selector, "inventoryNavBps"));
        deployer.deployImplementation(p);
        p = deployer.paramsFromEnv();
        p.limits.heartbeatTimeout = 0;
        vm.expectRevert(abi.encodeWithSelector(Deploy.DeployBadParam.selector, "heartbeatTimeout"));
        deployer.deployImplementation(p);
    }

    /// Configure: HBARX is configured, xSAUCE is skipped without a pool, the switch and the
    /// watchdog schedule start.
    function test_configure_configuresTokensAndStartsSafety() external {
        (address proxy,) = _deployProxy();
        MercVault vault = MercVault(payable(proxy));
        vm.setEnv("VAULT_ADDRESS", vm.toString(proxy));

        _send(guardian, configure.planGuardian());
        _send(agent, configure.planAgent());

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
        (address proxy,) = _deployProxy();
        MercVault vault = MercVault(payable(proxy));
        vm.setEnv("VAULT_ADDRESS", vm.toString(proxy));
        bytes memory key = KYC_KEY;

        vm.recordLogs();
        _send(guardian, configure.planGuardian());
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
        assertEq(configure.planGuardian().length, 2, "no second createShareToken is planned");
        assertEq(vault.shareToken(), first);
    }

    function test_configure_xsauceWhenPoolIsSet() external {
        (address proxy,) = _deployProxy();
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

    /// Issue 73: the plan lists every call in order, with the HTS fee on createShareToken only.
    function test_configure_plansTheGuardianCallsInOrder() external {
        (address proxy,) = _deployProxy();
        vm.setEnv("VAULT_ADDRESS", vm.toString(proxy));

        Configure.Call[] memory calls = configure.planGuardian();

        assertEq(calls.length, 3, "HBARX, SAUCE oracle, share token (xSAUCE has no pool)");
        assertEq(
            calls[0].data,
            abi.encodeCall(MercVault.setTokenConfig, (address(hbarx), configure.hbarxConfig()))
        );
        assertEq(
            calls[1].data,
            abi.encodeCall(MercVault.setSauceOracle, (address(sauce), address(saucePool)))
        );
        assertEq(calls[2].data, abi.encodeCall(MercVault.createShareToken, (KYC_KEY)));
        assertEq(calls[0].value, 0);
        assertEq(calls[1].value, 0);
        assertEq(calls[2].value, 1_000_000_000, "MHBAR_CREATE_FEE, in the unit of the RPC");
        for (uint256 i = 0; i < calls.length; ++i) {
            assertEq(calls[i].to, proxy);
        }
        Configure.Call[] memory agentCalls = configure.planAgent();
        assertEq(agentCalls.length, 2);
        assertEq(agentCalls[0].data, abi.encodeCall(MercVault.heartbeat, ()));
        assertEq(agentCalls[1].data, abi.encodeCall(MercVault.watchdog, ()));
    }

    /// Issue 73: the proxy creation code is the ERC1967Proxy code with (impl, initialize data).
    function test_deploy_proxyCreationCodeCarriesTheImplementationAndInitData() external view {
        address impl = address(0xBEEF);
        bytes memory code = deployer.proxyCreationCode(impl);
        bytes memory expectedTail = abi.encode(impl, deployer.initData(deployer.paramsFromEnv()));
        bytes memory head = type(ERC1967Proxy).creationCode;
        assertEq(code.length, head.length + expectedTail.length);
        assertEq(keccak256(code), keccak256(bytes.concat(head, expectedTail)));
    }

    function test_deploy_proxyCreationCodeRejectsAZeroImplementation() external {
        vm.expectRevert(abi.encodeWithSelector(Deploy.DeployBadParam.selector, "implementation"));
        deployer.proxyCreationCode(address(0));
    }

    /// Issue 73: forge runs the implementation deploy and the plans with nothing at 0x167 and
    /// 0x16b, the state of its local EVM on Hedera. Only cast reaches the system contracts.
    function test_forgePhasesRunWithNothingAtTheSystemContracts() external {
        (address proxy,) = _deployProxy();
        vm.setEnv("VAULT_ADDRESS", vm.toString(proxy));
        vm.etch(HTS, "");
        vm.etch(HSS, "");
        assertEq(HTS.code.length, 0);
        assertEq(HSS.code.length, 0);

        address impl = deployer.run();
        assertGt(impl.code.length, 0, "implementation constructor needs no system contract");
        assertGt(deployer.proxyCreationCode(impl).length, 0);
        deployer.printProxyCreationCode(impl);
        assertEq(configure.planGuardian().length, 3);
        assertEq(configure.planAgent().length, 2);
        configure.printGuardianCalls();
        configure.printAgentCalls();
    }

    /// Issue 73: the proxy creation reverts on a chain without HTS. This is why forge cannot send
    /// it.
    function test_proxyCreationNeedsHts() external {
        address impl = deployer.run();
        bytes memory code = deployer.proxyCreationCode(impl);
        vm.etch(HTS, "");
        address proxy;
        assembly {
            proxy := create(0, add(code, 0x20), mload(code))
        }
        assertEq(proxy, address(0), "initialize reaches HTS, so forge cannot run it locally");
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
