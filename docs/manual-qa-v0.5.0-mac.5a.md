# Manual QA checklist: v0.5.0-mac.5a (macOS feature parity — OS boundary)

This document is the Gate 3 (real-device manual QA) record for `v0.5.0-mac.5a`, per
`docs/superpowers/specs/2026-09-29-noriba-v0.5.0-mac.5a-feature-parity-design.md` §5-4 and
`docs/superpowers/plans/2026-09-29-noriba-v0.5.0-mac.5a-feature-parity.md`. Layout follows
`docs/manual-qa-v0.5.0-mac.4.md`. Results are filled in from 洋一郎さん's reports on the real
devices.

- **Build SHA (branch head, all tasks + whole-branch review fix wave complete)**: `884b3c0`
- **macOS host**: Apple Silicon Mac, arm64, Darwin 25.3.0
- **Windows host**: Windows PC (洋一郎さん's host) with WSL (Ubuntu; zsh and bash users)
- **Run command**: `cargo build -p noriba-gui --release` then `target/release/noriba [flags]` (or `cargo run -p noriba-gui --release -- [flags]`) on macOS; `cargo run -p noriba-gui -- [flags]` on Windows.
- **Paths (macOS)**: config / crash reports `~/Library/Application Support/noriba/` (`crash-reports/`), shell hooks `~/Library/Application Support/noriba/shell-integration/`, OS crash logs `~/Library/Logs/DiagnosticReports/`.
- **Paths (Windows)**: crash reports `%APPDATA%\noriba\crash-reports\`, shell hooks `%LOCALAPPDATA%\noriba\shell-integration\`.

Legend: ⬜ not run / ✅ PASS / ❌ FAIL / ➖ N/A (record why, e.g. "no external display")

Clean-up after the session: remove the `NORIBA_QA_*` marker lines added to your dotfiles, `rm -rf "$HOME/qa dir"`, and switch the login shell back with `chsh -s /bin/zsh` if M-6 / M-7 changed it.

---

## 🍎 macOS (Apple Silicon, real device)

### M · Shell integration (Tasks 1-3)

| # | Item | Steps | Expected | Result |
|---|---|---|---|---|
| M-1 | `M-zsh-startup-files` | Append `export NORIBA_QA_ZSHENV=1` to `~/.zshenv`, `export NORIBA_QA_ZPROFILE=1` to `~/.zprofile`, `export NORIBA_QA_ZSHRC=1` to `~/.zshrc`, `export NORIBA_QA_ZLOGIN=1` to `~/.zlogin`. Launch noriba (login shell = zsh), open a terminal, run `env \| grep NORIBA_QA_`, `echo $PATH`, `echo "${ZDOTDIR-unset} ${NORIBA_USER_ZDOTDIR-unset}"`. | All four `NORIBA_QA_*` variables are printed; `$PATH` contains the Homebrew prefix (`/opt/homebrew/bin`) from `.zprofile`; the last command prints `unset unset` (noriba's shim restored the user's ZDOTDIR state). | ⬜ |
| M-2 | `M-zsh-user-zdotdir` | `mkdir -p ~/.config/qa-zdotdir && echo 'export NORIBA_QA_ZD=1' > ~/.config/qa-zdotdir/.zshrc`. From Terminal.app run `ZDOTDIR=$HOME/.config/qa-zdotdir target/release/noriba`, open a terminal, run `echo $ZDOTDIR $NORIBA_QA_ZD`, then `sleep 6; echo done`. | Prints `/Users/…/.config/qa-zdotdir 1` (the user's ZDOTDIR is honoured); the spinner appears during `sleep 6` (integration still active). | ⬜ |
| M-3 | `M-zsh-osc133` | In terminal A run `sleep 6; false`; immediately click terminal B. Then, focused on A, run `sleep 6; echo done` and switch to another app before it finishes. | A's sidebar row shows the spinner while running, then the Failed badge and a completion toast; the second run shows a completion toast while backgrounded (Dock bounce is M-18). | ⬜ |
| M-4 | `M-zsh-framework` (oh-my-zsh / p10k; ➖ if neither is installed) | With oh-my-zsh or powerlevel10k active, repeat M-3 in a fresh terminal (its first prompt included); then run `PS1='%~ %# '` and repeat `sleep 6; echo done`. | Same as M-3 both times, from the very first prompt — the first prompt is marked by the `zle line-init` fallback, later ones by the PS1 wrap that runs after the theme's precmd; a reassigned PS1 is re-wrapped on the next prompt. | ⬜ |
| M-5 | `M-zsh-history-clean` | Open a new terminal, run `fc -l -15` and `tail -n 15 ~/.zsh_history`. | No noriba hook / installer lines in either; the first prompt showed no echoed setup text. | ⬜ |
| M-6 | `M-bash-login-emulation` | `chsh -s /bin/bash`, quit and relaunch noriba. Append `export NORIBA_QA_BASHPROFILE=1` to `~/.bash_profile`. Open a terminal, run `echo $BASH_VERSION $NORIBA_QA_BASHPROFILE`, `echo $PATH`, `shopt login_shell`, `sleep 6; false` (switch terminals as in M-3), then press Enter on an empty prompt 3 times. | `3.2.x 1`; `$PATH` as in a normal login bash; `login_shell off` (documented difference); spinner → Failed badge → completion toast; empty Enter produces no spinner, toast or Failed badge. | ⬜ |
| M-7 | `M-fish-plain` (➖ if fish is not installed) | Add fish to `/etc/shells`, `chsh -s "$(command -v fish)"`, relaunch noriba, open a terminal, run `echo $TERM_PROGRAM`, `sleep 6`. Afterwards `chsh -s /bin/zsh` and relaunch. | fish starts as a login shell with no errors; `noriba`; no spinner (fish has no noriba integration, spec §4 out of scope). | ⬜ |
| M-8 | `M-osc7-encode` | `mkdir -p "$HOME/qa dir/日本語/100%"`, `cd "$HOME/qa dir/日本語/100%"`, then `cd ..`. Quit (⌘Q ▸ Confirm) with that terminal in `…/100%`, relaunch, run `pwd`. | The terminal name follows the cwd: `100%`, then `日本語`; after relaunch `pwd` prints `/Users/…/qa dir/日本語/100%` (decoded, not `%20` / `%E6…`). | ⬜ |
| M-9 | `M-integration-disabled` | Quit, relaunch with `target/release/noriba --no-shell-integration`, open a terminal, run `echo "${ZDOTDIR-unset}"`, `env \| grep NORIBA_QA_`, `sleep 6`. Repeat with `[shell_integration] enabled = false` in `settings.toml` and no flag. Restore the setting. | `unset`; all M-1 markers still present (plain `-l` launch); no spinner. Same result for the settings route. | ⬜ |
| M-10 | `M-term-program` | In a zsh terminal run `echo $TERM_PROGRAM $TERM_PROGRAM_VERSION`. | `noriba <version>` where `<version>` equals `version` in `crates/noriba-gui/Cargo.toml`. | ⬜ |
| M-11 | `M-hook-files` | `ls -la "$HOME/Library/Application Support/noriba/shell-integration" "$HOME/Library/Application Support/noriba/shell-integration/zdotdir"`; `file "$HOME/Library/Application Support/noriba/shell-integration/"*.sh`. | `bash-rcfile.sh`, `noriba-integration.zsh`, `zdotdir/.zshenv` exist; no `zdotdir/.zshrc`; `file` reports no CRLF line terminators. | ⬜ |
| M-45 | `M-p10k-consecutive-prompts` (➖ if powerlevel10k is not installed) | With powerlevel10k active in a fresh terminal, run `sleep 6; false` (switch terminals), then `sleep 6; echo done`, then `true`, then `sleep 6; false` again, several prompts in a row. | OSC 133 marks work on **every** consecutive prompt (no every-other-prompt behaviour): spinner while running, Failed badge after each failing command, a completion toast for each long command, no missing or duplicated marks. | ⬜ |
| M-46 | `M-hook-files-removed` | While noriba is running, `rm -rf "$HOME/Library/Application Support/noriba/shell-integration"`, then press ⌘T and in the new terminal run `echo $PATH`, `env \| grep NORIBA_QA_`, `echo "${ZDOTDIR-unset}"`, `sleep 6`. Quit and relaunch noriba, open a terminal, run `sleep 6; false`, and `ls "$HOME/Library/Application Support/noriba/shell-integration"`. | The new terminal is a plain login shell with the user's normal PATH / config (M-1 markers present, not a bare zsh), no spinner; after relaunch the hook files are re-created and integration is back (spinner, Failed badge). | ⬜ |

### M · Power (Task 4)

| # | Item | Steps | Expected | Result |
|---|---|---|---|---|
| M-12 | `Power-1` (AC ↔ battery; ➖ on a desktop Mac) | Launch with `RUST_LOG=debug`. On AC, run `sleep 30` in a terminal so its sidebar row shows the Running spinner / elapsed counter; click another app so noriba is unfocused but visible. Unplug the MagSafe / USB-C cable, watch ~10 s, plug it back in. | On battery the spinner / elapsed counter visibly slows to about 2 updates per second; back on AC it returns to smooth updates. Focused noriba is always smooth. | ⬜ |
| M-13 | `Power-2` (Low Power Mode) | On AC, same setup as M-12. Turn Low Power Mode on (System Settings ▸ Battery ▸ Low Power Mode, or `sudo pmset -a lowpowermode 1`) while noriba is in the background with a running command, watch, then turn it off (`sudo pmset -a lowpowermode 0`). | Low Power Mode on → the background spinner slows as on battery; off → it speeds up again; foreground noriba never slows; no relaunch needed. | ⬜ |
| M-14 | `Power-3` (startup probe) | Quit. Launch noriba already on battery (or with Low Power Mode already on), start `sleep 30`, move focus away. | The spinner is slow from the first background frame, without any power transition. | ⬜ |
| M-15 | `M-power-setting-off` | Set `[power] battery_defer_background_ticks = false`, relaunch, repeat M-13 (and M-12 if possible). Restore the setting. | The spinner never slows. | ⬜ |

### M · Bell / Dock (Task 5)

| # | Item | Steps | Expected | Result |
|---|---|---|---|---|
| M-16 | `Bell-1` (sound) | Settings (⌘,) ▸ Bell Notification = All; run `printf '\a'` in the focused active terminal. Repeat with Visual, Audible, Off. | All: the macOS alert sound plays and the visual flash shows. Visual: flash only, no sound. Audible: sound only. Off: neither. | ⬜ |
| M-17 | `Bell-2` (Dock, bell) | Bell = All. Run `sleep 3; printf '\a'`, switch to another app within 3 s. | The noriba Dock icon bounces **once** and stops by itself (informational, not continuous); the Sidebar row shows the amber bell badge. | ⬜ |
| M-18 | `Bell-3` (Dock, long command) | Run `sleep 6 && echo done`, switch to another app. | On completion the Dock icon bounces once; the completion toast is shown when you return. | ⬜ |
| M-19 | `Bell-4` (foreground) | With noriba frontmost, run `printf '\a'`; also run `sleep 6 && echo done` and stay in noriba. | No Dock bounce in either case. | ⬜ |
| M-20 | `M-bell-background-terminal` | Bell = All. In terminal A run `sleep 3; printf '\a'`, switch to terminal B within 3 s (noriba stays frontmost). | A gets the amber bell badge (sidebar + preview card); activating A clears it; no Dock bounce. | ⬜ |

### M · Screen configuration (Task 6) — record ➖ N/A for items needing an external display if none is available

| # | Item | Steps | Expected | Result |
|---|---|---|---|---|
| M-21 | `Screen-1` (move across 1x/2x) | Drag the window from the built-in Retina display onto a 1x external display and back; then quit while it is on the external display and relaunch. | Text stays crisp on both displays (no blur / double-size glyphs) and the grid re-fits after each move; noriba reopens on the external display. | ⬜ |
| M-22 | `Screen-2` (unplug) | With the window on the external display, unplug it; then quit and relaunch. | noriba ends up fully usable on the built-in display (moved by macOS or by the rescue); after relaunch it opens on the built-in display. | ⬜ |
| M-23 | `Screen-3` (rescue path) | Launch with `RUST_LOG=info`. Drag the window so only a thin strip (< 48 pt) remains on screen at the right edge, then change the resolution in System Settings ▸ Displays. | The log shows "window is no longer reachable on any screen; moving it to the primary screen" and the window is centred on the primary display at its previous size. | ⬜ |
| M-24 | `Screen-4` (full screen) | Enter native full screen (⌃⌘F), then unplug the external display or change the resolution; exit full screen. | noriba does not fight AppKit (no jump, no rescue log line); after exiting full screen the frame is reachable. | ⬜ |

### M · Crash diagnostics (Tasks 7-9)

| # | Item | Steps | Expected | Result |
|---|---|---|---|---|
| M-25 | `M-panic-dialog` | `target/release/noriba --panic-test`. | A "noriba - fatal error" alert appears with the same text as the Windows MessageBox (Location / Details / "A crash report has been saved to: …"); after OK the process exits; that `crash-*.json` exists in `crash-reports/` with `"kind": "rust_panic"`. | ⬜ |
| M-26 | `M-native-crash-signal` | Note the file count in `crash-reports/`. Run `target/release/noriba --native-crash-test` from zsh, then `echo $?`. | No dialog. zsh reports a segmentation fault and `$?` is `139`. Exactly one new `crash-*.json` whose `trigger` is `"kind": "signal"`, `"signal": 11`, `"signal_name": "SIGSEGV"`, `fault_address` `0`, a non-null `instruction_pointer`, empty `backtrace`, `state_snapshot` null, `minidump_filename` null. A new `noriba-*.ips` appears in `~/Library/Logs/DiagnosticReports/`. | ⬜ |
| M-27 | `Crash-Finder` (startup toast) | After M-25 (and again after M-26), launch noriba normally and click the toast's `[Open reports folder]`; relaunch once more. | A StartupCrash toast appears (the M-26 one shows `SIGSEGV`); the button opens `~/Library/Application Support/noriba/crash-reports/` in Finder and dismisses the toast; the next relaunch shows no toast. Note: the very first mac.5a launch has no `last_launch.txt` yet, so it may also surface up to 3 older reports from earlier macOS runs (v0.4.8 contract, not a bug). | ⬜ |
| M-28 | `M-crash-reports-cli` | `target/release/noriba --crash-reports`; then `target/release/noriba --crash-reports --detail <name of the M-26 report>`. | The list includes the M-26 signal report (labelled Signal / SIGSEGV) and the M-25 panic report; `--detail` prints the pretty JSON. No GUI window opens. | ⬜ |
| M-29 | `M-system-env` | Inspect `system_env` of the M-26 JSON; compare with `sw_vers`, `sysctl -n hw.memsize`. | `os_version` like `macOS 26.3 (25D125)` matching `sw_vers`; `os_build` = Darwin major (e.g. `25`); `gpu_adapter` = the Apple GPU name (e.g. `Apple M…`); `physical_memory_bytes` = `hw.memsize`; `process_memory_bytes` > 0; `monitors` lists every connected display; `primary_dpi` `192` on a Retina main display. No placeholder / empty values. | ⬜ |
| M-30 | `M-seh-test-alias` | `target/release/noriba --seh-test`; separately `target/release/noriba --help`. | `--seh-test` prints / logs a warning pointing to `--native-crash-test` and noriba starts normally (no crash). `--help` lists `--native-crash-test`. | ⬜ |
| M-31 | `M-crash-hermetic` | Note the contents and mtimes of `~/Library/Application Support/noriba/crash-reports/` and `…/shell-integration/`, run `NORIBA_REQUIRE_METAL=1 cargo test --workspace`, re-check. | Neither directory gains files or changes mtime (tests use temp dirs; the signal subprocess test writes only to its own temp dir). | ⬜ |
| M-47 | `M-crash-retention` | Quit noriba. Using a temp HOME (`HOME=$(mktemp -d)`) or a copy of the directory, get more than 20 reports into `crash-reports/` (repeat `--native-crash-test` or copy files), then launch noriba and count files. | After launch only the newest 20 reports (JSON) remain; the older ones are removed. | ⬜ |
| M-43 | `M-crash-screen-refresh` (➖ without an external display) | Launch noriba with one display, then attach (or detach) an external display and wait a few seconds. From Terminal.app run `kill -SEGV $(pgrep -x noriba)`. Relaunch and open the new report with `--crash-reports --detail`. | Exactly one new signal report (`SIGSEGV`); its `system_env.monitors` lists the display set **after** the change (the `PreparedCrashContext` was refreshed by the screen-parameters notification, not only at startup). | ⬜ |

### M · DEAD toast signal name (Task 10)

| # | Item | Steps | Expected | Result |
|---|---|---|---|---|
| M-32 | `M-dead-segv` | In a zsh terminal run `kill -SEGV $$`. | DEAD badge; toast subtitle `Terminated by signal: Segmentation fault: 11`, and the long subtitle fits inside the toast or elides cleanly (no overflow / clipping artefacts). | ⬜ |
| M-33 | `M-dead-kill9` | In another terminal run `kill -9 $$`. | Toast subtitle `Terminated by signal: Killed: 9`. | ⬜ |
| M-34 | `M-dead-exit-code` | Run `exit 3`; separately run `exit` in another terminal. | `exit 3` → DEAD toast `Process exited with code 3` (unchanged wording); plain `exit` closes the terminal with no toast. | ⬜ |
| M-35 | `M-dead-reconnect` | On the M-32 toast click Reconnect; run `sleep 6; echo done` and `echo $TERM_PROGRAM`. | `--- [Session Reconnected] ---` banner, scrollback kept, a fresh zsh; spinner during `sleep 6` (Reconnect rebuilds the launch through the same `App::launch_spec` as the first spawn, so the hook env — `ZDOTDIR` etc. — is identical); `noriba`. | ⬜ |

### M · mac.4 non-regression (also confirms the Task 0 `event_loop` split)

| # | Item | Steps | Expected | Result |
|---|---|---|---|---|
| M-36 | `M-cmd-shortcuts` | Press ⌘1..9, ⌘←/→/↑/↓, ⌘T/W/N/R/D, ⌘, and ⌘C/⌘V (with a selection). | Each does its action exactly once, as in mac.4 M-1 / M-2; nothing reaches the shell (`cat -v` shows nothing). | ⬜ |
| M-37 | `M-option-meta` | In zsh press left ⌥B / ⌥F; right ⌥ + E then E. | Word motion; "é". | ⬜ |
| M-38 | `M-IME` | Type `きょうはいいてんきです` → Space, move clauses with ←/→, Enter; separately compose in the Rename Project modal. | Clause underlines with gaps and highlight; commit sends the text once; the modal preedit is a single run — as in mac.4 M-47 / M-50. | ⬜ |
| M-39 | `M-dnd` | Drag a Finder file whose name contains a space onto the main terminal; drag onto the sidebar. | Terminal: backslash-escaped POSIX path inserted, no Enter; sidebar: forbidden cursor, nothing inserted. | ⬜ |
| M-40 | `M-quit` | With live terminals press ⌘Q → Cancel, then ⌘Q → Confirm; relaunch. | ExitApp modal; Cancel keeps running; Confirm quits; workspace restored on relaunch. | ⬜ |
| M-41 | `M-menu-minimize` | Use the noriba / Shell / Edit / View / Window menus; minimize with ⌘M while `sleep 6; echo done` runs, wait, restore. | Menus work as in mac.4; while minimized the completion toast still fires (visible on restore) and the Dock bounces once. | ⬜ |
| M-42 | `M-settings-persist` | Change font size and color scheme in Settings, Save, relaunch. | Kept. | ⬜ |
| M-44 | `M-view-callbacks` (Task 0 / Task 6 moved bodies) | Click in the terminal and scroll with the trackpad; ⌘H (hides noriba — left to AppKit), reopen; ⌘↓ then release ⌘; double-click the title bar (zoom) and again; green button → full screen → exit; resize the window by dragging a corner. | Click focuses and places nothing unexpected; scrolling moves the scrollback smoothly; ⌘H hides; releasing ⌘ commits the project cycle; zoom / full screen / resize re-fit the grid, and the frame after each step is what relaunch restores. | ⬜ |

---

## 🪟 Windows (real device)

| # | Item | Steps | Expected | Result |
|---|---|---|---|---|
| W-1 | `W-gates` | At `884b3c0` on the Windows host: `cargo test --workspace` and `cargo clippy --workspace --all-targets -- -D warnings`. | 0 failed; clippy clean. | ⬜ |
| W-2 | `W-hook-dir` | Launch noriba; `dir /a "%LOCALAPPDATA%\noriba\shell-integration"` and `…\shell-integration\zdotdir`. | `bash-rcfile.sh`, `noriba-integration.zsh`, `zdotdir\.zshenv` present; no `zdotdir\.zshrc`; the old `%LOCALAPPDATA%\noriba\wsl-hook\` (if present) is left untouched. | ⬜ |
| W-3 | `W-wsl-zshenv` (WSL user whose shell is zsh) | In WSL append `export NORIBA_QA_ZSHENV=1` to `~/.zshenv` and `export NORIBA_QA_ZSHRC=1` to `~/.zshrc`. Open a WSL terminal in noriba, run `env \| grep NORIBA_QA_` and `echo "${ZDOTDIR-unset}"`. | Both variables printed (`~/.zshenv` is now read — the pre-mac.5a leak is fixed); `unset`. | ⬜ |
| W-4 | `W-wsl-zsh-osc133` | In the WSL zsh terminal: `sleep 6; false` then switch terminals; `cd /tmp`. | Spinner → Failed badge → completion toast; terminal name becomes `tmp`. | ⬜ |
| W-5 | `W-wsl-bash-osc133` (WSL user whose shell is bash, or `chsh -s /bin/bash` inside WSL) | Append `export NORIBA_QA_BASHRC=1` to `~/.bashrc`; open a WSL terminal; `echo $NORIBA_QA_BASHRC`; repeat W-4's steps; press Enter on an empty prompt 3 times. | `1`; same as W-4; empty Enter produces no spinner, toast or Failed badge. | ⬜ |
| W-6 | `W-wsl-osc7-encode` | In WSL (zsh and bash): `mkdir -p ~/"qa dir/日本語/100%"; cd ~/"qa dir/日本語/100%"`; quit noriba and relaunch; `pwd` in that terminal. | Name `100%`; after relaunch `pwd` prints the decoded path. | ⬜ |
| W-7 | `W-wsl-history-clean` | In WSL zsh `fc -l -15`; in WSL bash `history 15`. | No noriba hook / installer lines. | ⬜ |
| W-8 | `W-powershell-nonregression` | Open PowerShell 5 and PowerShell 7 terminals via Ctrl+Shift+T; in each run `Start-Sleep 6; echo done` (switch terminals), `cd C:\Windows`, `echo 日本語`. | Both start as in v0.4.13; spinner + completion toast; name `Windows`; `日本語` echoes correctly. | ⬜ |
| W-9 | `W-seh-test` | `noriba --seh-test`; then launch noriba normally. | Exactly one new `crash-*.json` (`"kind": "seh_exception"`) + `.dmp` in `%APPDATA%\noriba\crash-reports\`; next launch shows the startup-crash toast; Open reports folder opens Explorer. | ⬜ |
| W-10 | `W-native-crash-test` | `noriba --native-crash-test`; `noriba --crash-reports`. | Same as W-9 (access violation caught by the SEH filter, one JSON + `.dmp`); the list shows it. `noriba --help` lists `--native-crash-test`. | ⬜ |
| W-11 | `W-panic-test` | `noriba --panic-test`. | The MessageBox text is unchanged from v0.4.13; one JSON written. | ⬜ |
| W-12 | `W-dead-toast-unchanged` | In PowerShell 7 run `exit 1`. | DEAD badge; toast subtitle `Process exited with code 1` (unchanged; Windows never has a signal). Reconnect works. | ⬜ |
| W-13 | `W-bell-power-nonregression` | Run `Write-Host ([char]7)` in PowerShell with Bell = All, focused and backgrounded; on a laptop unplug AC with noriba unfocused and a spinner visible (➖ on a desktop). | MessageBeep + visual flash; taskbar flash when backgrounded; spinner slows on DC as in v0.4.7. | ⬜ |
| W-14 | `W-dnd-ime-nonregression` | Drop `C:\…\my file.txt` into PowerShell 7; compose/convert/commit Japanese with MS-IME (and ATOK / Google 日本語入力 if installed). | `"C:\…\my file.txt"` inserted; IME clause display and commit as in mac.4 W-12..W-17. | ⬜ |
| W-15 | `W-pixel-0diff` | PowerShell, repo root, at `884b3c0` (baselines captured from `main` beforehand): `cargo run -p noriba-gallery --release -- --compare target/pixel-baseline/gallery` and `$env:NORIBA_SNAPSHOT_BASELINE = "target/pixel-baseline/gui"; cargo test -p noriba-gui --release --test pixel_snapshots -- --ignored --nocapture; Remove-Item Env:NORIBA_SNAPSHOT_BASELINE`. | Both report 0 differing pixels (the DEAD toast subtitle is byte-identical when there is no signal). | ⬜ |
| W-16 | `W-wsl-zdotdir-unset` (WSL zsh) | Open a new WSL zsh terminal in noriba and run `echo "${ZDOTDIR-unset}"` and `env \| grep NORIBA_QA_ZSHENV`. | `$ZDOTDIR` is now unset (it was `$HOME` before mac.5a) and `~/.zshenv` is read. | ⬜ |
| W-17 | `W-panic-dialog-report` | `noriba --panic-test`, then list `%APPDATA%\noriba\crash-reports\`. | The dialog still shows with the report path; exactly one new report is written. | ⬜ |

---

## 総合判定

- macOS: ⬜
- Windows: ⬜

---

## Gates (this Mac host, at `884b3c0`)

- `NORIBA_REQUIRE_METAL=1 cargo test --workspace`: ⬜
- `cargo clippy --workspace --all-targets -- -D warnings`: ⬜
- `cargo check-win`: ⬜
- `cargo check-mac`: ⬜
- `cargo fmt --all --check`: ⬜
- `git diff main...HEAD -- crates | grep "^+.*allow(dead_code)"`: ⬜
