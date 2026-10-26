# Bundled ConPTY console host (Issue #124) Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Ship Windows Terminal's console host (`conpty.dll` + `OpenConsole.exe`) inside noriba so terminal-to-client OSC replies reach the client and Claude Code enables OSC 7501 on Windows.

**Architecture:** `noriba-pty` embeds the two MIT binaries with `include_bytes!`, writes them to a version-stamped directory and pre-loads `conpty.dll` by full path so `portable-pty`'s `LoadLibraryW("conpty.dll")` resolves to it. The GUI installs into `%LOCALAPPDATA%\noriba\conpty\<version>\` before the first session; tests and examples install into one shared `%TEMP%` directory through a `#[doc(hidden)]` seam. `noriba-terminal` answers DA1.

**Tech Stack:** Rust 1.98.1, `windows = "=0.62.2"` (`Win32_System_LibraryLoader`), `portable-pty 0.8.1` (unchanged), `tempfile 3` (dev).

**Spec:** `docs/superpowers/specs/2026-10-26-noriba-issue124-bundled-conpty-design.md`

## Global Constraints

- Branch `feat/bundled-conpty` (from `main` 8b8d0f2f). One commit per task, single-line English messages, no push without 洋一郎さん's instruction.
- All new OS code is `#[cfg(windows)]`; `cargo check-win` and `cargo check-mac` pass after every task.
- Tests never write under `%LOCALAPPDATA%\noriba`; the test seam writes under `std::env::temp_dir()`.
- `HOST_VERSION = "1.25.260930003"`; product dir `%LOCALAPPDATA%\noriba\conpty\1.25.260930003\`; test dir `<temp>\noriba-conpty-tests\1.25.260930003\`.
- Reply strings: DA1 `\x1b[?62;22c`; the OSC 7501 probe reply noriba already sends is `\x1b]7501;?\x07`.
- `cargo xtask qa lint` passes after every manifest edit.

## Review Focus

1. A second noriba instance or test process starting while the first is writing the host files: `write_files` must end with both files equal to the embedded bytes and `Ok` (rename race tolerated) — pinned by `write_files_tolerates_a_concurrent_writer` in Task 2.
2. The bundled host not actually in use (DLL loaded but `OpenConsole.exe` missing → silent inbox fallback): the round-trip test in Task 3 must fail; Task 3 Step 3 runs it once with `OpenConsole.exe` deleted to prove that.
3. Existing ConPTY tests under the new host: `conpty_smoke`, `conpty_unicode_input`, `shell_integration_windows` must pass unchanged in assertions (Task 4 / 5 run them); `conpty_bce` is rewritten (Task 4).
4. A test binary whose first spawn happens before `ensure_for_tests()` (forgotten call): nothing is loaded yet, so that spawn silently uses the inbox host and a later `ensure_for_tests()` in the same process panics with `AlreadyLoaded`? No: `GetModuleHandleW("conpty.dll")` is null on the inbox host, so `load` succeeds too late and `active_host()` lies. Task 4 greps every `NativePty::spawn` in tests and examples and puts the call first in each.
5. macOS: no symbol of the new module exists; `cargo check-mac` and `cargo test -p noriba-terminal` (DA1) cover it (Task 6).

---

### Task 0: Spec and plan on the branch

**Files:**
- Create: `docs/superpowers/specs/2026-10-26-noriba-issue124-bundled-conpty-design.md` (done)
- Create: `docs/superpowers/plans/2026-10-26-noriba-issue124-bundled-conpty.md` (this file)

- [ ] **Step 1: Commit**

```bash
git add docs/superpowers/specs/2026-10-26-noriba-issue124-bundled-conpty-design.md docs/superpowers/plans/2026-10-26-noriba-issue124-bundled-conpty.md
git commit -m "docs: spec and plan for the bundled ConPTY console host (#124)"
```

### Task 1: Vendor the console host

**Files:**
- Create: `crates/noriba-pty/conpty/README.md`, `crates/noriba-pty/conpty/LICENSE`, `crates/noriba-pty/conpty/x64/conpty.dll`, `crates/noriba-pty/conpty/x64/OpenConsole.exe`, `crates/noriba-pty/conpty/arm64/conpty.dll`, `crates/noriba-pty/conpty/arm64/OpenConsole.exe`
- Modify: `.gitattributes`

**Interfaces:**
- Produces: the six files at the paths above; the SHA-256 values in spec §4.1.

- [ ] **Step 1: Copy the four binaries from the extracted NuGet package** (`<scratchpad>\conpty-nuget\pkg\runtimes\win-x64\native\conpty.dll`, `build\native\runtimes\x64\OpenConsole.exe`, and the `arm64` pair) into the paths above.

- [ ] **Step 2: Verify the hashes**

Run: `sha256sum crates/noriba-pty/conpty/*/conpty.dll crates/noriba-pty/conpty/*/OpenConsole.exe`
Expected: the four values of spec §4.1.

- [ ] **Step 3: Write `LICENSE`** (MIT text with `Copyright (c) Microsoft Corporation. All rights reserved.`) **and `README.md`** (package name and version, project URL, `.nupkg` SHA-256, the four file hashes and sizes, "arm64 pair vendored untested", update steps: download the `.nupkg` from nuget.org, unzip, copy the four files, record the hashes here, bump `HOST_VERSION` in `src/conpty.rs`).

- [ ] **Step 4: Append to `.gitattributes`**

```
# v0.5.23 (#124): Windows Terminal console host bundled into noriba-pty.
crates/noriba-pty/conpty/**/*.dll binary
crates/noriba-pty/conpty/**/*.exe binary
```

- [ ] **Step 5: Commit**

```bash
git add .gitattributes crates/noriba-pty/conpty
git commit -m "pty: vendor the Windows Terminal console host (conpty.dll, OpenConsole.exe; MIT) (#124)"
```

### Task 2: `noriba_pty::conpty` — write, load, report

**Files:**
- Create: `crates/noriba-pty/src/conpty.rs`
- Modify: `crates/noriba-pty/src/lib.rs`, `crates/noriba-pty/Cargo.toml`
- Test: `crates/noriba-pty/tests/conpty_sideload.rs`

**Interfaces:**
- Produces: `pub const HOST_VERSION: &str`; `pub fn write_files(dir: &Path) -> io::Result<()>`; `pub fn load(dir: &Path) -> Result<PathBuf, LoadError>`; `pub fn install(dir: &Path) -> Result<PathBuf, InstallError>`; `pub enum LoadError { AlreadyLoaded(PathBuf), Load(u32) }`; `pub enum InstallError { Io(io::Error), Load(LoadError) }` (both `Display + Debug`); `pub enum Host { Bundled(PathBuf), Inbox }` (`PartialEq + Debug`); `pub fn active_host() -> Host`; `#[doc(hidden)] pub fn ensure_for_tests() -> &'static Path`. All `#[cfg(windows)]`, module `noriba_pty::conpty`.

