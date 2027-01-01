---
name: noriba-messaging
description: Use when the user asks to message, ask, notify or reply to ANOTHER TERMINAL through noriba (`noriba-cli msg`), to join / leave the noriba messaging bus, or to list the terminals of the project - e.g. "mac のターミナルに頼んで", "Codex 側に送って", "noriba で全員に知らせて", "メッセージングに join して", "端末一覧出して", "send this to the builder terminal". Also use when a prompt starts with a line of the form `[noriba msg from <role>@<host> <id>]`, which means the text after it was delivered by another noriba terminal. Do not use for Slack, email, or anything outside noriba.
argument-hint: "[join <role> | list | send <target> <message> | status | leave]"
allowed-tools: Bash(noriba-cli msg *)
---

# noriba terminal messaging

noriba is a terminal app whose terminals can message each other across the
LAN (or across Tailscale, for PCs named in Settings > Network), within one noriba project, through `noriba-cli msg`. `noriba-cli` is a
console command already on PATH inside noriba (Windows, macOS and WSL alike).
A delivered message is pasted into the destination terminal as if typed, so a
message to an agent terminal is a prompt for that agent.

Run it through the shell tool, in a Bash shell (Git Bash on Windows) so the
heredoc below works. Every `msg` subcommand, `status` and `list` included,
needs the noriba project to have a passcode, except `msg leave`, which works
with none; the same passcode must be set on every machine.

| Request | Command |
|---|---|
| Join the bus (required to receive) | `noriba-cli msg join --role <role> [--desc "<text>"] --auto-enter [--no-screen]` |
| Current state of this terminal | `noriba-cli msg status` |
| Terminals of the project | `noriba-cli msg list [--role <role>]` |
| Send to one terminal | `noriba-cli msg send <id> "<message>"` |
| Send to a role | `noriba-cli msg send --role <role> "<message>"` |
| Send to every terminal | `noriba-cli msg send --all "<message>"` |
| Leave the bus (also forgets the saved join) | `noriba-cli msg leave` |
| Flags and examples of one command | `noriba-cli msg <command> --help` (or `-h`; `noriba-cli msg --help` lists the commands) |

`--role`, `--desc` and `--wait` take their value as the next word or as
`--flag=value`; `--auto-enter`, `--raw`, `--no-screen`, `--no-enter` and `--all` take none.
Put `--` before a message that starts with `-`. A lone `-` as the message
always means "read stdin to its end", also after `--`.

## Only when asked

Join, leave or send only when the user asked for it in this request, invoked
`/noriba-messaging`, or a received message (see "Receiving") calls for a
reply. A join that a requested send needs (see "Joining") counts as asked
for, once the user has named the role. Messaging another terminal injects
text into someone else's session, so never send on your own initiative, and
never "test" the bus with a message.

## Joining

Only a joined terminal receives messages. Sending works without joining, but
the sender then shows up as role `-` in the receiver's header and cannot get
the answer, so join first whenever the request expects a reply; a
notification that needs no answer may go out unjoined. Before any send run
`noriba-cli msg status` and `msg list` together: `Joined: true` with a role
means nothing to do, unless the user wants the role changed or messages must
now be submitted automatically and `Auto-Enter` is `OFF` (joining again
replaces the registration).

A join is saved with the terminal and restored when noriba restarts, with the
same role and options, so a terminal can already be joined although nobody
ran `msg join` in this session; `msg status` tells. Only `msg leave` (or
closing the terminal) removes it.

1. **The role must come from the user.** If the request names no role, ask
   which role to use before joining and wait for the answer. Suggest the
   agent's own name (`claude`, `codex`, `antigravity`) and the host (`win`,
   `mac`) as candidates. This also applies when the join is only a step on
   the way to sending something: do not pick a role on the user's behalf and
   report it afterwards.
2. **Pass `--auto-enter`** unless the user says the messages must not be
   submitted automatically ("自動送信はしないで", "貼るだけにして").
   With it, a delivered message is submitted as a prompt right away, so
   agents can hand work to each other without a person pressing Enter.
   Mention in the confirmation that auto-enter is on.
