# Using the sidebar list

How to use the sidebar list (`noriba-cli list`): a list of files and links for one terminal, shown in the lower part of the sidebar panel and filled from the command line (#298).

## 1. What the sidebar list is for

- Each terminal can hold **one list**. It is shown at the bottom of the sidebar panel while that terminal is selected.
- You fill it by piping lines into `noriba-cli list set`. noriba only provides the container: what goes in is up to you (or your AI agent).
- **Clicking a row** opens what it names in that terminal's viewer: a file in the file viewer, a web page in the in-app browser.
- **The button at the right of a row** (except in a [display-only list](#33-display-only-lists---display-only)) types the row's target at the terminal's prompt, without Enter. For an issue, that is its URL, ready to hand to an agent.

For example:

- The open issues or pull requests of the repository, one click away from the browser pane.
- The files changed on the branch, to review one by one.
- Search hits (`grep -n`), each opening at its line.
- A reading list an agent prepared for you.

## 2. Setting and clearing the list

Run `noriba-cli` inside a noriba terminal (PowerShell / WSL / zsh / bash; noriba puts it on `PATH`).

```sh
ls docs/*.md | noriba-cli list set --title Docs     # set (replace) this terminal's list
noriba-cli list clear                               # remove it
noriba-cli list set --help                          # flags and examples
```

- `list set` reads the rows from stdin and **replaces the whole list**. Sending no rows clears it.
- `--title <TEXT>` sets the heading (default `LIST`; 60 characters at most).
- Without input, `list set` gives up when nothing arrives on stdin within 5 seconds. Add `-` (`... | noriba-cli list set -`) to wait as long as it takes, for a slow producer such as `gh`.
- The list is **not saved**: it is gone when the terminal closes or noriba restarts. Run the command again to rebuild it.

## 3. Rows

One row per line. Blank lines are skipped. A list holds at most 200 rows and a label at most 200 characters.

### 3.1 `<label><TAB><target>`: say exactly what opens

The text before the tab is shown; the text after it is what a click opens and what the button types. A target is an `http://` / `https://` URL, or `<file>` or `<file>:<line>` (a relative path is taken from the directory you ran the command in).

```sh
gh issue list --json number,title,url \
  --jq '.[] | "#\(.number) \(.title)\t\(.url)"' | noriba-cli list set --title Issues -
```

A target noriba cannot use is an error that names the input line (`line 2: ...`), and nothing changes.

### 3.2 A line without a tab: pipe a command's output as it is

The whole line is shown, and `noriba-cli` looks for the target inside it:

1. the whole line, when it is a URL or an existing file;
2. else the first URL or existing file found in the line, by the same rule noriba uses for clickable paths in terminal output;
3. else the row has no target.

So these work without any formatting:

```sh
ls | noriba-cli list set                  # PowerShell's table or ls -l: each row finds its file
grep -rn "TODO" src | noriba-cli list set --title TODO      # each row opens at its line
git diff --name-only main | noriba-cli list set --title Changed
```

A row without a target (a table header, a folder, a line of plain text) is shown **dimmer**. Clicking it does nothing; its button types the whole line. A [display-only list](#33-display-only-lists---display-only) does not look for a target at all.

Limits to know:

- In a table row, a file name that contains a space is not found. Pipe bare names instead (PowerShell: `(ls -File).Name | noriba-cli list set`).
- A file must exist when the list is set to be found this way. With a tab, the target is taken as written and checked when you click.

### 3.3 Display-only lists (`--display-only`)

For a list that only shows something, such as the progress of a job, add `--display-only`:

```sh
printf '%s\n' '✅ Task 1: protocol' '🔄 Task 2: CLI flag — src/args.rs' '⬜ Task 3: pane' \
  | noriba-cli list set --title "SDD progress" --display-only
```

What changes:

- A row written as `<label><TAB><target>` **still opens on click** (a file or a URL, for example a report), so a display-only list can hold links.
- **No button** at the right of the rows, so nothing can be typed at the prompt by mistake. The label gets that width and wraps less often.
- **No target search**: a line without a tab is plain text, so `src/args.rs` above does not turn into a clickable file.
- **Normal text color** for every row, since none of them looks disabled.
- **The scroll position is kept** when another display-only list replaces this one, so a long list that you update often does not jump back to the top. Replacing it with a normal list, or clearing it first, starts at the top again.

## 4. Using the pane

- The pane is headed `<TITLE> · <number of rows>`. It is as tall as its rows, up to half of the panel; a longer list scrolls with the wheel.
- A label wraps to at most three lines. A longer one keeps its beginning and its end around `…`; hover the row to read it in full in a tooltip.
- **Click a row**: its target opens in this terminal's viewer.
  - A file opens in the file viewer, at its line when one was given. A missing file shows "File not found". A folder or a file of another kind asks before opening it outside noriba, as a clicked path in the terminal does.
  - A URL opens in the in-app browser. When the row's label is not the URL itself, noriba first shows where it goes and asks. Shift+click sends it the other way (to the OS browser when noriba is the default, and back).
- **Click the button** at the right of a row (a display-only list has none): the row's target is typed at the prompt of this terminal, as written, without Enter. The keyboard goes to the terminal so you can keep typing. Whatever program is running in the terminal receives the text.
- **Click `×`** in the heading: the list is removed, like `noriba-cli list clear`.
- The pane is hidden while the sidebar is collapsed and while another terminal is selected. The list stays and comes back with its terminal.

### 4.1 The list of a terminal on another PC (v1.2.0)

When a terminal is joined to [messaging](messaging.md) and shares its screen, another PC that selects it as a remote terminal sees its list too.

- The other PC gets the list's title and the text shown on each row, not what a row opens or what its button types. A row written without a tab is shown whole, so a path or URL written in it is sent.
- The text is sent to every PC that shows this terminal, in its preview row or as the selected terminal. It is displayed only while the terminal is selected.
- Anyone who has the project passcode and can reach the PC can read that text, also text that never appeared on the screen.
- There it is view-only: scrolling and the tooltip. There are no `×` and no insert buttons, and a click does nothing.
- It follows every replacement and removal.
- Join with `--no-screen` to keep the list on this PC.
- Both PCs need noriba v1.2.0 or later.

## 5. Asking an AI agent

With the `noriba-list` skill installed (see [`skills/README.md`](../../../skills/README.md)), an agent running in a noriba terminal can fill the list for you:

- "Put the open issues in the sidebar."
- "List the files you changed in the sidebar so I can review them."
- "Clear the list."

## 6. When something goes wrong

| Message | Meaning |
|---|---|
| `noriba-cli list set: pipe the rows on stdin, one per line: <label><TAB><target>` | Nothing was piped in. |
| `noriba-cli list set: no rows arrived on stdin within 5 s ...` | The producer was slow to start. Add `-`. |
| `noriba-cli list set: line N: ...` | Input line N cannot be used (an empty label or target, more than one tab, too long, a control or hidden character, a target that is neither a file nor a URL noriba can open). The message does not repeat the row's text. |
| `noriba-cli list set: too many rows (N; 200 at most)` | Send fewer rows. |
| `list set: row N: ...` | noriba itself refused row N. The previous list is kept. |
| `run this inside a noriba terminal ...` | The command was run outside noriba. |
| An insert button still shows after `--display-only` | The running noriba is older than `noriba-cli`: it ignores the flag and shows a normal list. Update noriba. |

Exit codes are those of the other `noriba-cli` commands: `0` success, `1` refused or no answer from noriba, `2` a usage or input error.
