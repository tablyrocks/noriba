# noriba v0.4.0 Manual QA Checklist

**Test Environment:**
- OS: Windows 11 / Windows 10
- Shells: PowerShell 7 / PowerShell 5.1 / WSL bash
- Settings file: `%APPDATA%\noriba\settings.toml`

**Feature:** Terminal Settings modal (Font family / size / cursor style / cursor blink / 7 color schemes / WSL drag-and-drop translation) with live appearance update and `settings.toml` persistence.

**Design:** [`docs/superpowers/specs/2026-09-18-noriba-v0.4.0-terminal-settings-design.md`](superpowers/specs/2026-09-18-noriba-v0.4.0-terminal-settings-design.md)

## Test Items

### 1. Launch Pathways
- [ ] Launch `cargo run -p noriba-gui`
- [ ] Press `Ctrl + ,`:
  - [ ] Terminal Settings modal opens with a smooth fade/scale animation
  - [ ] Backdrop dims the app
  - [ ] Focus starts on the font filter `TextField`
- [ ] Close with `Esc`, then click the ⚙ (gear) icon in the sidebar header:
  - [ ] Modal opens with the same animation and initial focus
  - [ ] Hovering the ⚙ icon shows a tooltip similar to `"Terminal Settings (Ctrl+,)"`
- [ ] Press `Ctrl + ,` while a modal is already open:
  - [ ] The shortcut is a no-op (no second modal, no stack corruption)

### 2. Font Family Incremental Filter
- [ ] Open the Terminal Settings modal
- [ ] Type `casc` into the font filter field:
  - [ ] Candidate list filters to fonts containing `casc` case-insensitively (e.g. `Cascadia Mono`, `Cascadia Code`)
- [ ] Clear the filter with `Backspace`:
  - [ ] Full font list restores immediately
- [ ] Use `↓` / `↑` to move selection in the candidate list:
  - [ ] Highlight moves one row per press, scrollbar thumb follows when scrolling past visible rows
- [ ] Scroll the font list with mouse wheel:
  - [ ] Viewport scrolls up / down without changing the current font selection
- [ ] Drag the scrollbar thumb with the mouse (or click track outside thumb):
  - [ ] Viewport follows the drag smoothly and clamps correctly
- [ ] Click a candidate row with the mouse:
  - [ ] Row becomes selected (highlighted); the "current font" badge updates immediately
- [ ] Press `Tab` from the font filter:
  - [ ] Focus advances to the next control per the documented order (FontFilter → FontList → FontSize → SizeMinus → SizePlus → CursorStyle → CursorBlink → ColorScheme → WslDrop → Cancel → Save)
- [ ] Press `Shift + Tab`:
  - [ ] Focus moves backwards through the same order and wraps

### 3. Font Size Stepper
- [ ] Focus the font size `TextField`, type `20`:
  - [ ] Preview badge / staging value updates as digits are typed (input validates numeric only)
- [ ] Click `[+]`:
  - [ ] Size increments by `1.0` per click
- [ ] Click `[-]`:
  - [ ] Size decrements by `1.0` per click
- [ ] Attempt to lower size below `1`:
  - [ ] Value clamps at the documented minimum (does not go to `0` or negative)
- [ ] Attempt to raise the size above a reasonable maximum:
  - [ ] Value clamps at the documented maximum (does not runaway)

### 4. Cursor Style & Blink
- [ ] Click `Block`:
  - [ ] Segment button becomes selected (visual pressed state)
- [ ] Click `Underscore`, then `Bar`:
  - [ ] Only one style is selected at a time; visual state reflects each choice
- [ ] Toggle `Blinking`:
  - [ ] Button shows `ON` / `OFF` clearly per toggle

### 5. Color Scheme List & Palette Preview
- [ ] Verify all 11 presets in the scrollable list: `noriba-dark`, `noriba-light`, `campbell`, `campbell-powershell`, `one-half-dark`, `one-half-light`, `nord`, `dracula`, `solarized-dark`, `solarized-light`, `monokai`
  - [ ] Only one preset is highlighted as active at a time
  - [ ] Each preset row shows 3 preview dots and display name
- [ ] Scroll the color scheme list with mouse wheel:
  - [ ] Viewport scrolls up / down smoothly
- [ ] Drag the scrollbar thumb with the mouse (or click track outside thumb):
  - [ ] Viewport follows the drag smoothly and clamps correctly
- [ ] Use `↓` / `↑` arrow keys when color scheme list is focused:
  - [ ] Selection moves row by row, scrollbar follows when scrolling past visible rows
- [ ] Right-side palette preview updates immediately upon selection:
  - [ ] Shows 16 ANSI color chips (2 rows × 8 columns) matching the active scheme
  - [ ] Mini terminal preview card renders "noriba terminal" with active scheme's background and foreground colors

### 6. Drag & Drop WSL Translation
- [ ] Toggle the `Translate paths for WSL` (or equivalent) switch:
  - [ ] Visual `ON` / `OFF` state flips per click
- [ ] Save with the toggle `ON` and drop a Windows file onto a WSL terminal:
  - [ ] Path is translated to `/mnt/c/...` form (per v0.3.5 spec)
- [ ] Save with the toggle `OFF` and drop a Windows file onto a WSL terminal:
  - [ ] Path stays as the Windows form

### 7. Save — Live Application
- [ ] Pick a new font family, size, cursor style, blink state, and color scheme, then click `[ Save ]`:
  - [ ] Modal closes with the same animation reversed
  - [ ] Terminal glyphs re-render in the chosen font/size **without flickering** (no black flash, no redraw tear)
  - [ ] Cursor updates its shape and blink cadence immediately
  - [ ] Terminal background and ANSI palette switch to the chosen color scheme
  - [ ] Grid dimensions (cols × rows) re-flow to match the new cell size
  - [ ] All open sessions (Preview cards and MainTerminal) reflect the new appearance
- [ ] Type `echo hello` after saving:
  - [ ] Text renders correctly with the new font — no fallback to a stale font

### 8. Cancel / Esc — No Application
- [ ] Reopen the modal, change every control, then press `Esc`:
  - [ ] Modal closes
  - [ ] Terminal appearance is unchanged (same font, size, cursor, scheme as before opening)
- [ ] Reopen, change every control, click `[ Cancel ]`:
  - [ ] Same as `Esc`: nothing applied

### 9. Persistence via settings.toml
- [ ] Save a set of settings different from defaults (e.g. `Consolas` / `16 pt` / `Bar` cursor / `dracula`)
- [ ] Close the app with ✕
- [ ] Open `%APPDATA%\noriba\settings.toml`:
  - [ ] A `[terminal]` section is present with the values above
  - [ ] `[drag_drop]` / other sections remain intact
- [ ] Relaunch `cargo run -p noriba-gui`:
  - [ ] Terminal renders in the saved font/size/cursor/scheme from the first frame — not defaults
- [ ] Delete the `[terminal]` section from `settings.toml`, save, and relaunch:
  - [ ] App starts cleanly with default terminal settings (backwards compatible)

### 10. Automated 3-Gate
- [ ] `cargo test --workspace` PASS
- [ ] `cargo fmt --all --check` PASS
- [ ] `cargo clippy --workspace --all-targets -- -D warnings` PASS
