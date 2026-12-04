# Cairn Design Decision Log

Current at design freeze (proposal submission). Updated each milestone.

## DR-1 — Attestation architecture: in-program light client + shared header accumulator

- **Context:** 021:F.1-F.3 require finality + inclusion verified in-program;
  BLS12-381 verification is expensive.
- **Options:** (a) prove updates off-chain in RISC Zero and verify a succinct
  proof on LEZ (SP1-Helios/r0vm-helios pattern); (b) verify sync-committee
  signatures directly in the LEZ program on the public path.
- **Chosen:** (b), with chunked multi-transaction updates if the ~10M-cycle
  budget requires it.
- **Rationale:** LEZ runs RISC0, so in-program BLS via `blst` avoids a second
  proof layer and its verification cost; the spec's cost section anticipates
  exactly this measurement. (a) remains the fallback if M1 measurements show
  in-program verification infeasible at required cadence — decision
  re-opened by data, not preference.
- **Trade-off:** public-path throughput vs per-attestation proving cost;
  measured in M1 (021:P.2, P.8).

## DR-2 — Reuse base: Helios rules + blst fork, assessed in M1

- **Context:** 021:R.6 requires assessing r0vm-helios, SP1 Helios,
  ethereum-light-client-rs before rewriting.
- **Chosen:** evaluate all; default plan is Helios-derived rules with the
  signature layer on RISC Zero's audited `blst` fork; switch to
  ethereum-light-client-rs if its post-audit delta is smaller.
- **Rationale:** rule fidelity to consensus-specs vectors is the dominant
  risk; whichever base passes the full Fulu/Gloas vector suite with least
  custom code wins.

## DR-3 — Fixed denominations (hard baseline)

- **Context:** F.8 requires amounts not to fingerprint; SR.1 invites
  commitments later.
- **Chosen:** per-token denomination sets as the baseline; commitment-based
  amounts documented as a non-breaking migration.
- **Rationale:** spec calls fixed denominations "the simpler and better-
  understood mitigation, the expected baseline"; commitments are heavier and
  can layer on later because mint/burn amounts are program-internal.

## DR-4 — Nullifier transform `N_e = H(N_b | r_j)` (and `N_mint = H(s_i | statement_id)`)

- **Context:** naive designs either link legs deterministically (reusing the
  source-chain identifier) or allow double-spend (secret mixing outside the
  proof).
- **Chosen:** destination-chain nullifier = hash of (source identifier |
  seed-held secret proven inside the witness); the secret is bound at source
  time (`R_b = H(r_j)`), making it unique per event.
- **Rationale:** only construction satisfying Priv.1/2 + Sec.3/6
  simultaneously; see PRIVACY.md sections 2-3.

## DR-5 — Seed-derived secrets, no stored state

- **Context:** F.9/R.5 demand recovery from existing credentials with no
  separately-backed-up secret.
- **Chosen:** `KDF(seed, domain, index)` for deposit/burn/release secrets;
  chain state as the index.
- **Rationale:** ad-hoc secrets generated mid-flow are unrecoverable on loss
  (spec's own warning); deterministic derivation makes wiped clients whole.

## DR-6 — Outbound finality: sequencer-quorum verification in-program (v1),
Bedrock-verifying source interface (v2)

- **Context:** F.7 requires cryptographic verification of LEZ burns on
  Ethereum; LEZ v0.4 finality is not yet Ethereum-verifiable.
- **Chosen:** `LEZHeaderVerifier` interface; v1 verifies block headers +
  sequencer quorum signatures in the RISC Zero guest (the same assumption the
  RFP's trust model names — "security of the LEZ network"); v2 accepts any
  Bedrock-verifying source unchanged.
- **Trade-off:** stated deviation from strict trustlessness, bounded by
  testnet caps and documented; the alternative (trusted multisig attestor)
  was rejected as it adds a key-custody trust vector the RFP exists to
  remove.

## DR-7 — Flat per-denomination fees

- **Context:** F.13 requires configurable fees that don't fingerprint (F.8).
- **Chosen:** flat schedule per (token, denom, direction); admin-set, zero-able.
- **Rationale:** any amount-proportional or user-variable fee is a
  fingerprint; flat-per-denom is uniform within the anonymity set.

## DR-8 — Immutable verification logic, failsafe via claimant-proven recovery

- **Context:** Sec.8 forbids swapping verification; Sec.9 demands a failsafe
  that can't become a backdoor.
- **Chosen:** no upgrade path; bug response = freeze + new deployment whose
  patched verifier honours in-flight positions through the ordinary
  claimant-proven path.
- **Rationale:** preserves both constraints; admin never identifies owners.
  Fallback documentation path committed if constraints prove unsatisfiable
  (decided at M4 freeze).

## DR-9 — Private-by-default with public opt-in

- **Context:** U.5/U.6, Priv.6/7.
- **Chosen:** private LEZ accounts preselected; public path requires explicit
  confirmation; leak indicator always visible.
- **Rationale:** spec requires privacy without user action; public accounts
  are a legitimate choice but never the default.

## DR-10 — Fee payer = relayer paid in bridged asset

- **Context:** Design Rationale "fee payers correlate" — self-paid gas
  re-identifies users.
- **Chosen:** relayers submit and are compensated from the minted/released
  amount at the flat schedule; user accounts never hold gas for bridge ops.
- **Rationale:** removes the funding-source correlation entirely.
