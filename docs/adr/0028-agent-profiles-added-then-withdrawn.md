# ADR 0028: Agent profiles were added (v0.5.22) and removed (v0.5.24): the working directory is decided per launch and is not kept in a profile

**Status:** Accepted (partly narrowed by [ADR 0036](0036-shell-availability-probe-and-failure-notice.md))
**Date:** 2026-10-27 (the #119 decision to add them was 2026-10-26)
**Recorded:** 2026-12-06 (recorded after the fact in Issue #349)
**Deciders:** Yoichiro
**Consulted:** Claude Code
**Supersedes:** Decisions 1-7 of the v0.5.22 design spec [`2026-10-26-ai-agent-profiles-design.md`](../superpowers/specs/2026-10-26-ai-agent-profiles-design.md) (all of them; they are the #119 decision recorded in the first half of this ADR)

## Context

**The #119 decision (v0.5.22, 2026-10-26, Superseded)**: typing `claude` or `agy` by hand after opening a terminal was most of the daily work, so we detected the installed shells and agents and made "agent name (shell)" profiles launchable from the picker with one keystroke (design spec §1).

- A profile is a "shell x agent" pair. The first detection result is saved in `profiles` in `settings.toml`, the user can edit it, and `R` re-detects and adds more (decisions 2 / 3).
- Launching is merged into the picker, with no dedicated shortcut (decision 1). When the agent exits normally, the tab closes too (decision 5). Only shells that actually exist are shown (decision 6).
- `TerminalSpec` in `workspace.toml` holds `profile_id` / `command`, and on restore the command is started again in the same shell (§4.3; the restore behavior was decided in Gate 2 S6).

Dogfooding showed two things (withdrawal design spec [`2026-10-27-noriba-issue127-remove-agent-profiles-design.md`](../superpowers/specs/2026-10-27-noriba-issue127-remove-agent-profiles-design.md) §1).

1. Profiles launch with `cwd: None`, so in a noriba started from Win+R or the Start menu, the agent starts in the home directory (#126). Coding agents follow "free inside the current directory, ask outside it", so `.ssh`, `.aws` and other checkouts all fall inside the trust boundary.
2. The directory is an attribute of each launch, not of a project or a profile. One noriba project (for example, Remap) has frontend / backend / build server / admin server in separate directories, and Claude Code is started per component.

## Decision

**Remove agent profiles as a whole feature, and return launching and restoring new terminals to the v0.5.21 form. The working directory is decided per launch, and is kept in neither a profile nor a project** (#127 §1, §2).

- Launch: the Windows picker shows only plain shells (PS7 / PS5 / WSL distros), and macOS launches the login shell directly without opening a picker (§2 goals).
- Restore: a tab opens as a plain shell in its cwd at exit (tracked by OSC 7). A tab that ran `claude` in `frontend/` comes back as a shell in `frontend/` (§2 goals).
- Method: `git revert` the merge of PR #120, keeping fixes unrelated to profiles (the UNC check of #103) (§4.1). The v0.5.22 spec / plan / review are kept as history with a withdrawal note (§5).

## Alternatives considered

- **Launch in noriba's own cwd** (the v0.5.22 behavior): usually this is the home directory, and the home directory falls inside the agent's trust boundary (#127 §1 item 1).
- **Keep profiles and pick a directory at each launch**: a proper fix for #126 needs this step, but then "open a plain shell, `cd`, and type `claude`" is faster. We do not keep a launch UI that is slower than the shell (§1 item 2).
- **Bake a cwd into the profile / give a project one root**: a project spans several directories, so one root does not fit, and putting a cwd in profiles multiplies them by components x agents (§1 item 2).
- **A new terminal inherits the cwd of the active terminal** (one of the ideas in #126): useful for plain shells too, but this withdrawal did not handle it; it was to be filed as a separate Issue and decided then (§2 non-goals). No further reason for not adopting it was recorded.

## Consequences

- **Lost**: one-keystroke launch from the picker, closing the tab when the agent exits, and detection that shows only shells that exist (#119 decision 6). The Windows picker went back to the fixed shell list of v0.5.21.
- **Compatibility (§4.3)**: the schema does not use `deny_unknown_fields`, so the `profiles` / `profile_id` / `command` written by v0.5.22 / v0.5.23 are ignored as unknown keys and disappear on the next save. No migration code is written. Terminals launched from a profile have no OSC 7 hook and no cwd, so only those terminals open once in noriba's cwd.
- **The later launch entry point**: v0.5.36's `noriba-cli terminal open [--cwd <path>] -- <command>` (#178, [ADR 0017](0017-noriba-cli-drives-gui-over-local-ipc.md)) lets agents and scripts open a terminal with a directory and command given per launch. The #178 design spec says it was built not as a replacement for profiles but to open helpers where the agent can see them, and noriba does not know what kind of command it launches (#178 D4). The normal launch by a person is still a plain shell, `cd`, and typing.
- **Rules**: nothing about profiles remains in `.agents/rules/` (#127 §5 returned it to the v0.5.21 text).

## References

- Design spec [`2026-10-26-ai-agent-profiles-design.md`](../superpowers/specs/2026-10-26-ai-agent-profiles-design.md) (§1, §2, decisions 1-7, §4.3, §7)
- Design spec [`2026-10-27-noriba-issue127-remove-agent-profiles-design.md`](../superpowers/specs/2026-10-27-noriba-issue127-remove-agent-profiles-design.md) (§1, §2, §4.1, §4.3, §5)
- Design spec [`2026-11-06-noriba-issue178-terminal-open-close-design.md`](../superpowers/specs/2026-11-06-noriba-issue178-terminal-open-close-design.md) (§1, §2, D4)
- `docs/history.md` v0.5.22 (#119), v0.5.24 (#127), v0.5.36 (#178)

## Later changes

Issue #359 brought back a narrower form of the detection lost here: a probe that starts no process (it reads `PATH` and the registry), shows a missing shell greyed out in the picker instead of hiding it, and has no profiles. See [ADR 0036](0036-shell-availability-probe-and-failure-notice.md).