- [ ] **Step 1: Dependencies.** In `crates/noriba-pty/Cargo.toml` add `[target.'cfg(target_os = "windows")'.dependencies] windows = { workspace = true, features = ["Win32_Foundation", "Win32_System_LibraryLoader"] }` (keep the existing dev-dependency block; the two feature lists are merged by Cargo) and `tempfile = "3"` under `[dev-dependencies]`.

- [ ] **Step 2: Write the failing tests** in `crates/noriba-pty/tests/conpty_sideload.rs` (`#![cfg(target_os = "windows")]`):

```rust
use noriba_pty::conpty::{self, Host, LoadError};
use std::fs;

const DLL: &[u8] = include_bytes!("../conpty/x64/conpty.dll");
const HOST: &[u8] = include_bytes!("../conpty/x64/OpenConsole.exe");

#[test]
fn write_files_writes_both_files_once_and_is_idempotent() {
    let dir = tempfile::tempdir().unwrap();
    conpty::write_files(dir.path()).unwrap();
    assert_eq!(fs::read(dir.path().join("conpty.dll")).unwrap(), DLL);
    assert_eq!(fs::read(dir.path().join("OpenConsole.exe")).unwrap(), HOST);
    let before = [mtime(dir.path(), "conpty.dll"), mtime(dir.path(), "OpenConsole.exe")];
    std::thread::sleep(std::time::Duration::from_millis(20));
    conpty::write_files(dir.path()).unwrap();
    assert_eq!([mtime(dir.path(), "conpty.dll"), mtime(dir.path(), "OpenConsole.exe")], before);
    assert!(fs::read_dir(dir.path()).unwrap().all(|e| !e.unwrap().file_name().to_string_lossy().contains(".tmp-")));
}

#[test]
fn write_files_replaces_a_damaged_file() {
    let dir = tempfile::tempdir().unwrap();
    conpty::write_files(dir.path()).unwrap();
    fs::write(dir.path().join("OpenConsole.exe"), b"damaged").unwrap();
    conpty::write_files(dir.path()).unwrap();
    assert_eq!(fs::read(dir.path().join("OpenConsole.exe")).unwrap(), HOST);
}

#[test]
fn write_files_tolerates_a_concurrent_writer() {
    let dir = tempfile::tempdir().unwrap();
    let handles: Vec<_> = (0..4).map(|_| { let p = dir.path().to_path_buf(); std::thread::spawn(move || conpty::write_files(&p)) }).collect();
    for h in handles { h.join().unwrap().unwrap(); }
    assert_eq!(fs::read(dir.path().join("conpty.dll")).unwrap(), DLL);
    assert_eq!(fs::read(dir.path().join("OpenConsole.exe")).unwrap(), HOST);
}

#[test]
fn load_after_the_host_is_loaded_reports_already_loaded() {
    let first = conpty::ensure_for_tests();
    let other = tempfile::tempdir().unwrap();
    conpty::write_files(other.path()).unwrap();
    match conpty::load(other.path()) {
        Err(LoadError::AlreadyLoaded(p)) => assert_eq!(p, first.join("conpty.dll")),
        other => panic!("expected AlreadyLoaded, got {other:?}"),
    }
    assert_eq!(conpty::active_host(), Host::Bundled(first.join("conpty.dll")));
}

fn mtime(dir: &std::path::Path, name: &str) -> std::time::SystemTime {
    fs::metadata(dir.join(name)).unwrap().modified().unwrap()
}
```

