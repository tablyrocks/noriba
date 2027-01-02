# Terminal messaging guide

How to use the feature that lets noriba terminals send text to each other across a LAN (`noriba-cli msg`). It arrived in v0.5.4, v0.5.7 added a header that names the sender, v0.5.15 shows the joined terminals of other machines in your own noriba, v0.5.17 lets you type a reply into them, v0.5.31 synchronizes seen/acknowledgment status, v0.5.35 persists joins and adds remote scrollback, v0.5.36 supports synchronous joining via `noriba-cli terminal open --role`, and v1.2.0 shows a remote terminal's sidebar list.

## 1. What messaging does

- Terminals of the same noriba project can send text to each other. No server is needed: noriba finds the machines on the same LAN through mDNS and connects to them directly.
- A delivered message is **pasted into the receiving terminal as if it had been typed**. Depending on how the receiver joined, Enter is pressed too, so the text runs right away.
- When an AI agent (Claude Code, Codex CLI, Antigravity CLI and so on) runs in the receiving terminal, the delivered text becomes a request (a prompt) to that agent.
- A joined terminal also **shows up in the other machines' noriba**: its screen, its sidebar list (v1.2.0), and a ✋ badge and an OS notification when its agent waits for you. From there you can type a short reply into it (see "8. Remote terminals").

For example:

- An agent on Windows asks an agent on a Mac: "run the tests on macOS and send me the results".
- You ask the agent on a benchmarking machine to hand in its measurements.
- You broadcast a notice to several terminals at once.
- Sitting at Windows, you see that Claude Code on the Mac stopped at a permission prompt, and answer it without walking to the Mac.

## 2. Before you start

### Requirements

- The machines are on **the same LAN**. Machines on different networks work too with Tailscale (or another VPN that gives each PC its own address on a `/32` interface); see "9. Using noriba over Tailscale". Then the mDNS line below does not apply.
- The LAN passes **mDNS (multicast, UDP 5353)**. Networks that keep devices from talking to each other, such as many guest Wi-Fi networks, do not work.
- The machines can talk over **IPv4**. noriba listens on IPv4 only.
- Every machine's noriba uses **a project with the same name**.

### Give the project a passcode

Messaging works only in a project that has a passcode.

1. Open the **New Project** or **Edit Project** dialog (the Edit dialog is titled **Edit project**).
2. Enter a passcode in **Passcode (optional)**. The input method (IME) is off while this field has the focus, so type the passcode in direct input; it shows as dots (since v0.14.0).
3. Use **the same project name and the same passcode** on every machine that should talk.

The encryption key is derived from the passcode and the project name, so machines whose name or passcode differ cannot connect to each other. The passcode must meet these requirements, and the dialog does not save one that does not (the reason is shown in red under the field in New Project, and right of the **Other PCs** heading in Edit Project):

- 10 characters or more (surrounding spaces are dropped, and the text is normalized, so a Japanese passcode typed on a Mac and on Windows is the same);
- not a commonly used password (a built-in list of 10,000, in any letter case);
- not the project name, and not containing it when the name has 4 or more characters.

The **Generate** button fills the field with a random passcode (20 characters in groups of 5 with hyphens, for example `abcde-fghjk-mnpqr-stuvw`). It stays readable until you edit the field, so you can copy it for the other machines; type the hyphens too. Two projects whose names are the same after normalization (letter case, composed and decomposed characters) cannot exist together, and messaging stays off in an existing pair until one is renamed.

A passcode stored by an older noriba that does not meet the requirements stays in the credential store but messaging does not start for that project (its saved joins wait). noriba tells you once per run with an OS notification, and the project settings show the reason; change the passcode there and messaging comes back. `msg leave` still works meanwhile.

noriba keeps the passcode in the OS credential store (Windows Credential Manager, macOS login keychain), not in `workspace.toml`. A passcode saved in `workspace.toml` by an older noriba is moved there at the next start.

In a project without a passcode, `msg join`, `msg status`, `msg list` and `msg send` all fail with `no passcode configured for this project`.

## 3. Try it in five minutes

This example uses a Windows machine (A) and a Mac (B). Give the same project the same passcode in noriba on both.

**In a terminal on B (Mac)**, join so that it can receive:

```sh
noriba-cli msg join --role mac
```

**In a terminal on A (Windows)**, check that B can be seen:

```sh
noriba-cli msg list
```

```
ID                                   ROLE            HOST            PORT
----------------------------------------------------------------------------
35b404f4-b951-425d-9ccf-9c5edd03a6d7 mac             my-macbook      55029
```

**Send from A to B:**

```sh
noriba-cli msg send --role mac "echo hello from windows"
```

```
Message delivered to 1 terminal(s)
```

These two lines are pasted into B's terminal. B joined without `--auto-enter`, so Enter is not pressed: read the text, then press Enter yourself to run it.

```
[noriba msg from -@DANDY ae800694-f7ae-42cd-9c9d-1560e7ff05bd]
echo hello from windows
```

`DANDY` is A's machine name and the last 36 characters are the ID of A's terminal. A has not joined, so the role in the header is `-`. To get replies from B, join on A as well (see "4.1 join").

## 4. Commands

`noriba-cli` works only inside a noriba terminal (PowerShell, WSL, zsh or bash alike: noriba puts it on the `PATH`). Run outside noriba, it prints `run this inside a noriba terminal (...)`.

