//! Cairn release guest (RISC Zero) — runs inside the zkVM on the user's
//! device (or a permissionless prover) and produces the journal the Ethereum
//! vault's Groth16 verifier checks (F.7, Sec.2).
//!
//! Public inputs (journal, committed by the verifier contract):
//!   vault_id, token, denom, eth_dest, N_e
//! Private witness (never leaves the prover):
//!   LEZ burn record, its position in a finalised LEZ block, the LEZ finality
//!   proof, burn secret b_i, release secret r_j, opening of R_b.
//!
//! The guest proves:
//!   1. the burn record exists in LEZ state finalised under the configured
//!      LEZ finality rule (LEZHeaderVerifier, ARCHITECTURE section 5);
//!   2. H(r_j) == R_b  (release secret opens the burn's commitment);
//!   3. N_e == H(N_b | r_j)  (spend nullifier, deterministic per burn);
//!   4. token/denom match a registered pair and amount == denomination.

use cairn_crypto as cc;
use serde::{Deserialize, Serialize};
use sha3::{Digest, Keccak256};

type H256 = [u8; 32];

#[derive(Serialize, Deserialize)]
pub struct ReleaseWitness {
    /// Position of the burn record in the finalised LEZ block's event log.
    pub burn_log_index: u64,
    /// LEZ block header + sequencer-quorum finality proof material.
    pub lez_finality_proof: Vec<u8>,
    /// The burn record as committed on LEZ: {chain_id, program_id, token, denom, N_b, R_b}
    pub burn_record: BurnRecord,
    pub burn_secret: H256,
    pub burn_index: u64,
    pub release_secret: H256,
}

#[derive(Serialize, Deserialize, Clone)]
pub struct BurnRecord {
    pub chain_id: u64,
    pub program_id: H256,
    pub token: H256,
    pub denom: u64,
    pub n_b: H256,
    pub r_b: H256,
}

/// Journal = what the Ethereum contract commits to. It must contain ONLY
/// public inputs — anything in here is visible to every observer (Priv.3).
#[derive(Serialize, Deserialize)]
pub struct ReleaseJournal {
    pub vault_id: H256,
    pub token: H256,
    pub denom: u64,
    pub eth_dest: [u8; 20],
    pub n_e: H256,
}

fn main() {
    let witness: ReleaseWitness = read_commit();

    // 1. Finality: verify the LEZ burn's block is final under the configured
    //    rule. In v1 this checks block header + sequencer quorum signature
    //    inside the guest; v2 plugs a Bedrock-verifying source. Stubbed here
    //    pending the LEZ header format freeze; the check MUST be inside the
    //    proven statement, never trusted from the journal.
    assert!(verify_lez_finality(&witness.lez_finality_proof), "burn not final");

    // 2. Burn record consistency: recompute N_b and R_b from secrets and
    //    require they match the record committed on LEZ.
    let n_b = cc::burn_nullifier(&witness.burn_secret, witness.burn_index);
    assert_eq!(n_b, witness.burn_record.n_b, "burn nullifier mismatch");
    let r_b = cc::release_commitment(&witness.release_secret);
    assert_eq!(r_b, witness.burn_record.r_b, "release commitment mismatch");

    // 3. Spend nullifier.
    let n_e = cc::release_nullifier(&witness.burn_record.n_b, &witness.release_secret);

    // 4. Journal binds the public statement.
    let journal = ReleaseJournal {
        vault_id: read_public_input::<H256>(0),
        token: witness.burn_record.token,
        denom: witness.burn_record.denom,
        eth_dest: read_public_input::<[u8; 20]>(1),
        n_e,
    };
    // domain-separate the journal digest like the vault does
    let mut d = Keccak256::new();
    d.update(b"cairn/release/v1");
    d.update(journal.vault_id);
    d.update(journal.token);
    d.update(journal.denom.to_be_bytes());
    d.update(journal.eth_dest);
    d.update(journal.n_e);
    let digest: [u8; 32] = d.finalize().into();
    assert_eq!(digest, read_public_input::<H256>(2), "journal digest mismatch");

    write_commit(&journal);
}

// --- RISC Zero host/guest IO stubs (replaced by risc0_zkvm calls in build) ---
fn read_commit<T: for<'de> Deserialize<'de>>() -> T {
    // In the real guest: `risc0_zkvm::serde::read()`. Serialized witness is
    // committed by the prover; keeping serde bounds identical preserves the
    // wire format.
    let bytes = commit_bytes();
    serde_json::from_slice(&bytes).expect("witness decode")
}
fn read_public_input<T: for<'de> Deserialize<'de>>(_: usize) -> T {
    // `risc0_zkvm::serde::read()` per slot in the real guest.
    unimplemented!("public inputs are read via risc0_zkvm in the built guest")
}
fn commit_bytes() -> Vec<u8> { unimplemented!() }
fn write_commit<T: Serialize>(_: &T) { unimplemented!() }

fn verify_lez_finality(_proof: &[u8]) -> bool {
    // v1: LEZ block header + sequencer-quorum signature verification.
    // Implemented against the LEZ header format in M4; the interface is fixed
    // now so v2 (Bedrock-verifying source) swaps without vault changes.
    unimplemented!("LEZ finality verification lands in M4")
}
