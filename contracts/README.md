# cairn-vault

Immutable Ethereum vault for the Cairn bridge (RFP-022): deposit escrow,
registry, caps, freeze, and release against RISC Zero Groth16 proofs of LEZ
burns. Design: [../docs/ARCHITECTURE.md](../docs/ARCHITECTURE.md).

Status: M1 foundation — compiling, unit-tested on Foundry. The proof verifier
is an interface; the RISC Zero guest and LEZ programs land in M2–M4.

```bash
forge build
forge test
```

`lez-crypto/` holds the reference implementation of the bridge's
cryptographic primitives (seed-derived secrets, commitments, nullifiers)
with property tests — the same constructions the LEZ program and RISC Zero
guests implement.
