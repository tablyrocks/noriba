# noriba v0.3.6 manual QA

**Environment**: Windows 11, cargo run -p noriba-gui, start with a workspace containing at least 3 projects and 3+ terminals each.

## Terminal navigation (Alt-modified)

- [OK] `Alt+1` activates the first terminal of the current project
- [OK] `Alt+2` … `Alt+9` activate the N-th terminal (verify each one visually via the PreviewCarousel)
- [OK] `Alt+9` on a project with 5 terminals is a **no-op** (does NOT jump to "last")
- [OK] `Alt+1` on an empty project is a **no-op**
- [OK] `Alt+→` wraps from the last terminal back to the first
- [OK] `Alt+←` wraps from the first terminal to the last
- [OK] `Alt+→` on a single-terminal project is a **no-op**

## ShellPickerModal (`Ctrl+Shift+T`)

- [OK] `Ctrl+Shift+T` opens ShellPickerModal
- [OK] Initial focus lands on PS7 the first time the app runs
- [OK] After spawning a WSL terminal, the next `Ctrl+Shift+T` opens the modal with WSL focused
- [OK] Pressing `1` immediately spawns a PS5 terminal (focus is ignored)
- [OK] Pressing `2` immediately spawns a PS7 terminal
- [OK] Pressing `3` immediately spawns a WSL terminal
- [OK] `Tab` moves focus: PS5 → PS7 → WSL → Cancel → PS5 (wrap)
- [OK] `Shift+Tab` moves focus the other direction
- [OK] `Enter` with focus on a shell button spawns that shell
- [OK] `Enter` with focus on Cancel closes the modal without spawning
- [OK] `Esc` closes the modal without spawning
- [OK] Clicking the scrim closes the modal
- [OK] Clicking a shell button spawns that shell

## Project navigation (`Ctrl+Shift+←/→`)

- [OK] With Ctrl held, `Ctrl+Shift+→` cycles to the next project (repeat presses cycle further)
- [OK] Releasing Ctrl after cycling promotes the current project to the top of the Sidebar (MRU front)
- [OK] With Ctrl still held, cycling wraps around the last→first
- [OK] `Ctrl+Shift+←` cycles backwards
- [OK] With only 1 project, `Ctrl+Shift+→` / `←` is a no-op
- [OK] Releasing `Shift` while keeping Ctrl down does NOT end the cycle — the next `Ctrl+Shift+→` resumes from the current position

## Project CRUD via shortcut

- [OK] `Ctrl+Shift+N` opens New Project modal
- [OK] `Ctrl+Shift+R` opens Rename Project modal targeting the active project
- [OK] `Ctrl+Shift+Delete` opens Delete Project confirmation
- [OK] `Ctrl+Shift+W` opens Close Terminal confirmation for the active terminal
- [OK] `Ctrl+Shift+W` on an empty project is a **no-op**

## Alt key side-effects

- [OK] Pressing and releasing Alt with no other key does NOT beep
- [OK] `Alt+F4` still terminates the app (goes through the ExitApp confirm modal when live terminals exist)
- [OK] `Alt+Space` does NOT open the system menu

## Shell-side keys preserved

Open a PowerShell terminal and try:
- [OK] `Ctrl+T` swaps the two characters around the cursor (PSReadLine transpose-chars)
- [OK] `Ctrl+W` deletes the word before the cursor (PSReadLine kill-word)
- [OK] `Ctrl+←` / `Ctrl+→` move by word (PSReadLine backward-word / forward-word)
- [OK] `Ctrl+R` opens PSReadLine history search

Open a WSL bash / zsh terminal and try:
- [OK] `Ctrl+T` runs readline's transpose-chars
- [OK] `Ctrl+W` runs readline's unix-word-rubout
- [OK] `Ctrl+←` / `Ctrl+→` move by word
- [OK] `Ctrl+R` opens reverse-i-search

## Persist

- [OK] Spawn a WSL terminal, quit noriba, re-run: `Ctrl+Shift+T` opens the modal with WSL focused
- [OK] Reorder projects via cycle+release, quit, re-run: Sidebar shows the same MRU order (verify `%APPDATA%\noriba\workspace.toml`)
- [OK] `%APPDATA%\noriba\settings.toml` contains `[last_spawned_shell]` section with `kind = "..."` after spawning at least one terminal

## Regression sweep

- [OK] Mouse-driven Sidebar click still switches projects (no regression from route_key refactor)
- [OK] Mouse-driven PreviewCard click still switches terminals
- [OK] PreviewCard ✕ still opens CloseTerminalModal
- [OK] `Ctrl+Shift+V` paste still works
- [OK] `Ctrl+Shift+C` copy still works
- [OK] `Shift+PageUp` / `Shift+PageDown` scrollback still works
- [OK] External file drag-and-drop (v0.3.5) still works from Explorer

**All checked → Status: PASSED. Update `docs/superpowers/specs/2026-09-16-noriba-roadmap-v2.md` §2 to mark v0.3.6 completed.**