- [ ] **Step 3: Run to verify they fail**

Run: `cargo test -p noriba-pty --test conpty_sideload`
Expected: compile error, `noriba_pty::conpty` not found.

- [ ] **Step 4: Implement `crates/noriba-pty/src/conpty.rs`** per spec §4.2. `write_files`: per file, `fs::read(target)` equal → skip; else write `<name>.tmp-<pid>` then `fs::rename`; on rename error re-read the target and accept equal bytes, else return the error. `load`: `GetModuleHandleW(w!("conpty.dll"))` → `AlreadyLoaded(GetModuleFileNameW of it)`; else `LoadLibraryW(<wide full path>)`, `std::mem::forget`-equivalent (store in a `static OnceLock<usize>` or simply never free), `Err(Load(GetLastError().0))` on null. `active_host` mirrors the `GetModuleHandleW` check. `ensure_for_tests`: `static DIR: OnceLock<PathBuf>`; `install` then `assert_eq!(active_host(), Host::Bundled(dir.join("conpty.dll")))`. In `lib.rs`: `#[cfg(windows)] pub mod conpty;` and extend the crate doc with one line.

- [ ] **Step 5: Run the tests and the cross checks**

Run: `cargo test -p noriba-pty --test conpty_sideload` → PASS (4 tests). `cargo check-win` and `cargo check-mac` → clean.

- [ ] **Step 6: Commit**

```bash
git add crates/noriba-pty/Cargo.toml crates/noriba-pty/src/lib.rs crates/noriba-pty/src/conpty.rs crates/noriba-pty/tests/conpty_sideload.rs Cargo.lock
git commit -m "pty: embed the bundled console host and pre-load conpty.dll so portable-pty uses it (#124)"
```

### Task 3: The OSC 7501 round-trip proof

**Files:**
- Modify: `crates/noriba-pty/tests/conpty_sideload.rs`

**Interfaces:**
- Consumes: `conpty::ensure_for_tests()` (Task 2); `NativePty::spawn`.

- [ ] **Step 1: Write the test.** Copy `wait_for` from `conpty_unicode_input.rs` (10 s). The PowerShell script is the `VtReader` pattern with `while(total<9)` (the reply is 9 bytes) and `READY` / `DONE` markers:

```rust
#[test]
fn a_client_under_the_bundled_host_receives_the_terminal_osc_7501_reply() {
    conpty::ensure_for_tests();
    let mut pty = NativePty::spawn(PtySpec { exe: "powershell.exe".into(), args: vec!["-NoLogo".into(), "-NoProfile".into(), "-Command".into(), VT_READER_9.into()], cols: 120, rows: 30, cwd: None, env: vec![] }).expect("spawn VT console reader");
    let mut output = Vec::new();
    wait_for(&mut pty, &mut output, "READY");
    pty.write(b"\x1b]7501;?\x07").unwrap();
    wait_for(&mut pty, &mut output, "DONE");
    let text = String::from_utf8_lossy(&output);
    assert!(text.contains("1b 5d 37 35 30 31 3b 3f 07"), "the OSC 7501 reply did not reach the client: {text:?}");
}
```

- [ ] **Step 2: Run it**

Run: `cargo test -p noriba-pty --test conpty_sideload a_client_under_the_bundled_host -- --nocapture`
Expected: PASS.

