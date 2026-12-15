# SDD helpers (`noriba-cli sdd`) and watchdog — Stage 1 Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use noriba-subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Ship the `noriba-cli sdd` command group (open / send / close / wait / plan / progress / hosts) and rewrite the SDD skill to use it, so controllers stop rebuilding scripts, a stall is told from a long build by the tab's screen, and a controller is woken once per handoff.

**Architecture:**
- A new `sdd` module in the `noriba-cli` bin talks to noriba only through child `noriba-cli` processes, reusing `demo`'s `CliRunner`, `RunDir`, `Clock` and `tid` (`use crate::demo::...`; nothing is moved).
- Every command takes `--dir <.superpowers/sdd/<plan>>`. It reads and writes that directory's state (`terminals.txt`, `handoffs.tsv`, `progress-list.tsv`, `environment.md`) under a lock, with atomic replaces.
- `sdd wait` never calls git. It judges activity from the handoff file and `terminal peek`.
- The GUI and the IPC protocol do not change.

**Tech Stack:** Rust (`crates/noriba-gui/src/bin/noriba-cli`), `noriba_viewer::list` validation, existing IPC ops via child processes, Markdown skill files under `skills/noriba-subagent-driven-development/`.

**Spec:** [`docs/superpowers/specs/2026-12-15-noriba-issue382-sdd-helpers-and-peer-selection-design.md`](../specs/2026-12-15-noriba-issue382-sdd-helpers-and-peer-selection-design.md). This plan covers **stage ①** (spec §5.1–§5.3, §6 stage ①, §7) only.

**Security Review:** Required (Areas: CLI child-process arguments, run-dir file writes, peeked screen text). Audit criteria are those of spec §4:
1. `-- <launch...>` is passed as an argv list to `terminal open --` and is never joined into a shell string.
2. Only fixed file names under `--dir` are written. A symlink or non-directory `--dir` is refused. Writes go through a per-process temp file and a rename. Concurrent commands do not lose updates (lock).
3. Peeked text is printed only, never interpreted. A `--no-screen` refusal is accepted, not worked around.
4. `sdd hosts` sends nothing to any host.
5. No message bodies or prompts are written to logs or list labels.

