# Bundled ConPTY console host on Windows (Issue #124) — design

Date: 2026-10-26. Issue: [#124](https://github.com/tablyrocks/noriba/issues/124). Release: v0.5.23 (the image viewer, #47, moves to v0.5.24). Branch: `feat/bundled-conpty`.

## 1. Intent

On Windows, Claude Code never emits OSC 7501 inside noriba. Claude Code sends the probe `OSC 7501 ; ?` at startup and enables the protocol only when the terminal's reply reaches its stdin within 2 s. noriba replies correctly (`crates/noriba-terminal/src/terminal/vt/osc.rs`, v0.5.21), but the stock Windows console host (conhost, reached through kernel32's `CreatePseudoConsole`) drops every terminal-to-client OSC in its input state machine (`InputStateMachineEngine::ActionOscDispatch` returns `false`, still true on microsoft/terminal main). DCS and CSI replies pass, and conhost answers DA1 itself. The result: `programStatus=no`, and noriba silently falls back to the v0.4.23 title detection (✋ only; no ❓ / 🔑 / ✅ / ❌ badges and no `msg=` text).

Measured on 2026-10-26 with a throwaway `noriba-pty` spike (Node, PowerShell with `ENABLE_VIRTUAL_TERMINAL_INPUT`, WSL bash under `NativePty::spawn`): with the stock host no client receives any OSC reply (BEL-, ST- or payload-terminated); with Windows Terminal's `conpty.dll` + `OpenConsole.exe` placed next to the test executable, all three clients receive the OSC 7501 reply. macOS (openpty) is not affected.

