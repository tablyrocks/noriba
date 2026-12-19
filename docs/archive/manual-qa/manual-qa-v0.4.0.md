# noriba v0.4.0 Manual QA Checklist

**Test Environment:**
- OS: Windows 11 / Windows 10
- Shells: PowerShell 7 / PowerShell 5.1 / WSL bash
- Settings file: `%APPDATA%\noriba\settings.toml`

**Feature:** Terminal Settings modal (Font family / size / cursor style / cursor blink / 7 color schemes / WSL drag-and-drop translation) with live appearance update and `settings.toml` persistence.

**Design:** [`docs/superpowers/specs/2026-09-18-noriba-v0.4.0-terminal-settings-design.md`](../../superpowers/specs/2026-09-18-noriba-v0.4.0-terminal-settings-design.md)

## Test Items

### 1. Launch Pathways
- [x] Launch `cargo run -p noriba-gui`
- [x] Press `Ctrl + ,`:
  - [x] Terminal Settings modal opens with a smooth fade/scale animation
  - [x] Backdrop dims the app
  - [x] Focus starts on the font filter `TextField`
- [x] Close with `Esc`, then click the ⚙ (gear) icon in the sidebar header:
  - [x] Modal opens with the same animation and initial focus
  - [x] Hovering the ⚙ icon shows a tooltip similar to `"Terminal Settings (Ctrl+,)"`
- [x] Press `Ctrl + ,` while a modal is already open:
  - [x] The shortcut is a no-op (no second modal, no stack corruption)

### 2. Font Family Incremental Filter
- [x] Open the Terminal Settings modal
- [x] Type `casc` into the font filter field:
  - [x] Candidate list filters to fonts containing `casc` case-insensitively (e.g. `Cascadia Mono`, `Cascadia Code`)
- [x] Clear the filter with `Backspace`:
  - [x] Full font list restores immediately
- [x] Use `↓` / `↑` to move selection in the candidate list:
  - [x] Highlight moves one row per press, scrollbar thumb follows when scrolling past visible rows
- [x] Scroll the font list with mouse wheel:
  - [x] Viewport scrolls up / down without changing the current font selection
- [x] Drag the scrollbar thumb with the mouse (or click track outside thumb):
  - [x] Viewport follows the drag smoothly and clamps correctly
- [x] Click a candidate row with the mouse:
  - [x] Row becomes selected (highlighted); the "current font" badge updates immediately
- [x] Press `Tab` from the font filter:
  - [x] Focus advances to the next control per the documented order (FontFilter → FontList → FontSize → SizeMinus → SizePlus → CursorStyle → CursorBlink → ColorScheme → WslDrop → Cancel → Save)
- [x] Press `Shift + Tab`:
  - [x] Focus moves backwards through the same order and wraps

### 3. Font Size Stepper
- [x] Focus the font size `TextField`, type `20`:
  - [x] Preview badge / staging value updates as digits are typed (input validates numeric only)
- [x] Click `[+]`:
  - [x] Size increments by `1.0` per click
- [x] Click `[-]`:
  - [x] Size decrements by `1.0` per click
- [x] Attempt to lower size below `1`:
  - [x] Value clamps at the documented minimum (does not go to `0` or negative)
- [x] Attempt to raise the size above a reasonable maximum:
  - [x] Value clamps at the documented maximum (does not runaway)

### 4. Cursor Style & Blink
- [x] Click `Block`:
  - [x] Segment button becomes selected (visual pressed state)
- [x] Click `Underscore`, then `Bar`:
  - [x] Only one style is selected at a time; visual state reflects each choice
- [x] Toggle `Blinking`:
  - [x] Button shows `ON` / `OFF` clearly per toggle

### 5. Color Scheme List & Palette Preview
- [x] Verify all 11 presets in the scrollable list: `noriba-dark`, `noriba-light`, `campbell`, `campbell-powershell`, `one-half-dark`, `one-half-light`, `nord`, `dracula`, `solarized-dark`, `solarized-light`, `monokai`
  - [x] Only one preset is highlighted as active at a time
  - [x] Each preset row shows 3 preview dots and display name
- [x] Scroll the color scheme list with mouse wheel:
  - [x] Viewport scrolls up / down smoothly
- [x] Drag the scrollbar thumb with the mouse (or click track outside thumb):
  - [x] Viewport follows the drag smoothly and clamps correctly
- [x] Use `↓` / `↑` arrow keys when color scheme list is focused:
  - [x] Selection moves row by row, scrollbar follows when scrolling past visible rows
- [x] Right-side palette preview updates immediately upon selection:
  - [x] Shows 16 ANSI color chips (2 rows × 8 columns) matching the active scheme
  - [x] Mini terminal preview card renders "noriba terminal" with active scheme's background and foreground colors

### 6. Drag & Drop WSL Translation
- [x] Toggle the `Translate paths for WSL` (or equivalent) switch:
  - [x] Visual `ON` / `OFF` state flips per click
- [x] Save with the toggle `ON` and drop a Windows file onto a WSL terminal:
  - [x] Path is translated to `/mnt/c/...` form (per v0.3.5 spec)
- [x] Save with the toggle `OFF` and drop a Windows file onto a WSL terminal:
  - [x] Path stays as the Windows form

### 7. Save — Live Application
- [x] Pick a new font family, size, cursor style, blink state, and color scheme, then click `[ Save ]`:
  - [x] Modal closes with the same animation reversed
  - [x] Terminal glyphs re-render in the chosen font/size **without flickering** (no black flash, no redraw tear)
  - [x] Cursor updates its shape and blink cadence immediately
  - [x] Terminal background and ANSI palette switch to the chosen color scheme
  - [x] Grid dimensions (cols × rows) re-flow to match the new cell size
  - [x] All open sessions (Preview cards and MainTerminal) reflect the new appearance
- [x] Type `echo hello` after saving:
  - [x] Text renders correctly with the new font — no fallback to a stale font

### 8. Cancel / Esc — No Application
- [x] Reopen the modal, change every control, then press `Esc`:
  - [x] Modal closes
  - [x] Terminal appearance is unchanged (same font, size, cursor, scheme as before opening)
- [x] Reopen, change every control, click `[ Cancel ]`:
  - [x] Same as `Esc`: nothing applied

### 9. Persistence via settings.toml
- [x] Save a set of settings different from defaults (e.g. `Consolas` / `16 pt` / `Bar` cursor / `dracula`)
- [x] Close the app with ✕
- [x] Open `%APPDATA%\noriba\settings.toml`:
  - [x] A `[terminal]` section is present with the values above
  - [x] `[drag_drop]` / other sections remain intact
- [x] Relaunch `cargo run -p noriba-gui`:
  - [x] Terminal renders in the saved font/size/cursor/scheme from the first frame — not defaults
- [x] Delete the `[terminal]` section from `settings.toml`, save, and relaunch:
  - [x] App starts cleanly with default terminal settings (backwards compatible)

### 10. Automated 3-Gate
- [x] `cargo test --workspace` PASS
- [x] `cargo fmt --all --check` PASS
- [x] `cargo clippy --workspace --all-targets -- -D warnings` PASS
