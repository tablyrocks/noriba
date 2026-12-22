# Third-Party Notices and the noriba-dirs Crate Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use noriba-subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Replace `dirs` with a new `noriba-dirs` crate so every dependency passes an exception-free license allow-list, generate `THIRD-PARTY-NOTICES.md` with cargo-about plus a hand-kept asset list, check both in a new `licenses` QA gate, and ship `LICENSE` / `NOTICE` / `THIRD-PARTY-NOTICES.md` in the MSIX and the `.app`.

**Architecture:** `noriba-dirs` is a new bottom crate that alone calls the OS for per-user folders (Windows Known Folders through `windows` =0.62.2; macOS from `std::env::home_dir()`), returning the same values as `dirs` 6.0 except that empty / relative paths become `None`. `deny.toml` (cargo-deny, `[licenses]` only, no `exceptions`) checks the whole workspace; `cargo xtask notices` runs a version-pinned cargo-about over `noriba-gui` and appends `xtask/notices/assets.toml`, whose entries have their own allow-list. The `licenses` gate and `cargo xtask bundle` reuse the same in-process freshness check.

**Tech Stack:** Rust 1.98.1, `windows` =0.62.2 (`Win32_UI_Shell`, `Win32_System_Com`), cargo-deny ≥ 0.22.3, cargo-about 0.9.3 (pinned), `toml` / `serde` in xtask.

**Spec:** [`docs/superpowers/specs/2026-12-22-noriba-issue363-third-party-notices-design.md`](../specs/2026-12-22-noriba-issue363-third-party-notices-design.md)

**Security Review:** Required (Areas: per-user folder resolution: config, local data, home, downloads). Audit criteria (spec §4):
1. Windows uses `FOLDERID_RoamingAppData` / `FOLDERID_LocalAppData` / `FOLDERID_Profile` / `FOLDERID_Downloads` with `KNOWN_FOLDER_FLAG(0)` and no token; macOS builds `$HOME` (then `getpwuid_r`) + `Library/Application Support` / `Downloads`.
2. A successful `SHGetKnownFolderPath` result is freed exactly once with `CoTaskMemFree` after it is copied; a failure returns `None` without panicking.
3. Empty and relative paths become `None` (a deliberate difference from `dirs`).
4. `NORIBA_DEV_PROFILE` handling in `noriba-config/src/paths.rs` is unchanged.
5. `unsafe` exists only in `noriba-dirs`'s Windows module, each block with a `SAFETY:` comment.

