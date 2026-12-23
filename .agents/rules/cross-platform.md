# Cross-Platform & Compilation Rules

## Target Operating Systems

- **Primary Platforms**:
  - Windows 10 22H2 / Windows 11 (`x86_64-pc-windows-msvc`). MSVC C++ Build Tools required.
  - macOS on Apple Silicon (`aarch64-apple-darwin`). Xcode Command Line Tools required.
- **`noriba-gui` Scope**:
  - `noriba-gui` builds exclusively for Windows and macOS (`crates/noriba-gui/src/app` is gated with `#[cfg(any(windows, macos))]`).
  - Other platforms compile only the pure-Rust domain and utility crates (`noriba-terminal`, `noriba-input`, `noriba-config`, `noriba-dirs`, `noriba-viewer`, `noriba-messaging`).

---

## Toolchain & Dependency Pinning

- **Rust Toolchain**:
  - Pinned strictly to **1.98.1** via `rust-toolchain.toml` (ADR 0002).
  - Uses Rust Edition **2024** and Cargo feature resolver `resolver = "3"`.
  - There is no separate MSRV policy; toolchain updates follow the structured bump policy documented in `docs/superpowers/specs/2026-09-11-noriba-msrv-migration-decision.md` §3–7.
- **Windows Crate**:
  - `windows` crate is pinned to `=0.62.2` (ADR 0002).
  - Any future version bump requires rigorous regression testing of Japanese IME input across ATOK, MS-IME, and Google IME.
