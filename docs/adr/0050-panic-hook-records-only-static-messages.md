# ADR 0050: The panic hook records a panic message only when it is a compile-time text

**Status:** Accepted
**Date:** 2026-12-23
**Deciders:** Yoichiro
**Consulted:** Claude Code (Issue #337, measurements, design spec, implementation)
**Supersedes:** None (narrows [ADR 0014](0014-local-in-process-crash-diagnostics.md))

## Context

The panic hook wrote the panic message to the log (a file when `NORIBA_TRACE_LOG` is set, standard output otherwise), to the crash report (`TriggerKind::RustPanic.message`) and to the
fatal-error dialog, and the standard hook printed it to stderr. A panic message can hold values from run time: the error
inside a failed `unwrap()`, the two sides of `assert_eq!`, an argument of `panic!("{}", x)`. A passcode, a key or a message
body in such a value would stay in the log and in a report that users are expected to attach to a public issue
([ADR 0014](0014-local-in-process-crash-diagnostics.md)). The security review of #332 found no path that puts a secret into
a panic message today, so the risk was latent, but nothing guarded against it. noriba becomes a public repository
(Issue #361), which makes attached reports public.

## Decision

**The panic hook records a panic's location, its backtrace, and its message only when the payload is a `&'static str`.**
(design spec §3, §5)

- A `&'static str` payload is recorded as it is. A `String` payload is replaced by the fixed text
  `<panic message withheld: it was built at run time>` (`WITHHELD_MESSAGE`). Any other payload is named
  `<non-string panic payload>`, as before.
- The rule holds for the log line, the crash report and the fatal-error dialog. The hook builds one `PanicSummary`
  (location and a `&'static str` message) and those three take only that value. `PanicHookInfo` goes to `summarize` and to
  the standard hook, and nowhere else.
- stderr is outside the rule: the standard hook still prints the full message. stderr is not kept in a file, and only a
  person who started noriba from a terminal sees it.
- The report schema does not change.

Why the payload type is enough: the standard library builds a `&'static str` payload only when the message has no format
argument (`fmt::Arguments::as_str()` is `Some`), and a `String` otherwise. Measured with Rust 1.98.1, edition 2024, on
2026-12-23:

| Panic | Payload | Recorded |
| :--- | :--- | :--- |
| `panic!("literal")`, `Option::unwrap()` on `None`, `assert!(cond)`, `assert!(cond, "literal")`, `unreachable!()`, `unreachable!("literal")`, `todo!()`, integer overflow, division by zero | `&'static str` | yes |
| `panic!("{x}")`, `panic!("{}", x)`, `Result::unwrap()` on `Err`, `Option::expect("literal")`, an index out of bounds, `assert_eq!`, a `RefCell` borrowed twice | `String` | withheld |
| `panic_any(7u32)` | other | named as non-string |

A unit test panics in nine of these ways (a literal, a formatted message, `Result::unwrap()`, `assert_eq!`,
`Option::unwrap()`, `assert!` with a literal, `unreachable!` with a literal, `Option::expect`, an index out of bounds) and
checks the outcome, so a change of the standard library's payload type for one of them fails a test. The other rows were
measured once and are not tested.

## Alternatives considered

- **Record no message at all**: simplest, but fixed texts such as `capacity overflow` or an `unreachable!` reason are lost
  too, and they hold no run-time value. Not chosen.
- **An opt-in setting for the full message** (`include_panic_message`, like the two snapshot settings of ADR 0014): gives
  the full text when reproducing a crash, but adds a setting, and a panic before the settings load would always be
  withheld. On 2026-12-23 the maintainer chose to leave it out; it can be added later if the need appears.
- **Cut the message to a fixed length**: a secret at the start of the message stays. Not chosen.
- **Search the message for things that look like secrets and remove them**: a guess; a passcode has no shape to search
  for. Not chosen.
- **Apply the rule to stderr too** (replace the standard hook's output): developers lose the message in `cargo run` and in
  test output, and stderr is not a place reports are taken from. Not chosen.

## Known limits

- `Option::expect("literal")` is withheld although its text is fixed, because the standard library builds a `String` for
  it. This is the price of judging by the type alone.
- A run-time string leaked into a `&'static str` and passed to `std::panic::panic_any` would be recorded. No product code
  calls `panic_any`. `resume_unwind` is used once (`noriba-render`, Metal offscreen drawing) to rethrow a caught panic,
  which keeps the payload's type.
- The Windows minidump (`.dmp`) holds thread stacks and global data, so values in memory can be in it. Unchanged.
- The panic location is the source path at build time. In a build made by the user it can hold the name of their home
  folder. Unchanged.
- The backtrace holds symbol names only.
- SEH exceptions (Windows) and signals (macOS) never had a message.

## Consequences

- **Good**: a secret formatted into a panic message cannot reach the log, the report or the dialog, and the type of
  `PanicSummary.message` and of the dialog text's message argument (`&'static str`) keeps a later change from passing a
  run-time string by mistake.
- **Cost**: a report of an index out of bounds or a failed `unwrap()` no longer shows the numbers or the error. The location
  and the backtrace remain; a developer who can reproduce the crash from a terminal reads the full message on stderr.
- Item 3 of Issue #337 (a thread that catches its own panics, such as the passcode store worker, opting out of the report,
  the dialog and the exit) is not part of this decision. It changes the "one crash, one report, always exit" rule, and on
  2026-12-23 the maintainer chose to handle it as a separate issue.
- The current invariant is in §15 Crash Reporting & Handlers of `.agents/rules/invariants.md`.

## References

- Issue #337, Issue #332 (the review that found it), Issue #361
- Design spec [`2026-12-23-noriba-issue337-panic-payload-design.md`](../superpowers/specs/2026-12-23-noriba-issue337-panic-payload-design.md)
- [ADR 0014](0014-local-in-process-crash-diagnostics.md)
