# Agent skills for noriba

Skills that teach an AI coding agent running inside a noriba terminal how to use
`noriba-cli`. Each skill is a folder with one `SKILL.md` in the
[Agent Skills](https://agentskills.io/) format (YAML frontmatter with `name` and
`description`, then Markdown instructions), so the same folder works for Claude
Code, Codex CLI and Antigravity CLI.

| Skill | What the agent learns |
|---|---|
| [`noriba-viewer`](noriba-viewer/SKILL.md) | Open a Markdown, PDF, image, Mermaid diagram (`.mmd` / `.mermaid`) or source / text file, or a web page (`noriba-cli view open <URL>`), in the viewer pane next to the terminal (`noriba-cli view open <file>`) and close it (`noriba-cli view close`, `--web` / `--file` to pick the file or the page), only when you ask for it; jump to a line, page or text match and tell you what is on screen (`noriba-cli view goto` / `find` / `outline` / `status`); read a quote you copied from the viewer (`plan.md:12 "…"`, `paper.pdf p.3 "…"`, `src/main.rs:12-20 "…"`). |
| [`noriba-messaging`](noriba-messaging/SKILL.md) | Join the project's messaging bus with a role, list the terminals, send a request to another terminal (`noriba-cli msg ...`), and handle a message that arrives with a `[noriba msg from <role>@<host> <id>]` header. |
| [`noriba-terminal`](noriba-terminal/SKILL.md) | Open a new terminal tab in the project window (`noriba-cli terminal open`) to visibly run processes, dev servers or auxiliary AI coding agents, close them when finished (`noriba-cli terminal close <id>`), and print what another terminal of the project shows (`noriba-cli terminal peek <id>`) to tell a stopped helper from a busy one. |
| [`noriba-list`](noriba-list/SKILL.md) | Put a clickable list of files and links for the current terminal in the lower part of the sidebar (`noriba-cli list set`, rows piped on stdin: `<label><TAB><target>`, or a command's output as it is) and remove it (`noriba-cli list clear`), only when you ask for it, with recipes for issues, pull requests and changed files, and `--display-only` for a list that only shows (progress). |
| [`noriba-guided-tour`](noriba-guided-tour/SKILL.md) | Tour material in the viewer one small stop at a time (a ~20-line range, a PDF page, an image or a web page): an outline first, an explanation in the chat for each stop, and after each stop a question - next, more detail or end, or type your own question - that waits for your answer. Fires on requests such as 「順番に見せながら解説して」 or "walk me through", only inside noriba. |
| [`noriba-subagent-driven-development`](noriba-subagent-driven-development/SKILL.md) | Run an implementation plan with worker and reviewer agents in visible noriba tabs (`noriba-cli terminal open --background`), hand off work and verdicts over messaging (`noriba-cli msg send`), through the `noriba-cli sdd` helpers (`open`, `send`, `wait`, `close`, `plan`, `progress`, `hosts`; `wait` needs a noriba with `terminal peek`, v0.14.0+, to see a tab's screen), and stop for your decision before anything is merged. Project-agnostic: it reads each project's own rules into a Project Profile. When other PCs are on the bus it asks which of them it may use, and checks each one before use. It talks to you in your language, takes Work / Non-Work from a clear statement in the project's instructions, checks free disk between tasks, adds a task that runs the app and looks at it to a plan that changes the UI (on your yes), and offers to remove its scratch folder after the merge. With `--unattended <answers-file>` it runs with no human present, answering its questions from the file or aborting, and still never merges. It shows its progress in a display-only sidebar list (`noriba-cli list set --display-only`). |

The skills only work inside a noriba terminal: noriba puts `noriba-cli` on the
`PATH` of every shell it starts (PowerShell, WSL, zsh / bash). Messaging, and
`terminal open --role`, also need a passcode on the noriba project (the same one
on every machine); see [Terminal messaging](../README.md#terminal-messaging).

## Installing

Install the skills for your user, not for one repository: the agent should be
able to use them whatever project it is working in. Put each skill folder
(`noriba-viewer/`, `noriba-messaging/`, `noriba-terminal/`, `noriba-list/`, `noriba-guided-tour/`,
`noriba-subagent-driven-development/`) in your agent's user skills directory:

| Agent | User skills directory |
|---|---|
| Claude Code | `~/.claude/skills/<name>/` |
| Codex CLI | `~/.agents/skills/<name>/` |
| Antigravity CLI | `~/.gemini/config/skills/<name>/` |

A symbolic link to this checkout keeps the skills in step with `git pull`; a
copy works too but has to be refreshed after each noriba update. Start a new
agent session afterwards so the skills are discovered (`/skills` lists them in
each CLI).

### macOS / Linux

From the root of this repository (replace `~/.claude/skills` with the directory
of your agent):

```sh
mkdir -p ~/.claude/skills
for s in noriba-viewer noriba-messaging noriba-terminal noriba-list noriba-guided-tour noriba-subagent-driven-development; do
  ln -s "$PWD/skills/$s" ~/.claude/skills/$s
done
```

### Windows (PowerShell)

From the root of this repository. Creating symbolic links needs Developer Mode
(Settings > System > For developers) or an elevated shell; without either, use
`Copy-Item -Recurse` instead of `New-Item`.

```powershell
$dest = "$HOME\.claude\skills"
New-Item -ItemType Directory -Force $dest | Out-Null
foreach ($s in 'noriba-viewer', 'noriba-messaging', 'noriba-terminal', 'noriba-list', 'noriba-guided-tour', 'noriba-subagent-driven-development') {
  New-Item -ItemType SymbolicLink -Path "$dest\$s" -Target "$PWD\skills\$s"
}
```

Inside WSL, use the macOS / Linux commands for an agent that runs in WSL.

## Notes

- `argument-hint` and `allowed-tools` in the frontmatter are Claude Code
  fields: `allowed-tools` lets the skill run its `noriba-cli` commands without
  a permission prompt. Other agents ignore fields they do not know.
- The skills are written in English. Their descriptions also match Japanese
  requests such as 「ビューアで開いて」, and the messaging skill writes a request
  to another terminal in the language you use with the agent.
- They change together with `noriba-cli`: use the skills from the same noriba
  version as the app you run.