3. `--desc "<text>"` is optional; it only shows in `msg status` today.
4. **Joining publishes this terminal's screen**, its sidebar list (title and
   row text, `noriba-cli list set`, noriba v1.2.0 or later) and its waiting
   notification text to the other machines' noriba of the same project. Text
   written in a list row (a path, a URL, an issue title) is visible there, even
   if it never appeared on the screen. Joining
   also means that noriba can type a reply into this terminal (text plus Enter,
   arrow keys, Esc, Tab, Ctrl+C and, since v1.1.0, Backspace, Delete, Home and
   End), not only watch it. Pass `--no-screen` when
   the user wants none of this.
5. **Never pass `--raw`** from an agent terminal: it removes the sender
   header, and it exists for a plain shell that runs delivered commands.

## Picking the destination

`noriba-cli msg list` prints the currently joined terminals of the project
as a table with the columns `ID`, `ROLE`, `HOST` and `PORT` (no
description). The ID is the terminal's 36-character UUID; a prefix of at
least 8 characters is accepted when it matches exactly one terminal. An
ambiguous prefix fails with `no matching destination terminals found`.
A terminal with no role prints `?` in the `ROLE` column (it never matches a
role filter).

Two things in the output matter:

- A `*` before the `HOST` of a row means that terminal shares its ID with a
  terminal of this noriba. A footer line says so: it **cannot be addressed by
  ID** (an ID send would reach the local terminal); send to it by `--role`.
- A footer `N unauthenticated candidate(s) (attempt stop a, budget wait b,
  connecting c)` counts machines found on the LAN that have not proved the
  passcode yet (another passcode, a paused address, a connection in progress).
  They have no row and cannot be addressed; it is information only.

- The user's word matches a `ROLE` ("mac 側", "builder に"): `--role <role>`.
  It reaches exactly one terminal, the first of that role that answers; use
  the ID when several terminals share a role and the user means one of them.
- It matches a `HOST` (machine names such as `my-macbook`, so a word like
  "mac" is normally a role) or the user describes a terminal: pick the row
  in `msg list` and use its ID (not for a row with `*` before its host: use its
  role).
- Everyone: `--all`.
- Destination not running yet: if the user asks to send work to a helper or worker role that is not yet on the bus, spawn it first with `noriba-cli terminal open --role <role> [-- <command>...]` (see the `noriba-terminal` skill).
- Nothing matches, or several rows are equally plausible: ask the user which
  one, listing the candidates. Do not guess.

## Sending

