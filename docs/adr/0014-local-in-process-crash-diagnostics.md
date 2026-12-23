# ADR 0014: Crash diagnostics are local and in-process (JSON report + OS standard dump, opt-in snapshots, nothing sent)

**Status:** Accepted (narrowed by [ADR 0050](0050-panic-hook-records-only-static-messages.md); see "Later changes" below)
**Date:** 2026-09-24
**Recorded:** 2026-12-06 (recorded after the fact in Issue #349)
**Deciders:** Yoichiro
**Consulted:** Claude Code
**Supersedes:** —

## Context

The v0.3.3 panic hook did only three things: a `tracing` log, `MessageBoxW` and `process::exit(1)`. Once the dialog was closed, no backtrace, environment or recent state remained. Worse, on Windows SEH exceptions that a Rust panic cannot catch (access violation, stack overflow), the process ended silently without even a dialog (design spec [`2026-09-24-noriba-v0.4.8-crash-diagnostics-design.md`](../superpowers/specs/2026-09-24-noriba-v0.4.8-crash-diagnostics-design.md)).

noriba is going to be published as OSS, and users are expected to attach crash reports to GitHub Issues. PTY output and key input history have a high risk of accidentally containing passwords or API tokens (§1.3).

## Decision

**Crash diagnostics run inside the crashing process and only write local files** (design spec §1.2, §1.3, §11).

- **Report**: the panic hook and the SEH filter (Windows) write `crash-{ISO8601}.json` through a shared writer. It holds the trigger, the system environment and optional snapshots. Files are rotated by count (default 20).
- **Dump in-process, best effort (§1.2 option A)**: on Windows the process calls `MiniDumpWriteDump` on itself and puts a `.dmp` with the same name next to the JSON. If that fails, the JSON is still written.
- **macOS (mac.5a §3, Q2)**: an async-signal-safe signal handler was added, which writes a report of the same shape from JSON fragments built in advance. No minidump equivalent is made; that is left to the OS ReportCrash (`.ips`).
- **Snapshots are opt-in (§1.3)**: `[crash_diagnostics] include_pty_output` / `include_action_history` default to false. When disabled, the related memory is not even allocated.
- **Nothing is sent (§11)**: nothing goes to external services such as Sentry. No network I/O happens during crash handling either.
- **Previous crash**: the launch time is written to `last_launch.txt`, and the next launch looks for reports newer than that and notifies the user (§1.2).
- If anything fails during diagnostics, noriba keeps the same ending as v0.3.3, logs only a warning and continues. Failing to write is allowed; hanging while trying to write is not (§1.1 item 10).

## Alternatives considered

- **Write the dump from an out-of-process helper (Crashpad / Chromium style)**: in-process was chosen because it needs no extra binary or IPC and is the smallest implementation. Room to upgrade later was left (§1.2, §11 item 5). It is still a Backlog candidate (Issue #22).
- **Detect the previous crash from PID liveness or start / end marker files**: PIDs are overkill for noriba, which does not support multiple instances, and a marker pair makes the timing of deletion on normal exit complicated (§1.2).
- **Bundle the report into a zip / embed the dump in the JSON as base64**: a zip cannot be opened in WinDbg right away, and base64 makes the dump about 4 times larger (§1.2). Not compressing also lets the report be dragged straight into a GitHub Issue (§11 item 11).
- **Enable snapshots by default**: disabled by default because of the high risk of secrets. Diagnostic power drops, but they can be enabled locally to reproduce (§1.3).
- **Send to an external crash reporting service**: kept fully local. If there is demand, opt-in telemetry will be considered separately (§11 item 1).
- **Build a minidump equivalent on macOS**: left to the OS `.ips` (mac.5a Q2). No further reason was recorded.

## Consequences

- **Good**: a report stays on the machine for a panic, an SEH exception or a signal. Content that may contain secrets is included only when the user chooses.
- **The risk of in-process dumps remains**: in v0.4.12 it turned out that calling DbgHelp concurrently hangs tests, so it was serialized with `DBGHELP_LOCK`. Even so, when the process dumps itself, its other threads are stopped, and a lock held by such a thread (loader / heap) can deadlock. This is unavoidable as long as the dump is in-process (v0.4.12 in `docs/history.md`). An out-of-process helper is in the Backlog as Issue #22 (Open).
- **One report per crash**: mac.5a added `CRASH_IN_PROGRESS` so that, for example, an abort after a panic does not write twice (mac.5a §3-1). In #23 (v0.12.0), an SEH exception on a thread already inside `CRASH_ONCE` now ends without re-entering (`IN_CRASH_ONCE`).
- **How the user is notified changed**: the previous crash was first announced with an in-app `StartupCrash` toast. #213 (v0.5.38) removed toasts and replaced them with OS notifications ([ADR 0020](0020-os-notifications-no-in-app-toasts.md)).
- The current invariants are in §15 Crash Reporting & Handlers of `.agents/rules/invariants.md`.

## References

- Design spec [`2026-09-24-noriba-v0.4.8-crash-diagnostics-design.md`](../superpowers/specs/2026-09-24-noriba-v0.4.8-crash-diagnostics-design.md) (§1.1-§1.3, §11, §12)
- mac.5a design spec [`2026-09-29-noriba-v0.5.0-mac.5a-feature-parity-design.md`](../superpowers/specs/2026-09-29-noriba-v0.5.0-mac.5a-feature-parity-design.md) (§1.1 Q2, §3)
- #23 design spec [`2026-12-02-noriba-issue23-seh-crash-once-reentry-design.md`](../superpowers/specs/2026-12-02-noriba-issue23-seh-crash-once-reentry-design.md)
- #213 design spec [`2026-11-12-noriba-issue213-replace-toasts-design.md`](../superpowers/specs/2026-11-12-noriba-issue213-replace-toasts-design.md) (§5.4)
- v0.4.12 in `docs/history.md` (DbgHelp deadlock fix), Issue #22

## Later changes (added 2026-12-23, Issue #337)

- The report's trigger no longer holds every panic message. A message built at run time is replaced by a fixed text in the
  report, the log and the fatal-error dialog; a compile-time message, the location and the backtrace are recorded as before
  ([ADR 0050](0050-panic-hook-records-only-static-messages.md)).
