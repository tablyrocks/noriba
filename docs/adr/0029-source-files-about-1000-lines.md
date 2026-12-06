# ADR 0029: Keep source files to about 1,000 lines (the v0.4.5 hard limit was relaxed into a guideline tracked in #77)

**Status:** Accepted (the v0.4.5 rule "under 1,000 lines without exception" has been run as a guideline since 2026-09-30)
**Date:** 2026-09-21
**Recorded:** 2026-12-06 (recorded after the fact in Issue #349)
**Deciders:** Yoichiro
**Consulted:** Claude Code (the v0.4.5 design spec, the roadmap migration), Antigravity (the 2026-10-26 contributor / agent workflow design spec)
**Supersedes:** —

## Context

From v0.3.0 to v0.4.4, features were packed in, and the main modules grew to 1,000-4,000 lines. VT parsing, Win32 messages, state sync, UI drawing and inline tests were mixed in one file. The next releases, v0.4.6 (OSC 133) and v0.4.7 (power saving), were going to touch those files, and macOS support was coming after that (design spec [`2026-09-21-noriba-v0.4.5-refactoring-design.md`](../superpowers/specs/2026-09-21-noriba-v0.4.5-refactoring-design.md) §1).

v0.4.5 was a refactor that did not change behavior. It split 6 long files (`terminal.rs` at 4,377 lines, `app.rs` at 3,678 lines, and others; the numbers come from v0.4.5 in `docs/history.md`). When it was done, no file was over 1,000 lines.

## Decision

**Keep source files to about 1,000 lines. When a file goes over, split it into child modules without changing behavior, keeping the public paths and imports.**

- **The v0.4.5 form (§2 principle 3)**: "every file under 1,000 lines, without exception" was the hard limit, and 200-500 lines was the soft target. Tests are also split by topic instead of kept in one file.
- **Relaxed into a guideline (2026-09-30)**: after the macOS phases, "zero files over" could no longer be kept (when mac.5a was done, `app/lifecycle.rs` was 1,093 lines, `state/shell_choice.rs` was 1,446 lines, and so on). Those two were split at the start of mac.5b, but the other oversized files were recorded in roadmap §5.3, and the practice became "split it the next time you touch that file" (roadmap v2 §5.3, the `CLAUDE.md` text of that time). The reason for changing it from a limit that stops work into a guideline to track was not recorded.
- **Where it is tracked (2026-10-18, #77)**: when the roadmap was frozen, tracking of oversized files moved to the checklist of one Issue of Type `Task` (#77 "Split source files over the 1,000-line guideline"). A file is added when it goes over and checked off when it is split ([`2026-10-18-noriba-roadmap-to-github-issues-design.md`](../superpowers/specs/2026-10-18-noriba-roadmap-to-github-issues-design.md) §2.8, [ADR 0031](0031-github-issues-tracking-roadmap-frozen.md)).
- The current rule is in `CLAUDE.md` Directive 4, the Source File Size Guideline in `.agents/rules/architecture.md`, the Source File Size Guideline in `.agents/rules/process.md`, `AGENTS.md`, and `CONTRIBUTING.md` (the PR checklist).

## Alternatives considered

- **Let the huge files keep growing**: v0.4.6 / v0.4.7 / macOS support would all touch the same files, and OS-specific code could not be separated from OS-neutral code (v0.4.5 §1).
- **Enforce it mechanically with a hook / CI**: the 2026-10-26 contributor / agent workflow design spec said that mechanical checks such as a 1,000-line git hook are "not added at this stage, a future improvement" ([`2026-10-26-noriba-contributor-and-agent-workflow-design.md`](../superpowers/specs/2026-10-26-noriba-contributor-and-agent-workflow-design.md) Non-Goals). The reason for deferring it is not written. That there is no CI at all is covered in [ADR 0030](0030-manifest-driven-local-qa-dual-gate.md).

## Consequences

- **Good**: the `platform/` layer created in v0.4.5 became the base for macOS support ([ADR 0010](0010-shared-os-neutral-core-thin-platform-layer.md)). A split never changes behavior and keeps the public paths, so callers are not affected.
- **Since it is a guideline, oversized files remain**: as of 2026-12-06, 13 files under `crates/**/*.rs` are over 1,000 lines (test files included). #77 is still Open.
- **The only safeguard is the attention of people and agents**: there is no mechanical check; reviews and plans (Plan) catch it. Oversized files are split "the next time they are touched", so as a rule no branch is made just for splitting.

## References

- Design spec [`2026-09-21-noriba-v0.4.5-refactoring-design.md`](../superpowers/specs/2026-09-21-noriba-v0.4.5-refactoring-design.md) (§1, §2)
- Design spec [`2026-10-18-noriba-roadmap-to-github-issues-design.md`](../superpowers/specs/2026-10-18-noriba-roadmap-to-github-issues-design.md) (§2.7, §2.8, T01 in appendix A.4)
- Design spec [`2026-10-26-noriba-contributor-and-agent-workflow-design.md`](../superpowers/specs/2026-10-26-noriba-contributor-and-agent-workflow-design.md) (Non-Goals)
- Roadmap [`2026-09-16-noriba-roadmap-v2.md`](../superpowers/specs/2026-09-16-noriba-roadmap-v2.md) §5.3 (the oversized-file rows, → #77)
- v0.5.0-mac.5a / mac.5b in `docs/history.md`
