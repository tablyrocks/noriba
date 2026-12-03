# Progress List

While a plan runs, the controller shows its progress in the lower part of the noriba sidebar with a **display-only** list (see the `noriba-list` skill). The user sees at a glance which task is done, which one is running and in which stage. The list is a courtesy: `progress.md` stays the record of truth.

## Contents

- [Command](#command)
- [Rows](#rows) (what a done row opens, rules for labels)
- [Keeping the comment URL](#keeping-the-comment-url)
- [When to replace the list](#when-to-replace-the-list)
- [Failure is not fatal](#failure-is-not-fatal)
- [Resume](#resume) and [Unattended mode](#unattended-mode)
- [Ready-to-copy snippets](#ready-to-copy-snippets) (bash, PowerShell)

## Command

```
<rows on stdin> | noriba-cli list set --display-only --title "SDD <plan-name>"
```

- The title is `SDD <plan-name>`, cut to 60 characters (the limit of `--title`).
- The list always uses `--display-only`: no row has an insert button, so nothing in it can ever be typed at the controller's prompt, and every row is drawn in the normal text color. A line without a tab is plain text (no target search); a line written as `<label><TAB><target>` still opens on click.
- `list set` replaces the whole list, so every update sends all rows again. A display-only list that replaces a display-only list keeps its scroll position.

## Rows

One row per plan task, in plan order, then two fixed rows. The mark is the first character of the label.

| State | Row |
| :--- | :--- |
| Done | `✅ Task <N>: <name>` + TAB + the URL of that task's review comment on the PR (see below) |
| Working | `🔄 Task <N>: <name> — <stage>` |
| Not started | `⬜ Task <N>: <name>` |
| Stopped | `⛔ Task <N>: <name> — stopped: <reason in a few words>` |
| Last two rows | `Final whole-branch review` and `Finish`, each with the same marks (`⬜` / `🔄` / `✅` / `⛔`) |

`<stage>` is one of `worker`, `Stage 1 review, round <R>`, `Stage 2 review, round <R>`.

### What a done row opens

The Step 1.6 `gh pr comment` that posts the task's review verdict prints the URL of the comment it created. The controller keeps that URL (see [Keeping the comment URL](#keeping-the-comment-url)) and uses it as the done row's target: `✅ Task <N>: <name><TAB><comment URL>`.

- When there is no PR (the repository is not on GitHub, `gh` is missing, or Step 1.6 skipped the comment), the done row has **no** target: `✅ Task <N>: <name>`.
- Never use `task-<N>-report.md` as the target. The scratch folder `.superpowers/sdd/<plan-name>/` is deleted when Finish cleans the workspace, and the row stays on screen after that, so the click would end in "File not found".

### Rules for labels

- A label carries only the plan's task names and the fixed words above (`Task`, `Final whole-branch review`, `Finish`, the stage words, `stopped:`). Never put text from an Issue, a review, a finding, a worker's output or an error message in a label: the stop reason is written by the controller in a few of its own words.
- **Names go in single quotes, never double quotes.** A task name can hold a backtick, a `$` or a `"` (for example ``CLI `--display-only` and row parsing``); inside double quotes bash and PowerShell would run or expand it. Write an apostrophe in a name as `'\''` in bash and as `''` in PowerShell.
- A label has no tab. Strip any tab from a task name before using it.
- The limit of 200 characters applies to the **whole label** (mark, `Task <N>: `, name and ` — <stage>`), not to the name alone. Shorten the name so the whole label fits; a label over 200 characters makes `list set` refuse the entire list.
- At most 200 rows (the limit of `list set`; a plan has two fixed rows besides its tasks).
- Row text never reaches the controller's prompt, because the list is display-only. Do not drop `--display-only` to "make a row clickable"; use the `<label><TAB><target>` form for that.

## Keeping the comment URL

Shell variables do not survive between tool calls, so the ledger is the store. Step 1.6 item 5 already posts the review comment with this snippet, capturing the URL that `gh pr comment` prints and appending the line to `progress.md` **only when a URL came back**. Post the comment once, with this form; do not post a second one:

```bash
LEDGER=".superpowers/sdd/<plan-name>/progress.md"
URL=$(gh pr comment <PR_NUMBER> --body-file - <<'EOF'
### Task <N> Review Complete: <Title>
- **Spec Compliance**: PASS
- **Code Quality**: PASS
- Commits: `<base7>..<head7>`
EOF
) && [ -n "$URL" ] && echo "Task <N>: review comment $URL" >> "$LEDGER"
```

- The body goes in through a **quoted heredoc** (`<<'EOF'` with `--body-file -`), never in double quotes after `--body`: the body holds the plan's task name, and a backtick or `$` in it would run as a command. The same applies to the comment Step 1.6 posts, whichever way it is written.
- When `gh` fails or prints nothing, no line is written, and the done row has no target. A `review comment` line with no URL after it is treated the same way: never build a `<label><TAB>` row with an empty target, because `list set` refuses an empty target and rejects the whole list.
- Every later rebuild of the rows (next update, resume, Step 3.3) reads each done row's target from the line `Task <N>: review comment <URL>`. This line is separate from the `Task <N>: complete (...)` line, which Step 1.6 item 3 writes before the comment exists.

## When to replace the list

Every point below is marked with one line in `SKILL.md`: `Update the progress list`.

| Where | State shown |
| :--- | :--- |
| Step 0.3 (start, and again when resuming) | All rows `⬜`; on resume, rebuilt from `progress.md` and the plan's checkboxes (see Resume) |
| Step 1.2 | The task `🔄 ... — worker` |
| Steps 1.4 and 1.5, at each verdict and each fix round | `🔄 ... — Stage 1 review, round <R>` or `Stage 2 review, round <R>` (or back to `worker` while a fix round runs) |
| Step 1.6 | The task `✅` with its comment URL as target |
| Steps 2.1 to 2.4 | `Final whole-branch review` `🔄`, then `✅` on approval |
| Step 3.3 (Finish), first line | `Finish` `🔄`, sent before the integration options are presented |
| Step 3.3 Case A (finishing skill), after it returns | `Finish` `✅` (the ledger is still there; same final-update rules) |
| Step 3.3 Case B (native protocol), in item 4 | `Finish` `✅`, sent after the human's choice is done and **before** "Clean Workspace Scratch" removes the scratch folder |
| Any stopping condition (§6) | The task or phase in progress becomes `⛔ ... — stopped: <reason>` |

At Step 3.3 read the done rows' URLs from `progress.md` before the scratch folder is removed. The final `✅` update writes nothing to the ledger: if `list set` fails then, only say so in the conversation.

After the end, leave the last state on screen. The human closes the pane with its `×` button; the controller does not run `list clear`.

## Failure is not fatal

If `noriba-cli list set` fails (outside noriba, an older noriba that has no `list set`, noriba not answering), note it **once** in `progress.md` (`Progress list unavailable: <exit code>`) and go on without retrying at every step. The snippets below do this. A noriba older than `noriba-cli` ignores `--display-only` and shows a normal list with insert buttons; tell the human partner to update noriba if they see buttons.

## Resume

After a compaction or an interrupted session, rebuild the rows from `progress.md` (a task with a `complete` line is `✅`, its target from its `review comment` line) and the plan's `- [x]` checkboxes. A task that was in progress is shown as `🔄 Task <N>: <name>` with no stage, because the stage is not recorded.

## Unattended mode

Same behaviour. Nobody is watching, but the list does no harm and helps whoever looks later.

## Ready-to-copy snippets

Build the rows with `printf` (bash) or an array of strings (PowerShell), never with `sed`: a URL contains `#` and `/`, which break a delimiter-based substitution. Every task name is in single quotes (see Rules for labels); the examples show the apostrophe escape in Task 2.

### bash

```bash
PLAN_NAME='<plan-name>'
LEDGER=".superpowers/sdd/$PLAN_NAME/progress.md"
TITLE="SDD $PLAN_NAME"; TITLE=${TITLE:0:60}   # bash cuts by characters (cut -c counts bytes on some systems)

# Done row: label, TAB, comment URL ($URL_1 is the Task 1 `review comment` line of the ledger)
{
  printf '✅ Task %s: %s\t%s\n' 1 '<name of Task 1>' "$URL_1"
  printf '🔄 Task %s: %s — %s\n' 2 'name with an apostrophe: don'\''t' 'Stage 1 review, round 1'
  printf '⬜ Task %s: %s\n' 3 '<name of Task 3>'
  printf '⬜ Final whole-branch review\n'
  printf '⬜ Finish\n'
} | noriba-cli list set --display-only --title "$TITLE" || {
  RC=$?
  grep -qs 'Progress list unavailable' "$LEDGER" \
    || echo "Progress list unavailable: exit $RC" >> "$LEDGER"
}
```

Without a PR, print the done row as `printf '✅ Task %s: %s\n' 1 '<name of Task 1>'`. At the final Step 3.3 update drop the `|| { ... }` part (the ledger is gone or about to go).

### PowerShell

```powershell
$planName = '<plan-name>'
$ledger = ".superpowers/sdd/$planName/progress.md"
$title = "SDD $planName"
if ($title.Length -gt 60) { $title = $title.Substring(0, 60) }

# Windows PowerShell 5 pipes ASCII to a native command by default; the marks need UTF-8.
$OutputEncoding = [System.Text.UTF8Encoding]::new($false)

# Done row: label, TAB, comment URL ($url1 is the Task 1 `review comment` line of the ledger).
# The name stays in single quotes and is never interpolated; the TAB is added with +.
@(
  ('✅ Task 1: <name of Task 1>' + "`t" + $url1)
  '🔄 Task 2: name with an apostrophe: don''t — Stage 1 review, round 1'
  '⬜ Task 3: <name of Task 3>'
  '⬜ Final whole-branch review'
  '⬜ Finish'
) | noriba-cli list set --display-only --title $title
# $LASTEXITCODE is not set when noriba-cli is not found, so test $? too.
if (-not $? -or $LASTEXITCODE -ne 0) {
  $code = if (Get-Command noriba-cli -ErrorAction SilentlyContinue) { $LASTEXITCODE } else { 'noriba-cli not found' }
  if (-not (Select-String -Path $ledger -Pattern 'Progress list unavailable' -Quiet -ErrorAction SilentlyContinue)) {
    Add-Content $ledger "Progress list unavailable: exit $code"
  }
}
```

Without a PR, drop the `+ "`t" + $url1` part. At the final Step 3.3 update drop the `if (...) { ... }` part.
