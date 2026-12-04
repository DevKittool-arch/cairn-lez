# RFP-022 Requirement Matrix — Cairn Bridge

IDs are RFP-022's (F, U, R, P, S, Priv, Sec, SR). `021:` items are delivered
by the attestor half (see REQUIREMENTS-021.md).

## Functionality

| # | Requirement | Mechanism | Delivered |
|---|---|---|---|
| F.1 | Vault escrows registry ERC-20s + native ETH without WETH conversion | `deposit()` payable + ERC-20 path; same args for ETH | M3 |
| F.2 | Deposit never reveals LEZ destination | Only `(token, denom, C_d, memo)` published; destination inside `C_d` opening | M3 |
| F.3 | LEZ mint on cryptographic deposit verification; consumes 021 attestation; uniqueness keyed on statement id | Claim proof: attestation of deposit log + `C_d` opening + `N_mint` nullifier set | M3 |
| F.4 | Mint to private or public LEZ account, depositor's choice | `lezDestCommit` opens to either; private is default | M3/M5 |
| F.5 | Burn never reveals Ethereum destination | Burn publishes only `{N_b, R_b}`; destination exists only inside release proof | M4 |
| F.6 | Burn from private or public LEZ account | Holder's choice; private default | M4 |
| F.7 | Vault releases on cryptographic verification of LEZ burn, natively on Ethereum | RISC Zero Groth16 proof: LEZ burn in finalised block + `R_b` opening + `N_e` spend-nullifier | M4 |
| F.8 | Ethereum-visible amounts don't identify mint/burn | Fixed denominations per token; flat per-denom fees | M3 |
| F.9 | Recover unclaimed deposits/unreleased burns from existing credentials | All secrets = KDF(seed, domain, index); chain state is the index; ARCHITECTURE 3.2 | M5 |
| F.10 | Admin registry: register/deregister with docs | Registry accounts + delisting runbook | M3 |
| F.11 | Global + per-token rolling-window caps, per account | Vault: per-sender deposit caps, per-recipient release caps; bridge: per-token global rate on private path (documented privacy consequence) | M3/M4 |
| F.12 | Finality depth configurable per deployment per direction; changes don't invalidate outstanding claims | Config accounts; claims keyed on recorded headers that remain valid | M3/M4 |
| F.13 | Protocol fee both legs, configurable denomination+rate, non-fingerprinting, zero-able | Flat per-denom schedule in wrapped token (mint) and underlying (release); admin-set | M3/M4 |
| F.14 | Freeze mint/redeem globally or per token, independently per chain half | Freeze authority on vault and bridge program separately | M3/M4 |
| F.15 | Each deployment bound to one `(contract, chain_id)` <-> `(zone, program_id)` pair, checked in proofs | Pair recorded at deploy; inside every proof's public inputs | M3 |
| F.16 | Multiple independent configurations, strict separation | Separate vault/program/registry/authority per entity; client selects by triple | M3/M5 |
| F.17 | USDT-style non-boolean transfers | SafeERC20 handling both return conventions | M3 |

## Usability

| # | Requirement | Mechanism | Delivered |
|---|---|---|---|
| U.1 | Core functionalities as Logos core modules for ui modules | `cairn-bridge` core module: deposit, claim, redeem, release, recovery, registry admin | M5 |
| U.2 | Mini-app and/or CLI covering both flows | Mini-app (default) + CLI parity | M5 |
| U.3 | Long-running off-chain parts as modules + headless CLI/daemon | Relay daemon, updater daemon, monitor — install/configure/run/monitor docs | M4/M5 |
| U.4 | SPEL IDL | `cairn_bridge.json` | M3 |
| U.5 | Privacy mitigations on by default; leak indicator; recommended params preselected | Fixed denom, delayed submission, relayer path all defaults; indicator shows exposure of current choices | M5 |
| U.6 | Default to private accounts; public path needs explicit action | Private preselected; public opt-in with confirmation | M5 |
| U.7 | Docs explain public vs private at each step | In-app + docs exposure guide | M5 |
| U.8 | Actionable errors, non-deanonymising | Typed errors; failures reveal nothing about which deposit/burn | M3/M5 |
| U.9 | User-changeable Ethereum RPC and LEZ sequencer | Settings in module + CLI flags | M5 |
| U.10 | Modules in own catalog from logos-modules-release-base | Catalog repo + release-action | M5 |

## Reliability

| # | Requirement | Mechanism | Delivered |
|---|---|---|---|
| R.1 | Mint atomic; failed claim leaves deposit claimable | Nullifier consumed only on success; claim retry-safe | M3 |
| R.2 | Burn/release atomic per stage | Burn preserves entitlement until release proof succeeds; failed release leaves `N_e` unspent | M4 |
| R.3 | No double claim/release under adversarial retry | `N_mint` and `N_e` nullifier sets; deterministic per secret | M3/M4 |
| R.4 | Valid claim never expires | No expiry anywhere; finality-depth changes don't retro-invalidate | M3 |
| R.5 | Position recovery complete from credentials alone | KDF secrets + chain scan; tested recovery suite | M5 |
| R.6 | RPC/connectivity failure recoverable, no duplicate work | Daemon checkpoints; idempotent submissions | M4/M5 |
| R.7 | Interrupted user op doesn't consume/corrupt/expose entitlement | Two-phase design; secrets only in witness | M5 |
| R.8 | Mature audited proving libs, no ZK primitives from scratch | RISC Zero guests; Helios/blst reuse per 021:R.6 | all |
| R.9 | Off-chain component outage impact documented + mitigated | All participants permissionless & replaceable; liveness-only | M4/M5 |
| R.10 | E2E round-trip tests vs LEZ sequencer + Ethereum testnet/fork in CI | CI suite | M5 |
| R.11 | Every hard requirement has a test | Requirement->test traceability in CI | all |
| R.12 | Core-module developer docs | docs/consumer-guide | M5 |
| R.13 | CLI/operator docs | docs/operator-guide | M5 |
| R.14 | Deployer journey docs | docs/deployer-guide (registry, fees, authorities, depth) | M5 |

