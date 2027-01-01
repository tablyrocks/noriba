---
name: noriba-list
description: Put a clickable list in the lower part of the noriba sidebar for the current terminal (`noriba-cli list set`, rows piped on stdin) or remove it (`noriba-cli list clear`). Each row opens a file or a web page in the terminal's viewer when clicked, and has a button that types the row's text at the prompt (none with `--display-only`). Use it only inside a noriba terminal, when the user asks to show, pin or list things in the sidebar or "in the list" - e.g. "サイドバーに一覧を出して", "Issue の一覧をサイドバーに", "変更したファイルをリストにして", "検索結果をサイドバーに並べて", "リストを消して", "put the open issues in the sidebar", "pin these results", "clear the list". Also use it when you want to hand the user a short set of files or links they will open one by one (review targets, failing tests, search hits). Do not use it to open one file or page (that is noriba-viewer) or to print a list in the chat.
argument-hint: "[set [--title <TEXT>] [--display-only] [-] | clear]"
allowed-tools: Bash(noriba-cli list set *), Bash(noriba-cli list clear), Bash(noriba-cli list --help), Bash(noriba-cli list -h), Bash(noriba-cli list set --help), Bash(noriba-cli list clear --help)
---

# noriba sidebar list

noriba is a native terminal app. Each terminal can hold one list, shown in the
lower part of the sidebar panel while that terminal is selected. `noriba-cli`
fills it from stdin. It is a console command already on `PATH` inside noriba
(Windows, macOS and WSL alike).

| Request | Command |
|---|---|
| Set (replace) this terminal's list | `<rows> \| noriba-cli list set [--title <TEXT>]` |
| The same, when the producer may take more than 5 s to start writing | `<rows> \| noriba-cli list set [--title <TEXT>] -` |
| A list that only shows (progress): no insert buttons, no target search | `<rows> \| noriba-cli list set [--title <TEXT>] --display-only` |
| Remove this terminal's list | `noriba-cli list clear` |
| Flags and examples | `noriba-cli list set --help` (`noriba-cli list --help` lists the commands) |

The list belongs to the terminal the command ran in. It is not saved: it is
gone when the terminal closes or noriba restarts, so build it again when needed.

**Other PCs can read it.** If the terminal joined messaging without
`--no-screen`, anyone who has the project passcode and can reach this PC can
read the list title and row text (noriba v1.2.0 or later shows them on a
remote terminal), also text that never appeared on the screen. A row's target
is not sent, but text written in a row is: a path, a URL, an issue title. A
line without a tab is shown, and sent, whole. Do not put secrets in a row;
`noriba-cli msg join --no-screen` keeps the list on this PC.

## Only when asked

Set a list only when the user asked for one in this request (or invoked
`/noriba-list`), or when the task clearly ends in "here are the things to open
next" and a list saves the user from copying paths. `list set` replaces
whatever list the terminal had, so do not overwrite a list the user set up
unless they asked. Clear a list only when the user asks or when you set it
yourself and it is no longer useful.

## Rows

One row per line on stdin. Blank lines are skipped. At most 200 rows; a label
is at most 200 characters; the title at most 60. Sending no rows clears the
list.

### `<label><TAB><target>` (say exactly what opens)

Use this form whenever you build the rows yourself. The label is what the user
reads; the target is what a click opens and what the row's button types:

- an `http://` / `https://` URL, or
- `<file>` or `<file>:<line>` (relative to your current directory; absolute
  paths work too).

```bash
printf 'Design spec\tdocs/spec.md\nEntry point\tsrc/main.rs:42\n' | noriba-cli list set --title Review
```

A target that cannot be used is an error naming the input line
(`line 2: ...`), and nothing is sent. More than one tab on a line is an error.

### A line without a tab (pipe a command's output as it is)

The whole line is the label, and noriba-cli looks for the target inside it:

1. the whole line, when it is a URL or an existing file;
2. else the first URL or existing file found in the line (the same rule noriba
   uses for clickable paths in terminal output), so `ls -l` rows, PowerShell's
   `ls` table and `grep -n` output (`src/a.rs:12: ...` opens at line 12) work;
3. else the row has no target: it is shown dimmer, a click does nothing, and
   its button still types the line.

With `--display-only` (see "Lists that only show") this search is skipped: a
line without a tab is always plain text.

```bash
git diff --name-only main | noriba-cli list set --title Changed
grep -rn "TODO" src | noriba-cli list set --title TODO
```

Such a line is never refused for its target, only for its label (too long, or a
control character). Known limit: in a table row, a file name with a space is
not found; pipe bare names instead.

### Lists that only show (progress)

Add `--display-only` when the list is a status board the user watches, not a set
of things to open or type: the progress of a plan, a checklist, a run's steps.
You will usually replace it many times while the work goes on.

```bash
printf '%s\n' '✅ Task 1: protocol' '🔄 Task 2: CLI flag' '⬜ Task 3: pane' \
  | noriba-cli list set --title "SDD progress" --display-only
```

