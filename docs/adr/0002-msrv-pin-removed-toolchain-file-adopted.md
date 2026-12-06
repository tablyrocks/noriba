# ADR 0002: Drop the MSRV declaration and pin the toolchain with `rust-toolchain.toml` instead

**Status:** Accepted (later changes noted below, 2026-12-06)
**Date:** 2026-09-11
**Deciders:** Yoichiro
**Consulted:** Claude Code (technical review + fork agent adversarial verification + baseline measurement)
**Supersedes:** —

## Context

The noriba workspace has pinned the toolchain to 1.80.0 with both `rust-version = "1.80"` (workspace root) and `rust-toolchain.toml` (`channel = "1.80.0"`). That was a sound choice when the project started (around 2024-07), but the following external changes made a review necessary:

1. **The `windows` crate's MSRV went up** — the latest `windows 0.62.2` on crates.io (published 2025-10-06) requires `rust-version = "1.82"`. If we drop noriba's current `windows = "=0.58.0"` pin to update, the Rust 1.80 pin **blocks the build itself**
2. **Edition 2024 arrived** — Rust 1.85.0 (published 2025-02-20) stabilized edition 2024. In particular, making `unsafe_op_in_unsafe_fn` warn by default is **a change with high value in making dangerous boundaries visible** in the noriba codebase, where the huge body of `unsafe extern "system" fn wnd_proc` is mixed with IMM32 calls
3. **The MSRV-aware resolver was stabilized** — Rust 1.84.0 (published 2025-01-09) made the MSRV-aware resolver stable. `edition = "2024"` implies `resolver = "3"`, which turns on `incompatible-rust-version = "fallback"` automatically. **If `rust-version` stays in the workspace after the move to edition 2024, Cargo starts lowering dependency versions automatically to respect the MSRV, a "silent freeze"**
4. **A manual dep pin cascade has already happened** — workspace `Cargo.toml:24-27` has a `toml = "0.7"` pin + the literal comment "toml 0.8+ pulls hashbrown 0.17 which requires edition2024; stay on 0.7 until the workspace bumps rust-toolchain past 1.80". This is in-source evidence caused by the MSRV

In addition, `rust-version` (MSRV) is by nature **a compatibility contract that a library published on crates.io makes with its downstream users**. noriba is an application distributed as a Windows binary and has no downstream users, so nobody benefits from an MSRV declaration. `rust-toolchain.toml` achieves build reproducibility far more strictly and strongly (rustup switches automatically vs. `rust-version` has no real enforcement).

## Decision

**Drop the MSRV declaration (`rust-version`) and make toolchain pinning by `rust-toolchain.toml` (channel = 1.98.1) the authority. Together with this, do the move to edition 2024 + updating the `windows` crate (0.58.0 -> 0.62.2) first, as Phase 0.**

This work is **Phase 0: groundwork**, done before starting the UI implementation (the implementation of "single D2D + our own widget layer" adopted in [ADR 0001](0001-ui-framework-not-adopted.md), UI spec v2 §5), and it is finished before the UI code grows.

For the detailed architecture and order of work, see spec v2:
- [`../superpowers/specs/2026-09-11-noriba-msrv-migration-decision.md`](../superpowers/specs/2026-09-11-noriba-msrv-migration-decision.md)

### Concrete changes

- `Cargo.toml` (workspace root):
  - **remove** `rust-version = "1.80"`
  - change `resolver = "2"` -> `"3"`
  - change `edition = "2021"` -> `"2024"` (`[workspace.package]`)
  - change `windows = "=0.58.0"` -> `"0.62"` (or `"=0.62.2"`)
  - change `toml = "0.7"` -> `"0.8"`, remove the cascade comment
  - review the `unicode-segmentation = "=1.11.0"` pin (it may become unnecessary after the move to edition 2024)
- All 6 member crates: remove `rust-version.workspace = true` (cleanup)
- `rust-toolchain.toml` (update the existing file):
  - `channel = "1.80.0"` -> `"1.98.1"`
  - add `"rust-src"` to `components`
  - add `profile = "minimal"`
  - keep `targets` as is (`["x86_64-pc-windows-msvc"]`, ARM64 not included)
- CI: two jobs, a pinned job (blocking) + a stable job (continue-on-error + alert notification)
- Source code: fix the 72 `unsafe_op_in_unsafe_fn` warnings (measured: window.rs 55 / clipboard.rs 16 / renderer.rs 7 / swapchain.rs 4)

## Consequences

### Positive consequences

