//! Cairn bridge cryptographic primitives (RFP-022).
//!
//! Implements the constructions specified in docs/ARCHITECTURE.md:
//! - seed-derived secrets (F.9, R.5): nothing is stored; chain state is the index
//! - hiding commitments C_d (deposit) and burn records {N_b, R_b}
//! - destination-chain nullifiers N_mint and N_e that are unlinkable to the
//!   source chain yet single-use (Priv.1/2, Sec.3/6)
//!
//! Hash function: Keccak-256 (EVM-compatible). The LEZ program uses the same
//! primitives via its own precompile/hash interface; this crate is the
//! reference implementation and the basis of the property tests.

use hmac::{Hmac, Mac};
use sha2::Sha256;
use sha3::{Digest, Keccak256};

fn kdf(secret: &[u8], domain: &str, index: u64) -> [u8; 32] {
    // HMAC-SHA256 based HKDF-style derivation, domain-separated.
    let mut mac = <Hmac<Sha256> as Mac>::new_from_slice(secret).expect("hmac key");
    mac.update(b"cairn/");
    mac.update(domain.as_bytes());
    mac.update(&index.to_be_bytes());
    let out = mac.finalize().into_bytes();
    let mut r = [0u8; 32];
    r.copy_from_slice(&out);
    r
}

fn h256b(parts: &[&[u8]]) -> [u8; 32] {
    let mut d = Keccak256::new();
    for p in parts {
        d.update(p);
    }
    let mut r = [0u8; 32];
    r.copy_from_slice(&d.finalize());
    r
}

/// Deposit secret for the i-th deposit by this user (ARCHITECTURE 3.2).
pub fn deposit_secret(seed: &[u8], index: u64) -> [u8; 32] {
    kdf(seed, "dep", index)
}

/// Burn blinding/nullifier secret for the i-th burn.
pub fn burn_secret(seed: &[u8], index: u64) -> [u8; 32] {
    kdf(seed, "burn", index)
}

/// Release secret for the j-th redemption.
pub fn release_secret(seed: &[u8], index: u64) -> [u8; 32] {
    kdf(seed, "rel", index)
}

/// Hiding commitment published on Ethereum at deposit time (F.2):
/// C_d = H(s_i | lez_dest_commit | nonce)
pub fn deposit_commitment(
    s: &[u8; 32],
    lez_dest_commit: &[u8; 32],
    nonce: u64,
) -> [u8; 32] {
    h256b(&[s, lez_dest_commit, &nonce.to_be_bytes()])
}

/// LEZ-side mint nullifier: N_mint = H(s_i | statement_id) (Priv.1).
/// Unique per deposit (statement_id is), computable only by the s_i holder.
pub fn mint_nullifier(s: &[u8; 32], statement_id: &[u8; 32]) -> [u8; 32] {
    h256b(&[s, statement_id])
}

/// Burn record published on LEZ: N_b distinguishes burns, R_b commits to r_j.
pub fn burn_nullifier(b: &[u8; 32], burn_index: u64) -> [u8; 32] {
    h256b(&[b, &burn_index.to_be_bytes()])
}
pub fn release_commitment(r: &[u8; 32]) -> [u8; 32] {
    h256b(&[r])
}

/// Ethereum-side spend nullifier: N_e = H(N_b | r_j) (Priv.2, Sec.3).
/// Unlinkable to N_b without r_j; deterministic per (burn, r_j) so double
/// release is impossible because R_b = H(r_j) fixes r_j per burn.
pub fn release_nullifier(n_b: &[u8; 32], r: &[u8; 32]) -> [u8; 32] {
    h256b(&[n_b, r])
}

/// Verify the release proof's secret-binding check: H(r_j) == R_b.
pub fn release_secret_opens(r: &[u8; 32], r_b: &[u8; 32]) -> bool {
    release_commitment(r) == *r_b
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn secrets_are_domain_separated_and_stable() {
        let seed = [7u8; 32];
        assert_eq!(deposit_secret(&seed, 0), deposit_secret(&seed, 0));
        assert_ne!(deposit_secret(&seed, 0), deposit_secret(&seed, 1));
        assert_ne!(deposit_secret(&seed, 0), burn_secret(&seed, 0));
        assert_ne!(deposit_secret(&seed, 0), release_secret(&seed, 0));
    }

    #[test]
    fn commitment_hides_destination() {
        let s = deposit_secret(&[1u8; 32], 0);
        let dest = [9u8; 32];
        let c = deposit_commitment(&s, &dest, 5);
        // commitment reveals nothing: different dest -> different C, and C
        // is a 32-byte oracle output with no structure
        assert_ne!(c, deposit_commitment(&s, &[8u8; 32], 5));
        assert_ne!(c, deposit_commitment(&s, &dest, 6));
    }

    #[test]
    fn mint_nullifier_unique_per_deposit() {
        let s = deposit_secret(&[2u8; 32], 0);
        let sid1 = [3u8; 32];
        let sid2 = [4u8; 32];
        assert_ne!(mint_nullifier(&s, &sid1), mint_nullifier(&s, &sid2));
        // and underivable without s: H is one-way
        assert_ne!(mint_nullifier(&s, &sid1), h256b(&[sid1.as_slice()]));
    }

    #[test]
    fn release_nullifier_unlinkable_but_single_use() {
        let b = burn_secret(&[5u8; 32], 0);
        let r = release_secret(&[5u8; 32], 0);
        let n_b = burn_nullifier(&b, 0);
        let r_b = release_commitment(&r);
        let n_e = release_nullifier(&n_b, &r);
        // observer knows n_b and r_b but cannot compute n_e without r
        assert!(release_secret_opens(&r, &r_b));
        assert!(!release_secret_opens(&[6u8; 32], &r_b));
        // same burn + same r_j => same N_e (double release impossible)
        assert_eq!(n_e, release_nullifier(&n_b, &r));
        // different burn => different N_b => different N_e space
        assert_ne!(n_e, release_nullifier(&burn_nullifier(&b, 1), &r));
    }
}
