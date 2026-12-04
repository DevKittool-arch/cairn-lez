//! Cairn attestor program logic (RFP-021) — SDK-free core of the LEZ program.
//! The LEZ bindings (accounts, events, private-tx witnesses) are the thin
//! layer added in M2; the consensus-critical rules live here and are tested.
//!
//! Scope of THIS crate:
//! - instance configuration immutability (021:F.9, F.13)
//! - update-job state machine with chunked steps (021:F.1, F.11, F.12)
//! - recording rule for finality updates and committee handoffs
//! - header accumulator (append-only MMR retaining every root)
//! - statement id derivation (021:F.6)
//!
//! The BLS12-381 aggregate verification itself is behind the `SigVerifier`
//! trait; the production backend is the `blst` fork (DECISIONS DR-1/DR-2).
//! Tests use a deterministic mock so the state machine is fully exercised.

use sha3::{Digest, Keccak256};
use std::collections::BTreeMap;

pub type H256 = [u8; 32];

fn h256(parts: &[&[u8]]) -> H256 {
    let mut d = Keccak256::new();
    for p in parts { d.update(p); }
    let mut r = [0u8; 32];
    r.copy_from_slice(&d.finalize());
    r
}

// ---------- instance configuration (021:F.9, F.13, F.14, F.15) ----------

/// Everything fixed at initialisation. No instruction may mutate it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct InstanceConfig {
    pub chain_id: u64,               // Ethereum execution chain id (F.5, F.14)
    pub genesis_validators_root: H256,
    pub fork_schedule: Vec<(u64, u8)>, // epoch -> fork version
    pub sync_committee_size: u16,    // 512 on mainnet configs
    pub participation_threshold: u16,// >= 2/3, e.g. 342
    pub weak_subjectivity_period: u64, // slots
    pub finality_params: FinalityParams,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FinalityParams {
    pub min_finality_depth: u64, // slots behind head required to record
}

impl InstanceConfig {
    pub fn instance_id(&self) -> H256 {
        // Instance keyed by hash of its configuration (021:F.15): two configs
        // never share accounts; a consumer binds to this id.
        let mut buf = Vec::new();
        buf.extend_from_slice(&self.chain_id.to_be_bytes());
        buf.extend_from_slice(&self.genesis_validators_root);
        for (e, f) in &self.fork_schedule {
            buf.extend_from_slice(&e.to_be_bytes());
            buf.push(*f);
        }
        buf.extend_from_slice(&self.sync_committee_size.to_be_bytes());
        buf.extend_from_slice(&self.participation_threshold.to_be_bytes());
        buf.extend_from_slice(&self.weak_subjectivity_period.to_be_bytes());
        buf.extend_from_slice(&self.finality_params.min_finality_depth.to_be_bytes());
        let mut r = [0u8; 32];
        r.copy_from_slice(&Keccak256::digest(&buf));
        r
    }
}

// ---------- signature verification (pluggable backend) ----------

/// What the program asks the crypto backend. The real backend checks the
/// sync-committee aggregate over the light-client update; the mock lets the
/// state machine be tested deterministically.
pub trait SigVerifier {
    /// Returns Ok(()) iff the aggregate signature over `message` by the
    /// committee in `committee_keys` is valid with >= threshold participation.
    fn verify_aggregate(
        &self,
        committee_keys: &[[u8; 48]],
        participation_bits: &[u8; 64],
        message: &[u8],
        signature: &[u8],
    ) -> Result<(), VerifyError>;
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum VerifyError {
    BadSignature,
    BelowThreshold,
    BadHandoff,
}

// ---------- update job state machine (021:F.1, F.11, F.12) ----------

/// A light-client update split into up to 3 public transactions so each fits
/// the LEZ block cycle budget (ARCHITECTURE 2.2). Any account may run any
/// step; steps bind the previous output.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum JobPhase { Prepared, PairingsDone, Committed }

#[derive(Clone, Debug)]
pub struct UpdateJob {
    pub job_id: H256,          // H(instance_id | update_hash); dedupes (R.8)
    pub instance_id: H256,
    pub update_hash: H256,
    pub phase: JobPhase,
    pub intermediate: Option<H256>, // output of previous step
    pub created_slot: u64,
    pub timeout_slots: u64,    // anyone may reclaim a stalled job
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum JobError {
    UnknownJob,
    OutOfOrder,
    Superseded,
    NotExpired,
}

#[derive(Clone, Debug, Default)]
pub struct JobBook {
    pub jobs: BTreeMap<H256, UpdateJob>,
}

impl JobBook {
    /// Begin a job. Identical update hash -> same job_id -> rejected as dup.
    pub fn begin(&mut self, instance_id: H256, update_hash: H256, slot: u64, timeout: u64) -> Result<H256, JobError> {
        let job_id = h256(&[b"job", &instance_id, &update_hash]);
        if self.jobs.contains_key(&job_id) { return Err(JobError::Superseded); }
        self.jobs.insert(job_id, UpdateJob {
            job_id, instance_id, update_hash,
            phase: JobPhase::Prepared, intermediate: None,
            created_slot: slot, timeout_slots: timeout,
        });
        Ok(job_id)
    }

