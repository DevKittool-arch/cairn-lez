# Cairn Threat Model

## Adversaries

1. **Observer** — reads all public state on both chains, indefinitely,
   including their own deposits/redemptions. Target: Priv.1/Priv.2.
2. **Malicious relayer/submitter** — submits on users' behalf, tries to
   redirect, inflate fees, replay, or selectively censor. Target: Sec.3,
   Priv.6.
3. **Proof forger** — submits fabricated attestations, proofs, or headers.
   Target: Sec.2, 021:VS.1-VS.2.
4. **Committee attacker** — colluding/bought sync-committee members signing
   a false header. Cost quantified in Trust assumptions.
5. **Admin/freeze authority** — bounded by design: token-granularity only,
   cannot touch user funds directly, cannot rewrite verification logic
   (Sec.8).
6. **Verification-logic bug** — the dominant real-world bridge failure mode
   (Chainalysis: verification bugs are comparable to key compromise in
   losses). Mitigations: immutable verifier, audit, caps, freeze, failsafe.

## Trust assumptions

- **Ethereum:** honest sync-committee supermajority (>=342/512) per period;
  attack requires compromising or bribing committee members — sync-committee
  signatures are not slashable today, so cost = whatever that takes; with
  ~1/3 of stake an attacker holds ~342 seats with probability ~10^-53 per
  period. Exposure bound: at most one cap window (recommended defaults
  below) before freeze.
- **LEZ:** "security of the LEZ network" per the RFP's own trust model —
  concretely, the sequencer-quorum finality rule verified in-program
  (v1) or a Bedrock-verifying source (v2, when available).
- **ERC-20 issuers:** inherited risk, documented — an issuer can blacklist
  the vault and affect all holders of that wrapped token at once.
- **Weak subjectivity:** checkpoint correctness at instance init, verifiable
  via the core-module API; instances outside the window are replaced.
- **Proof systems:** RISC Zero (LEZ-native), `blst` fork, Helios-derived
  rules — all mature, audited-or-assessed components; no novel ZK primitives.

## Caps (Sec.4) — recommended defaults

| Scope | Default | Reasoning |
|---|---|---|
| Deposit, per Ethereum account, rolling 24h | $50,000 | Bounds single-actor exposure; above it, split across accounts/time |
| Release, per recipient, rolling 24h | $50,000 | Same bound outbound |
| Per-token global mint rate | $250,000/day | Caps aggregate drain speed for verification-bug scenarios |
| Per-token global release rate | $250,000/day | Same outbound; release delay (SR.3) adds reaction window |

Admin-adjustable per deployment. These bound worst-case loss from a
verification bug to roughly one window of flow plus freeze reaction time.

## Failsafe (Sec.9)

Scenario: a soundness bug is found post-deployment. Sequence:

1. Freeze authority halts mint/release on the affected half (independent
   per F.14/Sec.5).
2. Caps bound what was already in flight.
3. **Recovery without admin redirection:** depositors/burners prove their
   own entitlement through the ordinary claim/release path against a NEW
   deployment running the patched verifier, which honours in-flight
   positions (claims never expire — R.4). The old vault's escrowed funds are
   recovered by each user proving their deposit/burn exactly as in normal
   operation; the new deployment's verifier defines "valid" — the bug is
   fixed, not bypassed. No party identifies owners or redirects funds;
   entitlement proofs are the same zero-knowledge arguments users already
   generate.
4. If the bug is in a component whose fix changes proof semantics such that
   old witnesses can't be re-proven, the fallback is a migration window where
   the patched deployment accepts the old statement format for a bounded
   period — still claimant-proven, still bounded by the proven-loss scope.
5. If audit concludes no mechanism satisfies Sec.9's constraints, the
   proposal commits to documenting why and the fund treatment instead —
   decided at the M4 design freeze, before code depends on it.

## Key-management notes

- Vault: no owner keys over user funds; admin is registry/fee/freeze/caps
  only. Verification logic immutable — the "whoever can change it" risk is
  designed out (Sec.8).
- LEZ programs: same — authorities are configuration-scoped, never
  fund-moving.
- User secrets: seed-derived, never transmitted; relayers and provers see
  only public inputs and local witness.