- **The `windows` crate can be updated continuously** — 0.58 -> 0.62 (benefits such as the split of `Result` / `HSTRING` / `PCWSTR`, ARM64EC support, better IMM32 types)
- **Edition 2024 language features become available** — `unsafe_op_in_unsafe_fn` (the biggest value), `&raw const` / `&raw mut`, let chains, trait upcasting, `#[expect(...)]`, `std::io::pipe`
- **`unsafe` boundaries become visible** — fixing the 72 warnings makes the dangerous boundaries in `wnd_proc` and the IMM32 calls, where safe / unsafe logic is mixed, explicit in the code
- **The manual dep pin cascade caused by the MSRV goes away** — pins caused by MSRV constraints such as `toml = "0.7"` / `unicode-segmentation = "=1.11.0"` are no longer needed
- **The future "silent freeze" risk is prevented** — the risk that, with `rust-version` left after the move to edition 2024, `resolver = "3"` starts lowering dependency versions to respect the MSRV is avoided by removing `rust-version`
- **Build reproducibility gets stronger** — with the exact version pin in `rust-toolchain.toml` (`1.98.1`), developers / CI / agents run the same toolchain
- **Better development tools** — adding the `rust-src` component makes rust-analyzer / IDE std source lookup complete

### Negative consequences (accepted)

- **The work of fixing the 72 `unsafe_op_in_unsafe_fn` warnings** — 76% are in window.rs, so it is really a few hours of work, managed with the same gradual migration pattern as other projects (rust-bindgen, winit, tokio)
- **Handling the breaking changes of `windows` 0.58 -> 0.62** — the split of `Result` / `HSTRING` / `PCWSTR`, the type change of `IME_COMPOSITION_STRING` and so on. **For the IMM32 implementation, real-device checks with ATOK / Microsoft IME / Google Japanese Input are part of the completion criteria**
- **Overhead of running toolchain updates** — every 6 weeks a light task of channel bump + `cargo clippy` + `cargo test` (frozen for the 2 weeks before a product release)
- **Setup cost for alert notification of the CI stable job** — a notification channel such as Slack / GitHub Issue / email is needed (to prevent neglect)

### Neutral effects

- **`Cargo.lock`** is already committed -> no extra work
- **`taffy`** (adopted in the UI decision spec v2): `rust-version = "1.71"` / `edition = "2021"`, no constraint
- **`portable-pty`** (transitive dep of noriba-pty): depends on `windows-sys` 0.5x, but that is a separate crate from the `windows` crate itself, so both can coexist
- **There is no crate planned for publishing** -> the crates.io contract role of `rust-version` is not needed for now

## Alternatives considered

### Alternative 1: Keep the status quo (keep rust-version = "1.80")

- **Verdict:** Rejected
- **Reason:** cannot reach the MSRV 1.82 of `windows` crate 0.62.x -> the base dependency stays frozen. The `toml = "0.7"` cascade continues. The value of edition 2024's `unsafe_op_in_unsafe_fn` is given up. Implementing the UI architecture adopted in [ADR 0001](0001-ui-framework-not-adopted.md) (single D2D + our own widget layer) would grow the unsafe boundaries without making them visible

### Alternative 2: Bump the MSRV to 1.82 (the minimum for windows 0.62.2)

- **Verdict:** Rejected
- **Reason:** updating the windows crate would be achieved, but:
  - we do not get the benefits of edition 2024 (Rust 1.85+)
  - we cannot use the warn-by-default `unsafe_op_in_unsafe_fn`
  - the "silent freeze" risk of the MSRV-aware resolver + `resolver = "3"` remains as long as an MSRV is declared
  - when the windows MSRV goes up again in a few months, we would repeat the same discussion
- **The real problem is "the MSRV declaration itself"** (the "no beneficiary" argument of §1-3), and a bump does not solve it

### Alternative 3: Keep the MSRV as a "soft target" (with cargo-msrv verification)

- **Verdict:** Rejected
- **Reason:** adding CI verification with cargo-msrv would solve the "unverified MSRV declaration" problem, but:
  - noriba has **no beneficiary** of an MSRV declaration (§1-3, no crate planned for publishing)
  - there is a CI verification cost (an extra job + run time), but the contract it protects has no counterparty
  - it becomes **verification for the sake of verification**, and the cargo-msrv setup cost itself is a risk

### Alternative 4: Move to the nightly channel

- **Verdict:** Rejected
- **Reason:**
  - nightly is unsuitable if we want build reproducibility (it changes every day)
  - there is no plan to use unstable features for now
  - the mainstream of the Rust ecosystem (windows crate, taffy, tokio and so on) assumes stable
  - following stable on the 6-week cycle of §3-7 is enough

