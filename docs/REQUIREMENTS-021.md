# RFP-021 Requirement Matrix — Cairn Attestor

Every hard requirement mapped to its mechanism and the milestone that delivers
it. M1 = foundations/reuse+measurements, M2 = attestation on testnet (see the
proposal's milestone table).

## Functionality

| # | Requirement | Mechanism | Delivered |
|---|---|---|---|
| F.1 | Light client in-program; verify updates + handoffs; follow canonical chain; check sync-committee aggregate itself | `cairn_attestor` program; Helios-derived rules over `blst`; instance accounts | M2 |
| F.2 | Verify a supplied header is finalised; reject others | Finality branch + >=2/3-of-512 participation + recording rule (newer slot, or handoff conditions) | M2 |
| F.3 | Inclusion for account, storage slot, event log by receipt position; execution roots bound to finalised header; reject invalid | MPT verification vs state/receipts roots under recorded headers; roots accepted only inside recorded header hashes | M2 |
| F.4 | Predicate over verified state; eq/ineq; expressible as data | Typed predicate bytecode evaluated in-program over attested values | M2 |
| F.5 | Statement binds chain identity; cross-chain rejection tested | `chain_id` + genesis validators root in instance config and statement; mainnet/Sepolia same-address test | M2 |
| F.6 | Deterministic collision-resistant statement id | `statement_id = H(domain, chain_id, position, content)` | M2 |
| F.7 | LEZ program on testnet; published interface; inclusion+predicate inside consuming tx; no reliance on earlier-tx results | Direct consumption path; SPEL IDL; library interface | M2 |
| F.8 | No new correlation signal; public inputs limited to consumer's choice; no consumer identity | Minimum public input = accumulator root + consumer nullifier; full event/state diff tests | M2/M5 |
| F.9 | Checkpoint, chain, finality params fixed at init; independent checkpoint-verification API | Immutable instance accounts; core-module API re-fetching via beacon module | M1 (API), M2 |
| F.10 | Out-of-window instance replaced, not refreshed; migration documented | Fresh instance init; consumer migration doc | M2 |
| F.11 | Advancing is permissionless; no allowlist/role | Update jobs runnable by any account; job-binding prevents double-apply | M2 |
| F.12 | Submitter is liveness-only; every off-chain participant identified and justified | Threat model participants table; update daemon is optional infrastructure | M2 |
| F.13 | No instruction rewrites checkpoint/chain config | Program exposes no such instruction; enforced by account immutability | M2 |
| F.14 | Any EVM-consensus chain, mainnet or testnet, unmodified program | Chain binding is instance configuration; fork schedule data-driven | M2 |
| F.15 | Multiple independent instances coexist; consumer binds to one | Instances keyed by `H(config)`; lineage rule for fork successors (one successor per parent, epoch-gated) | M2 |

## Usability

| # | Requirement | Mechanism | Delivered |
|---|---|---|---|
| U.1 | Core module for consumers/operators | `cairn-attestor` Logos core module | M2 |
| U.2 | CLI: produce/verify(dry-run)/submit-update/read-config; same typed errors | Headless CLI sharing the program's error codes | M2 |
| U.3 | Update-submitting component as module + headless daemon; configurable endpoints; logging; clean shutdown | `cairn-updater` daemon (need-before-gas check + per-instance randomised deferral) | M2 |
| U.4 | SPEL IDL | `cairn_attestor.json` | M2 |
| U.5 | Typed errors for every failure mode | Error enum mirrored CLI<->program | M2 |
| U.6 | Two reference consumers: ERC-20 transfer and native ETH transfer | `examples/` consumer programs | M2 |

## Reliability

| # | Requirement | Mechanism | Delivered |
|---|---|---|---|
| R.1 | Deterministic, reproducible verdicts | Pure verification; golden-vector test suite | M1/M2 |
| R.2 | Rejected attestation consumes nothing | Read-only verify inside consumer tx | M2 |
| R.3 | Statement over finalised header valid indefinitely; rotations never invalidate | Headers append-only in accumulator; roots retained forever | M2 |
| R.4 | Handoff tracking survives restart | Daemon persists last verified state; resumes mid-chain | M2 |
| R.5 | RPC failure leaves recoverable state | Daemon checkpointing + retry | M2 |
| R.6 | Reuse assessed and budgeted | Section 2.5 evaluation in M1 with published decision | M1 |
| R.7 | Stalled instance loses no safety; resumes with no manual repair | Permissionless updates; verified chain intact | M2 |
| R.8 | Concurrent duplicate updates rejected cleanly | Job accounts keyed by update hash; applied-update check | M2 |
| R.9 | Submitter checks need-before-gas | Daemon queries instance head first | M2 |
| R.10 | Cost spread across operators | Per-instance randomised deferral before submission | M2 |
| R.11 | Statements independent; private-tx state computable pre-inclusion | Pure functions of public inputs + witness | M2 |
| R.12 | Green CI on default branch | CI from M1 | all |

## Performance

| # | Requirement | Mechanism | Delivered |
|---|---|---|---|
| P.1 | Attestation+predicate in one LEZ tx at budget | Hashing-only private path (BLS on public update path); M1 feasibility gate | M1/M2 |
| P.2 | Cost measurement primary output, by action, reproducible | Benchmark harness in repo, RFP-020 methodology | M1/M2 |
| P.3 | Amortised tracking cost at recommended cadence | Documented with cadence recommendation | M2 |
| P.4 | User-device proving practical; measured min spec declared | Claim/attest guests benchmarked on declared hardware | M2/M5 |
| P.5 | End-to-end latency breakdown | Measured: finality, update availability, verify | M2 |
| P.6 | Off-chain component resources documented | Daemon profiling report | M2 |
| P.7 | Storage growth + 1y/5y projections | Accumulator/committee-state model | M2 |
| P.8 | Cycle delta vs hypothetical BLS precompile | Reported; precompile noted public-tx-only | M2 |
| P.9 | No action scales with accumulated storage | Constant-size verifies; accumulator depth fixed at 32 | M2 |

## Supportability

| # | Requirement | Mechanism | Delivered |
|---|---|---|---|
| S.1 | Deployed+tested on LEZ testnet 0.4 attesting Ethereum testnet | M2 acceptance on public testnet; standalone-sequencer fallback documented | M2 |
| S.2 | E2E integration tests in CI (LEZ sequencer + Ethereum testnet/fork) | CI pipeline | M1+ |
| S.3 | Core-module developer docs | docs/consumer-guide | M2 |
| S.4 | "Recommended Consumer Pattern" section | Nullifier-from-statement-id, chain-binding check, error handling, refuse-don't-fallback | M2 |
| S.5 | CLI/operator docs | docs/operator-guide | M2 |
| S.6 | Trust assumptions document | Committee assumption + attack cost, checkpoint provenance, what proofs do/don't prove, participant observability, degradation conditions | M2 |
| S.7 | Operator role document | Cost, cadence, permissionless start, concurrent-operator expectations, stall detection | M2 |
| S.8 | Independent audit before production; report published | Audit milestone (Logos-contracted) | M6 |
| S.9 | Module catalog via logos-modules-release-base | Catalog repo + release-action | M2/M5 |
| S.10 | Release via logos-modules-release-action | CI release job | M5 |
| S.11 | Design decision log current each milestone | docs/DECISIONS.md | all |

## Verification Security

| # | Requirement | Mechanism | Delivered |
|---|---|---|---|
| VS.1 | Reject fabricated chain (central adversarial test) | Explicit negative test: self-consistent header+proof over non-finalised state must fail | M1/M2 |
| VS.2 | Reject: bad handoff chain, sub-threshold signatures, non-finalised header, tampered roots, cross-chain replay, predicate over unattested state | Negative suite per item, incl. consensus-specs + Helios vectors | M2 |
| VS.3 | Verification logic not swappable via mutable ProgramId | Verifier pinned in program code; migration = new deployment; consumer docs warn against mutable pointers | M2 |
| VS.4 | Document compromised-committee failure modes + consumer exposure bounds | Trust doc + caps/freeze guidance | M2 |
| VS.5 | Docs state trustless model + liveness-only participants | README + trust doc | M2 |
| VS.6 | Update accepted on proof validity alone | No identity checks anywhere in update path | M2 |

## Soft requirements

| # | Mechanism |
|---|---|
| SR.1 Recorded-statement account | Shared verification core; trust caveat documented (M3 stretch) |
| SR.2 Batching | Multi-statement verify over one header in one tx (M3 stretch) |
| SR.3 Historical state | Beacon historical summaries for older headers (M3 stretch) |
| SR.4 Richer predicates | Multi-value predicates already data-encoded; compound form documented |
| SR.5 Operator incentive | Permissionless + deferral; optional reward noted, must preserve F.11 — evaluated in M3 |

## Out of scope (acknowledged)

No application actions, no uniqueness enforcement (consumer's job — the bridge
supplies nullifiers per its own pattern), no hiding of Ethereum activity, no
BLS precompile (follow-on RFP if P.2 says so), no novel circuits/acceleration.
