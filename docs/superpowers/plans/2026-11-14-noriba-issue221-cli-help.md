# noriba-cli Per-Command --help Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use noriba-subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Every `noriba-cli` group (`view`, `msg`, `terminal`/`term`) and child command answers `--help` / `-h` with its own help, generated from one command table that also drives the parser's flag lists.

**Architecture:**
- A static `COMMANDS` table (`usage/`) describes each child command: summary, synopsis, arguments, flags with help, notes, examples and exit codes.
- Three renderers build the child help, the group help and the top-level `--help` from that table.
- `args.rs` takes every accepted flag and alias from the same table. `--help` / `-h` is an implicit switch of every child command and wins over every other parse check.
- `--` still ends flag parsing.

**Tech Stack:** Rust 1.98.1, `noriba-gui` bin `noriba-cli` (no new crates).

**Spec:** [`docs/superpowers/specs/2026-11-14-noriba-issue221-cli-help-design.md`](../specs/2026-11-14-noriba-issue221-cli-help-design.md)

**Security Review:** Not Required. The spec §4 audit criterion is carried here: `--` keeps every later word as a plain argument (`msg send <ID> -- --help`, `terminal open -- cmd --help`), and this is pinned by tests in Task 2.

## Global Constraints
- Target platforms: Windows 10/11 and macOS Apple Silicon. `noriba-cli` is OS-neutral and is also run from WSL.
- Commit messages and source comments: single-line English. Commit messages end with ` (#221)`.
- Source file size limit: about 1,000 lines (#77).
  - `args/tests.rs` is 616 lines today, so the new parse tests go to `args/help_tests.rs`.
  - Every `usage/*.rs` file stays well under the limit.
- `cargo check-win` and `cargo check-mac` must pass with zero warnings. Also `cargo clippy --workspace --all-targets -- -D warnings` and `cargo fmt --all --check`.
- Behaviour that must stay the same:
  - every existing error text (unknown flag, missing value, unknown subcommand, invalid role, ...);
  - quote handling on `view open`;
  - the `open` / `close` shortcuts (`open --help` is still a path);
  - exit codes: 0 success, 1 refused or no answer, 2 usage error.
  - The existing `args/tests.rs` and `tests/noriba_cli.rs` must pass unchanged, except where a test asserts the old `Cli::Help` shape.
- Help never contacts noriba and never needs `NORIBA_TERMINAL_ID` / `NORIBA_IPC`.
- Help lines are at most 80 columns. Long text is wrapped by hand in the table; the renderers do not wrap.
- **Sequencing with #169 (spec §5.4):**
  - This branch starts from main (v0.5.38). PR #218 (#169) adds `view open <URL>`, `view status|close --web|--file` and the URL refusals.
  - Task 5 waits until #218 is merged and folds those forms into the table.
  - The draft PR opened in Task 1 stays draft until Task 5 and Task 6 are done.
- Outward-facing docs (skills, guide) get a human spot-review before their commit (Task 4).

---

## Phase 1: Command table and renderers

### Task 1: `usage/` module with the command table and three renderers

**Files:**
- Delete: `crates/noriba-gui/src/bin/noriba-cli/usage.rs`
- Create: `crates/noriba-gui/src/bin/noriba-cli/usage/mod.rs` (types, lookup, renderers)
- Create: `crates/noriba-gui/src/bin/noriba-cli/usage/view.rs`, `usage/msg.rs`, `usage/terminal.rs` (table entries)
- Create: `crates/noriba-gui/src/bin/noriba-cli/usage/tests.rs`
- Modify: `crates/noriba-gui/src/bin/noriba-cli/main.rs`, `args.rs` (replace the `USAGE` const with `render_usage()`; behaviour unchanged in this task)

**Interfaces:**
- Produces:

```rust
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Group { View, Msg, Terminal }

impl Group {
    pub(crate) fn word(self) -> &'static str;      // "view" | "msg" | "terminal"
    pub(crate) fn summary(self) -> &'static str;   // one line for the group help
}

pub(crate) struct FlagSpec {
    pub(crate) name: &'static str,                // "--role"
    pub(crate) aliases: &'static [&'static str],  // ["--bg", "-b"]
    pub(crate) value: Option<&'static str>,       // Some("<ROLE>") or None for a switch
    pub(crate) help: &'static str,
}

pub(crate) struct ArgSpec { pub(crate) name: &'static str, pub(crate) help: &'static str }

pub(crate) struct CommandSpec {
    pub(crate) group: Group,
    pub(crate) name: &'static str,
    pub(crate) summary: &'static str,
    pub(crate) synopsis: &'static [&'static str],
    pub(crate) args: &'static [ArgSpec],
    pub(crate) flags: &'static [FlagSpec],
    pub(crate) notes: &'static [&'static str],
    pub(crate) examples: &'static [&'static str],
    pub(crate) exit: &'static str,
}

pub(crate) fn commands(group: Group) -> impl Iterator<Item = &'static CommandSpec>;
pub(crate) fn command(group: Group, name: &str) -> Option<&'static CommandSpec>;
pub(crate) fn render_command(spec: &CommandSpec) -> String;
pub(crate) fn render_group(group: Group) -> String;
pub(crate) fn render_usage() -> String;
```

- Table rows (main's forms only; Task 5 adds the #169 forms):
  - view: `open`, `goto`, `find`, `outline`, `status`, `close`
  - msg: `join`, `leave`, `status`, `list`, `send`
  - terminal: `open`, `close`

  Each flag's help line comes from today's `USAGE` text and the matching skill. For example, `msg join --raw` gets "paste the message text as is, without the sender line (for a plain shell that runs delivered commands)". `terminal open --role` gets "join messaging with this role right after the tab opens (implies --auto-enter)".

- Steps:
- [x] **Step 1: Write failing tests** in `usage/tests.rs`:
  - `every_command_help_names_its_args_flags_and_examples`: for every row, `render_command` contains the `noriba-cli <group> <name>` header, every `ArgSpec.name`, every `FlagSpec.name` and alias, every example, the `EXIT:` line and `-h, --help`.
  - `help_lines_fit_in_80_columns`: every line of every `render_command`, every `render_group` and `render_usage` has at most 80 characters (counted as chars).
  - `group_help_lists_every_child_with_its_summary`.
  - `top_level_usage_keeps_every_synopsis_and_points_at_per_command_help`: `render_usage()` contains every synopsis line, the `open` / `close` / `term` shortcut lines, `--help | -h`, `--version`, the `--` note, and `noriba-cli <command> <sub> --help`.
  - `command_lookup_finds_every_row_and_nothing_else`: also `command(Group::View, "nope") == None`.
  - `no_flag_is_listed_twice_in_a_command`.
- [x] **Step 2: Run them and see them fail to compile**: `cargo test -p noriba-gui --bin noriba-cli usage::`.
- [x] **Step 3: Implement** the types, the table and the renderers in the layout of spec §5.3:
  - The child help has a header `noriba-cli <g> <n>: <summary>`, then `USAGE:`, `ARGUMENTS:` (only when there are args), `FLAGS:` (always; `-h, --help` last), `NOTES` lines (only when there are any), `EXAMPLES:` and `EXIT:`.
  - `render_usage()` keeps today's sections and their information.
  - Replace every `USAGE` use with `render_usage()`.
- [x] **Step 4: Run** the `usage::` tests, then the whole `cargo test -p noriba-gui --bin noriba-cli` and `--test noriba_cli` (the old tests that look for `noriba-cli open` etc. still pass). Then `cargo check-win` and `cargo check-mac`.
- [x] **Step 5: Commit, push and open the draft PR**
  - Commit: `feat(cli): describe every noriba-cli command in one table and render the help from it (#221)`
  - Push: `git push origin feature/issue-221-cli-help`
  - Draft PR: `gh pr create --draft --base main --title "noriba-cli: --help for every subcommand and child command (#221)"`. The body starts with `Closes #221.` and states that the PR stays draft until #218 is merged and folded in (Task 5).

---

## Phase 2: Parser wiring

### Task 2: Parser takes its flags from the table and answers --help everywhere

**Files:**
- Modify: `crates/noriba-gui/src/bin/noriba-cli/args.rs`
- Modify: `crates/noriba-gui/src/bin/noriba-cli/main.rs`
- Create: `crates/noriba-gui/src/bin/noriba-cli/args/help_tests.rs` (registered from `args.rs` with `#[cfg(test)] mod help_tests;`)
- Modify: `crates/noriba-gui/src/bin/noriba-cli/args/tests.rs`, only where it builds `Cli::Help`

**Interfaces:**
- Consumes: `Group`, `CommandSpec`, `command()`, `commands()`, the renderers (Task 1).
- Produces:

```rust
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum HelpTopic { All, Group(Group), Command(Group, &'static str) }
// Cli::Help becomes Cli::Help(HelpTopic)
fn tokenize(spec: &CommandSpec, args: &[String]) -> Result<Tokens, Parsed>;
// `Parsed` is either a UsageError or the early `Help(Command)` answer; the
// existing value / switch / alias rules stay as they are, read from spec.flags.
```

- Steps:
- [x] **Step 1: Write failing tests** in `args/help_tests.rs`:
  - `every_child_answers_help_and_h`: for each table row, `<g> <n> --help` and `<g> <n> -h` give `Help(Command(g, n))`. Run the same through `term` for terminal.
  - `help_wins_over_other_flags_and_missing_arguments`:
    - `msg send --help` (no target), `msg join --help` (no `--role`), `msg send --role --help` and `terminal open --bogus --help` all give `Help(Command)`.
    - `view find --next --prev --help` gives `Help(Command)` too.
    - Choose and document one rule: help wins as soon as it is seen left to right, before a later bad flag. An unknown flag before `--help` is still a usage error. Pin whichever is chosen.
  - `help_after_double_dash_is_an_argument`:
    - `msg send abcdef12 -- --help` gives `MsgSend { message: Some("--help") }`.
    - `terminal open -- cmd --help` gives `command == ["cmd", "--help"]`.
    - `view find -- --help` searches for `--help`.
  - `a_flag_value_that_looks_like_help_stays_a_value`: `msg join --role r --desc -h` gives `desc == Some("-h")`. Check this against tokenize's rule that a value never starts with `--`: `-h` is a single dash, so it is a value.
  - `group_help_and_bare_group`: `view --help` / `msg -h` / `term --help` give `Help(Group)`. A bare `view` / `msg` / `terminal` gives `Err(UsageError(render_group(..)))`.
  - `view_open_help_and_paths`: `view open --help` and `view open -h` give help. `view open ./--help` gives `Open { path: "./--help" }`. The shortcut `open --help` gives `Open { path: "--help" }`.
  - `table_and_parser_agree`: for every row and every `FlagSpec`, a value flag accepts `--f v` and `--f=v`, a switch accepts `--f` and refuses `--f=x` ("takes no value"), and every alias resolves. A flag not in the row gives the existing "unknown flag" error.
  - `unknown_subcommand_lists_come_from_the_table`: the existing texts are unchanged (`view: unknown subcommand "x" (open, goto, find, outline, status, close)`).
- [x] **Step 2: Run them and see them fail**: `cargo test -p noriba-gui --bin noriba-cli help_tests`.
- [x] **Step 3: Implement**:
  - `tokenize` reads `spec.flags`; the per-call flag arrays are gone.
  - `--help` / `-h` before `--` returns the early help.
  - `parse_args` handles `[group, --help|-h, ..]` and a bare `[group]`.
  - `parse_view_open` treats a single `--help` / `-h` word as help.
  - `main.rs` prints `Help(All)` with `render_usage()`, `Help(Group)` with `render_group` and `Help(Command)` with `render_command`, all on stdout with exit 0, before the `NORIBA_TERMINAL_ID` check.
- [x] **Step 4: Run** every test of the bin (`args::tests`, `help_tests`, `usage::`), `--test noriba_cli`, then `cargo check-win`, `cargo check-mac`, clippy and fmt.
- [x] **Step 5: Commit, push and post the review verdict**
  - Commit: `feat(cli): answer --help and -h on every noriba-cli group and child command (#221)`
  - Push, then `gh pr comment <PR> --body-file <review summary>`.

### Task 3: End-to-end CLI tests and QA manifests

**Files:**
- Modify: `crates/noriba-gui/tests/noriba_cli.rs`
- Modify: `docs/qa/viewer.toml`, `docs/qa/messaging.toml`, and the manifest that holds the `terminal open` CLI rows (find it with `grep -l parse_args_terminal_open docs/qa/*.toml`; if none holds them, use `messaging.toml`, where `help_and_version_parse_first` already lives)

**Interfaces:**
- Consumes: the built `noriba-cli` binary (Tasks 1-2).

- Steps:
- [x] **Step 1: Write failing tests** in `tests/noriba_cli.rs`. Run each without `NORIBA_TERMINAL_ID` / `NORIBA_IPC`: call `env_remove` on both, so that the test also passes inside a noriba terminal.
  - `child_help_prints_on_stdout_and_exits_zero_outside_noriba`: `msg send --help`, `view open -h` and `terminal open --help` exit 0 with an empty stderr, and stdout starts with `noriba-cli <g> <n>:`.
  - `group_help_exits_zero_and_a_bare_group_exits_two`: `view --help` exits 0 with stdout listing `goto`. A bare `msg` exits 2 with stderr listing `send`.
  - `help_with_a_closed_stdout_still_exits_zero_without_panicking`: extend the existing loop so that it also runs `msg send --help`.
- [x] **Step 2: Run them and see them fail** (before Task 2 is merged into the working tree, or by reverting the `main.rs` help arms locally).
- [x] **Step 3: Make them pass.** No product change is expected after Task 2; any fix goes to `main.rs`.
- [x] **Step 4: Register every new test of Tasks 1-3** in the manifests, with `introduced = "v0.5.39"`. Run `cargo xtask qa lint`.
- [x] **Step 5: Commit, push and post the review verdict**
  - Commit: `test(cli): pin per-command --help end to end and register it in QA (#221)`

---

## Phase 3: Documentation

### Task 4: Skills and guide mention per-command --help

**Files:**
- Modify: `skills/noriba-viewer/SKILL.md`, `skills/noriba-messaging/SKILL.md`, `skills/noriba-terminal/SKILL.md`
- Modify: `docs/guide/en/viewer.md`, `docs/guide/ja/viewer.md`, `docs/guide/en/messaging.md`, `docs/guide/ja/messaging.md`
- Sync: `~/.dotfiles/claude/skills/<name>/SKILL.md` (copy, check with `diff`; commit the skill files only, never push without the user's word)

- Steps:
- [x] **Step 1:** In each skill, add one line near the command table: "`noriba-cli <group> <command> --help` prints that command's flags and examples (no noriba needed)". Check that the `allowed-tools` patterns already cover the `--help` forms (`Bash(noriba-cli terminal open *)` does). Add a pattern only where a form is not covered (for example a bare group `noriba-cli msg --help`).
- [x] **Step 2:** Guide en/ja: one sentence in the CLI section of `viewer.md` and in §4 Commands of `messaging.md`, with the same wording in both languages.
- [x] **Step 3:** Show the diff to the human for the spot-review and wait for the answer.
- [x] **Step 4:** After approval, commit and push.
  - Commit: `docs: mention per-command noriba-cli --help in the skills and guide (#221)`
  - Sync the dotfiles copies and commit them there (no push).
- [x] **Step 5:** Post a PR comment.

---

## Phase 4: Fold in #169 and finish

### Task 5: After #218 is merged, add the web-page forms to the table

**Precondition:** PR #218 (#169) is merged into main. Until then, this task does not start.

**Files:**
- Modify: `usage/view.rs`, `args.rs` (and `web.rs`, which arrives with #169), `args/help_tests.rs`, `usage/tests.rs`, `docs/qa/viewer.toml`

- Steps:
- [x] **Step 1:** Fetch, then `git merge origin/main` (no rebase of pushed history).
  - Resolve the conflicts in `args.rs` / `usage*` by moving #169's flag lists into the table: `--web` / `--file` on `view status` and `view close`.
  - Add the `view open <URL>` synopsis, argument help and URL refusals note, and its example.
- [x] **Step 2: Write failing tests:**
  - `view status --help` / `view close --help` name `--web` and `--file`, and `view open --help` names `<URL>`.
  - `table_and_parser_agree` covers the new flags.
  - #169's existing parse tests (`--web` and `--file` exclude each other; a URL takes no page) still pass.
- [x] **Step 3: Implement** the table rows. Re-check the 80-column rule.
- [x] **Step 4:** Run the bin tests, `--test noriba_cli`, `cargo xtask qa lint`, check-win / check-mac, clippy and fmt. Update the Task 4 docs if #169 changed the wording there.
- [x] **Step 5:** Commit and push.
  - Commit: `feat(cli): describe the web-page forms of view open, status and close in the command table (#221)`
  - Post a PR comment.

### Task 5b: Do not repeat ARGUMENTS / FLAGS in the child NOTES (whole-branch review M1)

Added on 2026-11-14 after the whole-branch review; the human chose to fix it in this PR.

- [x] **Step 1:** Failing test `usage::tests::usage_notes_appear_only_in_the_top_level_help`.
- [x] **Step 2:** Add `CommandSpec::usage_notes` (top-level `--help` only, printed before `notes`); move the restating lines of `msg join`, `msg send`, `view open` and `terminal open` there.
- [x] **Step 3:** QA item MSG-050; bin tests, `--test noriba_cli`, qa lint, check-win / check-mac, clippy, fmt.
- [x] **Step 4:** Commit, push, spec + quality review, PR comment.

### Task 6: Final verification and Ready for Review

- Steps:
- [ ] **Step 1:** Windows: `cargo test --workspace`, `cargo xtask qa run --gates lint,build,test,link`, check-win / check-mac, clippy and fmt.
- [ ] **Step 2:** macOS (Mac terminal via `noriba-cli msg`): `cargo test --workspace`, `cargo xtask qa run --gates lint,build,test,link`, check-mac.
- [ ] **Step 3:** By hand: run `noriba-cli msg send --help` from WSL (Windows `noriba-cli.exe`) and from a plain shell outside noriba, and check that the output is identical.
- [ ] **Step 4:** Whole-branch review, then `noriba-doc-sync`, then `gh pr ready`. The human merges.
