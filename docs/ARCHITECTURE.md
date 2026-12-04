# Cairn Architecture

Two coupled deliverables in one codebase:

- **Cairn Attestor** — the RFP-021 primitive: a LEZ program that tracks
  Ethereum finality through the sync committee and emits verified statements
  about finalised Ethereum state.
- **Cairn Bridge** — the RFP-022 application: an Ethereum vault plus a LEZ
  bridge program that mints and releases wrapped assets against attestations
  (inbound) and against succinct proofs of LEZ burns (outbound).

Unprefixed requirement IDs (F, R, U, P, S, Priv, Sec, SR) are RFP-022's;
`021:` prefixed IDs are RFP-021's.

## 1. Shape

```
Ethereum                                        LEZ
--------                                        ---
Vault (immutable, no upgrade path)              cairn_attestor program (immutable)
  deposit(token, denom, C_d, memo)  ──────►       per-instance accounts:
                                                  checkpoint, chain id, fork
                                                  schedule, finality params
                                                update jobs (up to 3 public txs
                                                  per light-client update)
                                                header accumulator (MMR of
                                                  every recorded execution
                                                  header; all roots kept)
                                              cairn_bridge program (immutable)
  release(vault, token, dest, amt, N_e, pi) <───  claim: private tx, proves
                                                  deposit attestation +
                                                  opens C_d + fresh nullifier
                                                burn: private-or-public tx,
                                                  burns wrapped token,
                                                  publishes {N_b, R_b}
```

