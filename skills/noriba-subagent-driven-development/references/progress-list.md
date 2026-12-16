# Progress List

While a plan runs, the controller shows its progress in the lower part of the noriba sidebar as a **display-only** list (see the `noriba-list` skill). The user sees which task is done, which one is running and in which stage. The list is a courtesy: `progress.md` stays the record of truth.

`noriba-cli sdd plan` and `noriba-cli sdd progress` build and update it; the controller never runs `list set` itself. `<DIR>` is `.superpowers/sdd/<plan-name>`.

## Commands

- **Start**: one task label per line on stdin, then `noriba-cli sdd plan --dir <DIR>`. Blank lines are skipped and tabs removed. A label is used as written: write each task as `Task <N>: <name>` (the mark is added, the text is not). Two fixed rows follow the tasks: `Final whole-branch review` and `Finish`. The rows are kept in `<DIR>/progress-list.tsv` and shown with the title `SDD <folder name>`.
- **Update one row**: `noriba-cli sdd progress --dir <DIR> <N> <state> [--url <URL>] [--reason <TEXT>]`.
  - `<N>` counts from 1 over all rows, the two fixed rows included: Task `k` is row `k`, the final review is row `tasks + 1`, Finish is row `tasks + 2`.
  - `<state>` is `todo`, `work:<stage>`, `done` or `stopped`. `--url` goes only with `done`, `--reason` only with `stopped`.
- `sdd open --item <N> --stage <STAGE>` marks row `N` as `work:<STAGE>` right after its first message is sent, so a dispatch needs no separate `sdd progress`.
- Nothing is stored when a label is over 200 characters, holds a control or hidden format character (a bidi or zero-width one), or a URL is bad (exit 2). A `list set` failure is a note on stderr and the exit stays 0.

## Rows

| State | Shown as |
| :--- | :--- |
| Done | `✅ Task <N>: <name>`, and a click opens the `--url` |
| Working | `🔄 Task <N>: <name> — <stage>` |
| Not started | `⬜ Task <N>: <name>` |
| Stopped | `⛔ Task <N>: <name> — stopped: <reason>` |

`<stage>` is `worker`, `Stage 1 review, round <R>`, `Stage 2 review, round <R>`, `Combined review, round <R>` (a `combined` task), `inline` (an `inline` task, set with `sdd progress <N> work:inline`), `look` (a look task, set with `sdd progress <N> work:look` while the app is started and looked at) (the fixed rows use `review`, `fix`, `re-review` or `finish`). A task on a remote host shows `worker@<host>` or `review@<host>` instead of `worker` or the review stage, set with `sdd progress <N> work:worker@<host>` because no `sdd open` ran, and a fix round sets it back to `work:worker@<host>` ([peer-hosts.md](peer-hosts.md) §5).

### Rules for labels

- A label carries only the plan's task names and the fixed words (`Task`, the stage words, `stopped:`). Never put text from an Issue, a review, a finding, a worker's output or an error message in a label; the stop reason is the controller's own few words.
- Write each task label to stdin with a file tool or a quoted heredoc, never inside double quotes: a task name can hold a backtick or a `$`.
- **Keep task names short.** The limit of 200 characters applies to the whole label, including the mark and every later `— <stage>` or `— stopped: <reason>` suffix. A suffix that pushes a label past 200 characters is refused; shorten the `--stage` or `--reason`, or as a last resort run a new `sdd plan`, which resets every row. Leave about 60 characters of room.
- At most 200 rows.

### What a done row opens

The Step 1.6 `gh pr comment` prints the URL of the review comment it created; pass it as `--url`. The ledger keeps it on the line `Task <N>: review comment <URL>`. With no PR (not on GitHub, no `gh`, or the comment was skipped) mark the row `done` without `--url`; never build an empty URL. Never use `task-<N>-report.md` as the target: the scratch folder may be removed once the work is merged (Step 3.3, item 4) and the click would then end in "File not found".

## When to update

| Where | State |
| :--- | :--- |
| Step 0.3 | `sdd plan` (all rows `⬜`) |
| Step 1.2 | `sdd open --item <N> --stage worker` |
| Step 1.2 or 1.4, remote host | `sdd progress <N> work:worker@<host>` / `work:review@<host>` (no `sdd open` runs) |
| Step 1.2, `inline` task | `sdd progress <N> work:inline`, then `done` (no `--url`) |
| Step 1.1, look task | `sdd progress <N> work:look`, then `done` (no `--url`) |
| Steps 1.4 and 1.5 | `sdd open --item <N> --stage "Stage <S> review, round <R>"` (`"Combined review, round <R>"` for a `combined` task); back to `work:worker` while a fix round runs |
| Step 1.6 | `done --url <comment URL>` |
| Steps 2.1 to 2.4 | final review row `work:review`; `work:fix` / `work:re-review` during a Step 2.4 fix wave; then `done` |
| Step 3.3, first line | Finish `work:finish`, before the options are shown |
| Step 3.3, after the human's choice | Finish `done` |
| Any stopping condition | the row in progress becomes `stopped --reason "<few words>"` |

After the end, leave the last state on screen; the human closes the pane. The controller does not run `list clear`.

## Failure is not fatal

When `sdd plan` or `sdd progress` prints a `list set` note (outside noriba, an older noriba with no `list set`, noriba not answering), write `Progress list unavailable: <note>` once in `progress.md` and go on without retrying at every step. A noriba older than `noriba-cli` ignores `--display-only` and shows insert buttons; tell the human partner to update noriba if they see them.

## Resume

`sdd plan` resets every row. After a compaction or an interrupted session, run it once, then `sdd progress` for each completed task (a `complete` line in `progress.md`, its URL from the `review comment` line). A task that was in progress is shown with `work:worker`, since the stage is not recorded.

## Unattended mode

Same behaviour: nobody is watching, but the list helps whoever looks later.