- A row written as `<label><TAB><target>` still opens on click (a file or a URL,
  for example a report), so a display-only list can hold links.
- Mark the state with the label's first character: `✅` done, `🔄` working, `⬜` not
  started (`⛔` stopped). noriba draws no status mark of its own.
- No row has an insert button, so the row's text can never reach the prompt, and
  every row is drawn in the normal text color.
- A line without a tab is plain text: a path inside it (`src/args.rs`) does not
  become clickable.
- The scroll position is kept when a display-only list replaces a display-only
  list, so a long board does not jump to the top at every update. Replacing it
  with a normal list, or clearing it first, starts at the top.
- A noriba older than `noriba-cli` ignores the flag and shows a normal list
  (insert buttons included). Tell the user to update noriba if they see buttons.
- Replace the whole list at every change; it is the same command with the
  current rows. Leave the last state on screen when you finish: the user closes
  the pane with `×`.

### Recipes

```bash
# Open issues: the label is the number and title, a click opens the issue
gh issue list --json number,title,url \
  --jq '.[] | "#\(.number) \(.title)\t\(.url)"' | noriba-cli list set --title Issues -

# Open pull requests
gh pr list --json number,title,url \
  --jq '.[] | "#\(.number) \(.title)\t\(.url)"' | noriba-cli list set --title PRs -

# Files changed on this branch
git diff --name-only main...HEAD | noriba-cli list set --title Changed
```

PowerShell: `(ls -File).Name | noriba-cli list set`, and a tab is `` `t ``:
`"Spec`tdocs/spec.md" | noriba-cli list set`.

Use `-` with a producer that goes to the network (`gh`, `curl`): without it,
`list set` gives up when nothing arrives within 5 seconds.

## What the user sees

- A pane at the bottom of the sidebar panel headed `<TITLE> · <n>` (`LIST`
  without `--title`), at most half the panel high; longer lists scroll. Labels
  wrap to at most three lines; a longer label keeps its start and end around
  `…`, and its tooltip shows it in full.
- Clicking a row opens its target in this terminal's viewer: a file in the file
  viewer (at its line), a URL in the in-app browser. A URL row whose label is
  not the URL itself asks before navigating. A missing file shows "File not
  found".
- The button at the right of a row (none in a display-only list) types the
  row's target (for a row without a target, the line) at the terminal's
  prompt, without Enter.
- The `×` in the heading removes the list, like `list clear`.
- The pane is hidden while the sidebar is collapsed or another terminal is
  selected; the list itself stays.

Tell the user in one line what you put in the list and how many rows, and that
a click opens a row and the button types it.

## Reading the result

On success (exit 0) `list set` prints the number of rows it set on stdout, and
`list clear` prints nothing; a `list set` with no rows clears the list and prints
nothing either. Otherwise:

| Exit | stderr | What to do |
|---|---|---|
| 2 | `run this inside a noriba terminal ...` | You are not inside a noriba terminal. Do not retry. |
| 2 | `noriba-cli list set: pipe the rows on stdin, one per line: <label><TAB><target>` | stdin was a terminal: pipe the rows. |
| 2 | `noriba-cli list set: no rows arrived on stdin within 5 s ...` | The producer was slow to start: add `-`. |
| 2 | `noriba-cli list set: line N: ...` | Fix input line N (an empty label or target, more than one tab, a label or target that is too long or holds a control or hidden character, a target that is not `<file>` / `<file>:<line>` / a URL noriba can open). The message never repeats the row's text. |
| 2 | `noriba-cli list set: too many rows (N; 200 at most)` | Send fewer rows (for example `\| head -200`). |
| 2 | `noriba-cli list set: the title is ...` | Fix `--title` (60 characters at most, no control characters). |
| 2 | `noriba-cli list set: the input is not valid UTF-8` | Convert the input to UTF-8. |
| 2 | `noriba-cli list set: the list is too large (...)` | Shorten the labels or send fewer rows. |
| 1 | `noriba-cli list set: cannot read stdin: ...` | Reading stdin failed; the old list is kept. Quote the reason. |
| 1 | `list set: row N: ...` | noriba itself refused row N (counted without blank lines); the old list is kept. |
| 1 | `noriba-cli: this noriba does not support `list set` (update noriba)` | The running noriba is too old; the user needs to update it. |
| 1 | `unknown terminal` | noriba no longer knows the calling terminal; the user should reopen it. |
| 1 | `cannot communicate with noriba` / `noriba is not responding` | noriba did not answer; it may have been closed or be busy. |
| not 0 | `noriba-cli: hint: a sandbox may be keeping noriba-cli from reaching noriba ...` (a line after `cannot communicate with noriba`, or after a WSL error) | A permission error kept `noriba-cli` from noriba, and a sandbox around you may be the reason. Tell the user so, and give them the address in that line. |
| 127 / not found | `noriba-cli: command not found` | `noriba-cli` is not on PATH: noriba is probably not the host terminal. |

Report errors in a sentence, quoting the error text; do not loop on retries.
