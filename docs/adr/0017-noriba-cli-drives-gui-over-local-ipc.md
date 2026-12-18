# ADR 0017: A separate console binary, `noriba-cli`, drives the GUI over per-instance, same-user-only local IPC (newline-delimited JSON v1, one round trip per connection)

**Status:** Accepted (partly narrowed by [ADR 0044](0044-windows-msix-distribution.md); see "Later changes")
**Date:** 2026-10-06
**Recorded:** 2026-12-06 (recorded after the fact in Issue #349)
**Deciders:** Yoichiro
**Consulted:** Claude Code
**Supersedes:** `noriba open <file>` (a command with the same `noriba` name as the GUI) in §2.3 and the fixed endpoints (`\\.\pipe\noriba-ipc` / `~/.noriba/ipc.sock`) in §3 of the file viewer discussion memo [`2026-10-01-noriba-file-viewer-discussion.md`](../superpowers/specs/2026-10-01-noriba-file-viewer-discussion.md) (in part)

## Context

For the v0.5.0 file viewer, the goal was that an agent or the user inside a terminal could open a file next to their own terminal with one command. The discussion memo (2026-10-04) had agreed on a command `noriba open <file>` (with the same `noriba` name as the GUI) that sends a request over a fixed named pipe / UDS (§2.3, §3).

However, the GUI `noriba.exe` has been a Windows GUI subsystem program since v0.4.9. A check on 2026-10-06 showed that PowerShell and cmd.exe do not wait for a GUI subsystem program to exit, and neither its output nor its exit code can be captured (design spec [`2026-10-06-noriba-v0.5.0-file-viewer-design.md`](../superpowers/specs/2026-10-06-noriba-v0.5.0-file-viewer-design.md) D14).

Also, v0.4.21 had just added a way to tell instances apart by the executable path, so that the installed build and the `target/debug` build under development can coexist without interfering (design spec [`2026-10-05-noriba-v0.4.21-single-instance-design.md`](../superpowers/specs/2026-10-05-noriba-v0.4.21-single-instance-design.md) §1).

## Decision

**A console program separate from the GUI, `noriba-cli`, sends requests to the GUI over local IPC that belongs to that instance only and that only the same user can connect to** (v0.5.0 design spec D3 / D12-D14, §6).

- **A separate binary (D14, §6.1)**: the second bin of `noriba-gui`. The same name on all OSes. It does not use the `noriba-gui` library (windows-rs / objc2); shared code lives in `noriba-viewer`. The GUI `noriba` does not have `open` / `close`. Exit codes are `0` success / `1` refused, cannot connect, or no response / `2` usage error or outside noriba.
- **Per-instance endpoints (D12, §6.2)**: on Windows `\\.\pipe\noriba-<instance key>-<pid>`, on macOS `noriba-<instance key>-<pid>.sock` in the user's temp folder (`confstr(_CS_DARWIN_USER_TEMP_DIR)`). The instance key is the v0.4.21 `exe_hash_key` (a 64-bit FNV-1a of the normalized executable path; v0.4.21 Rev.2 §0-3 replaced `DefaultHasher` with it). The endpoint is passed to the shell as `NORIBA_IPC`, and the caller as `NORIBA_TERMINAL_ID`.
- **Discovery (D13)**: the folder of the noriba executable is appended to the end of the shell's `PATH`. In WSL, the launch wrapper adds a POSIX sh script `noriba-cli` (-> `noriba-cli.exe`) to `PATH`.
- **Protocol (§6.3)**: newline-delimited JSON, one round trip per connection (`{"v":1,"op":...}` -> `{"ok":...}`). An unknown `v` is refused.
- **Same user only (§6.3)**: on Windows, a DACL that allows only the user's SID and SYSTEM (`OW` is not used) + `PIPE_REJECT_REMOTE_CLIENTS`; on macOS, the socket is 0600. Requests are limited to 64 KB, and responses time out after 5 seconds (on both the server and the CLI).
- **Do not stop if the server fails to start (§6.3)**: a failure is only a `warn!`, and the other features stay usable.

## Alternatives considered

- **A subcommand of the GUI `noriba.exe`** (adding the name from discussion memo §2.3 directly to the GUI exe): it is a GUI subsystem program, so PowerShell and cmd.exe do not wait for it to exit, and neither output nor exit code can be captured (D14).
- **A fixed global endpoint** (`\\.\pipe\noriba-ipc` / `~/.noriba/ipc.sock` from discussion memo §3): changed in D12. The design spec records only the fact of the change; the reason was not recorded.
- **Define a shell function `noriba-cli()` in WSL** (the first implementation): the function existed only in interactive shells and could not be called from the non-interactive shells that agents start themselves. The 2026-10-07 correction replaced it with a script on `PATH` (§6.2 correction (2)).
- **A global lock that does not tell instances apart** (v0.4.21): since the goal was for the installed build and the development build to coexist without interfering, a hash of the executable path was included in the lock name (v0.4.21 §1-2). The IPC endpoint uses this key too.
- **Refuse to start when the lock cannot be taken (fail-closed)** (v0.4.21): to avoid a bug in duplicate-launch prevention making noriba itself unable to start, it was made fail-open (v0.4.21 Q3, §4.2).
- **Switch to clap** (#221): error messages, the handling of quoting (`view open 'a.md:12 "..."'`) and the handling of `--` would change, the skill's error table would also need fixing, and dependencies would grow ([`2026-11-14-noriba-issue221-cli-help-design.md`](../superpowers/specs/2026-11-14-noriba-issue221-cli-help-design.md) §3 option C). Hand-written help (option A) was also not adopted, because it could be forgotten when a flag is added; option B, which generates the help and the parser flags from a static `CommandSpec` table, was chosen.

## Consequences

- **Good**: from any shell (PowerShell, cmd.exe, a non-interactive WSL shell, fish / nushell), output and exit codes come back. The installed build and the development build have different endpoints, so a noriba started with `cargo run` never receives requests meant for the everyday noriba.
- **The interface kept growing**: the same IPC came to carry `view` goto / find / outline / status (v0.5.14), `msg` ([ADR 0021](0021-messaging-p2p-inside-gui.md)), `terminal open` / `close` (#178), `list set` / `clear` (#298), `terminal peek` ([ADR 0041](0041-terminal-peek-reads-local-screens-over-ipc.md), #383) and the `sdd` helpers ([ADR 0042](0042-sdd-helpers-live-in-noriba-cli-and-wait-wakes-the-controller.md), #382); `demo sdd` ([ADR 0037](0037-noriba-cli-ships-an-sdd-rehearsal.md), #370) drives the same commands. How the protocol grows (only add `#[serde(default)]` fields, never bump the version) is [ADR 0025](0025-protocols-grow-additively.md).
- **`terminal open` / `close` is local IPC only** (#178): creating a terminal on another machine is a non-goal. It is accepted only over local IPC, works only inside the caller's project, and is refused at 32 per project (design spec [`2026-11-06-noriba-issue178-terminal-open-close-design.md`](../superpowers/specs/2026-11-06-noriba-issue178-terminal-open-close-design.md) §2, D8). `-- <command>` can start anything, and noriba does not know what kind of agent it starts. "It cannot be opened or closed from the messaging bus or a mirror" is how `.agents/rules/invariants.md` §17 phrases it.
- **The timeouts later split**: only requests that make a round trip to the page, such as PDF find / outline, wait 30 seconds for the response (`PAGE_REPLY_SECS`, v0.5.14). In the v0.5.0 Gate 2, so that a client that does not send or does not read cannot hold a thread, a 5-second read/write limit was added on unix and a 16-second watchdog per connection (`CancelSynchronousIo`) on Windows (§6.3).
- **Limits of the protection**: any process of the same user can claim any `NORIBA_TERMINAL_ID`. The protection only goes as far as "no connection from another user or another machine".
- **Rules**: `.agents/rules/invariants.md` §7 IPC Endpoint & Security / `noriba-cli` Tool Invariants / Command Table, §15 Single Instance Enforcement, §17 CLI Terminal Lifecycle.

## References

- Design spec [`2026-10-06-noriba-v0.5.0-file-viewer-design.md`](../superpowers/specs/2026-10-06-noriba-v0.5.0-file-viewer-design.md) (D3, D12-D14, §6)
- Discussion memo [`2026-10-01-noriba-file-viewer-discussion.md`](../superpowers/specs/2026-10-01-noriba-file-viewer-discussion.md) (§2.3, §3)
- Design spec [`2026-10-05-noriba-v0.4.21-single-instance-design.md`](../superpowers/specs/2026-10-05-noriba-v0.4.21-single-instance-design.md) (§0, §1, §2.3, §4.2)
- Design spec [`2026-11-06-noriba-issue178-terminal-open-close-design.md`](../superpowers/specs/2026-11-06-noriba-issue178-terminal-open-close-design.md) (§2, §3)
- Design spec [`2026-11-14-noriba-issue221-cli-help-design.md`](../superpowers/specs/2026-11-14-noriba-issue221-cli-help-design.md) (§2, §3)
- `docs/history.md` v0.5.36 (#178), v0.6.0 (#221)

## Later changes (added 2026-12-18, Issue #399)

[ADR 0044](0044-windows-msix-distribution.md) narrows D12 for a packaged (MSIX) Windows process: the instance key, and so the endpoint `noriba-<instance key>-<pid>`, is the FNV-1a of `package:<PackageFamilyName>` (`this_instance_key`), not of the exe path, so it stays the same across package versions. An unpackaged process keeps the exe-path key.
