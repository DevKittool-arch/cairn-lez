// SPDX-License-Identifier: MIT OR Apache-2.0
pragma solidity ^0.8.28;

/// @title CairnVault — escrow + release for the Cairn bridge (RFP-022)
/// @notice Immutable by design (Sec.8): no upgrade path, no owner over user
///         funds. Admin powers are limited to registry, fees, caps, freeze.

interface IERC20 {
    function transfer(address to, uint256 amount) external returns (bool);
    function transferFrom(address from, address to, uint256 amount) external returns (bool);
    function balanceOf(address account) external view returns (uint256);
}

/// @dev USDT-style tokens return no bool; handle both conventions (F.17).
library SafeTransfer {
    function safeTransfer(IERC20 token, address to, uint256 amount) internal {
        (bool ok, bytes memory data) = address(token).call(
            abi.encodeCall(IERC20.transfer, (to, amount))
        );
        require(ok && (data.length == 0 || abi.decode(data, (bool))), "transfer failed");
    }

    function safeTransferFrom(IERC20 token, address from, address to, uint256 amount) internal {
        (bool ok, bytes memory data) = address(token).call(
            abi.encodeCall(IERC20.transferFrom, (from, to, amount))
        );
        require(ok && (data.length == 0 || abi.decode(data, (bool))), "transferFrom failed");
    }
}

/// @dev Minimal admin/freeze authority hooks (RFP-001/RFP-002 provide the real
///      libraries; this interface keeps the vault decoupled).
interface IAuthority {
    function isAdmin(address who) external view returns (bool);
    function isFrozenGlobal() external view returns (bool);
    function isFrozenToken(address token) external view returns (bool);
}

/// @dev Verifies a RISC Zero Groth16 proof of a final LEZ burn (F.7).
///      The seal/imageId binds the verifier to one deployed program version.
interface IProofVerifier {
    function verify(bytes32 journalDigest, bytes32 seal, bytes calldata journal) external;
}

