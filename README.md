# Cairn

Trustless, privacy-preserving lock-and-mint bridge between Ethereum and the
Logos Execution Zone (LEZ), plus the trustless Ethereum state attestation
primitive it consumes.

**Status: design-stage proposal** for Logos RFP-022 (Privacy-Preserving Wrapped
ERC-20 and Ether Bridge for LEZ) and RFP-021 (Trustless Ethereum State
Attestation for LEZ). Submitted as a combined proposal. No production code is
claimed in this repository yet; the documents here are the design the proposal
commits to building, with every hard requirement of both RFPs mapped to a
concrete mechanism and a milestone.

- [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md) — system design for both RFPs
- [docs/REQUIREMENTS-021.md](docs/REQUIREMENTS-021.md) — RFP-021 hard/soft
  requirement matrix
- [docs/REQUIREMENTS-022.md](docs/REQUIREMENTS-022.md) — RFP-022 hard/soft
  requirement matrix
- [docs/PRIVACY.md](docs/PRIVACY.md) — correlation and unlinkability analysis
- [docs/THREAT-MODEL.md](docs/THREAT-MODEL.md) — adversaries, trust assumptions,
  failsafe
- [docs/DECISIONS.md](docs/DECISIONS.md) — design decision log

All code produced under the program will be released under the MIT+Apache2.0
dual license.