A flag takes its value as the next word (`--role mac`) or as `--role=mac`. Nothing after `--` is read as a flag, so send a message that starts with `-` like this: `noriba-cli msg send --role mac -- -v`. A lone `-` is the exception: it always means "read the message from standard input" (see [Passing the message](#passing-the-message)).

`noriba-cli msg <command> --help` (or `-h`) prints the flags and examples of one command, and `noriba-cli msg --help` lists the commands. Help works anywhere, also outside noriba.

### 4.1 join

```sh
noriba-cli msg join --role <role> [--desc <text>] [--auto-enter] [--raw] [--no-screen]
```

Joins this terminal to messaging. **Only a joined terminal receives messages.**

| Option | Meaning |
|---|---|
| `--role <role>` (required) | The name of this terminal's role. Senders can address it with `--role`. For example: `mac`, `win`, `builder`, `claude` |
| `--desc <text>` | A description. For now it only shows in `msg status` |
| `--auto-enter` | Press Enter after pasting a delivered message (see "5.2 Auto-enter and paste only") |
| `--raw` | Paste only the text, without the sender header (see "7. Sending commands to a plain shell") |
| `--no-screen` | Keep this terminal's screen private. Other machines' noriba still list it with its state (such as ✋ waiting), but do not see its screen, its sidebar list or the agent's notification text and cannot type replies into it (see "8. Remote terminals"). `noriba-cli terminal peek` on this PC refuses it too (#383) |

- Running `join` again in the same terminal replaces its earlier registration. To change the role or `--auto-enter`, just `join` again.
- Joins are saved per terminal in `workspace.toml` (v0.5.35). When noriba starts or restores a project, all saved joined terminals automatically rejoin messaging.
- Closing a terminal removes its join automatically. When you change the project's name or passcode to another value, the joined terminals are registered again with the new settings and stay joined. Clearing the passcode removes every join of that project.
- There is no rule on the characters of a role, but spaces, `@` and `]` make the header hard to read, so letters, digits and `-` are the safe choice.

### 4.2 leave

```sh
noriba-cli msg leave
```

Removes this terminal's join. Running it in a terminal that has not joined is not an error.

### 4.3 status

```sh
noriba-cli msg status
```

When joined:

```
Joined: true
Role: mac
Auto-Enter: ON
Sender-Header: ON
Screen: shared
Viewers: 1
Description: macOS build machine
```

- `Auto-Enter` shows whether the terminal joined with `--auto-enter`; `Sender-Header` shows whether it joined without `--raw` (whether a header is pasted).
- `Screen` is `shared`, or `off` when the terminal joined with `--no-screen`. `Viewers` is the number of other machines' noriba watching this project's terminals right now.
- `Description` appears only when `--desc` was given.
- When the host has something to report, `status` adds more lines: `Incoming-Dropped: N` (messages dropped because the queue was full), `Epoch-Discards: N` (reports dropped after the project's passcode or name changed) and one `Route-Refused: <address> (<reason>)` line for each address whose route was refused. The reason is `route leaves the LAN` (the route goes through a VPN), `route leaves the tunnel` (a named address that would not go through the tunnel; see "11. Troubleshooting"), `network interface list unavailable` or `connection source address changed`.

When not joined, `Joined: false` and `Role: none` are printed, followed by the extra lines above when the host has something to report.

### 4.4 list

```sh
noriba-cli msg list [--role <role>]
```

Lists the joined terminals of the same project in an `ID` / `ROLE` / `HOST` / `PORT` table: the terminals of this noriba, and the terminals of other machines that **proved they know the passcode** by an authenticated connection (since v0.14.0). A machine that merely announces itself on the LAN, or one with another passcode, gets no row. noriba keeps connected to the other machines all the time, so the answer comes at once (it waits a moment only while it knows no machine at all, for example right after noriba starts). When nobody is found, only the header lines are printed.

Below the table, noriba may add one or two footer lines: `N unauthenticated candidate(s) (attempt stop a, budget wait b, connecting c)` counts machines it found but could not authenticate yet (another passcode, a stopped address, a connection in progress), and a `*` before the HOST of a row marks a terminal of another machine that has the same ID as one of this noriba (a footer line under the table says so): it cannot be addressed by ID, so send to it by role. An empty role prints as `?`.

- `--role` keeps only the terminals with that role (case-insensitive).
- It also works from a terminal that has not joined.

### 4.5 send

```sh
noriba-cli msg send (<ID> | --role <role> | --all) [<message>] [--no-enter] [--wait <secs>]
```

#### Choosing the destination

| Target | Who receives it |
|---|---|
| `<ID>` | The terminal with that ID. Use the 36-character ID from `msg list`, or a prefix of **at least 8 characters**. A prefix that matches two or more terminals sends to nobody |
| `--role <role>` | **The first terminal of that role that answers**, and only that one. When several terminals share the role and you mean a particular one, use its ID |
| `--all` | Every joined terminal of the project |

`<ID>` and `--role` cannot be combined.

#### Passing the message

- A short one-line message can be given as an argument.
- For a long message, or one with quotes, `$` or backquotes, pass it on **standard input**. Without a message argument, the text is read from stdin, and one trailing newline is dropped.

```sh
noriba-cli msg send --role mac <<'EOF'
Run cargo test -p noriba-render on macOS and reply to role win
with the result (PASS / FAIL and the names of failing tests).
EOF
```

- Without a message argument, stdin has 5 seconds to deliver its first data or to end. A heredoc, a file or an `echo` arrives at once, so this only matters when nothing is connected to stdin that will ever write: the command then stops with `no message arrived on stdin within 5 s` and sends nothing. Once the first data has arrived, the rest is read however long it takes.
- To wait for a slow command, pass `-` as the message: `slow-command | noriba-cli msg send --role mac -` reads stdin until it ends, with no time limit.
- With any other message argument, stdin is not read.
- An empty message is refused (`the message is empty`).

#### Options

| Option | Meaning |
|---|---|
| `--no-enter` | Never press Enter on the receiving side, even if it joined with `--auto-enter`. Use it when the text should be checked or edited there before it runs |
| `--wait <secs>` | The longest time to spend looking for the destination. The default is 2 seconds, kept within 1 to 3 seconds (`--wait 10` means 3). Without `--all`, the search stops as soon as a destination is found. **It is not a wait for the reply** |

On success it prints `Message delivered to N terminal(s)`. That means the other machine received the message, not that the agent there has finished the request. A reply, if any, arrives later in your own terminal as a new message.

A terminal that has not joined can send too. The header then shows the role as `-`, and the receiver cannot send a reply back to it.

## 5. How a delivered message looks

### 5.1 The sender header

A delivered message is typed in as one paste: a one-line header that names the sender, followed by the text.

```
[noriba msg from <role>@<host> <ID>]
<text>
```

- `<role>` is the role the sender joined with, `<host>` the sender's machine name, and `<ID>` the ID (36 characters) of the sender's terminal.
- An unknown value shows as `-`. For example, a message from a terminal that has not joined has `-` as its role.
- Send to the ID in the header with `noriba-cli msg send <ID> ...` to reply to that terminal (when it has joined).

To receive the text without the header, join with `--raw`.

### 5.2 Auto-enter (⚡) and paste only (⏸️)

Enter is pressed only when **the receiver joined with `--auto-enter` and the sender did not pass `--no-enter`**.

| Receiver | Sender | Result |
|---|---|---|
| with `--auto-enter` | without `--no-enter` | Pastes and presses Enter (runs or submits right away) |
| with `--auto-enter` | with `--no-enter` | Pastes only |
| without `--auto-enter` | either | Pastes only |

A joined terminal shows a badge on its sidebar row, its preview card and the main header:

- ⚡ … joined with `--auto-enter` (delivered text runs)
- ⏸️ … joined to paste only

The main header shows the badge with the role, such as `⚡ worker`.

### 5.3 How the text is handled

- Control characters such as ESC are removed from the text (tabs and line breaks, CR / LF, are kept). So are invisible characters that change how text is displayed, such as bidi controls and zero-width characters. Delivered text cannot drive the receiving terminal's display or behaviour.
- A multi-line message is typed in as one paste (bracketed paste). With `--auto-enter`, Enter is pressed only once, at the end, so several lines arrive as one request.
- Enter is pressed after the paste, as a separate key press rather than as part of the paste: 300 ms plus 2 ms for each character of the message later (about 2.3 seconds for 1,000 characters, 30 seconds at most). A longer message waits longer because an agent screen needs time to take the paste in. That is how agent screens such as Codex's take it as "submit" instead of a line break.
- When the receiving application has not turned on bracketed paste and Enter will not be pressed, line breaks become spaces and the text arrives on one line (so that it cannot run halfway through).
- When the receiving terminal has already exited, nothing is pasted. The sender may still see `Message delivered`.

### 5.4 While you are typing (v1.1.0)

A message that arrives while you are typing a prompt would be pasted into the middle of your text. So noriba holds it:

- This applies to terminals whose program reports its status to noriba (OSC 7501: Claude Code, Codex CLI, Antigravity CLI and others that do). A plain shell is not affected: a message is pasted at once, as before.
- Once you type anything other than Enter, messages wait. They are delivered after you submit your prompt, as their own prompt.
- While messages wait, the main header shows an hourglass and a `Deliver` button, and the terminal's sidebar row and preview card show the hourglass in place of the ⚡ / ⏸️ badge. Hover the hourglass to see how many wait. `Deliver` pastes them now, after whatever is on your input line.
- If you stop typing without submitting, the messages are delivered 3 minutes after your last key. An IME composition holds them for as long as it lasts.
- When many messages pile up (8 messages or 128 KiB), they are delivered without waiting further.
- If you quit the program while messages wait, they are **not** typed into the shell. They stay held, with the hourglass, until you start a program that reports its status again or press `Deliver` (the tooltip then says that `Deliver` types them into the shell). There is no time limit in this state.
- The sender sees `Message delivered` as soon as your noriba has accepted the message, also when it is held.

This reduces mixed-up prompts; it does not rule them out. noriba cannot see the program's input line, so it goes by what was typed: text you deleted by hand still counts until the 3 minutes pass, and a dialog answered with a single key (no Enter) holds the next message for 3 minutes. Use `Deliver` when you do not want to wait.

## 6. Using it with AI agents

### 6.1 Install the agent skill

[`skills/noriba-messaging`](../../../skills/noriba-messaging/SKILL.md) in the noriba repository is a skill that teaches an agent how to use `noriba-cli msg`. With it installed, you can just say "ask the mac terminal to …", "send this to the Codex side" or "join messaging", and the agent joins, checks the destinations and sends. It also treats a message that arrives with a header as a request from another terminal and sends the result back.

[`skills/README.md`](../../../skills/README.md) explains how to install it for Claude Code, Codex CLI and Antigravity CLI.

### 6.2 Tips for agent-to-agent work

- **Join both terminals with `--auto-enter`.** Otherwise a delivered request stays pasted and the agent does nothing until a person presses Enter.
- **Join the requesting terminal too.** If it has not joined, the other side cannot reply.
- **Spawn missing helper roles via CLI.** If a destination worker terminal is not yet running, open it directly with `noriba-cli terminal open --role <role> [-- <command>...]` (or let the `noriba-terminal` skill handle it). A message sent right after the open is not lost: noriba holds it until the program started with `-- <command>` is ready for input (30 seconds at most), then pastes it. `msg send` still returns at once.
- Pick clear role names: `win` / `mac` to split by machine, or `claude` / `codex` to split by agent.
- Write a request that stands on its own: what to do, where (repository, branch), and how and where to return the result ("reply to role win"). The agent on the other side then does not have to guess.
- Delivered text runs automatically, so take extra care when asking for destructive operations (deletions, force pushes and so on). An agent with the skill installed asks its own user before carrying out such a request.

### 6.3 Rehearse the workflow

`noriba-cli demo sdd` rehearses the multi-terminal workflow of the [`noriba-subagent-driven-development`](../../../skills/noriba-subagent-driven-development/SKILL.md) skill without any AI. It opens a controller tab, which opens a fake worker and fake reviewers in their own tabs, sends them requests over messaging, reads their replies, and closes every tab it opened. Nothing leaves this PC's noriba: no AI model and no network, since every send goes to a terminal of the same noriba. The terminal you run it in is never joined to messaging, and its sidebar list and viewer are left alone.

It is a quick way to see that messaging, delivery inside this noriba and tab control work in this project, before you start real agents or after you change noriba. It does not check delivery to other PCs (the handshake, the network or the list of other PCs' terminals).

```sh
noriba-cli demo sdd                      # demo mode: sidebar list, viewer, pauses between steps
noriba-cli demo sdd --check              # no pauses, no viewer or list, just the result
noriba-cli demo sdd --check --json       # the result as JSON on stdout
noriba-cli demo sdd --timeout 300        # wait up to 300 s for the result
```

- **Demo mode vs `--check`.** The demo shows the steps in the sidebar list of the controller tab, opens an explanation page in the viewer, and shows what each fake agent receives and sends. At the end the controller tab waits for you: press Enter in it, and it closes. The command you ran waits until that tab is closed. `--check` skips all of that and takes about 15 seconds; its controller tab closes on its own, and the command closes it if it is still there after 5 seconds.
- **`--json`.** stdout holds only the result JSON. Everything else (the progress lines, warnings) goes to stderr.
- **`--timeout <secs>`.** The limit up to the result, counted from the start: 10 to 600 seconds, 120 by default. It does not apply to the wait for Enter at the end of the demo. When it runs out, every demo tab is closed and the command exits with 1.
- **Exit codes.** `0` all steps passed, `1` a step failed, the run timed out, the controller tab ended without a result, or the command itself failed (no run directory, no controller tab, an unreadable result), `2` a usage error or messaging is not usable in this project, `130` interrupted with Ctrl+C.
- **The passcode.** Messaging must work in this project, so it needs a passcode that meets the requirements (see [Give the project a passcode](#give-the-project-a-passcode)) and a name no other project uses. If it does not work, the command prints noriba's own message, then `noriba-cli: demo sdd needs messaging for this project (fix what the message above names in the project settings)`, exits with 2 and opens no tab.
- **The run directory.** Each run works in `<temp folder>/noriba-demo-<uuid>`. It is removed when the run passes. It is kept, and its path printed, when a run fails, times out or is interrupted (if the controller tab cannot be opened at all, it is removed, unless Ctrl+C came at that moment: then it is kept and you are told to close a tab that may have opened): `result.json` is the result (there is none after a timeout, Ctrl+C or a controller tab that ended without one), `controller.log` is the controller's log (its start, each step, what it showed and dropped, and the end), and `terminals.txt` lists the tabs that may still be open (close them by hand if one is).
- **Interrupting.** Ctrl+C in the terminal where you ran it, or closing that terminal's tab, closes every demo tab. If the command is killed outright, the controller notices within seconds, closes the other demo tabs, writes a failed result and closes itself. Once the result is printed, Ctrl+C only closes the controller tab and the exit code stays the result's. After Ctrl+C the sidebar list of the controller tab may stay on its last step; it goes away with that tab.
- **Same PC only.** The rehearsal talks to the noriba on this PC. It does not touch terminals on other machines.

### 6.4 SDD helpers (`noriba-cli sdd`)

The [`noriba-subagent-driven-development`](../../../skills/noriba-subagent-driven-development/SKILL.md) skill runs workers and reviewers in their own tabs. `noriba-cli sdd` is the set of small commands it uses for that, so the controller agent does not have to build them from `terminal open`, `msg send` and `terminal peek` each time. You rarely type them yourself; they never run git and call no AI model themselves (an `open` tab runs the `<launch>` command you give it), and they only talk to the noriba on this PC. Each one except `hosts` works in a scratch folder given with `--dir`, and `noriba-cli sdd <command> --help` lists the flags.

```sh
noriba-cli sdd open --dir D --role worker --handoff D/h.md --message-file D/m.txt -- claude --permission-mode auto
noriba-cli sdd send --dir D --tid <ID> --handoff D/h.md -
noriba-cli sdd wait --dir D --file D/h.md --status "Status: DONE" --tid <ID> --idle 60 --max-minutes 240
noriba-cli sdd close --dir D --all
printf 'Task 1: parser\nTask 2: tests\n' | noriba-cli sdd plan --dir D
noriba-cli sdd progress --dir D 1 work:worker
noriba-cli sdd hosts
```

- **`open` / `send` / `close`.** `open` records the length and hash of the handoff file, opens a background tab with a role and sends the first message; it prints the tab ID. `send` sends one more message, `close` closes one tab or every tab of the run. Nothing is resent: if a send may or may not have arrived, the command says so and you check the tab.
- **`wait`.** It waits until the handoff file gets a line starting with the given status, written after the recorded baseline, and prints that line. Every 60 seconds it also looks at the tab's screen, so a worker that is still busy is told from one that has stopped. Exit codes: `0` the status line arrived, `3` the tab is gone, `4` stalled (no activity for `--idle` minutes, or `--max-minutes` reached; the last screen lines are printed). `1` is an error and `2` a usage error. It never runs git.
- **Screen activity needs `terminal peek`.** Reading the screen needs a noriba with `terminal peek` (v0.14.0 or later). Without it, the wait judges by the handoff file alone.
- **`plan` / `progress`.** They keep the display-only progress list of the run in the sidebar of the terminal that runs them.
- **`hosts`.** It lists the other noriba hosts whose terminals this one can see, from `msg list`. It sends nothing to them.

## 7. Sending commands to a plain shell

To have an ordinary shell, rather than an agent, run delivered commands as they are, join the receiver with `--raw` and `--auto-enter`:

```sh
noriba-cli msg join --role runner --raw --auto-enter
```

Without `--raw`, the header line (`[noriba msg from ...]`) is typed into the shell as well, which tries to run it as a command and fails.

Delivered text runs as it is. Use this only where messages can come only from parties you trust (your own machines that share the passcode).

## 8. Remote terminals

### 8.1 Seeing other machines' terminals (v0.5.15)

When another machine's noriba has joined terminals to a project with the same name and passcode as one of yours, those terminals appear in that project of your noriba, next to your own:

- in the sidebar and the PreviewCarousel, with the other machine's OS badge (Windows or macOS);
- in the main area when you select one. The header reads like `🍎 my-macbook · claude · updated 3s ago` (machine, terminal name, "updated N seconds ago").

Your side does not need to join; the project just needs the same name and passcode.

- The screen follows the other machine live. It is scaled down to fit when the other terminal is larger, never up.
- **Remote scrollback** (v0.5.35): inspect past output using `PageUp` / `PageDown` (sends PTY keys for TUI agents like Claude Code), `Shift+PageUp` / `Shift+PageDown` and mouse wheel (scrolls the publisher's history buffer directly for stdout agents like Antigravity CLI and standard shells). While scrolled back, the cursor is hidden and the view smoothly snaps back to live tail upon reaching the bottom. Scrolling does not clear waiting marks (✋).
- Looking is seeing (v0.5.31): activating a remote terminal acknowledges Done / Error waits on both machines in sync.
- When the remote terminal's agent waits for you, it gets the ✋ badge and your noriba shows an OS notification with the other agent's message (the title starts with the OS icon and the machine name). Clicking it selects that terminal, and `Ctrl+Shift+J` / `⌘J` jumps to it as to a local one.
- Regular typing, paste, and drag and drop do not inject directly into the shell; use the reply panel below or remote scrollback keys.
- When the other machine can no longer be reached, its terminals keep their last screen with 🔌 and disappear within about 2.5 minutes. A terminal that leaves, or a noriba that quits, disappears at once.
- A remote terminal cannot be closed from your side, and it is not saved in your workspace.
- A terminal joined with `--no-screen` is listed with its state, but its screen and its sidebar list are not shown, and its wait still carries its kind, but the agent's text is not sent: the notification says only the kind of wait (`Waiting for input`, `Question`, `Sign-in required`, `Turn complete` or `Error`).

### 8.2 Typing into a remote terminal (v0.5.17)

The header of a remote terminal has a `⌨ Type` button. It opens a small panel under the button (nothing else is dimmed or blocked):

- **A one-line text field**: type, and press Enter or `Send` to send the text followed by Enter. IME input, paste and the usual editing keys work. Line breaks in pasted text become spaces, and a reply is at most 4096 bytes.
- **Sixteen key buttons**: ↑ ↓ ← → `Enter` `Esc` `Tab` `Ctrl+C` for prompts and choice lists; `BS` (Backspace), `Del`, `Home` and `End` to edit what is already on the prompt (v1.1.0); `PgUp`, `PgDn`, `Scroll ▲`, `Scroll ▼` for navigating TUI history and scrolling the remote screen buffer. They sit in two rows, or in three when the panel is narrower than 520 px (a narrow window). One click sends one key; holding the button does not repeat it.
- `BS`, `Del`, `Home` and `End` need noriba v1.1.0 or later on the other machine. With an older one they are grey, and the panel says `BS / Del / Home / End need v1.1.0+` until there is a reply result or another message to show.
- A key button sends the same key the other machine's own keyboard would, so what it does is up to the program running there. zsh, for one, may have no binding for Home, End or Delete: the key arrives and the screen only flashes. Bind them there (`bindkey '^[[H' beginning-of-line '^[[F' end-of-line '^[[3~' delete-char`) and the buttons work.
- The keyboard's own Backspace, Delete, Home and End edit the text field and send nothing to the other machine.
- `Esc` in the text field, the ✕, the `⌨ Type` button again or a click outside the panel closes it.

Below the buttons the panel shows how the last reply went: `Delivered`, `Not delivered (...)` (with the reason) or `Delivery not confirmed` (no answer within 5 seconds). A reply that was not delivered comes back into an empty field, so it is not lost.

A text reply waits like a message when someone at that PC is in the middle of typing (see [5.4](#54-while-you-are-typing-v110)); the panel still shows `Delivered` once that noriba has accepted it. Keys you pressed yourself in the panel (such as `Esc` or `Ctrl+C` to stop the agent) do not make your own reply wait.

| Panel message | Meaning |
|---|---|
| `Can't send: the remote noriba is too old (needs v0.5.17+)` | The other machine runs a noriba older than v0.5.17, which cannot take replies. Update it |
| `Can't send: the connection is dropping` | The connection to the other machine is stale (🔌). Wait until it is back |
| `Not delivered (the terminal has not joined)` | The terminal is no longer joined |
| `Not delivered (the shell has exited)` | The terminal's shell has exited |
| `Not delivered (refused)` | The other noriba refused the reply (for example, nothing was left after cleaning the text) |
| `Not delivered (disconnected)` / `(no connection)` | The connection dropped or is not there |
| `Can't send: too long (max 4096 bytes)` | The text is too long |

- Text arrives as one paste followed by Enter, and the key buttons as key presses, whatever the terminal's `--auto-enter` setting. A delivered reply ends the terminal's ✋ wait.
- Replies can be sent only from the GUI, never with `noriba-cli`, so an agent cannot answer another agent's prompt on your behalf.
- A terminal joined with `--no-screen` has no `⌨ Type` button and takes no replies.

### 8.3 The sidebar list of a remote terminal (v1.2.0)

While you have a remote terminal selected, the [sidebar list](list.md) it has on its own PC is shown in the same place in your sidebar.

- It follows every change there: a replacement and a removal, also while that PC's window is minimized.
- It is view-only. You can scroll it and hover a row to read its full text. There is no close button and no insert button, and clicking a row does nothing.
- What is sent is the list's title and the text shown on each row. What a row opens (its path or URL) and what its button types are not sent. A row written without a tab is shown whole, so a path or URL written in it is sent.
- The text is sent to every PC that shows that terminal, in its preview row or as the selected terminal. It is displayed only while the terminal is selected.
- A terminal joined with `--no-screen` sends no list.
- Both PCs need noriba v1.2.0 or later. Otherwise no list appears, and no message says why.
- While the connection is lost (🔌) the last list stays, until the terminal disappears.

### 8.4 Fitting a remote terminal to the PC in use (v1.2.0)

When you select a remote terminal on another PC, that terminal resizes to fit your window (never larger than its own PC's layout, and never smaller than 40×10 unless the host layout itself is smaller), so you can read it at normal font size instead of scaled down.

- **Who decides the size**: the PC that last operated the terminal. Selecting it, clicking it, typing into it, scrolling it, or bringing its window back to focus makes your PC the one in use. Reconnecting after sleep or resizing a window does not steal control from someone actively using the host PC.
- **Label on the host PC**: while a terminal is sized for another PC, the host header ends with `Sized for <host>`.
- **First click on the host PC**: clicking the body of a terminal sized for another PC restores it to the host's full size right away. That first click only restores the size; it does not start a selection, trigger a double-click, or send a click to the program inside. Pressing a key, pasting, switching to that terminal, or returning focus to its window also restores it.
- **When the viewing PC leaves**: switching to another terminal or minimizing the window restores the host size right away. If the viewing PC vanishes unexpectedly, the host waits for a 10 s grace after noticing the disconnect (up to about 25 s in total) before restoring its size.
- **Preview cards** alone never resize a terminal, and `--no-screen` terminals are never resized.
- Both PCs need noriba v1.2.0 or later. With an older peer, the remote terminal stays scaled down as before.

## 9. Using noriba over Tailscale

mDNS does not cross the Internet, so machines on different networks never find each other on their own. With **Tailscale** (or another VPN that gives each PC its own address) you tell each noriba the names of the other PCs, and they are found without mDNS. Everything after that is the same as on a LAN: the project passcode is still what lets a PC join (the handshake, `msg list` / `send` / roles and the remote terminal view are unchanged), and a PC you list is not trusted until it proves the passcode.

### 9.1 Set it up

1. Install Tailscale on every PC and sign in to the same tailnet.
2. On **each** PC open **Settings > Network** and add the name of **every** PC, the PC itself included: the **full MagicDNS name** (`home-pc.<tailnet>.ts.net`) or its `100.x` address (IPv4 only; up to 32 names). Please do not use a short, single-label name such as `home-pc`: on Windows the system can answer it by other means than Tailscale's DNS (LLMNR or NetBIOS on the local network), so the address you get may not be your PC's. Pasting the same list on every PC is fine: a name that resolves to this PC is not queried and shows `This PC`. Press **Save**; the change applies at once, with no restart.
3. Use **the same lookup port** on every PC (**Lookup port**, default `41100`, UDP, 1024 or higher). A PC with another port is not found by the others.
4. Give the project **the same name and passcode** on every PC, as in "2. Before you start".
5. Open the Network tab again: a PC that is running noriba shows `● Reachable` within about a minute (its noriba answered). Then open **Edit Project**: under **Other PCs** the PC shows `● Connected` once the passcode matches (see "9.3 Where to see a project's status"). Then `msg list` shows its terminals.

noriba binds the lookup port only while the list has a name; with an empty list nothing is opened. A PC answers lookups only from the addresses its own list resolves to, so every PC has to list the others (and the others have to list it).

- **Windows**: the Tailscale network is a Private network. If you answered the firewall prompt for noriba with Public only, allow noriba on Private networks too. No port rule is needed.
- **macOS**: nothing extra is needed. Security software such as ESET can block an unsigned (self-built) noriba; allow it there.

### 9.2 What the Network tab shows

Each saved name shows one state of the **PC**; the addresses it resolved to are shown small under the name. A name that is not saved yet shows `Not saved`. The tab answers one question: does the noriba on that PC answer? It never says that a project is connected; that is shown per project (see "9.3 Where to see a project's status").

| Text in the tab | Meaning | What to do |
|---|---|---|
| `◌ Looking up…` | The name is still being resolved, or noriba has not yet judged it | Wait a few seconds. If it stays, check that Tailscale is running and the name is spelled right |
| `✕ Name not found` | The name does not resolve to an IPv4 address | Check the spelling, and that Tailscale is running (MagicDNS names resolve only then) |
| `This PC` | The name resolves to this PC's own address | Nothing; it is skipped on purpose |
| `✕ Not through a tunnel` | The OS would send to that address outside the Tailscale tunnel (Tailscale is stopped, or has not come up yet), so noriba sends nothing | Start Tailscale; the row changes by itself |
| `◌ Checking…` | The name resolved and noriba sent its check (a small question that every noriba on your list answers), but no answer has come yet | Wait a few seconds |
| `○ No answer` | Two checks in a row got no answer | See the "No answer" checklist in "11. Troubleshooting" |
| `● Reachable` | The noriba on that PC answered the check. This says only that the PC is there and lists this PC; it does not say that any project is connected | Nothing. Open **Edit Project** to see the projects |
| `Not saved` | The name is in the list but not saved yet | Press Save |

The line beside **Lookup port** shows the state of this PC's own lookup port:

| Text | Meaning | What to do |
|---|---|---|
| `Listening` | The port is bound and this PC answers lookups | Nothing |
| `Cannot use this port` | The port could not be bound (another program holds it, or the OS reserves it); noriba retries after 5, 10, 20 and then every 60 seconds | Choose another port (the same on every PC); see "`Cannot use this port`" in 11. Troubleshooting |
| `Off` | The list is empty, so no port is open | Add a name |

The red line under the name field says why **Add** refused a name: `Enter a host name or IPv4 address`, `That name is too long`, `Not a host name or IPv4 address`, `IPv6 addresses are not supported`, `Already in the list` or `The list is full (32 names)`.

### 9.3 Where to see a project's status

Open **Edit Project** (the project's menu item; its dialog is titled **Edit project**). Under **Other PCs** every PC the project can see is listed, 4 rows at a time (the list scrolls): the PCs named in Settings > Network (second line `via name`), the PCs found on this LAN (`on this LAN`), and one row `via name · on this LAN` once noriba has proved that the two are the same PC. A project with no PC shows `No other PC yet. Add PCs in Settings > Network, or run noriba on the same LAN.`

| Text in the list | Meaning | What to do |
|---|---|---|
| `● Connected` | The PC's authenticated terminal list is in use | Nothing |
| `✕ Passcode doesn't match?` | The PC answered, but the passcode check failed (see "11. Troubleshooting") | Check the passcode on both PCs (a different project name shows as `— Not on that PC`, not here; a PC found only on this LAN with another name is not listed at all) |
| `○ Can't connect` and a small reason line | The last try failed. The reason is one of `waiting after too many tries`, `no response`, `route leaves the tunnel`, `route leaves the LAN`, `route changed`, `network unavailable`, `refused`, `connection failed` | See "11. Troubleshooting" |
| `◌ Connecting…` | The PC was found and noriba has no result yet | Wait a few seconds |
| `— Not on that PC` | That PC is reachable and answers, but it has no project with this name | Create the project, with the same name and passcode, on that PC |
| A grey row with the PC's Network text and `see Settings > Network` | The PC itself is not reachable (not found, no answer, not through a tunnel, ...) | Look at the Network tab |

The sidebar warns you without opening the dialog. A small `⚠` appears on the project's tile (and beside the project name in the panel heading) only when a PC shows `Passcode doesn't match?`, or `Can't connect` twice in a row. It does not appear for `Connecting…`, `Not on that PC` or a PC that is not reachable. Hovering the tile adds `1 PC can't connect — open the project to see why` (`N PCs can't connect — ...`). Clicking the mark in the heading opens **Edit Project**.

### 9.4 What is not supported

- **Subnet routers**, and VPNs that rewrite the source address or end the TCP connection (NAT): the other PC must itself be a Tailscale node. noriba sends to a named address through a point-to-point (`/32`) tunnel interface, which is how Tailscale and plain WireGuard work; an address in `100.64.0.0/10` goes only through a tunnel address that is itself in `100.64.0.0/10` (Tailscale's own), so another VPN's `/32` adapter never carries it; the one exception is a non-`100.64.0.0/10` address inside this PC's own subnet, which follows the LAN rule. A VPN that hands out a `/24` works only for addresses inside your own subnet and outside `100.64.0.0/10`, as on a LAN.
- **IPv6** names and addresses.
- A different lookup port per PC: use one port everywhere.
- Finding the PCs automatically from Tailscale's own list: you type the names.

### 9.5 Developer note

A debug build started with `NORIBA_DEV_PROFILE` has its own settings. If its lookup port is not the one the other PCs use, they do not find it (and it does not find them). Give both the same port in the Network tab.

## 10. Security

### How the connection works (overview)

- A key is derived from the passcode and the project name with Argon2id. The passcode itself never goes over the network.
- Every connection starts with a password-authenticated key exchange (CPace) and then a key confirmation, so each side proves that it knows the passcode (mutual authentication). A peer with a different passcode cannot connect, and what an observer records on the LAN cannot be used to guess the passcode offline.
- The message text is encrypted (ChaCha20-Poly1305) with keys of that connection, in each direction, and a replayed or reordered frame is refused.
- Wrong passcode guesses are counted per project (about 150 a day), so guessing over the network is slow. Machines that already proved the passcode to each other connect again without using that count.
- Every machine of a project must run the same release: this version does not talk to older ones.

### Things to know

- **Some information is visible to anyone on the LAN.** The mDNS announcement that lets peers find each other carries, in plain text, the role, the machine name, the terminal ID, the description (`--desc`) and a hash of the project name. Do not put secrets in roles or descriptions. The hash is made from the project name only, so it cannot be used to guess the passcode, but it lets someone confirm a guessed project name and follow your laptop between networks. `msg list` does not use that announcement: it shows only terminals that were authenticated.
- **Use a passcode that is hard to guess.** The handshake leaks nothing to guess from offline, so an attacker on the LAN can only try the passcode over the network, about 150 times a day for each project. The dialog still requires 10 characters, refuses common passwords and the project name, and can generate a random passcode: use it.
- **The first connection of a machine can be delayed.** A machine that has not talked to its peers since noriba started (or for 24 hours) spends one of those guesses on its first connection. Someone who does not know the passcode can use the guesses up and make that first connection wait; noriba then shows an OS notification about failed connections. Connections between machines that are already connected, and messages inside one noriba, are not affected.
- **Where the passcode is kept.** In the OS credential store: the Credential Manager entry `noriba/passcode/<project UUID>` on Windows, or the login keychain item `noriba` / `project-passcodes` on macOS. `workspace.toml` holds only `passcode_in_store = true`.
- **What that protects.** Copying or sharing `workspace.toml` no longer leaks the passcode.
- **What it does not protect.** Other programs running as the same user can read the Windows entry, and on macOS any app the user allowed can read the keychain item.
- **The macOS keychain dialog.** At start, noriba reads the keychain once when some project has a stored passcode, and macOS may ask you to allow it. For a build signed with an Apple-issued certificate (Apple Development; Developer ID is expected to work the same, not measured), "Always Allow" lasts across updates. An ad-hoc or self-signed build asks again after every rebuild. "Deny" keeps messaging off for those projects until the next start or until the passcode is entered again.
- **Moving back to an older noriba.** It does not see stored passcodes. Messaging stays off there until the passcode is entered again. An older noriba that saves `workspace.toml` drops the marker, so back in this noriba the project shows no passcode until it is entered again, and the old store entry stays behind (harmless; remove it by hand in Credential Manager / Keychain Access).
- **Older copies of `workspace.toml` can still hold a passcode.** Moving a passcode out cleans only the current `workspace.toml`. Copies made before (backups, a `workspace.toml.broken.<time>` quarantine file, a `workspace.toml.tmp.<pid>` left behind by a crash) may still contain it in plain text, so change the passcode if such a copy was shared.
- **If moving a passcode out of `workspace.toml` fails or is put off,** it stays in `workspace.toml` and noriba tries again at the next start. A failed move also shows an OS notification.
- **The sender in the header is self-declared.** A message is known to come from someone who knows the passcode, but the role, host and ID in its header are not verified.
- **`--auto-enter` amounts to running whatever arrives.** Anyone who knows the passcode can type into whatever runs in that terminal (a shell or an agent). Use it only on the terminals that need it.
- **Since v0.5.17, text and keys can be typed into a joined terminal.** Another machine's noriba of the same project (same passcode) can type text plus Enter, arrows, Esc, Tab, Ctrl+C and, since v1.1.0, Backspace, Delete, Home and End (the `⌨ Type` button in the header) into any joined terminal that shares its screen, whatever `--auto-enter` is set to. It can do this only from that noriba's GUI, never from `noriba-cli`. Join with `--no-screen` to prevent it.
- **Since v1.2.0, the sidebar list of a joined terminal can be read too.** Anyone who has the project passcode and can reach the PC can read the list title and row text of a terminal that shares its screen, also text that never appeared on the screen. Text written in a row (a path, a URL, an issue title) is therefore visible. Join with `--no-screen` to keep the list on this PC.

## 11. Troubleshooting

### By error message

| Message | Cause and what to do |
|---|---|
| `run this inside a noriba terminal (...)` | You ran it outside noriba. Run it in a noriba terminal |
| `no passcode configured for this project` | The project has no passcode. Set one as described in "2. Before you start" |
| `waiting for the passcode from the OS credential store (answer the keychain dialog), retry` | noriba is still reading the passcode. Answer the keychain dialog, then retry |
| `the passcode could not be read from the OS credential store; enter it again in the project settings` | The read was denied or failed. Open the project settings (Edit Project) and enter the passcode again. The passcode field shows a hint as its placeholder. An empty field keeps the unreadable passcode; to turn messaging off, enter any passcode, confirm, then clear it |
| `the project passcode does not meet the requirements (10+ characters, not a common password, not the project name); change it in the project settings` | The passcode stored for the project fails the passcode rules (for example, an older noriba allowed it). noriba keeps it but runs no messaging for the project, shows one notification per project per run (when OS notifications are on), and `msg leave` still works. Open the project settings (Edit Project) and enter one that meets the rules (the Generate button makes one); the terminals' saved joins come back by themselves |
| `the project name matches another project's name once case and Unicode forms are ignored; rename one of them in the project settings` | Another project has the same name once letter case and composed / decomposed characters are ignored, so messaging runs for none of the colliding projects. noriba tells you once per run with an OS notification (when OS notifications are on). Rename one of them in the project settings (Edit Project); the terminals' saved joins come back by themselves, and `msg leave` still works |
| `failed to send message: no matching destination terminals found` | No destination was found: the other side has not joined, the role or ID is wrong, or the ID prefix matches more than one terminal. Check with `msg list`. If the terminal is listed but the message does not arrive, send again with `--wait 3` |
| `failed to send message: failed to deliver message to target terminals` | A destination was found but did not accept the message: a different passcode, the other noriba quit, or a firewall in the way |
| `failed to send message: address paused after an authentication failure; retrying after HH:MM` | The destination's address is paused after a failed authentication, usually a different passcode on that machine. Nothing was sent. Check the passcode there; noriba tries again after the time shown |
| `delivery uncertain: the connection to <host> broke while the message was being sent; it may or may not have arrived` | The connection broke while the message was being written. It may or may not have arrived (exit code 3). `noriba-cli` does not send it again; check on the other side before you resend |
| `Message delivered to N terminal(s); delivery uncertain for M terminal(s) (<host>, ...)` | With `--all`, N terminals took the message and the listed hosts may or may not have (exit code 3). Check those before you resend |
| `delivery uncertain: noriba did not answer after the message was sent (...)` | noriba took the request and then did not answer, so whether it went out is unknown (exit code 3). `noriba-cli` does not send it again |
| `msg send: specify a target <ID>, --role <ROLE> or --all` | No destination was given |
| `msg send: missing message text (...)` | No message was given. Pass it as an argument or pipe it on stdin |
| `msg send: the message is empty` | An empty message cannot be sent |
| `msg send: no message arrived on stdin within 5 s (target: ...)` | No message argument was given and stdin delivered nothing. Check the target shown: if it is the text you meant to send, the target (`<ID>`, `--role` or `--all`) is missing. Otherwise pass the message as an argument, or pass `-` to wait for a slow stdin |
| `msg join: missing required flag --role <ROLE>` | `join` needs `--role` |
| `messaging could not start: ...` | Setting up messaging (mDNS or the listener) failed. Check the network and try again |
| `messaging is busy, try again` | Too many requests are waiting. Wait a moment and send again |
| `messaging is starting, retry` | Right after noriba starts, messaging is still being set up. `noriba-cli` retries by itself for up to 5 seconds; if this still shows, run the command again |
| `unknown terminal` | noriba no longer knows this terminal. Reopen the terminal |
| `cannot communicate with noriba: ...` / `noriba is not responding` | noriba does not answer. It may have quit or be busy. This is for every command except `msg send`: a `msg send` whose request was already written gets the `delivery uncertain: noriba did not answer ...` row above (exit code 3), not this one |
| `noriba-cli: hint: a sandbox may be keeping noriba-cli from reaching noriba ...` (a line after `cannot communicate with noriba`) | A permission error kept `noriba-cli` from noriba, and a sandbox around the agent may be the reason. See [Using noriba-cli from a sandboxed agent](sandbox.md) |

`noriba-cli` exits with 0 on success, 2 on a usage error or when run outside noriba, and 1 when noriba refused or did not answer (a `msg send` that got no answer after its request was written is the exception: see below). `msg send` exits with 3 when the delivery is uncertain: the message may or may not have arrived, so it is never sent again for you.

### `Route-Refused: route leaves the tunnel`

This is the reason shown (in the `msg status` line, and as the reason under `Can't connect` in the project's **Other PCs** list in Edit Project) when the route to a peer you named in the Network tab is refused. A named address goes out only when the OS sends to it **from the address of a `/32` point-to-point tunnel interface** (Tailscale, for example). The exception is a named address outside `100.64.0.0/10` that lies inside this PC's own subnet (a home-LAN address typed by name): it follows the LAN rule and needs no tunnel. If Tailscale is stopped or has not come up yet, the OS would use the default route (Wi-Fi, for example), so noriba sends nothing. A `100.64.0.0/10` address never goes out over Wi-Fi: on that side it may belong to someone else (an ISP's carrier-grade NAT). Start Tailscale and noriba connects again by itself. Machines behind a subnet router, and PCs behind a VPN that translates addresses or ends the TCP connection, are not supported ("9.4 What is not supported").

A `100.64.0.0/10` address needs more than any `/32` tunnel: the tunnel address the OS sends from must be in `100.64.0.0/10` too, which Tailscale's is. With Tailscale down, a different `/32` adapter (Cloudflare WARP, a PPP / PPPoE link, a full-tunnel VPN) may hold the default route, and its network could hand the same `100.x` address to a stranger, so noriba shows this reason and sends nothing. Known limit: a cellular (WWAN) adapter that itself holds a `100.x/32` address looks like Tailscale to noriba and is not refused; if you use one, turn it off or keep Tailscale running. What is exposed in that case is only the lookup (a hash of the project name) and a CPace attempt that a stranger cannot complete without the passcode.

### `Passcode doesn't match?`

**Edit Project** shows `✕ Passcode doesn't match?` when that PC answered and the last passcode check failed. The question mark is on purpose: a failed passcode check can also come from something else answering at that address (another noriba, or someone pretending to be your PC), so noriba does not claim that the passcode is wrong. A PC whose project has a different name never shows up here: a PC named in Settings > Network shows `— Not on that PC`, and a PC found only on this LAN is not listed at all. Check the passcode on both PCs, then wait: noriba tries again by itself (after repeated failures it waits for a while; see `msg status`).

### The `⚠` mark in the sidebar

A project's tile shows `⚠` when a PC in its **Other PCs** list says `Passcode doesn't match?`, or `Can't connect` twice in a row. Click the mark in the panel heading (or open **Edit Project**) and read the list: each row names the PC and the reason. The mark goes away by itself when the PC connects or leaves the list. It never shows for `Connecting…`, `Not on that PC` or a PC that is not reachable; those are not a problem of the project.

### `Cannot use this port`

The Network tab shows this next to the Lookup port when noriba could not bind the UDP port, and retries by itself after 5, 10, 20 and then every 60 seconds. Another program may hold the port. On Windows with WSL in mirrored networking mode (`networkingMode=mirrored`), WSL also reserves its Linux ephemeral port range on the Windows side, for TCP and UDP, even though no Windows program holds it and `netsh` does not list it. Check the range with `wsl -e cat /proc/sys/net/ipv4/ip_local_port_range`. Pick a port outside that range and outside 49152-65535 (the OS's own ephemeral range), and use the same port on every PC. The default, `41100`, is below the range measured on one PC (44620-48715) and below 49152; if your range covers it, choose another port.

### The Network tab keeps showing `No answer`

1. Check that noriba is running on the other PC.
2. Check that the other PC's Network tab lists **this PC**. If it does not, it does not answer lookups.
3. Check that the lookup port (Lookup port) is the same on both PCs.
4. Check that the firewall on Windows allows noriba on **Private** networks too (the Tailscale network is Private).
5. Check that the port line on the other PC does not say `Cannot use this port`.
6. The check does not need a project on the other PC: a PC with no project, or no passcode, still answers it. Whether the project exists there is shown in **Edit Project** (`— Not on that PC`).
7. On macOS, security software such as ESET may block a self-built (unsigned) noriba; see "9.1 Set it up".

### `msg list` does not show the other terminal

1. Run `noriba-cli msg status` in the other terminal and check that it says `Joined: true`.
2. Check that the project name and passcode are exactly the same on both sides (including letter case; surrounding spaces do not matter). A machine with another passcode never gets a row; `msg list` only counts it in the `unauthenticated candidate(s)` line.
3. Check that both machines are on the same LAN and that mDNS (UDP 5353) gets through. Guest Wi-Fi and settings that isolate devices from each other (AP isolation) prevent discovery.
4. Check that no firewall blocks incoming connections to noriba. noriba picks a free port every time, so allow the noriba application rather than a port number. The Windows package (MSIX) adds its own inbound rules for noriba when it is installed, so it shows no firewall prompt.
5. A VPN or a virtual network adapter (WSL, Hyper-V, Docker) taking precedence can prevent connections. noriba connects only to addresses inside a subnet of one of this machine's own network interfaces, and only when the connection would leave through that interface; a connection whose route goes elsewhere (through a VPN tunnel, for example) is refused and shown as a `Route-Refused:` line in `msg status`.
6. A terminal that just joined can take a few seconds to show up on the other machine. Run `msg list` again after a moment.
7. On macOS, check that noriba is turned on in System Settings > Privacy & Security > Local Network. While it is off, macOS drops the mDNS traffic silently and `msg list` shows no terminal at all, not even those on the same Mac (`msg status` still says `Joined: true`). Restart noriba after turning it on (#373).
8. If a terminal was missed (for example while its machine's Wi-Fi reconnected), noriba asks the LAN again every 5 minutes and right after the machine wakes from sleep, so it shows up within 5 minutes without joining again (v0.7.1, #237).