contract CairnVault {
    // ---------- types ----------
    struct TokenConfig {
        bool registered;
        uint32 decimals;
        uint64[] denoms;          // permitted deposit amounts, smallest units
        bool eth;                 // true = wrapped native ETH on LEZ
    }

    struct ReleaseNullifier {
        bool spent;
    }

    // ---------- immutables ----------
    IAuthority public immutable admin;
    IProofVerifier public immutable proofVerifier;
    address public immutable treasury;
    uint256 public immutable journalVersion; // bumped per deployment, never reused

    // ---------- admin config ----------
    mapping(address => TokenConfig) public tokens;         // eth sentinel: address(0) = native ETH
    mapping(address => uint256) public mintCapPerWindow;   // per-token rolling cap (wei)
    mapping(address => uint256) public releaseCapPerWindow;
    mapping(address => uint256) public windowStart;
    mapping(address => uint256) public windowVolume;
    uint256 public depositCapPerAccount;   // rolling 24h, per sender
    uint256 public releaseCapPerAccount;   // rolling 24h, per recipient
    uint256 public constant WINDOW = 24 hours;
    mapping(address => uint256) public accountWindowStart;
    mapping(address => uint256) public accountWindowVolume;
    mapping(bytes32 => ReleaseNullifier) public spentNullifiers;

    // ---------- events ----------
    /// @notice The ONLY deposit event. No LEZ identifier may ever appear here (F.2).
    event Deposit(address indexed token, uint64 indexed denom, bytes32 indexed commitment, bytes memo, address sender);
    /// @notice Release event: nullifier + recipient. Never linked to a burn (Priv.2).
    event Release(address indexed token, uint64 indexed denom, address indexed recipient, bytes32 nullifier, uint256 amount);
    event RegistryUpdated(address indexed token, bool registered);
    event CapsUpdated(uint256 depositCap, uint256 releaseCap);
    event FrozenUpdated(bool global);

    error NotAdmin();
    error Frozen();
    error TokenNotRegistered();
    error BadDenomination();
    error BadCommitment();
    error CapExceeded();
    error NullifierSpent();
    error ProofFailed();
    error BadProofShape();
    error ETHOnly();
    error NotETH();

    constructor(IAuthority admin_, IProofVerifier verifier_, address treasury_) {
        admin = admin_;
        proofVerifier = verifier_;
        treasury = treasury_;
        journalVersion = uint256(uint160(address(this)));
        depositCapPerAccount = type(uint256).max;
        releaseCapPerAccount = type(uint256).max;
    }

    modifier onlyAdmin() {
        require(admin.isAdmin(msg.sender), NotAdmin());
        _;
    }

    modifier whenNotFrozen(address token) {
        require(!admin.isFrozenGlobal() && !admin.isFrozenToken(token), Frozen());
        _;
    }

    // ---------- admin ----------

    function registerToken(address token, uint32 decimals, uint64[] calldata denoms, bool isEth) external onlyAdmin {
        TokenConfig storage cfg = tokens[token];
        cfg.registered = true;
        cfg.decimals = decimals;
        cfg.denoms = denoms;
        cfg.eth = isEth;
        emit RegistryUpdated(token, true);
    }

    function deregisterToken(address token) external onlyAdmin {
        tokens[token].registered = false;
        emit RegistryUpdated(token, false);
    }

    function setCaps(uint256 depositCap, uint256 releaseCap) external onlyAdmin {
        depositCapPerAccount = depositCap;
        releaseCapPerAccount = releaseCap;
        emit CapsUpdated(depositCap, releaseCap);
    }

    // ---------- inbound: deposit (F.1, F.2, F.17) ----------

    /// @notice Deposit `denom` units of `token` (or native ETH if token==address(0)).
    ///         `commitment` hides the LEZ destination and deposit secret.
    function deposit(address token, uint64 denom, bytes32 commitment, bytes calldata memo) external payable whenNotFrozen(token) {
        TokenConfig storage cfg = tokens[token];
        require(cfg.registered, TokenNotRegistered());
        require(_isDenom(cfg, denom), BadDenomination());
        require(commitment != bytes32(0), BadCommitment());

        uint256 amount;
        if (token == address(0)) {
            require(msg.value == denom, ETHOnly());
            amount = denom;
        } else {
            require(msg.value == 0, NotETH());
            amount = _pullAmount(token, denom);
        }
        _checkAccountCap(msg.sender, depositCapPerAccount, amount);
        emit Deposit(token, denom, commitment, memo, msg.sender);
    }

    function _pullAmount(address token, uint256 amount) internal returns (uint256) {
        uint256 before = IERC20(token).balanceOf(address(this));
        SafeTransfer.safeTransferFrom(IERC20(token), msg.sender, address(this), amount);
        return IERC20(token).balanceOf(address(this)) - before;
    }

    function _isDenom(TokenConfig storage cfg, uint64 denom) internal view returns (bool) {
        for (uint256 i; i < cfg.denoms.length; ++i) {
            if (cfg.denoms[i] == denom) return true;
        }
        return false;
    }

    // ---------- outbound: release (F.7) ----------

    /// @notice Release `denom` of the underlying asset to `recipient`.
    ///         `proof` attests a final LEZ burn; `nullifier` = H(N_b | r_j) is
    ///         consumed here so a burn can only ever release once (Sec.3, Sec.6).
    function release(
        address token,
        uint64 denom,
        address recipient,
        bytes32 nullifier,
        bytes calldata proofJournal,
        bytes32 seal
    ) external whenNotFrozen(token) {
        TokenConfig storage cfg = tokens[token];
        require(cfg.registered, TokenNotRegistered());
        require(_isDenom(cfg, denom), BadDenomination());
        require(recipient != address(0), BadProofShape());
        require(!spentNullifiers[nullifier].spent, NullifierSpent());

        // The journal binds (vault, token, denom, recipient, nullifier, journalVersion).
        // proofVerifier.verify reverts on any invalid proof (Sec.2).
        proofVerifier.verify(
            keccak256(abi.encode(journalVersion, address(this), token, denom, recipient, nullifier)),
            seal,
            proofJournal
        );

        spentNullifiers[nullifier].spent = true;
        _checkAccountCap(recipient, releaseCapPerAccount, denom);

        uint256 fee = _releaseFee(token, denom);
        uint256 payout = uint256(denom) - fee;
        if (token == address(0)) {
            (bool ok, ) = recipient.call{value: payout}("");
            require(ok, "eth send failed");
            if (fee != 0) {
                (bool ok2, ) = treasury.call{value: fee}("");
                require(ok2);
            }
        } else {
            SafeTransfer.safeTransfer(IERC20(token), recipient, payout);
            if (fee != 0) SafeTransfer.safeTransfer(IERC20(token), treasury, fee); // flat schedule, zero-able (F.13)
        }
        emit Release(token, denom, recipient, nullifier, payout);
    }

    function _releaseFee(address, uint64) internal pure returns (uint256) {
        return 0; // flat per-denom schedule wired in integration (F.13); zero-able
    }

    // ---------- caps (F.11, Sec.4) ----------

    function _checkAccountCap(address account, uint256 cap, uint256 amount) internal {
        if (block.timestamp >= accountWindowStart[account] + WINDOW) {
            accountWindowStart[account] = block.timestamp;
            accountWindowVolume[account] = 0;
        }
        accountWindowVolume[account] += amount;
        require(accountWindowVolume[account] <= cap, CapExceeded());
    }

    receive() external payable {
        // Direct ETH transfers without deposit() args are rejected by design:
        // every escrowed wei must carry a commitment (F.2).
        revert NotETH();
    }
}
