# Model tiers and launch commands

The user picks one cost tier per run, and every answerer uses that tier, so
the comparison shows the difference between the agents rather than between
model sizes.

> Model names here follow `noriba-subagent-driven-development/references/model-catalog.md`.
> When a model name changes in one file, change it in the other in the same commit.

## Tier → model

| Tier | Claude Code (`claude`) | Antigravity CLI (`agy`) | Codex CLI (`codex`) |
|---|---|---|---|
| high | `--model opus --effort high` | `--model gemini-4-argon-high --effort high` | `-m gpt-6-astra -c reasoning_effort="high"` |
| medium | `--model sonnet --effort medium` | `--model gemini-4-argon-medium --effort medium` | `-m gpt-6-sol -c reasoning_effort="medium"` |
| low | `--model haiku --effort low` | `--model gemini-3.8-flash-low --effort low` | `-m gpt-6-luna -c reasoning_effort="low"` |

**Never launch an answerer without an explicit model.** Left to its default, a
CLI may pick its most expensive model.

## Launch commands

Each command is the part after `--` in
`noriba-cli terminal open --background --role compare-<engine> --desc "agent-compare <RUN_ID>" -- <command>`.
Replace `<model flags>` with the row of the chosen tier.

| Engine | Command |
|---|---|
| `claude` | `claude <model flags> --permission-mode auto` |
| `agy` | `agy <model flags> --dangerously-skip-permissions` |
| `codex` | `codex <model flags> --dangerously-bypass-approvals-and-sandbox --disable daemon_auto_start` |

Example (low tier, Codex):

```bash
TID=$(noriba-cli terminal open --background --role compare-codex --desc "agent-compare 20261123-0712" -- codex -m gpt-6-luna -c reasoning_effort="low" --dangerously-bypass-approvals-and-sandbox --disable daemon_auto_start)
```

The permission flags are the ones the `noriba-subagent-driven-development`
skill uses. The answerers must be able to run `noriba-cli msg send` without a
confirmation prompt:

- Codex's sandbox cannot reach noriba's IPC at all (`os error 5` on Windows).
- Antigravity's plan mode still asks for each command.

So the ban on changes lives in the prompt (`prompts/answerer-prompt.md`), not
in the flags.

### Why Codex gets `--disable daemon_auto_start`

Recent Codex versions run shell commands through a background app-server
daemon. That daemon keeps the environment of the terminal it was first
started from, including that terminal's `NORIBA_TERMINAL_ID`. Once that tab
is closed, every `noriba-cli msg send` from any later Codex tab fails with
`unknown terminal`. Disabling the daemon makes Codex run commands in its own
tab, with its own terminal ID.

## Work and non-work

- **Work** (confidential, or training on the inputs not allowed): do not use
  `agy`. Consumer Antigravity tiers may train on inputs. Compare `claude` and
  `codex` only, and say that Antigravity was left out for this reason.
- **Non-work** (personal, open source): all three engines.