Every cross-chain leg uses the same skeleton: a hiding commitment on the
source chain, a nullifier on the destination chain, and a proof that connects
them without revealing the counterparty (Privacy #1-#3). Sections 4 and 5 give
the exact constructions.

## 2. Cairn Attestor (RFP-021)

### 2.1 Instances

One program, many instances. An instance is a set of program-owned accounts
keyed by `H(config)` containing: the weak-subjectivity checkpoint (genesis
validators root, fork schedule, chain id), finality parameters, and the
tracked consensus state. Written once at initialisation; no instruction
rewrites them (021:F.9, F.13). Stale instances are replaced by fresh ones,
never refreshed (021:F.10). Multiple instances coexist independently
(021:F.14, F.15). A fork scheduled after initialisation is handled by a
successor instance seeded from the parent's committee and last header; the
parent accepts exactly one successor (first whose epoch has passed and which
records a header), keeping each lineage linear. Consumers accept roots across
a lineage; every root still required the configured committee threshold under
a fork version fixed at initialisation.

### 2.2 Following Ethereum: permissionless updates

Any account may advance an instance by submitting light-client update
material fetched through the Logos Ethereum core module (beacon API endpoints
exposed by `logos-evm-beacon-api-module`, execution reads through
`logos-evm-eth-rpc-module` in verified-proxy mode; receipts are proxied on
trust, which is safe for the claim path because the proof checks the receipts
root itself).

Verification runs the rules of the Ethereum light-client specification
(Helios-derived): sync-committee aggregate signature over the finality update,
>=2/3 participation of the 512-member committee, finality and execution
branches, ordered committee handoffs. BLS12-381 verification uses the `blst`
implementation maintained for the RISC Zero zkVM; pairing and hashing costs
are measured in-program (021:P.2-P.9).

LEZ executes a public transaction under a ~10M-cycle block budget. A full
update exceeds that at some participation levels, so an update is split into
a job of up to three sequenced public transactions (prepare -> pairings ->
commit), each binding the previous step's output; any account may run any
step, and a step that finds its job superseded aborts (021:F.11, F.12).
Milestone M1 measures each step; if a single-transaction path fits the budget
at target load it is used instead. This is the budget-driven conclusion the
spec's cost-measurement section exists to produce; we commit to publishing
the numbers either way.

On acceptance the instance records the finalised execution payload header
(number, hash, state root, receipts root) into the header accumulator — an
append-only Merkle mountain range whose every root is retained, so consumers
can prove membership of any recorded header, not only the latest
(021:F.2, F.3). From the Gloas fork the light-client header commits the
execution block hash rather than the full header; instances then record the
hash, consumers supply the header, and finality depth is computed from the
header's own number.

Recording rule: a header or handoff is recorded only if (a) >=342 of 512
participation bits; (b) a finality branch verifies; (c) the finalized slot is
newer than the recorded one, or the instance lacks the next committee, the
update supplies it, and its finalized header is in the same period as its
attested header. The current slot comes from LEZ's clock, never the submitter.

### 2.3 Statements

Inside the consuming transaction, a statement library verifies:

- an **account** (balance, nonce) against the state root,
- a **storage slot** against the state root,
- a **log** by (tx index, receipt index, log index) against the receipts
  root,

via Merkle-Patricia proofs, then evaluates a consumer-supplied predicate —
equality/inequality and ordered comparisons over attested values, encoded as
data so consumers need not modify the module (021:F.3, F.4). Execution roots
are accepted only under a header whose hash the instance recorded
(021:F.3); headers linked by parent hash to a recorded one are also accepted,
bounded by the configured finality depth.

Every statement carries `statement_id = H(domain, chain_id, item_position,
item_content)`: deterministic, collision-resistant, suitable as a consumer
nullifier key (021:F.6). Public inputs are whatever the consumer chooses;
the minimum disclosure is one accumulator root and the consumer's nullifier —
no header, no item, no consumer identity (021:F.8).

A recorded-statement account (soft requirement 021:SR.1) amortises cost for
popular statements, sharing the same verification core as the direct path,
with the trust caveat documented (the account's writer is trusted; the direct
path is not).

### 2.4 Checkpoint and trust

The weak-subjectivity checkpoint is supplied at instance initialisation and
is independently verifiable: the Logos core module exposes an API that
re-fetches the checkpoint material through the beacon module and compares it
against public Ethereum sources (021:F.9). Trust assumptions are documented
plainly: honest sync-committee supermajority, the cost of the attack it
admits, and the weak-subjectivity window after which an instance must be
replaced (021:S.6, VS.4). A stronger anchor (full validator set) is costed in
the decision log and rejected for v1 unless M1 measurements say otherwise.

### 2.5 Reuse assessment (021:R.6)

Before writing consensus code we evaluate, in M1: `a16z/helios`
`consensus-core`, `boundless-xyz/r0vm-helios` (RISC Zero guest, zkSecurity
audited), `succinctlabs/sp1-helios`, and `datachainlab/ethereum-light-client-rs`
(Quantstamp-audited verifier crates). Selection criteria: rule fidelity to the
consensus spec across Fulu/Gloas vectors, licence compatibility (MIT/Apache),
and in-program cycle cost on LEZ 0.4. The audit scope covers whatever we ship
plus any patch layer; upstream-audited components keep their audit status.
The decision and its measurements go in DECISIONS.md.

## 3. Cairn Bridge — shared mechanics (RFP-022)

### 3.1 Denominations and registry

Each registered token has a fixed set of permitted amounts — denominations —
on both chains, per token, admin-curated (F.8, F.10). Baseline schedule per
token: a powers-of-ten grid fine enough for retail flows (e.g. USDC:
{100, 1k, 10k, 100k}); the registry stores the exact list. Registration
records: Ethereum address, LEZ wrapped mint, decimals, permitted amounts,
per-token caps; registration rejects amounts not exactly representable in the
LEZ mint's precision (decimal normalisation per Design Rationale). Registry
changes take effect for new deposits only; in-flight claims stay valid
(F.4/R.4).

### 3.2 Secrets and recovery (F.9, R.5)

All bridge secrets derive from the user's existing wallet seed by
domain-separated KDF — nothing is generated, stored, or backed up separately:

- `s_i = KDF(seed, "cairn/dep", i)` — deposit secret for the i-th deposit
- `b_i = KDF(seed, "cairn/burn", i)` — burn blinding/nullifier secret
- `r_j = KDF(seed, "cairn/rel", j)` — release secret for the j-th redemption

Recovery: a client restored from seed alone re-scans its own Ethereum
deposits (its address is public) and its LEZ burn history, re-derives each
secret by index, and rediscovers every claimable deposit and unreleased burn
(R.5, F.9). No server-side index exists or is needed; chain state is the
index.

### 3.3 The nullifier discipline

Both directions publish, on the destination chain, a nullifier that (a) is
unique per source event, (b) cannot be computed from anything public on the
source chain, and (c) is revealed only by the party holding the derived
secret. This is what makes counterparty-submitted transactions safe (Sec.3)
and what preserves unlinkability (PRIVACY.md): the Ethereum-side value and
the LEZ-side value are related only through a secret.

## 4. Inbound: deposit -> claim -> mint (F.1-F.4, F.8, F.17)

**Deposit (Ethereum).** The user calls `deposit(token, denom, C_d, memo)` on
the vault, sending exactly `denom` units (native ETH via `deposit{value}`
with the same arguments; USDT-style non-boolean `transfer` handled via
SafeERC20, F.17). `C_d = H(s_i | lezDestCommit | nonce)` where
`lezDestCommit` commits to the chosen LEZ destination — a private account by
default, or a public account on explicit opt-in (U.6, Priv.7) — and `memo`
carries an encrypted note for the user's own records. The transaction and
its event reveal only `(token, denom, C_d, memo, block)`: no LEZ identifier
of any kind (F.2, Priv.3).

**Claim (LEZ).** A permissionless relayer (or the user) submits a private LEZ
transaction containing a RISC Zero proof that verifies:

1. the deposit log is included under a header the bound attestor instance
   recorded (direct path of section 2.3);
2. the log's `(token, denom, C_d)` match the registered token and a permitted
   denomination;
3. the witness opens `C_d` to `(s_i, lezDest)` — only the seed holder can
   produce this opening;
4. `N_mint = H(s_i | statement_id)` has not been consumed.

On success the bridge mints `denom` wrapped units to `lezDest` (private
account: the destination stays inside the proof; public account: revealed by
user choice). `N_mint` is recorded in a nullifier set, making double-minting
impossible (R.3, Sec.6). Mint is atomic: failure leaves the deposit claimable
forever (R.1, R.4 — claims never expire).

**Fee (F.13).** A flat per-denomination fee schedule, set per deployment,
charged in the wrapped token: of the `denom` minted, `fee_mint(denom)` goes to
the relayer plus protocol treasury, the remainder to the user. Flat per denom
means the fee cannot fingerprint a user (F.8). Both components are wrapped
tokens, so supply stays <= vault holdings (Sec.6).

**Relayer.** Any party may submit claims; the relayer learns only public
inputs (accumulator root, nullifier, mint event) — never `s_i`, never the
destination on the private path. A relayer can delay (liveness only) but
cannot redirect, inflate the fee (fixed schedule), forge (proof), censor
selectively without detection (anyone can submit), or deanonymise
(DR-5, R.9, Priv.6).

## 5. Outbound: burn -> relay -> release (F.5-F.7)

**LEZ-side finality.** Ethereum can verify a LEZ burn only against finalised
LEZ state. LEZ v0.4's consensus (Bedrock) has no Ethereum-verifiable light
client today. The design therefore ships a `LEZHeaderVerifier` interface on
the vault with two implementations:

- **v1 (testnet and interim):** a consensus module verifying LEZ block
  headers and sequencer quorum signatures — the same threshold LEZ itself
  uses — inside the RISC Zero guest. This verifies that the burn executed in
  a block the LEZ sequencer set attested final. It is a stated, documented
  deviation from strict trustlessness bounded by testnet caps; the RFP's own
  trust model names "the security of the LEZ network" as an assumption, and
  sequencer-quorum finality is exactly that assumption made verifiable rather
  than trusted.
- **v2 (when available):** any source that verifies Bedrock finality
  cryptographically on Ethereum, plugged into the same interface; the vault
  accepts it unchanged because the interface is fixed at deployment
  (Sec.8).

**Burn (LEZ).** The holder burns `denom` wrapped units (private or public
account, holder's choice — F.6) and the burn transaction publishes a compact
burn record `{chain_id, program_id, token, denom, N_b, R_b}` where
`N_b = H(b_i | burn_index)` distinguishes burns and `R_b = H(r_j)` commits to
the release secret derived from the holder's seed. No Ethereum address,
amount other than the fixed denom, or timing hint is published (F.5, Priv.2,
Priv.3).

**Relay (LEZ).** A permissionless daemon watches final LEZ blocks and
maintains a burn Merkle tree on LEZ. Anyone may run it; it is liveness-only
(R.9).

**Release (Ethereum).** The user (or relayer) submits `release()` to the
vault with a RISC Zero Groth16 proof whose public inputs are
`(vault_id, token, denom, ethDest, N_e)` and whose witness contains: the LEZ
burn record, its position in a finalised LEZ block, the LEZ finality proof,
`b_i`, `r_j`, and the opening of `R_b`. The guest proves:

1. the burn record exists in LEZ state finalised under the configured LEZ
   finality rule;
2. `H(r_j) = R_b` — binding the release to the secret committed at burn time;
3. `N_e = H(N_b | r_j)` — the spend nullifier;
4. `token`/`denom` match a registered pair and the burn amount equals the
   denomination.

The vault checks `N_e` unspent (double-release impossible: `r_j` is fixed by
`R_b`, so a second proof for the same burn yields the same `N_e` — Sec.3,
Sec.6), checks caps and freeze, and sends `denom - fee_release(denom)` of the
underlying asset to `ethDest`, with the flat fee to treasury. `ethDest` is a
public input of the release transaction but is bound to nothing on LEZ — the
burn never saw it (F.5, Priv.2).

Why `N_e` preserves unlinkability: the observer sees `N_b` on LEZ and `N_e`
on Ethereum, but computing `N_e` requires `r_j`, which exists only inside the
proof. No public value on either chain connects them (PRIVACY.md section 3).

## 6. Admin, caps, freeze, fees (F.10-F.14, Sec.4, Sec.5)

- **Registry (F.10):** admin authority (RFP-001) registers/deregisters
  tokens; deregistration stops new deposits, never strands in-flight claims
  (documented migration path).
- **Caps (F.11, Sec.4):** rolling-window value caps per account on deposits
  (Ethereum sender) and releases (recipient); recommended defaults and
  reasoning published in THREAT-MODEL.md. On the private claim path,
  per-account capping is impossible without breaking privacy; instead a
  per-token global rate cap bounds aggregate throughput — documented as the
  designed consequence of privacy, alongside the freeze authority's
  token-granularity limit.
- **Freeze (F.14, Sec.5):** freeze authority (RFP-002) pauses mint and/or
  release, globally or per token, independently on each chain half.
- **Fees (F.13):** flat per-denomination, configurable per deployment, both
  legs — wrapped token on mint, underlying token on release (taken from the
  released amount); zero-able by admin.
- **Finality depth (F.12):** configurable per deployment per direction;
  recommended defaults (Ethereum: finalised checkpoint, ~2 epochs; LEZ: the
  sequencer-finality rule) documented with residual-risk analysis; changes
  never invalidate outstanding claims.

## 7. Multi-deployment and versioning (F.15, F.16, Sec.8)

Each deployment = one vault address + one `(chain_id, program_id)` pair,
recorded mutually at deployment and checked inside every proof
(F.15 — a deposit valid for chain A is never accepted for chain B). Multiple
entities run independent configurations with strict separation: separate
vaults, programs, registries, authorities, caps, fee recipients (F.16). The
client identifies a configuration by its `(vault, chain_id, program_id)`
triple and switches explicitly.

Verification logic is immutable (Sec.8): no upgrade path, no mutable
verifier pointer. A bug means freeze + a new deployment; in-flight deposits
and burns are honoured by the migration procedure in THREAT-MODEL.md
(failsafe), which preserves the Sec.9 constraints (claimant-proves-entitlement
only, no admin redirection, bounded to proven-loss scope).

## 8. Off-chain participants (DR-5, R.9, Priv.6)

| Participant | Role | Can affect |
|---|---|---|
| Claim relayer | submits private claim txs | liveness only |
| Burn relay daemon | mirrors final LEZ blocks | liveness only |
| Update submitter (attestor) | advances consensus state | liveness only |
| Prover (user device) | generates claim/release proofs | none — user-side |
| RPC endpoints | data availability | liveness only |

No participant holds keys, can redirect funds, forge proofs, selectively
censor without public detectability, or learn counterparty links. Users may
switch participants per operation (Priv.6).

## 9. Performance plan (P.1-P.7)

- In-program costs measured with the RFP-020 methodology; per-claim verify +
  mint must fit one LEZ transaction at the prevailing budget (P.1) — the
  attestation's expensive half (BLS) is amortised onto the public update path
  precisely so the private claim pays only hashing (021:P.1-P.3).
- User-side proving (RISC Zero on the claim/release guests) measured on a
  mid-range laptop and a declared minimum spec; targets are set in M1 and
  reported per milestone (P.4).
- Latency budgets: deposit->mint = Ethereum finality (~13 min) + update
  availability + privacy delay + verify; burn->release = LEZ finality + relay
  cadence + proving + Ethereum inclusion. Each component measured and
  published (P.5).
- Storage growth (nullifier sets, header accumulator, burn tree) projected at
  1M/10M operations (P.7; 021:P.7 for committee state).

## 10. Clients and modules (U.1-U.10)

Logos core modules for both flows plus admin; a headless CLI/daemon for the
relay, updater and monitor (U.3); mini-app defaulting to private accounts and
fixed denominations with a live leak indicator (U.5, U.6); SPEL IDL for the
LEZ programs (U.4); module catalog release via
`logos-modules-release-action` (U.10, S.3); typed, non-deanonymising error
messages for every failure mode (U.8); configurable Ethereum RPC and LEZ
sequencer endpoints (U.9); Linux+macOS (S.2). A supplementary web app for
common Ethereum wallets is evaluated under SR.5 with its security trade-offs
documented; the Logos-module path remains the trusted baseline.
