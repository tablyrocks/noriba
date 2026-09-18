# noriba v0.3.7 Manual QA Checklist

**Test Environment:**
- OS: Windows 11 / Windows 10
- Shells: PowerShell 7 / PowerShell 5.1 / WSL bash

## Test Items

### 1. Block Cursor on CJK Text
- [OK] Launch `cargo run -p noriba-gui` (Block cursor by default)
- [OK] Type `echo "日本語テスト"` and press Enter
- [OK] Type `テスト` at prompt, use Left/Right arrow keys to move cursor across characters:
  - [OK] Moving left steps over each full-width character by 2 cells
  - [OK] Block cursor completely covers each 2-cell character with reverse-color block (no half-character clipping)
  - [OK] Glyphs under the cursor remain crisp and readable

### 2. Mixed ASCII and CJK Cursor Navigation
- [OK] Type `abcあいう123`
- [OK] Move cursor from `a` to `3` and back:
  - [OK] Width is 1 cell over `a`, `b`, `c`, `1`, `2`, `3`
  - [OK] Width smoothly expands to 2 cells over `あ`, `い`, `う`

### 3. Underscore Cursor on CJK Text
- [OK] Change cursor style via VT sequence: `printf '\e[4 q'` (steady underline)
- [OK] Move cursor over full-width characters:
  - [OK] Underline stripe spans full 2 cells under each Japanese character

### 4. Bar Cursor on CJK Text
- [OK] Change cursor style via VT sequence: `printf '\e[6 q'` (steady bar)
- [OK] Move cursor over full-width characters:
  - [OK] Bar cursor sits neatly at the left edge of each character (1-3px thin vertical stripe)

### 5. Wide Emoji
- [OK] Print wide emoji: `echo "✨🌈🇯🇵"`
- [OK] Move cursor over emoji:
  - [OK] Cursor spans 2 cells over each emoji

### 6. Japanese IME Composition Preedit
- [OK] Turn on Japanese IME (Alt + `~` or Zenkaku/Hankaku)
- [OK] Type `nihongo` to display composition preedit:
  - [OK] Preedit overlay displays cleanly without flickering or clipping against terminal caret
- [OK] Press Enter to commit:
  - [OK] Caret moves to right of committed text and displays with correct width
