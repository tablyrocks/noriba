# Model Catalog & CLI Reference

**Last verified: 2026-12-30** with Claude Code 2.1.358, codex-cli 0.180.0 and agy 1.6.5.

This file is the single source of the model names this skill uses. `SKILL.md` names no model: it launches every subagent through a launch line (`<WORKER_LAUNCH>`, `<REVIEWER_LAUNCH>`, `<LEAD_LAUNCH>`) that Step 0.1 copies from [section 3](#3-launch-lines-by-role) into `environment.md`. When a vendor adds or retires a model, change this file alone, following [section 5](#5-refreshing-this-catalog).

---

## 1. Data Privacy & Compliance Boundaries

Before selecting a CLI engine, determine the data confidentiality requirements:

### Work / Confidential Projects (`privacy_mode: work`)
- **Prohibited**: Antigravity CLI (`agy`) under consumer subscription tiers (such as "Google AI Pro"), where transmitted prompt and code data are used for model training.
- **Allowed**:
  - **Claude Code (`claude`)**: Anthropic commercial API tier (Zero-Data-Retention / no model training on customer prompts).
  - **OpenAI Codex CLI (`codex`)**: API commercial tier (no model training on customer inputs).
  - Enterprise-managed instances with explicit data training opt-outs.

### Non-Work / Personal / Open Source Projects (`privacy_mode: non-work`)
- **Allowed**: All CLI engines including `agy`.

---

## 2. Selectable Models

Every value below is accepted by the engine's model flag as of the date above. The lists depend on the account and plan, so confirm with the command named under each engine before a run.

### Claude Code (`claude --model <alias|id> --effort <level>`)

| Alias | Model | Full ID | Notes |
| :--- | :--- | :--- | :--- |
| `fable` | Fable 5.2 | `claude-fable-5-2` | Most capable. No plan includes it by default; it can bill to usage credits. Needs Claude Code 2.1.321 or later. |
| `opus` (same as `best`) | Opus 5.6 | `claude-opus-5-6` | The account default on Pro, Max, Team and API. Needs Claude Code 2.1.354 or later. On Enterprise the default is Opus 5.5 (`claude-opus-5-5`) until the organization allows Opus 5.6. |
| `sonnet` | Sonnet 5.6 | `claude-sonnet-5-6` | Balanced. Needs Claude Code 2.1.354 or later. |
| `haiku` | Haiku 5.5 | `claude-haiku-5-5` | Fastest and cheapest. |
| `opusplan` | Opus in plan mode, Sonnet otherwise | | |
| `opus[1m]`, `sonnet[1m]`, `opusplan[1m]` | 1M-token context variants | | No effect on the models above, which have a 1M-token window already. |
| `default` | Clears the override | | Never use it for a subagent: it resolves to the account default. |

- The aliases above resolve as shown on the Anthropic API; on Bedrock, Foundry and other providers `haiku` resolves to Haiku 4.5, and an alias can resolve to an older model in some regions or under an organization's restrictions, so give the full ID there.
- Effort levels: `low`, `medium`, `high`, `xhigh`, `max` on all four models (default `medium`).
- Confirm with `/model` inside Claude Code, or the model configuration page of the Claude Code docs (`https://code.claude.com/docs/en/model-config`).

### OpenAI Codex CLI (`codex -m <id> -c model_reasoning_effort="<level>"`)

| ID | Positioning | Context | Effort levels |
| :--- | :--- | :--- | :--- |
| `gpt-6.3-astra` | Most capable. | 272k | `low` to `ultra`, and `persistent` |
| `gpt-6.2-sol` | Fast, go-to model for coding and everyday work. | 500k | `low` to `ultra` |
| `gpt-6.2-astra` | Previous generation of Astra. | 272k | `low` to `ultra` |
| `gpt-6.1-terra` | Efficient; visual understanding and computer use. | 500k | `low` to `ultra` |
| `gpt-6.1-sol` | Previous generation of Sol. | 500k | `low` to `ultra` |
| `gpt-6-astra` | Older generation of Astra. | 272k | `low` to `ultra` |
| `gpt-6-sol` | Legacy. | 272k | `low` to `ultra` |
| `gpt-6-luna` | Fast and affordable, for easier tasks. | 272k | `low` to `max` |
| `gpt-5.6-luna` | Legacy. | 272k | `low` to `max` |

- Effort levels in order: `low`, `medium`, `high`, `xhigh`, `max`, `ultra`. `persistent` ("keep working on long-running tasks") is a mode of `gpt-6.3-astra` alone and is not used by this skill.
- `gpt-5.6-sol` and `gpt-5.6-terra`, announced to retire on 2026-12-23, are no longer listed.
- Confirm with `codex debug models` (JSON; the entries whose `visibility` is `list` are the selectable ones) or `/model` inside Codex.

### Antigravity CLI (`agy --model <id> --effort <level>`) *(Non-Work Only)*

The reasoning level is part of the model ID (`<family>-<level>`); pass the same level to `--effort`.

| Family | IDs | Positioning |
| :--- | :--- | :--- |
| Gemini 4 Neon | `gemini-4-neon-low`, `-medium`, `-high`, `-xhigh` | Demanding coding work. The default for new conversations on paid plans. Not on the Free and Plus plans. |
| Gemini 4 Carbon | `gemini-4-carbon-low`, `-medium`, `-high` | Deepest long-horizon work; costs more per task than Neon. Not on the Free and Plus plans. |
| Gemini Helium | `gemini-helium-low`, `-medium`, `-high`, `-xhigh` | Fast, high-efficiency execution: high-frequency coding work and parallel subagent tasks. On every plan; the default on the Free and Plus plans. The ID has no `4`. |
| Gemini 4 Hydrogen | `gemini-4-hydrogen-low`, `-medium`, `-high`, `-xhigh` | Fast everyday execution. On every plan; agy's fallback when Helium is unavailable. |
| Orchestrator | `gemini-pro-orchestrator-neon`, `gemini-pro-orchestrator` (Carbon) | A planner model plus an executor model. Takes no `--effort`. Not used by this skill, which does its own orchestration. |
| Claude (through agy) | `claude-opus-5-5-low`, `-medium`, `-high`; `claude-sonnet-5-5-low`, `-medium`, `-high` | Paid plans only. |

- Gemini 4 Argon, Gemini 3.8 Flash, GPT-OSS 120B and `gemini-pro-orchestrator-argon`, announced to leave on 2026-11-30, are no longer listed by `agy models`.
- Confirm with `agy models` (one `<id>` and display name per line) or `/model` inside agy. Availability by plan is on `https://antigravity.google/docs/models`.

---

## 3. Launch Lines by Role

Token economics dictate where compute is spent:
- **Workers** consume ~80–90% of total plan tokens through multi-turn tool loops, test runs, and compiler error cycles. Fast, cost-effective models with low reasoning effort maximize speed while preventing cost explosion.
- **Reviewers** consume <15% of total tokens in a single read-only turn. Capable models with high reasoning effort maximize bug detection ROI.

Step 0.1 copies the three lines of the chosen engine into `environment.md`, and every `noriba-cli sdd open ... -- <..._LAUNCH>` in `SKILL.md` runs them verbatim.

| Launch line | Roles |
| :--- | :--- |
| `<WORKER_LAUNCH>` | Implementer (Worker) |
| `<REVIEWER_LAUNCH>` | Spec Compliance, Code Quality, Security and Whole-Branch Reviewers |
| `<LEAD_LAUNCH>` | Sub-Controller (Area Lead) |

### Claude Code (`claude`)
- `<WORKER_LAUNCH>`: `claude --model sonnet --effort low --permission-mode auto`
  - A plan made only of small, mechanical tasks may use `--model haiku` instead.
- `<REVIEWER_LAUNCH>`: `claude --model opus --effort high --permission-mode auto`
- `<LEAD_LAUNCH>`: `claude --model sonnet --effort medium --permission-mode auto`
- **Permission Mode**: `--permission-mode auto`. Do not use `--dangerously-skip-permissions`: when the controller itself runs in auto mode, the auto mode classifier blocks a launch with that flag as undermining oversight, and no subagent starts. Auto mode lets workers and reviewers run to completion without stopping for permission prompts.

### OpenAI Codex CLI (`codex`)
- `<WORKER_LAUNCH>`: `codex -m gpt-6.2-sol -c model_reasoning_effort="low" -a on-request -c approvals_reviewer="auto_review" -c check_for_update_on_startup=false`
  - A plan made only of small, mechanical tasks may use `-m gpt-6-luna` instead.
- `<REVIEWER_LAUNCH>`: `codex -m gpt-6.3-astra -c model_reasoning_effort="high" -a on-request -c approvals_reviewer="auto_review" -c check_for_update_on_startup=false`
- `<LEAD_LAUNCH>`: `codex -m gpt-6.2-sol -c model_reasoning_effort="medium" -a on-request -c approvals_reviewer="auto_review" -c check_for_update_on_startup=false`
- **Permission Mode**: `-a on-request -c approvals_reviewer="auto_review" -c check_for_update_on_startup=false`. Do not use `--dangerously-bypass-approvals-and-sandbox`: when the controller itself runs in auto mode, the auto mode classifier blocks a launch with that flag as undermining oversight, and no subagent starts. `approvals_reviewer="auto_review"` hands approval requests to Codex's own reviewer; `check_for_update_on_startup=false` keeps Codex's startup update prompt off the screen (its first choice runs `npm install -g`, and a delivered Enter would pick it). Measured on 2026-11-28 with codex-cli 0.171.0.

### Antigravity CLI (`agy`) *(Non-Work Only)*
- `<WORKER_LAUNCH>`: `agy --model gemini-helium-low --effort low --mode auto`
  - A task that spans a complex subsystem may use `--model gemini-helium-medium --effort medium` instead.
  - When Helium is unavailable, `--model gemini-4-hydrogen-low --effort low` is the fallback.
- `<REVIEWER_LAUNCH>`: `agy --model gemini-4-neon-high --effort high --mode auto`
  - `--model gemini-4-carbon-high --effort high` is the deeper and costlier alternative on plans that include Carbon.
- `<LEAD_LAUNCH>`: `agy --model gemini-4-neon-medium --effort medium --mode auto`
- **Permission Mode**: `--mode auto`. Do not use `--dangerously-skip-permissions`: when the controller itself runs in auto mode, the auto mode classifier blocks a launch with that flag as undermining oversight, and no subagent starts. `--mode auto` approves edits and safe commands automatically. Measured on 2026-11-28 with agy 1.5.18.

---

## 4. Invariants

> [!IMPORTANT]
> **Mandatory Model Flag Rule**: Subagents must NEVER be spawned without an explicit model flag (`--model <MODEL>`, or `-m <MODEL>` for Codex). Omitting it falls back to the host machine's default model (often the most expensive one, e.g. Opus 5.6), violating cost control invariants.

> [!IMPORTANT]
> **Pure Messaging Invariant**: Subagents are NEVER given prompt strings or initial instruction flags as CLI arguments (such as positional `<prompt>` or `-i "<prompt>"`). Instead, subagents are launched bare and interactively, awaiting their initial bootstrap instructions delivered exclusively as a message (`noriba-cli sdd open` / `sdd send`, which use `msg send` underneath).

---

## 5. Refreshing This Catalog

Models are added and retired every few weeks. Refresh the catalog when the "Last verified" date is more than a month old, when a launch fails on its model name, or when a vendor announces a change:

1. List what each engine offers now: `agy models`, `codex debug models`, and the Claude Code model configuration page.
2. Update the tables in section 2, including retirement dates.
3. Re-pick the launch lines in section 3 by the rule there (worker: the fast, affordable current-generation model at low effort; reviewer: the capable current-generation model at high effort; lead: a capable model at medium effort). Never leave a retiring model in a launch line.
4. Try each new model ID once in print mode before relying on it, for example `agy -p "Reply with exactly: ok" --model <id>` or `codex exec --skip-git-repo-check -s read-only -m <id> "Reply with exactly: ok"`.
5. Update the "Last verified" line with the date and the CLI versions.
