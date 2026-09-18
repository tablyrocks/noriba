# noriba v0.3.6 manual QA

**Environment**: Windows 11, cargo run -p noriba-gui, start with a workspace containing at least 3 projects and 3+ terminals each.

## Terminal navigation (Alt-modified)

- [ ] `Alt+1` activates the first terminal of the current project
- [ ] `Alt+2` … `Alt+9` activate the N-th terminal (verify each one visually via the PreviewCarousel)
- [ ] `Alt+9` on a project with 5 terminals is a **no-op** (does NOT jump to "last")
- [ ] `Alt+1` on an empty project is a **no-op**
- [ ] `Alt+→` wraps from the last terminal back to the first
- [ ] `Alt+←` wraps from the first terminal to the last
- [ ] `Alt+→` on a single-terminal project is a **no-op**

## ShellPickerModal (`Ctrl+Shift+T`)

- [ ] `Ctrl+Shift+T` opens ShellPickerModal
- [ ] Initial focus lands on PS7 the first time the app runs
- [ ] After spawning a WSL terminal, the next `Ctrl+Shift+T` opens the modal with WSL focused
- [ ] Pressing `1` immediately spawns a PS5 terminal (focus is ignored)
- [ ] Pressing `2` immediately spawns a PS7 terminal
- [ ] Pressing `3` immediately spawns a WSL terminal
- [ ] `Tab` moves focus: PS5 → PS7 → WSL → Cancel → PS5 (wrap)
- [ ] `Shift+Tab` moves focus the other direction
- [ ] `Enter` with focus on a shell button spawns that shell
- [ ] `Enter` with focus on Cancel closes the modal without spawning
- [ ] `Esc` closes the modal without spawning
- [ ] Clicking the scrim closes the modal
- [ ] Clicking a shell button spawns that shell

## Project navigation (`Ctrl+Shift+←/→`)

- [ ] With Ctrl held, `Ctrl+Shift+→` cycles to the next project (repeat presses cycle further)
- [ ] Releasing Ctrl after cycling promotes the current project to the top of the Sidebar (MRU front)
- [ ] With Ctrl still held, cycling wraps around the last→first
- [ ] `Ctrl+Shift+←` cycles backwards
- [ ] With only 1 project, `Ctrl+Shift+→` / `←` is a no-op
- [ ] Releasing `Shift` while keeping Ctrl down does NOT end the cycle — the next `Ctrl+Shift+→` resumes from the current position

## Project CRUD via shortcut

- [ ] `Ctrl+Shift+N` opens New Project modal
- [ ] `Ctrl+Shift+R` opens Rename Project modal targeting the active project
- [ ] `Ctrl+Shift+Delete` opens Delete Project confirmation
- [ ] `Ctrl+Shift+W` opens Close Terminal confirmation for the active terminal
- [ ] `Ctrl+Shift+W` on an empty project is a **no-op**

## Alt key side-effects

- [ ] Pressing and releasing Alt with no other key does NOT beep
- [ ] `Alt+F4` still terminates the app (goes through the ExitApp confirm modal when live terminals exist)
- [ ] `Alt+Space` does NOT open the system menu

## Shell-side keys preserved

Open a PowerShell terminal and try:
- [ ] `Ctrl+T` swaps the two characters around the cursor (PSReadLine transpose-chars)
- [ ] `Ctrl+W` deletes the word before the cursor (PSReadLine kill-word)
- [ ] `Ctrl+←` / `Ctrl+→` move by word (PSReadLine backward-word / forward-word)
- [ ] `Ctrl+R` opens PSReadLine history search

Open a WSL bash / zsh terminal and try:
- [ ] `Ctrl+T` runs readline's transpose-chars
- [ ] `Ctrl+W` runs readline's unix-word-rubout
- [ ] `Ctrl+←` / `Ctrl+→` move by word
- [ ] `Ctrl+R` opens reverse-i-search

## Persist

- [ ] Spawn a WSL terminal, quit noriba, re-run: `Ctrl+Shift+T` opens the modal with WSL focused
- [ ] Reorder projects via cycle+release, quit, re-run: Sidebar shows the same MRU order (verify `%APPDATA%\noriba\workspace.toml`)
- [ ] `%APPDATA%\noriba\settings.toml` contains `[last_spawned_shell]` section with `kind = "..."` after spawning at least one terminal

## Regression sweep

- [ ] Mouse-driven Sidebar click still switches projects (no regression from route_key refactor)
- [ ] Mouse-driven PreviewCard click still switches terminals
- [ ] PreviewCard ✕ still opens CloseTerminalModal
- [ ] `Ctrl+Shift+V` paste still works
- [ ] `Ctrl+Shift+C` copy still works
- [ ] `Shift+PageUp` / `Shift+PageDown` scrollback still works
- [ ] External file drag-and-drop (v0.3.5) still works from Explorer

**All checked → Status: PASSED. Update `docs/superpowers/specs/2026-09-16-noriba-roadmap-v2.md` §2 to mark v0.3.6 completed.**