## Global Constraints
- Target platforms: Windows 10/11 (`x86_64-pc-windows-msvc`) and macOS Apple Silicon (`aarch64-apple-darwin`).
- Single-line English commit messages ending in `(#363)`; English comments; keep every existing comment unless it names `dirs`, which is reworded to `noriba_dirs`.
- Source file size limit: ~1,000 lines (#77). `xtask/src/run.rs` is 863 lines: put the gate body in a new module, not in `run.rs`.
- `cargo check-win`, `cargo check-mac`, `cargo clippy -p noriba-gui --lib -- -D warnings`, `cargo fmt --all --check` and `cargo xtask qa lint` must pass with zero warnings.
- Hermetic tests: no test writes to a real user folder; folder tests only read and compare.
- Never add a license `exceptions` entry or widen an allow-list without asking Yoichiro (spec §5.4). If the WebView2 SDK terms or any Mermaid-bundled package falls outside the asset allow-list, stop and report `Status: BLOCKED`.
- Stage files by explicit path (never `git add -A`).

---

## Phase 1: noriba-dirs

### Task 1: Create the `noriba-dirs` crate

**Files:**
- Create: `crates/noriba-dirs/Cargo.toml`, `crates/noriba-dirs/src/lib.rs`, `crates/noriba-dirs/src/windows.rs`, `crates/noriba-dirs/src/home.rs`
- Modify: root `Cargo.toml` (`members`, `[workspace.dependencies]` gains `noriba-dirs = { path = "crates/noriba-dirs" }`; `dirs` stays until Task 2)

**Interfaces:**
- Produces:
  ```rust
  pub fn config_dir() -> Option<PathBuf>;      // Win: FOLDERID_RoamingAppData; mac: <home>/Library/Application Support
  pub fn data_local_dir() -> Option<PathBuf>;  // Win: FOLDERID_LocalAppData;   mac: <home>/Library/Application Support
  pub fn home_dir() -> Option<PathBuf>;        // Win: FOLDERID_Profile;        mac: std::env::home_dir()
  pub fn download_dir() -> Option<PathBuf>;    // Win: FOLDERID_Downloads;      mac: <home>/Downloads
  pub fn absolute(path: PathBuf) -> Option<PathBuf>;                 // Some only for a non-empty absolute path
  pub fn under_home(home: Option<PathBuf>, rel: &str) -> Option<PathBuf>; // absolute(home)?.join(rel)
  ```
  `home.rs` (`#[cfg(not(target_os = "windows"))]`) implements the four with `std::env::home_dir()` and `under_home`; `windows.rs` (`#[cfg(target_os = "windows")]`) with `known_folder(&GUID)`. `lib.rs` re-exports through `use imp::*` style private modules.

- [x] **Step 1: Write failing tests** in `lib.rs` (`#[cfg(test)] mod tests`):
  - `absolute` keeps `C:\x` / `/x` (per OS, use `std::env::temp_dir()` as a known absolute path), rejects `PathBuf::new()` and `PathBuf::from("rel")`.
  - `under_home(Some(abs), "Library/Application Support") == abs.join(...)`; `under_home(None, ..) == None`; `under_home(Some("rel".into()), ..) == None`.
  - `#[cfg(target_os = "windows")]` (moved from `noriba-config/src/paths.rs:111` and `noriba-gui/src/shell_integration/mod.rs:361`): `config_dir() == Some(%APPDATA%)`, `data_local_dir() == Some(%LOCALAPPDATA%)`, `home_dir() == Some(%USERPROFILE%)`, each compared only when the variable is set; `download_dir()` is `Some` and absolute.
  - `#[cfg(target_os = "macos")]`: with `HOME` set and absolute, `config_dir()` and `data_local_dir()` equal `$HOME/Library/Application Support`, `download_dir()` equals `$HOME/Downloads`, `home_dir()` equals `$HOME`. Read `HOME`; never set it (tests run in parallel).
- [x] **Step 2: Run** `cargo test -p noriba-dirs` and confirm it fails to compile (functions missing).
- [x] **Step 3: Implement.** `Cargo.toml`: `edition.workspace`, `license.workspace`, no dependencies except
  ```toml
  [target.'cfg(target_os = "windows")'.dependencies]
  windows = { workspace = true, features = ["Win32_UI_Shell", "Win32_System_Com"] }
  ```
  `windows.rs`:
  ```rust
  use std::ffi::OsString;
  use std::os::windows::ffi::OsStringExt;
  use std::path::PathBuf;
  use windows::Win32::System::Com::CoTaskMemFree;
  use windows::Win32::UI::Shell::{
      FOLDERID_Downloads, FOLDERID_LocalAppData, FOLDERID_Profile, FOLDERID_RoamingAppData,
      KNOWN_FOLDER_FLAG, SHGetKnownFolderPath,
  };
  use windows::core::GUID;

  /// The path of a Known Folder, as `dirs-sys` 0.5 asks for it (no flags, no token).
  fn known_folder(id: &GUID) -> Option<PathBuf> {
      // SAFETY: `id` is a valid GUID reference; on failure the wrapper returns Err and exposes no pointer.
      let path = unsafe { SHGetKnownFolderPath(id, KNOWN_FOLDER_FLAG(0), None) }.ok()?;
      // SAFETY: on success `path` is a NUL-terminated UTF-16 string owned by us until freed below.
      let wide = unsafe { path.as_wide() }.to_vec();
      // SAFETY: the shell allocated `path` with CoTaskMemAlloc; it is freed exactly once, after the copy.
      unsafe { CoTaskMemFree(Some(path.0 as *const core::ffi::c_void)) };
      crate::absolute(PathBuf::from(OsString::from_wide(&wide)))
  }

  pub fn config_dir() -> Option<PathBuf> { known_folder(&FOLDERID_RoamingAppData) }
  pub fn data_local_dir() -> Option<PathBuf> { known_folder(&FOLDERID_LocalAppData) }
  pub fn home_dir() -> Option<PathBuf> { known_folder(&FOLDERID_Profile) }
  pub fn download_dir() -> Option<PathBuf> { known_folder(&FOLDERID_Downloads) }
  ```
  `home.rs`: `fn home() -> Option<PathBuf> { std::env::home_dir().and_then(crate::absolute) }` and the three `under_home(home(), …)` functions plus `home_dir() = home()`. Module docs name ADR 0046 and say values match `dirs` 6.0 except empty / relative paths.
- [x] **Step 4: Verify** `cargo test -p noriba-dirs`, `cargo check-win`, `cargo check-mac`, `cargo fmt --all --check`.
- [x] **Step 5: Commit and create the draft PR.**
  Commit: `feat(dirs): add the noriba-dirs crate for per-user folders without the dirs crate (#363)`
  Push: `git push -u origin feature/issue-363-third-party-notices`
  Draft PR: `gh pr create --draft --title "Tooling: license allow-list, third-party notices and the noriba-dirs crate" --body-file <file>`; body starts with `Closes #363. Part of #361.`

### Task 2: Replace `dirs` everywhere and drop it

**Files:**
- Modify: root `Cargo.toml` (remove `dirs = "6"`), `crates/noriba-config/Cargo.toml`, `crates/noriba-gui/Cargo.toml`, `xtask/Cargo.toml` (swap `dirs` for `noriba-dirs = { workspace = true }`)
- Modify: `crates/noriba-config/src/paths.rs` (34, 46; delete the test at 106-115, now in `noriba-dirs`)
- Modify: `crates/noriba-gui/src/app/lifecycle/mod.rs:407`, `src/widget_tree/build.rs:93` and comment 343, `src/app/mod.rs:374` comment, `src/platform/windows/os_notify.rs:187`, `src/platform/windows/browser/downloads.rs:63`, `src/platform/macos/browser/download.rs:108`, `src/shell_integration/mod.rs` (delete the test at 357-365)
- Modify: `xtask/src/pixel.rs:70`, `xtask/src/screenshot/mod.rs:223, 349`

**Interfaces:**
- Consumes: Task 1's four functions (`noriba_dirs::config_dir` etc., same signatures as `dirs`).

- [x] **Step 1: Record the old values.** Before editing, in a scratch crate outside the repo (or a throwaway `examples/compare.rs` that is never committed) print `dirs::{config_dir,data_local_dir,home_dir,download_dir}()` and `noriba_dirs::…()` on this OS and confirm they are equal. Put the printed pairs (with the user name replaced by `<user>`) in the task report for the PR. The macOS pair is checked in Task 10.
- [x] **Step 2: Replace** every `dirs::` call with `noriba_dirs::` and reword the comments that name `dirs::` (no other comment changes). `os_notify.rs` keeps calling the raw `data_local_dir` (no dev-profile routing; spec §5.2).
- [x] **Step 3: Verify** `git grep -n "dirs::" -- crates xtask` prints nothing; `cargo tree -i dirs --target all` and `cargo tree -i option-ext --target all` report no match; `cargo test -p noriba-config -p noriba-dirs -p xtask`; `cargo test -p noriba-gui --lib`; `cargo check-win`; `cargo check-mac`; `cargo clippy -p noriba-gui --lib -- -D warnings`; `cargo fmt --all --check`.
- [x] **Step 4: Commit, push, post the review verdict to the PR.**
  Commit: `refactor: resolve per-user folders through noriba-dirs and drop the dirs dependency (#363)`

---

## Phase 2: License policy and notices

### Task 3: `deny.toml` and `publish = false`

**Files:**
- Create: `deny.toml`
- Modify: root `Cargo.toml` (`[workspace.package] publish = false`), each product crate's `Cargo.toml` (`publish.workspace = true`; `xtask` already has `publish = false`)

- [x] **Step 1: Write** `deny.toml`:
  ```toml
  # License policy of noriba (#363, ADR 0047): only licenses compatible with Apache-2.0, and no exceptions.
  [graph]
  targets = ["x86_64-pc-windows-msvc", "aarch64-apple-darwin"]

  [licenses]
  allow = ["Apache-2.0", "MIT", "BSD-2-Clause", "BSD-3-Clause", "Zlib", "Unicode-3.0", "Unicode-DFS-2016", "CC0-1.0", "Unlicense"]
  confidence-threshold = 0.8
  ```
- [x] **Step 2: Run** `cargo deny check licenses`. Adjust `allow` until it passes with **no warnings**: add a license only if it is permissive and compatible with Apache-2.0 (report each addition in the task report); remove each one reported as `license-not-encountered`. Never add `exceptions`. A copyleft license (GPL, LGPL, MPL, EPL, …) means stop with `Status: BLOCKED`.
- [x] **Step 3: Verify** `cargo metadata --no-deps --format-version 1` shows `"publish": []` for every workspace package; `cargo check-win`; `cargo check-mac`.
- [x] **Step 4: Commit, push, post the verdict.**
  Commit: `chore: add an exception-free cargo-deny license allow-list and mark the workspace unpublished (#363)`

### Task 4: Asset list model and notices rendering (pure)

**Files:**
- Create: `xtask/src/notices/mod.rs` (public API), `xtask/src/notices/assets.rs` (model + validation), `xtask/src/notices/render.rs` (assembly)
- Modify: `xtask/src/lib.rs` (`pub mod notices;`)

**Interfaces:**
- Produces:
  ```rust
  pub struct AssetList { pub allow: Vec<String>, pub assets: Vec<Asset> }
  pub struct Asset {
      pub name: String, pub version: String, pub source: String, pub license: String, // SPDX (an `OR` expression names the chosen one in `chosen`)
      pub chosen: Option<String>, pub license_files: Vec<PathBuf>, // repo-relative
      pub ships_in: Vec<String>, // "windows", "macos"
      pub note: Option<String>,
  }
  pub fn parse_assets(text: &str) -> Result<AssetList, String>;
  pub fn validate_assets(list: &AssetList, root: &Path) -> Vec<String>; // problems; empty = ok
  pub fn render(crates_part: &str, list: &AssetList, root: &Path) -> Result<String, String>;
  ```
- [x] **Step 1: Write failing tests** (in `assets.rs` / `render.rs`, using `tempfile` roots):
  - parse a minimal TOML with `allow = [...]` and two `[[asset]]` tables; unknown keys are an error (`#[serde(deny_unknown_fields)]`).
  - `validate_assets` reports: a license (or `chosen`) not in `allow`; `chosen` set but not one of the `OR` alternatives; a missing license file; a duplicate `name`; an empty `ships_in` or a value other than `windows` / `macos`.
  - `render` output: starts with the crates part unchanged, then `## Bundled assets`, then one `### <name> <version>` section per asset in file order with source, license, the "Windows only" / "macOS only" mark when `ships_in` has one OS, and each license file's text in a fenced block; output uses `\n` only (CRLF in a license file is normalised) and ends with exactly one `\n`; the same input renders byte-identical twice.
- [x] **Step 2: Run** `cargo test -p xtask notices` and confirm failures.
- [x] **Step 3: Implement** with `serde` + `toml` (already xtask dependencies).
- [x] **Step 4: Verify** `cargo test -p xtask`, `cargo clippy -p xtask --all-targets -- -D warnings`, `cargo fmt --all --check`.
- [x] **Step 5: Commit, push, post the verdict.**
  Commit: `feat(xtask): model the bundled-asset list and render third-party notices (#363)`

### Task 5: cargo-about runner and `cargo xtask notices [--check]`

**Files:**
- Create: `about.toml`, `xtask/notices/about.hbs`, `xtask/src/notices/about.rs` (tool lookup, version check, generation)
- Modify: `xtask/src/notices/mod.rs`, `xtask/src/main.rs` (command and `USAGE`)

**Interfaces:**
- Consumes: Task 4.
- Produces:
  ```rust
  pub const CARGO_ABOUT_VERSION: &str = "0.9.3";
  pub fn check_about_version(version_output: &str) -> Result<(), String>; // pure; message names `cargo install --locked cargo-about@0.9.3 --features cli`
  pub fn generate(root: &Path) -> Result<String, String>;   // full notices text
  pub fn check_fresh(root: &Path) -> Result<(), String>;    // Err tells to run `cargo xtask notices` and commit
  pub fn write(root: &Path) -> Result<(), String>;          // writes THIRD-PARTY-NOTICES.md
  ```
- [x] **Step 1: Install the tool** on this PC: `cargo install --locked cargo-about@0.9.3 --features cli` (record `cargo about --version` in the report).
- [x] **Step 2: Write failing tests:** `check_about_version` accepts `cargo-about 0.9.3`, rejects `0.9.2` / `0.10.0` / garbage with the install hint; the "tool not found" error from the runner names both install commands; `check_fresh` compares bytes (pure helper `compare(expected, actual) -> Result<(), String>` tested with LF / CRLF and missing-file cases).
- [x] **Step 3: Implement.**
  - `about.toml`: `accepted` = the final `deny.toml` `allow` list (same order); `targets = ["x86_64-pc-windows-msvc", "aarch64-apple-darwin"]`; `ignore-dev-dependencies = true`; `ignore-build-dependencies = true`; `[private] ignore = true`.
  - `xtask/notices/about.hbs`: Markdown: a title `# Third-party notices`, one paragraph saying noriba itself is Apache-2.0 (see `LICENSE` / `NOTICE`) and that this file is generated by `cargo xtask notices`, then `## Rust crates` with, per license, the list of crates (name and version) and the license text in a fenced block.
  - `generate` runs `cargo about generate --locked --fail --manifest-path crates/noriba-gui/Cargo.toml xtask/notices/about.hbs` from `root` through `crate::exec` (as other gates do), after `cargo about --version` passes `check_about_version`, then `render(...)` with `xtask/notices/assets.toml`.
  - `main.rs`: `Some("notices") => notices::command(&repo_root(), &args[1..])` (`--check` → `check_fresh`, none → `write`, anything else → usage error); add the line to `USAGE`.
- [x] **Step 4: Verify** `cargo test -p xtask`, clippy, fmt. (The real run waits for Task 6's `assets.toml`.)
- [x] **Step 5: Commit, push, post the verdict.**
  Commit: `feat(xtask): add cargo xtask notices with a pinned cargo-about (#363)`

### Task 6: Fill the asset list and commit the notices

**Files:**
- Create: `xtask/notices/assets.toml`, `crates/noriba-viewer/assets/licenses/mermaid/<package>.txt` (one per bundled package), `crates/noriba-gui/assets/licenses/WebView2-SDK.txt`, `crates/noriba-config/src/LICENSE-SecLists.txt` (the MIT text copied from the header of `passcode_blocklist.txt`), `THIRD-PARTY-NOTICES.md` (generated)
- Modify: `.gitattributes` (`THIRD-PARTY-NOTICES.md text eol=lf`), `crates/noriba-viewer/assets/LICENSE-mermaid` only if a header line is needed (otherwise untouched)

- [x] **Step 1: Re-scan for bundled third-party files:** `git grep -n "include_bytes!\|include_str!"` and every `build.rs`; list anything third-party not in spec §5.4 in the report.
- [x] **Step 2: Mermaid.** Build the production dependency tree of `mermaid@11.17.2` in a scratch folder outside the repo (`npm install mermaid@11.17.2 --omit=dev --ignore-scripts`, then read each `node_modules/*/package.json` `license` and its LICENSE file). Keep the packages whose code is in `mermaid.min.js` (type-only packages such as `@types/*` are left out); for `dompurify` set `chosen = "Apache-2.0"`. Copy each license text to `crates/noriba-viewer/assets/licenses/mermaid/`. Any license outside the asset allow-list → `Status: BLOCKED`.
- [x] **Step 3: WebView2 SDK.** Find the SDK version `webview2-com-sys` 0.39.1 vendors (its `README.md` / `build.rs` / crate docs), fetch that `Microsoft.Web.WebView2` NuGet package's `LICENSE.txt` from nuget.org, and save it. If the terms are not a permissive BSD-style license allowing redistribution of the static loader, stop with `Status: BLOCKED` and quote the terms.
- [x] **Step 4: Write `assets.toml`.** `allow` holds only the licenses actually used by the assets (expected: `MIT`, `Apache-2.0`, `BSD-3-Clause`, `OFL-1.1`, `CC-BY-4.0`, `CC0-1.0`, plus the WebView2 SDK's SPDX or `LicenseRef-WebView2-SDK`). Entries, each with `ships_in`: the four fonts (license files from `crates/noriba-gallery/assets/licenses/`), pdf.js 6.4.299 and its cmaps, ICC profile, standard fonts and wasm decoders (license files already under `crates/noriba-viewer/assets/pdfjs/` and `LICENSE-pdfjs`), highlight.js 11.11.1, Mermaid 11.17.2 and each bundled package, the console host (`windows` only), the WebView2 loader (`windows` only), SecLists.
- [x] **Step 5: Generate** with `cargo xtask notices`, add the `.gitattributes` line, read the result (crate count, no noriba crate listed, every asset present), then `cargo xtask notices --check` passes.
- [x] **Step 6: Commit, push, post the verdict.**
  Commit: `docs: list the bundled third-party assets and commit the generated THIRD-PARTY-NOTICES.md (#363)`

### Task 7: The `licenses` QA gate

**Files:**
- Create: `xtask/src/licenses_gate.rs`
- Modify: `xtask/src/run.rs` (`GATES` becomes `[&str; 12]` with `"licenses"` after `"lint"`; call the gate), `xtask/src/lib.rs`

**Interfaces:**
- Consumes: Task 5 (`check_about_version`, `check_fresh`).
- Produces: `pub fn run_gate(root: &Path, cargo: &Path) -> (GateStatus, String)` — runs `cargo deny check licenses` (missing tool → `Fail` with `cargo install --locked cargo-deny`), then `notices::check_fresh` in-process; the `String` is the log.

- [x] **Step 1: Write failing tests:** `GATES` contains `licenses` and `--gates licenses` parses; a pure `combine(deny: Result<(), String>, fresh: Result<(), String>) -> (GateStatus, String)` passes only when both pass and keeps both messages in the log; existing run.rs tests that count gates still pass (e.g. `skipped.len() == GATES.len() - 1`).
- [x] **Step 2: Run** `cargo test -p xtask` and confirm failures.
- [x] **Step 3: Implement**; in `run.rs` call `licenses_gate::run_gate` when `cx.want("licenses")`, `cx.log("licenses", &log)`, insert the status.
- [x] **Step 4: Verify** `cargo xtask qa run --gates licenses` passes on this PC; `cargo test -p xtask`; clippy; fmt.
- [x] **Step 5: Commit, push, post the verdict.**
  Commit: `feat(xtask): add the licenses QA gate for the allow-list and fresh notices (#363)`

### Task 8: Ship the three files in the bundles

**Files:**
- Modify: `xtask/src/bundle/msix/mod.rs` (`build_layout`), `xtask/src/bundle/sign.rs` (`assemble` and `AssembleInput`), `xtask/src/bundle/mod.rs` (pass the repo root files; freshness check)
- Create (if needed for tests): a pure `pub const LEGAL_FILES: [&str; 3] = ["LICENSE", "NOTICE", "THIRD-PARTY-NOTICES.md"];` and `pub fn copy_legal_files(root: &Path, dest: &Path) -> Result<(), String>` in `xtask/src/bundle/legal.rs`

- [x] **Step 1: Write failing tests:** `copy_legal_files` copies the three files byte-for-byte into a temp dir and fails naming the missing file when one is absent; a pure `notices_gate_for_bundle(about_available: bool, fresh: Result<(), String>) -> Result<(), String>` returns the freshness error only when cargo-about is available (no tool → Ok, spec §5.6).
- [x] **Step 2: Run** `cargo test -p xtask bundle` and confirm failures.
- [x] **Step 3: Implement:** MSIX copies to the layout root (beside `noriba.exe`); macOS copies to `Contents/Resources/` before the two `codesign` calls. Both bundle entry points run the freshness rule first.
- [x] **Step 4: Verify** `cargo xtask bundle` on this PC (Windows: open the `.msix` layout folder or the package with `makeappx unpack` into a temp dir and confirm the three files); `cargo check-mac` for the macOS path; tests, clippy, fmt.
- [x] **Step 5: Commit, push, post the verdict.**
  Commit: `feat(bundle): ship LICENSE, NOTICE and THIRD-PARTY-NOTICES.md in the MSIX and the macOS app (#363)`

---

## Phase 3: Records and docs

### Task 9: ADRs, rules, docs and QA manifests

**Files:**
- Create: `docs/adr/0046-noriba-dirs-resolves-per-user-folders.md`, `docs/adr/0047-license-allow-list-and-third-party-notices.md`
- Modify: `docs/adr/README.md` (index rows), `docs/adr/0015-macos-distribution-adhoc-signed-bundle.md` and `docs/adr/0044-windows-msix-distribution.md` ("Later changes": ADR 0047 adds the three files), `.agents/rules/architecture.md` (10 crates, the OS-independent rule reworded: no direct `windows-rs` / `objc2`; the per-user folder OS calls live only in `noriba-dirs`), `CLAUDE.md` and `AGENTS.md` (crate tree, "Pure-Rust Isolation", `cargo xtask notices [--check]` in the cheat sheet, "9 product crates"), `docs/crate-structure.md`, `docs/architecture.md`, `README.md` / `README.ja.md` (License section links `THIRD-PARTY-NOTICES.md`; the development section says QA needs `cargo install --locked cargo-about@0.9.3 --features cli` and `cargo install --locked cargo-deny`), `docs/qa/qa-tooling.toml` and `docs/qa/app-bundle.toml` (items for the gate, the notices check and the bundled files, registered with the `noriba-qa-manifest` rules)

- [ ] **Step 1:** Write both ADRs in English in the `docs/adr/README.md` format (Date 2026-12-22, rejected alternatives exactly as spec §3.1-§3.3), add the index rows and the later-change notes.
- [ ] **Step 2:** Update the rules and docs listed above; `git grep -n -i "nine product crates\|9 product crates\|dirs::\|\bdirs = "` must print nothing outside `docs/history.md`, `docs/superpowers/` and `docs/adr/`.
- [ ] **Step 3:** Register the QA items and run `cargo xtask qa lint`.
- [ ] **Step 4: Commit, push, post the verdict.**
  Commit: `docs: record ADRs 0046 and 0047 and document noriba-dirs, the licenses gate and the notices (#363)`

### Task 10: Look task (both OSes)

No code. Start noriba with a development profile so no real config, data or passcode is touched:

- Windows (here): `NORIBA_DEV_PROFILE=<absolute temp folder> cargo run -p noriba-gui`.
  1. The sidebar shows the working directory of a terminal under the home folder as `~\...` (home_dir).
  2. In the in-app browser, download any small file: it lands in the real Downloads folder (download_dir), the same folder as before this branch.
  3. A notification icon file exists at `%LOCALAPPDATA%\noriba\` as before (data_local_dir, raw).
  Expected: all three as on `main`.
- macOS: ask Yoichiro (or record as deferred to the release gate) to run the same three checks, and to run the Task 2 Step 1 value comparison (`dirs` vs `noriba-dirs`) on the Mac, plus `cargo xtask qa run --gates licenses` after `cargo install --locked cargo-about@0.9.3 --features cli`.
- Record each result in the ledger and the PR.
