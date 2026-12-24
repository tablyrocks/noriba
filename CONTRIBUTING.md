# Contributing to noriba

Welcome to **noriba**! We are delighted that you are interested in contributing.

> [!IMPORTANT]
> **Pull requests are not accepted at present.** For now, only the maintainers can open a pull request in this repository. Bug reports and requests are welcome as [issues](https://github.com/tablyrocks/noriba/issues). We plan to accept pull requests later, and this guide is kept ready for that day; until then, use it to build, test and understand the code. For a security problem, follow [`SECURITY.md`](SECURITY.md) instead of opening an issue.

noriba is a fast, native terminal emulator for Windows and macOS built with Rust (`windows-rs` / Direct2D on Windows, `objc2` / AppKit / Metal on macOS). Group your terminals into projects, see every session at a glance, read Markdown, PDF, and source files right next to the terminal, and let terminals message each other across your local network.

---

## 1. Philosophy & Engineering Approach

noriba is engineered around three pillars:

1. **High Performance**: Native rendering pipelines (Direct2D / DirectComposition on Windows, Metal on Apple Silicon), sub-millisecond input response, and low memory overhead.
2. **Zero Accidental Breakage**: Rigorous regression prevention through cross-platform automated quality assurance, subsystem behavioral invariants, and a Dual-Gate release process.
3. **Human–AI Pair Programming**: Development on noriba is built upon close collaboration between human software engineers and autonomous AI coding agents (such as Claude Code and Google Antigravity CLI). Both humans and AI agents follow the same architectural specifications, file structure rules, and quality gates.

Whether you are writing code by hand or collaborating with an AI pair-programmer, our workflow ensures that all contributions maintain the highest standards of safety, maintainability, and architectural consistency.

---

## 2. Prerequisites & Toolchain Setup

### Rust Toolchain
- **Rust 1.98.1** (Edition 2024, resolver 3): Pinned in [`rust-toolchain.toml`](rust-toolchain.toml) in accordance with [ADR 0002](docs/adr/0002-msrv-pin-removed-toolchain-file-adopted.md). `rustup` will automatically select this version when working inside the repository.
- Ensure the required cross-compilation targets are installed so you can run cross-target checks locally:
  ```powershell
  rustup target add x86_64-pc-windows-msvc
  rustup target add aarch64-apple-darwin
  ```

### Platform Requirements
- **Windows**:
  - Windows 10 (version 22H2 or later) or Windows 11.
  - Visual Studio 2022 C++ Build Tools (MSVC toolchain: `x86_64-pc-windows-msvc`).
  - WebView2 Runtime (installed by default on modern Windows).
  - Pinned `windows` crate `=0.62.2` (do not upgrade without coordinated testing).
- **macOS**:
  - Apple Silicon (`aarch64-apple-darwin`).
  - macOS 14 (Sonoma) or later recommended.
  - Xcode Command Line Tools (`xcode-select --install`).

---

## 3. Quickstart & Running

### Launch the Native Terminal
Run the main terminal application:
```powershell
cargo run -p noriba-gui
```

You can optionally specify a custom shell or launch WSL on Windows:
```powershell
cargo run -p noriba-gui -- --shell wsl
# Or launch a specific WSL distribution:
cargo run -p noriba-gui -- --shell wsl -d Ubuntu
```

### Run the Design System & Gallery
Inspect UI primitives, widgets, color palettes, and typography in isolation:
```powershell
cargo run -p noriba-gallery
```

---

## 4. Daily Development Commands

Always run these commands before submitting changes:

| Command | Purpose |
| :--- | :--- |
| `cargo test --workspace` | Run all workspace unit and integration tests across pure Rust and host platform crates. |
| `cargo test -p <crate>` | Run tests for a specific crate (e.g., `cargo test -p noriba-terminal`). |
| `cargo clippy --workspace --all-targets -- -D warnings` | Workspace-wide Clippy lint check with warnings treated as errors. |
| `cargo fmt --all --check` | Verify code formatting against Rust formatting conventions. |
| `cargo check-win` | Type-check and lint for Windows (`x86_64-pc-windows-msvc`) with Clippy `-D warnings` (runs on Windows and macOS). |
| `cargo check-mac` | Type-check and lint for macOS (`aarch64-apple-darwin`) with Clippy `-D warnings` (runs on Windows and macOS). |
| `cargo xtask qa lint` | Validate syntax, schemas, and test proofs across all QA manifests in [`docs/qa/`](docs/qa/). |
| `cargo xtask notices [--check]` | Write or check `THIRD-PARTY-NOTICES.md` (needs cargo-about 0.9.3). |

### Known Test Problems

A few tests can fail, or the run can be heavy, on a correct tree. If one of these stops you and your change does not touch that area, run the test binary again on its own, and name the test and its issue in your pull request. A failure outside this list is treated as real.

| Where | What happens | What to do | Issue |
| :--- | :--- | :--- | :--- |
| Windows, `noriba-render` | `d2d::glyph_cache::tests::cached_glyph_matches_direct_draw_text` fails every time on some machines. One case went away after a reboot that followed a GPU driver update; on another machine the cause is not known. | Reboot if the GPU driver was updated. If it still fails, name it in the pull request. | [#234](https://github.com/tablyrocks/noriba/issues/234), [#320](https://github.com/tablyrocks/noriba/issues/320) |
| Windows, `noriba-gui` | One `downloads::*` test of the `browser_windows` binary sometimes times out after 30 seconds; which test changes between runs. In a full `cargo test --workspace` run the binary once did not finish for hours. | Run `cargo test -p noriba-gui --test browser_windows` on its own. If it runs far longer than a few minutes, stop it and run it again. | [#282](https://github.com/tablyrocks/noriba/issues/282), [#389](https://github.com/tablyrocks/noriba/issues/389) |
| Windows, `noriba-gui` | `cargo test -p noriba-gui --lib` peaks at about 13 GB of memory (measured on Windows). On a 32 GB PC that left about 1 GB free, and tests with a time limit failed. | Close other heavy programs before a full run, or run the tests of the modules you changed with a filter. | [#377](https://github.com/tablyrocks/noriba/issues/377), [#381](https://github.com/tablyrocks/noriba/issues/381) |
| macOS on Wi-Fi, `noriba-gui` | `a_message_sent_by_one_host_reaches_the_joined_terminal_of_another_over_mdns_and_tcp` in the `messaging_loopback` binary fails in some runs on some networks. | Run `cargo test -p noriba-gui --test messaging_loopback` again. | [#132](https://github.com/tablyrocks/noriba/issues/132) |
| Windows under load, `noriba-gui` | The save-thread debounce tests in `state::persist` (`save_thread_writes_after_debounce` and its neighbours) failed once while other cargo jobs were running. | Run them again without other jobs. | [#293](https://github.com/tablyrocks/noriba/issues/293) |

---

## 5. Development Workflow (The Noriba Way)

To maintain stability across 16 subsystems and dual operating systems, noriba follows a disciplined four-step development lifecycle:

### Step 1: Spec & Plan First
For non-trivial or architectural changes:
1. **Design Spec**: Draft a design document in [`docs/superpowers/specs/`](docs/superpowers/specs/) detailing user stories, subsystem boundaries, data models, error handling, and cross-platform implications.
2. **Implementation Plan**: Break down the feature into testable, bite-sized tasks in [`docs/superpowers/plans/`](docs/superpowers/plans/).
3. **Architecture Decision Records (ADRs)**: If making foundational architectural choices (e.g., adopting or retiring dependencies, IPC protocols), record an ADR in [`docs/adr/`](docs/adr/).

> [!NOTE]
> Minor bug fixes or bounded single-file improvements do not need a full design spec, but still require rigorous unit tests and QA manifest updates.

### Step 2: Implementation & TDD
- **File Size Guideline (~1,000 lines)**: Keep source files under ~1,000 lines ([#77](https://github.com/tablyrocks/noriba/issues/77)). When a file approaches or exceeds ~1,000 lines, decompose it behavior-neutrally into focused child modules while keeping public interfaces unchanged.
- **Hermetic Testing**: Tests must be completely isolated and reproducible:
  - Never write to or mutate real host user profiles (e.g., `%APPDATA%`, `~/Library/Application Support`). Use temporary directories (`tempfile::TempDir`).
  - When spawning PowerShell helper processes, pass `-NoProfile -NonInteractive -ExecutionPolicy Bypass` and configure `SaveNothing`.
  - Use `FakePty` for terminal emulation testing rather than spawning external processes.
- **English Convention**: All code comments, Git commit messages (strictly single-line), and GitHub PR descriptions must be in English.

### Step 3: QA Manifest Updates
Every user-visible or architectural feature is tracked in a manifest under [`docs/qa/`](docs/qa/) (e.g., `gui.toml`, `viewer.toml`, `terminal.toml`):
- **Rule of Proof**: For every item with `verification = "auto"`, every single claim in the item's title must be directly and thoroughly validated by the test referenced in `proof`. If automated tests only cover a subset of the functionality, split the item or classify the untested portion as `manual`.
- **Validation**: Always run `cargo xtask qa lint` to verify manifest syntax, valid categories, and proof references.

### Step 4: Dual-Gate Verification
Before any release or branch merge:
- **Gate 1 (Automated Test Matrix)**: All automated tests (~3,500+ tests across pure Rust and platform-specific targets) must pass cleanly with 0 failures on both Windows and macOS (`cargo xtask qa run`).
- **Gate 2 (Whole-Branch Review)**: Perform a holistic code review covering architectural invariants, memory safety, UI responsiveness, and document the verdict under [`docs/superpowers/reviews/`](docs/superpowers/reviews/).
- **Release History**: Record version milestones, features, fixes, and decisions in [`docs/history.md`](docs/history.md).

---

## 6. Authoritative Rules & Architecture Reference

Before designing features or changing subsystem behavior, consult the modular rules located in [`.agents/rules/`](.agents/rules/):

| Rule Document | What It Covers |
| :--- | :--- |
| [`.agents/rules/process.md`](.agents/rules/process.md) | Full development lifecycle, Spec & Plan methodology, QA manifest syntax, Dual-Gate release process, and release documentation. |
| [`.agents/rules/architecture.md`](.agents/rules/architecture.md) | 10 product crates hierarchy, downward-only dependencies, pure-Rust crate isolation, UI thread non-blocking model (`WakeFn` / `WM_NORIBA_WAKE`), Geometry Single Source of Truth, and ~1,000-line decomposition guideline. |
| [`.agents/rules/cross-platform.md`](.agents/rules/cross-platform.md) | Windows and macOS target details, pinned toolchains, prohibition on `cfg`-gating enum variants, hermetic testing constraints, and platform test seams (`Window::create_test`, `MacHarness`). |
| [`.agents/rules/invariants.md`](.agents/rules/invariants.md) | Subsystem behavioral invariants across Terminal/VT, PTY & shell launch, Render pipeline (Phase A/B), Input router (Ctrl+Shift vs Cmd 1:1 scheme), Modal dialogs & sheets, AppKit hosting, File viewer IPC, Viewer navigation & PDF handling, Sidebar & notifications, Themes & WCAG contrast, Remote terminals & messaging bus. |

---

## 7. Submitting a Pull Request

> [!IMPORTANT]
> Pull requests are not accepted at present (see the note at the top of this guide). Please open an [issue](https://github.com/tablyrocks/noriba/issues) instead. The checklist below is what a pull request will have to meet once they are accepted.

When you are ready to submit a contribution, please verify that your branch complies with this checklist:

- [ ] **Cross-Platform Type Checking**: Both `cargo check-win` and `cargo check-mac` pass cleanly with zero warnings (`-D warnings`).
- [ ] **Automated Tests**: `cargo test --workspace` passes with 0 failures, or every failure is one of the [known test problems](#known-test-problems) and is named in the pull request.
- [ ] **Formatting & Linting**: `cargo clippy --workspace --all-targets -- -D warnings` and `cargo fmt --all --check` pass without errors.
- [ ] **QA Manifests**: All affected manifests in [`docs/qa/`](docs/qa/) are updated with accurate proofs, and `cargo xtask qa lint` passes.
- [ ] **File Size Limit**: All modified or newly created files adhere to the ~1,000-line guideline ([#77](https://github.com/tablyrocks/noriba/issues/77)).
- [ ] **Single-Line English Commits**: Commit messages follow the conventional commit format in single-line English (e.g., `feat(terminal): support bracketed paste mode`).
- [ ] **PR Title & Description**: The pull request title and description are written clearly in English, referencing any relevant issues or specs.

Found a security problem? Do not open an issue or a pull request for it: report it privately as [`SECURITY.md`](SECURITY.md) says.

Thank you for contributing to noriba! Happy coding! 🚀
