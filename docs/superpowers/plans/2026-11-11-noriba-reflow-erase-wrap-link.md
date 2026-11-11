# 消去シーケンス (EL / ED / ECH) における Row Wrap リンク整合性 実装計画

> **For agentic workers:** REQUIRED SUB-SKILL: Use noriba-subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** VT 消去シーケンス（EL, ED, ECH）および DCH 実行時に、端セル消去に応じて `Row.wrapped` リンクを適切に解除し、ターミナル幅拡大リフロー時の無関係な行の誤結合およびトリプルクリック行選択の範囲汚染を防止する。

**Architecture:** `Screen` 構造体に wrap 境界管理のドメインメソッド（`unlink_left`, `unlink_right`, `unlink_row`, `unlink_range`）を追加し、`crates/noriba-terminal/src/terminal/vt/csi.rs`（EL, ED, ECH）および `edit.rs`（DCH）から消去範囲の端セル（列 0 および 列 cols - 1）の消去状況に応じて呼び出す。

**Tech Stack:** Rust (1.98.1), `crates/noriba-terminal` (純粋 Rust ターミナルモデル, `Screen`, `Row`, `Cell`)

**Spec:** [`docs/superpowers/specs/2026-11-11-noriba-reflow-erase-wrap-link-design.md`](file:///C:/Users/yoichiro/projects/noriba/docs/superpowers/specs/2026-11-11-noriba-reflow-erase-wrap-link-design.md)

**Security Review:** Not Required (メモリ上ターミナルグリッドの内部状態管理に限定)

## 実装方式の選択 (Approach Selection)

設計仕様書（§3）で検討した 3 つのアプローチの中から、洋一郎さんとの合意に基づき **【案 2】`Screen` に wrap 境界操作のドメインメソッドを集約する方式** を選択して実装する。

### 比較検討と選択理由
- **【案 1】`csi.rs` 各所での直接フラグ操作（却下）**:
  - 各消去ハンドラ内で直接 `buffer[r].wrapped = false` や境界チェックを行う方式。
  - 変更は局所的だが、消去範囲のインデックス判定や直下行境界チェックが `csi.rs` の各所に分散・重複し、将来の保守性や不変条件の保証が脆弱になるため却下。
- **【案 2】`Screen` にドメイン操作を集約する方式（採用 ⭐）**:
  - `Screen` に `unlink_left`, `unlink_right`, `unlink_row`, `unlink_range` を追加し、wrap 境界不変条件（Edge-Cell Invariant）の維持責務を `Screen` に集約する。
  - 既存の部分スクロール領域用メソッド `unlink_row_below` と自然に統合され、自己文書化された安全な API により、消去ハンドラからは「どの端セルが消去されたか」のみを伝達するクリーンな分離が実現できる。
- **【案 3】リフロー・選択時の遅延判定（却下）**:
  - 消去時には何も触らず、幅拡大リフロー時や選択時に端セルが空白かどうかを動的判定する方式。
  - 意図的に半角空白 `' '` を行末に出力して折り返した正常なテキストとの判別が困難になり、潜在的バグを生むため却下。


## Global Constraints
- Target platforms: Windows 10/11 and macOS Apple Silicon.
- Single-line English commit messages and English comments.
- Source file size limit: ~1,000 lines (#77) (現在 `screen.rs`: 183 行, `csi.rs`: 567 行, `wrap.rs`: 207 行)。
- Both `cargo check-win` and `cargo check-mac` must pass with zero warnings.
- All tests must pass hermetically via `cargo test -p noriba-terminal`.

---

## Phase 1: Screen Wrap 解除ドメインメソッドの実装

### Task 1: `Screen` に wrap 境界解除メソッドを追加

**Files:**
- Modify: `crates/noriba-terminal/src/screen.rs`

**Interfaces:**
- Produces:
  ```rust
  impl Screen {
      pub(crate) fn unlink_left(&mut self, row: usize);
      pub(crate) fn unlink_right(&mut self, row: usize);
      pub(crate) fn unlink_row(&mut self, row: usize);
      pub(crate) fn unlink_range(&mut self, top: usize, bottom: usize);
  }
  ```

- [ ] **Step 1: Write failing unit test in `screen.rs`**
  Add unit tests in `screen.rs` verifying that:
  - `unlink_left(r)` clears `buffer[r].wrapped = false` without touching `buffer[r+1]`.
  - `unlink_right(r)` clears `buffer[r+1].wrapped = false` without touching `buffer[r]`.
  - `unlink_row(r)` clears both `buffer[r].wrapped` and `buffer[r+1].wrapped`.
  - `unlink_range(top, bottom)` clears `wrapped` for all rows in `top..=bottom` and `bottom+1`.

- [ ] **Step 2: Run test to verify failure**
  ```powershell
  cargo test -p noriba-terminal screen::tests
  ```

- [ ] **Step 3: Implement minimal code in `screen.rs`**
  Implement `unlink_left`, `unlink_right` (delegating to `unlink_row_below`), `unlink_row`, and `unlink_range`.

- [ ] **Step 4: Verify test passes & cross-target check**
  ```powershell
  cargo test -p noriba-terminal screen::tests
  cargo check-win
  cargo check-mac
  ```

- [ ] **Step 5: Commit and create Draft PR**
  Commit: `feat(terminal): add wrap link unlinking domain methods to Screen (#81)`
  Push: `git push origin feature/issue-81-wrapped-erase-reflow`
  Draft PR:
  ```powershell
  gh pr create --draft --title "Terminal: break soft-wrap links on erase sequences to prevent faulty widening join (#81)" --body "Closes #81. This PR ensures EL, ED, ECH and DCH break Row soft-wrap links when edge cells are erased, preventing faulty row concatenation during widening reflow and bounding line selection."
  ```

---

## Phase 2: 消去シーケンスにおける Wrap 解除の適用

### Task 2: Erase in Line (EL: `CSI K`) の wrap リンク解除とリフロー結合防止

**Files:**
- Modify: `crates/noriba-terminal/src/terminal/vt/csi.rs`
- Modify: `crates/noriba-terminal/src/terminal/tests/wrap.rs`

**Interfaces:**
- Consumes: `Screen::unlink_left`, `Screen::unlink_right`, `Screen::unlink_row`
- Preserves: `erase_in_line(mode)` VT API

- [ ] **Step 1: Write failing unit tests in `wrap.rs`**
  Add tests for Issue #81 reproduction and EL modes:
  - `vt_el_mode2_clears_wrapped_and_prevents_widening_join`: 3-col `"abcdef"` -> Row 1 `\e[2K\e[GXY` -> resize to 6-col -> Row 0 `"abc"`, Row 1 `"XY"` (not merged into `"abcXY"`).
  - `vt_el_mode0_clears_link_to_row_below`: 3-col `"abcdef"` -> Row 0 `\e[0K` -> resize to 6-col -> not merged.
  - `vt_el_mode1_clears_link_from_row_above`: 3-col `"abcdef"` -> Row 1 `\e[1K` -> resize to 6-col -> not merged.

- [ ] **Step 2: Run tests to verify failure**
  ```powershell
  cargo test -p noriba-terminal terminal::tests::wrap::vt_el
  ```

- [ ] **Step 3: Implement minimal code in `crates/noriba-terminal/src/terminal/vt/csi.rs`**
  In `erase_in_line(mode)`:
  - Mode 0: if `cursor_col == 0`, `screen.unlink_row(cursor_row)`, else `screen.unlink_right(cursor_row)`.
  - Mode 1: if `cursor_col >= cols - 1`, `screen.unlink_row(cursor_row)`, else `screen.unlink_left(cursor_row)`.
  - Mode 2: `screen.unlink_row(cursor_row)`.

- [ ] **Step 4: Verify test passes & cross-target check**
  ```powershell
  cargo test -p noriba-terminal terminal::tests::wrap::vt_el
  cargo check-win
  cargo check-mac
  ```

- [ ] **Step 5: Commit, push, and comment on PR**
  Commit: `fix(terminal): break wrap links on EL erase in line (#81)`
  Push: `git push origin feature/issue-81-wrapped-erase-reflow`

---

### Task 3: Erase Characters (ECH: `CSI X`) および Delete Characters (DCH: `CSI P`) の wrap リンク解除

**Files:**
- Modify: `crates/noriba-terminal/src/terminal/vt/csi.rs`
- Modify: `crates/noriba-terminal/src/terminal/edit.rs`
- Modify: `crates/noriba-terminal/src/terminal/tests/wrap.rs`

**Interfaces:**
- Consumes: `Screen::unlink_left`, `Screen::unlink_right`, `Screen::unlink_row`

- [ ] **Step 1: Write failing unit tests in `wrap.rs`**
  - `vt_ech_at_col0_unlinks_left`: ECH starting at col 0 breaks link from row above.
  - `vt_ech_reaching_cols_unlinks_right`: ECH reaching `cols` breaks link to row below.
  - `vt_ech_mid_line_retains_wrap_links`: ECH spanning middle cells (e.g. cols 1..2 in 4-col grid) preserves wrap links on both edges.
  - `vt_dch_unlinks_right`: DCH shifts cells and fills right edge with blank, breaking link to row below.

- [ ] **Step 2: Run tests to verify failure**
  ```powershell
  cargo test -p noriba-terminal terminal::tests::wrap::vt_ech
  cargo test -p noriba-terminal terminal::tests::wrap::vt_dch
  ```

- [ ] **Step 3: Implement minimal code in `csi.rs` and `edit.rs`**
  - In `erase_characters(n)`:
    - If `cursor_col == 0 && end == cols`: `screen.unlink_row(cursor_row)`.
    - Else if `cursor_col == 0`: `screen.unlink_left(cursor_row)`.
    - Else if `end == cols`: `screen.unlink_right(cursor_row)`.
  - In `delete_chars(n)`:
    - If `n > 0`: `screen.unlink_right(row_idx)`.

- [ ] **Step 4: Verify tests pass & cross-target check**
  ```powershell
  cargo test -p noriba-terminal terminal::tests::wrap
  cargo check-win
  cargo check-mac
  ```

- [ ] **Step 5: Commit, push, and comment on PR**
  Commit: `fix(terminal): break wrap links on ECH erase and DCH character deletion (#81)`
  Push: `git push origin feature/issue-81-wrapped-erase-reflow`

---

### Task 4: Erase in Display (ED: `CSI J`) の wrap リンク解除と選択範囲境界テスト

**Files:**
- Modify: `crates/noriba-terminal/src/terminal/vt/csi.rs`
- Modify: `crates/noriba-terminal/src/terminal/tests/wrap.rs`
- Modify: `crates/noriba-terminal/src/terminal/tests/selection.rs`

**Interfaces:**
- Consumes: `Screen::unlink_range`, `Screen::unlink_left`, `Screen::unlink_right`

- [ ] **Step 1: Write failing unit tests in `wrap.rs` and `selection.rs`**
  - `vt_ed_mode2_clears_all_wrapped_in_viewport`: Multiple wrapped lines erased with `\e[2J` lose all `wrapped` flags.
  - `vt_ed_mode0_unlinks_from_cursor_through_bottom`: Mode 0 unlinks cursor row right and all subsequent live rows.
  - `vt_ed_mode1_unlinks_top_through_cursor`: Mode 1 unlinks all rows down to cursor row left.
  - `vt_triple_click_selection_stops_at_erased_wrap_boundary`: Triple click on an overwritten row does not select the row above.

- [ ] **Step 2: Run tests to verify failure**
  ```powershell
  cargo test -p noriba-terminal terminal::tests::wrap::vt_ed
  cargo test -p noriba-terminal terminal::tests::selection::triple_click_stops_at_erased
  ```

- [ ] **Step 3: Implement minimal code in `csi.rs`**
  In `erase_in_display(mode)`:
  - Mode 0: `cursor_row` is handled by `erase_in_line(0)` (which unlinks right), and `(cursor_row + 1)..=live_bottom` is unlinked via `screen.unlink_range(cursor_row + 1, live_bottom)`.
  - Mode 1: `live_top..cursor_row` rows are cleared of `wrapped`, and `cursor_row` gets `screen.unlink_left(cursor_row)`.
  - Mode 2 / 3: `screen.unlink_range(live_top, live_bottom)`.

- [ ] **Step 4: Verify tests pass & cross-target check**
  ```powershell
  cargo test -p noriba-terminal
  cargo check-win
  cargo check-mac
  ```

- [ ] **Step 5: Commit, push, and comment on PR**
  Commit: `fix(terminal): break wrap links on ED erase in display (#81)`
  Push: `git push origin feature/issue-81-wrapped-erase-reflow`

---

## Phase 3: QA マニフェスト登録・ドキュメント同期・最終検証

### Task 5: QA マニフェスト VT-025 登録と全テスト検証

**Files:**
- Modify: `docs/qa/terminal-vt.toml`
- Modify: `.agents/rules/invariants.md`

- [ ] **Step 1: Register VT-025 item in `docs/qa/terminal-vt.toml`**
  ```toml
  [[item]]
  id = "VT-025"
  title = "Erase sequences (EL, ED, ECH) and DCH break soft-wrap links when erasing edge cells, preventing faulty row concatenation during widening reflow and bounding line selection"
  introduced = "v0.5.38"
  os = ["windows", "macos"]
  kind = "auto"
  tests = [
    "noriba-terminal[lib]::terminal::tests::wrap::vt_el_mode2_clears_wrapped_and_prevents_widening_join",
    "noriba-terminal[lib]::terminal::tests::wrap::vt_el_mode0_clears_link_to_row_below",
    "noriba-terminal[lib]::terminal::tests::wrap::vt_el_mode1_clears_link_from_row_above",
    "noriba-terminal[lib]::terminal::tests::wrap::vt_ech_at_col0_unlinks_left",
    "noriba-terminal[lib]::terminal::tests::wrap::vt_ech_reaching_cols_unlinks_right",
    "noriba-terminal[lib]::terminal::tests::wrap::vt_ech_mid_line_retains_wrap_links",
    "noriba-terminal[lib]::terminal::tests::wrap::vt_dch_unlinks_right",
    "noriba-terminal[lib]::terminal::tests::wrap::vt_ed_mode2_clears_all_wrapped_in_viewport",
    "noriba-terminal[lib]::terminal::tests::wrap::vt_ed_mode0_unlinks_from_cursor_through_bottom",
    "noriba-terminal[lib]::terminal::tests::wrap::vt_ed_mode1_unlinks_top_through_cursor",
  ]
  ```

- [ ] **Step 2: Update invariant rules in `.agents/rules/invariants.md`**
  Under Terminal/VT invariants, document the Edge-Cell Invariant for soft-wrap link preservation during erase operations.

- [ ] **Step 3: Run QA manifest lint and workspace tests**
  ```powershell
  cargo xtask qa lint
  cargo test --workspace
  cargo check-win
  cargo check-mac
  ```

- [ ] **Step 4: Commit, push, and comment on PR**
  Commit: `docs(qa): register VT-025 for erase soft-wrap link integrity (#81)`
  Push: `git push origin feature/issue-81-wrapped-erase-reflow`
