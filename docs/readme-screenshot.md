# Retaking the README screenshot

`cargo xtask screenshot` stages the picture at the top of the README, so it can
be retaken whenever noriba's look changes. Design and reasons:
[the spec](superpowers/specs/2026-12-22-noriba-issue405-readme-screenshot-kit-design.md)
(Japanese).

## What the kit stages

A small TypeScript TODO app with a plan that adds tags to it, an isolated
noriba (Dark Pro, a 1600 x 1000 window) with the projects `todo-app`, `blog`
and `api-server`, and an isolated Claude Code configuration.

What you capture is real: Claude Code agents run the
`noriba-subagent-driven-development` skill and implement the plan. Nothing is
scripted and no output is faked, so every run looks a little different. A person
starts the run and picks the moment.

## Requirements

- Windows (the README screenshot is taken there) or macOS. See
  [Limits](#limits) before capturing on macOS.
- The pinned Rust toolchain (`rust-toolchain.toml`), and git. On Windows, Git
  for Windows: the demo agents run their commands in Git Bash.
- Node.js 23.6 or later.
- Claude Code and a Claude account.
- A PC with one user. The demo folder (`C:\noriba-demo` or `/tmp/noriba-demo`)
  is shared and its permissions are not restricted, so another local account
  could create it first or change what the agents read.

## Folders

| Folder | Default | What it holds |
|---|---|---|
| `<dir>` | `C:\noriba-demo` (Windows), `/tmp/noriba-demo` (macOS) | Shown on screen, so its path has no user name, and it holds no secrets |
| `<state>` | `%LOCALAPPDATA%\noriba-screenshot` (Windows), `~/Library/Application Support/noriba-screenshot` (macOS) | Per user; its path holds your user name |

`prepare` puts these in place:

- `<dir>/.noriba-screenshot-kit`: the marker. The kit removes a demo folder
  with content only when it holds this file.
- `<dir>/todo-app`: a copy of `xtask/screenshot-kit/todo-app` as a new git
  repository on `feature/tags`, with the identity `noriba demo` and commit
  signing off in the repository's own config.
- `<dir>/todo-app/.claude/skills/`: a fresh copy of the repository's `skills/`,
  so they match the `noriba-cli` of this build. They are project skills, so the
  paths the agents show hold no user name, and `.git/info/exclude` keeps them
  out of commits.
- `<state>/profile/`: the noriba dev profile (`settings.toml`,
  `workspace.toml` with a new random passcode for `todo-app`). It is recreated
  on every run.
- `<state>/claude/`: the Claude Code configuration folder. Its login is kept
  between runs.
  - `noriba-env.sh`: puts this build's `target/debug` first on the `PATH` of
    the agents' Bash commands.

## Steps

### 1. Prepare and launch

From the repository root, in any terminal:

```sh
cargo xtask screenshot prepare            # add --force to recreate a non-empty <dir>
cargo xtask screenshot launch
```

`launch` builds the debug `noriba` and `noriba-cli`, starts noriba and waits
until you close it. It removes the inherited `CLAUDE*` and `ANTHROPIC*`
variables, `NORIBA_TERMINAL_ID` and `NORIBA_IPC`, so running it from a noriba
terminal or a Claude Code session does not tie the demo to that session.

Close every debug noriba started from this checkout (for example with
`cargo run -p noriba-gui`) before `launch`. noriba allows one instance per
executable, so if `launch` returns at once, one was still running and was
brought forward instead.

All three commands accept `--dir <absolute path>` for another demo folder. Give
the same path to each of them.

Close the demo noriba before `prepare --force` or `clean`: its shells work in
the demo folder, and Windows does not remove a folder a process works in. If a
removal fails this way, close noriba and run `prepare --force` or `clean` again.

Run `launch` in a terminal of its own, not as a background command of an agent
session: it runs as long as the demo noriba does.

### 2. Log in (first time only)

In the `controller` terminal, run `claude` and log in. This configuration is
separate from your `~/.claude`: your global instructions, memory, status line
and plugins are not there.

Then run `/theme` and pick a dark theme that sits well on Dark Pro. Claude
Code paints most themes in its own RGB colours, which ignore noriba's terminal
colour scheme; the ANSI-only theme uses the scheme's colours instead. The login
and the theme are kept in `<state>`, so `prepare --force` keeps them.

### 3. Check which `noriba-cli` the agents use

In Claude Code, ask it to run `which noriba-cli` with its Bash tool. It must
print the path under this repository's `target/debug`, not an installed noriba.
Check this in the `controller` before starting the run (and see step 4 for a
worker). Typing `which` at the shell prompt tells you nothing:
`noriba-env.sh` applies only to Claude Code's Bash commands.

The output shows where your noriba checkout is, which may hold your user name,
so let it scroll out of view before capturing.

### 4. Start the tests and the run

1. In the `tests` terminal: `node --test --watch`.
2. In the `controller` terminal, in `claude`: ask it, in English, to run
   `noriba-subagent-driven-development` on `docs/plan/tags.md`, for example
   `Run noriba-subagent-driven-development on docs/plan/tags.md`. Claude Code
   names the tab after the first prompt, and the name shows in the sidebar and
   the tab header. The same goes for the `which noriba-cli` request of step 3:
   write it in English too, or skip it once it has passed.
3. Answer the questions it still has.
4. Once the first worker tab is open, you can repeat the check of step 3 there.

The plan is already open in the viewer.

## Capturing

Wait until all of these are on screen:

- about two `✅` rows in the sidebar list,
- a `🔄` row,
- the worker and the reviewer in the previews.

Capture the window only:

- Windows: `Win+Shift+S`, then the window mode.
- macOS: `⌘⇧4`, then `Space`, then click the window.

## Before publishing

Look through the whole image. None of these may be in it:

- user name (also inside paths), e-mail address, organisation,
- host name,
- passcode,
- internal project names,
- Japanese replies or emoticons, which would come from a personal Claude Code
  setup.

`which noriba-cli` shows the checkout's path (step 3). The Claude Code start
banner shows the account: capture only after it has
scrolled away, in the `controller` and in the previews.

## Limits

- macOS shows the real host name in message headers: noriba does not read it
  from `COMPUTERNAME` there, so the override to `demo-pc` is Windows only.
- On Windows, noriba's shells rebuild their environment from the registry. A
  `CLAUDE*` or `ANTHROPIC*` variable stored as a user or machine variable
  therefore comes back in them. `launch` refuses a stored user
  `CLAUDE_CONFIG_DIR`; it does not check the others.
- A PC that needs `CLAUDE_CODE_GIT_BASH_PATH` must store it as a user variable:
  `launch` removes the inherited one with the other `CLAUDE*` variables. The
  demo agents need Git Bash because their PowerShell tool is turned off
  (`CLAUDE_CODE_USE_POWERSHELL_TOOL=0`); that tool would not see this build's
  `noriba-cli`.
- The demo repository turns commit signing off and commits as `noriba demo`.

## Afterwards

1. Save the image as `docs/assets/readme-screenshot.png`, replacing the old one.
2. Stop the SDD run and close the dev noriba.
3. Remove the staged folders:

```sh
cargo xtask screenshot clean           # <dir> and <state>/profile; the Claude Code login stays
cargo xtask screenshot clean --all     # <dir> and all of <state>
```

On Windows the Claude Code login is a file in `<state>`, so `clean --all`
removes it. On macOS Claude Code keeps it in the Keychain, which the kit does
not touch: run `/logout` in the demo's Claude Code before `clean --all`.

The kit never deletes a stored passcode. On Windows, `clean` prints the
Credential Manager entry of this run and the `cmdkey /delete:...` command that
removes it. `prepare` makes a new `todo-app` each time and prints the same line
for the profile it replaces. For entries left by older runs, find them with
`cmdkey /list | findstr noriba-dev` (the list also shows the entries of your
other dev profiles). On macOS the passcodes of all dev profiles share the
keychain item `noriba-dev`, which is left alone.