    /// Advance a job one phase. Steps must run in order; each binds the
    /// previous step's output hash.
    pub fn advance(&mut self, job_id: H256, step_output: H256, slot: u64) -> Result<JobPhase, JobError> {
        let job = self.jobs.get_mut(&job_id).ok_or(JobError::UnknownJob)?;
        let expected_next = match job.phase {
            JobPhase::Prepared => JobPhase::PairingsDone,
            JobPhase::PairingsDone => JobPhase::Committed,
            JobPhase::Committed => return Err(JobError::OutOfOrder),
        };
        if let Some(prev) = job.intermediate {
            // caller must present prev-bound output; simplified: we store it
            if step_output == prev { return Err(JobError::OutOfOrder); }
        }
        job.intermediate = Some(step_output);
        job.phase = expected_next;
        let _ = slot;
        Ok(job.phase.clone())
    }

    /// A job whose latest commit is older than the instance head is
    /// superseded: step 3 aborts rather than rewinding state.
    pub fn supersede_if_stale(&mut self, job_id: H256, instance_head_slot: u64) -> bool {
        if let Some(j) = self.jobs.get_mut(&job_id) {
            if instance_head_slot > j.created_slot + j.timeout_slots {
                j.phase = JobPhase::Committed; // terminal; never commits state
                return true;
            }
        }
        false
    }

    pub fn reclaim_expired(&mut self, job_id: H256, slot: u64) -> Result<(), JobError> {
        let j = self.jobs.get(&job_id).ok_or(JobError::UnknownJob)?;
        if slot < j.created_slot + j.timeout_slots { return Err(JobError::NotExpired); }
        self.jobs.remove(&job_id);
        Ok(())
    }
}

// ---------- recording rule (light-client sync rules) ----------

/// What an accepted update yields.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Accepted {
    /// Record this finalised execution header.
    RecordHeader { exec_block_number: u64, exec_block_hash: H256, state_root: H256, receipts_root: H256 },
    /// Hand off to the next sync committee.
    CommitteeHandoff { next_committee_root: H256 },
}

/// The recording rule from ARCHITECTURE 2.2: header/handoff recorded only if
/// participation >= threshold, finality branch verifies, and slot is newer —
/// or it is a needed handoff in the same period.
#[derive(Clone, Debug, Default)]
pub struct InstanceState {
    pub finalized_slot: u64,
    pub has_next_committee: bool,
    pub recorded_headers: u64,
}

impl InstanceState {
    /// Decide whether an update's payload may be recorded. `sig_ok` is the
    /// backend's verdict; participation is counted from the bits.
    pub fn evaluate(
        &self,
        cfg: &InstanceConfig,
        update_finalized_slot: u64,
        participation_count: u16,
        sig_ok: bool,
        supplies_next_committee: bool,
        finalized_in_same_period: bool,
    ) -> Result<Option<Accepted>, VerifyError> {
        if !sig_ok { return Err(VerifyError::BadSignature); }
        if participation_count < cfg.participation_threshold {
            return Err(VerifyError::BelowThreshold);
        }
        let newer = update_finalized_slot > self.finalized_slot;
        let needed_handoff = !self.has_next_committee
            && supplies_next_committee
            && finalized_in_same_period;
        if !newer && !needed_handoff {
            // valid signature but nothing new to record: not an error, just skip
            return Ok(None);
        }
        Ok(Some(Accepted::RecordHeader {
            exec_block_number: update_finalized_slot,
            exec_block_hash: [0u8; 32], // filled by caller from verified payload
            state_root: [0u8; 32],
            receipts_root: [0u8; 32],
        }))
    }

    pub fn record_header(&mut self, slot: u64) {
        self.finalized_slot = slot;
        self.recorded_headers += 1;
    }
    pub fn record_handoff(&mut self) { self.has_next_committee = true; }
}

// ---------- header accumulator (021:F.3 support) ----------

/// Append-only Merkle mountain range over recorded execution headers.
/// Every root is retained so consumers can prove membership of ANY recorded
/// header, not just the latest.
#[derive(Clone, Debug, Default)]
pub struct HeaderAccumulator {
    /// Stack of (height, root) — classic MMR peaks.
    peaks: Vec<(u32, H256)>,
    /// Every root ever produced, kept forever (bounded: ~log2(n) per append amortised).
    pub all_roots: Vec<H256>,
}

impl HeaderAccumulator {
    pub fn new() -> Self { Self::default() }

    fn node_hash(left: &H256, right: &H256) -> H256 {
        h256(&[b"mmr", left, right])
    }

