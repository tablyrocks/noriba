# v0.3.5 Manual QA — External File Drag & Drop

**Version:** v0.3.5
**Branch:** `feature/v0.3.5-drag-drop`
**Spec:** [`docs/superpowers/specs/2026-09-17-noriba-v0.3.5-drag-drop-design.md`](superpowers/specs/2026-09-17-noriba-v0.3.5-drag-drop-design.md)
**Prerequisites:**
- Windows 10 22H2 / Windows 11
- `noriba` built from `feature/v0.3.5-drag-drop` HEAD
- File Explorer open with test files ready (see fixtures below)

## Test fixtures

Prepare beforehand in `C:\Temp\noriba-qa-v035\`:
- `simple.txt`
- `has space.txt` (with a space in the name)
- `has	tab.txt` (with a literal tab in the name; create via PowerShell: `New-Item "has`tab.txt"`)
- `日本語ファイル.txt` (Japanese filename)
- Ten dummy files `f01.txt` .. `f10.txt` for the multi-drop test

## Basic drop into MainTerminal

- [ ] Launch `noriba` (default PS5 shell). Drag `simple.txt` from Explorer onto the terminal grid. The absolute path `C:\Temp\noriba-qa-v035\simple.txt` appears at the prompt. Enter is NOT pressed.
- [ ] Drag `has space.txt`. The path appears wrapped in double quotes: `"C:\Temp\noriba-qa-v035\has space.txt"`.
- [ ] Drag `日本語ファイル.txt`. The Japanese characters render correctly (no mojibake, no U+FFFD).
- [ ] Select `f01.txt` through `f05.txt` in Explorer (Ctrl+click). Drag all five at once onto the terminal. Five absolute paths appear on one line, space-separated.

## Non-target regions (no-op)

- [ ] Drop `simple.txt` on the Sidebar (project list). Nothing appears in the prompt. Sidebar state unchanged.
- [ ] Drop `simple.txt` on a PreviewCard in the PreviewCarousel. Nothing happens.
- [ ] Drop `simple.txt` on the Splitter between Sidebar and MainTerminal. Nothing happens.
- [ ] Drop `simple.txt` on the ProjectHeaderBar (top of the MainTerminal container). Nothing happens.

## Modal blocking

- [ ] Open "New Project" modal (Ctrl+Shift+N or the "+" button on the ProjectHeaderBar). Drop `simple.txt` anywhere on the window. Nothing appears in the prompt behind the modal, and the modal's text field is unchanged.
- [ ] Cancel the modal. Drop `simple.txt` on the MainTerminal. Path now appears normally.

## Empty project

- [ ] Create a fresh project with zero terminals (New Project modal, don't spawn a shell). Drop `simple.txt`. Nothing happens (there's no active terminal to receive it).

## Bracketed paste

- [ ] Launch `noriba --shell wsl`. Wait for the bash prompt. Drop 3 files at once. Confirm in the readline: they arrive as ONE atomic paste (Ctrl+_ to undo removes all 3 at once, not one path at a time).
- [ ] Launch `noriba` (PS5). PowerShell does NOT enable bracketed paste. Drop 3 files. They appear as raw text (no `\e[200~` visible, but readline doesn't group them as one paste).

## WSL path translation

Ensure `%APPDATA%\noriba\settings.toml` has the default drag_drop section (or is missing entirely).

- [ ] Launch `noriba --shell wsl`. Drop `C:\Temp\noriba-qa-v035\simple.txt`. The Windows path appears verbatim: `C:\Temp\noriba-qa-v035\simple.txt`. bash reports "No such file or directory" if you run `cat` on it.
- [ ] Quit noriba. Edit `%APPDATA%\noriba\settings.toml` and add:
  ```toml
  [drag_drop]
  wsl_translate_paths = true
  ```
- [ ] Re-launch `noriba --shell wsl`. Drop the same file. It now appears translated: `/mnt/c/Temp/noriba-qa-v035/simple.txt`. `cat` on it succeeds.
- [ ] With the setting still on, switch to a PowerShell terminal in the same window. Drop `simple.txt`. It appears verbatim as `C:\...` (the setting only affects WSL sessions).

## No Enter auto-send

- [ ] Type `cat ` at a bash prompt (with the trailing space). Drop `simple.txt`. The full command line reads `cat /mnt/c/Temp/noriba-qa-v035/simple.txt`. Press Enter yourself. The file's contents are printed. This confirms drop is paste-only.

## DPI

- [ ] Launch noriba on a 100% DPI monitor. Drop a file near the bottom-right edge of the terminal body. It's accepted.
- [ ] Move the window to a 150% DPI monitor (or set the primary monitor to 150% in Settings). Drop a file near the bottom-right edge. Still accepted, hit-test not off.
- [ ] Same on a 200% DPI monitor if available.

## Restore compatibility

- [ ] Launch noriba, resize/move the window, drop a file successfully, quit.
- [ ] Re-launch. The window restores to the saved position (v0.3.4). Drop another file. Still works — no regression from persist plumbing.

## Volume

- [ ] Select all 10 fixture files `f01.txt`..`f10.txt`. Drop all at once. All 10 paths appear on one line, space-separated. No truncation.

## PTY exit race

- [ ] In an active PS5 terminal, type `exit`. As the prompt disappears, quickly drop a file onto the (now-dying) terminal. noriba does NOT crash; the drop is silently discarded; the terminal is reaped in the next frame.

## Settings default

- [ ] Delete `%APPDATA%\noriba\settings.toml` entirely. Re-launch noriba. Drop a file. Works (default `drag_drop.wsl_translate_paths = false`). Confirm settings.toml is re-created with a `[drag_drop]` section (via TOML serialisation of the default).

---

**Sign-off:**

- Tester: yoichiro
- Date: __________
- Result: __________ (Pass / Fail — describe any failures)
- Related issues: __________
