# ADR 0013: Load bash / zsh shell integration from startup files written to disk, not by typing into the PTY

**Status:** Accepted
**Date:** 2026-09-23
**Recorded:** 2026-12-06 (recorded after the fact in Issue #349)
**Deciders:** Yoichiro
**Consulted:** Claude Code
**Supersedes:** "Delivery method" in §4.3 of the v0.4.6 shell integration design spec [`2026-09-22-noriba-v0.4.6-shell-integration-design.md`](../superpowers/specs/2026-09-22-noriba-v0.4.6-shell-integration-design.md) (the part that writes the WSL hook into the PTY with `ShellInit::SendBytes` right after spawn; in part)

## Context

The v0.4.6 WSL shell integration (OSC 7 / OSC 133) first folded the hook script into one line, wrote it with `pty.write` right after spawn, and erased it with a trailing `clear` (parent design spec §4.3, the same method as the v0.3.2 spike). The interactive shell received this as "one line a person typed on the keyboard".

That caused two problems (corrective design spec [`2026-09-23-noriba-v0.4.6-wsl-rcfile-design.md`](../superpowers/specs/2026-09-23-noriba-v0.4.6-wsl-rcfile-design.md) §1.2).

- The whole install command stays in `~/.zsh_history` / `~/.bash_history`.
- For 1-2 frames until `clear` arrives, the command is visible at the prompt. It can also stay in the scrollback.

PowerShell already passed its hook through the `-Command` argument, which does not go through readline, so it did not have this problem (§9.2). PowerShell still passes it by argument; this ADR covers bash / zsh.

## Decision

**bash / zsh shell integration is loaded from shell startup files written to disk. The hook is not typed into the PTY** (rcfile design spec §1.1, §5).

- The hook is written to disk when the App starts (not written if the bytes are the same). In v0.4.6 the location was `%LOCALAPPDATA%\noriba\wsl-hook\`; mac.5a moved it to `<data_local_dir>/noriba/shell-integration/`, shared by both OSes (mac.5a §1-2). bash loads it through `--rcfile`, zsh through `ZDOTDIR`. The user's `~/.bashrc` / `~/.zshrc` are also loaded.
- WSL is started with `wsl.exe --exec sh -c '<wrapper>'`, and the wrapper checks the login shell and branches into bash / zsh / other. For anything other than bash / zsh, integration is turned off with a one-line warning (§1.1, §5).
- No toggle to switch methods. To turn it off, use the existing `[shell_integration] enabled = false` / `--no-shell-integration` (§5, §8).
- The `ShellInit::SendBytes` variant is kept, not removed. It is for shells argv cannot reach (SSH and so on) (§9.1).
- **Widened in mac.5a (2026-09-29)**: macOS support kept the same policy but changed its shape (mac.5a design spec §1 Q4, §1-1-§1-5). For zsh, a `.zshenv` shim placed in `ZDOTDIR` (kitty / Ghostty style) restores the user's `ZDOTDIR`, then loads `.zshenv` and the hook, so the user's startup order is kept. macOS bash runs non-login with `--rcfile`, and the top of `bash-rcfile.sh` imitates the login loading. The location was unified to `shell-integration/` on both OSes, and the gap where `~/.zshenv` was not loaded on WSL was fixed at the same time.

## Alternatives considered

- **Type it in with `ShellInit::SendBytes` (the original method)**: pollutes the history and the echo is visible (rcfile design spec §1.2). mac.5a rejected it again as option C (mac.5a §1.2).
- **Type it in, then delete the history (`fc -R /dev/null`, `history -d $HISTCMD`)**: deleting history that has already been appended behaves differently per shell and setting, and with `SHARE_HISTORY` on it has already reached other shells, so it cannot be fully erased (§1.2).
- **Keep both methods and choose with a toggle**: not built, because the new method has no weakness compared with the old one, and to avoid the burden of testing two paths. If the judgment is wrong, one revert brings it back (§5, §8).
- **Pass environment variables through `PtySpec` (as of v0.4.6)**: not taken, because WSL would also need `WSLENV`, and adding a field to `PtySpec` would have wide impact (§1.4). mac.5a reversed this judgment (see below).
- **Start macOS through a `/bin/sh -c` wrapper too (mac.5a option B)**: it avoids changing `PtySpec`, but building the string is a source of quoting bugs, and the zsh startup file shim is needed anyway, so it saves nothing (mac.5a §1.2).

## Consequences

- **Good**: the install command is not visible at startup and does not stay in `history` / `fc -l`. The user's dotfiles (aliases, PS1, oh-my-zsh and so on) work as they are.
- **mac.5a reversed v0.4.6's "do not pass env"**: mac.5a added `env` to `PtySpec` (§1-1) and passes zsh's `ZDOTDIR` and bash's `NORIBA_BASH_LOGIN` as argv / env arrays. Paths with spaces (`~/Library/Application Support`) need no quoting. Later, `PtySpec.env` also started to carry `NORIBA_TERMINAL_ID` and others on Windows, passed to WSL through `WSLENV` (`.agents/rules/invariants.md`, Antigravity OSC 7501 Opt-In).
- **Known difference**: in the macOS bash that imitates login, `shopt login_shell` is off and `$0` is `bash`. This is the same compromise as VS Code (mac.5a §1-4).
- **Current invariants**: every launch path goes through `apply_session_env` and passes `App.hook_dir` (Shell Launch Plumbing). Embedded scripts use LF line endings, and bash / sh stay Bash 3.2 compatible (Embedded Shell Scripts).
- The old `%LOCALAPPDATA%\noriba\wsl-hook\` is no longer written, but it is harmless if left, so it is not deleted (mac.5a §1-2).
- `SendBytes` is now a reserved variant that nobody creates; only the receiving ends in `spawn_session` and `terminal_ops` remain. The doc comment on `ShellInit` in `state/shell_choice/mod.rs` still says "send SendBytes to WSL", which is outdated.

## References

- Parent design spec [`2026-09-22-noriba-v0.4.6-shell-integration-design.md`](../superpowers/specs/2026-09-22-noriba-v0.4.6-shell-integration-design.md) (§4.3)
- Corrective design spec [`2026-09-23-noriba-v0.4.6-wsl-rcfile-design.md`](../superpowers/specs/2026-09-23-noriba-v0.4.6-wsl-rcfile-design.md) (§1.1, §1.2, §1.4, §5, §8, §9.1)
- mac.5a design spec [`2026-09-29-noriba-v0.5.0-mac.5a-feature-parity-design.md`](../superpowers/specs/2026-09-29-noriba-v0.5.0-mac.5a-feature-parity-design.md) (§1.1 Q4, §1.2, §1)
- cwd detection spike [`2026-09-15-cwd-detection.md`](../superpowers/spikes/2026-09-15-cwd-detection.md)
