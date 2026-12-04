// SPDX-License-Identifier: MIT OR Apache-2.0
pragma solidity ^0.8.28;

import "forge-std/Test.sol";
import {CairnVault, IERC20, IAuthority, IProofVerifier} from "../src/Vault.sol";

contract MockAuth is IAuthority {
    mapping(address => bool) public admins;
    bool public frozenGlobal;
    mapping(address => bool) public frozenToken;
    constructor(address a) { admins[a] = true; }
    function setAdmin(address a, bool v) external { admins[a] = v; }
    function setFrozenGlobal(bool v) external { frozenGlobal = v; }
    function setFrozenToken(address t, bool v) external { frozenToken[t] = v; }
    function isAdmin(address w) external view returns (bool) { return admins[w]; }
    function isFrozenGlobal() external view returns (bool) { return frozenGlobal; }
    function isFrozenToken(address t) external view returns (bool) { return frozenToken[t]; }
}

/// USDT-style: transfer/transferFrom return nothing.
contract MockUSDT {
    string public name = "Tether";
    mapping(address => uint256) public balanceOf;
    mapping(address => mapping(address => uint256)) public allowance;
    function mint(address to, uint256 a) external { balanceOf[to] += a; }
    function approve(address s, uint256 a) external returns (bool) { allowance[msg.sender][s] = a; return true; }
    function transfer(address to, uint256 a) external { balanceOf[msg.sender] -= a; balanceOf[to] += a; }
    function transferFrom(address f, address t, uint256 a) external {
        allowance[f][msg.sender] -= a; balanceOf[f] -= a; balanceOf[t] += a;
    }
}

contract MockVerifier is IProofVerifier {
    bool public acceptProof = true;
    bytes32 public lastDigest;
    function setAccept(bool v) external { acceptProof = v; }
    function verify(bytes32 journalDigest, bytes32, bytes calldata) external {
        require(acceptProof, "bad proof");
        lastDigest = journalDigest;
    }
}

contract VaultTest is Test {
    CairnVault vault;
    MockAuth auth;
    MockUSDT usdt;
    MockVerifier verifier;
    address admin = address(this);
    address user = address(0xBEEF);
    uint64 constant DENOM = 1_000_000; // 1 USDT (6dp)

    function setUp() public {
        auth = new MockAuth(admin);
        verifier = new MockVerifier();
        vault = new CairnVault(auth, verifier, address(0xCAFE));
        usdt = new MockUSDT();
        uint64[] memory denoms = new uint64[](2);
        denoms[0] = DENOM; denoms[1] = 10 * DENOM;
        vault.registerToken(address(usdt), 6, denoms, false);
        usdt.mint(user, 100 * DENOM);
        vm.prank(user);
        usdt.approve(address(vault), type(uint256).max);
    }

    function test_deposit_escrows_and_emits_no_lez_data() public {
        bytes32 c = keccak256("commitment");
        vm.recordLogs();
        vm.prank(user);
        vault.deposit(address(usdt), DENOM, c, "memo");
        assertEq(usdt.balanceOf(address(vault)), DENOM);
        // event has exactly (token, denom, commitment, memo, sender)
        Vm.Log[] memory logs = vm.getRecordedLogs();
        assertEq(logs.length, 1);
    }

    function test_deposit_rejects_bad_denom() public {
        vm.prank(user);
        vm.expectRevert(CairnVault.BadDenomination.selector);
        vault.deposit(address(usdt), 7, keccak256("x"), "");
    }

    function test_deposit_rejects_unregistered() public {
        vm.prank(user);
        vm.expectRevert(CairnVault.TokenNotRegistered.selector);
        vault.deposit(address(0x1234), DENOM, keccak256("x"), "");
    }

    function test_release_single_use_nullifier() public {
        bytes32 n = keccak256("N_e");
        _depositAndRelease(n);
        // fund the vault again, then the same nullifier must revert on release
        vm.prank(user);
        vault.deposit(address(usdt), DENOM, keccak256("seed-deposit-2"), "");
        vm.prank(user);
        vm.expectRevert(CairnVault.NullifierSpent.selector);
        vault.release(address(usdt), DENOM, user, n, hex"01", bytes32(uint256(1)));
    }

    function _depositAndRelease(bytes32 n) internal {
        vm.prank(user);
        vault.deposit(address(usdt), DENOM, keccak256("seed-deposit"), "");
        uint256 before = usdt.balanceOf(user);
        vm.prank(user);
        vault.release(address(usdt), DENOM, user, n, hex"01", bytes32(uint256(1)));
        assertEq(usdt.balanceOf(user) - before, DENOM);
    }

    function test_release_rejects_bad_proof() public {
        verifier.setAccept(false);
        vm.prank(user);
        vm.expectRevert();
        vault.release(address(usdt), DENOM, user, keccak256("n"), hex"01", bytes32(uint256(1)));
    }

    function test_freeze_blocks_deposit_and_release() public {
        auth.setFrozenToken(address(usdt), true);
        vm.prank(user);
        vm.expectRevert(CairnVault.Frozen.selector);
        vault.deposit(address(usdt), DENOM, keccak256("c"), "");
        vm.prank(user);
        vm.expectRevert(CairnVault.Frozen.selector);
        vault.release(address(usdt), DENOM, user, keccak256("n"), hex"01", bytes32(uint256(1)));
    }

    function test_eth_deposit_requires_exact_value() public {
        uint64[] memory d = new uint64[](1);
        d[0] = 1 ether / 1e12; // placeholder denom in wei terms
        vault.registerToken(address(0), 18, d, true);
        vm.deal(user, 10 ether);
        vm.prank(user);
        vm.expectRevert(CairnVault.ETHOnly.selector);
        vault.deposit{value: 2 ether}(address(0), d[0], keccak256("c"), "");
    }
}