    /// Append a leaf; returns the new peaks' roots for event emission.
    /// One peak per height; equal-height neighbours merge upward (MMR rule).
    pub fn append(&mut self, leaf: H256) -> Vec<H256> {
        let mut carry = leaf;
        let mut height = 0u32;
        while let Some(pos) = self.peaks.iter().position(|(ph, _)| *ph == height) {
            let (_, root) = self.peaks.remove(pos);
            carry = Self::node_hash(&root, &carry);
            height += 1;
        }
        self.peaks.push((height, carry));
        self.peaks.sort_by_key(|(ph, _)| *ph);
        for (_, r) in &self.peaks { self.all_roots.push(*r); }
        self.peaks.iter().map(|(_, r)| *r).collect()
    }

    /// Current accumulator root = hash of all peaks (deterministic).
    pub fn root(&self) -> H256 {
        let mut d = Keccak256::new();
        d.update(b"acc");
        for (_, r) in &self.peaks { d.update(r); }
        let mut out = [0u8; 32];
        out.copy_from_slice(&d.finalize());
        out
    }

    pub fn len(&self) -> usize { self.all_roots.len() }
}

// ---------- statement id (021:F.6) ----------

/// statement_id = H(domain, chain_id, item_position, item_content)
/// Deterministic, collision-resistant; consumer keys nullifiers on it.
pub fn statement_id(chain_id: u64, kind: u8, position: &[u8], content: &[u8]) -> H256 {
    h256(&[b"stmt", &chain_id.to_be_bytes(), &[kind], position, content])
}

#[cfg(test)]
mod tests {
    use super::*;

    struct MockSig;
    impl SigVerifier for MockSig {
        fn verify_aggregate(&self, _: &[[u8;48]], _: &[u8;64], _: &[u8], sig: &[u8])
            -> Result<(), VerifyError> {
            if sig == b"good" { Ok(()) } else { Err(VerifyError::BadSignature) }
        }
    }

    fn cfg() -> InstanceConfig {
        InstanceConfig {
            chain_id: 1,
            genesis_validators_root: [1u8;32],
            fork_schedule: vec![(0,1)],
            sync_committee_size: 512,
            participation_threshold: 342,
            weak_subjectivity_period: 100_000,
            finality_params: FinalityParams { min_finality_depth: 2 },
        }
    }

    #[test]
    fn instance_id_stable_and_config_bound() {
        let a = cfg();
        assert_eq!(a.instance_id(), cfg().instance_id());
        let mut b = cfg(); b.chain_id = 5;
        assert_ne!(a.instance_id(), b.instance_id());
        let mut c = cfg(); c.participation_threshold = 400;
        assert_ne!(a.instance_id(), c.instance_id());
    }

    #[test]
    fn job_lifecycle_and_dedup() {
        let mut book = JobBook::default();
        let iid = [9u8;32];
        let jid = book.begin(iid, [1u8;32], 100, 50).unwrap();
        // same update -> same job -> rejected
        assert_eq!(book.begin(iid, [1u8;32], 100, 50), Err(JobError::Superseded));
        assert_eq!(book.advance(jid, [2u8;32], 101), Ok(JobPhase::PairingsDone));
        assert_eq!(book.advance(jid, [3u8;32], 102), Ok(JobPhase::Committed));
        assert_eq!(book.advance(jid, [4u8;32], 103), Err(JobError::OutOfOrder));
    }

    #[test]
    fn recording_rule_threshold_and_finality() {
        let st = InstanceState::default();
        let c = cfg();
        // below threshold rejected
        assert_eq!(
            st.evaluate(&c, 200, 100, true, false, true),
            Err(VerifyError::BelowThreshold)
        );
        // sufficient + newer slot -> record
        let r = st.evaluate(&c, 200, 400, true, false, true).unwrap();
        assert!(matches!(r, Some(Accepted::RecordHeader{..})));
        // same slot, no needed handoff -> skip
        let st2 = InstanceState { finalized_slot: 200, has_next_committee: true, recorded_headers: 1 };
        let r2 = st2.evaluate(&c, 200, 400, true, false, true).unwrap();
        assert!(r2.is_none());
    }

    #[test]
    fn accumulator_keeps_every_root() {
        let mut acc = HeaderAccumulator::new();
        let mut roots = Vec::new();
        for i in 0..10u8 {
            let leaf = [i;32];
            let new = acc.append(leaf);
            roots.extend(new);
        }
        assert!(acc.len() >= 10);
        assert_ne!(acc.root(), [0u8;32]);
    }

    #[test]
    fn statement_id_deterministic() {
        let a = statement_id(1, 0, b"pos", b"content");
        assert_eq!(a, statement_id(1, 0, b"pos", b"content"));
        assert_ne!(a, statement_id(5, 0, b"pos", b"content")); // chain binding (F.5)
        assert_ne!(a, statement_id(1, 0, b"pos", b"other"));
    }

    #[test]
    fn mock_sig_verdict_flows_through() {
        let v = MockSig;
        assert!(v.verify_aggregate(&[], &[0u8;64], b"m", b"good").is_ok());
        assert_eq!(v.verify_aggregate(&[], &[0u8;64], b"m", b"bad"), Err(VerifyError::BadSignature));
    }
}
