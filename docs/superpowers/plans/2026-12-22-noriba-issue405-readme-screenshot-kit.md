# README Screenshot Kit Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use noriba-subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Add `cargo xtask screenshot prepare|launch|clean`, a sample TypeScript TODO app with a "tags" plan, and a procedure, so the README screenshot (real Claude Code agents running SDD in noriba, Dark Pro) can be staged and retaken, then put the captured image in both READMEs.

**Architecture:** A new `xtask::screenshot` module (split into `mod.rs`, `profile.rs`, `prepare.rs`, `launch.rs`, `clean.rs`) writes an isolated noriba dev profile with `noriba-config`'s own types and `save_atomic`, copies a kit folder (`xtask/screenshot-kit/todo-app`) into a neutral demo folder as a fresh git repository, copies the repo's `skills/` into an isolated Claude Code config folder, and launches the debug `noriba` with `NORIBA_DEV_PROFILE`, `CLAUDE_CONFIG_DIR`, a `PATH` that starts with `target/debug` and (Windows) `COMPUTERNAME=demo-pc`.

**Tech Stack:** Rust (xtask, `noriba-config`, `tempfile`), git CLI, Node.js >= 23.6 (`node --test`, type stripping) for the sample app, Markdown.

**Spec:** [`docs/superpowers/specs/2026-12-22-noriba-issue405-readme-screenshot-kit-design.md`](../specs/2026-12-22-noriba-issue405-readme-screenshot-kit-design.md)

