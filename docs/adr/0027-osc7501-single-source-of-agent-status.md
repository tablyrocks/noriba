# ADR 0027: In a session that has sent OSC 7501 (Program Status Protocol) once, agent status is decided by it alone (no more guessing from the title / bell)

**Status:** Accepted (later changes noted below, 2026-12-30)
**Date:** 2026-10-24
**Recorded:** 2026-12-06 (recorded after the fact in Issue #349)
**Deciders:** Yoichiro
**Consulted:** Claude Code
**Supersedes:** The wait guessing of the v0.4.23 design spec [`2026-10-06-noriba-v0.4.23-attention-design.md`](../superpowers/specs/2026-10-06-noriba-v0.4.23-attention-design.md) §0 / §2.4 / §2.5, "use the title (OSC 0 / 2) as the main clue, supplemented by notification OSCs and BEL" (in part; only for sessions that sent OSC 7501)

## Context

In v0.4.23, whether an agent was waiting for input was decided by guessing. An agent is one command for its whole run, so OSC 133 cannot tell the states apart, and with default settings notification OSCs rarely come. The most reliable clue without configuration was the window title (v0.4.23 §0). Waiting for permission and waiting after completion were not separated in the UI, because agents do not distinguish them in their output (§0 things we will not do).

This guessing had limits (design spec [`2026-10-24-noriba-issue112-osc7501-program-status-design.md`](../superpowers/specs/2026-10-24-noriba-issue112-osc7501-program-status-design.md) §1.1). Antigravity CLI (`agy`) does not emit a title by default, so there was no way to know it was waiting for approval (a known limit also in v0.4.23 R11). With Claude Code, the `✳` in the title could not distinguish waiting for approval from completion, and even with notifications forced, approval waits were about 6 seconds late and completion about 60 seconds late.

OSC 7501 was defined in October 2026, and `agy` 1.4.0+ and Claude Code 2.1.295+ support it. If the terminal answers the `ESC ] 7501 ; ? BEL` sent at startup, the agent sends working / blocked (permission / question / auth) / done / error with `msg=`, with no configuration and no delay (§1.2).

## Decision

**In a session that has received OSC 7501 even once, waiting for input (`AttentionTracker`) is decided by OSC 7501 alone, without title classification (`classify_title`) or BEL. The process run state (`SessionStatus`) also gives OSC 7501 top priority** (design spec D1 (2) (3), §5.3).

- **The display name is separate (D1 (1))**: the terminal name is still decided by OSC 7 and OSC 0 / 2. OSC 7501 does not rewrite the name.
- **End signals follow it too (D2)**: for a command where OSC 7501 was active, the long-command completion toast and the abnormal-exit badge (`🔺`) from `OSC 133 ; D` are not shown.
- **Scope (§5.3 (1))**: it is cleared by a return to the shell prompt (OSC 133) or by `state=clear`, and the next command starts again from guessing.
- **Agents that do not send it work as before (§3 non-goals)**: those that do not send OSC 7501, such as Codex CLI and Gemini CLI, work with title classification and OSC 9 / 99 / 777 / BEL.
- noriba returns the reply `\x1b]7501;?\x07` to the PTY through the same path as XTVERSION and DSR (§5.2 (1)).

## Alternatives considered

- **Keep only guessing from the title / bell** (the v0.4.23 approach): approval waits of `agy` cannot be detected, Claude Code cannot tell approval waits from completion, and notifications are seconds to tens of seconds late (#112 §1.1).
- **Make users configure each agent**: v0.4.23 said "even more reliable if notifications are configured" (§0 success criterion 1), and `agy` could not even detect completion without enabling `notifications` in `settings.json` (R11). #112 set zero configuration, with no editing of agent settings, as its goal (§2 goal 1). Later in #114 too, typing `agy`'s `AGY_CLI_OSC7501=on` by hand every time was a burden, so noriba injects it, and a generic mechanism for setting arbitrary environment variables was made a non-goal ([`2026-11-04-noriba-issue114-agy-osc7501-env-design.md`](../superpowers/specs/2026-11-04-noriba-issue114-agy-osc7501-env-design.md) §1.2, §2.2).
- **Mix guessing and OSC 7501**: D1 (3) decided that a session that received OSC 7501 bypasses title classification and BEL. The design spec lists keeping the three signals (OSC 133, OSC 0 / 2, OSC 7501) fully consistent (§2 goal 3), and not letting a title that arrives while OSC 7501 is active (such as `✳ Claude Code`) corrupt the state (§6 test plan 2). There is no record of a concrete bug caused by mixing.

## Consequences

- **Good**: with supported agents, the kind of wait (approval / question / auth / done / error) is known with no configuration and no delay. The needless completion toast and `🔺` on leaving an agent are gone.
- **At first it did not work on Windows**: the OS's standard conhost drops OSC replies from the terminal, so Claude Code did not enable OSC 7501 and fell back to title guessing. This was found on 2026-10-26 and fixed in v0.5.23 by bundling a newer ConPTY host ([ADR 0012](0012-bundle-modern-conpty-host.md)). For `agy`, since v0.5.35 (#114) noriba injects `AGY_CLI_OSC7501=on`, which makes it send whether or not the reply succeeds, on every launch path (the user's value wins; WSL gets it through `WSLENV`).
- **Display changes later**: the `msg=` text was not wired to OS notifications in v0.5.21, and was connected in v0.5.25 (#129). The wait kind is also carried to remotes over the mirror (`MirrorFrame::TerminalsV2`, v0.5.25). The color emoji badges of D3 / D6 were replaced by status dots and monochrome marks in v0.5.32 (#158). `SessionStatus::Running` was split into agent (OSC 7501 working) and process (#144), and OSC 7501 idle became the blue standby dot (#177). None of these changed "a session that sent OSC 7501 is decided by it alone".
- **Rules**: `.agents/rules/invariants.md` Running Splits into Agent and Process (#144), Agent Standby (#177), Wait Kind in the Planner (v0.5.25), Wait Kinds on the Wire (v0.5.25), Dead Sessions Run Nothing (#213), Antigravity OSC 7501 Opt-In (#114).

## References

- Design spec [`2026-10-24-noriba-issue112-osc7501-program-status-design.md`](../superpowers/specs/2026-10-24-noriba-issue112-osc7501-program-status-design.md) (§1, §2, §3, D1 / D2, §5.3)
- Design spec [`2026-10-06-noriba-v0.4.23-attention-design.md`](../superpowers/specs/2026-10-06-noriba-v0.4.23-attention-design.md) (§0, §2.4, §2.5, §7 R11)
- Investigation [`2026-10-05-agent-attention-signals-findings.md`](../superpowers/spikes/2026-10-05-agent-attention-signals-findings.md)
- Design spec [`2026-11-04-noriba-issue114-agy-osc7501-env-design.md`](../superpowers/specs/2026-11-04-noriba-issue114-agy-osc7501-env-design.md) (§1, §2, D1-D4)
- [ADR 0012](0012-bundle-modern-conpty-host.md) (bundled ConPTY host)
- `docs/history.md` v0.5.21 (#112), v0.5.23 (#124), v0.5.25 (#129), v0.5.32 (#158), v0.5.35 (#114)

## Later changes

- 2026-12-30 (#438): Codex CLI 0.180.0 sends OSC 7501 ([spike](../superpowers/spikes/2026-12-30-issue-438-typing-hold-spike.md) §3.4), so the statement above that Codex CLI does not send it is out of date.