- [ ] **Step 3: Prove the test catches the silent fallback.** Temporarily delete `%TEMP%\noriba-conpty-tests\1.25.260930003\OpenConsole.exe`, comment out the `ensure_for_tests()` call, run the same test → it must FAIL with "did not reach the client". Restore the call (the next run re-writes the file).

- [ ] **Step 4: Commit**

```bash
git add crates/noriba-pty/tests/conpty_sideload.rs
git commit -m "pty: prove a client under the bundled console host receives the OSC 7501 reply (#124)"
```

### Task 4: Every real ConPTY in noriba-pty runs on the bundled host; BCE test rewritten

**Files:**
- Modify: `crates/noriba-pty/tests/conpty_smoke.rs`, `crates/noriba-pty/tests/conpty_unicode_input.rs`, `crates/noriba-pty/tests/conpty_bce.rs`, `crates/noriba-pty/examples/vt_record.rs`, `crates/noriba-pty/examples/bench_multi_conpty.rs`, `docs/qa/terminal-vt.toml` (VT-018)

- [ ] **Step 1: List every spawn.** Run: `grep -rn "NativePty::spawn" crates/noriba-pty/tests crates/noriba-pty/examples` — every Windows site gets `noriba_pty::conpty::ensure_for_tests();` as the first statement of the test (or of `main` for the examples; `#[cfg(windows)]` where the file is not Windows-gated).

- [ ] **Step 2: Rewrite `conpty_bce.rs`.** Rename the test to `the_bundled_host_passes_coloured_spaces_through_and_bce_keeps_their_background`; the guard becomes `assert!(!has_el_after_coloured_bg(&bytes), "the console host rewrote trailing coloured spaces into EL; the test's premise changed")`; update the file comment (stock host rewrote to `ESC[K`, measured 2026-10-19; the bundled host passes through, measured 2026-10-26; BCE still proven on the terminal side).

- [ ] **Step 3: VT-018.** Title: `"Windows: the bundled console host passes trailing coloured spaces through unchanged (no EL rewrite) and every painted cell keeps its background (Claude Code diff rows)"`; tests reference the new name.

- [ ] **Step 4: Run**

Run: `cargo test -p noriba-pty --tests` and `cargo xtask qa lint`
Expected: all PASS (`conpty_bce` with the new guard), lint clean.

- [ ] **Step 5: Commit**

```bash
git add crates/noriba-pty/tests crates/noriba-pty/examples docs/qa/terminal-vt.toml
git commit -m "pty: run every real ConPTY test and example on the bundled host; BCE test proves pass-through (#124)"
```

### Task 5: GUI installs the host at startup; the real-shell tests use it

**Files:**
- Modify: `crates/noriba-gui/src/app/lifecycle/mod.rs` (Windows `App::new`, before `from_parts`), `crates/noriba-gui/tests/shell_integration_windows.rs` (`run_integrated_session`), `docs/qa/shell-integration.toml` (SHELL-015 title)

**Interfaces:**
- Consumes: `noriba_pty::conpty::{install, HOST_VERSION, ensure_for_tests}`.

- [ ] **Step 1: Call site.** Insert the block of spec §4.3 right after `let hook_dir = ...install_hook_files(...)`.

- [ ] **Step 2: Tests.** `run_integrated_session` starts with `noriba_pty::conpty::ensure_for_tests();`. SHELL-015 title: append `" through the bundled ConPTY host"` → `"...round-trips through the bundled ConPTY host"`.

- [ ] **Step 3: Run**

Run: `cargo test -p noriba-gui --test shell_integration_windows`, `cargo check-win`, `cargo check-mac`, `cargo xtask qa lint`
Expected: PASS / clean.

- [ ] **Step 4: Smoke the product.** `cargo run -p noriba-gui` from a Bash background (Ctrl+C is not needed): the log shows `ConPTY: bundled console host` and `%LOCALAPPDATA%\noriba\conpty\1.25.260930003\` holds both files; a PowerShell tab opens and echoes. Close it.

- [ ] **Step 5: Commit**

```bash
git add crates/noriba-gui/src/app/lifecycle/mod.rs crates/noriba-gui/tests/shell_integration_windows.rs docs/qa/shell-integration.toml
git commit -m "gui: install the bundled console host under LOCALAPPDATA before the first session (#124)"
```

### Task 6: DA1 reply

**Files:**
- Modify: `crates/noriba-terminal/src/terminal/vt/csi.rs`
- Test: `crates/noriba-terminal/src/terminal/tests/csi.rs`

- [ ] **Step 1: Write the failing tests** (next to the CPR tests):

```rust
#[test]
fn da1_request_gets_a_vt220_colour_reply() {
    let mut t = Terminal::new(80, 24);
    t.feed(b"\x1b[c");
    assert_eq!(t.drain_out(), b"\x1b[?62;22c".to_vec());
    t.feed(b"\x1b[0c");
    assert_eq!(t.drain_out(), b"\x1b[?62;22c".to_vec());
}

