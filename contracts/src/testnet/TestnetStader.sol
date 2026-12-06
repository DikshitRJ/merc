// SPDX-License-Identifier: GPL-3.0-only
pragma solidity 0.8.30;

import {IHederaTokenService} from "../interfaces/IHederaTokenService.sol";
import {IMercVault} from "../interfaces/IMercVault.sol";
import {IStader} from "../interfaces/IStader.sol";
import {HederaTokens} from "../libraries/HederaTokens.sol";
import {IERC20} from "@openzeppelin/contracts/token/ERC20/IERC20.sol";
import {SafeERC20} from "@openzeppelin/contracts/token/ERC20/utils/SafeERC20.sol";

/// @title TestnetStader
/// @author Merc
/// @notice Stand-in for Stader on Hedera testnet, where Stader has no deployment. It makes its
/// own HBARX as a real HTS token, so MercVault can associate it, and it implements `IStader`.
/// @dev For testnet only. The owner sets R (HBAR per HBARX, 1e8) and the unstake delay.
/// - `stake` mints HBARX at R to the caller. `msg.value` is in tinybars.
/// - `unStake` pulls the tokens (the caller approves the exact amount) and burns them.
/// - `withdraw` pays native HBAR at the lower of R at unstake and R now.
/// The contract is the treasury and the supply key of the token, so it is the only minter.
/// Requests are listed per caller, as Stader does: MercVault withdrawal id N is request N - 1.
/// The token has no KYC, freeze or admin key. Fund the contract with `fund` before a withdrawal.
contract TestnetStader is IStader {
    /// @notice One unstake request.
    /// @param amount HBARX taken, base units (8 dp).
    /// @param readyAt Earliest time the HBAR can be collected.
    /// @param rate R when the request was made, 1e8.
    /// @param paid True once `withdraw` paid it.
    struct Request {
        uint256 amount;
        uint256 readyAt;
        uint256 rate;
        bool paid;
    }

    /// @notice 1.0 in the R scale.
    uint256 public constant RATE_SCALE = 1e8;
    /// @notice The longest unstake delay. MercVault schedules the collection one day after the
    /// unstake, so a longer delay would make the scheduled call fail.
    uint256 public constant MAX_DELAY = 1 days;

    /// @notice The account that sets R, the delay and the funds.
    address public immutable owner;
    /// @notice R, HBAR per HBARX, 1e8.
    uint256 public rate;
    /// @notice Seconds between an unstake and the earliest withdrawal.
    uint256 public delay;
    /// @notice The HBARX token (zero until `createToken` ran).
    address public token;

    mapping(address caller => Request[] list) internal _requests;

    /// @notice Emitted when the owner sets R.
    /// @param rate The new R, 1e8.
    event RateSet(uint256 rate);
    /// @notice Emitted when the owner sets the unstake delay.
    /// @param delay The new delay in seconds.
    event DelaySet(uint256 delay);
    /// @notice Emitted when the owner adds HBAR for withdrawals.
    /// @param amount Tinybars added.
    event Funded(uint256 amount);
    /// @notice Emitted when the HBARX token is created.
    /// @param token The new HTS token.
    event TokenCreated(address indexed token);
    /// @notice Emitted on `stake`.
    /// @param account The staker.
    /// @param hbar Tinybars staked.
    /// @param hbarx HBARX minted, base units.
    event Staked(address indexed account, uint256 hbar, uint256 hbarx);
    /// @notice Emitted on `unStake`.
    /// @param account The caller.
    /// @param index Position of the request in the caller's list.
    /// @param hbarx HBARX burned, base units.
    /// @param readyAt Earliest time the HBAR can be collected.
    event Unstaked(address indexed account, uint256 index, uint256 hbarx, uint256 readyAt);
    /// @notice Emitted on `withdraw`.
    /// @param account The caller.
    /// @param index Position of the request in the caller's list.
    /// @param hbar Tinybars paid.
    event Withdrawn(address indexed account, uint256 index, uint256 hbar);

    /// @notice The caller is not the owner.
    error NotOwner();
    /// @notice `createToken` already ran.
    error TokenExists();
    /// @notice `createToken` has not run yet.
    error TokenMissing();
    /// @notice An amount is zero, or a stake is too small to mint one base unit.
    error ZeroAmount();
    /// @notice R is zero.
    error ZeroRate();
    /// @notice The delay is above `MAX_DELAY`.
    /// @param delay The refused delay.
    error DelayTooLong(uint256 delay);
    /// @notice The request is not ready yet.
    /// @param readyAt Earliest time the HBAR can be collected.
    error NotReady(uint256 readyAt);
    /// @notice The request was paid already.
    error AlreadyPaid();
    /// @notice The caller has no request at this index.
    /// @param index The refused index.
    error UnknownRequest(uint256 index);
    /// @notice The HBAR transfer failed, for example because the contract holds too little.
    error PayFailed();

    /// @notice Only the owner passes.
    modifier onlyOwner() {
        if (msg.sender != owner) revert NotOwner();
        _;
    }

    /// @notice Sets the owner to the deployer.
    /// @param rate_ First R, 1e8. Must not be zero.
    /// @param delay_ Unstake delay in seconds, at most `MAX_DELAY`.
    constructor(
        uint256 rate_,
        uint256 delay_
    ) {
        owner = msg.sender;
        _setRate(rate_);
        _setDelay(delay_);
    }

    /// @notice Creates the HBARX token: 8 decimals, no initial supply, this contract as treasury,
    /// supply key and auto-renew account. The whole call value is the HTS creation fee.
    /// @dev Send the fee as `msg.value` (tinybars inside the EVM; the relay takes weibars).
    /// Reverts with `SystemCallReverted(0x167, code)` unless HTS answers SUCCESS.
    /// @return created The new token.
    function createToken() external payable onlyOwner returns (address created) {
        if (token != address(0)) revert TokenExists();
        IHederaTokenService.TokenKey[] memory keys = new IHederaTokenService.TokenKey[](1);
        keys[0] = IHederaTokenService.TokenKey(
            HederaTokens.SUPPLY_KEY,
            IHederaTokenService.KeyValue(false, address(this), "", "", address(0))
        );
        IHederaTokenService.HederaToken memory t = IHederaTokenService.HederaToken({
            name: "HBARX (Merc testnet stand-in)",
            symbol: "HBARX",
            treasury: address(this),
            memo: "Merc testnet stand-in for Stader HBARX",
            tokenSupplyType: false,
            maxSupply: 0,
            freezeDefault: false,
            tokenKeys: keys,
            expiry: IHederaTokenService.Expiry(0, address(this), HederaTokens.AUTO_RENEW_PERIOD)
        });
        (bool ok, bytes memory ret) = HederaTokens.HTS.call{value: msg.value}(
            abi.encodeCall(IHederaTokenService.createFungibleToken, (t, 0, 8))
        );
        int64 rc = HederaTokens.UNKNOWN;
        if (ok && ret.length >= 64) (rc, created) = abi.decode(ret, (int64, address));
        if (rc != HederaTokens.SUCCESS || created == address(0)) {
            revert IMercVault.SystemCallReverted(HederaTokens.HTS, rc);
        }
        token = created;
        emit TokenCreated(created);
    }

    /// @notice Sets R.
    /// @param rate_ HBAR per HBARX, 1e8. Must not be zero.
    function setRate(
        uint256 rate_
    ) external onlyOwner {
        _setRate(rate_);
    }

    /// @notice Sets the delay of new unstake requests. Requests made earlier keep their time.
    /// @param delay_ Seconds, at most `MAX_DELAY`.
    function setDelay(
        uint256 delay_
    ) external onlyOwner {
        _setDelay(delay_);
    }

    /// @notice Adds HBAR that `withdraw` pays out.
    function fund() external payable onlyOwner {
        emit Funded(msg.value);
    }

    /// @inheritdoc IStader
    /// @dev Mints `msg.value * 1e8 / R` HBARX (rounded down) and sends them to the caller, who
    /// must have associated the token. A stake that mints nothing reverts.
    function stake() external payable {
        address t = token;
        if (t == address(0)) revert TokenMissing();
        uint256 minted = msg.value * RATE_SCALE / rate;
        if (minted == 0) revert ZeroAmount();
        emit Staked(msg.sender, msg.value, minted);
        HederaTokens.mint(t, minted);
        SafeERC20.safeTransfer(IERC20(t), msg.sender, minted);
    }

    /// @inheritdoc IStader
    /// @dev Pulls `amount` with `transferFrom`, so the caller approves the exact amount first.
    /// The tokens go back to the treasury (this contract) and are burned there.
    function unStake(
        uint256 amount
    ) external {
        if (amount == 0) revert ZeroAmount();
        address t = token;
        if (t == address(0)) revert TokenMissing();
        Request[] storage list = _requests[msg.sender];
        uint256 readyAt = block.timestamp + delay;
        list.push(Request(amount, readyAt, rate, false));
        emit Unstaked(msg.sender, list.length - 1, amount, readyAt);
        SafeERC20.safeTransferFrom(IERC20(t), msg.sender, address(this), amount);
        HederaTokens.burn(t, amount);
    }

    /// @inheritdoc IStader
    /// @dev Pays `amount * min(R at unstake, R now) / 1e8` tinybars to the caller.
    function withdraw(
        uint256 index
    ) external {
        Request[] storage list = _requests[msg.sender];
        if (index >= list.length) revert UnknownRequest(index);
        Request storage r = list[index];
        if (r.paid) revert AlreadyPaid();
        if (block.timestamp < r.readyAt) revert NotReady(r.readyAt);
        r.paid = true;
        uint256 pay = r.amount * (r.rate < rate ? r.rate : rate) / RATE_SCALE;
        emit Withdrawn(msg.sender, index, pay);
        // The recipient is the caller who owns the request.
        // slither-disable-next-line low-level-calls
        (bool ok,) = msg.sender.call{value: pay}("");
        if (!ok) revert PayFailed();
    }

    /// @inheritdoc IStader
    function getExchangeRate() external view returns (uint256) {
        return rate;
    }

    /// @notice How many unstake requests `account` has made.
    /// @param account The caller of `unStake`.
    /// @return The number of requests.
    function requestCount(
        address account
    ) external view returns (uint256) {
        return _requests[account].length;
    }

    /// @notice One unstake request of `account`.
    /// @param account The caller of `unStake`.
    /// @param index Position in the caller's list.
    /// @return The request.
    function requestOf(
        address account,
        uint256 index
    ) external view returns (Request memory) {
        return _requests[account][index];
    }

    /// @notice Sets R after the zero check.
    /// @param rate_ HBAR per HBARX, 1e8.
    function _setRate(
        uint256 rate_
    ) private {
        if (rate_ == 0) revert ZeroRate();
        rate = rate_;
        emit RateSet(rate_);
    }

    /// @notice Sets the delay after the range check.
    /// @param delay_ Seconds.
    function _setDelay(
        uint256 delay_
    ) private {
        if (delay_ > MAX_DELAY) revert DelayTooLong(delay_);
        delay = delay_;
        emit DelaySet(delay_);
    }
}