- **Windows SDK (MSIX only, #399, ADR 0044)**:
  - `cargo xtask bundle` on Windows uses `makeappx` / `signtool` from the newest installed Windows SDK (`bin\10.*\x64`). A normal build, `cargo check-win` and the tests never need it.
- **License tools (Gate 1 and `cargo xtask notices` only, #363, ADR 0047)**:
  - `cargo install --locked cargo-about@0.9.3 --features cli` (the version is pinned: another one may write different bytes; the binary needs the `cli` feature).
  - `cargo install --locked cargo-deny`.
  - A normal build and the tests never need them.
- **Secret scanner (Gate 1 only, #364, ADR 0049)**:
  - Windows: `winget install Gitleaks.Gitleaks`. macOS: `brew install gitleaks`.
  - The version is not pinned; the gate log records it. A normal build and the tests never need it.

---

## Cross-Platform Verification Gates

Every pull request and commit must maintain cross-platform compilability. Neither target may be broken:

- **`cargo check-mac`**:
  - Type-checks the `aarch64-apple-darwin` target from any host OS (utilizing the pinned macOS target installed via rustup).
  - Verifies that macOS platform layers, Metal shaders, and AppKit integrations compile without syntax or type errors.
- **`cargo check-win`**:
  - Cargo alias defined in `.cargo/config.toml` that runs Clippy against the pinned `x86_64-pc-windows-msvc` target with `-D warnings`.
  - Ensures clean compilation and strict lint adherence for Windows platform code.
  - *Note*: While `cargo check-win` validates types and lints from any host, Windows *runtime* behavior (input event handling, IME composition, Direct2D rendering) requires verification on a Windows host prior to merge.
- **Shipped-build lint**: `cargo check-win` / `cargo check-mac` use `--all-targets`, which turns on `noriba-gui`'s self dev-dependency feature `test-support` and hides warnings of the shipped build (dead code behind the feature). Also run `cargo clippy -p noriba-gui --lib -- -D warnings` and `cargo clippy -p noriba-gui --lib --target aarch64-apple-darwin -- -D warnings` (found in #375, Task 7).

---

## Conditional Compilation Guidelines

1. **Gate at the Highest Module Level**:
   - Apply `#[cfg(target_os = "windows")]` or `#[cfg(target_os = "macos")]` at the module boundary rather than peppering individual functions or expressions with conditional compilation attributes.
2. **Never Silence Cross-Target Warnings with Dead Code Allowances**:
   - Do **NOT** silence unused code warnings between targets by slapping `#[allow(dead_code)]` onto items. If code is platform-specific, gate the entire module or item with proper `cfg` attributes.
3. **Never CFG-Gate Enum Variants**:
   - Enum variants must remain identical across all compilation targets.
   - Determine platform availability at runtime rather than compile time (for example, `ShellChoice::is_available()`). This ensures uniform serialization, state persistence, and cross-platform IPC compatibility.
4. **Test Target Gating Awareness**:
   - Test references and helper suites must not invoke symbols from test files gated `#![cfg(target_os = "windows")]` at their file root unless running under the appropriate target.

---

## Hermetic Testing Conventions

Tests must be fully isolated, deterministic, and sandboxed from user environments:

### 1. Shell Isolation & Environment Cleansing
- Any test spawning a real shell backend must launch PowerShell with:
  ```powershell
  -NoProfile -Command "$ErrorActionPreference = 'Stop'; Set-PSReadLineOption -HistorySaveStyle SaveNothing; ..."
  ```
- Or point to a temporary, isolated `$env:HOME` / `ZDOTDIR` on POSIX environments.
- **Never touch real user configuration directories**: Tests must never read from or write to actual `%APPDATA%`, `%LOCALAPPDATA%`, or `~/Library`.
- **Real ConPTY tests run on the bundled console host**: every test or example that calls `NativePty::spawn` on Windows calls `noriba_pty::conpty::ensure_for_tests()` first (it installs the host once per process under `%TEMP%\noriba-conpty-tests\<version>\`, never `%LOCALAPPDATA%`, and panics unless the bundled host is active). A spawn before that call silently uses the inbox conhost and is not what the product runs.

### 2. Binary Execution Restrictions
- **Never launch the installed or target `noriba` binary directly** from tests on Windows.
- Tests run strictly in-process. When multiple physical processes are required (e.g. single instance validation or crash signal handling), the test binary re-executes itself with an explicit role flag in its environment (`tests/single_instance.rs`, `tests/crash_signal_unix.rs`).
- Always inspect test scripts before executing them.

### 3. PTY Abstraction & Unit Testing
- The `Pty` trait abstracts terminal pseudo-terminals:
  - `NativePty`: Backed by ConPTY (Windows) or openpty (macOS).
  - `FakePty`: In-memory implementation. **Prefer `FakePty` for unit tests** to achieve instant, deterministic execution without operating system process overhead.

### 4. Platform Test Seams
- Windows test windows (`Window::create_test`, used by `App::new_test_app`) feature an in-memory clipboard and deterministic invalidation / `post_quit` counters. Production windows never employ these test seams.
- Test windows (`create_test*`, `headless`) never interact with the Windows Registry, `%LOCALAPPDATA%`, or OS notification daemons.
- macOS AppKit tests live under `crates/noriba-gui/tests/macos_events/` (`harness = false`, executed on the main thread via `MacHarness`).
- Test seams are marked `#[doc(hidden)]` and remain completely inert unless explicitly invoked by test configurations.
- `noriba_pty::conpty::ensure_for_tests()` is the console-host seam (v0.5.23): production uses `install` with the `%LOCALAPPDATA%` directory from `App::new` only.

### 5. Live Checks Beside an Installed noriba
- A debug build started with `NORIBA_DEV_PROFILE=<absolute folder>` keeps its config (`<folder>/config/noriba`), its local data (`<folder>/local`: ConPTY host, WebView2 profiles, shell integration hooks) and its crash reports under that folder. It also names its passcodes apart (`noriba-dev/passcode/<uuid>` on Windows, keychain service `noriba-dev` on macOS). A release build ignores the variable.
- The notification AUMID and its icon stay shared, because every noriba of the user registers the same ones. A debug build is a separate single instance by its executable path.
- Use it for a manual check of a branch build on a PC whose installed noriba is in use, instead of the user's real profile.
