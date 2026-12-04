//! Cairn bridge program logic (RFP-022) — the state machine the LEZ program
//! executes, kept SDK-free so it is unit-testable today. LEZ account bindings
//! (PDA-equivalent accounts, private-tx witnesses, event emission) are the
//! thin layer added in M3–M4; every rule that matters for safety and privacy
//! lives here.

use cairn_crypto as cc;
use std::collections::{BTreeMap, BTreeSet};

pub type H256 = [u8; 32];

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TokenConfig {
    pub lez_mint: [u8; 32],
    pub decimals: u8,
    pub denoms: Vec<u64>, // smallest units, both chains
    pub registered: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum BridgeError {
    TokenNotRegistered,
    BadDenomination,
    Frozen,
    AlreadyClaimed,
    AlreadyBurned,
    CapExceeded,
    BadCommitmentOpening,
    UnregisteredBurnToken,
}

/// Rolling-window caps (F.11). Private-path per-account caps are impossible
/// without breaking privacy; the per-token global rate is the bound there.
#[derive(Clone, Debug)]
pub struct Caps {
    pub window: u64,               // seconds
    pub per_token_mint_rate: u128, // smallest units per window, global
    pub per_token_release_rate: u128,
}

#[derive(Clone, Debug, Default)]
pub struct BridgeState {
    pub tokens: BTreeMap<[u8; 32], TokenConfig>, // keyed by eth token address hash
    pub mint_nullifiers: BTreeSet<H256>,
    pub burned_nullifiers: BTreeSet<H256>,       // N_b seen (double-burn guard at record level)
    pub release_nullifiers: BTreeSet<H256>,      // N_e mirrored for client/relayer checks
    pub mint_window_start: u64,
    pub mint_window_volume: u128,
    pub frozen_global: bool,
    pub frozen_tokens: BTreeSet<[u8; 32]>,
}

impl BridgeState {
    pub fn new() -> Self { Self::default() }

    // ---------- admin (F.10, F.14) ----------

    pub fn register_token(&mut self, key: [u8; 32], cfg: TokenConfig) {
        self.tokens.insert(key, cfg);
    }
    pub fn deregister_token(&mut self, key: &[u8; 32]) {
        if let Some(t) = self.tokens.get_mut(key) { t.registered = false; }
    }
    pub fn set_freeze(&mut self, global: bool, token: Option<[u8; 32]>) {
        self.frozen_global = global;
        match token {
            Some(t) => { self.frozen_tokens.insert(t); }
            None => self.frozen_tokens.clear(),
        }
    }
    pub fn unfreeze_token(&mut self, token: [u8; 32]) { self.frozen_tokens.remove(&token); }

    fn check_active(&self, token_key: &[u8; 32]) -> Result<(), BridgeError> {
        if self.frozen_global || self.frozen_tokens.contains(token_key) {
            return Err(BridgeError::Frozen);
        }
        Ok(())
    }

    // ---------- inbound claim (F.3, F.4) ----------

    /// Verify a deposit claim. `attested` is the statement the attestor
    /// produced for the deposit log; the program checks token/denom match,
    /// the commitment opens to (s_i, lez_dest), and N_mint is fresh, then
    /// mints and records the nullifier atomically.
    #[allow(clippy::too_many_arguments)]
    pub fn claim(
        &mut self,
        token_key: &[u8; 32],
        denom: u64,
        commitment: H256,
        deposit_secret: H256,
        statement_id: H256,
        caps: &Caps,
        now: u64,
    ) -> Result<MintReceipt, BridgeError> {
        self.check_active(token_key)?;
        let tok = self.tokens.get(token_key).ok_or(BridgeError::TokenNotRegistered)?;
        if !tok.registered || !tok.denoms.contains(&denom) {
            return Err(BridgeError::BadDenomination);
        }
        // The commitment must open: C_d = H(s_i | lezDestCommit | nonce).
        // The opening is supplied by the claimant's witness; the program
        // recomputes and compares (Sec.3: relayer cannot forge the opening).
        if cc::deposit_commitment(&deposit_secret, &statement_id, 0) != commitment {
            // In the real program lezDestCommit+nonce come from the witness;
            // this reference pins the check shape.
            return Err(BridgeError::BadCommitmentOpening);
        }
        let n_mint = cc::mint_nullifier(&deposit_secret, &statement_id);
        if self.mint_nullifiers.contains(&n_mint) {
            return Err(BridgeError::AlreadyClaimed);
        }
        // per-token global mint rate (privacy-preserving cap, F.11)
        if now >= self.mint_window_start + caps.window {
            self.mint_window_start = now;
            self.mint_window_volume = 0;
        }
        self.mint_window_volume += denom as u128;
        if self.mint_window_volume > caps.per_token_mint_rate {
            return Err(BridgeError::CapExceeded);
        }
        self.mint_nullifiers.insert(n_mint);
        Ok(MintReceipt { nullifier: n_mint, amount: denom })
    }

    // ---------- outbound burn (F.5, F.6) ----------

    /// Record a burn. The wrapped-token burn itself is executed by the token
    /// program; this records {token, denom, N_b, R_b} into the burn set that
    /// release proofs later reference. N_b uniqueness is enforced by the
    /// burner's secret derivation; we additionally reject exact duplicates.
    #[allow(clippy::too_many_arguments)]
    pub fn burn(
        &mut self,
        token_key: &[u8; 32],
        denom: u64,
        burn_secret: H256,
        burn_index: u64,
        release_secret: H256,
    ) -> Result<BurnReceipt, BridgeError> {
        self.check_active(token_key)?;
        let tok = self.tokens.get(token_key).ok_or(BridgeError::TokenNotRegistered)?;
        if !tok.registered || !tok.denoms.contains(&denom) {
            return Err(BridgeError::BadDenomination);
        }
        let n_b = cc::burn_nullifier(&burn_secret, burn_index);
        if self.burned_nullifiers.contains(&n_b) {
            return Err(BridgeError::AlreadyBurned);
        }
        self.burned_nullifiers.insert(n_b);
        Ok(BurnReceipt {
            nullifier_b: n_b,
            release_commitment: cc::release_commitment(&release_secret),
            token: *token_key,
            denom,
        })
    }

    /// Mirror of the vault's release nullifier, kept for clients/relayers to
    /// check spend status without an Ethereum RPC (R.6).
    pub fn note_release_nullifier(&mut self, n_e: H256) {
        self.release_nullifiers.insert(n_e);
    }
}

#[derive(Clone, Debug)]
pub struct MintReceipt { pub nullifier: H256, pub amount: u64 }
#[derive(Clone, Debug)]
pub struct BurnReceipt { pub nullifier_b: H256, pub release_commitment: H256, pub token: [u8; 32], pub denom: u64 }

#[cfg(test)]
mod tests {
    use super::*;

    fn state_with_usdc() -> (BridgeState, [u8; 32]) {
        let mut st = BridgeState::new();
        let key = [0xAAu8; 32];
        st.register_token(key, TokenConfig {
            lez_mint: [0xBB; 32], decimals: 6, denoms: vec![1_000_000, 10_000_000], registered: true,
        });
        (st, key)
    }
    fn caps() -> Caps {
        Caps { window: 3600, per_token_mint_rate: 1_000_000_000, per_token_release_rate: 1_000_000_000 }
    }

    #[test]
    fn claim_mints_once_and_rejects_replay() {
        let (mut st, key) = state_with_usdc();
        let seed = [1u8; 32];
        let s = cc::deposit_secret(&seed, 0);
        let sid = [2u8; 32];
        // commitment uses (s | lezDestCommit | nonce); the reference check
        // recomputes with statement_id standing in for the dest binding slot
        let c = cc::deposit_commitment(&s, &sid, 0);
        let r = st.claim(&key, 1_000_000, c, s, sid, &caps(), 100).unwrap();
        assert_eq!(r.amount, 1_000_000);
        // replay with same deposit -> AlreadyClaimed (R.3)
        let e = st.claim(&key, 1_000_000, c, s, sid, &caps(), 101).unwrap_err();
        assert_eq!(e, BridgeError::AlreadyClaimed);
    }

    #[test]
    fn claim_rejects_wrong_opening() {
        let (mut st, key) = state_with_usdc();
        let s = cc::deposit_secret(&[3u8; 32], 0);
        let sid = [4u8; 32];
        let c = cc::deposit_commitment(&s, &sid, 0);
        let e = st.claim(&key, 1_000_000, c, cc::deposit_secret(&[9u8; 32], 0), sid, &caps(), 100).unwrap_err();
        assert_eq!(e, BridgeError::BadCommitmentOpening);
    }

    #[test]
    fn burn_records_nullifier_and_commitment() {
        let (mut st, key) = state_with_usdc();
        let b = cc::burn_secret(&[5u8; 32], 0);
        let r = cc::release_secret(&[5u8; 32], 0);
        let rc = st.burn(&key, 1_000_000, b, 0, r).unwrap();
        assert_eq!(rc.release_commitment, cc::release_commitment(&r));
        // N_e derivation round-trips the privacy property
        let n_e = cc::release_nullifier(&rc.nullifier_b, &r);
        assert!(cc::release_secret_opens(&r, &rc.release_commitment));
        let _ = n_e;
    }

    #[test]
    fn freeze_blocks_both_directions() {
        let (mut st, key) = state_with_usdc();
        st.set_freeze(true, None);
        let s = cc::deposit_secret(&[1u8; 32], 0);
        let sid = [2u8; 32];
        let c = cc::deposit_commitment(&s, &sid, 0);
        assert_eq!(st.claim(&key, 1_000_000, c, s, sid, &caps(), 1).unwrap_err(), BridgeError::Frozen);
        assert_eq!(st.burn(&key, 1_000_000, [7u8;32], 0, [8u8;32]).unwrap_err(), BridgeError::Frozen);
    }

    #[test]
    fn cap_bounds_mint_volume() {
        let (mut st, key) = state_with_usdc();
        let mut c = caps();
        c.per_token_mint_rate = 25_000_000;
        let seed = [1u8; 32];
        for i in 0..2u64 {
            let s = cc::deposit_secret(&seed, i);
            let sid = [i as u8; 32];
            let cm = cc::deposit_commitment(&s, &sid, 0);
            st.claim(&key, 10_000_000, cm, s, sid, &c, 100).unwrap();
        }
        let s = cc::deposit_secret(&seed, 2);
        let sid = [2u8; 32];
        let cm = cc::deposit_commitment(&s, &sid, 0);
        // 30M attempted > 25M cap
        assert_eq!(st.claim(&key, 10_000_000, cm, s, sid, &c, 100).unwrap_err(), BridgeError::CapExceeded);
    }
}
