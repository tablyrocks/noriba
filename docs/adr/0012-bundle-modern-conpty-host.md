# ADR 0012: Bundle the modern ConPTY host (conpty.dll + OpenConsole.exe) and load it by full path

**Status:** Accepted
**Date:** 2026-10-26
**Recorded:** 2026-12-06 (recorded after the fact in Issue #349)
**Deciders:** Yoichiro
**Consulted:** Claude Code
**Supersedes:** —

## Context

On Windows, Claude Code did not emit OSC 7501 inside noriba. At startup Claude Code sends `OSC 7501 ; ?` and uses the protocol only if the terminal's reply reaches its stdin within 2 seconds. noriba's reply was correct. The cause was the OS standard console host (the conhost behind kernel32's `CreatePseudoConsole`). conhost's input state machine drops every OSC going from the terminal back to the client (DCS and CSI pass). As a result noriba fell back to the v0.4.23 title detection, and neither the v0.5.21 status display nor the `msg=` text appeared (design spec [`2026-10-26-noriba-issue124-bundled-conpty-design.md`](../superpowers/specs/2026-10-26-noriba-issue124-bundled-conpty-design.md) §1).

On 2026-10-26 this was measured with a throwaway spike in `noriba-pty`. With the standard host, none of Node, PowerShell or WSL bash received the OSC reply. With Windows Terminal's `conpty.dll` + `OpenConsole.exe` in place, all three received it. macOS (openpty) is not affected. There is no workaround on the Claude Code side (anthropics/claude-code#103022).

## Decision

**Bundle the Windows Terminal console host (`conpty.dll` + `OpenConsole.exe`) with noriba, and load `conpty.dll` by full path before the first session is opened** (design spec D1-D3, D6).

- **Bundling (D1)**: commit the x64 and arm64 sets from NuGet `Microsoft.Windows.Console.ConPTY` 1.25.260930003 (MIT) to `crates/noriba-pty/conpty/`. Provenance and hashes are in `conpty/README.md`, and the license text is in `conpty/LICENSE` (G4). The arm64 set has not been tested.
- **Embedding and loading (D2 / D3)**: `noriba_pty::conpty` embeds the files with `include_bytes!` and writes them out to `%LOCALAPPDATA%\noriba\conpty\<HOST_VERSION>\` (not written if the bytes are the same). `conpty.dll` is loaded by full path, once per process. The later `LoadLibraryW("conpty.dll")` call from portable-pty uses this already-loaded module. portable-pty is not changed.
- **Never stop on failure (G3)**: if writing out or loading fails, or `OpenConsole.exe` is not next to the DLL, noriba keeps running on the standard conhost and logs it.
- **One environment variable as an escape hatch**: for machines where `OpenConsole.exe` is present but cannot start (AppLocker or antivirus rules), `NORIBA_INBOX_CONPTY=1` disables the bundled host. This was added after a Gate 2 finding. No config key or CLI flag is added (non-goal).
- **Tests use the same host (G2)**: tests and examples that open a real ConPTY call `ensure_for_tests()` to put the same host under `%TEMP%` before they spawn.

## Alternatives considered

- **Keep using the standard conhost**: the OSC reply is dropped, and Claude Code does not enable OSC 7501 (§1).
- **Fix or work around it in Claude Code**: there is no workaround. There is only an upstream request (anthropics/claude-code#103022) (§1).
- **Download at build time (`build.rs` / `xtask`) or at run time**: made an anti-goal, to keep the build offline and self-contained. With bundling, every test executable runs on its own (§2, §4.1).
- **Switch the host with a settings.toml key or a CLI flag**: made a non-goal. At first it was "no switch at all", but Gate 2 added one environment variable only, for an `OpenConsole.exe` that cannot start, which the automatic fallback cannot rescue (§2, §6).
- **Modify portable-pty (patch or fork)**: not taken. The design spec only says "loading by full path before the first spawn means portable-pty does not need to change"; the reason for preferring this over a patch was not recorded (§3, §4.2).

## Consequences

- **Good**: Claude Code uses OSC 7501 on Windows too, and the wait-kind display and the `msg=` text appear ([ADR 0027](0027-osc7501-single-source-of-agent-status.md)).
- **The host is loaded once per process, before the first spawn**: `App::new` installs it before `from_parts`. A late `load` is an `AlreadyLoaded` error and never silently does nothing. If `OpenConsole.exe` disappears, `conpty.dll` silently starts conhost, so `active_host()` reports `HostMissing` (`.agents/rules/invariants.md`, Bundled Console Host).
- **Behavior differences**: the new host asks DA1 (`CSI c`) at startup, so noriba now answers it (G5). It passes the client output through as is, and does not insert an initial screen clear or an `OSC 0` title, or rewrite trailing colored spaces into `ESC[K` (§5).
- **Size and location**: each Windows executable grows by about 1.2 MB. Executables are placed in a user-writable location, but the DLL is loaded by full path and compared with the embedded bytes at every launch (§6).
- **Update procedure**: written in `conpty/README.md`. Get the new `.nupkg`, replace the 4 files, record the hashes and bump `HOST_VERSION` (which also changes the output directory). Then run the OSC 7501 round-trip test and the Windows Gate 1.
- The license section of the README (English / Japanese) mentions the bundled host, its MIT license and `NORIBA_INBOX_CONPTY=1`.

## References

- Design spec [`2026-10-26-noriba-issue124-bundled-conpty-design.md`](../superpowers/specs/2026-10-26-noriba-issue124-bundled-conpty-design.md) (§1-§6)
- Gate 2 review [`2026-10-26-noriba-v0.5.23-bundled-conpty-review.md`](../superpowers/reviews/2026-10-26-noriba-v0.5.23-bundled-conpty-review.md)
- Provenance and update procedure [`crates/noriba-pty/conpty/README.md`](../../crates/noriba-pty/conpty/README.md), license [`crates/noriba-pty/conpty/LICENSE`](../../crates/noriba-pty/conpty/LICENSE)
- v0.5.23 in `docs/history.md` (Issue #124)
