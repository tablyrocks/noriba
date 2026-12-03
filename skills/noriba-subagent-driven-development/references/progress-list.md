# Progress List

While a plan runs, the controller shows its progress in the lower part of the noriba sidebar with a **display-only** list (see the `noriba-list` skill). The user sees at a glance which task is done, which one is running and in which stage. The list is a courtesy: `progress.md` stays the record of truth.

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

The Step 1.6 `gh pr comment` that posts the task's review verdict prints the URL of the comment it created. The controller keeps that URL (for example in a shell variable, and in the ledger line of the task) and uses it as the done row's target: `✅ Task <N>: <name><TAB><comment URL>`.

- When there is no PR (the repository is not on GitHub, `gh` is missing, or Step 1.6 skipped the comment), the done row has **no** target: `✅ Task <N>: <name>`.
- Never use `task-<N>-report.md` as the target. The scratch folder `.superpowers/sdd/<plan-name>/` is deleted when Finish cleans the workspace, and the row stays on screen after that, so the click would end in "File not found".

### Rules for labels

- A label carries only the plan's task names and the fixed words above (`Task`, `Final whole-branch review`, `Finish`, the stage words, `stopped:`). Never put text from an Issue, a review, a finding, a worker's output or an error message in a label: the stop reason is written by the controller in a few of its own words.
- A label has no tab. Strip any tab from a task name before using it. A plan with a task name over 200 characters gets it cut to 200.
- At most 200 rows (the limit of `list set`; a plan has two fixed rows besides its tasks).
- Row text never reaches the controller's prompt, because the list is display-only. Do not drop `--display-only` to "make a row clickable"; use the `<label><TAB><target>` form for that.

## When to replace the list

Every point below is marked with one line in `SKILL.md`: `Update the progress list`.

| Where | State shown |
| :--- | :--- |
| Step 0.3 (start, and again when resuming) | All rows `⬜`; on resume, rebuilt from `progress.md` and the plan's checkboxes (see Resume) |
| Step 1.2 | The task `🔄 ... — worker` |
| Steps 1.4 and 1.5, at each verdict and each fix round | `🔄 ... — Stage 1 review, round <R>` or `Stage 2 review, round <R>` (or back to `worker` while a fix round runs) |
| Step 1.6 | The task `✅` with its comment URL as target |
| Steps 2.1 to 2.4 | `Final whole-branch review` `🔄`, then `✅` on approval |
| Step 3.3 (Finish) | `Finish` `🔄` when the integration options are shown, `✅` at the end |
| Any stopping condition (§6) | The task or phase in progress becomes `⛔ ... — stopped: <reason>` |

After the end, leave the last state on screen. The human closes the pane with its `×` button; the controller does not run `list clear`.

## Failure is not fatal

If `noriba-cli list set` fails (outside noriba, an older noriba that has no `list set`, noriba not answering), note it **once** in `progress.md` (`Progress list unavailable: <exit code>`) and go on without retrying at every step. A noriba older than `noriba-cli` ignores `--display-only` and shows a normal list with insert buttons; tell the human partner to update noriba if they see buttons.

## Resume

After a compaction or an interrupted session, rebuild the rows from `progress.md` (a task with a `complete` line is `✅`) and the plan's `- [x]` checkboxes. A task that was in progress is shown as `🔄 Task <N>: <name>` with no stage, because the stage is not recorded. The comment URL of a done task is read from the ledger line; a done task without one gets no target.

## Unattended mode

Same behaviour. Nobody is watching, but the list does no harm and helps whoever looks later.

## Ready-to-copy snippets

Build the rows with `printf` (bash) or an array of strings (PowerShell), never with `sed`: a URL contains `#` and `/`, which break a delimiter-based substitution.

### bash

```bash
PLAN_NAME="<plan-name>"
TITLE=$(printf '%s' "SDD $PLAN_NAME" | cut -c1-60)

# Done row: label, TAB, comment URL ($URL_1 is what `gh pr comment` printed for Task 1)
{
  printf '✅ Task %s: %s\t%s\n' 1 "<name of Task 1>" "$URL_1"
  printf '🔄 Task %s: %s — %s\n' 2 "<name of Task 2>" "Stage 1 review, round 1"
  printf '⬜ Task %s: %s\n' 3 "<name of Task 3>"
  printf '⬜ Final whole-branch review\n'
  printf '⬜ Finish\n'
} | noriba-cli list set --display-only --title "$TITLE" || {
  RC=$?
  grep -qs 'Progress list unavailable' ".superpowers/sdd/$PLAN_NAME/progress.md" \
    || echo "Progress list unavailable: exit $RC" >> ".superpowers/sdd/$PLAN_NAME/progress.md"
}
```

Without a PR, print the done row as `printf '✅ Task %s: %s\n' 1 "<name of Task 1>"`.

### PowerShell

```powershell
$planName = '<plan-name>'
$title = "SDD $planName"
if ($title.Length -gt 60) { $title = $title.Substring(0, 60) }

# Windows PowerShell 5 pipes ASCII to a native command by default; the marks need UTF-8.
$OutputEncoding = [System.Text.UTF8Encoding]::new($false)

# Done row: label, TAB (`t), comment URL ($url1 is what `gh pr comment` printed for Task 1)
@(
  "✅ Task 1: <name of Task 1>`t$url1"
  '🔄 Task 2: <name of Task 2> — Stage 1 review, round 1'
  '⬜ Task 3: <name of Task 3>'
  '⬜ Final whole-branch review'
  '⬜ Finish'
) | noriba-cli list set --display-only --title $title
if ($LASTEXITCODE -ne 0) {
  $ledger = ".superpowers/sdd/$planName/progress.md"
  if (-not (Select-String -Path $ledger -Pattern 'Progress list unavailable' -Quiet)) {
    Add-Content $ledger "Progress list unavailable: exit $LASTEXITCODE"
  }
}
```

Single-quoted strings keep a task name literal; use the double-quoted form only for the done row, where `` `t `` and `$url1` must be expanded, and never put text from outside the plan into it.
