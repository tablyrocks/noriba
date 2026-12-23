# ADR 0049: Every release QA scans the history for secrets with gitleaks, with an exact-match allow list and a canary check

**Status:** Accepted
**Date:** 2026-12-23
**Deciders:** Yoichiro
**Consulted:** Claude Code (Issue #364, scans, design spec, implementation)
**Supersedes:** None

## Context

noriba becomes a public repository with its whole history (Issue #361). What is in the history stays readable after a
later delete. The history was scanned on a `git clone --mirror` (every branch, tag and PR ref) with gitleaks 8.30.1 on
2026-12-18 and again on 2026-12-23: no real secret, and 8 false positives that come from two strings, a cipher name in
prose and the id of the project board (Issue #364). Nothing kept the scan quiet, and nothing ran it again.

Two facts found on the way shaped the decision (design spec §1):

- A gitleaks config without `[extend] useDefault = true` has no rules. It reports "no leaks found" and exits 0 on a folder
  that holds a token.
- Release QA runs after a topic branch is pushed. In a public repository the push is already readable.

## Decision

- **`.gitleaks.toml` at the repository root** extends the default rules and allows the two strings by exact match on the
  value a rule takes for the secret (`regexTarget = "secret"`). A real token on the same line is still found. Ask the
  maintainer before adding an entry, as for the license allow lists ([ADR 0047](0047-license-allow-list-and-third-party-notices.md)).
- **A `secrets` gate in `cargo xtask qa run`**, right after `licenses`. It scans the history of every local ref
  (`gitleaks git --log-opts=--all`), always with `--redact`, and lists each finding in the gate log.
- **Exit code 0 is not enough to pass.** gitleaks also exits 0 with "no leaks found" when the `git log` it runs fails or
  writes to stderr (a clone owned by another user, `GIT_TRACE=1`). The gate passes only if at least one commit was
  scanned and no error was logged (found by the whole-branch review, 2026-12-23).
- **No side doors.** A `.gitleaksignore` file in the repository root fails the gate, and `gitleaks:allow` comments are
  ignored (`--ignore-gitleaks-allow`). `.gitleaks.toml` is the only place that allows a value.
- **A canary check first.** The gate writes a made-up token to a temporary folder and requires gitleaks to find it with the
  same config. The token is joined at run time; no committed file holds it whole.
- **A missing gitleaks fails the gate** and names the install commands. The version is not pinned; the log records it.
- **Pushes are left to GitHub.** Secret Protection (secret scanning and push protection) is enabled right after the
  repository becomes public (Issue #361, item 8).

## Alternatives considered

The maintainer chose each of these on 2026-12-23, from the options and reasons in the design spec (§3).

- **A `.gitleaksignore` file with the 8 fingerprints** (§3.1): not chosen. A fingerprint holds the commit, so every later
  edit of one of those lines is found again. The two strings are not secrets wherever they stand. gitleaks reads such a
  file even when it is untracked, which is why the gate refuses to run beside one.
- **Skipping the gate when gitleaks is not installed** (§3.2): not chosen. A PC without the tool would release unscanned.
- **A local pre-push hook** (§3.3): not chosen. It has to be installed in every clone and worktree and cannot be required
  of contributors.
- **The QA gate alone** (§3.3): not chosen. Nothing would stand between a push and the public.
- **Scanning only the history of `HEAD`, or also the working tree** (§3.4): not chosen. The first skips branches that are
  not pushed yet and saves almost no time (the full scan takes about 3 seconds); the second reports build output and
  ignored files, and a recorded run needs a clean tree anyway.

## Known limits

- The gate runs at release QA, after pushes. It finds a leak; it does not prevent one.
- PR refs (`refs/pull/*`) exist only on GitHub and are not in a local scan. They were covered by the two mirror scans.
- gitleaks rules differ between versions, so two PCs can disagree. The gate log shows the version.
- Text of issues, pull requests and comments, and personal details such as host names or e-mail addresses, are outside
  gitleaks' scope. They were checked by hand before publication (Issue #364).
- Whether repository-level push protection can be enabled for free on a public repository was not stated in the GitHub
  documentation read on 2026-12-23. It is checked when it is enabled.

## Consequences

- PCs that run QA need gitleaks: `winget install Gitleaks.Gitleaks` on Windows, `brew install gitleaks` on macOS.
- The full QA run has 13 gates. Records made before this gate have no `secrets` entry and are still read.
- A new false positive fails Gate 1 until the text is reworded or the maintainer approves an allow-list entry.

## References

- Issue #364, Issue #361
- Design spec [`2026-12-23-noriba-issue364-secret-scan-gate-design.md`](../superpowers/specs/2026-12-23-noriba-issue364-secret-scan-gate-design.md) (§1, §3, §5)
- [ADR 0047](0047-license-allow-list-and-third-party-notices.md) (the `licenses` gate this one follows)
