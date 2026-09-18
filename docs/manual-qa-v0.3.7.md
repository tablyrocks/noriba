# noriba v0.3.7 Manual QA Checklist

**Test Environment:**
- OS: Windows 11 / Windows 10
- Shells: PowerShell 7 / PowerShell 5.1 / WSL bash

## Test Items

### 1. Block Cursor on CJK Text
- [ ] Launch `cargo run -p noriba-gui` (Block cursor by default)
- [ ] Type `echo "日本語テスト"` and press Enter
- [ ] Type `テスト` at prompt, use Left/Right arrow keys to move cursor across characters:
  - [ ] Moving left steps over each full-width character by 2 cells
  - [ ] Block cursor completely covers each 2-cell character with reverse-color block (no half-character clipping)
  - [ ] Glyphs under the cursor remain crisp and readable

### 2. Mixed ASCII and CJK Cursor Navigation
- [ ] Type `abcあいう123`
- [ ] Move cursor from `a` to `3` and back:
  - [ ] Width is 1 cell over `a`, `b`, `c`, `1`, `2`, `3`
  - [ ] Width smoothly expands to 2 cells over `あ`, `い`, `う`

### 3. Underscore Cursor on CJK Text
- [ ] Change cursor style via VT sequence: `printf '\e[4 q'` (steady underline)
- [ ] Move cursor over full-width characters:
  - [ ] Underline stripe spans full 2 cells under each Japanese character

### 4. Bar Cursor on CJK Text
- [ ] Change cursor style via VT sequence: `printf '\e[6 q'` (steady bar)
- [ ] Move cursor over full-width characters:
  - [ ] Bar cursor sits neatly at the left edge of each character (1-3px thin vertical stripe)

### 5. Wide Emoji
- [ ] Print wide emoji: `echo "✨🌈🇯🇵"`
- [ ] Move cursor over emoji:
  - [ ] Cursor spans 2 cells over each emoji

### 6. Japanese IME Composition Preedit
- [ ] Turn on Japanese IME (Alt + `~` or Zenkaku/Hankaku)
- [ ] Type `nihongo` to display composition preedit:
  - [ ] Preedit overlay displays cleanly without flickering or clipping against terminal caret
- [ ] Press Enter to commit:
  - [ ] Caret moves to right of committed text and displays with correct width
