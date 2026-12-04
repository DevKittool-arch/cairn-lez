//! Cairn claim guest (RISC Zero) — proves, on the user's device, that an
//! Ethereum deposit exists in finalised state (via the Cairn Attestor
//! statement) and that the claimant holds the deposit secret. Output feeds
//! the private LEZ claim transaction; public inputs are minimal by design
//! (021:F.8, Priv.1).
//!
//! Public inputs (journal):
//!   attestor_instance_root, statement_id, token_key, denom, N_mint
//! Private witness:
//!   deposit log position + MPT inclusion proof vs receipts root,
//!   recorded header membership proof vs accumulator,
//!   deposit secret s_i, LEZ destination opening of C_d, nonce.
//!
//! The guest proves:
//!   1. the deposit log is included under a header the attestor recorded;
//!   2. (token, denom, C_d) match the registered token and a permitted denom;
//!   3. C_d opens to (s_i, lezDestCommit, nonce) — only seed holder can;
//!   4. N_mint = H(s_i | statement_id) is fresh (checked on-chain).

use cairn_crypto as cc;
use serde::{Deserialize, Serialize};

type H256 = [u8; 32];

#[derive(Serialize, Deserialize)]
pub struct ClaimWitness {
    /// MPT proof of the deposit log under the receipts root of a recorded header.
    pub log_proof: Vec<u8>,
    /// Accumulator membership proof for that header.
    pub header_proof: Vec<u8>,
    /// The deposit log fields as read from Ethereum.
    pub deposit_log: DepositLog,
    /// Witness opening of C_d.
    pub deposit_secret: H256,
    pub lez_dest_commit: H256,
    pub nonce: u64,
}

#[derive(Serialize, Deserialize, Clone)]
pub struct DepositLog {
    pub token: H256,
    pub denom: u64,
    pub commitment: H256,
    pub block_number: u64,
}

#[derive(Serialize, Deserialize)]
pub struct ClaimJournal {
    pub attestor_root: H256,
    pub statement_id: H256,
    pub token_key: H256,
    pub denom: u64,
    pub n_mint: H256,
}

fn main() {
    let w: ClaimWitness = read_commit();

    // 1+2. Attestation: inclusion proofs verified against the recorded
    //      header (statement library, 021:F.3-F.4). Stubbed pending the
    //      attestor program interface freeze in M2.
    assert!(verify_attestation(&w), "deposit not attested");

    // 3. Commitment opening: C_d = H(s_i | lezDestCommit | nonce).
    let c = cc::deposit_commitment(&w.deposit_secret, &w.lez_dest_commit, w.nonce);
    assert_eq!(c, w.deposit_log.commitment, "commitment opening failed");

    // 4. Nullifier.
    let n_mint = cc::mint_nullifier(&w.deposit_secret, &w.statement_id_placeholder());
    let journal = ClaimJournal {
        attestor_root: read_public_input(0),
        statement_id: w.statement_id_placeholder(),
        token_key: w.deposit_log.token,
        denom: w.deposit_log.denom,
        n_mint,
    };
    write_commit(&journal);
}

impl ClaimWitness {
    fn statement_id_placeholder(&self) -> H256 {
        // statement_id derives from the deposit log's canonical position —
        // computed by the attestor's statement library (021:F.6); bound here
        // to the log fields for the reference build.
        use sha3::{Digest, Keccak256};
        let mut d = Keccak256::new();
        d.update(b"stmt");
        d.update(1u64.to_be_bytes());
        d.update(self.deposit_log.token);
        d.update(self.deposit_log.denom.to_be_bytes());
        d.update(self.deposit_log.commitment);
        let mut r = [0u8; 32];
        r.copy_from_slice(&d.finalize());
        r
    }
}

fn verify_attestation(_w: &ClaimWitness) -> bool {
    // M2: MPT inclusion vs receipts root + accumulator membership + predicate.
    // The check is inside the proven statement; stubs are replaced by the
    // attestor statement library's verifier.
    unimplemented!("attestation verification lands in M2/M3")
}

fn read_commit<T: for<'de> Deserialize<'de>>() -> T { unimplemented!() }
fn read_public_input<T: for<'de> Deserialize<'de>>(_: usize) -> T { unimplemented!() }
fn write_commit<T: Serialize>(_: &T) { unimplemented!() }