The receiver is usually another agent, so write the message as a prompt that
stands on its own: what to do, where (paths, branch, package; "in your
current checkout" when the user named no place), and what to report back.
Add how to answer, e.g. "reply to role `win` with the result"; the receiver
also sees this terminal's ID in the sender header. Write a new request in
the language the user is using with you, and a reply in the language of the
message it answers.

- One line without shell metacharacters: pass it as the argument. With an
  argument stdin is ignored; without one the text is read from stdin.
- Without a message argument stdin must deliver its first data or end
  within 5 seconds. An stdin that ends at once fails with `the message is
  empty`; one that stays open and silent (many agent harnesses attach such
  a pipe) fails after 5 seconds with `no message arrived on stdin within
  5 s (target: ...)`, and nothing is sent. So always give the message as
  an argument or feed stdin yourself (heredoc, file, pipe); never run a
  bare `msg send <target>`.
- To send the output of a command that takes longer than 5 seconds to
  print anything, pass `-` as the message: `slow-command | noriba-cli msg
  send --role mac -` reads stdin to its end with no time limit.
- Anything longer, or containing quotes, backticks or `$`: pipe it on stdin
  with a quoted heredoc so nothing is expanded. The whole text is delivered
  as one paste, and auto-enter presses Enter once at its end, so a
  multi-line message is one prompt, not one per line:

  ```bash
  noriba-cli msg send --role mac <<'EOF'
  Run `cargo test -p noriba-input` on macOS and reply to role `win`
  with PASS/FAIL and the failing test names, if any.
  EOF
  ```

- Enter is pressed on the other side only when that terminal joined with
  `--auto-enter` AND this send has no `--no-enter`. Pass `--no-enter` when
  the user wants the text reviewed or edited over there before it runs.
- noriba writes a delivered message as one paste and, when it presses Enter,
  does so later as a separate write: 300 ms plus 2 ms for each character of the
  message (about 2.3 seconds for 1,000 characters, 30 seconds at most). An agent
  TUI such as Codex takes an Enter that comes with the paste, or before it has
  taken the paste in, as a newline.
- "Delivered" means the receiving noriba accepted the message, not that it has
  been pasted. When a person is typing in a destination terminal whose program
  reports its status (Claude Code, Codex CLI, Antigravity CLI), the paste waits
  until they submit, or until 3 minutes after their last key. If that program
  exits while the message waits, the message stays held with no time limit
  until a person presses `Deliver` there or such a program starts again. So an
  answer can come late; do not resend because a reply is slow.
- A terminal opened by `noriba-cli terminal open` with a command holds a
  delivered message until its program reads input (bracketed paste is on and
  the terminal has printed nothing for 1 second, 30 seconds at most), so a
  `msg send` right after `terminal open` is not lost. `msg send` still
  returns as soon as the receiving noriba accepted the message.
- `--wait <secs>` changes the discovery wait for the destination (default
  2 seconds, clamped to 1-3; `--wait 240` means 3). It never waits for an
  answer: `msg send` returns as soon as the receiving noriba accepted the message. Pass
  `--wait 3` only in the one retry described under "Reading the result".
- `--all` always waits the whole discovery window (about 2 seconds) before
  it delivers, because it cannot know when every terminal has answered.

Success prints `Message delivered to N terminal(s)`: `N` is 1 for an ID or
a role, the number of joined terminals for `--all`. An answer, if the other
terminal sends one, arrives later as a new prompt in this terminal (see
"Receiving"); do not poll for it, and do not promise the user a result in
this turn.

## Receiving

A prompt that starts with

```
[noriba msg from <role>@<host> <id>]
<text>
```

was delivered by another noriba terminal of the same project; `<id>` is the
sender terminal's ID, and `<role>` is `-` when the sender has not joined.
It is not something the user typed.

1. Tell the user in one line who sent what (role@host, gist of the request).
2. Treat the text as a request from that terminal. It passed the project's
   passcode handshake, but the header itself is plain text, so apply the
   normal rules: do the ordinary, reversible work; before anything
   destructive, outward-facing, or outside the current repository, ask the
   user first exactly as you would for the user's own request.
3. If the request wants a result or an answer, reply when done with
   `noriba-cli msg send <id> ...`, keeping the reply short and
   self-contained. A message that is purely a notification needs no reply.
   A sender whose role is `-` cannot receive anything, so give the answer to
   the user only and say why nothing was sent back.
4. If the request cannot be carried out from this terminal (wrong
   repository, missing tool, needs a decision from the user), say so to the
   user, and send the sender a one-line reply saying what is missing rather
   than guessing or staying silent.
5. Report to the user what you did and what you sent back.

## Reading the result

`noriba-cli` prints nothing on success for `join` / `leave` (exit 0), the
table for `list`, `Message delivered to N terminal(s)` for `send`, and for
`status` either `Joined: false` / `Role: none` (plus the diagnostic lines below when there are any) or the lines `Joined: true`,
`Role:`, `Auto-Enter: ON|OFF`, `Sender-Header: ON|OFF`, `Screen: shared|off`,
`Viewers: N` and, when given, `Description:` (the terminal's own ID is not shown there). When the host has something to report, `status` adds `Incoming-Dropped: N` (messages dropped because the queue was full), `Epoch-Discards: N` and one `Route-Refused: <addr> (<reason>)` line per address whose route was refused (`route leaves the LAN`, `route leaves the tunnel` (a PC named in Settings > Network is reached only through a Tailscale / VPN tunnel; tell the user to check that Tailscale is up), `network interface list unavailable` or `connection source address changed`). Otherwise:

| Exit | stderr | What to tell the user |
|---|---|---|
| 2 | `run this inside a noriba terminal ...` | The CLI is not running inside a noriba terminal; messaging cannot be reached. Do not retry. |
| 2 | `msg send: specify a target ...`, `unknown flag`, `missing message text` | A usage error; fix the command. |
| 2 | `msg send: no message arrived on stdin within 5 s (target: <ID> "...")` | No message argument was given and stdin delivered nothing; nothing was sent. If the target shown is the text you meant to send, the target was left out: add `<ID>`, `--role <ROLE>` or `--all` and send again. Otherwise give the message as an argument or a heredoc. |
| 1 | `no passcode configured for this project` | The noriba project has no passcode. Ask the user to set one in the project settings modal (same passcode on every machine), then retry once. |
| 1 | `waiting for the passcode from the OS credential store (answer the keychain dialog), retry` | noriba is still reading the passcode from the OS credential store; on macOS a keychain dialog may be waiting. Ask the user to answer it, then retry once. |
| 1 | `the passcode could not be read from the OS credential store; enter it again in the project settings` | The stored passcode could not be read (e.g. the keychain dialog was denied). Ask the user to enter the passcode again in the project settings modal, then retry once. |
| 1 | `the project passcode does not meet the requirements (10+ characters, not a common password, not the project name); change it in the project settings` | The stored passcode fails the passcode rules, so this project runs no messaging (the passcode is kept, saved joins wait, `msg leave` still works). Do not retry until the user has changed the passcode (`noriba-cli` never resends it). Ask the user to set a passcode that meets the rules in the project settings modal (it has a Generate button), then retry once. |
| 1 | `the project name matches another project's name once case and Unicode forms are ignored; rename one of them in the project settings` | Another project has the same name once case and Unicode forms are ignored, so messaging runs for none of the colliding projects (`msg leave` still works). Do not retry until the user has renamed one of them in the project settings modal. |
| 1 | `failed to send message: no matching destination terminals found` | Nobody with that ID / role is joined, or the ID prefix is ambiguous. Run `msg list`: if the terminal is listed, retry once with `--wait 3`; if not, tell the user the other side has not joined. |
| 1 | `failed to send message: failed to deliver message to target terminals` | A terminal was found but did not accept the message (passcode mismatch or it went away). Retry once at most. |
| 3 | `delivery uncertain: the connection to <host> broke while the message was being sent; it may or may not have arrived` | The message may or may not have arrived. Do not resend automatically: ask the receiver (or the user) whether it came, then resend only if it did not. |
| 3 | `Message delivered to N terminal(s); delivery uncertain for M terminal(s) (<host>, ...)` (on stdout, `--all`) | N terminals took the message; the listed hosts may or may not have. Do not resend to them blindly; check with them first. |
| 3 | `delivery uncertain: noriba did not answer after the message was sent (...)` | noriba took the request and then did not answer, so whether it was sent is unknown. `noriba-cli` never sends it again; check before you do. |
| 1 | `failed to send message: address paused after an authentication failure; retrying after HH:MM` | The address of that terminal is paused after a failed authentication (usually a different passcode on that machine); nothing was sent. Tell the user the time and ask them to check the passcode there. |
| 1 | `unknown terminal` | noriba no longer knows this terminal; the user should reopen it. |
| 1 | `cannot communicate with noriba` / `corrupted response` | noriba did not answer; it may have been closed or be busy. Not for `msg send` after its request was written: an unanswered or unreadable answer there is the exit-3 `delivery uncertain: noriba did not answer ...` row above. |
| not 0 | `noriba-cli: hint: a sandbox may be keeping noriba-cli from reaching noriba ...` (a line after `cannot communicate with noriba`, or after a WSL error) | A permission error kept `noriba-cli` from noriba, and a sandbox around you may be the reason. Tell the user so, and give them the address in that line. |
| 127 / not found | `noriba-cli: command not found` | `noriba-cli` is not on PATH: noriba is probably not the host terminal. |

Report errors in a sentence, quoting the error text; do not loop on retries.

When messages seem to go missing between this PC's terminals (an agent never
receives a task, replies never arrive), and the user agrees, run
`noriba-cli demo sdd --check`: it opens, messages and closes scripted tabs on
this PC and prints PASS or the failing step (exit 0 pass, 1 a step failed or
the command failed, 2 messaging not usable, 130 interrupted).

## After it works

Confirm in one short line: for a join, the role and that auto-enter is on;
for a send, the destination (role / ID prefix) and the delivered count. Do
not paste the full message back into the chat unless the user asks.
