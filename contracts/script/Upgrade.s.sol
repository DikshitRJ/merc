// SPDX-License-Identifier: GPL-3.0-only
pragma solidity 0.8.30;

import {MercScript} from "./MercScript.sol";
import {UUPSUpgradeable} from "@openzeppelin/contracts-upgradeable/proxy/utils/UUPSUpgradeable.sol";
import {ERC1967Utils} from "@openzeppelin/contracts/proxy/ERC1967/ERC1967Utils.sol";
import {Options} from "@openzeppelin/foundry-upgrades/Options.sol";
import {Upgrades} from "@openzeppelin/foundry-upgrades/Upgrades.sol";
import {console} from "forge-std/console.sol";
import {MercVault} from "src/MercVault.sol";

/// @title Upgrade
/// @author Merc
/// @notice Checks the new MercVault code for upgrade safety, deploys it with its linked
/// libraries (the three adapters and Pooling), and upgrades the proxy as the guardian.
/// @dev Usage (needs the human's go-ahead on mainnet):
/// `forge script script/Upgrade.s.sol --rpc-url hedera_testnet --account guardian
/// --sender $GUARDIAN_EVM_ADDRESS --broadcast`.
/// The OpenZeppelin check (the upgrades-core npm package through ffi) allows the linked
/// libraries (`external-library-linking`): they hold no state and run by DELEGATECALL
/// only for MercVault. The check cannot see the ERC-7201 layout in `MercVaultStorage`, so
/// `test/unit/MercVault.Upgrade.t.sol` pins every field to its slot. Run the tests first.
contract Upgrade is MercScript {
    /// @notice The proxy does not point at the new implementation after the upgrade.
    /// @param expected The new implementation.
    /// @param actual The implementation the proxy reports.
    error UpgradeNotApplied(address expected, address actual);

    /// @notice Validates, deploys and upgrades `VAULT_ADDRESS` as `GUARDIAN_EVM_ADDRESS`.
    /// @return impl The new implementation.
    function run() external returns (address impl) {
        address proxy = _envHederaAddress("VAULT_ADDRESS");
        address guardian = _envHederaAddress("GUARDIAN_EVM_ADDRESS");
        validate();
        vm.startBroadcast(guardian);
        impl = address(new MercVault());
        vm.stopBroadcast();
        upgrade(proxy, guardian, impl, "");
        console.log("new MercVault implementation (post to the HCS ops topic):", impl);
    }

    /// @notice The OpenZeppelin options: linked adapter libraries are allowed.
    /// @return opts The options.
    function options() public pure returns (Options memory opts) {
        opts.unsafeAllow = "external-library-linking";
    }

    /// @notice Runs the OpenZeppelin upgrade-safety check on MercVault. Reverts on a finding.
    /// @dev It checks the new code alone. It does not compare with the deployed version.
    function validate() public {
        Upgrades.validateImplementation("MercVault.sol:MercVault", options());
    }

    /// @notice Calls `upgradeToAndCall` on `proxy` as `caller` and checks the result.
    /// @dev The check reads the forge simulation. After a broadcast, confirm the slot on the
    /// network with `cast storage` (docs/contracts/MercVault.md section 9).
    /// @param proxy The MercVault proxy.
    /// @param caller The signer, normally the guardian.
    /// @param impl The new implementation.
    /// @param data Call data run after the upgrade, empty for none.
    function upgrade(
        address proxy,
        address caller,
        address impl,
        bytes memory data
    ) public {
        vm.startBroadcast(caller);
        UUPSUpgradeable(proxy).upgradeToAndCall(impl, data);
        vm.stopBroadcast();
        address actual = address(uint160(uint256(vm.load(proxy, ERC1967Utils.IMPLEMENTATION_SLOT))));
        if (actual != impl) revert UpgradeNotApplied(impl, actual);
    }
}
