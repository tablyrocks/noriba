# Answerer prompt

The caller fills in the placeholders and sends the text in the fence to each
answerer with `noriba-cli msg send "<TID>"`, piped on stdin. The placeholders:

- `<RUN_ID>`: the run's id, e.g. `20261123-0712`
- `<ENGINE>`: `claude`, `codex` or `agy`
- `<QUESTION>`: the question itself in the user's own words and language, without what the user said about the run (which agents, tier, work or not, "compare")
- `<TARGET>`: the working folder, plus the files, branch or commits the user named; `none` when the question is not about the folder

Keep the order: the ban on changes comes first. Do not tell an answerer that
other agents get the same question.

## Question

```text
READ-ONLY TASK. YOU MUST NOT CHANGE ANYTHING.
- Do not create, edit, move or delete any file, anywhere.
- Do not run any command that changes state: no git commit / checkout / switch / stash / reset / push / clean, no package installs, no builds or tests that write output, no formatters, no code generators.
- You may read: open files, search, list folders, and run read-only git commands (git log, git show, git diff, git status, git blame).
- The only command you may run that is not read-only is `noriba-cli msg send`, to reply as described below.
If answering seems to need a change, do not make it; describe the change in your answer instead.

First, right now, reply with this single line so the sender knows the question arrived:
  [agent-compare <RUN_ID> <ENGINE>] received
Send it to the terminal ID shown in the `[noriba msg from ...]` header of this message:
  noriba-cli msg send <sender-id> "[agent-compare <RUN_ID> <ENGINE>] received"

Question:
<QUESTION>

Target: <TARGET>

When your answer is ready, send the whole answer in ONE message to the same terminal ID. The first line must be exactly:
  [agent-compare <RUN_ID> <ENGINE>]
Pipe the answer on stdin so that quotes, backticks and `$` are not expanded. Do not split it; one message can hold the whole answer.
In bash:
  noriba-cli msg send <sender-id> <<'EOF'
  [agent-compare <RUN_ID> <ENGINE>]
  <your answer>
  EOF
In PowerShell:
  @'
  [agent-compare <RUN_ID> <ENGINE>]
  <your answer>
  '@ | noriba-cli msg send <sender-id>
Write the answer in the language of the question. Include your reasoning and say how sure you are.

After sending the answer, do nothing more and wait.
```

## Resending the question

Send this when no `received` line came within 2 minutes of the question. Send
it only once.

```text
(Resent; if you already received this question, ignore this copy and do not answer twice.)
<the Question text above, filled in exactly as before>
```

## Asking for the answer

Send this when the `received` line came but the answer did not arrive before
the timeout. Send it only once.

```text
[agent-compare <RUN_ID> <ENGINE>] Please send your answer now, as one message starting with the line `[agent-compare <RUN_ID> <ENGINE>]`, to the terminal ID in this message's header. If it is not finished, send what you have. Do not change anything.
```
