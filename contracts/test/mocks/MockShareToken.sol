// SPDX-License-Identifier: GPL-3.0-only
pragma solidity 0.8.30;

import {ERC20} from "@openzeppelin/contracts/token/ERC20/ERC20.sol";

/// @notice The KYC table of the mock HTS.
interface IKycTable {
    /// @notice Whether KYC was granted.
    /// @param token The token.
    /// @param account The account.
    /// @return True if granted.
    function kyc(
        address token,
        address account
    ) external view returns (bool);
}

/// @title MockShareToken
/// @notice The HTS mHBAR token as an ERC-20 facade. Only the mock HTS (0x167) mints and burns.
/// A transfer to an account without KYC reverts, as HTS does when a KYC key is set.
contract MockShareToken is ERC20 {
    address public immutable hts;
    address public immutable treasury;

    constructor(
        address hts_,
        address treasury_
    ) ERC20("Merc HBAR share", "mHBAR") {
        (hts, treasury) = (hts_, treasury_);
    }

    function decimals() public pure override returns (uint8) {
        return 8;
    }

    function mintTreasury(
        uint256 amount
    ) external {
        require(msg.sender == hts, "hts only");
        _mint(treasury, amount);
    }

    function burnTreasury(
        uint256 amount
    ) external {
        require(msg.sender == hts, "hts only");
        _burn(treasury, amount);
    }

    function _update(
        address from,
        address to,
        uint256 value
    ) internal override {
        if (to != address(0) && to != treasury) {
            require(IKycTable(hts).kyc(address(this), to), "TOKEN_NOT_KYCED");
        }
        super._update(from, to, value);
    }
}
