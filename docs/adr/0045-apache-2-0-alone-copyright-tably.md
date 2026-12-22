# ADR 0045: noriba is licensed under Apache-2.0 alone, with Tably Inc. as the copyright holder

**Status:** Accepted
**Date:** 2026-12-18
**Deciders:** Yoichiro
**Consulted:** Claude Code (Issue #362, implementation)
**Supersedes:** the workspace's earlier `license = "MIT OR Apache-2.0"` (never published with a license text)

## Context

noriba is to be published as open source (Issue #361). Until now the workspace declared `license = "MIT OR Apache-2.0"`, the
usual pair for Rust crates, and both READMEs said the same, but the repository held no license text, so GitHub showed no
license and the code was not usable by others in practice. Every commit so far was made by employees of Tably Inc.
(Tably株式会社) as part of their work.

## Decision

- noriba is licensed under **Apache-2.0 alone**. `LICENSE` at the repository root holds the unmodified Apache-2.0 text, and
  `license = "Apache-2.0"` in `[workspace.package]` of the root `Cargo.toml` applies to every crate through
  `license.workspace = true`.
- The copyright holder is the company, **Tably Inc.** `NOTICE` at the root holds `noriba` and `Copyright 2026 Tably Inc.`, which
  section 4(d) of the license carries into modified builds.
- Contributions are accepted under the same license (section 5); both READMEs say so. No CLA or DCO is required for now
  (Issue #361 leaves it out of scope).

## Alternatives considered

- **`MIT OR Apache-2.0` (the Rust dual license).** Rejected: the pair exists so that a crate can be combined into projects
  under either license. noriba is a standalone desktop application, not a library others build on, so that reason does not
  apply, and one license needs one license file (Issue #362, Motivation).
- **GPL-3.0.** Considered and not chosen: it would forbid closed-source modified builds, and noriba allows them to favour
  adoption (Issue #362, Motivation).

## Consequences

- GitHub detects Apache-2.0 from `LICENSE`, and `cargo metadata` reports `Apache-2.0` for every workspace crate.
- Anyone who ships a modified noriba must keep `NOTICE` and the license, and say which files were changed (section 4).
- Third-party licenses of dependencies and bundled assets are a separate matter: the audit and the notices shipped with the
  binaries are Issue #363. `crates/noriba-pty/conpty/LICENSE` and `crates/noriba-gallery/assets/NOTICES.md` stay as they are.
- The name "noriba" is not licensed by Apache-2.0 (section 6); the name check was Issue #365.

## References

- Issue #361 (public release), Issue #362 (this change), Issue #363 (third-party notices)
- Apache License 2.0: <https://www.apache.org/licenses/LICENSE-2.0>