#[test]
fn da2_request_gets_no_reply() {
    let mut t = Terminal::new(80, 24);
    t.feed(b"\x1b[>c");
    assert!(t.drain_out().is_empty());
}
```

- [ ] **Step 2: Run to verify they fail**

Run: `cargo test -p noriba-terminal da1_request_gets_a_vt220_colour_reply`
Expected: FAIL (empty response).

- [ ] **Step 3: Implement** in `handle_csi`: an arm `b'c' if plain && Self::param_or_default(params, 0, 0) == 0 => self.push_response(b"\x1b[?62;22c"),` with a one-line comment (DA1; the bundled ConPTY host asks at startup).

- [ ] **Step 4: Run** `cargo test -p noriba-terminal` → PASS; `cargo check-mac` clean.

- [ ] **Step 5: Commit**

```bash
git add crates/noriba-terminal/src/terminal/vt/csi.rs crates/noriba-terminal/src/terminal/tests/csi.rs
git commit -m "terminal: answer DA1 with VT220 and ANSI colour (#124)"
```

### Task 7: QA rows, README, history, version

**Files:**
- Modify: `docs/qa/terminal-vt.toml` (VT-019, VT-020, VT-021), `docs/qa/attention.toml` (ATTN-012), `README.md`, `README.ja.md`, `docs/history.md`, `crates/noriba-gui/Cargo.toml`, `crates/noriba-messaging/Cargo.toml`, `crates/noriba-viewer/Cargo.toml`, `Cargo.lock`

- [ ] **Step 1: QA rows** per spec §4.6. VT-019 tests: the four `conpty_sideload` write/load tests; VT-020: the round-trip test; VT-021: the two DA1 tests (`noriba-terminal[lib]::terminal::tests::csi::da1_request_gets_a_vt220_colour_reply`, `...::da2_request_gets_no_reply`), `os = ["windows", "macos"]`. ATTN-012 manual as in the spec.

- [ ] **Step 2: README.** Under `## License` (en) / `## ライセンス` (ja) add one paragraph: Windows builds embed the Windows Terminal console host (`conpty.dll`, `OpenConsole.exe`, MIT, `crates/noriba-pty/conpty/LICENSE`); it is written to `%LOCALAPPDATA%\noriba\conpty\<version>\` on start.

- [ ] **Step 3: History.** New `## v0.5.23 bundled ConPTY console host (issue #124) (2026-10-26)` section after v0.5.22 in the v0.5.12 style: background (probe, measured drop), cause (conhost `ActionOscDispatch`), design (embed, LOCALAPPDATA, pre-load), behaviour differences (§5, VT-018), arm64 untested, Gate records to be filled by Task 8.

- [ ] **Step 4: Version** `0.5.23` in the three `Cargo.toml`; `cargo check-win` refreshes `Cargo.lock`. `CLAUDE.md` "Currently at" line → v0.5.23 with a short clause.

- [ ] **Step 5: Run** `cargo xtask qa lint` → clean.

- [ ] **Step 6: Commit**

```bash
git add docs/qa/terminal-vt.toml docs/qa/attention.toml README.md README.ja.md docs/history.md CLAUDE.md crates/noriba-gui/Cargo.toml crates/noriba-messaging/Cargo.toml crates/noriba-viewer/Cargo.toml Cargo.lock
git commit -m "docs(qa,readme,history): record the bundled console host and bump to v0.5.23 (#124)"
```

### Task 8: Gate 1 (both OSes) and Gate 2

- [ ] **Step 1:** Check free space on `C:` (the v0.5.17 lesson), then Windows: `cargo xtask qa run --record v0.5.23` (clean tree) → 0 failures; commit the record.
- [ ] **Step 2:** macOS Gate 1 through `noriba-cli msg` to the Mac terminal (as v0.5.22): `cargo xtask qa run --record v0.5.23` → commit the record; `cargo xtask qa merge v0.5.23`, `qa status v0.5.23` → 0 problems.
- [ ] **Step 3:** Gate 2: whole-branch review by a fresh reviewer (`superpowers:requesting-code-review`), record under `docs/superpowers/reviews/2026-10-26-noriba-v0.5.23-bundled-conpty-review.md`, fix blocking / should-fix items, re-run Gate 1 if code changed.
- [ ] **Step 4:** Fill the Gate records into `docs/history.md`; commit. Then stop: merge / tag / push wait for 洋一郎さん.
