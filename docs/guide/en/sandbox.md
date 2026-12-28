# Using noriba-cli from a sandboxed agent

For people who run an AI coding agent such as Claude Code, Codex CLI or Antigravity CLI in a noriba terminal (#440, #445, #450). Read this when one of the following is true:

- The agent ran `noriba-cli` and it failed with a permission error. A line starting with `noriba-cli: hint:` may have sent you here.
- The agent runs in a sandbox and you are about to install the noriba skills.

This guide assumes a noriba version later than v1.0.0.

A sandbox limits what the commands an agent runs can write and which connections they can make. Each agent tool brings its own. It is not a noriba feature.

## 1. What to know first

`noriba-cli` is the command an agent uses to reach noriba's features. Two of them matter here:

- `noriba-cli terminal open` opens a new terminal and starts any command in it. noriba itself runs outside the sandbox, so the command it starts is **not sandboxed**.
- `noriba-cli msg send` sends instructions to an agent in another terminal. If that agent runs outside a sandbox, the instructions are carried out outside a sandbox.

So letting a sandboxed agent use `noriba-cli` is **the same as giving that agent a way to run commands outside the sandbox**. noriba has no setting that allows only some of its features.

### 1.1 When not to use it

If you sandbox the agent for one of these reasons, do not let it use `noriba-cli`, and do not install the noriba skills for it:

- You do not want the agent to make connections to the outside that you did not expect.
- You do not want the agent to run commands that you did not expect.

### 1.2 What protection is left when you use it

If you accept the risk and use `noriba-cli`, a sandbox that stays enabled only protects you from the agent's honest mistakes.

- A command run by mistake (for example, one that deletes files outside the working folder) is still restricted inside the sandbox.
- An agent steered by malicious instructions is not stopped, because it can start a command outside the sandbox with `noriba-cli terminal open`. Such instructions can be planted in the text of a file or a web page the agent reads.

## 2. The methods you can choose

There are three methods. Which of them you can use depends on the agent and the OS.

| Method | What it does | Protection by the sandbox |
| :- | :- | :- |
| Run without a sandbox | Turn the agent's sandbox off | None |
| Allow only the IPC endpoint | Keep the sandbox on, and allow only the connection to noriba in the settings | Only against honest mistakes |
| Run `noriba-cli` outside the sandbox | Keep the sandbox on, and run only `noriba-cli` outside the sandbox, through an approval or an allow rule | Only against honest mistakes |

The IPC endpoint is where noriba listens for connections from `noriba-cli`: a Unix socket on macOS, a named pipe on Windows.

| Agent | When the sandbox stops `noriba-cli` | Run without a sandbox | Allow only the IPC endpoint | Run `noriba-cli` outside the sandbox |
| :- | :- | :- | :- | :- |
| Claude Code | On macOS and in WSL, once you enable the sandbox. On Windows the sandbox does not work | Works (the default) | macOS only | Works |
| Codex CLI | On macOS and in WSL, with no settings at all. In an ordinary session on Windows it was not stopped | Works | macOS only (several settings) | Works. With a saved rule it runs with no confirmation. With the approval policy `on-request`, it runs when you approve on the confirmation screen |
| Antigravity CLI | On macOS, on Windows and in WSL, when the sandbox is enabled and in auto mode | Works | No such setting | Works |

The "Run `noriba-cli` outside the sandbox" method depends on the agent running the command again outside the sandbox after the first failure. If you ask the agent to run a command "exactly once", it may end with the failure and not run it again. "Exclude it from the sandbox" in Claude Code and "Save a rule" in Codex CLI run `noriba-cli` outside the sandbox from the first run, so they do not depend on how you ask.

## 3. Finding the folder of the IPC endpoint (macOS)

The "Allow only the IPC endpoint" method needs the folder that holds the IPC endpoint in the settings. Run this in a noriba terminal:

```sh
dirname "$NORIBA_IPC"
```

- It prints your per-user temporary folder. It starts with `/var/folders/` and ends with `/T`.
- The file name of the socket changes each time noriba starts, so the settings name the folder, not the file.
- Allowing the folder also lets the agent's commands connect to the sockets other apps keep in the same folder.
- On Windows this command prints `\\.\pipe`, because the IPC endpoint is a named pipe. This method cannot be used on Windows or in WSL, so you do not need this section there.

## 4. Claude Code

Claude Code's sandbox is off until you enable it. While it is off, `noriba-cli` just works (this is the "Run without a sandbox" method). On Windows, Claude Code's sandbox does not work, so there is nothing to do.

The steps below are for macOS with the sandbox enabled. For WSL see [7. Using it in WSL](#7-using-it-in-wsl). The settings go in `~/.claude/settings.json` or in the project's `.claude/settings.local.json`.

### 4.1 Allow only the IPC endpoint

Put the folder you found in [3.](#3-finding-the-folder-of-the-ipc-endpoint-macos) in `sandbox.network.allowUnixSockets`.

```json
{
  "sandbox": {
    "enabled": true,
    "network": {
      "allowUnixSockets": ["/var/folders/xx/xxxxxxxx/T"]
    }
  }
}
```

- With this setting alone, `noriba-cli` reaches noriba from inside the sandbox. Connections to the outside stay closed.
- If you forbid running again outside the sandbox (`sandbox.allowUnsandboxedCommands` set to `false`), the methods you can use are this one and "exclude it from the sandbox" in [4.2](#42-run-noriba-cli-outside-the-sandbox).

### 4.2 Run noriba-cli outside the sandbox

There are three ways.

| Way | Setting | What happens |
| :- | :- | :- |
| Approve each time | None | `noriba-cli` first runs inside the sandbox and fails. The agent asks to run it again outside the sandbox, and a confirmation headed "Bash command · unsandboxed" appears. When you approve, it runs outside the sandbox |
| Add an allow rule | A rule such as `Bash(noriba-cli msg *)` in `permissions.allow` | The first run fails inside the sandbox, and the second run outside the sandbox goes through with no confirmation |
| Exclude it from the sandbox | `noriba-cli *` in `sandbox.excludedCommands` | `noriba-cli` runs outside the sandbox from the first run |

- In the auto permission mode, a classifier decides about the run outside the sandbox.
- `noriba-cli` alone in `sandbox.excludedCommands` has no effect. Write `noriba-cli *`.
- A wide allow rule such as `Bash(noriba-cli *)` also lets `noriba-cli terminal open` run outside the sandbox with no confirmation.
- The first confirmation (inside the sandbox) offers "Yes, and don't ask again for: noriba-cli msg \*". Choosing it is the same as adding the allow rule.

### 4.3 When you use the noriba skills

The noriba skills list `noriba-cli` commands in `allowed-tools` at the top of each skill. In Claude Code these act as allow rules once the skill is loaded.

- The only confirmation you see is the one that asks whether the skill may be used.
- After that, `noriba-cli` fails inside the sandbox and runs again outside the sandbox with no confirmation. Nothing on the screen says that it left the sandbox.
- So installing the noriba skills in Claude Code is the same as choosing "add an allow rule" in [4.2](#42-run-noriba-cli-outside-the-sandbox).

## 5. Codex CLI

On macOS, Codex CLI runs commands inside a sandbox with no settings at all. In an ordinary session on Windows, the connection of `noriba-cli` was not stopped.

The steps below are for macOS. For WSL see [7. Using it in WSL](#7-using-it-in-wsl).

### 5.1 Run without a sandbox

Start Codex with `--sandbox danger-full-access`, or set `sandbox_mode` to `danger-full-access` in the configuration file (`~/.codex/config.toml`). All limits on files and connections are gone. Approvals are a separate setting and stay.

### 5.2 Allow only the IPC endpoint

Create a permission profile and select it as the default. Permission profiles are a feature the Codex documentation calls beta. `<folder>` is the folder you found in [3.](#3-finding-the-folder-of-the-ipc-endpoint-macos).

In a configuration file it looks like this. A project's `.codex/config.toml` is loaded only for a project you have marked as trusted.

```toml
default_permissions = "noriba"

[permissions.noriba]
extends = ":workspace"

[permissions.noriba.network]
enabled = true

[permissions.noriba.network.unix_sockets]
"<folder>" = "allow"

[features]
network_proxy = true
```

Given at start, it looks like this:

```sh
codex \
  -c 'default_permissions="noriba"' \
  -c 'permissions.noriba.extends=":workspace"' \
  -c 'permissions.noriba.network.enabled=true' \
  -c 'permissions.noriba.network.unix_sockets={"<folder>"="allow"}' \
  -c 'features.network_proxy=true'
```

- All five settings are needed. Without `network.enabled` and `features.network_proxy`, allowing the socket has no effect.
- With these settings, `noriba-cli` reaches noriba from inside the sandbox. A proxy stops connections to the outside.
- Do not pass `--sandbox` together with them: the permission profile is then ignored with no warning.
- The name of the profile (`noriba` in the example) is yours to choose.

### 5.3 Run noriba-cli outside the sandbox

There are three ways.

| Way | Setting | What happens |
| :- | :- | :- |
| Save a rule | A rule that allows `noriba-cli` commands in `~/.codex/rules/default.rules` | A command the rule matches runs outside the sandbox from the first run, with no confirmation. The agent does not need to request a run outside the sandbox |
| Approve each confirmation | Start with the approval policy `on-request` (`-a on-request`) | When the agent requests a run outside the sandbox, a confirmation screen appears. An approved command runs outside the sandbox |
| Leave it to the automatic reviewer | `approvals_reviewer = "auto_review"` | When the agent requests a run outside the sandbox, the reviewer decides, and an approved command runs outside the sandbox |

A rule looks like this. This example allows commands that start with `noriba-cli msg`.

```python
prefix_rule(pattern=["noriba-cli", "msg"], decision="allow")
```

You can check whether a rule matches a command with the following command. It does not run the command. When the rule matches, the output contains `"decision":"allow"`.

```sh
codex execpolicy check -r ~/.codex/rules/default.rules -- noriba-cli msg status
```

- With a saved rule, a matching `noriba-cli` command runs with no confirmation screen and with nothing that says it runs outside the sandbox. You accept the risk in [1.](#1-what-to-know-first) without being asked each time.
- The rule worked in interactive sessions and in `codex exec`.
- The words you list decide what the rule covers. `["noriba-cli", "msg"]` allows every `msg` operation, including `msg send` and `msg join`. More words narrow it, as in `["noriba-cli", "msg", "status"]`. With `["noriba-cli"]`, `noriba-cli terminal open` also runs outside the sandbox with no confirmation.
- The second choice of the confirmation screen, "Yes, and don't ask again for commands that start with ...", makes Codex write a rule to the same file. It covers the words shown in the choice (the three words `noriba-cli msg status` when that command was approved).
- In an interactive session started with no flags and with no approval policy in the configuration file (`/status` shows `Workspace (granular)` as Permissions), a request to run outside the sandbox was rejected automatically with no confirmation screen when no rule was saved. To answer confirmations yourself, start with `-a on-request` (`/status` then shows `Workspace (Ask for approval)`). A saved rule worked in both kinds of session.
- With "Approve each confirmation" and "Leave it to the automatic reviewer", the agent does not always request a run outside the sandbox by itself. It did when asked "if the sandbox blocks it, request to run it outside the sandbox". When not asked, it ended with the failure.
- To keep the sandbox on and not depend on how you ask, use "Save a rule" or the method in [5.2](#52-allow-only-the-ipc-endpoint).

## 6. Antigravity CLI

Antigravity CLI's sandbox works when `enableTerminalSandbox` is `true`, when it is started with `--sandbox`, and in auto mode. It stops the connection of `noriba-cli` on macOS and on Windows alike.

Antigravity CLI has no setting that allows only the IPC endpoint. The methods you can use are "Run without a sandbox" and "Run `noriba-cli` outside the sandbox". For WSL see [7. Using it in WSL](#7-using-it-in-wsl).

### 6.1 Run without a sandbox

Set `enableTerminalSandbox` to `false` in the settings file (`~/.gemini/antigravity-cli/settings.json`) and do not use auto mode. Auto mode enables the sandbox by itself.

### 6.2 Run noriba-cli outside the sandbox

| Way | Setting | What happens |
| :- | :- | :- |
| Approve each time | None | `noriba-cli` first runs inside the sandbox and fails. The agent asks to run it again outside the sandbox, and a confirmation appears. When you approve, it runs outside the sandbox |
| Add an allow rule | Rules in `permissions.allow` of the settings file | The first run fails inside the sandbox, and the second run outside the sandbox goes through with no confirmation |

Allow rules look like this. The first one applies when the whole command line matches; the second one is a regular expression, marked with `regex:`, that allows every command starting with `noriba-cli msg`.

```json
{
  "permissions": {
    "allow": [
      "command(noriba-cli msg status)",
      "command(regex:^noriba-cli msg .*)"
    ]
  }
}
```

- The confirmation for the run outside the sandbox has the same text as the first one. Nothing says that the command will run outside the sandbox. When a confirmation for the same command appears a second time, it is the one for the run outside the sandbox.
- Check the scope before you choose "always allow" on the confirmation screen. The scope is shown as "commands that start with 'noriba-cli'", which includes `noriba-cli terminal open`.
- A rule without `regex:` applies only when the whole line matches. Write one rule for each `noriba-cli` operation, or use `regex:`.
- In auto mode, a reviewing agent decides about the run outside the sandbox.

## 7. Using it in WSL

For an agent that runs in a WSL terminal opened in noriba on Windows. In WSL the agent's sandbox works through Linux mechanisms, and the methods you can use differ from those on macOS and Windows.

### 7.1 The methods you can use in WSL

- `noriba-cli` inside WSL is a shell script that starts the Windows `noriba-cli.exe`.
- A working sandbox does not let a Windows program start. `noriba-cli` fails before it connects to noriba.
- So the "Allow only the IPC endpoint" method cannot be used in WSL. What you can use are the "Run without a sandbox" method and the "Run `noriba-cli` outside the sandbox" method.

### 7.2 Claude Code (WSL)

- The sandbox needs `bwrap` and `socat` in WSL. Without `socat`, setting `sandbox.enabled` to `true` prints a warning and commands run with no sandbox. `noriba-cli` then works, but the sandbox protects nothing.
- Run outside the sandbox (exclude it from the sandbox): with `noriba-cli *` in `sandbox.excludedCommands`, `noriba-cli` runs outside the sandbox from the first run.
- Run outside the sandbox (add an allow rule): with an allow rule such as `Bash(noriba-cli msg *)` in `permissions.allow`, the first run fails inside the sandbox and the second run outside the sandbox goes through with no confirmation. The caution about wide rules in [4.2](#42-run-noriba-cli-outside-the-sandbox) applies here too.
- Run outside the sandbox (approve each time): with no rule, the same "Bash command · unsandboxed" confirmation as on macOS appears.
- `sandbox.network.allowUnixSockets` has no effect in WSL.

### 7.3 Codex CLI (WSL)

- Run without a sandbox: with `sandbox_mode` set to `danger-full-access`, `noriba-cli` works.
- Run outside the sandbox: the three ways in [5.3](#53-run-noriba-cli-outside-the-sandbox) (save a rule, approve each confirmation, leave it to the automatic reviewer) gave the same results in WSL as on macOS. The rule is written the same way and the same notes apply.
- The "Allow only the IPC endpoint" method cannot be used in WSL, so what does not depend on how you ask is the "Run without a sandbox" method and "Save a rule".
- Allowing `/run/WSL` in a permission profile, or enabling the network, has no effect.

### 7.4 Antigravity CLI (WSL)

- Run without a sandbox: `noriba-cli` just works.
- Run outside the sandbox: both with an approval and with an allow rule (written as in [6.2](#62-run-noriba-cli-outside-the-sandbox)), the first run failed inside the sandbox and the second run outside the sandbox went through. Sometimes the agent did not run the command again outside the sandbox.

### 7.5 When it does not work in WSL

| Message or symptom | Likely cause |
| :- | :- |
| An error starting with `WSL` that contains `UtilBindVsockAnyPort:317: socket failed 1` or `UtilConnectUnix:552: connect failed 2` | The sandbox stops the Windows program from starting. The `noriba-cli: hint:` line follows it |
| A warning containing `Sandbox disabled` and `socat not installed` (Claude Code) | The sandbox is not working. Commands run with no restriction |
| `noriba-cli: command not found` (Antigravity CLI with the sandbox) | The folder of the shell script is not visible from inside the sandbox. The run outside the sandbox finds it |
| The command never returns (Antigravity CLI) | noriba is v1.0.0 or older (#442). Update noriba |

## 8. When you use the noriba skills

The noriba skills (`noriba-messaging`, `noriba-terminal`, `noriba-viewer`, `noriba-list`, `noriba-guided-tour`, `noriba-subagent-driven-development`) all call `noriba-cli`. So the skills are only for those who accept the risk in [1.](#1-what-to-know-first).

- To use the skills from a sandboxed agent, you need one of the three methods in [2. The methods you can choose](#2-the-methods-you-can-choose).
- In Claude Code, installing the skills means choosing "add an allow rule" of the "Run `noriba-cli` outside the sandbox" method ([4.3](#43-when-you-use-the-noriba-skills)).
- Codex CLI and Antigravity CLI did not treat a skill's `allowed-tools` as a permission. Installing the skills does not change how approvals behave there. To run without confirmations in Codex CLI, save a rule ([5.3](#53-run-noriba-cli-outside-the-sandbox)).
- `noriba-terminal` and `noriba-subagent-driven-development` use `noriba-cli terminal open`: the agent starts other agents and commands in new terminals.

## 9. When it does not work

| Message or symptom | Likely cause |
| :- | :- |
| `noriba-cli: hint: a sandbox may be keeping noriba-cli from reaching noriba ...` | `noriba-cli` adds this line when a permission error kept it from noriba (in WSL: when no Windows program could be started). A sandbox may be the reason; it is not certain (in WSL the line also appears when WSL cannot start Windows programs for another reason, such as interop being turned off). Look up the error on the line before it in this table |
| `Operation not permitted (os error 1)` (macOS) | The sandbox stops the connection to the Unix socket |
| `Access is denied. (os error 5)` (Windows) | A command inside the sandbox cannot connect to the named pipe |
| `Command denied by sandbox` (Codex CLI) | Same as above. Codex replaces the error text |
| A request to run outside the sandbox is rejected with no confirmation screen (Codex CLI). The error text contains `sandbox_approval: false` | The approval policy of the session does not accept such requests. Start with `-a on-request`, or save a rule ([5.3](#53-run-noriba-cli-outside-the-sandbox)) |
| `noriba-cli: unknown terminal` (Codex CLI, an interactive session started with no flags) | Not related to a sandbox. Codex's background server (`/status` shows `Server: Local background server`) was started earlier in another terminal and still carries that terminal's `NORIBA_TERMINAL_ID`. A session started with a `-c` option does not use the background server and did not show this |
| `run this inside a noriba terminal` | Not related to a sandbox. The agent is not running inside a noriba terminal |
| Antigravity CLI, run with nobody answering, ends without running the command | An operation that needs approval was rejected automatically. The exit code is still 0 |
| Codex CLI fails although you added a permission profile | `--sandbox` is passed as well, so the permission profile is ignored |
| It ends with the failure although you chose the "Run `noriba-cli` outside the sandbox" method | The agent did not run the command again outside the sandbox. Ask it to "run it again outside the sandbox if it fails" |

## 10. What was tested, and what was not

The steps in this guide were tested from 2026-12-25 to 2026-12-28 with the versions below. Agent tools change quickly, so the names of settings and the behavior may differ in newer versions.

- Claude Code 2.1.358, Codex CLI 0.180.0, Antigravity CLI 1.6.4
- macOS 27.0.1 (noriba v0.14.0), Windows 11 (noriba v1.0.0), Ubuntu 24.04 in WSL2 on Windows 11 (noriba v1.0.0)
- One PC for each OS, and in most cases a single run.

Not tested:

- Settings written in the per-user settings files (`~/.claude/settings.json`, `~/.codex/config.toml`, `~/.gemini/antigravity-cli/settings.json`). What was tested are settings in a project's settings file and settings given at start. The Codex CLI rules file (`~/.codex/rules/default.rules`) was tested as the per-user file.
- Codex CLI with its Windows sandbox enabled. What was tested is a PC with the feature flags at their defaults.
- Whether a Codex CLI rule also matches a command that names `noriba-cli` by an absolute path or has `env` in front. What was tested is the command written with the bare name `noriba-cli`.
- A reliable way to fix Codex CLI's background server when it still carries the `NORIBA_TERMINAL_ID` of an old terminal.
- A saved rule in Codex CLI on Windows.
- Linux other than WSL.
- Antigravity CLI in WSL with an installed noriba later than v1.0.0. What was tested is v1.0.0 combined with copies of the `noriba-cli` files that change in the later version.
- How Codex CLI and Antigravity CLI treat a skill's `allowed-tools` on macOS and Windows. What was tested is WSL.