**Security Review:** Required (Areas: dev-profile credentials, the isolated Claude Code login, process launch and environment variables). Audit criteria (spec §4):
1. The kit never reads or writes the installed noriba's config folder (`%APPDATA%\noriba`, `~/Library/Application Support/noriba`) or the user's `~/.claude`.
2. The generated passcode is never printed or logged.
3. The Claude Code config folder lives under the per-user `<state>` folder, never under `C:\`.
4. Processes are started with `std::process::Command` and fixed arguments, never through a shell; `NORIBA_DEV_PROFILE` is an absolute path; the launched binary is the debug build.
5. `--force` / `clean` delete a folder only when it holds the `.noriba-screenshot-kit` marker.

## Global Constraints
- Target platforms: Windows 10/11 and macOS Apple Silicon. The screenshot itself is taken on Windows.
- Single-line English commit messages ending in `(#405)`, English comments and docs.
- Source file size limit: ~1,000 lines (#77).
- `cargo check-win`, `cargo check-mac`, `cargo fmt --all --check` and `cargo test -p xtask` must pass with zero warnings.
- Tests are hermetic: every path (`<dir>`, `<state>`, repo root) is an argument and tests use `tempfile::TempDir`; no test touches `%APPDATA%`, `%LOCALAPPDATA%`, `~/.claude` or the user's git config. git runs with `GIT_CONFIG_NOSYSTEM=1` and `GIT_CONFIG_GLOBAL=<null device>`.
- No product crate changes. xtask gains one path dependency: `noriba-config`.

## File Structure

```
xtask/Cargo.toml                         # + noriba-config, uuid
xtask/src/lib.rs                         # + pub mod screenshot;
xtask/src/main.rs                        # + "screenshot" subcommand and USAGE line
xtask/src/screenshot/mod.rs              # options, default folders, dispatch, marker, small fs helpers
xtask/src/screenshot/profile.rs          # settings.toml / workspace.toml for the dev profile
xtask/src/screenshot/prepare.rs          # prepare: guard, copy kit, git init, profile, skills
xtask/src/screenshot/launch.rs           # launch: build bins, assemble Command, run
xtask/src/screenshot/clean.rs            # clean: guarded removal, credential hint
xtask/screenshot-kit/todo-app/...        # sample app (Task 2)
docs/readme-screenshot.md                # procedure (Task 7)
docs/assets/readme-screenshot.png        # captured image (Task 9)
```

---

## Phase 1: The kit

### Task 1: `screenshot` module skeleton, options and default folders

**Files:**
- Modify: `xtask/Cargo.toml`, `xtask/src/lib.rs`, `xtask/src/main.rs`
- Create: `xtask/src/screenshot/mod.rs`

**Interfaces:**
- Produces:
  ```rust
  pub const MARKER: &str = ".noriba-screenshot-kit";
  #[derive(Debug, Clone, PartialEq, Eq)]
  pub enum Command { Prepare, Launch, Clean }
  #[derive(Debug, Clone, PartialEq, Eq)]
  pub struct Options { pub command: Command, pub dir: PathBuf, pub state: PathBuf, pub force: bool, pub all: bool }
  pub fn parse_options(args: &[String]) -> Result<Options, String>;
  pub fn default_demo_dir() -> PathBuf;          // C:\noriba-demo | /tmp/noriba-demo
  pub fn default_state_dir() -> Option<PathBuf>; // dirs::data_local_dir()/noriba-screenshot (macOS: Application Support)
  pub fn run(root: &Path, opts: &Options) -> Result<u8, String>; // dispatch; Task 1 returns Err("not implemented") for each
  ```

- [x] **Step 1: Write failing tests** in `mod.rs` `#[cfg(test)] mod tests`:
  ```rust
  #[test] fn parses_each_command_and_flags() {
      let o = parse_options(&s(&["prepare", "--dir", ABS, "--force"])).unwrap();
      assert_eq!(o.command, Command::Prepare); assert!(o.force); assert_eq!(o.dir, PathBuf::from(ABS));
      assert_eq!(parse_options(&s(&["clean", "--all"])).unwrap().all, true);
      assert_eq!(parse_options(&s(&["launch"])).unwrap().command, Command::Launch);
  }
  #[test] fn refuses_a_relative_dir_and_unknown_input() {
      assert!(parse_options(&s(&["prepare", "--dir", "demo"])).is_err());
      assert!(parse_options(&s(&["prepare", "--bogus"])).is_err());
      assert!(parse_options(&s(&["shoot"])).is_err());
      assert!(parse_options(&s(&["launch", "--all"])).is_err()); // --all is for clean only
  }
  #[test] fn the_default_demo_dir_holds_no_user_name() {
      let d = default_demo_dir();
      assert!(d.is_absolute());
      if let Some(home) = dirs::home_dir() { assert!(!d.starts_with(&home)); }
      assert!(!d.starts_with(std::env::temp_dir()));
  }
  ```
  (`ABS` is `r"C:\x\demo"` on Windows and `"/x/demo"` elsewhere; `s()` maps `&str` to `String`.)
- [x] **Step 2: Run** `cargo test -p xtask screenshot` and see it fail to compile.
- [x] **Step 3: Implement** `mod.rs`. Add `noriba-config = { path = "../crates/noriba-config" }` and `uuid = { version = "1", features = ["v4"] }` (the version noriba-config uses; uuid is not a workspace dependency) to `xtask/Cargo.toml`; `pub mod screenshot;` in `lib.rs`; in `main.rs` add `Some("screenshot") => screenshot::parse_options(&args[1..]).map_err(|e| format!("{e}\n{USAGE}")).and_then(|o| screenshot::run(&repo_root(), &o))` and the USAGE line `cargo xtask screenshot <prepare|launch|clean> [--dir <abs path>] [--force] [--all]`. The state folder has no flag: tests pass it through `Options.state`, and `parse_options` fills it from `default_state_dir()` (error when `None`).
- [x] **Step 4: Run** `cargo test -p xtask screenshot`, `cargo check-win`, `cargo check-mac`, `cargo fmt --all --check`.
- [x] **Step 5: Commit and create the draft PR.**
  Commit: `feat(xtask): add the screenshot subcommand skeleton with options and default folders (#405)`
  Push: `git push origin feature/issue-405-readme-screenshot-kit`
  Draft PR: `gh pr create --draft --title "Tooling: a re-runnable kit to stage and capture the README screenshot" --body "Closes #405. ..."` (body: summary of the spec and the task list).

### Task 2: The sample TODO app and the tags plan (kit content)

**Files:**
- Create under `xtask/screenshot-kit/todo-app/`: `package.json`, `.gitignore` (`todos.json`, `node_modules/`), `README.md`, `CLAUDE.md`, `src/todo.ts`, `src/store.ts`, `src/cli.ts`, `test/todo.test.ts`, `test/store.test.ts`, `docs/plan/tags.md`
- Test: `xtask/src/screenshot/mod.rs` (a test that runs the kit's tests)

**Interfaces:**
- Produces: `pub fn kit_dir(root: &Path) -> PathBuf` (= `root/xtask/screenshot-kit/todo-app`).

Content rules (spec §5.3):
- No dependencies. `package.json`: `{"name":"todo-app","version":"0.1.0","private":true,"type":"module","engines":{"node":">=23.6"},"scripts":{"test":"node --test","todo":"node src/cli.ts"}}`. Imports use `.ts` extensions; only erasable TypeScript (no `enum`, no parameter properties, no namespaces).
- `src/todo.ts`: `export interface Todo { id: number; title: string; done: boolean }`, pure functions `addTodo(todos, title)`, `completeTodo(todos, id)`, `removeTodo(todos, id)`; an empty title throws.
- `src/store.ts`: `loadTodos(path)` (missing file = `[]`), `saveTodos(path, todos)` (pretty JSON).
- `src/cli.ts`: `todo add <title>`, `todo list` (`[ ] 1 Buy milk` / `[x] ...`), `todo done <id>`; file `todos.json` in the cwd (`TODO_FILE` overrides).
- Tests cover every function; about 8 tests in total, all passing.
- `CLAUDE.md` (English): what the app is; verification command `npm test`; conventions (pure functions in `src/todo.ts`, I/O only in `store.ts` / `cli.ts`, erasable TypeScript only, `.ts` import extensions); **"This is a public sample with nothing confidential: Non-Work."**; work on branch `feature/tags`, base `main`; no remote and no pull requests; **"Write everything (code, comments, commits, reports, messages to other agents) in English."**
- `docs/plan/tags.md` (English, `superpowers:writing-plans` schema, steps with `- [ ]`): Goal "Add tags to todos", five tasks with short names: `Task 1: Tag model`, `Task 2: Add and remove tags`, `Task 3: Filter by tag`, `Task 4: Show tags in list`, `Task 5: Update README`. Each task names its files, tests and the `npm test` check, and is small enough for one worker round.
- No tag code in the kit.

- [x] **Step 1: Write the failing test** in `mod.rs` tests:
  ```rust
  #[test] fn the_kit_app_tests_pass() {
      let Ok(out) = std::process::Command::new("node").arg("--version").output() else { eprintln!("skip: no node"); return; };
      // type stripping needs Node 23.6+; skip older
      let v = String::from_utf8_lossy(&out.stdout); if !node_supports_ts(&v) { eprintln!("skip: {v}"); return; }
      let st = std::process::Command::new("node").arg("--test").current_dir(kit_dir(&crate::repo_root())).status().unwrap();
      assert!(st.success());
  }
  #[test] fn the_kit_holds_the_plan_and_the_instructions() {
      let k = kit_dir(&crate::repo_root());
      for f in ["package.json", "CLAUDE.md", "docs/plan/tags.md", "src/todo.ts", "src/store.ts", "src/cli.ts"] { assert!(k.join(f).is_file(), "{f}"); }
      let plan = std::fs::read_to_string(k.join("docs/plan/tags.md")).unwrap();
      assert_eq!(plan.matches("### Task ").count(), 5);
      assert!(std::fs::read_to_string(k.join("CLAUDE.md")).unwrap().contains("Non-Work"));
  }
  ```
- [x] **Step 2: Run** `cargo test -p xtask screenshot::tests::the_kit` and see it fail.
- [x] **Step 3: Write the kit files** as described.
- [x] **Step 4: Run** the tests again, and `node --test` inside the kit folder by hand.
- [x] **Step 5: Commit, push, post review comment to the PR.**
  Commit: `feat(xtask): add the sample TODO app and the tags plan for the screenshot kit (#405)`

### Task 3: The dev profile (`settings.toml`, `workspace.toml`)

**Files:**
- Create: `xtask/src/screenshot/profile.rs`

**Interfaces:**
- Consumes: `noriba_config::{settings::{SettingsState, WindowGeometry, WindowShowState}, settings_io, workspace::*, workspace_io::{self, WorkspacePath}, passcode_policy, ThemeConcept, ThemeMode}`.
- Produces:
  ```rust
  pub const PROJECT: &str = "todo-app";
  pub fn settings() -> SettingsState;                       // pro-dark, window 1600x1000 at (80, 60), Normal
  pub fn workspace(demo_dir: &Path, shell: PersistedShellChoice) -> WorkspaceState; // see below
  pub fn write_profile(state_dir: &Path, demo_dir: &Path) -> Result<(), String>;   // <state>/profile/config/noriba/{settings,workspace}.toml
  pub fn native_shell() -> PersistedShellChoice;            // Windows: PowerShell7 if pwsh.exe is on PATH, else PowerShell5; macOS: LoginShell
  pub fn config_dir(state_dir: &Path) -> PathBuf;           // <state>/profile/config/noriba
  ```
- `workspace()` builds, with fresh `Uuid::new_v4()` ids: `General` (`is_default: true`, one shell, cwd `demo_dir`), `todo-app` (passcode `passcode_policy::generate_passcode()` regenerated until `check(p, "todo-app") == Ok(PolicyVerdict::Ok)`, `passcode_in_store: false`, `previews_hidden: false`, terminals `controller` (cwd `demo_dir/todo-app`, `viewer: Some(PersistedViewer { path: demo_dir/todo-app/docs/plan/tags.md, mode: Preview, scroll: 0.0, pdf_page: None, pdf_zoom: None })`) and `tests` (same cwd)), `blog` and `api-server` (one shell each, cwd `demo_dir`). `active_project` = todo-app, `active_terminal` = controller, `sidebar_width` 288.0, project order: General, todo-app, blog, api-server. `messaging: None` everywhere (SDD joins by itself).

- [x] **Step 1: Write failing tests** (`#[cfg(test)] mod tests` in `profile.rs`):
  ```rust
  #[test] fn the_profile_reads_back_through_noriba_config() {
      let state = tempfile::tempdir().unwrap(); let demo = tempfile::tempdir().unwrap();
      write_profile(state.path(), demo.path()).unwrap();
      let dir = config_dir(state.path());
      let s = noriba_config::settings_io::load(&dir.join("settings.toml")).unwrap();
      assert_eq!((s.appearance.theme, s.appearance.mode), (ThemeConcept::Pro, ThemeMode::Dark));
      assert_eq!(s.window.unwrap().normal_width, 1600);
      let w = workspace_io::load(&WorkspacePath { file: dir.join("workspace.toml") }).unwrap();
      let p = w.projects.iter().find(|p| p.name == PROJECT).unwrap();
      assert_eq!(w.active_project, Some(p.id));
      assert_eq!(passcode_policy::check(p.passcode.as_deref().unwrap(), PROJECT), Ok(PolicyVerdict::Ok));
      assert_eq!(p.terminals.len(), 2);
      assert!(p.terminals[0].viewer.as_ref().unwrap().path.ends_with("docs/plan/tags.md"));
      assert_eq!(w.projects.iter().filter(|p| p.is_default).count(), 1);
      let names: Vec<_> = w.projects.iter().map(|p| p.name.as_str()).collect();
      assert_eq!(names, ["General", "todo-app", "blog", "api-server"]);
  }
  #[test] fn every_run_gets_a_new_passcode() { /* two workspace() calls differ in passcode */ }
  ```
- [x] **Step 2: Run** `cargo test -p xtask screenshot::profile` and see it fail.
- [x] **Step 3: Implement** `profile.rs` (the passcode stays in a `Zeroizing<String>` until it is moved into the struct; never printed).
- [x] **Step 4: Run** the tests, `cargo check-win`, `cargo check-mac`.
- [x] **Step 5: Commit, push, post review comment.**
  Commit: `feat(xtask): write the screenshot dev profile with noriba-config types (#405)`

### Task 4: `prepare`

**Files:**
- Create: `xtask/src/screenshot/prepare.rs`; modify `mod.rs` (dispatch, shared helpers)

**Interfaces:**
- Consumes: `kit_dir`, `profile::write_profile`, `MARKER`.
- Produces:
  ```rust
  pub fn prepare(root: &Path, dir: &Path, state: &Path, force: bool) -> Result<u8, String>;
  pub(crate) fn copy_tree(from: &Path, to: &Path) -> Result<(), String>;   // files and folders, no symlinks
  pub(crate) fn git(repo: &Path, args: &[&str]) -> Result<(), String>;    // fixed env, see below
  ```

Behaviour (spec §5.2):
1. `dir` exists and is not empty: without `force` → `Err("<dir> is not empty; pass --force to recreate it")`; with `force` and no `dir/MARKER` → `Err("<dir> was not made by the screenshot kit; not removing it")`; with both → remove `dir`.
2. Create `dir`, write `dir/MARKER`, `copy_tree(kit_dir(root), dir/todo-app)`.
3. In `dir/todo-app`: `git init -b main`, `git add -A`, `git commit -m "Initial commit: todo app"`, `git switch -c feature/tags`. `git()` runs with env `GIT_CONFIG_NOSYSTEM=1`, `GIT_CONFIG_GLOBAL=<NUL | /dev/null>`, `GIT_AUTHOR_NAME/GIT_COMMITTER_NAME=noriba demo`, `GIT_AUTHOR_EMAIL/GIT_COMMITTER_EMAIL=demo@example.invalid`, and `-c commit.gpgsign=false`.
4. Remove `state/profile` if present, then `write_profile(state, dir)`.
5. Replace `state/claude/skills/` with a copy of every directory under `root/skills/` (not `skills/README.md`); leave every other file of `state/claude` (the login) alone.
6. Print the next steps: `cargo xtask screenshot launch` and `docs/readme-screenshot.md`. Never the passcode.

- [x] **Step 1: Write failing tests** (temp `root` built by copying `kit_dir(repo_root())` and two fake skill dirs into a temp tree, or by passing the real repo root read-only):
  - `prepare_builds_repo_profile_and_skills`: after `prepare`, `dir/todo-app/docs/plan/tags.md` exists; `git -C dir/todo-app rev-parse --abbrev-ref HEAD` = `feature/tags`; `git log -1 --format=%an <%ae>` = `noriba demo <demo@example.invalid>`; `state/profile/config/noriba/workspace.toml` exists; `state/claude/skills/noriba-subagent-driven-development/SKILL.md` exists.
  - `prepare_refuses_a_non_empty_dir_without_force` and `force_never_removes_a_dir_without_the_marker` (the foreign file is still there afterwards).
  - `force_recreates_a_kit_dir`.
  - `prepare_keeps_the_claude_login_and_replaces_skills`: put `state/claude/.credentials.json` and `state/claude/skills/stale/` before; afterwards the first exists and the second is gone.
- [x] **Step 2: Run** `cargo test -p xtask screenshot::prepare` and see it fail.
- [x] **Step 3: Implement.**
- [x] **Step 4: Run** the tests, `cargo check-win`, `cargo check-mac`.
- [x] **Step 5: Commit, push, post review comment.**
  Commit: `feat(xtask): add screenshot prepare (#405)`

### Task 5: `launch`

**Files:**
- Create: `xtask/src/screenshot/launch.rs`

**Interfaces:**
- Produces:
  ```rust
  pub fn build_command(root: &Path) -> std::process::Command;   // cargo build -p noriba-gui --bins --target-dir <root>/target, env_remove CARGO_TARGET_DIR
  pub fn noriba_command(root: &Path, state: &Path, current_path: Option<&OsStr>) -> std::process::Command;
  pub fn launch(root: &Path, dir: &Path, state: &Path) -> Result<u8, String>;
  ```
- `noriba_command`: program `<root>/target/debug/noriba(.exe)`, cwd `dir`; env `NORIBA_DEV_PROFILE=<state>/profile`, `CLAUDE_CONFIG_DIR=<state>/claude`, `PATH=<root>/target/debug` + `current_path`, Windows only `COMPUTERNAME=demo-pc`; `env_remove` of `NORIBA_TERMINAL_ID`, `NORIBA_IPC`, `CLAUDECODE`, `CLAUDE_CODE_ENTRYPOINT` (so a launch from inside noriba or Claude Code does not leak them).
- `launch`: error when `dir/MARKER` or `state/profile` is missing ("run `cargo xtask screenshot prepare` first"); run `build_command` (fail on non-zero); spawn `noriba_command` and wait; return 0.

- [x] **Step 1: Write failing tests** reading `Command::get_program`, `get_args`, `get_envs`, `get_current_dir`:
  - `noriba_gets_the_isolated_environment`: `NORIBA_DEV_PROFILE` and `CLAUDE_CONFIG_DIR` are absolute and under `state`; the first `PATH` entry is `<root>/target/debug` (not `target/xtask`); the removed variables appear with value `None`; on Windows `COMPUTERNAME` is `demo-pc`.
  - `the_build_names_both_bins_and_the_default_target_dir`.
  - `launch_refuses_before_prepare`.
- [x] **Step 2: Run** `cargo test -p xtask screenshot::launch` and see it fail.
- [x] **Step 3: Implement.**
- [x] **Step 4: Run** the tests, `cargo check-win`, `cargo check-mac`.
- [x] **Step 5: Commit, push, post review comment.**
  Commit: `feat(xtask): add screenshot launch with an isolated noriba and Claude Code environment (#405)`

### Task 6: `clean`

**Files:**
- Create: `xtask/src/screenshot/clean.rs`

**Interfaces:**
- Produces: `pub fn clean(dir: &Path, state: &Path, all: bool) -> Result<u8, String>;`
- Behaviour: read the todo-app project id from `state/profile/.../workspace.toml` (if present) for the hint; remove `dir` only when it holds `MARKER` (a missing `dir` is fine; a `dir` without the marker is an error and nothing is removed); remove `state/profile`; with `all` remove `state` entirely. Print the credential hint: Windows `noriba-dev/passcode/<uuid>` with `cmdkey /delete:noriba-dev/passcode/<uuid>`; macOS a note that the dev keychain item is shared by every dev profile and is left alone.

- [x] **Step 1: Write failing tests**: `clean_removes_kit_dir_and_profile_but_keeps_the_login`, `clean_all_removes_the_state`, `clean_never_removes_a_dir_without_the_marker`, `clean_without_a_prepare_is_ok`.
- [x] **Step 2: Run** `cargo test -p xtask screenshot::clean` and see it fail.
- [x] **Step 3: Implement.**
- [x] **Step 4: Run** `cargo test -p xtask`, `cargo check-win`, `cargo check-mac`, `cargo fmt --all --check`.
- [x] **Step 5: Commit, push, post review comment.**
  Commit: `feat(xtask): add screenshot clean (#405)`

---

## Phase 2: Procedure, capture and README

### Task 7: The procedure and the doc links (inline)

**Files:**
- Create: `docs/readme-screenshot.md` (English)
- Modify: `docs/README.md` (docs map), `CLAUDE.md` (cheat sheet: `cargo xtask screenshot prepare|launch|clean`)

`docs/readme-screenshot.md` holds spec §5.4 in English: requirements (Windows or macOS, Rust toolchain, git, Node.js >= 23.6, Claude Code, a Claude account); the commands; first-time login in the isolated config; starting `node --test --watch` in `tests`; starting `claude` in `controller` and asking it to run `noriba-subagent-driven-development` on `docs/plan/tags.md`; the moment to capture (two `✅`, one `🔄`, worker and reviewer in the previews); how to capture a window on each OS; the pre-publish check list (user name, e-mail, organisation, host name, passcode, internal project names, Japanese replies or emoticons; wait until the Claude Code start banner has scrolled away); the macOS host-name caveat; replacing `docs/assets/readme-screenshot.png`; stopping SDD, closing noriba and `cargo xtask screenshot clean`.

- [x] **Step 1:** Write the files.
- [x] **Step 2:** Check every command named in the doc against `cargo xtask screenshot` USAGE and the kit files.
- [x] **Step 3: Commit, push, post review comment.**
  Commit: `docs: add the README screenshot procedure and link it from the docs map (#405)`

### Task 8: Look task: stage the scene and capture the screenshot (Windows)

No worker. The controller runs the kit as a background command of its own shell and asks the human to do what needs a person.

- [x] **Step 1:** `cargo xtask screenshot prepare --force` (or without `--force` the first time) and `cargo xtask screenshot launch` (background).
- [x] **Step 2:** Check that the dev noriba opens with Dark Pro, the rail shows General / todo-app / blog / api-server, `todo-app` is active with `controller` (plan in the viewer) and `tests`.
- [x] **Step 3: Human:** first-time `claude` login in the isolated config; start `node --test --watch` in `tests`; start `claude` in `controller` and run SDD on `docs/plan/tags.md`.
- [x] **Step 4: Human:** capture the window at a good moment and save it as `docs/assets/readme-screenshot.png`.
- [x] **Step 5:** Check the image against the pre-publish list together with the human. Expected: composition A, Dark Pro, English agent output, `demo-pc` as host, nothing private. A failure becomes a fix task (kit or procedure) and the look runs again.
- [x] **Step 6:** Stop SDD, close the dev noriba, `cargo xtask screenshot clean`.

### Task 9: Put the image in both READMEs (inline)

**Files:**
- Add: `docs/assets/readme-screenshot.png`
- Modify: `README.md`, `README.ja.md`

- [x] **Step 1:** Insert the image right below the first introduction paragraph: `README.md` `![noriba on Windows: Claude Code agents implement a feature together; the sidebar shows the task progress, the previews show the worker and the reviewer, and the plan is open in the viewer](docs/assets/readme-screenshot.png)`; `README.ja.md` the same image with Japanese alt text.
- [x] **Step 2:** Check the relative paths render (open both READMEs in the noriba viewer). (checked on disk instead: the viewer stays closed during SDD)
- [x] **Step 3: Commit, push, post review comment.**
  Commit: `docs: show the staged multi-agent screenshot in both READMEs (#405)`
