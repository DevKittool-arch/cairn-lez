# Cairn Privacy Analysis

The hard requirement (RFP-022 Design Rationale): **no signal other than
amount, token, and timing** may let an observer of all public state on both
chains — indefinitely, and including an adversary who deposits and redeems
themselves — link an Ethereum deposit to its LEZ mint, or a LEZ burn to its
Ethereum release.

## 1. What stays public by construction

- Ethereum: `(token, denom, C_d, memo, sender, block)` per deposit;
  `(token, denom, ethDest, N_e, fee, block)` per release.
- LEZ: mint events `(wrapped_token, amount, dest_if_public, N_mint, block)`;
  burn records `(token, denom, N_b, R_b, block)`; attestor updates and
  statements (accumulator roots, nullifiers).

Amounts are fixed denominations, so amount carries ~log2(#denoms) bits, not
the transfer value. Timing is user-controlled delay, not protocol-forced.

## 2. Inbound unlinkability (Priv.1)

The deposit publishes `C_d = H(s_i | lezDestCommit | nonce)`; the claim
publishes `N_mint = H(s_i | statement_id)`.

- `statement_id` is derivable from the deposit log (public on Ethereum).
- `s_i` is never published; it exists only inside the claim proof's witness.
- Therefore `N_mint` is a random oracle output over a secret: an observer who
  sees both chains cannot test candidate deposits against candidate mints —
  each test requires `s_i`, which is information-theoretically absent from
  public state.
- An adversary who makes their own deposits learns only their own `s_i`;
  they cannot test other users' pairings.
- **Residual signals:** token, denomination, and timing. Mitigations: default
  denomination guidance, encouraged claim delay (UI default + indicator),
  anonymity-set growth over the fixed denom grid. Documented, not hidden.
- **Fee payer:** the relayer submits the claim and is paid in wrapped token
  from the mint — the user's LEZ account never pays gas, so no funding-source
  correlation (the "fee payers correlate" trap in Design Rationale).

## 3. Outbound unlinkability (Priv.2)

The burn publishes `{N_b = H(b_i | idx), R_b = H(r_j)}`; the release publishes
`(token, denom, ethDest, N_e = H(N_b | r_j))` on Ethereum.

- `N_b` is public on LEZ; `N_e` is public on Ethereum.
- Computing `N_e` from `N_b` requires `r_j`. `r_j` is committed inside `R_b`
  (also public on LEZ) but `H` is one-way: `R_b` does not reveal `r_j`.
- The release proof shows `H(r_j) = R_b` without revealing `r_j`.
- **Why double-release fails anyway:** for a given burn, `R_b` fixes `r_j`
  (binding), so every valid proof for that burn yields the same `N_e`, which
  the vault's spent-set rejects on second use (Sec.3, Sec.6).
- An observer sees `N_e` values on Ethereum and `N_b`, `R_b` on LEZ; no
  computable function links them without `r_j`.
- **Residual signals:** token, denomination, timing — same treatment as
  inbound (release delay default, burn-tree batching cadence smooths timing).

## 4. Full-diff guarantee (Priv.3, Priv.4)

Tests diff complete event logs and account-state changes across a full
round trip (deposit->claim->burn->release) asserting: no argument, event, log,
or state write on either chain contains the counterparty identifier or any
value from which it is derivable without a seed-held secret. Component
inventory (what handles user data): user device (secrets, witness), relayer
(public inputs only), relay daemon (public chain data), prover (local), RPC
endpoint (requested data only). No component persists user linkage data;
the design has no server-side index at all.

## 5. Failure-path privacy (Priv.5)

Rejected claims, repeat claims, cap rejections, and verification failures
return typed errors that never identify which deposit or burn was involved;
nullifiers are written only on success, so a failed attempt leaves no
public trace distinguishing it.

## 6. Residual leakage disclosure (required by Out of Scope)

- **IP/network-layer correlation** between a user's Ethereum and LEZ
  activity is out of scope as an implementation concern and is disclosed
  here as residual leakage: a network observer could correlate timing of a
  user's Ethereum deposit transaction with their later LEZ claim submission.
  Mitigation available to users: submit through different relayers/networks;
  documented, not guaranteed.
- **Anonymity-set floor:** when few same-denom transfers are in flight, the
  (token, denom, timing) residual approaches 1:1 linkage. The UI surfaces
  the current set size via the leak indicator (U.5) so users can delay into
  a larger set.
- **Deployer screening:** per the spec's note, a deploying entity MAY screen
  the public Ethereum depositor address in its own vault before accepting;
  this is outside the protocol's privacy design and is the deployer's
  choice. Release-destination screening is technically possible but a refused
  release would strand burned funds — documented as not recommended.
