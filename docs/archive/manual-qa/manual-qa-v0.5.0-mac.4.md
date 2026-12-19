# Manual QA checklist: v0.5.0-mac.4 (macOS Cocoa UX + IME clause segmentation)

This document is the Gate 3 (real-device manual QA) record for `v0.5.0-mac.4`, per
`docs/superpowers/specs/2026-09-28-noriba-v0.5.0-mac.4-cocoa-ux-design.md` and
`docs/superpowers/plans/2026-09-28-noriba-v0.5.0-mac.4-cocoa-ux.md`. Layout follows
`docs/manual-qa-v0.5.0-mac.3.md`. All results below were filled in by 洋一郎さん on the real
devices (Step 6 / Step 7 of Task 13), reported 2026-09-29.

- **Build SHA (branch head, all tasks + final-review fix wave complete)**: `675718b`
- **macOS host**: Apple Silicon Mac, arm64, Darwin 25.3.0
- **Windows host**: Windows PC (洋一郎さん's host)
- **IMEs tested — macOS**: Kotoeri (built-in) + Google 日本語入力 (installed)
- **IMEs tested — Windows**: MS-IME / ATOK / Google 日本語入力
- **Run command**: `cargo run -p noriba-gui --release` (or the `.app` bundle) on macOS; `cargo run -p noriba-gui` on Windows.

Legend: ⬜ not run / ✅ PASS / ❌ FAIL / ➖ N/A

---

## 🍎 macOS (Apple Silicon, real device)

### M · Shortcuts (⌘ chords, Tasks 2a/2b)

| # | Item | Steps | Expected | Result |
|---|---|---|---|---|
| M-1 | `M-cmd-shortcuts` | Press ⌘1..9, ⌘←/→, ⌘T/W/N/R/D, ⌘, in the running app. | ⌘1..9, ⌘←/→, ⌘T/W/N/R/D, ⌘, each do their action; the key reaches no shell (`cat -v` shows nothing). | ✅ OK |
| M-2 | `M-cmd-copy-paste` | Select text + ⌘C, then ⌘V; separately, in the New Project modal press ⌘A/⌘C/⌘X/⌘V in the text field. | ⌘V pastes the copied text (bracketed paste in zsh); in the New Project modal ⌘A/⌘C/⌘X/⌘V edit the text field. | ✅ OK |
| M-3 | `M-cmd-cycle-commit` | Hold ⌘, press ↓ twice, release ⌘. | The previewed project becomes MRU-first. | ✅ OK |
| M-4 | `M-cmd-unbound-dropped` | Run `cat -v`, press ⌘K / ⌘Home / ⌘Return; separately press ⌃⌘F, ⌘H, ⌘M, ⌘Q (menu now exists, Task 5). | ⌘K / ⌘Home / ⌘Return insert nothing in `cat -v`; ⌃⌘F, ⌘H, ⌘M, ⌘Q all work through the menu. | ✅ OK |
| M-5 | `M-ctrl-shift-to-pty` | Run `cat -v`, press ⌃⇧T. | `cat -v` shows `^T` for ⌃⇧T and no modal opens. | ✅ OK |
| M-6 | "⌘ chord while IME marked text exists" (Review Focus 1) | Start a Japanese IME composition (marked text present, not yet committed); copy some text beforehand and press ⌘V mid-composition. | The chord acts (only the clipboard text is pasted to the PTY); the preedit bytes never reach the PTY; the composition is kept (not dropped) so the IME can commit/cancel it later. | ✅ OK |

### M · Option as Meta (Tasks 3b/3c)

| # | Item | Steps | Expected | Result |
|---|---|---|---|---|
| M-7 | `M-option-meta-left` (default) | In zsh, press left ⌥B / ⌥F, left ⌥⌫, left ⌥.; run `cat -v` and press left ⌥B. | Left ⌥B / ⌥F move by word, left ⌥⌫ deletes a word, left ⌥. yanks the last argument; `cat -v` shows `^[b`. | ✅ OK |
| M-8 | `M-option-right-chars` | On a US keyboard, press right ⌥ + E then E; press right ⌥2. | Right ⌥ + E then E types "é"; right ⌥2 types "™". | ✅ OK |
| M-9 | `M-option-word-motion` | Set `option_as_meta = "off"` in settings.toml, relaunch, press ⌥←/⌥→. | ⌥←/⌥→ still move by word, whatever the Option-as-Meta setting. | ✅ OK |
| M-10 | `M-option-jis-yen` | On a JIS keyboard with the default `left` setting, press ⌥¥. | Types `\` (never treated as Meta). | ✅ OK |
| M-11 | `M-option-ime` | During Japanese composition, press ⌥ key combinations. | ⌥ keys do not break the preedit (IME priority). | ✅ OK |
| M-12 | `M-settings-option-selector` | Open Settings (⌘,); observe the bottom-left panel; click it repeatedly; focus it and press ←/→, 1/2/3, Space, Enter; change the value and Save. | Bottom-left shows "Keyboard / Option as Meta: Left"; click cycles Left → Both → Off → Left; with focus on it, ←/→, 1/2/3, Space and Enter behave like the Bell selector; Save → `~/Library/Application Support/noriba/settings.toml` gets `[keyboard] option_as_meta = "..."` and the new value takes effect for the next keystroke without restart. | ✅ OK |
| M-12a | (review-derived, final review M4) `M-option-modal-compose` | With the default `left` setting, open New Project (⌘N) and in its text field press left ⌥E then E; separately press left ⌥B. | The text field shows "é" for left ⌥E then E (AppKit composes the dead key) and whatever AppKit types for left ⌥B (e.g. "∫" on US), never a plain "e" / "b"; nothing reaches the shell. After closing the modal, left ⌥B in zsh moves back a word again (Meta). | ✅ OK |

### M · ShellPicker (Task 4)

| # | Item | Steps | Expected | Result |
|---|---|---|---|---|
| M-13 | "M: ShellPicker single candidate" | Press ⌘T; separately click the ProjectHeaderBar "+" button. | On Mac, ⌘T and the "+" button each open a new login-shell terminal immediately, no modal. | ✅ OK |

### M · Menu (Task 5)

| # | Item | Steps | Expected | Result |
|---|---|---|---|---|
| M-14 | "menu bar structure" | Open the menu bar and inspect the noriba / Shell / Edit / View / Window menus. | noriba / Shell / Edit / View / Window menus exactly as spec §2-1, English labels, key equivalents shown: `⌘,` `⌘T` `⌘W` `⌘N` `⌘R` `⌘D` `⌘C` `⌘V` `⌘←` `⌘→` `⌘↑` `⌘↓`, Hide `⌘H`, Hide Others `⌥⌘H`, Quit `⌘Q`, Minimize `⌘M`, Enter Full Screen `⌃⌘F`; no "Show Tab Bar" item; no Help menu. Note: macOS injects system items into Edit ("Start Dictation…", "Emoji & Symbols") and possibly Window (tiling items) — these are expected. | ✅ OK |
| M-15 | "menu click runs the command" | Click each noriba menu item with the mouse. | Each item, clicked with the mouse, does what its shortcut does (New Terminal spawns at once per Task 4; Settings… opens the modal; Copy with a selection → pasteable elsewhere; Paste → text in the shell); Next / Previous Project moves one project and the sidebar order is already committed (no modifier to release). | ✅ OK |
| M-16 | "menu disabled states" | Open a modal and check every noriba item; with no terminal check Close Terminal / Paste / Copy; with the General project active check Rename / Delete Project; check Copy without a selection. | With any modal open every noriba item is grey (standard items still work); with no terminal Close Terminal / Paste / Copy are grey; with the General project active Rename / Delete Project are grey; Copy is grey without a selection. | ✅ OK |
| M-17 | "standard items" | Click About, Hide, Hide Others, Show All, Minimize, Zoom, Enter Full Screen, Bring All to Front; inspect the Window menu. | About shows the standard panel; Hide / Hide Others / Show All work; Minimize / Zoom work; Enter Full Screen toggles native full screen (and its label flips to Exit Full Screen); Bring All to Front works; the Window menu lists the noriba window. | ✅ OK |
| M-18 | "menu keys do not double-fire" | Press `⌘T` / `⌘W` etc. | Pressing runs the command once (router consumes the key; the menu title flashes are not expected, spec §1.2). | ✅ OK |

### M · Quit (Task 6)

| # | Item | Steps | Expected | Result |
|---|---|---|---|---|
| M-19 | "⌘Q with live terminals" | With live terminals open, press ⌘Q. | ExitApp modal appears; Cancel keeps noriba running; Confirm quits and the workspace is saved. | ✅ OK |
| M-20 | "⌘Q with no terminal" | Close every terminal, then press ⌘Q. | Closes every terminal first, then ⌘Q quits immediately with no modal. | ✅ OK |
| M-21 | "⌘Q / Dock Quit while a modal is open" | E.g. open New Project, then press ⌘Q or use Dock ▸ Quit. | Nothing happens (no second modal, no quit). | ✅ OK |
| M-22 | "Dock ▸ Quit" | With live terminals, use Dock ▸ Quit. | Same behavior as ⌘Q (modal with live terminals). | ✅ OK |
| M-23 | "Quit noriba menu item" | Use the noriba menu ▸ Quit noriba item. | Same behavior as ⌘Q. | ✅ OK |
| M-24 | "logout / restart with live terminals" | With live terminals open, initiate macOS logout or restart. | macOS reports that noriba interrupted logout, and the ExitApp modal is shown; confirming it quits. | ✅ OK |
| M-25 | "✕ unchanged" | Click the window's ✕ close button. | The window close button still shows ExitApp / quits exactly as in mac.3. | ✅ OK |
| M-26 | (review-derived, Task 6 review) "Dock ▸ Quit while noriba is in the background or minimized, with live terminals" | With live terminals open, background or minimize noriba, then use Dock ▸ Quit. | noriba comes forward and the ExitApp modal is visible (this was a known risk from the Task 6 review; fixed in the final-review fix wave via `close_request_brings_app_forward`, commit `06ab504`, and verified here at `675718b`). | ✅ OK |

### M · Persistence (Task 8c)

| # | Item | Steps | Expected | Result |
|---|---|---|---|---|
| M-27 | `M-persist-workspace` | 2 projects × 2 terminals, rename one, quit, relaunch. | Projects, terminals, names, cwd and active terminal restored; `~/Library/Application Support/noriba/workspace.toml` exists. | ✅ OK |
| M-28 | `M-persist-settings` | Change font / color scheme / bell in Settings (⌘,), relaunch. | Kept; `settings.toml` updated. | ✅ OK |
| M-29 | `M-persist-last-shell` | Press ⌘T, quit, relaunch, press ⌘T (macOS never opens the picker, see M-13); then quit, hand-edit `settings.toml` to `[last_spawned_shell] kind = "power_shell7"` (as written on Windows), relaunch with `NORIBA_TRACE_LOG` set, press ⌘T. | ⌘T after each relaunch spawns the login shell at once; with the Windows-written `power_shell7` there is no crash, the log shows `last_spawned_shell is not available on this platform; ignoring`, and ⌘T still spawns the login shell. | ✅ OK |
| M-30 | `M-shell-fallback` | Hand-edit a terminal in `workspace.toml` to `kind = "power_shell5"`, relaunch. | That terminal opens the login shell (log warns "shell is not available on this platform"). | ✅ OK |
| M-31 | `M-cli-shell-ignored` | `noriba --shell login` with an existing workspace. | Workspace restored, log shows `workspace restored from /Users/…/Library/Application Support/noriba/workspace.toml; --shell ignored`. | ✅ OK |
| M-32 | `M-crash-settings` | `[crash_diagnostics] include_action_history = true`, `noriba --panic-test`. | The report contains action history (settings reach `apply_crash_settings` on macOS). | ✅ OK |
| M-33 | `M-tests-hermetic` | Run `NORIBA_REQUIRE_METAL=1 cargo test --workspace`. | The mtimes of `~/Library/Application Support/noriba/{workspace,settings}.toml` are unchanged. | ✅ OK |

### M · Geometry (Task 8c)

| # | Item | Steps | Expected | Result |
|---|---|---|---|---|
| M-34 | `M-geometry-normal` | Move and resize the window, relaunch. | Same position and size (±1 pt). | ✅ OK |
| M-35 | `M-geometry-zoomed` | Zoom via title-bar double-click and via Window ▸ Zoom, relaunch. | Opens zoomed; un-zoom returns to the pre-zoom frame from before the relaunch. | ✅ OK |
| M-36 | `M-geometry-fullscreen` | Enter native full screen (⌃⌘F), quit while full screen, relaunch. | Opens at the pre-full-screen frame, not full screen. | ✅ OK |
| M-37 | `M-geometry-offscreen` | Quit, set `normal_x = 99999` in `settings.toml`, relaunch. Repeat with `normal_width = 0`. | Centered default 1024×640 on the main screen; `NORIBA_TRACE_LOG` shows the fallback info line. | ✅ OK |
| M-38 | `M-geometry-second-display` | With an external display above/left of the built-in one, leave the window there, relaunch; disconnect the display, relaunch. | Restored on that display (negative `normal_y` / `normal_x` in the file); with the display disconnected, centered default. | ✅ OK |
| M-39 | (review-derived, Task 8c review) "First launch / off-screen fallback, then quit without touching the window, relaunch" | Trigger the off-screen fallback (or a first launch), quit without touching the window, relaunch. | Window is still centred at the default size (this was a known risk from the Task 8c review; fixed in the final-review fix wave by re-dispatching `GeometryChanged` after the initial `makeKeyAndOrderFront`/`zoom:`, commit `675718b`, and verified here). | ✅ OK |

### M · Drag & drop (Task 9b)

Setup: `mkdir -p ~/tmp/noriba-dnd && cd ~/tmp/noriba-dnd && touch plain.txt "my file.txt" "it's \$HOME (1) & [x] {y}.txt" "メモ 2026.txt" && mkdir "folder a"`; one zsh terminal open in noriba.

| # | Item | Steps | Expected | Result |
|---|---|---|---|---|
| M-40 | `M-dnd-single-file` | Drag `plain.txt` from Finder onto the main terminal body. | `/Users/<you>/tmp/noriba-dnd/plain.txt` appears at the prompt, no Enter is sent, and the zsh bracketed-paste highlight shows it arrived as one paste. | ✅ OK |
| M-41 | `M-dnd-multiple-files` | Select `plain.txt` and `my file.txt` in Finder and drop both at once. | Both paths, space-joined, backslash-escaped where needed, in Finder's selection order. | ✅ OK |
| M-42 | `M-dnd-special-chars-roundtrip` | Type `ls -l ` then drop `it's $HOME (1) & [x] {y}.txt`, `my file.txt` and `メモ 2026.txt` (one at a time, a space between), then Enter. | The prompt shows `it\'s\ \$HOME\ \(1\)\ \&\ \[x\]\ \{y\}.txt`, `my\ file.txt`, `メモ\ 2026.txt`; `ls` lists all three files with no "No such file" error. | ✅ OK |
| M-43 | `M-dnd-folder` | Drop `folder a`. | Its path with `\ ` escaping appears (a trailing `/` is acceptable); `cd ` + drop + Enter enters the folder. | ✅ OK |
| M-44 | `M-dnd-forbidden-cursor` | Drag a file slowly over the Sidebar, the PreviewCarousel, the ProjectHeaderBar and then the main terminal body. | The drag cursor shows no green "+" badge (forbidden / no-op) outside the body and the Copy "+" badge over the body; releasing outside the body sends nothing and the Finder icon slides back. | ✅ OK |
| M-45 | `M-dnd-modal-and-empty` | Open Settings (`Cmd+,`), drag a file over the body; close Settings, create a new project with no terminals (Empty state), drag over the main area. | Both cases: forbidden, drop sends nothing. | ✅ OK |
| M-46 | `M-dnd-no-bracketed-paste` | Run `cat`, drop `my file.txt`. | The raw text `/…/my\ file.txt` is echoed with no `^[[200~` markers and no Enter; `Ctrl+C` returns to the prompt. | ✅ OK |

### M · IME (Task 11)

| # | Item | Steps | Expected | Result |
|---|---|---|---|---|
| M-47 | `M-IME-clauses` (Japanese IME, Kotoeri) | Type `きょうはいいてんきです` → Space; press → / ← (or Shift+arrows). | Several clauses show thin underlines with visible ~1 DIP gaps at every boundary; the focused clause has the highlight background and the same thin underline (not thicker). `→` / `←` (or Shift+arrows) move the highlight between clauses and resize them; the gaps follow. | ✅ OK |
| M-48 | `M-IME-clauses-google` (Google 日本語入力 for macOS, if installed) | Same as M-47. | Same as M-47. | ✅ OK |
| M-49 | `M-IME-typing` | Type hiragana before conversion. | The preedit is one continuous thin underline with no gaps and no highlight (identical to mac.3). | ✅ OK |
| M-50 | `M-IME-commit/cancel` | Press Enter to commit; separately press Esc (twice if needed) to cancel; separately test the Rename modal's `TextField` composition. | Enter commits the converted text to the shell and the overlay disappears; Esc cancels with nothing sent to the PTY; a modal `TextField` (Rename) still shows its single-run preedit and commits correctly. | ✅ OK |

---

## 🪟 Windows (real device)

### W · Mid checkpoint

| # | Item | Steps | Expected | Result |
|---|---|---|---|---|
| W-1 | Mid checkpoint (after Task 7, before Task 8) | Step 1 gates, Step 2 pixel compare vs `main`, Step 3 `W-shortcut-nonregression` / `W-settings-unchanged` / `W: ShellPicker unchanged` / `W-boot-*` (6). | All OK. | ✅ all OK (2026-09-29, reported by 洋一郎さん): Step 1 gates, Step 2 pixel compare vs main 0-diff + Task 10 baseline captured, Step 3 W-shortcut-nonregression / W-settings-unchanged / W: ShellPicker unchanged / W-boot-* (6) all OK. Build SHA `7082b37`. |

### W · Final (real device, at the branch head)

| # | Item | Steps | Expected | Result |
|---|---|---|---|---|
| W-2 | `W-shortcut-nonregression` | Exercise every shortcut on Windows. | `Ctrl+Shift+1..9 / ←→ / ↑↓ / T W N R D`, `Ctrl+,`, `Ctrl+Shift+C/V`, `Shift+PgUp/PgDn`, project cycle committed on Ctrl release, and modal text field `Ctrl+A/C/V/X` behave exactly as in v0.4.12. | ✅ OK |
| W-3 | `W-settings-unchanged` | Open Settings on Windows and save. | Windows Settings modal still shows "Drag & Drop / WSL Path Translation" and saving leaves `[keyboard]` at its stored value. | ✅ OK |
| W-4 | "W: ShellPicker unchanged" | Press Ctrl+Shift+T and click "+". | On Windows, Ctrl+Shift+T and "+" still open the 3-entry picker with the last-spawned shell preselected. | ✅ OK |
| W-5 | `W-boot-workspace-restore` | Quit with 2 projects × 2 terminals, relaunch. | Same projects/terminals/active terminal restored. | ✅ OK |
| W-6 | `W-boot-settings-geometry` | Move/resize and maximize, quit, relaunch; hand-edit `normal_x = 99999`. | Geometry + maximized restored; hand-edited off-screen value → primary-monitor centered default. | ✅ OK |
| W-7 | `W-boot-last-shell` | Spawn PS7 via the picker, relaunch, open picker. | PS7 preselected. | ✅ OK |
| W-8 | `W-boot-cli-shell-ignored` | `noriba --shell wsl` with an existing workspace. | Workspace restored; `NORIBA_TRACE_LOG` shows `workspace restored from C:\Users\…\noriba\workspace.toml; --shell ignored`. | ✅ OK |
| W-9 | `W-boot-cli-shell-invalid` | `noriba --shell login` from PowerShell. | Prints `noriba: --shell login is not available on this platform`, exit code 2. | ✅ OK |
| W-10 | `W-boot-crash-settings` | `[crash_diagnostics] include_action_history = true`, `noriba --panic-test`. | Report's `state_snapshot.action_history` present. | ✅ OK |
| W-11 | `W-dnd-nonregression` | PowerShell 7: drop `C:\…\my file.txt` from Explorer; WSL with `wsl_translate_paths = true`: drop the same file. | PowerShell 7 → `"C:\…\my file.txt"` (double quotes, as v0.4.x). WSL → `/mnt/c/…/my file.txt` wrapped in double quotes. `cargo test -p noriba-gui --test drop_accept` passes on the Windows host (includes `on_drop_files_keeps_double_quote_form_on_windows`). | ✅ OK |
| W-12 | `W-IME-MSIME-clauses` | Compose and convert text with MS-IME. | Clause gaps + focused-clause highlight, Shift+←/→ resize / ←/→ focus move. | ✅ OK |
| W-13 | `W-IME-ATOK-clauses` | Same as W-12, with ATOK. | Same as W-12. | ✅ OK |
| W-14 | `W-IME-Google-clauses` | Same as W-12, with Google 日本語入力. | Same as W-12. | ✅ OK |
| W-15 | `W-IME-ATOK-hint` | Trigger ATOK's inline hint (`I《私》`). | Still renders correctly (hint dimmed, no underline; target highlighted) with the new clause-reading code path in place. | ✅ OK |
| W-16 | `W-IME-typing` | Type before pressing Space, all three IMEs. | Pre-Space (attr 0, no clause table yet / single clause) preedit is one continuous thin underline, no gap, all three IMEs. | ✅ OK |
| W-17 | `W-IME-commit` | Press Enter to commit, all three IMEs. | Enter commits the converted string exactly once, no duplicate / leftover overlay, all three IMEs. | ✅ OK |
| W-18 | `W-IME-cancel` | Press Esc to cancel, all three IMEs. | Esc cancels composition cleanly (twice where needed), nothing reaches the PTY, overlay disappears, all three IMEs. | ✅ OK |
| W-19 | `W-IME-modal` | Compose/commit in the Rename Project modal `TextField`, all three IMEs. | Still works with all three IMEs (single-run look preserved — clauses are terminal-only, per Task 12's brief note #7). | ✅ OK |
| W-20 | Pixel snapshot 0-diff (Task 10 Step 22) | On the Windows host, PowerShell, repo root, at the branch head: `cargo run -p noriba-gallery --release -- --compare target/pixel-baseline/gallery` and `$env:NORIBA_SNAPSHOT_BASELINE = "target/pixel-baseline/gui"; cargo test -p noriba-gui --release --test pixel_snapshots -- --ignored --nocapture; Remove-Item Env:NORIBA_SNAPSHOT_BASELINE`. | Both compares print `snapshot compare: N scenes, 0 differing` (gallery `grid@1.0` / `grid@1.5` / `grid-unfocused@*` carry the `変換候補` overlay with `clauses: &[]`), the gallery process exits 0 and the gui test passes. | ✅ OK |

---

## 総合判定

- macOS: ✅ PASS — M-1..M-50 + M-12a all OK (洋一郎さん, Apple Silicon Mac, release build, 2026-09-29, final `675718b`).
- Windows: ✅ PASS — W-1 mid checkpoint (`7082b37`) and W-2..W-20 final (`675718b`, incl. IME with ATOK / MS-IME / Google 日本語入力 and pixel-snapshot 0-diff) all OK (洋一郎さん, 2026-09-29).

---

## Gates (this Mac host, at `675718b`)

- `NORIBA_REQUIRE_METAL=1 cargo test --workspace`: 1509 passed / 0 failed / 0 ignored, clean (1507 at the Step 3 / `8ec5d84` checkpoint + 2 new tests from the final-review fix wave: M4's `left_option_letter_is_left_to_appkit_while_a_modal_is_open` and I1's `close_request_brings_the_app_forward_only_for_a_visible_answer`).
- `cargo clippy --workspace --all-targets -- -D warnings`: clean.
- `cargo check-win`: clean.
- `cargo check-mac`: clean.
- `cargo fmt --all --check`: clean.
- `git diff main...HEAD -- crates | grep "^+.*allow(dead_code)"`: no output (no `#[allow(dead_code)]` added on this branch).