### Alternative 5: Add `rust-toolchain.toml` only, and keep `rust-version` too

- **Verdict:** Rejected (a partial solution)
- **Reason:**
  - `rust-toolchain.toml` achieves build reproducibility, but keeping `rust-version` leaves 2 problems:
    1. **The manual cascade continues** — developers avoid new dependencies to respect the MSRV (the current `toml = "0.7"` state)
    2. **A future automatic cascade** — on the move to edition 2024, `resolver = "3"` is turned on automatically and dependency versions drop automatically based on `rust-version` (silent freeze)
  - The "MSRV has no beneficiary" argument of §1-3 applies as is

### Alternative 6: Remove the workspace `rust-version`, keep it per crate

- **Verdict:** Rejected for now (may be adopted in the future)
- **Reason:**
  - there is no crate planned for publishing now, so a per-crate `rust-version` has no beneficiary either
  - pure Rust crates such as `noriba-terminal` / `noriba-input` / `noriba-config` may be published on crates.io in the future, but for now they work only as internal modules of the noriba binary
- **Exception rule:** if a decision is made in the future to split a crate out of the workspace for publishing on crates.io, `rust-version` is restored for that crate only (see spec v2 §3-2)

### Alternative 7: Drop the MSRV + make `rust-toolchain.toml` the authority + edition 2024 + update windows (adopted)

- **Verdict:** Adopted
- **Reason:** it solves all the weaknesses of Alternatives 1-6 above and achieves:
  - a path for continuous updates of the windows crate (§1-1)
  - use of edition 2024 language features (especially `unsafe_op_in_unsafe_fn`) (§1-4)
  - removal of the manual cascade + prevention of a future automatic cascade (§1-2)
  - stronger build reproducibility (§2)
  - a root fix for the MSRV-has-no-beneficiary problem (§1-3)
- **Implementation cost:** fixing 72 unsafe warnings (a few hours, 76% in window.rs) + handling the windows breaking changes (real-device IME checks required) + splitting CI into two jobs

## Corrections applied to draft v1

To Yoichiro's first draft (2026-09-11), the technical review by Claude Code applied the following 6 corrections. The corrections are backed by an adversarial cross-check from an independent fork agent + an advance measurement of the `unsafe_op_in_unsafe_fn` warnings with `cargo clippy` (72 warnings measured) + a baseline survey (rustc/cargo versions, Cargo.toml contents, cargo tree, git ls-files and so on).

### 1. §1-1 windows crate MSRV: 1.95 -> 1.82