## Global Constraints
- Target platforms: Windows 10/11 and macOS Apple Silicon. Commands also run from WSL, where `noriba-cli` is a shim to the Windows exe: resolve every path argument with `crate::paths::resolve_path(arg, cwd, distro)`, as `view open` does.
- Single-line English commit messages ending in `(#382)`; English comments.
- Source file size limit: ~1,000 lines (#77). Put parsing in `args/sdd.rs` + `args/sdd_tests.rs`, help rows in `usage/sdd.rs`, and the command body in `sdd/*.rs`.
- Both `cargo check-win` and `cargo check-mac` must pass with zero warnings; `cargo fmt --all --check` clean.
- `demo` behaviour and every existing demo test must stay unchanged. Do not move `demo` modules: `docs/qa/messaging.toml` names their test paths.
- No new crate dependency (no `regex`). Status matching is a literal line prefix.
- Hermetic tests: temp dirs only. `FakeRunner` / `ScriptedRunner` from `demo/test_support.rs` stand in for child processes, and an injected `Clock` / sleep stands in for time. Never touch the user's noriba or real projects.
- Help text comes from the shared command table (#221); the command table has only group + sub, so there is no third level (`sdd progress init` is `sdd plan`).

## File map (new unless noted)
- `crates/noriba-gui/src/bin/noriba-cli/sdd/mod.rs`: `run(cli, terminal) -> ExitCode` dispatch, exit-code constants.
- `sdd/state.rs`: `SddDir` (open, lock, atomic replace, `terminals.txt` registry, `environment.md` settings).
- `sdd/progress.rs`: `progress-list.tsv` model, label rules, list rendering.
- `sdd/handoff.rs`: `handoffs.tsv` baselines and "new status line since the baseline".
- `sdd/open_send.rs`: `sdd open`, `sdd send`.
- `sdd/close.rs`: `sdd close`.
- `sdd/wait.rs`: `sdd wait` (pure decision step plus the loop).
- `sdd/hosts.rs`: `sdd hosts`.
- `args/sdd.rs`, `args/sdd_tests.rs`, `usage/sdd.rs`.
- Modify:
  - `args.rs`: `Cli::Sdd*` variants and the `parse_words` arm.
  - `usage/mod.rs`: `Group::Sdd` and the render section.
  - `usage/tests.rs` and `args/help_tests.rs`: `GROUPS` and the per-group counts.
  - `main.rs`: short-circuit like `demo`.
  - `demo/cli_ops.rs`: extend `OpenSpec`.
- `crates/noriba-gui/tests/noriba_cli_sdd.rs`: the integration test.
- Skill: `skills/noriba-subagent-driven-development/{SKILL.md, references/*.md, prompts/*.md}`.
- ADR: `docs/adr/0042-...md` and `docs/adr/README.md`; a "Later changes" section on `docs/adr/0033-...md`.

---

## Phase 1: Foundation

### Task 1: `OpenSpec` options and the `SddDir` state directory

**Files:**
- Modify: `crates/noriba-gui/src/bin/noriba-cli/demo/cli_ops.rs` and its tests.
- Create: `sdd/mod.rs` (module only, with `pub(crate) mod state;`), `sdd/state.rs`.
- Modify: `main.rs`: `mod sdd;`.

**Interfaces:**
- Produces:
  - `OpenSpec { role, background, command, close_on_exit: bool, shell: Option<String>, desc: Option<String> }`. `open_terminal` adds:
    - `--close-on-exit` only when `close_on_exit` is set;
    - `--shell <s>` only when `shell` is `Some(s)`;
    - `--desc <d>` when `desc` is set.

    demo's call sites pass `close_on_exit: true, shell: Some(native_shell().into()), desc: None` (behaviour unchanged).
  - `pub(crate) struct SddDir`:
    - `open(path: &Path) -> io::Result<SddDir>`: refuses a symlink or non-directory (same rule as `RunDir::open_existing`).
    - `lock(&self) -> io::Result<SddLock>`: `sdd.lock` via `create_new`, retried every 50 ms up to 5 s. A lock file older than 60 s is taken as stale and replaced. Dropping the guard removes the file.
    - `replace(&self, name: &str, text: &str) -> io::Result<()>`: writes `<name>.<pid>.tmp`, then renames.
    - `read(&self, name) -> io::Result<Option<String>>`
    - `register(&self, tid, role)`, `unregister(&self, tid)`, `registered(&self) -> io::Result<Vec<(String, String)>>`: `terminals.txt` in the `<TID> <role>` form, every write via `replace`.
    - `settings(&self) -> Settings { idle_minutes: u32 /* default 10 */, wake: Wake /* Wait | Message, default Message */ }`: parsed from `environment.md` lines `- idle_minutes: <N>` / `- wake: wait|message`. Unknown or malformed values fall back to the default.

- [x] **Step 1: Write failing tests**
  - `open_terminal` argv with the new fields set and unset: demo's spec must produce exactly the old argv.
  - `SddDir::open` refuses a file and (unix) a symlink.
  - `replace` leaves no `.tmp` and overwrites.
  - register / unregister / registered round trip.
  - `lock`: a second lock waits and then fails after the timeout (use a short injected timeout); a stale lock is taken over.
  - `settings`: defaults, both values, a malformed value.
- [x] **Step 2: Run them, see them fail** (`cargo test -p noriba-gui --bin noriba-cli sdd::state` and `demo::cli_ops`). Paste the failing output into the report.
- [x] **Step 3: Implement.** The lock timeout and stale age are constants, with a test seam.
- [x] **Step 4: Pass**
  - `cargo test -p noriba-gui --bin noriba-cli`, which also runs every demo test.
  - `cargo fmt --all --check`, `cargo check-win`, `cargo check-mac`.
- [x] **Step 5: Commit and create the draft PR**
  - Commit: `feat(cli): add OpenSpec options and the sdd state directory (#382)`
  - `git push -u origin feature/issue-382-sdd-peer-selection`
  - `gh pr create --draft --title "Tooling: noriba-cli sdd helpers and watchdog for the SDD skill (stage 1)" --body-file -` with a body that starts `Part of #382 (stage 1 of 4).` (not `Closes`: the Issue stays open for stages 2–4) and lists the spec and plan.

### Task 2: The `sdd` group and `sdd hosts`

**Files:**
- Create: `args/sdd.rs`, `args/sdd_tests.rs`, `usage/sdd.rs`, `sdd/hosts.rs`.
- Modify: `args.rs`, `usage/mod.rs`, `usage/tests.rs`, `args/help_tests.rs`, `main.rs`, `sdd/mod.rs`.

**Interfaces:**
- Produces:
  - `Group::Sdd`. Its word is `sdd`; its summary is "helpers for the SDD skill: tabs, waits and progress". It gets its own section in `render_usage`.
  - `Cli::SddHosts`. `sdd::run(cli, &terminal) -> ExitCode`, called from `main.rs` before the IPC path (like `demo::run`); the IPC match gets an `unreachable!` arm.
  - `fn group_hosts(list_output: &str, own_tid: &str) -> Result<Vec<HostGroup>, String>`, where `HostGroup { host, port, members: Vec<(tid, role)> }`. The (HOST, PORT) of the row whose ID equals `own_tid` is "self": every row at that (HOST, PORT) is this noriba and is left out. The other rows are grouped by (HOST, PORT). A `*` before HOST is dropped, and footer lines after the blank line are ignored.
  - Errors:
    - `sdd hosts: this terminal has not joined messaging` when there is no own row;
    - the `msg list` stderr when the list fails.
  - Output: one block per host. With no other host, it prints `no other host is listed (a host still connecting is not listed yet)`. Exit 0.

- [x] **Step 1: Failing tests**
  - Parser: `sdd hosts`; `sdd hosts extra` is a usage error; `sdd` alone prints the group help.
  - `group_hosts` on a captured `format_peer_table` text (copy the real column layout from `crates/noriba-gui/src/messaging/list_view.rs`): self excluded, same host on two ports gives two groups, a shadowed `*` row, footers, no own row.
  - Usage tests: `GROUPS` gets `Group::Sdd` in both places, the count for Sdd is 1, and the 80-column check passes.
- [x] **Step 2: Run, see failures; paste them.**
- [x] **Step 3: Implement.** `--help` comes from `usage/sdd.rs`, with the `hosts` notes:
  - "sends nothing to any host";
  - "stale rows look like live ones; check a host before using it".
- [x] **Step 4: Pass** `cargo test -p noriba-gui --bin noriba-cli` plus fmt / check-win / check-mac.
- [x] **Step 5: Commit, push, post the review comment to the PR.** Commit: `feat(cli): add the sdd command group and sdd hosts (#382)`.

### Task 3: Progress list: `sdd plan` and `sdd progress`

**Files:**
- Create: `sdd/progress.rs`.
- Modify: `args/sdd.rs` and its tests, `usage/sdd.rs`, `sdd/mod.rs`, and the usage counts.

**Interfaces:**
- Produces:
  - `progress-list.tsv` rows `<label>\t<state>\t<url>\t<reason>`. `state` is `todo | work:<stage> | done | stopped`.
  - `sdd plan --dir D`: reads stdin, one task label per non-empty line, tabs stripped. It writes the rows plus the two fixed rows `Final whole-branch review` and `Finish`, then renders.
  - `sdd progress --dir D <N> <state> [--url U] [--reason T]`:
    - `N` is 1-based over all rows, the fixed rows included.
    - `<state>` is `todo`, `done`, `stopped` or `work:<stage>`.
    - `--url` is only with `done`; `--reason` is only with `stopped`.
  - Rendering follows `references/progress-list.md`:
    - marks `✅` / `🔄 … — <stage>` / `⬜` / `⛔ … — stopped: <reason>`;
    - a done row with a URL is `<label>\t<url>`, every other row has no tab;
    - `noriba-cli list set --display-only --title "SDD <dir name>"`, where the title is cut to 60 chars (`chars`, not bytes), and the rows go on stdin through the runner.
  - Every built label is validated with `noriba_viewer::list::check_text(label, 200)`, and the URL with the same rules `list set` uses (reuse `crate::list_input` / `web` helpers if they fit; otherwise `check_text`). A bad label or URL is refused before anything is stored (exit 2 for user input). A `list set` failure is only printed to stderr as a note (exit 0).
  - Read-modify-write happens under `SddDir::lock`.

- [x] **Step 1: Failing tests**
  - Parser: each form, and every bad form (`N` = 0, `N` out of range, `--url` without `done`, an unknown state).
  - `plan`: stdin with backticks / `$` / quotes kept verbatim; tabs stripped; the fixed rows added.
  - Rendering: each state's row text; the done row with and without a URL.
  - A 201-char label is refused and nothing is written.
  - The title is cut to 60 chars.
  - A `list set` failure still exits 0.
  - Two updates through the lock both land.
- [x] **Step 2: Run, see failures; paste.**
- [x] **Step 3: Implement.**
- [x] **Step 4: Pass** (bin tests, fmt, check-win, check-mac).
- [x] **Step 5: Commit, push, PR comment.** Commit: `feat(cli): add sdd plan and sdd progress for the display-only progress list (#382)`.

## Phase 2: Tabs and handoffs

### Task 4: Handoff baselines, `sdd open` and `sdd send`

**Files:**
- Create: `sdd/handoff.rs`, `sdd/open_send.rs`.
- Modify: `args/sdd.rs` and its tests, `usage/sdd.rs`, `sdd/mod.rs`, and the counts.

**Interfaces:**
- Produces:
  - `handoffs.tsv` rows `<file>\t<length>\t<fnv-or-sha hash of the content>\t<unix-time>`, one per handoff file, replaced on each record.
    - `record_baseline(dir, file)` stores the file's current length and hash, or `0` / empty when it is missing.
    - `fn new_status_line(baseline: Option<&Baseline>, content: &str, prefix: &str) -> Option<String>`:
      - when the content starts with the baselined content (same length prefix hash), only the appended part is searched;
      - otherwise the whole content is searched;
      - returns the last line that starts with `prefix`.
  - `sdd open --dir D --role R [--desc T] [--item N --stage S] [--handoff F [--fresh]] (--message-file M | -) -- <launch...>`. Steps, in this order:
    1. Validate everything first, nothing spawned on a usage error. The role goes through the CLI's existing role check if one exists; otherwise the GUI refuses it.
    2. With `--fresh` and an existing F, rename F to the first free `F.<n>` (n = 1, 2, …).
    3. Record the baseline of F.
    4. `open_terminal` with `background: true, close_on_exit: false, shell: None, desc`.
    5. Register `<TID> <role>`.
    6. Send the message with `cli_ops::send`.
    7. With `--item`, set progress N to `work:<S>`.
    8. Print the TID.

    Exit codes:
    - 0 when all steps succeed;
    - 1 when the open fails (nothing registered);
    - 5 when the open succeeded but the send failed or was uncertain: the TID is still printed and registered, the error goes to stderr, and nothing is resent.
  - `sdd send --dir D --tid T [--handoff F] (--message-file M | -)`: records the baseline of F, then sends. Exit 0; 1 when the send failed; 3 when it was uncertain (pass `msg send`'s own exit code 3 through; read `send` as failure / uncertain from the child code).
  - Paths (`--dir`, `--handoff`, `--message-file`) are resolved with `crate::paths::resolve_path`. `-- <launch...>` is required for `open` and is passed as argv.

- [x] **Step 1: Failing tests**
  - `new_status_line`:
    - append after a baseline: an old line is ignored and a new one found;
    - replaced file: found anywhere;
    - no baseline: whole file;
    - missing file;
    - prefix in the middle of a line does not match.
  - `open` with `ScriptedRunner`:
    - the exact argv of `terminal open` (`--background --role R [--desc T] -- <launch>`, no `--close-on-exit`, no `--shell`);
    - registered;
    - baseline recorded before the send;
    - `--fresh` renames to `.1`, then `.2`;
    - a send failure gives exit 5, the TID is printed, and there is no second send;
    - an open failure registers nothing.
  - `send`: the baseline is re-recorded, and exit codes 0 / 1 / 3.
  - Parser: required flags, `--fresh` without `--handoff`, `--item` without `--stage`, a missing `--`.
- [x] **Step 2: Run, see failures; paste.**
- [x] **Step 3: Implement.**
- [x] **Step 4: Pass** (bin tests, fmt, check-win, check-mac).
- [x] **Step 5: Commit, push, PR comment.** Commit: `feat(cli): add sdd open and sdd send with handoff baselines (#382)`.

### Task 5: `sdd close`

**Files:**
- Create: `sdd/close.rs`.
- Modify: args, usage, `sdd/mod.rs`, counts.

**Interfaces:**
- Produces:
  - `sdd close --dir D <TID>`: `close_terminal`. `Closed` and `AlreadyGone` both unregister and exit 0. `Failed(e)` keeps the entry, prints `close failed: <TID> (<role>): <e>` and exits 1.
  - `sdd close --dir D --all`: does the same for every registered entry. It prints each failure, exits 1 when any entry remains, and exits 0 when the registry ends empty.
  - The TID is normalised with `tid::normalise_tid` (a full UUID only).

- [x] **Step 1: Failing tests:** closed, already gone, failed (entry kept); `--all` with a mix; an empty registry; TID plus `--all` is a usage error; a non-UUID TID is a usage error.
- [x] **Step 2: Run, see failures; paste.**
- [x] **Step 3: Implement.**
- [x] **Step 4: Pass** (bin tests, fmt, check-win, check-mac).
- [x] **Step 5: Commit, push, PR comment.** Commit: `feat(cli): add sdd close and the close-all sweep (#382)`.

## Phase 3: Watchdog

### Task 6: `sdd wait`

**Files:**
- Create: `sdd/wait.rs`.
- Modify: args, usage, `sdd/mod.rs`, counts.

**Interfaces:**
- Produces:
  - `sdd wait --dir D --file F --status <prefix> --tid T [--idle M] [--max-minutes H]`
  - A pure step function and a loop around it:
    ```rust
    pub(crate) struct WaitState { /* last file len+mtime, last screen hash, last_activity, started, gone_streak */ }
    pub(crate) enum Probe { File { content: Option<String>, len: u64, mtime: Option<SystemTime> }, Screen(ScreenRead), List(Result<bool /* tid listed */, String>) }
    pub(crate) enum ScreenRead { Text(String), NotFound, NoScreen /* does not share its screen or has no screen */, Failed(String) }
    pub(crate) enum Verdict { Done(String), Gone, Stalled { reason: String, last_lines: Option<String> }, Continue }
    ```
  - Loop:
    - Every 5 s it reads F (`Verdict::Done` when `new_status_line` finds the prefix after the stored baseline).
    - Every 60 s it runs `terminal peek <T> --lines 40` through the runner. Peek stderr containing `terminal not found` gives `NotFound`; `does not share its screen` or `has no screen` gives `NoScreen`; anything else gives `Failed` (counted as no information, never as gone).
  - Activity is a change in F's length or mtime, or in the screen hash.
  - Exits:
    - **Stalled**: no activity for `idle` minutes (from `--idle`, else `settings().idle_minutes`), or `--max-minutes` reached. Prints `stalled: <reason>` and, when readable, `--- last 20 lines ---` plus the last 20 peek lines. Exit 4.
    - **Gone**: `NotFound` from peek and, in the same check, `msg list` succeeds without the TID. Two such checks in a row give exit 3. A `msg list` failure resets nothing and counts as no information.
    - **Done**: prints the status line, exit 0.
  - `--help` notes:
    - "a tab back at a shell prompt or Dead stays listed: that ends as stalled (4), not gone (3)";
    - "only this PC's tabs; another PC's TID is refused by peek";
    - "never runs git; check the commit yourself after exit 0";
    - "exit 3 here means the tab is gone, unlike msg send's 'uncertain'".
  - Peeked text is printed as data. Nothing from it is logged elsewhere.

- [x] **Step 1: Failing tests**, all on the step function with an injected clock:
  - done on append;
  - an old status line ignored after a baseline;
  - a replaced findings file;
  - idle stall with last lines;
  - screen changes keep it alive past `idle`;
  - `--max-minutes` stall despite activity;
  - `NoScreen` judged by the file alone;
  - gone after two NotFound + not-listed checks;
  - `msg list` failure is not gone;
  - `Failed` peek is not gone;
  - idle taken from `environment.md` when `--idle` is absent.

  Plus parser tests (required flags; positive integers only).
- [x] **Step 2: Run, see failures; paste.**
- [x] **Step 3: Implement.** The 5 s / 60 s intervals and the 20 / 40 line counts are constants.
- [x] **Step 4: Pass** (bin tests, fmt, check-win, check-mac).
- [x] **Step 5: Commit, push, PR comment.** Commit: `feat(cli): add sdd wait, the screen-aware watchdog (#382)`.

### Task 7: Integration test against a real `noriba-cli`

**Files:**
- Create: `crates/noriba-gui/tests/noriba_cli_sdd.rs`. Follow `tests/noriba_cli_demo.rs`: an in-process `IpcServer` on a unique endpoint; `NORIBA_TERMINAL_ID` / `NORIBA_IPC` / temp env; answer `terminal open` / `close` / `peek`, `msg send` / `list`, `list set`.

**Interfaces:**
- Consumes: Tasks 1–6.

- [x] **Step 1: Write the tests.** They run `CARGO_BIN_EXE_noriba-cli`:
  - `sdd plan` then `sdd open --item 1 --stage worker --handoff report.md -- agent` prints a TID. The server saw `TerminalOpen` with `background: true` and `close_on_exit: false`, then `MsgSend` with the message, then `ListSet` with display-only rows.
  - The handoff file is written with `Status: READY_FOR_REVIEW - 1`, then `sdd wait ... --status "Status: READY_FOR_REVIEW - 1"` exits 0 and prints the line.
  - `sdd close --all` empties `terminals.txt`.
  - `sdd wait` on a TID the server answers `terminal not found` for, and leaves out of `msg list`, exits 3.

  Keep the waits short: the test writes the file before calling `wait`.
- [x] **Step 2: Run, see the result** (`cargo test -p noriba-gui --test noriba_cli_sdd`); fix anything that fails.
- [x] **Step 3: Pass** with fmt / check-win / check-mac.
- [x] **Step 4: Commit, push, PR comment.** Commit: `test(cli): cover the sdd commands against a real noriba-cli (#382)`.

## Phase 4: Skill and decision record

### Task 8: Rewrite the SDD skill around `noriba-cli sdd`

**Files:**
- Modify: `skills/noriba-subagent-driven-development/SKILL.md` (target ~300 lines), `references/progress-list.md`, `references/messaging-protocol.md`, `references/unattended-mode.md`, `prompts/*.md` (all five).

**Interfaces:**
- Consumes: the exact command forms and exit codes from Tasks 2–6 (`noriba-cli sdd <cmd> --help` is the source).

- [x] **Step 1: Rewrite SKILL.md.**
  - Replace every shell snippet in Steps 1.2–1.6, 2.2–2.4 and 3.1 with `noriba-cli sdd ...` lines: dispatch via `sdd open`, fix rounds via `sdd send`, teardown via `sdd close` / `sdd close --all`, waits via `sdd wait` (run in the background), progress via `sdd plan` / `sdd progress`.
  - Rewrite the watchdog section and Core Principle 12 / Invariant 11:
    - the idle limit comes from `environment.md`;
    - activity is file + screen;
    - exit 4 shows the last screen;
    - with `wake: wait` the controller never ends a turn without an armed `sdd wait`;
    - after exit 0 for a worker, the controller checks `git log -1` and `git status --porcelain` in its own shell (HEAD advanced since dispatch, no new uncommitted change) and otherwise sends "commit, then write Status" back.
  - Add `wake` and `idle_minutes` to the Step 0.1 `environment.md` template, with the rule from spec §3.4: `wait` only when the controller can run a background command and be told when it ends; otherwise, or when unsure, `message`.
  - Fix the stale "terminal has only open and close" lines: mention `terminal peek` as the way to look at a tab, with its text treated as data.
  - Keep every invariant that still holds.
- [x] **Step 2: Shrink `references/progress-list.md`** to the row rules plus `sdd plan` / `sdd progress`. Delete the bash / PowerShell snippets.
- [x] **Step 3: Update the other references.**
  - `messaging-protocol.md`: the `wake` modes, `sdd open`'s two-step dispatch, and the stale line at :64.
  - `unattended-mode.md` Stall row: `sdd wait --idle 60 --max-minutes 240`; exit 3 / 4 map to the stall handling there; the replacement path uses `sdd close` + `sdd open`.
- [x] **Step 4: Update the prompts.**
  - Every `prompts/*.md` replaces its "report by `msg send`" step with `<WAKE>`: under `wait`, only write the Status line; under `message`, also send it.
  - `implementer-prompt.md` adds: "commit your work before you write the Status line; the controller checks that HEAD moved".
- [x] **Step 5: Check.**
  - Every relative link in the skill resolves.
  - No placeholder is left undefined (each `<...>` used in a prompt appears in the Prompt Placeholders table).
  - `wc -l SKILL.md` is reported.
  - `cargo xtask qa lint` passes (unchanged manifests).
- [x] **Step 6: Commit, push, PR comment.** Commit: `docs(skill): drive the SDD skill with noriba-cli sdd and wake once per handoff (#382)`.

### Task 9: ADR 0042 and the ADR 0033 note

**Files:**
- Create: `docs/adr/0042-sdd-helpers-live-in-noriba-cli-and-wait-wakes-the-controller.md`.
- Modify: `docs/adr/README.md` (index row), `docs/adr/0033-sdd-on-visible-noriba-tabs.md` (Status and a "Later changes" section at its end only; do not rewrite its body).

- [x] **Step 1: Write ADR 0042** in the README form (English, 30–60 lines; Date 2026-12-15; Deciders Yoichiro; Consulted: the agents that actually took part).
  - **Decision**: spec §3.1–§3.5.
  - **Alternatives**, each with its reason and spec section: sh + ps1; bash only; a status IPC; git inside wait; waking by message then silencing waits.
  - **Supersedes**: ADR 0033 in part (60 s / 5 min watchdog, waking by message).
  - **References**: the spec, the plan, #382, ADR 0033, ADR 0037, ADR 0041.
- [x] **Step 2: Update ADR 0033.**
  - Set its Status and index row to `Accepted (partly narrowed by ADR 0042)`.
  - Add a "Later changes" section of one or two sentences that points to 0042.
- [x] **Step 3: Check.** Line count 30–60, links resolve, `cargo xtask qa lint`.
- [x] **Step 4: Commit, push, PR comment.** Commit: `docs: add ADR 0042 for the SDD helpers and wake-by-wait (#382)`.

---

## Review focus (for every reviewer)
- `demo` behaviour unchanged. Every existing demo test and the `docs/qa/messaging.toml` demo test paths are still valid.
- Exit codes match the spec and `--help` (0 / 1 / 2 / 3 / 4 / 5 as defined per command).
- No path in the run-dir code writes outside `--dir`. The lock and the atomic replace are used for every state write.
- Integration test `crates/noriba-gui/tests/noriba_cli_sdd.rs` plus the existing `tests/noriba_cli_demo.rs` and `tests/noriba_cli_terminal.rs` still pass (grep for users of `OpenSpec` and `open_terminal`).
- WSL: path arguments go through `resolve_path`; nothing calls git.
- Later phases (not this plan): QA manifest rows (noriba-qa-manifest), docs / invariants §17 / README / guides (noriba-doc-sync), dotfiles skill sync at release.