The fix is to ship the modern console host with noriba. There is no Claude Code side workaround (anthropics/claude-code#103022 asks for one).

## 2. Goals, non-goals, anti-goals

Goals:

- G1. A Windows build of noriba, run from anywhere (`cargo run`, `target/release/noriba.exe` copied elsewhere, `cargo install`), hosts its sessions on the bundled console host, so OSC replies reach the client and Claude Code enables OSC 7501.
- G2. Every test and example in the workspace that opens a real ConPTY (`noriba-pty` integration tests, `noriba-gui`'s `shell_integration_windows.rs`, the `vt_record` / `bench_multi_conpty` examples) runs under the same bundled host the product uses, and one test proves the OSC 7501 round trip end to end.
- G3. If anything about the bundled host fails (write error, load error, `OpenConsole.exe` missing next to the DLL), noriba keeps working on the stock host exactly as today, and says so in the log. A machine that refuses to run `OpenConsole.exe` (AppLocker / antivirus execution rules; `CreatePseudoConsole` then fails and no session can open) has an escape hatch: `NORIBA_INBOX_CONPTY=1` skips the bundled host (Gate 2 finding).
- G4. The MIT license of the bundled host is honoured and the provenance (package, version, hashes) is recorded in the repository.
- G5. noriba answers DA1 (`CSI c`), which the modern host asks at startup.

Non-goals:

- Changing the OSC 7501 handling itself (#112) or the Antigravity env var (#114).
- A settings.toml key or CLI flag for the host; the only switch is the `NORIBA_INBOX_CONPTY` environment variable (Gate 2 replaced the original non-goal "no switch at all": a host that exists but cannot start is not covered by the automatic fallback).
- x86 (32-bit) builds; noriba has no such target.
- Changing the macOS code path in any way.

Anti-goals (a failure even if it works):

- Downloading anything at build time or at run time. The build stays hermetic and offline.
- Tests that write under the real `%LOCALAPPDATA%\noriba` (hermetic testing rules). The temp directory (`std::env::temp_dir()`, where `tempfile` already writes) is allowed.
- A product that silently runs on the stock host after the bundled one failed to load: the fallback must be visible in the log (G3), and the round-trip test must fail if the bundled host is not actually the one in use.

## 3. Constraints

- Rust 1.98.1, `windows = "=0.62.2"`, `portable-pty 0.8.1` (unchanged). `cargo check-win` and `cargo check-mac` must pass; all new OS code is `#[cfg(windows)]`.
- `portable-pty` loads the host once per process in a `lazy_static` (`src/win/psuedocon.rs`, `load_conpty`): it tries `LoadLibraryW("conpty.dll")` after `kernel32.dll` and keeps whichever `conpty.dll` it found (`shared_library` calls plain `LoadLibraryW(name)`). So the bundled host must be loaded before the first `NativePty::spawn` of the process, and it cannot be changed afterwards.
- `conpty.dll` looks for `OpenConsole.exe` next to itself (microsoft/terminal `src/winconpty/winconpty.cpp`, `_ConsoleHostPath`), then in an `<arch>` subfolder, and **falls back to the inbox `conhost.exe` silently** when it is missing.
- Crate dependencies point downward: the mechanism lives in `noriba-pty`; `noriba-gui` only decides the directory and logs.
- Source files stay under ~1,000 lines; comments and commit messages are single-line English.
- Only `x86_64-pc-windows-msvc` and `aarch64-apple-darwin` are installed toolchain targets; the arm64 Windows branch is compiled by nobody today.

## 4. Design

### 4.1 Vendored binaries (D1)

`crates/noriba-pty/conpty/` holds, committed to git:

```
conpty/README.md              provenance, SHA-256 of each file, update steps
conpty/LICENSE                the MIT license text of microsoft/terminal (Copyright (c) Microsoft Corporation)
conpty/x64/conpty.dll         119,608 B  feeef341d891643c62d30b6b07800bc70f0bc148f44cb8c3bee84aa557ae805a
conpty/x64/OpenConsole.exe  1,089,376 B  3d66b23d0a71bb8eed2b77edc8b9df9bf54ce6c8fb74c863a30e760997f80586
conpty/arm64/conpty.dll       116,024 B  151a02355227710c20c9f8f1eaf68ac4668aa09cdc921adc7ec661804d8eb1bf
conpty/arm64/OpenConsole.exe 1,149,752 B  4313825a3ba634d113cc6ed3bc8ce735e3c19d360cecd985794787479469f91f
```

Source: NuGet package `Microsoft.Windows.Console.ConPTY` 1.25.260930003 (MIT, project https://github.com/microsoft/terminal), `.nupkg` SHA-256 `02b07b349af66d801159bdf9e440d4a1ce78bb951f37fc8609731665afdae7ee` (1,763,391 B), files `runtimes/win-<arch>/native/conpty.dll` and `build/native/runtimes/<arch>/OpenConsole.exe`. The copy used for the 2026-10-26 spike (the x64 pair above) is the one vendored; `README.md` records the hashes so anyone can re-download the package from nuget.org and compare. Vendoring (rather than fetching in `build.rs` or `xtask`) keeps the build offline and every test executable self-contained (anti-goal 1). `.gitattributes` marks `crates/noriba-pty/conpty/**/*.dll` and `*.exe` as `binary`. The arm64 pair is vendored untested (no arm64 Windows target or machine); `README.md` and the history entry say so.

### 4.2 Embedding, extraction, loading (D2, D3)

New module `crates/noriba-pty/src/conpty.rs` (`#[cfg(windows)]`, re-exported as `noriba_pty::conpty`):

- `pub const HOST_VERSION: &str = "1.25.260930003";`
- The two files are embedded with `include_bytes!` selected by `cfg(target_arch = "x86_64")` / `cfg(target_arch = "aarch64")` (`compile_error!` on any other Windows arch).
- `pub fn write_files(dir: &Path) -> io::Result<()>` — idempotent, callable any number of times: `create_dir_all(dir)`; for each of `conpty.dll`, `OpenConsole.exe`: read the target, and if its bytes equal the embedded ones do nothing; otherwise write `<name>.tmp-<pid>` and `rename` it over the target. If the rename fails (another process won the race, or the file is loaded) re-read the target and accept it when its bytes equal the embedded ones; otherwise return the rename error. Equal bytes on every start double as an integrity check.
- `pub fn load(dir: &Path) -> Result<PathBuf, LoadError>` — once per process: if `GetModuleHandleW("conpty.dll")` already returns a module, `Err(LoadError::AlreadyLoaded(path of that module))`; if `<dir>\OpenConsole.exe` is not a file, `Err(LoadError::HostMissing(that path))` (the DLL would silently start the inbox conhost); otherwise `LoadLibraryW(<dir>\conpty.dll)` with the full path, keep the `HMODULE` for the life of the process (never `FreeLibrary`), and return `Ok(<dir>\conpty.dll)`. Windows resolves a later `LoadLibraryW("conpty.dll")` (portable-pty's call) to this already-loaded module regardless of directory, so portable-pty picks the bundled host without any change to it.
- `pub fn install(dir: &Path) -> Result<PathBuf, InstallError>` = `write_files` then `load`.
- `pub enum LoadError { AlreadyLoaded(PathBuf), HostMissing(PathBuf), Load(u32 /* HRESULT */) }`, `pub enum InstallError { Io(io::Error), Load(LoadError) }`, both `Display` (`AlreadyLoaded` names the loaded module's path).
- `pub fn active_host() -> Host` with `pub enum Host { Bundled(PathBuf), HostMissing(PathBuf), Inbox }`: `Bundled` when `GetModuleHandleW("conpty.dll")` returns a module (its `GetModuleFileNameW`) and `OpenConsole.exe` is next to it, `HostMissing` when the module is loaded but that file is gone (quarantined), `Inbox` otherwise. Used by the GUI log line, the restore spawn-failure log and by tests.
- `#[doc(hidden)] pub fn ensure_for_tests() -> &'static Path` — the one test seam (hermetic rules allow `#[doc(hidden)]` seams that stay inert unless invoked): a `OnceLock` that calls `install` on `std::env::temp_dir().join("noriba-conpty-tests").join(HOST_VERSION)`, asserts `active_host()` is `Bundled` with that directory, and returns the directory; panics with the error otherwise (a test process without the bundled host must not pass). The directory is stable and shared by every test process (the content of a version-stamped directory never changes, and `write_files` tolerates concurrent writers), so nothing accumulates in `%TEMP%`.

The product directory is version-stamped by the caller (4.3), so the contents of a directory never change between noriba versions, and two noriba builds with different hosts never fight over one file.

`noriba-pty` gains `windows` as a Windows-only regular dependency (features `Win32_Foundation`, `Win32_System_LibraryLoader`) and `tempfile = "3"` as a dev-dependency. It does not gain `tracing`: the module returns errors and the caller logs.

### 4.3 GUI call site (D6)

Windows `App::new` (`crates/noriba-gui/src/app/lifecycle/mod.rs`, next to `install_hook_files`, before `from_parts` can spawn a session):

```rust
// v0.5.23 (#124): host sessions on the bundled console host so terminal
// to client OSC replies (Claude Code's OSC 7501 probe) reach the client.
let conpty_dir = dirs::data_local_dir()
    .map(|d| d.join("noriba").join("conpty").join(noriba_pty::conpty::HOST_VERSION));
match conpty_dir.as_deref().map(noriba_pty::conpty::install) {
    Some(Ok(path)) => tracing::info!(target: "noriba", path = %path.display(), "ConPTY: bundled console host"),
    Some(Err(e)) => tracing::warn!(target: "noriba", "ConPTY: bundled console host unavailable, using the inbox conhost: {e}"),
    None => tracing::warn!(target: "noriba", "ConPTY: no local data dir, using the inbox conhost"),
}
```

`crate::cli::inbox_conpty_requested(std::env::var_os("NORIBA_INBOX_CONPTY"))` (`1` / `true`, any case, like `NORIBA_NO_SINGLE_INSTANCE`) skips the install with an info log. So the product directory is `%LOCALAPPDATA%\noriba\conpty\1.25.260930003\`. Failures never stop startup (G3). `restore_from_workspace` logs `console_host = active_host()` with every spawn failure so a refused `OpenConsole.exe` is visible. `App::new` is reached only from `main_windows.rs`; test apps (`new_test_app*`) never run it, so tests never touch `%LOCALAPPDATA%`. macOS has no call.

### 4.4 DA1 reply (D7)

`crates/noriba-terminal/src/terminal/vt/csi.rs`: a plain `CSI c` (no intermediates, parameter absent or `0`) pushes the response `ESC [ ? 62 ; 22 c` (VT220 level with ANSI colour) through `push_response`, the same path as XTVERSION and CPR. `CSI > c` (DA2) and other parameters stay in the "unsupported" arm. The modern host sends `CSI c` at startup (`VtIo::StartIfNeeded`) and does not wait for the reply unless the cursor is inherited, which portable-pty never requests, so this is politeness, not a dependency.

### 4.5 Tests (D8)

Every real-ConPTY spawn in tests and examples first calls `noriba_pty::conpty::ensure_for_tests()`: `noriba-pty/tests/conpty_smoke.rs`, `conpty_bce.rs`, `conpty_unicode_input.rs`, the new `conpty_sideload.rs`, `noriba-gui/tests/shell_integration_windows.rs` (`run_integrated_session`), and `noriba-pty/examples/vt_record.rs` / `bench_multi_conpty.rs` (so recorded golden fixtures come from the product's host).

New `crates/noriba-pty/tests/conpty_sideload.rs` (`#![cfg(target_os = "windows")]`):

- `write_files_writes_both_files_once_and_is_idempotent`: a fresh `tempfile::TempDir` gets `conpty.dll` and `OpenConsole.exe` whose bytes equal the embedded ones; a second `write_files` returns `Ok` and leaves both files' modification times unchanged; no `.tmp-*` file remains.
- `load_after_the_host_is_loaded_reports_already_loaded`: after `ensure_for_tests()`, `load` on another temp dir (after `write_files` there) returns `LoadError::AlreadyLoaded(p)` where `p` is `ensure_for_tests().join("conpty.dll")`, and `active_host()` is `Host::Bundled(p)`.
- `a_client_under_the_bundled_host_receives_the_terminal_osc_7501_reply`: after `ensure_for_tests()`, spawn `powershell.exe -NoLogo -NoProfile -Command <script>` where the script is the `VtReader` pattern of `conpty_unicode_input.rs` (`SetConsoleMode(stdin, 0x0200)`, write `READY`, `ReadFile` until 9 bytes arrived, print them as hex, write `DONE`). Once the parent reads `READY` it writes `\x1b]7501;?\x07` to the PTY and asserts the output between `READY` and `DONE` contains `1b 5d 37 35 30 31 3b 3f 07`. This is the proof that the loaded host forwards OSC; it fails on the inbox host (measured 2026-10-26).

`conpty_bce.rs` (VT-018): measured 2026-10-26, the bundled host passes trailing coloured spaces through unchanged (the stock host's `ESC[K` rewrite no longer happens, so the old guard panicked with "the test lost its point"). The test becomes `the_bundled_host_passes_coloured_spaces_through_and_bce_keeps_their_background`: the guard asserts `!has_el_after_coloured_bg(&bytes)` (a future host that rewrites again is noticed) and the BCE assertion (no painted cell has the default background) stays; the file comment explains both hosts.

`crates/noriba-terminal/src/terminal/tests/csi.rs`: `da1_request_gets_a_vt220_colour_reply` (`CSI c` and `CSI 0 c` → `drain_out()` is `\x1b[?62;22c`) and `da2_request_gets_no_reply` (`CSI > c` → empty).

### 4.6 QA manifests (D9)

- `docs/qa/terminal-vt.toml`: VT-018 retitled to the bundled-host behaviour; new rows VT-019 (`write_files` idempotent + `load` reports `AlreadyLoaded`, `os = ["windows"]`), VT-020 (OSC 7501 round trip through the bundled host, `os = ["windows"]`), VT-021 (DA1 reply, both OSes, `noriba-terminal[lib]::terminal::tests::csi::...`).
- `docs/qa/shell-integration.toml`: SHELL-015's title says "through the bundled ConPTY host" (same tests).
- `docs/qa/attention.toml`: ATTN-012, `kind = "manual"`, `reason = "external-app"`, `recheck = "when-touched"`, `paths` = `crates/noriba-pty/src/conpty.rs`, `crates/noriba-gui/src/app/lifecycle/mod.rs`, `crates/noriba-terminal/src/terminal/vt/osc.rs`; steps: start Claude Code in noriba on Windows, give it a task that asks for permission, answer it, let it finish; expect the ❓ / 🔑 / ✅ / ❌ badges and the `msg=` text from OSC 7501 (not only ✋), and `programStatus=yes` in Claude Code's debug log.

### 4.7 Documentation, license, version (D10, D11)

- `README.md` "License" and `README.ja.md` "ライセンス": one paragraph that Windows builds embed the Windows Terminal console host (`conpty.dll`, `OpenConsole.exe`; MIT; `crates/noriba-pty/conpty/LICENSE`).
- `docs/history.md`: a v0.5.23 entry in the existing style (background, cause, design, Gate 1 / Gate 2 records), including "arm64 pair vendored untested" and the VT-018 change.
- `crates/noriba-gui`, `noriba-messaging`, `noriba-viewer` `Cargo.toml` version `0.5.23` (the three crates that carry the release version), bumped before the tag.
- The #47 spec's "v0.5.23 tentative" becomes v0.5.24 on its own branch when that work resumes.

## 5. Known behaviour differences of the modern host

Observed in the spike; Gate 1 and dogfooding must confirm nothing else depends on the old behaviour:

- At startup it sends `CSI c`, `CSI ? 1004 h`, `CSI ? 9001 h` to the terminal (the stock host also sends the last two). noriba ignores `CSI ? 9001 h` (no win32-input-mode encoding of keys), as before; `CSI c` is answered by 4.4.
- It passes client output through instead of repainting: no initial clear, no injected `OSC 0;<exe path>` window title, and no rewrite of trailing coloured spaces into `ESC[K` (4.5). `attention/classify.rs` matches the agents' own titles and `cwd_sync.rs` ignores path-like titles, so no detection depends on the injected title.
- Through WSL (`wsl.exe` as the client) the BEL- and ST-terminated OSC replies arrived; a payload-bearing reply (`OSC 7501 ; ?states=idle`) did not in one run. Claude Code only needs the bare `?` reply. Not investigated further.
- portable-pty passes the undocumented flags `PSEUDOCONSOLE_RESIZE_QUIRK | PSEUDOCONSOLE_WIN32_INPUT_MODE` (0x6) to `CreatePseudoConsole`; the bundled host accepted them in the spike.

## 6. Risks and how they are covered

- Silent fallback to conhost when `OpenConsole.exe` is missing next to the DLL: `load` refuses the directory (`HostMissing`), `active_host()` reports `HostMissing` once the file disappears later, the round-trip test (4.5) fails in that case, and `write_files` always writes both files (`conpty_host_missing.rs`).
- An `OpenConsole.exe` that exists but cannot start (AppLocker, antivirus): `CreatePseudoConsole` fails, every spawn fails and `restore_from_workspace` prunes the persisted terminals; the spawn-failure log names the host and `NORIBA_INBOX_CONPTY=1` restores the inbox conhost (Gate 2 finding; the pruning itself is unchanged).
- The host is loaded once per process: the GUI installs before any session; tests go through one `OnceLock`; a late `load` is an explicit `AlreadyLoaded` error, not a silent no-op.
- A user-writable directory holds an executable noriba runs: same trust level as the existing `%LOCALAPPDATA%\noriba\shell-integration\` scripts; the DLL is loaded by full path, and its bytes are compared with the embedded copy on every start.
- Binary size grows by about 1.2 MB per Windows executable (including each test executable); accepted.
- The arm64 branch is never compiled in Gate 1 (no installed target); it is a two-line `cfg` mirror of the x64 branch, recorded as untested.
- Updating the host later: `conpty/README.md` records the steps (download the `.nupkg`, unzip, copy the four files, record SHA-256, bump `HOST_VERSION`), so the version-stamped directory changes with it.

## 7. Left to the builder

- Private helper names inside `conpty.rs`, and the `Display` wording of the errors.
- The exact timeouts of the round-trip test (10 s `wait_for`, as in `conpty_unicode_input.rs`).
- How `ensure_for_tests()` is reached from the examples (a plain call at the top of `main`).
