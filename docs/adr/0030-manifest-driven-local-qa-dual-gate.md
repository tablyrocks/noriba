# ADR 0030: QA is driven by manifests, and `cargo xtask qa` runs locally on both OSes (the OS layer is tested in-process by sending synthetic events to the real OS, and releases pass the Dual-Gate)

**Status:** Accepted (manual QA was removed from the gates on 2026-10-05)
**Date:** 2026-09-30
**Recorded:** 2026-12-06 (recorded after the fact in Issue #349)
**Deciders:** Yoichiro
**Consulted:** Claude Code
**Supersedes:** The practice of using hand-written manual QA documents (`docs/manual-qa-*.md`) as the evidence for each release

## Context

Up to v0.4.15, a manual QA document was written for each release and checked on two machines, a Mac and a Windows PC. The items grew to 35 in v0.4.15, over 50 in mac.4, and 47 + 17 in mac.5a. Going back and forth between the two machines was painful, and the volume caused more misses (background in §1 of design spec [`2026-09-30-noriba-v0.4.16-qa-automation-design.md`](../superpowers/specs/2026-09-30-noriba-v0.4.16-qa-automation-design.md)). There was no CI, and every gate was run by hand (§2).

Before that, in mac.1b (2026-09-26), the large replacement that moved drawing behind the `Canvas` trait was protected by pixel snapshot comparison with zero tolerance (design spec [`2026-09-26-noriba-v0.5.0-mac.1b-render-abstraction-design.md`](../superpowers/specs/2026-09-26-noriba-v0.5.0-mac.1b-render-abstraction-design.md) D2). The reason is that the eye misses a 1px shift or a small color difference.

## Decision

**QA items are written in per-feature-area manifests (`docs/qa/<area>.toml`), and `cargo xtask qa` runs locally on both OSes (v0.4.16 §1.1 Q2 / Q4-Q6). Releases pass Gate 1 and Gate 2 (the 2026-10-05 decision).**

- **Manifests**: each row is tied to the name of an automated test. The runner checks that the test name exists and passed, and mechanically finds "a row with no test / a failed test / a vanished name". Manual regression is limited to `when-touched` and to `always` with at most 5 items per OS (Q9).
- **Runner**: one Rust `cargo xtask qa` runs both OSes (option A). It runs the test executables one by one and tells timeouts apart from crashes (§1.3). Each OS's `results.json` is committed to `docs/qa/results/`, and git brings the two machines' results together (`qa merge`).
- **pixel**: the zero-tolerance comparison (mac.1b D2) is a gate of the runner. Baselines live outside the repo (`<data_local_dir>/noriba-qa/baselines/`) and are updated with `qa bless` (Q7, §3.5).
- **The OS layer is tested in-process against the real OS** (Lv2.5, Q3): on Windows, `SendMessageW` is sent from the same thread to a hidden window that has the real `wnd_proc` ([v0.4.17](../superpowers/specs/2026-10-01-noriba-v0.4.17-windows-event-synthesis-design.md) Q3). On macOS, a main-thread-only binary with `harness = false` creates a real `NSApplication` / `NSWindow` / `TerminalView` and passes synthetic `NSEvent`s to the selectors ([v0.4.18](../superpowers/specs/2026-10-01-noriba-v0.4.18-macos-event-synthesis-design.md) Q2). Only live OS state and real on-screen UI (MessageBox, alerts, Explorer, and so on) are replaced, and the real on-screen UI is split into small `manual` rows (v0.4.17 Q2, v0.4.18 Q3).
- **Dual-Gate (the 2026-10-05 decision)**: Gate 1 = `qa run --record <ver>` exits 0 on both OSes, and `qa merge <ver>` / `qa status <ver>` also exit 0 (records of the same code exist for both, and every gate passes). Gate 2 = a review of the whole branch ("Release gates" in `docs/history.md`, the Dual-Gate Release Process in `.agents/rules/process.md`).

## Alternatives considered

- **System-wide `SendInput` / `CGEventPost` + screen-capture E2E (Lv3)**: it would cut only about 5-10 more points, yet it is unstable: TCC permissions can be lost when the ad-hoc signature is rebuilt, it takes over the real mouse and keyboard, the IME eats input, screenshots shift by 1px, and the clipboard is shared with the user (v0.4.16 §1.2, §5). In v0.4.17 / v0.4.18 too, it stole focus and was not adopted as flaky.
- **PowerShell + zsh scripts** (option B): the same logic would be written twice, and parsing TOML is painful (v0.4.16 §1.2).
- **cargo-nextest + JUnit** (option C): it needs an external tool, and the `harness = false` binaries would have to follow the nextest protocol (v0.4.16 §1.2).
- **CI (GitHub Actions)**: Yoichiro's decision was "script it on the two local machines" (Q2). The reason for not adding CI was not recorded. So that it can be added later, `qa run` finishes without interactive input (§5).
- **Keep the pixel baselines in the repo**: font fallback and GPU anti-aliasing differ per machine (v0.4.16 §5).
- **A pure function `translate()` against a fake OS**: neither Windows' `translate(msg, wp, lp, &mut dyn Win32Ops)` (v0.4.17 §1.2 (2)) nor the pure-function-centered macOS plan (the original plan in v0.4.16 §4.2, v0.4.18 §1.2 (2)) can catch wiring mistakes, because a fake decides the OS behavior. On Windows it would also be a large refactor of `wnd_proc`.
- **`libtest-mimic`**: it would need checks that it really runs on the main thread with one thread, and that its `--logfile` format matches the xtask parser, and it adds transitive dependencies. A custom runner of 150-200 lines was written instead (v0.4.18 Q6, §1.2).
- **Make manual QA a gate**: in v0.4.16, `qa status` required every manual check to be OK as Gate 3. It was removed on 2026-10-05. With one user, daily dogfooding finds most problems (the Esc / Alt regression of v0.4.22 was found that way), and the v0.4.10 manual QA had recorded a broken Alt key as PASS ("Release gates" in `docs/history.md`).

## Consequences

- **Good**: one command runs regression on both OSes, and regressions of past features are checked automatically every time. The v0.13.0 Gate 1 ran 5,049 tests on Windows and 4,921 on macOS (`.agents/rules/process.md`). There are 29 manifests (`docs/qa/*.toml`).
- **Manual rows remain**: `manual` rows stay as "the list of what automation does not cover", and are looked at with `--with-manual` only when wanted. Manual checklists are not written by default. Paths not taken in normal use (the crash dialog, minimizing, another monitor, another IME) get automated tests instead of manual checks. This is to be reviewed when other users appear ("Release gates" in `docs/history.md`).
- **No release without both machines**: Gate 1 needs records from both OSes for the same code. With no CI, it must be run on both local machines (there is still no `.github/`).
- **pixel stays at zero tolerance**: the current `pixel_snapshots.rs` also fails if even one pixel differs. After an intended visual change, check it by eye and run `qa bless` on each machine. Since baselines are outside the repo, a bless from a feature PR may carry over into the release.
- **Rules**: Manifest-Driven QA and the Dual-Gate Release Process in `.agents/rules/process.md`. The procedures are in the skills `noriba-qa-manifest` / `noriba-release-gate`.

## References

- Design spec [`2026-09-30-noriba-v0.4.16-qa-automation-design.md`](../superpowers/specs/2026-09-30-noriba-v0.4.16-qa-automation-design.md) (§1.1-§1.4, §2, §3.5, §4, §5)
- Design spec [`2026-10-01-noriba-v0.4.17-windows-event-synthesis-design.md`](../superpowers/specs/2026-10-01-noriba-v0.4.17-windows-event-synthesis-design.md) (§1.1, §1.2)
- Design spec [`2026-10-01-noriba-v0.4.18-macos-event-synthesis-design.md`](../superpowers/specs/2026-10-01-noriba-v0.4.18-macos-event-synthesis-design.md) (§1.1, §1.2, §5)
- Design spec [`2026-09-26-noriba-v0.5.0-mac.1b-render-abstraction-design.md`](../superpowers/specs/2026-09-26-noriba-v0.5.0-mac.1b-render-abstraction-design.md) (D2)
- v0.4.16 and "Release gates (2026-10-05 decision, moved here from CLAUDE.md on 2026-10-13)" in `docs/history.md`