## Performance

| # | Requirement | Mechanism | Delivered |
|---|---|---|---|
| P.1 | Claim verify+mint in one LEZ tx at budget | Private path = hashing + accumulator lookup only; measured M3 | M3 |
| P.2 | Additional LEZ verification cost + amortised per-deposit | Update path amortisation documented | M2/M3 |
| P.3 | Ethereum gas: deposit, release, extra verification | Measured on fork; Groth16 verifier gas reported | M3/M4 |
| P.4 | User-side proving practical; measured min spec | Claim/release guests benchmarked; declared minimum | M4/M5 |
| P.5 | End-to-end latencies broken down | Finality + delay + proving + inclusion each measured | M5 |
| P.6 | Off-chain component resources documented | Relay/updater/prover profiling | M5 |
| P.7 | State growth + 1M/10M projections | Nullifier sets, accumulator, burn tree model | M5 |

## Supportability

| # | Requirement | Mechanism | Delivered |
|---|---|---|---|
| S.1 | Vault + program on public Ethereum testnet and LEZ testnet 0.4 | M5 acceptance deployments | M5 |
| S.2 | Linux + macOS | CI matrix | M5 |
| S.3 | Catalog release via release-action | CI | M5 |
| S.4 | Design decision log current per milestone | docs/DECISIONS.md | all |

## Security

| # | Requirement | Mechanism | Delivered |
|---|---|---|---|
| Sec.1 | Independent third-party audit before mainnet; report published | Audit milestone, Logos-contracted | M6 |
| Sec.2 | Reject invalid proofs: bad public inputs, wrong chain state, tampered headers, replay | Negative suite per category | M3/M4 |
| Sec.3 | Counterparty submission can't redirect/inflate/replay | Secrets bound inside commitments; relayer sees only public inputs; `R_b`/`C_d` binding | M3/M4 |
| Sec.4 | Caps bound per-window exposure; recommended defaults documented | THREAT-MODEL.md caps section with reasoning | M3 |
| Sec.5 | Freeze exercisable independently per half | Separate authorities per deployment side | M3/M4 |
| Sec.6 | Supply soundness: wrapped <= vault always | Mint only on attested deposit; release only on proven burn; nullifiers | M3/M4 |
| Sec.7 | Docs state trustless model + liveness-only roles | User + trust docs | M5 |
| Sec.8 | Verification logic immutable; migration documented | No upgrade path; new-deployment migration honours in-flight positions | M4/M5 |
| Sec.9 | Failsafe for verification-bug scenario under constraints | Freeze + bounded recovery: claimants prove own entitlement via the same proof path against a patched verifier deployment; no admin redirection; scope bounded by caps. If audit finds the constraint set unsatisfiable, documented why + fund treatment — decided at M4 design freeze | M4 |

## Privacy Preservation

| # | Requirement | Mechanism | Delivered |
|---|---|---|---|
| Priv.1 | Inbound unlinkability beyond amount/token/timing | `N_mint = H(s_i | statement_id)` — LEZ-visible value underivable from Ethereum-visible data; anonymity set = same token+denom claims in window | M3/M5 |
| Priv.2 | Outbound unlinkability beyond amount/token/timing | `N_e = H(N_b | r_j)` — Ethereum-visible value underivable from LEZ-visible `N_b` without `r_j`; anonymity set = unreleased burns of token+denom | M4/M5 |
| Priv.3 | No arg/event/state change reveals destinations | Full event+state diff tests both directions | M5 |
| Priv.4 | Linking info never leaves user control; component inventory | Data-flow inventory doc; secrets only in witness | M5 |
| Priv.5 | Failure paths don't reveal which deposit/burn | Uniform errors; nullifiers only on success | M5 |
| Priv.6 | Third-party submitter exposure documented; per-op switching | Relayer learns public inputs only; any relayer replaceable | M4/M5 |
| Priv.7 | Private-by-default; overrides need explicit confirmation | U.5/U.6 defaults | M5 |

## Soft requirements

| # | Mechanism |
|---|---|
| SR.1 Committed amounts | Denominations are the hard-requirement baseline; design leaves room for value-commitment amounts later — migration path documented, not implemented |
| SR.2 Viewing keys | Voluntary user-held disclosure key documented; no protocol capability |
| SR.3 Per-token release delay | Admin-configurable extra window on releases (circuit breaker) — included as config, off by default |
| SR.4 Pluggable proof components | Verifier interfaces (`LEZHeaderVerifier`, prover backend) allow prover swaps via new deployment |
| SR.5 Common-wallet compatibility | Optional web app evaluated; security trade-offs documented; Logos modules remain baseline |

## Out of scope (acknowledged)

No NFT wrapping; no network-level anonymity (IP correlation disclosed as
residual leakage under Priv.6); no protocol compliance mechanisms — though a
deployer MAY screen the public Ethereum depositor in their own vault before
accepting (per spec note), and release-destination screening is documented as
technically possible but unrecoverable-on-refusal; voluntary viewing keys only
(SR.2).