- **Draft wording:** quoted `rust-version = "1.95"` / `edition = "2024"` as the values of windows-rs master, and claimed "it has overtaken MSRV 1.95"
- **Fact (fork verify):** the actual Cargo.toml of the latest `windows 0.62.2` on crates.io (published 2025-10-06) is `rust-version = "1.82"` / `edition = "2021"`. The draft's 1.95 is the value of **the unreleased 0.100.0 dev on the master branch**
- **Correction:** corrected to 1.82, quote block replaced
- **Effect:** the "urgency of the groundwork" is weaker than the draft's wording, but **0.62.x still cannot be built with the 1.80 pin** — the direction of the conclusion does not change
- **Basis:** [docs.rs windows 0.62.2 Cargo.toml.orig](https://docs.rs/crate/windows/0.62.2/source/Cargo.toml.orig), [crates.io windows](https://crates.io/crates/windows)

### 2. §1-2 "quiet freeze" argument rewritten: a two-stage structure of manual cascade + automatic cascade

- **Draft wording:** "if we stay on MSRV 1.80.0, even running `cargo update` keeps windows on an old version that supports 1.80"
- **Fact (fork verify):** the MSRV-aware resolver is stable from Rust 1.84+, and needs a `resolver.incompatible-rust-version = "fallback"` opt-in in `.cargo/config.toml`. Writing `edition = "2024"` implies `resolver = "3"`, and `incompatible-rust-version = "fallback"` is turned on automatically. **In noriba's current state (edition 2021 + `resolver = "2"` + exact pin `=0.58.0`), the MSRV-aware resolver is not active**
- **noriba's actual state (baseline verify):** `Cargo.toml:24-27` has the literal in-source comment "toml 0.8+ pulls hashbrown 0.17 which requires edition2024; stay on 0.7 until the workspace bumps rust-toolchain past 1.80" + a `toml = "0.7"` pin -> **evidence that a dep pin cascade caused by the MSRV has already happened**
- **Correction:** rewrite §1-2 as a two-stage structure: "manual cascade (now; the `toml = "0.7"` comment is the literal evidence) + automatic cascade (resolver v3 turned on automatically after the move to edition 2024)"
- **Basis:** [Rust Edition Guide — Cargo Resolver](https://doc.rust-lang.org/edition-guide/rust-2024/cargo-resolver.html), [RFC 3537 MSRV Resolver](https://rust-lang.github.io/rfcs/3537-msrv-resolver.html)

### 3. §1-4 table: required windows version 1.95 -> 1.82

- **Draft wording:** "latest windows crate -> 1.95"
- **Correction:** corrected to 1.82 (same basis as Correction #1)

### 4. §3-1 rust-toolchain.toml: "add" -> "update" + ARM64 target left out at first

- **Draft wording:** "add rust-toolchain.toml at the workspace root" + `targets = ["x86_64-pc-windows-msvc", "aarch64-pc-windows-msvc"]`
- **Fact (baseline verify):** `rust-toolchain.toml` **already exists** (channel = "1.80.0", 2 components, x86_64 only)
- **Fact (fork verify):** for the ARM64 Windows target, `rustup only downloads std`; an actual binary build needs the MSVC ARM64 toolset (installed via VS Installer) + the ARM64 `link.exe` on PATH. The GitHub Actions `windows-latest` runner does not have it by default -> a setup action ([`ilammy/msvc-dev-cmd@v1`](https://github.com/ilammy/msvc-dev-cmd)) is needed. Running tests needs the `windows-11-arm` runner (2024 preview) or QEMU
- **Correction:** "add" -> "update" (bump the channel of the existing file + add `rust-src` to components + add `profile = "minimal"`). The ARM64 target is **not included at first** (add it when there is real demand, deciding with the CI setup + runner cost in mind)

### 5. §3-6 CI: add an alert notification requirement to the stable job

- **Draft wording:** the stable job builds with the latest stable with `continue-on-error: true`; failures are non-blocking
- **Fork's point:** even if a `continue-on-error: true` job fails, the PR status check is green -> **a separate alert notification is needed to prevent neglect**. If neglected, there is a risk that the stable job is always red and nobody cares
- **Correction:** add to §3-6 as an extra requirement: "set up an alert notification such as Slack / GitHub Issue auto-create / email when the stable job fails. If there is no way to alert, it is safer not to have a stable job"

### 6. §4 order of work: steps made explicit (5 items added)

Draft §4 has 8 steps, but the following 5 items were implicit or missing:

1. **Change `resolver = "2"` -> `"3"`** — implied automatically on the move to edition 2024, but made an explicit step (the intent is clear in a Cargo 1.84+ environment)
2. **Update the existing `rust-toolchain.toml`** — not a new addition (baseline fact)
3. **Handle the `toml = "0.7"` comment in `Cargo.toml:24-27`** — it becomes misleading once the MSRV constraint is gone -> remove it + update to `toml = "0.8+"`
4. **`cargo info` does not exist in Cargo 1.80** — the baseline measurement confirmed `error: no such command: info`. State the crates.io Web UI or WebFetch as alternatives
5. **Review the pin of the unicode-segmentation dependency** — it was pinned to `="1.11.0"` in the past because of a framework transitive dependency (commit `59d0dc4`). After the MSRV constraint is lifted, the pin may become unnecessary

**The corrected §4 has 10 steps** — see spec v2 §4

### Additional minor points (reflected in spec v2)

- **§3-3 measured data added:** 72 warnings measured with `cargo clippy -- -W unsafe_op_in_unsafe_fn`. Breakdown: window.rs 55 (76%) / clipboard.rs 16 (22%) / renderer.rs 7 / swapchain.rs 4
- **§3-5 stated that no extra work is needed:** Cargo.lock is already git tracked and matches nothing in .gitignore -> §3-5 is satisfied
- **§3-2 exception rule not needed:** no Cargo.toml has `publish = false`, and no crate is planned for publishing -> the crates.io exception rule of §3-2 is not needed now
- **§5 risk added:** the risk that changing `resolver = "2"` -> `"3"` changes dep resolution and breaks the build; a check procedure right after step 3 is stated
- **§6 reconsideration condition added:** what to do if the windows crate MSRV overtakes 1.98.1 (bump the channel following the 6-week update policy of §3-7)

## Later changes (added 2026-12-06, Issue #349)

The core of the decision (no `rust-version`, pinned to 1.98.1 with `rust-toolchain.toml`, edition 2024 / resolver 3, `windows = "=0.62.2"`) still holds. The following 4 points differ from what was assumed at the time of writing, and none of them reverses the decision.

- **Targets**: it was supposed to be `x86_64-pc-windows-msvc` only, but macOS support (mac.1a, 69954b04, 2026-09-26) added `aarch64-apple-darwin`. Type-checking both OSes with clippy from either host (`cargo check-win` / `cargo check-mac`) became a required gate ([mac.1a design spec](../superpowers/specs/2026-09-26-noriba-v0.5.0-mac.1a-foundation-design.md) D2 / D3, [mac.3 design spec](../superpowers/specs/2026-09-28-noriba-v0.5.0-mac.3-gui-core-design.md) D18, `.agents/rules/cross-platform.md`). `cfg` is split per module, not per crate, so that the macOS code is also compiled on Windows.
- **CI**: the "pinned job (blocking) + stable job (notifying)" of §3-6 was not built (there is no `.github/`). Verification is done with `cargo xtask qa`, run locally on both OSes, and the Dual-Gate release ([ADR 0030](0030-manifest-driven-local-qa-dual-gate.md)).
- **Updates every 6 weeks**: against the policy of §3-7, the toolchain has not been raised even once since 1.98.1 on 2026-09-11. When it is raised, we will decide at that time whether to follow this policy or change the policy itself.
- **`unicode-segmentation = "=1.11.0"`**: the pin that was supposed to be reviewed is still in `Cargo.toml`.

## References

- **Spec covered by this ADR:** [`../superpowers/specs/2026-09-11-noriba-msrv-migration-decision.md`](../superpowers/specs/2026-09-11-noriba-msrv-migration-decision.md)
- **Prerequisite UI architecture ADR:** [`0001-ui-framework-not-adopted.md`](0001-ui-framework-not-adopted.md) (the UI implementation starts after this Phase 0 is done)
- **Parent design doc:** [`../superpowers/specs/2026-09-05-noriba-design.md`](../superpowers/specs/2026-09-05-noriba-design.md)
- **Current workspace Cargo.toml:** `Cargo.toml` (contains `rust-version = "1.80"`, the `toml = "0.7"` cascade comment and the `unicode-segmentation` pin, which are to be removed)
- **Current rust-toolchain.toml:** `rust-toolchain.toml` (to be updated)
- **CLAUDE.md:** `CLAUDE.md` (the statements "Rust toolchain is pinned to 1.80.0 via rust-toolchain.toml" and "windows crate is pinned to `=0.58.0`" need updating after this ADR is done)

### External references

- **windows crate:** [crates.io windows](https://crates.io/crates/windows), [microsoft/windows-rs Releases](https://github.com/microsoft/windows-rs/releases), [docs.rs windows 0.62.2 Cargo.toml.orig](https://docs.rs/crate/windows/0.62.2/source/Cargo.toml.orig), [microsoft/windows-rs #3334 (CHANGELOG request)](https://github.com/microsoft/windows-rs/issues/3334)
- **Rust editions & resolver:** [Rust Edition Guide — Cargo Resolver](https://doc.rust-lang.org/edition-guide/rust-2024/cargo-resolver.html), [Rust Edition Guide — unsafe-op-in-unsafe-fn](https://doc.rust-lang.org/edition-guide/rust-2024/unsafe-op-in-unsafe-fn.html), [RFC 3537 MSRV Resolver](https://rust-lang.github.io/rfcs/3537-msrv-resolver.html), [RFC 2585 unsafe-block-in-unsafe-fn](https://rust-lang.github.io/rfcs/2585-unsafe-block-in-unsafe-fn.html)
- **Rust release notes:** [Rust 1.84.0 blog (MSRV-aware resolver stable)](https://blog.rust-lang.org/2025/01/09/Rust-1.84.0/), [Rust 1.85.0 blog (edition 2024 stable)](https://blog.rust-lang.org/2025/02/20/Rust-1.85.0/)
- **rustup / toolchain files:** [rustup — The toolchain file](https://rust-lang.github.io/rustup/overrides.html#the-toolchain-file)
- **CI setup for ARM64:** [ilammy/msvc-dev-cmd](https://github.com/ilammy/msvc-dev-cmd) (MSVC ARM64 toolset setup action)
- **Examples from other projects:** [rust-bindgen #3147](https://github.com/rust-lang/rust-bindgen/issues/3147) (gradual migration to unsafe_op_in_unsafe_fn), [Zed](https://github.com/zed-industries/zed), [Bevy](https://github.com/bevyengine/bevy) (other projects with no MSRV pin that follow stable)
