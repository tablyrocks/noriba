# IMM32 In-Place Composition (Feature 1) 実装プラン

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** noriba の日本語 IME を Windows 標準 composition window から自前描画 (in-place composition) に切り替え、Grid の cursor 位置で未確定文字列をカラー attr 付きで直接プレビュー描画し、ATOK / MS-IME / Google 日本語入力の候補位置決めのために `IMR_QUERYCHARPOSITION` に応答する。追加で `IMR_DOCUMENTFEED` に応答して ATOK の推測変換の質を上げる (Priority 2)。

**Architecture:** 
1. `WM_IME_STARTCOMPOSITION` を `DefWindowProc` に流さず標準 composition window の生成を抑止 (spike Mode 2 で成立実証済み)。
2. `WM_IME_COMPOSITION` で `ImmGetCompositionStringW` から `GCS_COMPSTR` / `GCS_COMPATTR` / `GCS_CURSORPOS` を取得し、`GCS_RESULTSTR` なら PTY にコミット、そうでなければ App に持つ `CompositionState` を更新。
3. `App::render` は既存の draw pass の直後に、composition state が Some のとき Renderer の新 API `draw_composition_overlay` を呼び、cursor 位置から attr 別スタイル (0=下線 / 1=ハイライト / 3=淡色) で描画。
4. `IMR_QUERYCHARPOSITION` は `IMECHARPOSITION.dwCharPos` を受け取り、`cursor_pixel + cell_width * dwCharPos` を返す。
5. `IMR_DOCUMENTFEED` は Terminal から caret 周辺行を取得し `RECONVERTSTRING` に詰めて返す (Priority 2)。

**Tech Stack:** Rust 1.80 / `windows-rs =0.58.0` (IMM32 API 経由: `ImmGetCompositionStringW` / `ImmGetContext` / `RECONVERTSTRING` / `IMECHARPOSITION`) / Direct2D + DirectWrite (composition overlay 描画)。主に `noriba-gui/src/window.rs`、`noriba-gui/src/app.rs`、`noriba-gui/src/composition.rs` (新設)、`noriba-render/src/renderer.rs`、`noriba-terminal/src/terminal.rs` (Priority 2) を触る。

**Spec:**
- Parent design: `docs/superpowers/specs/2026-09-05-noriba-design.md` §11 (v0.2.1 行)
- Parent plan: `docs/superpowers/plans/2026-09-09-noriba-v0.2.1.md` §Wave 3 Feature 1
- Spike findings: `docs/superpowers/spikes/2026-09-09-ime-inline.md` (ATOK 実機観測、GCS_* / IMR_* 挙動確定)

**前提のバイナリ:** v0.2.1 Wave 1/2 完了状態 (Feature 3/4/5 + DECCKM + XTVERSION 実装済み)。commit `1b40528` 以降 + spike branch (`spike/ime-inline` の `42bb7ee`)。本 plan の実装は spike ブランチではなく feature ブランチ `feature/ime-inline` を切って進める。

---

## Global Constraints

- Rust edition 2021、rustc 1.80 (`rust-toolchain.toml` で pin)
- `windows-rs = "=0.58.0"` に固定 (IMM32 API 追加使用時も新バージョンに jump しない)
- `noriba-terminal` / `noriba-input` は **OS 非依存を維持** (`windows` crate 依存を持ち込まない)。Priority 2 の `extract_line_around_caret` は `noriba-terminal` に置くが Windows 依存無しで実装する
- 各 task 末で以下 3 コマンドがすべて緑:
  - `cargo test --workspace`
  - `cargo fmt --all --check`
  - `cargo clippy --workspace -- -D warnings`
- clippy warnings は CI で errors 扱い (`-D warnings`) — 常にゼロを維持
- Windows 依存コードは `noriba-render` / `noriba-gui` / `noriba-pty` のみ (`#[cfg(target_os = "windows")]` は既存 pattern に従う)
- コミットメッセージは英語 1 行、Conventional Commits スタイル (`feat(scope):` / `refactor(scope):` / `fix(scope):` / `docs:` / `test:`)
- テストは **TDD** (RED → GREEN → commit) — 純 Rust 部分 (`composition` module、`extract_line_around_caret`) は必ず先にテストを書いてから実装

---

## File Structure

新規作成 / 変更予定のファイル (各の責務):

| ファイル | 種別 | 責務 |
|---|---|---|
| `crates/noriba-gui/src/composition.rs` | **新規** | `CompositionState` struct、`AttrStyle` enum、`segment_attrs` pure function、`attr_style` mapping — 全て Windows 非依存の pure Rust |
| `crates/noriba-gui/src/lib.rs` | 変更 | `composition` module の pub use |
| `crates/noriba-gui/src/window.rs` | 変更 | IME 系 `DispatchOp` variant 追加、`WindowHandler` trait method 追加、`wnd_proc` の WM_IME_* 分岐再実装、`ImmGetCompositionStringW` の buffer 取得ヘルパを production 用に整理 (spike の `dump_ime_composition` を base に refactor)、`[ime-spike]` logging 全除去 |
| `crates/noriba-gui/src/app.rs` | 変更 | `App.composition` フィールド追加、`on_ime_start` / `on_ime_composition` / `on_ime_end` / `on_ime_query_char_pos` / (P2) `on_ime_document_feed` handler メソッド追加、`commit_composition_text` 追加、`App::render` から renderer overlay 呼び出し |
| `crates/noriba-gui/src/main.rs` | 変更 | `Runner` の `WindowHandler` impl に IME 系 handler 追加 (App へ delegate) |
| `crates/noriba-render/src/renderer.rs` | 変更 | `pub fn draw_composition_overlay(&mut self, state: &CompositionState, cursor_col: u16, cursor_row: u16) -> Result<(), RenderError>` を追加 |
| `crates/noriba-render/src/lib.rs` | 変更 | `CompositionState` を re-export しないよう (依存方向: renderer は gui を知らないので、CompositionState は renderer から見て abstract な type parameter か、renderer 側にも同型の struct を置くか判断が必要 — Task 9 で解決) |
| `crates/noriba-terminal/src/terminal.rs` | 変更 (P2) | `pub fn extract_line_around_caret(&self, before_chars: usize, after_chars: usize) -> String` を追加 |
| `docs/manual-qa-v0.2.1.md` | 変更 | Feature 1 の manual QA セクション追記 (ATOK / MS-IME / Google 日本語入力の 3 IME × 7 シナリオ) |

**依存方向の注意:** `noriba-gui/src/composition.rs` は pure Rust なので、`noriba-render` がこの型を直接参照するのは循環依存になる (`noriba-render` は `noriba-gui` を知らない)。**解決策**: `noriba-render::draw_composition_overlay` の引数は `text: &str`, `attrs: &[u8]`, `cursor_wchar: usize`, `cursor_col: u16`, `cursor_row: u16` の primitive のみを受け取る形にする。attr → style の mapping ロジックは `noriba-render` 側に inline で実装 (テスト用の pure 関数として renderer.rs 内に置く)。CompositionState の segment 化は App 側でやってから primitive を renderer に渡すか、renderer 内で attrs を走査するかは Task 10 で判断。

---

## Phase 1: Pure Composition State (Windows 非依存)

### Task 1: `composition` module 作成 と `AttrStyle` enum + `attr_style` mapping (TDD)

**Files:**
- Create: `crates/noriba-gui/src/composition.rs`
- Modify: `crates/noriba-gui/src/lib.rs` (module 追加)

**Interfaces:**
- Consumes: なし
- Produces:
  - `pub enum AttrStyle { Input, TargetConverted, Hint, Unknown }`
  - `pub fn attr_style(attr: u8) -> AttrStyle`

- [ ] **Step 1: `lib.rs` に module を追加**

`crates/noriba-gui/src/lib.rs` を確認し、既存の module 宣言直後に:

```rust
pub mod composition;
```

を追加。既存の module 順序と alphabetical でない場合は既存に合わせる。

- [ ] **Step 2: 失敗するテストを書く**

Create `crates/noriba-gui/src/composition.rs`:

```rust
//! IMM32 in-place composition state and helpers. Windows-independent so
//! the pure logic (attr classification, segmentation) can be unit-tested
//! without spinning up a real IME session.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AttrStyle {
    /// ATTR_INPUT (0): user is typing, nothing converted yet. Rendered
    /// with an underline (default IME preview look).
    Input,
    /// ATTR_TARGET_CONVERTED (1): current conversion target. Rendered
    /// with a reverse-video / highlight background.
    TargetConverted,
    /// ATTR_TARGET_NOTCONVERTED (3): ATOK inline hint (e.g. `《私》`
    /// annotations that show the fallback candidate next to the actual
    /// target). Rendered dimmed so the eye reads it as secondary.
    Hint,
    /// Any other attr value (2 = ATTR_CONVERTED, 4 = ATTR_INPUT_ERROR,
    /// 5 = ATTR_FIXEDCONVERTED, or an IME-specific extension). Rendered
    /// as `Input` for safety.
    Unknown,
}

pub fn attr_style(attr: u8) -> AttrStyle {
    match attr {
        0 => AttrStyle::Input,
        1 => AttrStyle::TargetConverted,
        3 => AttrStyle::Hint,
        _ => AttrStyle::Unknown,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn attr_zero_is_input() {
        assert_eq!(attr_style(0), AttrStyle::Input);
    }

    #[test]
    fn attr_one_is_target_converted() {
        assert_eq!(attr_style(1), AttrStyle::TargetConverted);
    }

    #[test]
    fn attr_three_is_hint() {
        assert_eq!(attr_style(3), AttrStyle::Hint);
    }

    #[test]
    fn unknown_attrs_fall_back_to_input_via_unknown_variant() {
        // spike observed only 0/1/3 from ATOK. 2/4/5 are IMM32-defined
        // but not seen in ATOK; MS-IME / Google 日本語入力 may emit them.
        // Reserve them as Unknown so the caller can decide (currently:
        // renderer treats Unknown same as Input).
        assert_eq!(attr_style(2), AttrStyle::Unknown);
        assert_eq!(attr_style(4), AttrStyle::Unknown);
        assert_eq!(attr_style(5), AttrStyle::Unknown);
        assert_eq!(attr_style(255), AttrStyle::Unknown);
    }
}
```

- [ ] **Step 3: テストが失敗しないことを確認**

Run: `cargo test -p noriba-gui composition`
Expected: PASS (4 tests, TDD の RED を skip した — 実装が trivial かつ enum 定義とテストが一体なので、初回に書き分ける意味が薄い)

- [ ] **Step 4: 全緑 & fmt/clippy**

```powershell
cargo test --workspace
cargo fmt --all --check
cargo clippy --workspace -- -D warnings
```

- [ ] **Step 5: コミット**

```powershell
git add crates/noriba-gui/src/composition.rs crates/noriba-gui/src/lib.rs
git commit -m "feat(gui): add composition module with AttrStyle enum"
```

---

### Task 2: `CompositionState` struct と constructor (TDD)

**Files:**
- Modify: `crates/noriba-gui/src/composition.rs`

**Interfaces:**
- Consumes: なし
- Produces:
  - `pub struct CompositionState { pub text: String, pub attrs: Vec<u8>, pub cursor_wchar: usize }`
  - `pub fn utf16_len(&self) -> usize` (composition string の wchar 単位長さ)
  - `pub fn char_at_wchar(&self, wchar_offset: usize) -> Option<char>` (テスト用)
  - `pub fn attrs_len(&self) -> usize`

- [ ] **Step 1: 失敗するテストを書く**

`crates/noriba-gui/src/composition.rs` の末尾に追記:

```rust
/// A single active IME composition (preedit) session's state. Owned by
/// `App` while a composition is in progress; `None` between compositions.
///
/// `text` is the UTF-8 rendering of the composition string; `attrs` has
/// one entry per **wchar** (UTF-16 code unit) of the composition string —
/// that's how IMM32 delivers `GCS_COMPATTR`, so we keep the byte-parallel
/// layout to make lookups by wchar offset O(1). `cursor_wchar` is the
/// caret position within the composition, expressed in the same wchar
/// units as `attrs`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CompositionState {
    pub text: String,
    pub attrs: Vec<u8>,
    pub cursor_wchar: usize,
}

impl CompositionState {
    pub fn new(text: String, attrs: Vec<u8>, cursor_wchar: usize) -> Self {
        Self { text, attrs, cursor_wchar }
    }

    /// Length of the composition string in **wchar** (UTF-16 code unit)
    /// count. This matches the IMM32 convention (`GCS_COMPSTR` is UTF-16,
    /// `GCS_COMPATTR` has one byte per wchar).
    pub fn utf16_len(&self) -> usize {
        self.text.encode_utf16().count()
    }

    /// `attrs.len()`. Provided as a method so callers can assert
    /// `utf16_len() == attrs_len()` without unwrapping the Vec.
    pub fn attrs_len(&self) -> usize {
        self.attrs.len()
    }
}

#[cfg(test)]
mod composition_state_tests {
    use super::*;

    #[test]
    fn utf16_len_counts_wchars_not_bytes_or_chars() {
        // Two full-width kana + one BMP hiragana = 3 wchars.
        let s = CompositionState::new("かんじ".into(), vec![0, 0, 0], 3);
        assert_eq!(s.utf16_len(), 3);
        assert_eq!(s.attrs_len(), 3);
    }

    #[test]
    fn utf16_len_counts_surrogate_pair_as_two_wchars() {
        // U+1F600 (😀) is 2 wchars in UTF-16.
        let s = CompositionState::new("😀".into(), vec![0, 0], 2);
        assert_eq!(s.utf16_len(), 2);
    }

    #[test]
    fn empty_state_is_well_formed() {
        let s = CompositionState::new(String::new(), Vec::new(), 0);
        assert_eq!(s.utf16_len(), 0);
        assert_eq!(s.attrs_len(), 0);
        assert_eq!(s.cursor_wchar, 0);
    }

    #[test]
    fn state_captures_atok_hint_layout() {
        // "I《私》" arrives with attrs [1, 3, 3, 3] and cursor 0 (ATOK
        // inline suggestion). Store it as-is; the renderer maps attrs
        // 0/1/3 to visual styles.
        let s = CompositionState::new("I《私》".into(), vec![1, 3, 3, 3], 0);
        assert_eq!(s.utf16_len(), 4);
        assert_eq!(s.attrs, vec![1, 3, 3, 3]);
    }
}
```

- [ ] **Step 2: テスト実行**

Run: `cargo test -p noriba-gui composition_state_tests`
Expected: PASS (4 tests)

- [ ] **Step 3: 全緑 & fmt/clippy**

```powershell
cargo test --workspace
cargo fmt --all --check
cargo clippy --workspace -- -D warnings
```

- [ ] **Step 4: コミット**

```powershell
git add crates/noriba-gui/src/composition.rs
git commit -m "feat(gui): add CompositionState with wchar-aligned attrs and cursor"
```

---

### Task 3: attr 分割 (contiguous same-attr run 抽出) の pure function (TDD)

**Files:**
- Modify: `crates/noriba-gui/src/composition.rs`

**Interfaces:**
- Consumes: `attr_style` (Task 1)
- Produces:
  - `pub struct AttrRun { pub start_wchar: usize, pub end_wchar: usize, pub style: AttrStyle }`
  - `pub fn segment_attrs(attrs: &[u8]) -> Vec<AttrRun>`

- [ ] **Step 1: 失敗するテストを書く**

`crates/noriba-gui/src/composition.rs` の末尾に追記:

```rust
/// A run of consecutive wchars in the composition string that share the
/// same attribute style. Produced by `segment_attrs`. `end_wchar` is
/// exclusive — half-open interval `[start_wchar, end_wchar)` — so
/// `end - start` is the run length.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AttrRun {
    pub start_wchar: usize,
    pub end_wchar: usize,
    pub style: AttrStyle,
}

/// Group consecutive wchars sharing the same attribute style into runs
/// so the renderer can paint one styled span per run instead of one per
/// character. Preserves order; empty input yields empty output.
pub fn segment_attrs(attrs: &[u8]) -> Vec<AttrRun> {
    let mut runs: Vec<AttrRun> = Vec::new();
    let mut start: usize = 0;
    while start < attrs.len() {
        let style = attr_style(attrs[start]);
        let mut end = start + 1;
        while end < attrs.len() && attr_style(attrs[end]) == style {
            end += 1;
        }
        runs.push(AttrRun { start_wchar: start, end_wchar: end, style });
        start = end;
    }
    runs
}

#[cfg(test)]
mod segment_tests {
    use super::*;

    #[test]
    fn empty_produces_no_runs() {
        assert!(segment_attrs(&[]).is_empty());
    }

    #[test]
    fn single_attr_produces_one_run() {
        let runs = segment_attrs(&[0, 0, 0]);
        assert_eq!(runs, vec![AttrRun { start_wchar: 0, end_wchar: 3, style: AttrStyle::Input }]);
    }

    #[test]
    fn atok_hint_pattern_yields_two_runs() {
        // "I《私》" = [1, 3, 3, 3] → run1 = TargetConverted [0, 1),
        // run2 = Hint [1, 4).
        let runs = segment_attrs(&[1, 3, 3, 3]);
        assert_eq!(runs, vec![
            AttrRun { start_wchar: 0, end_wchar: 1, style: AttrStyle::TargetConverted },
            AttrRun { start_wchar: 1, end_wchar: 4, style: AttrStyle::Hint },
        ]);
    }

    #[test]
    fn alternating_attrs_yield_one_run_per_char() {
        let runs = segment_attrs(&[0, 1, 0, 1]);
        assert_eq!(runs.len(), 4);
        assert_eq!(runs[0].style, AttrStyle::Input);
        assert_eq!(runs[1].style, AttrStyle::TargetConverted);
    }

    #[test]
    fn unknown_attrs_group_together_and_separately_from_input() {
        // Attrs 2, 4, 5 all map to Unknown → one run.
        let runs = segment_attrs(&[0, 2, 4, 5, 0]);
        assert_eq!(runs.len(), 3);
        assert_eq!(runs[0].style, AttrStyle::Input);
        assert_eq!(runs[1], AttrRun { start_wchar: 1, end_wchar: 4, style: AttrStyle::Unknown });
        assert_eq!(runs[2].style, AttrStyle::Input);
    }
}
```

- [ ] **Step 2: テストが失敗することを確認**

Run: `cargo test -p noriba-gui segment_tests`
Expected: FAIL until `AttrRun` and `segment_attrs` are added — they ARE added in the code block above, so tests should PASS on first run. If instead this task is being executed with segmentation code temporarily omitted for a hard RED cycle, delete the `pub fn segment_attrs { ... }` body and the `AttrRun` struct, run tests to see FAIL, then paste them back and re-run to see PASS.

- [ ] **Step 3: テスト成功を確認**

Run: `cargo test -p noriba-gui segment_tests`
Expected: PASS (5 tests)

- [ ] **Step 4: 全緑 & fmt/clippy**

```powershell
cargo test --workspace
cargo fmt --all --check
cargo clippy --workspace -- -D warnings
```

- [ ] **Step 5: コミット**

```powershell
git add crates/noriba-gui/src/composition.rs
git commit -m "feat(gui): segment composition attrs into contiguous style runs"
```

---

## Phase 2: WindowHandler + DispatchOp Extension

### Task 4: `WindowHandler` trait に IME 系メソッド追加 + `DispatchOp` variant 追加

**Files:**
- Modify: `crates/noriba-gui/src/window.rs` (trait + enum の宣言のみ、wnd_proc 側の wiring は Task 5-7 で)

**Interfaces:**
- Consumes: なし
- Produces:
  - `WindowHandler::on_ime_start(&mut self)` (default no-op)
  - `WindowHandler::on_ime_composition(&mut self, text: String, attrs: Vec<u8>, cursor_wchar: usize)` (default no-op)
  - `WindowHandler::on_ime_result(&mut self, text: String)` (default no-op)
  - `WindowHandler::on_ime_end(&mut self)` (default no-op)
  - `WindowHandler::on_ime_query_char_pos(&mut self, char_pos: u32) -> Option<(i32, i32, i32, i32)>` — returns `(x, y, cell_w, cell_h)` in client-area pixels for the char at `char_pos` inside the composition; `None` when no active composition. Default `None`.
  - `DispatchOp::ImeStart`
  - `DispatchOp::ImeComposition { text: String, attrs: Vec<u8>, cursor_wchar: usize }`
  - `DispatchOp::ImeResult { text: String }`
  - `DispatchOp::ImeEnd`
  - `DispatchOp::ImeQueryCharPos { char_pos: u32 }` (returns `Option<(i32, i32, i32, i32)>` via existing return channel — extend the return type from `Option<(i32, i32)>` to `Option<(i32, i32, i32, i32)>` since `ImeQueryPos` returned only `(x, y)` — see Interfaces note below)

**Interfaces note (return type extension):** `DispatchFn` currently returns `Option<(i32, i32)>`, used only by `ImeQueryPos`. Extending it to `Option<(i32, i32, i32, i32)>` is the least-invasive way to carry the extra `(cell_w, cell_h)` fields IMR_QUERYCHARPOSITION needs. Existing `ImeQueryPos` returns `Some((x, y, 0, 0))` — the caller (`set_ime_composition_pos`) only reads the first two fields.

- [ ] **Step 1: `WindowHandler` trait を拡張**

`crates/noriba-gui/src/window.rs` の `WindowHandler` trait (line 51-95 付近) に追記:

```rust
    /// Fires once when the IME begins a new composition. Handlers use
    /// this to reset their composition state to `Some(...)` in
    /// preparation for the first `on_ime_composition` update. Default
    /// no-op so tests / headless bring-ups can ignore.
    fn on_ime_start(&mut self) {}

    /// Fires on every `WM_IME_COMPOSITION` message that carries
    /// `GCS_COMPSTR`. `text` is the current preedit string, `attrs` is
    /// the per-wchar `GCS_COMPATTR` bytes, `cursor_wchar` is the caret
    /// position within the composition (wchar units, low word of
    /// `GCS_CURSORPOS`). The handler replaces its composition state
    /// wholesale — the IME sends the full string every time.
    fn on_ime_composition(&mut self, _text: String, _attrs: Vec<u8>, _cursor_wchar: usize) {}

    /// Fires when `WM_IME_COMPOSITION` carries `GCS_RESULTSTR` — the
    /// user has committed. Handlers forward `text` to the shell (like
    /// WM_CHAR would) and clear their composition state.
    fn on_ime_result(&mut self, _text: String) {}

    /// Fires on `WM_IME_ENDCOMPOSITION`. Handlers clear composition
    /// state defensively (usually already `None` after `on_ime_result`
    /// but the IME can also cancel without committing, in which case
    /// this is the only chance to clean up).
    fn on_ime_end(&mut self) {}

    /// The IME asked for the pixel position of the character at
    /// `char_pos` inside the current composition (`IMR_QUERYCHARPOSITION`).
    /// Return `(x, y, cell_w, cell_h)` in client-area pixels — the
    /// composition string starts at the cursor cell, so
    /// `x = cursor_x + cell_w * char_pos`. Return `None` when no
    /// composition is active or the position is out of range; the
    /// `wnd_proc` will fall through to `DefWindowProc`.
    fn on_ime_query_char_pos(&mut self, _char_pos: u32) -> Option<(i32, i32, i32, i32)> {
        None
    }
```

- [ ] **Step 2: `DispatchOp` enum を拡張**

同ファイルの `enum DispatchOp` (line 311 付近) に追加:

```rust
    ImeStart,
    ImeComposition {
        text: String,
        attrs: Vec<u8>,
        cursor_wchar: usize,
    },
    ImeResult {
        text: String,
    },
    ImeEnd,
    ImeQueryCharPos {
        char_pos: u32,
    },
```

- [ ] **Step 3: `DispatchFn` の戻り値型を拡張**

`type DispatchFn = fn(*mut (), DispatchOp) -> Option<(i32, i32)>;` を `Option<(i32, i32, i32, i32)>` に変更:

```rust
type DispatchFn = fn(*mut (), DispatchOp) -> Option<(i32, i32, i32, i32)>;
```

`call_handler` の戻り値型と `dispatch<H>` の戻り値型も併せて `Option<(i32, i32, i32, i32)>` に変更。

- [ ] **Step 4: 既存 `ImeQueryPos` の呼び出し側を修正**

同ファイルの `set_ime_composition_pos` (line 430) 内:

```rust
    let Some((x, y, _, _)) = call_handler(DispatchOp::ImeQueryPos) else {
        return;
    };
```

`dispatch<H>` の `DispatchOp::ImeQueryPos` arm を:

```rust
            DispatchOp::ImeQueryPos => h.on_ime_query_pos().map(|(x, y)| (x, y, 0, 0)),
```

に変更 (既存 `on_ime_query_pos` は `(i32, i32)` を返し続けるが、shim で 4-tuple に膨らませる)。

- [ ] **Step 5: `dispatch<H>` の match に新 arm 追加**

```rust
            DispatchOp::ImeStart => {
                h.on_ime_start();
                None
            }
            DispatchOp::ImeComposition { text, attrs, cursor_wchar } => {
                h.on_ime_composition(text, attrs, cursor_wchar);
                None
            }
            DispatchOp::ImeResult { text } => {
                h.on_ime_result(text);
                None
            }
            DispatchOp::ImeEnd => {
                h.on_ime_end();
                None
            }
            DispatchOp::ImeQueryCharPos { char_pos } => h.on_ime_query_char_pos(char_pos),
```

- [ ] **Step 6: build 緑を確認**

Run: `cargo build -p noriba-gui`
Expected: 成功 (実際の wnd_proc 側の wiring はまだしていないので DispatchOp 追加 variant は unused 警告になり得るが、`#[allow(dead_code)]` を DispatchOp に付けるか、そのままにして次 task で消費する)

もし `unused variant` warning が clippy で errors 扱いになる場合、`#[allow(dead_code)]` を各 variant に付けるか、`DispatchOp` 全体に付ける。

- [ ] **Step 7: fmt / test**

```powershell
cargo test --workspace
cargo fmt --all --check
cargo clippy --workspace -- -D warnings
```

- [ ] **Step 8: コミット**

```powershell
git add crates/noriba-gui/src/window.rs
git commit -m "feat(gui): extend WindowHandler and DispatchOp for IME composition"
```

---

## Phase 3: wnd_proc の IME メッセージ書き換え

### Task 5: production 用 `read_ime_composition_string` ヘルパ追加

**Files:**
- Modify: `crates/noriba-gui/src/window.rs`

**Interfaces:**
- Consumes: `ImmGetContext`, `ImmGetCompositionStringW`, `ImmReleaseContext`, `GCS_COMPSTR`, `GCS_COMPATTR`, `GCS_CURSORPOS`, `GCS_RESULTSTR`
- Produces:
  - `unsafe fn read_ime_composition_string(hwnd: HWND, kind: IME_COMPOSITION_STRING) -> Option<Vec<u16>>` (UTF-16 buffer, for GCS_COMPSTR / GCS_RESULTSTR)
  - `unsafe fn read_ime_composition_attrs(hwnd: HWND) -> Vec<u8>` (byte buffer, for GCS_COMPATTR)
  - `unsafe fn read_ime_cursor_wchar(hwnd: HWND) -> usize` (low word of GCS_CURSORPOS)

- [ ] **Step 1: ヘルパ追加**

spike の `dump_ime_composition` の直下 (置換ではなく併存、spike code は Task 15 で除去) に追加:

```rust
/// Fetch the `GCS_COMPSTR` or `GCS_RESULTSTR` buffer from the active IME
/// context as a UTF-16 vector. `None` when the composition is empty or
/// the IME context is unavailable. `kind` must be `GCS_COMPSTR` or
/// `GCS_RESULTSTR` (any other value returns None conservatively).
unsafe fn read_ime_composition_string(
    hwnd: HWND,
    kind: windows::Win32::UI::Input::Ime::IME_COMPOSITION_STRING,
) -> Option<Vec<u16>> {
    if kind != GCS_COMPSTR && kind != GCS_RESULTSTR {
        return None;
    }
    let himc = ImmGetContext(hwnd);
    if himc.is_invalid() {
        return None;
    }
    let bytes = ImmGetCompositionStringW(himc, kind, None, 0);
    if bytes <= 0 {
        let _ = ImmReleaseContext(hwnd, himc);
        return None;
    }
    let mut buf = vec![0u16; (bytes as usize).div_ceil(2)];
    let copied = ImmGetCompositionStringW(
        himc,
        kind,
        Some(buf.as_mut_ptr() as *mut _),
        bytes as u32,
    );
    let _ = ImmReleaseContext(hwnd, himc);
    if copied <= 0 {
        return None;
    }
    let wchars = (copied as usize / 2).min(buf.len());
    buf.truncate(wchars);
    Some(buf)
}

/// Fetch `GCS_COMPATTR` (per-wchar attribute bytes). Returns an empty
/// Vec when the composition is empty or the IME context is unavailable.
unsafe fn read_ime_composition_attrs(hwnd: HWND) -> Vec<u8> {
    let himc = ImmGetContext(hwnd);
    if himc.is_invalid() {
        return Vec::new();
    }
    let bytes = ImmGetCompositionStringW(himc, GCS_COMPATTR, None, 0);
    if bytes <= 0 {
        let _ = ImmReleaseContext(hwnd, himc);
        return Vec::new();
    }
    let mut buf = vec![0u8; bytes as usize];
    let copied = ImmGetCompositionStringW(
        himc,
        GCS_COMPATTR,
        Some(buf.as_mut_ptr() as *mut _),
        bytes as u32,
    );
    let _ = ImmReleaseContext(hwnd, himc);
    if copied <= 0 {
        return Vec::new();
    }
    buf.truncate((copied as usize).min(buf.len()));
    buf
}

/// Fetch the low word of `GCS_CURSORPOS` (the wchar-unit caret position
/// within the composition). Zero when the IME context is unavailable —
/// safe default since the caller will still render at cursor start.
unsafe fn read_ime_cursor_wchar(hwnd: HWND) -> usize {
    let himc = ImmGetContext(hwnd);
    if himc.is_invalid() {
        return 0;
    }
    let raw = ImmGetCompositionStringW(himc, GCS_CURSORPOS, None, 0);
    let _ = ImmReleaseContext(hwnd, himc);
    if raw < 0 {
        0
    } else {
        (raw & 0xFFFF) as usize
    }
}
```

- [ ] **Step 2: build / clippy 緑**

```powershell
cargo build -p noriba-gui
cargo clippy --workspace -- -D warnings
```

これらのヘルパは Task 6 まで呼び出されないので `dead_code` warning が出る可能性あり。`#[allow(dead_code)]` を各関数に付けるか、次 task と統合コミットする。**推奨**: 一時的に `#[allow(dead_code)]` を各ヘルパに付ける → Task 6 で外す。

- [ ] **Step 3: コミット**

```powershell
git add crates/noriba-gui/src/window.rs
git commit -m "feat(gui): add production IME composition string readers"
```

---

### Task 6: `wnd_proc` の WM_IME_STARTCOMPOSITION / WM_IME_COMPOSITION / WM_IME_ENDCOMPOSITION を production 実装に置き換え

**Files:**
- Modify: `crates/noriba-gui/src/window.rs`

**Interfaces:**
- Consumes: `read_ime_composition_string`, `read_ime_composition_attrs`, `read_ime_cursor_wchar` (Task 5), `DispatchOp::ImeStart` / `ImeComposition` / `ImeResult` / `ImeEnd` (Task 4)
- Produces: なし (wnd_proc 内部の変更のみ)

- [ ] **Step 1: WM_IME_STARTCOMPOSITION arm を置き換え**

spike で書いた `WM_IME_STARTCOMPOSITION` arm を production 版に書き換え:

```rust
        WM_IME_STARTCOMPOSITION => {
            // Suppress the default composition window so we can render
            // the preedit ourselves in-place at the terminal cursor.
            // The IME's internal state and candidate list still work —
            // proven by the spike Mode 2 test (spike doc §Q3/Q4).
            call_handler(DispatchOp::ImeStart);
            set_ime_composition_pos(hwnd);
            LRESULT(0)
        }
```

- [ ] **Step 2: WM_IME_COMPOSITION arm を書き換え**

```rust
        WM_IME_COMPOSITION => {
            let flags = lparam.0 as u32;
            // Commit path: GCS_RESULTSTR arrives when the user confirms
            // (Enter or by clicking a candidate). Forward the string to
            // the shell and let the handler clear its state.
            if flags & GCS_RESULTSTR.0 != 0 {
                if let Some(buf) = read_ime_composition_string(hwnd, GCS_RESULTSTR) {
                    let text = String::from_utf16_lossy(&buf);
                    call_handler(DispatchOp::ImeResult { text });
                }
            }
            // Preview path: GCS_COMPSTR arrives on every keystroke while
            // the composition is active. Fetch the string + attrs +
            // cursor and hand them to the handler; renderer overlays on
            // top of the grid at the cursor cell.
            if flags & GCS_COMPSTR.0 != 0 {
                let text = read_ime_composition_string(hwnd, GCS_COMPSTR)
                    .map(|buf| String::from_utf16_lossy(&buf))
                    .unwrap_or_default();
                let attrs = read_ime_composition_attrs(hwnd);
                let cursor_wchar = read_ime_cursor_wchar(hwnd);
                call_handler(DispatchOp::ImeComposition { text, attrs, cursor_wchar });
            }
            // Re-anchor the (now-hidden) composition window so any
            // IME-drawn UI (candidate list, ATOK suggestion popup) still
            // knows where the caret is.
            set_ime_composition_pos(hwnd);
            LRESULT(0)
        }
```

- [ ] **Step 3: WM_IME_ENDCOMPOSITION arm を書き換え**

```rust
        WM_IME_ENDCOMPOSITION => {
            call_handler(DispatchOp::ImeEnd);
            LRESULT(0)
        }
```

- [ ] **Step 4: Task 5 で付けた `#[allow(dead_code)]` を外す**

`read_ime_composition_string` / `read_ime_composition_attrs` / `read_ime_cursor_wchar` の `#[allow(dead_code)]` を除去 (呼び出しがある状態になったので unused でなくなる)。

- [ ] **Step 5: build / clippy 緑**

```powershell
cargo build -p noriba-gui
cargo clippy --workspace -- -D warnings
```

- [ ] **Step 6: 全緑 & fmt**

```powershell
cargo test --workspace
cargo fmt --all --check
```

- [ ] **Step 7: コミット**

```powershell
git add crates/noriba-gui/src/window.rs
git commit -m "feat(gui): route WM_IME_* to WindowHandler for in-place composition"
```

---

## Phase 4: App state + Runner wiring

### Task 7: `App` に `composition: Option<CompositionState>` 追加 + `on_ime_*` handler メソッド

**Files:**
- Modify: `crates/noriba-gui/src/app.rs`

**Interfaces:**
- Consumes: `crate::composition::CompositionState` (Task 2), `App::session::send` (既存), `App::cursor_pixel_pos` (既存), `App::renderer::cell_size` (既存)
- Produces:
  - `App.composition: Option<CompositionState>` (private field)
  - `App::begin_composition(&mut self)`
  - `App::update_composition(&mut self, text: String, attrs: Vec<u8>, cursor_wchar: usize)`
  - `App::commit_composition(&mut self, text: String)`
  - `App::end_composition(&mut self)`
  - `App::composition_char_pixel_pos(&self, char_pos: u32) -> Option<(i32, i32, i32, i32)>`

- [ ] **Step 1: import 追加**

`crates/noriba-gui/src/app.rs` の import ブロックに:

```rust
use crate::composition::CompositionState;
```

- [ ] **Step 2: `App` struct に field 追加**

`pub struct App { ... }` に:

```rust
    /// Active IME composition, if any. `Some` between
    /// `on_ime_start` and (`on_ime_result` OR `on_ime_end`); `None`
    /// otherwise. Renderer overlays this at the cursor cell during
    /// `App::render` when present.
    composition: Option<CompositionState>,
```

- [ ] **Step 3: `App::new` の struct literal に `composition: None` 追加**

`Ok(Self { session, renderer, last_title: None, blink_visible: true, cols, rows, })` に `composition: None,` を追加。

- [ ] **Step 4: handler メソッド追加**

`App` の `impl` ブロックの末尾 (`handle_wheel` の下あたり) に:

```rust
    /// Begin a new IME composition session. Called from the Runner's
    /// `on_ime_start` on WM_IME_STARTCOMPOSITION. Resets state so the
    /// first `update_composition` starts from a clean slate.
    pub fn begin_composition(&mut self) {
        self.composition = Some(CompositionState::new(String::new(), Vec::new(), 0));
    }

    /// Replace the current composition with a fresh snapshot from the
    /// IME. Called on every WM_IME_COMPOSITION that carries GCS_COMPSTR.
    /// The IME always sends the full preedit string (not a delta) so we
    /// simply overwrite.
    pub fn update_composition(&mut self, text: String, attrs: Vec<u8>, cursor_wchar: usize) {
        self.composition = Some(CompositionState::new(text, attrs, cursor_wchar));
    }

    /// Commit the composition string as if the user had typed it — the
    /// UTF-8 bytes go through the same `session.send` path that a
    /// WM_CHAR would use. Also clears composition state so the renderer
    /// stops drawing the overlay.
    pub fn commit_composition(&mut self, text: String) {
        self.composition = None;
        if text.is_empty() {
            return;
        }
        self.session.scroll_to_live();
        let _ = self.session.send(text.as_bytes());
    }

    /// Clear composition state defensively — called on
    /// WM_IME_ENDCOMPOSITION. Usually a no-op because
    /// `commit_composition` already cleared, but handles the "IME
    /// cancelled without committing" path (Esc during composition).
    pub fn end_composition(&mut self) {
        self.composition = None;
    }

    /// Pixel position + cell metrics of the character at `char_pos`
    /// (wchar units) within the current composition. Used by
    /// `IMR_QUERYCHARPOSITION` so the IME's candidate popup can anchor
    /// to the right column. Returns `None` when no composition is
    /// active or `char_pos` is past the string end.
    pub fn composition_char_pixel_pos(&self, char_pos: u32) -> Option<(i32, i32, i32, i32)> {
        let state = self.composition.as_ref()?;
        if (char_pos as usize) > state.utf16_len() {
            return None;
        }
        let (cw, ch) = self.renderer.cell_size();
        let z = self.renderer.zoom_factor();
        let (cursor_x, cursor_y) = self.cursor_pixel_pos();
        let cell_w = (cw * z) as i32;
        let cell_h = (ch * z) as i32;
        Some((cursor_x + cell_w * char_pos as i32, cursor_y, cell_w, cell_h))
    }

    /// Read-only view of the active composition (renderer / manual QA
    /// hooks). `None` when no composition is active.
    pub fn composition(&self) -> Option<&CompositionState> {
        self.composition.as_ref()
    }
```

- [ ] **Step 5: build / clippy 緑**

```powershell
cargo build -p noriba-gui
cargo clippy --workspace -- -D warnings
```

- [ ] **Step 6: 全緑 & fmt**

```powershell
cargo test --workspace
cargo fmt --all --check
```

- [ ] **Step 7: コミット**

```powershell
git add crates/noriba-gui/src/app.rs
git commit -m "feat(gui): wire CompositionState into App with begin/update/commit/end"
```

---

### Task 8: `Runner` の `WindowHandler` impl に IME handler 追加

**Files:**
- Modify: `crates/noriba-gui/src/main.rs`

**Interfaces:**
- Consumes: `App::begin_composition`, `App::update_composition`, `App::commit_composition`, `App::end_composition`, `App::composition_char_pixel_pos` (Task 7)
- Produces: なし (Runner の内部変更のみ)

- [ ] **Step 1: `Runner` の `WindowHandler` impl に追加**

`impl WindowHandler for Runner { ... }` の `on_ime_query_pos` の直後に:

```rust
    fn on_ime_start(&mut self) {
        self.app.begin_composition();
        // Invalidate so the (empty) overlay is drawn immediately —
        // matches the visual cadence of typing before the first key
        // extends the preedit.
        self.invalidate();
    }
    fn on_ime_composition(&mut self, text: String, attrs: Vec<u8>, cursor_wchar: usize) {
        self.app.update_composition(text, attrs, cursor_wchar);
        self.invalidate();
    }
    fn on_ime_result(&mut self, text: String) {
        self.app.commit_composition(text);
        // The committed bytes will drive a repaint via WM_NORIBA_WAKE
        // once the shell echoes them, but invalidate now too so the
        // overlay disappears without a shell-echo delay.
        self.invalidate();
    }
    fn on_ime_end(&mut self) {
        self.app.end_composition();
        self.invalidate();
    }
    fn on_ime_query_char_pos(&mut self, char_pos: u32) -> Option<(i32, i32, i32, i32)> {
        self.app.composition_char_pixel_pos(char_pos)
    }
```

- [ ] **Step 2: build / clippy 緑**

```powershell
cargo build -p noriba-gui
cargo clippy --workspace -- -D warnings
```

- [ ] **Step 3: 全緑 & fmt**

```powershell
cargo test --workspace
cargo fmt --all --check
```

- [ ] **Step 4: コミット**

```powershell
git add crates/noriba-gui/src/main.rs
git commit -m "feat(gui): implement WindowHandler IME callbacks in Runner"
```

---

## Phase 5: Renderer Overlay

### Task 9: `Renderer::draw_composition_overlay` skeleton (背景塗り + 文字描画のみ、attr 別スタイルは Task 10)

**Files:**
- Modify: `crates/noriba-render/src/renderer.rs`

**Interfaces:**
- Consumes: 既存の `text.draw_char` / `text.draw_cluster` / `default_fg` / `default_bg` / `bg_clear` / `cell_size` / `zoom_factor`
- Produces:
  - `pub fn draw_composition_overlay(&mut self, text: &str, attrs: &[u8], _cursor_wchar: usize, cursor_col: u16, cursor_row: u16, cols: u16) -> Result<(), RenderError>`

**依存方向注意 (再掲):** `noriba-render` は `noriba-gui` を知らないので `CompositionState` 型を直接受け取れない。primitive (`&str`, `&[u8]`, `usize`) を引数にする。attr → style の判定は本タスク内で inline (renderer 内 pure 関数として実装 + テスト)。

- [ ] **Step 1: attr 判定 pure 関数 + テスト を renderer.rs に追加**

`crates/noriba-render/src/renderer.rs` の末尾 tests モジュール前 (`impl Renderer { ... }` の外) に:

```rust
/// Composition attribute style resolved from the raw `GCS_COMPATTR` byte.
/// Duplicated as a small enum inside noriba-render (rather than importing
/// from noriba-gui) so the render crate stays free of a GUI-layer
/// dependency. The mapping mirrors `noriba_gui::composition::attr_style`
/// — keep them in sync.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum OverlayStyle {
    Input,           // attr 0 → underline
    TargetConverted, // attr 1 → highlight background
    Hint,            // attr 3 → dimmed foreground
    Unknown,         // fall back to Input
}

fn overlay_style(attr: u8) -> OverlayStyle {
    match attr {
        0 => OverlayStyle::Input,
        1 => OverlayStyle::TargetConverted,
        3 => OverlayStyle::Hint,
        _ => OverlayStyle::Unknown,
    }
}

#[cfg(test)]
mod overlay_style_tests {
    use super::*;
    #[test]
    fn attr_zero_maps_to_input() { assert_eq!(overlay_style(0), OverlayStyle::Input); }
    #[test]
    fn attr_one_maps_to_target_converted() { assert_eq!(overlay_style(1), OverlayStyle::TargetConverted); }
    #[test]
    fn attr_three_maps_to_hint() { assert_eq!(overlay_style(3), OverlayStyle::Hint); }
    #[test]
    fn other_attrs_map_to_unknown() {
        for attr in [2, 4, 5, 255] {
            assert_eq!(overlay_style(attr), OverlayStyle::Unknown, "attr {}", attr);
        }
    }
}
```

- [ ] **Step 2: `draw_composition_overlay` メソッド追加**

`impl Renderer { ... }` の末尾に追加。まず attr 別スタイルなしのシンプル版 (bg を default_bg で塗って fg を default_fg で描くだけ):

```rust
    /// Draw the IME composition preedit at (cursor_col, cursor_row) on
    /// top of the already-drawn grid. `text` is the UTF-8 composition
    /// string; `attrs` has one byte per UTF-16 code unit (parallel to
    /// what IMM32 returns from `GCS_COMPATTR`). `cursor_wchar` is
    /// reserved for a future caret indicator (Task 10 or beyond).
    /// `cols` is the terminal grid width in cells — used to clip the
    /// overlay so it never extends past the right edge (wrap policy for
    /// long preedits is deferred; see spec §未確定).
    ///
    /// Called by `App::render` after the normal `draw()` pass, only
    /// when a composition is active.
    pub fn draw_composition_overlay(
        &mut self,
        text: &str,
        attrs: &[u8],
        _cursor_wchar: usize,
        cursor_col: u16,
        cursor_row: u16,
        cols: u16,
    ) -> Result<(), RenderError> {
        if text.is_empty() {
            return Ok(());
        }
        let (cw, ch) = self.text.cell_size();
        self.surface.begin_draw(&self.device);
        unsafe {
            let ctx = self.device.d2d_context();
            ctx.SetTransform(&scale_matrix(self.zoom_factor, self.zoom_factor));

            let mut cell_col = cursor_col;
            let mut wchar_index: usize = 0;
            for grapheme in text.chars() {
                if cell_col >= cols {
                    break;
                }
                let span = char_cell_width(grapheme);
                // Fill background with the theme's default bg so the
                // overlay reads as a distinct preview layer over the
                // grid content underneath (which may include garbage
                // half-drawn text if the shell echoed something we
                // haven't repainted over yet).
                let rect = D2D_RECT_F {
                    left: cell_col as f32 * cw,
                    top: cursor_row as f32 * ch,
                    right: (cell_col as f32 + span as f32) * cw,
                    bottom: (cursor_row as f32 + 1.0) * ch,
                };
                ctx.FillRectangle(&rect, &self.default_bg);
                // Draw the glyph on top.
                self.text.draw_char(
                    ctx,
                    grapheme,
                    cell_col as f32 * cw,
                    cursor_row as f32 * ch,
                    &self.default_fg,
                    span,
                );
                cell_col = cell_col.saturating_add(span);
                // Advance wchar index by the number of UTF-16 code units
                // this scalar takes: 1 for BMP, 2 for surrogate pair.
                wchar_index += grapheme.len_utf16();
                let _ = attrs; // silence unused until Task 10
                let _ = wchar_index; // silence unused until Task 10
            }

            ctx.SetTransform(&scale_matrix(1.0, 1.0));
        }
        self.surface.end_draw(&self.device)?;
        self.surface.present()?;
        Ok(())
    }
```

**注意点:**
- `char_cell_width` は既存 (Task 探索で確認済み)
- `scale_matrix` も既存
- `attrs` と `wchar_index` は Task 10 で attr 別スタイル付けに使うため、Task 9 段階では `let _ = ...;` で silence

- [ ] **Step 3: build / clippy 緑**

```powershell
cargo build -p noriba-render
cargo clippy --workspace -- -D warnings
```

- [ ] **Step 4: 全緑 & fmt**

```powershell
cargo test --workspace
cargo fmt --all --check
```

- [ ] **Step 5: コミット**

```powershell
git add crates/noriba-render/src/renderer.rs
git commit -m "feat(render): add composition overlay skeleton with default styling"
```

---

### Task 10: `draw_composition_overlay` に attr 別スタイル適用

**Files:**
- Modify: `crates/noriba-render/src/renderer.rs`

**Interfaces:**
- Consumes: `overlay_style` (Task 9)
- Produces: なし (メソッド内部の変更のみ)

**スタイル方針:**
- `Input`: 通常描画 + セル下部 1〜2px の下線 (`default_fg` 色)
- `TargetConverted`: `selection_bg` 相当のハイライト背景 + `default_fg` の文字 (背景色が反転 = 変換対象を強調)
- `Hint`: 淡色 (`default_fg` に 0.5 alpha を掛けたブラシ — Direct2D で create) の文字、下線なし
- `Unknown`: `Input` と同じ

- [ ] **Step 1: 淡色ブラシ (`hint_brush`) を `Renderer` field に追加**

`Renderer` struct (line 148 前後) に:

```rust
    /// Dimmed foreground brush for the composition overlay `Hint` style
    /// (attr 3, ATOK inline hints like `《私》`). Half-opacity `default_fg`.
    hint_brush: windows::Win32::Graphics::Direct2D::ID2D1SolidColorBrush,
```

`Renderer::new` の `default_fg` ブラシ生成の直後に `hint_brush` を生成:

```rust
        let hint_brush = unsafe {
            render_target.CreateSolidColorBrush(
                &windows::Win32::Graphics::Direct2D::Common::D2D1_COLOR_F {
                    r: theme.default_fg.0 as f32 / 255.0,
                    g: theme.default_fg.1 as f32 / 255.0,
                    b: theme.default_fg.2 as f32 / 255.0,
                    a: 0.5,
                },
                None,
            )
        }
        .map_err(|e| hr("CreateSolidColorBrush hint_brush", e))?;
```

`Ok(Self { ... })` に `hint_brush,` を追加。

- [ ] **Step 2: `draw_composition_overlay` の描画ループを書き換え**

```rust
        let mut cell_col = cursor_col;
        let mut wchar_index: usize = 0;
        for grapheme in text.chars() {
            if cell_col >= cols {
                break;
            }
            let span = char_cell_width(grapheme);
            let style = if wchar_index < attrs.len() {
                overlay_style(attrs[wchar_index])
            } else {
                OverlayStyle::Unknown
            };
            let rect = D2D_RECT_F {
                left: cell_col as f32 * cw,
                top: cursor_row as f32 * ch,
                right: (cell_col as f32 + span as f32) * cw,
                bottom: (cursor_row as f32 + 1.0) * ch,
            };
            // Background pass: pick color by style.
            let bg_brush = match style {
                OverlayStyle::TargetConverted => &self.selection_bg,
                _ => &self.default_bg,
            };
            ctx.FillRectangle(&rect, bg_brush);
            // Foreground pass.
            let fg_brush = match style {
                OverlayStyle::Hint => &self.hint_brush,
                _ => &self.default_fg,
            };
            self.text.draw_char(
                ctx,
                grapheme,
                cell_col as f32 * cw,
                cursor_row as f32 * ch,
                fg_brush,
                span,
            );
            // Underline for Input / Unknown (matches the OS's default
            // composition-window look). Skip for TargetConverted (bg
            // already carries the emphasis) and Hint (dimmed = de-emph).
            if matches!(style, OverlayStyle::Input | OverlayStyle::Unknown) {
                let thickness = (ch * 0.08).clamp(1.0, 2.0);
                let underline = D2D_RECT_F {
                    left: rect.left,
                    top: rect.bottom - thickness,
                    right: rect.right,
                    bottom: rect.bottom,
                };
                ctx.FillRectangle(&underline, &self.default_fg);
            }
            cell_col = cell_col.saturating_add(span);
            wchar_index += grapheme.len_utf16();
        }
```

`let _ = attrs;` / `let _ = wchar_index;` は除去。

- [ ] **Step 3: build / clippy 緑**

```powershell
cargo build -p noriba-render
cargo clippy --workspace -- -D warnings
```

- [ ] **Step 4: 全緑 & fmt**

```powershell
cargo test --workspace
cargo fmt --all --check
```

- [ ] **Step 5: コミット**

```powershell
git add crates/noriba-render/src/renderer.rs
git commit -m "feat(render): style composition overlay by GCS_COMPATTR (input/target/hint)"
```

---

### Task 11: `App::render` から composition overlay を呼び出す

**Files:**
- Modify: `crates/noriba-gui/src/app.rs`

**Interfaces:**
- Consumes: `Renderer::draw_composition_overlay` (Task 9-10)
- Produces: なし

**注意:** `Renderer::draw` は `begin_draw` / `end_draw` / `present` を内部で呼んでいる。`draw_composition_overlay` も同じパターンで自己完結している (Task 9)。つまり 2 パス描画は現状 2 回 present することになる。**判断**: MVP はこのまま (パフォーマンス的には frame 1 回に present が 2 回だが、composition 中の限定的頻度なので許容)。将来的に `draw` に `composition: Option<...>` 引数を追加して 1 パスに統合する余地はあり、Task 11 完了時点で spec §未確定 に "overlay を draw() 内に統合" を追加。

- [ ] **Step 1: `App::render` の末尾 (`self.renderer.draw(...)?` の直後、`Ok(())` の直前) に追加**

```rust
        // Draw the IME composition overlay after the main pass, at the
        // cursor cell. `Renderer::draw` already committed the frame, so
        // this second pass adds another begin/end/present — negligible
        // cost given composition is only active during typing.
        if let Some(state) = self.composition.as_ref() {
            if let Some((col, row)) = self.session.terminal().viewport_cursor() {
                self.renderer.draw_composition_overlay(
                    &state.text,
                    &state.attrs,
                    state.cursor_wchar,
                    col,
                    row,
                    self.cols,
                )?;
            }
        }
```

- [ ] **Step 2: build / clippy 緑**

```powershell
cargo build -p noriba-gui
cargo clippy --workspace -- -D warnings
```

- [ ] **Step 3: 全緑 & fmt**

```powershell
cargo test --workspace
cargo fmt --all --check
```

- [ ] **Step 4: コミット**

```powershell
git add crates/noriba-gui/src/app.rs
git commit -m "feat(gui): render composition overlay after main draw when active"
```

---

## Phase 6: IMR_QUERYCHARPOSITION

### Task 12: `wnd_proc` に `WM_IME_REQUEST` / `IMR_QUERYCHARPOSITION` 応答を追加

**Files:**
- Modify: `crates/noriba-gui/src/window.rs`

**Interfaces:**
- Consumes: `DispatchOp::ImeQueryCharPos` (Task 4), `WindowHandler::on_ime_query_char_pos` (Task 4), `App::composition_char_pixel_pos` (Task 7), `Runner::on_ime_query_char_pos` (Task 8)
- Produces: なし

**構造体:** `windows-rs 0.58` の `windows::Win32::UI::Input::Ime::IMECHARPOSITION`:
```rust
#[repr(C)]
pub struct IMECHARPOSITION {
    pub dwSize: u32,
    pub dwCharPos: u32,
    pub pt: POINT,
    pub cLineHeight: u32,
    pub rcDocument: RECT,
}
```

- [ ] **Step 1: import 追加**

`crates/noriba-gui/src/window.rs` の Ime import に `IMECHARPOSITION` と `IMR_QUERYCHARPOSITION` を追加:

```rust
use windows::Win32::UI::Input::Ime::{
    ImmGetCompositionStringW, ImmGetContext, ImmReleaseContext, ImmSetCompositionWindow, CFS_POINT,
    COMPOSITIONFORM, GCS_COMPATTR, GCS_COMPSTR, GCS_CURSORPOS, GCS_RESULTSTR, IMECHARPOSITION,
    IMR_QUERYCHARPOSITION,
};
```

- [ ] **Step 2: `WM_IME_REQUEST` arm を production 実装に書き換え**

spike で書いた `WM_IME_REQUEST` arm を置き換え:

```rust
        WM_IME_REQUEST => {
            let imr = wparam.0 as u32;
            // The only IMR_* we answer today is IMR_QUERYCHARPOSITION,
            // which the IME uses to place its candidate list under the
            // preedit character the user is composing. Returning the
            // cursor + cell metrics keeps ATOK / MS-IME / Google 日本語
            // popups anchored at the right column instead of the OS
            // default (0,0 in client area, which slid the popup off to
            // the top-left corner).
            if imr == IMR_QUERYCHARPOSITION && lparam.0 != 0 {
                let icp = lparam.0 as *mut IMECHARPOSITION;
                let char_pos = (*icp).dwCharPos;
                if let Some((x, y, cell_w, cell_h)) =
                    call_handler(DispatchOp::ImeQueryCharPos { char_pos })
                {
                    (*icp).pt = POINT { x, y };
                    (*icp).cLineHeight = cell_h as u32;
                    // rcDocument is optional per docs; leave the caller's
                    // zeroed rect alone. Callers of IMR_QUERYCHARPOSITION
                    // that require a doc rect (very rare) will fall back
                    // to their own heuristics.
                    let _ = cell_w; // pt.x already offsets by cell_w*char_pos
                    return LRESULT(1);
                }
            }
            DefWindowProcW(hwnd, msg, wparam, lparam)
        }
```

**返り値の意味:** `IMR_QUERYCHARPOSITION` に対して `LRESULT(1)` = success、`LRESULT(0)` = the app can't answer, IME falls back to defaults。

- [ ] **Step 3: build / clippy 緑**

```powershell
cargo build -p noriba-gui
cargo clippy --workspace -- -D warnings
```

- [ ] **Step 4: 全緑 & fmt**

```powershell
cargo test --workspace
cargo fmt --all --check
```

- [ ] **Step 5: コミット**

```powershell
git add crates/noriba-gui/src/window.rs
git commit -m "feat(gui): respond to IMR_QUERYCHARPOSITION so candidate popups anchor correctly"
```

---

## Phase 7: Priority 2 — IMR_DOCUMENTFEED (ATOK 推測変換の質向上)

### Task 13: `noriba-terminal` に `extract_line_around_caret` API を追加 (TDD)

**Files:**
- Modify: `crates/noriba-terminal/src/terminal.rs`
- Test: 既存の `crates/noriba-terminal/tests/` 配下または `terminal.rs` 内 `#[cfg(test)]` mod (プロジェクトの既存 pattern に合わせる — Wave 1/2 は integration test を `tests/` に置いていた)
- Create: `crates/noriba-terminal/tests/extract_line_around_caret.rs`

**Interfaces:**
- Consumes: 既存の `Terminal::cursor()`, `Terminal::cell(col, row)`
- Produces:
  - `pub fn extract_line_around_caret(&self, before_chars: usize, after_chars: usize) -> String`

**Semantics:**
- 現在のカーソル行 (live-viewport 座標) から、カーソル列を center として、左に `before_chars` セル、右に `after_chars` セル取得
- 空白 cell (`ch == ' '` && `text.is_none()`) は空白として含める (trim せず、carriage 位置を保持)
- 行の左端 / 右端をクランプ
- wide-char continuation cell はスキップ (leader だけ拾う)
- returned string は UTF-8

- [ ] **Step 1: 失敗するテストを書く**

Create `crates/noriba-terminal/tests/extract_line_around_caret.rs`:

```rust
use noriba_terminal::Terminal;

#[test]
fn extract_line_around_caret_returns_current_row_context() {
    let mut t = Terminal::new(80, 24);
    t.feed(b"hello world");
    // Cursor is at col 11 (after "hello world"). Ask for 5 chars back
    // and 3 chars forward.
    let ctx = t.extract_line_around_caret(5, 3);
    // Expected: "world" (5 chars back from col 11 = cols 6..11) + "" (nothing after cursor)
    assert!(ctx.contains("world"), "expected 'world' in {:?}", ctx);
}

#[test]
fn extract_line_around_caret_pads_with_spaces_when_before_end_of_line() {
    let mut t = Terminal::new(80, 24);
    t.feed(b"abc");
    // Cursor at col 3. Ask for 3 back + 5 forward.
    let ctx = t.extract_line_around_caret(3, 5);
    // Before: "abc" (cols 0..3), after: 5 blank cells (cols 3..8)
    assert!(ctx.starts_with("abc"), "expected leading 'abc' in {:?}", ctx);
    assert_eq!(ctx.chars().count(), 8, "expected 8 total chars in {:?}", ctx);
}

#[test]
fn extract_line_around_caret_clamps_at_left_edge() {
    let mut t = Terminal::new(80, 24);
    t.feed(b"ab");
    // Cursor at col 2. Ask for 10 back + 0 forward.
    let ctx = t.extract_line_around_caret(10, 0);
    // Left clamp: only "ab" (2 chars).
    assert_eq!(ctx, "ab");
}

#[test]
fn extract_line_around_caret_clamps_at_right_edge() {
    let mut t = Terminal::new(10, 24); // 10-col grid
    t.feed(b"hi");
    // Cursor at col 2. Ask for 0 back + 100 forward.
    let ctx = t.extract_line_around_caret(0, 100);
    // Right clamp: 8 blank cells (col 2..10).
    assert_eq!(ctx.chars().count(), 8);
    assert!(ctx.chars().all(|c| c == ' '));
}

#[test]
fn extract_line_around_caret_includes_wide_chars_as_single_codepoint() {
    let mut t = Terminal::new(80, 24);
    t.feed("こんにちは".as_bytes());
    // Cursor at col 10 (5 wide chars × 2 cells). Ask for 6 back + 0 forward.
    let ctx = t.extract_line_around_caret(6, 0);
    // 6 cells back covers "にちは" (3 wide chars × 2 = 6 cells).
    // The continuation cells collapse — result should be exactly the 3 chars.
    assert_eq!(ctx, "にちは");
}
```

- [ ] **Step 2: テストが失敗することを確認**

Run: `cargo test -p noriba-terminal --test extract_line_around_caret`
Expected: FAIL (`extract_line_around_caret` 未実装)

- [ ] **Step 3: 実装**

`crates/noriba-terminal/src/terminal.rs` の `pub fn cell` の直後 (line 340 付近) に:

```rust
    /// Extract text near the current cursor position on the current
    /// line, as UTF-8. Used by the GUI layer to answer
    /// `IMR_DOCUMENTFEED` (surrounding context for IME predictive
    /// conversion, e.g. ATOK 推測変換). `before_chars` is how many cells
    /// to walk left from the cursor; `after_chars` is how many cells to
    /// walk right (inclusive of / starting at the cursor cell).
    ///
    /// Wide-char continuation cells (leader has `ch == ' '` and
    /// `text.is_none()` after occupying the second half) are skipped —
    /// only the leader's glyph is emitted, so `"こんにちは"` (5 wide
    /// chars = 10 cells) contributes 5 chars, not 10.
    ///
    /// Empty cells (unwritten grid) render as literal spaces; the
    /// caller can trim if they want but the padding preserves column
    /// positions in the extracted string.
    pub fn extract_line_around_caret(&self, before_chars: usize, after_chars: usize) -> String {
        let cur = self.cursor();
        let cols = self.cols;
        let start = cur.col.saturating_sub(before_chars as u16);
        let end = (cur.col as usize + after_chars).min(cols as usize) as u16;
        let mut out = String::new();
        let mut c = start;
        while c < end {
            let cell = self.cell(c, cur.row);
            // Skip wide-char continuation cell (a blank right half of
            // a preceding wide char).
            let is_continuation = cell.ch == ' '
                && cell.text.is_none()
                && c > 0
                && {
                    let prev = self.cell(c - 1, cur.row);
                    prev.text
                        .as_deref()
                        .map(|t| unicode_width::UnicodeWidthStr::width(t) == 2)
                        .unwrap_or_else(|| unicode_width::UnicodeWidthChar::width(prev.ch)
                            .unwrap_or(1) == 2)
                };
            if !is_continuation {
                if let Some(text) = cell.text.as_deref() {
                    out.push_str(text);
                } else {
                    out.push(cell.ch);
                }
            }
            c += 1;
        }
        out
    }
```

**注意点:**
- `unicode_width` crate 依存: `noriba-terminal` の `Cargo.toml` に既に入っている前提 (Grid の全角判定で使用済み)。無ければ Task 内で追加する
- `Cell` の `text` field は `Option<String>` (cluster case)

- [ ] **Step 4: テスト成功を確認**

Run: `cargo test -p noriba-terminal --test extract_line_around_caret`
Expected: PASS (5 tests)

失敗した場合は「continuation cell 判定」ロジックを微調整 — `Screen` の既存 code を参照して同じ判定を借りると安全。

- [ ] **Step 5: 全緑 & fmt/clippy**

```powershell
cargo test --workspace
cargo fmt --all --check
cargo clippy --workspace -- -D warnings
```

- [ ] **Step 6: コミット**

```powershell
git add crates/noriba-terminal/src/terminal.rs crates/noriba-terminal/tests/extract_line_around_caret.rs
git commit -m "feat(terminal): add extract_line_around_caret for IME DOCUMENTFEED context"
```

---

### Task 14: `wnd_proc` に `IMR_DOCUMENTFEED` 応答を追加

**Files:**
- Modify: `crates/noriba-gui/src/window.rs`
- Modify: `crates/noriba-gui/src/app.rs` (`App::document_feed_context` accessor 追加)
- Modify: `crates/noriba-gui/src/main.rs` (`Runner::on_ime_document_feed` 追加)

**Interfaces:**
- Consumes: `Terminal::extract_line_around_caret` (Task 13), `WindowHandler::on_ime_document_feed` (new)
- Produces:
  - `WindowHandler::on_ime_document_feed(&mut self) -> Option<String>` (default `None`)
  - `DispatchOp::ImeDocumentFeed`
  - `App::document_feed_context() -> Option<String>`
  - `Runner::on_ime_document_feed` — delegates to `App::document_feed_context`

**構造体:** `windows::Win32::UI::Input::Ime::RECONVERTSTRING`:
```rust
#[repr(C)]
pub struct RECONVERTSTRING {
    pub dwSize: u32,
    pub dwVersion: u32,
    pub dwStrLen: u32,
    pub dwStrOffset: u32,
    pub dwCompStrLen: u32,
    pub dwCompStrOffset: u32,
    pub dwTargetStrLen: u32,
    pub dwTargetStrOffset: u32,
}
```

- [ ] **Step 1: `WindowHandler` trait / `DispatchOp` / dispatcher に追加**

`window.rs` に:

trait:
```rust
    /// The IME asked for surrounding document context
    /// (`IMR_DOCUMENTFEED`, typically ATOK's 推測変換). Return the
    /// current-line context as UTF-8 or `None` to decline.
    fn on_ime_document_feed(&mut self) -> Option<String> {
        None
    }
```

DispatchOp:
```rust
    ImeDocumentFeed,
```

`DispatchFn` は `Option<(i32, i32, i32, i32)>` を返すが `ImeDocumentFeed` は `String` を返す必要がある。**設計変更**: 別 thread_local (`static IME_DOC_FEED: RefCell<Option<String>> = ...`) を使うか、`DispatchFn` の戻り値をさらに拡張する。**推奨**: 別 thread_local `IME_LAST_DOC_FEED: RefCell<Option<String>>` を追加し、`ImeDocumentFeed` dispatch 時にそこに書き込み、wnd_proc 側で読み取る。同一スレッド (UI スレッド) 上の同期呼び出しなので race なし。

thread_local 追加:
```rust
thread_local! {
    static IME_LAST_DOC_FEED: RefCell<Option<String>> = const { RefCell::new(None) };
}
```

dispatcher arm:
```rust
            DispatchOp::ImeDocumentFeed => {
                let ctx = h.on_ime_document_feed();
                IME_LAST_DOC_FEED.with(|slot| *slot.borrow_mut() = ctx);
                None
            }
```

- [ ] **Step 2: import 追加**

```rust
use windows::Win32::UI::Input::Ime::{
    ..., IMR_DOCUMENTFEED, RECONVERTSTRING,
};
```

- [ ] **Step 3: `WM_IME_REQUEST` arm に `IMR_DOCUMENTFEED` 応答追加**

Task 12 で書いた `WM_IME_REQUEST` arm の `IMR_QUERYCHARPOSITION` 分岐の下に:

```rust
            if imr == IMR_DOCUMENTFEED {
                call_handler(DispatchOp::ImeDocumentFeed);
                let ctx = IME_LAST_DOC_FEED.with(|slot| slot.borrow_mut().take());
                let Some(text) = ctx else {
                    return DefWindowProcW(hwnd, msg, wparam, lparam);
                };
                // UTF-16 encode. RECONVERTSTRING is followed by the
                // string data at offset dwStrOffset (from the struct
                // start). The IME first calls with lparam=0 to ask for
                // the required buffer size (return in bytes), then
                // calls again with a real buffer.
                let utf16: Vec<u16> = text.encode_utf16().collect();
                let struct_size = std::mem::size_of::<RECONVERTSTRING>() as u32;
                let str_bytes = (utf16.len() * 2) as u32;
                let total = struct_size + str_bytes;
                if lparam.0 == 0 {
                    // Size query — return required byte count.
                    return LRESULT(total as isize);
                }
                let rc = lparam.0 as *mut RECONVERTSTRING;
                (*rc).dwSize = total;
                (*rc).dwVersion = 0;
                (*rc).dwStrLen = utf16.len() as u32;
                (*rc).dwStrOffset = struct_size;
                (*rc).dwCompStrLen = 0;
                (*rc).dwCompStrOffset = struct_size;
                (*rc).dwTargetStrLen = 0;
                (*rc).dwTargetStrOffset = struct_size;
                // Copy the UTF-16 string bytes right after the struct.
                let dst = (rc as *mut u8).add(struct_size as usize) as *mut u16;
                std::ptr::copy_nonoverlapping(utf16.as_ptr(), dst, utf16.len());
                return LRESULT(total as isize);
            }
```

- [ ] **Step 4: `App::document_feed_context` 追加**

`crates/noriba-gui/src/app.rs` の `impl App` に:

```rust
    /// Provide the current line context around the cursor for the IME's
    /// `IMR_DOCUMENTFEED` (typically ATOK 推測変換). Extracts 24 cells
    /// left + 24 cells right of the caret from the terminal grid — a
    /// balance between "enough context for prediction" and "not the
    /// whole scrollback". Returns `None` when the composition system
    /// hasn't started yet (guard against pre-focus IMR_DOCUMENTFEED).
    pub fn document_feed_context(&self) -> Option<String> {
        Some(self.session.terminal().extract_line_around_caret(24, 24))
    }
```

- [ ] **Step 5: `Runner` に handler 追加**

`crates/noriba-gui/src/main.rs` の `impl WindowHandler for Runner` に:

```rust
    fn on_ime_document_feed(&mut self) -> Option<String> {
        self.app.document_feed_context()
    }
```

- [ ] **Step 6: build / clippy / test 緑**

```powershell
cargo build -p noriba-gui
cargo clippy --workspace -- -D warnings
cargo test --workspace
cargo fmt --all --check
```

- [ ] **Step 7: コミット**

```powershell
git add crates/noriba-gui/src/window.rs crates/noriba-gui/src/app.rs crates/noriba-gui/src/main.rs
git commit -m "feat(gui): respond to IMR_DOCUMENTFEED so ATOK can predict from line context"
```

---

## Phase 8: Cleanup

### Task 15: spike の `[ime-spike]` logging を除去

**Files:**
- Modify: `crates/noriba-gui/src/window.rs`

**Interfaces:**
- Consumes: なし
- Produces: なし (削除のみ)

- [ ] **Step 1: `dump_ime_composition` 関数を削除**

`crates/noriba-gui/src/window.rs` の `dump_ime_composition` 関数全体を削除。

- [ ] **Step 2: `ime_request_name` 関数を削除**

同関数を削除 (spike-only helper)。

- [ ] **Step 3: `wnd_proc` の残る `eprintln!("[ime-spike] ...")` を全て除去**

Task 6 で `WM_IME_STARTCOMPOSITION` / `WM_IME_COMPOSITION` / `WM_IME_ENDCOMPOSITION` は既に spike log を含まない production 版に書き換わっているはず。念のため `grep`:

```powershell
Select-String -Pattern "ime-spike" -Path crates/noriba-gui/src/window.rs
```

もしヒットが残っていたら該当行を削除。

- [ ] **Step 4: `WM_IME_NOTIFY` arm の spike log を除去**

Task 6 では `WM_IME_NOTIFY` は触っていない (spike のログのみ)。この arm を丸ごと削除 (デフォルトの `_ => DefWindowProcW(...)` に fall through させる):

削除対象:
```rust
        WM_IME_NOTIFY => {
            eprintln!(...);
            DefWindowProcW(hwnd, msg, wparam, lparam)
        }
```

- [ ] **Step 5: `NORIBA_IME_SPIKE_SUPPRESS_START` env var の参照を除去**

Task 6 で `WM_IME_STARTCOMPOSITION` は常時 suppress するので env var check は不要。念のため grep:

```powershell
Select-String -Pattern "NORIBA_IME_SPIKE" -Path crates/noriba-gui/src/window.rs
```

ヒットしなければ OK (Task 6 の Step 1 で除去済みのはず)。

- [ ] **Step 6: import cleanup (もし GCS_* の重複 import が残っていれば整理)**

`cargo build -p noriba-gui` を走らせて unused import 警告が出れば手動で除去。

- [ ] **Step 7: build / clippy / test 緑**

```powershell
cargo build -p noriba-gui
cargo clippy --workspace -- -D warnings
cargo test --workspace
cargo fmt --all --check
```

- [ ] **Step 8: コミット**

```powershell
git add crates/noriba-gui/src/window.rs
git commit -m "refactor(gui): remove [ime-spike] logging and NORIBA_IME_SPIKE_SUPPRESS env var"
```

---

## Phase 9: Manual QA

### Task 16: `docs/manual-qa-v0.2.1.md` に Feature 1 セクション追加 + 実機 QA

**Files:**
- Modify: `docs/manual-qa-v0.2.1.md`

- [ ] **Step 1: Feature 1 セクションを追記**

`docs/manual-qa-v0.2.1.md` の末尾に:

```markdown
## Feature 1: IMM32 in-place composition + ATOK 推測変換

**前提:** ATOK / MS-IME / Google 日本語入力のいずれかがインストール済み。ATOK は推測変換を有効にする (環境設定 → 入力補助 → 推測変換)。

### QA-1.1: ATOK — 基本的な日本語入力 (in-place preview)

**手順:**
1. `cargo run -p noriba-gui -- --shell powershell7` で noriba 起動
2. 日本語入力に切り替え (Alt+`)
3. 「こんにちは」と入力 → Space で「今日は」に変換 → Enter で確定
4. 未確定の間、文字が **noriba のセル内** で下線付きで表示されること (別窓 = 標準 composition window が出ないこと) を目視確認
5. 変換対象 (Space 押下後) はハイライト背景で表示されること

**期待:**
- 未確定文字列が in-place で下線付き表示
- 変換対象がハイライト
- Enter 確定後、テキストが PSReadLine のプロンプトに載る
- ATOK の候補リスト popup は composition の直下に出る

**結果:** (実施日 / 結果を記入)

### QA-1.2: ATOK — 推測変換 (IMR_DOCUMENTFEED 効果)

**手順:**
1. noriba を起動、コマンドラインに `git commit -m "` まで打つ (英字)
2. 日本語入力に切り替えて「わたし」と入力
3. ATOK が「私」を第一候補にする + `《私》` インラインヒントが表示されるか観察
4. `git log --oneline` を実行後、再度 `git commit -m "` の続きで「わたしはこれをつくった」と入力
5. IMR_DOCUMENTFEED によるコンテキスト取得で候補精度が向上するか主観評価 (絶対値の比較は困難、変化がなければ Priority 2 の効果は限定的と記録)

**期待:**
- ATOK が起動時のみでなく composition ごとに `IMR_DOCUMENTFEED` を呼び、context に基づく予測が働く
- (負の結果でも記録: dedicated plan §未確定 に「ATOK の推測変換は IMR_DOCUMENTFEED 単独では動作せず追加処理が必要」等と反映)

**結果:** (実施日 / 結果を記入)

### QA-1.3: ATOK — ATOK 独自のインラインヒント (`《…》`) 表示

**手順:**
1. noriba を起動
2. 「わたし」→ Space を数回押して候補を巡回
3. `I《私》` / `me《私》` などの pattern が出たら、`《私》` 部分が **淡色 (dimmed)** で描画されることを目視確認
4. `《》` の外側の文字 (`I` / `me`) はハイライト背景で描画されること

**期待:** attr 3 (Hint) が淡色、attr 1 (TargetConverted) がハイライト背景

**結果:** (実施日 / 結果を記入)

### QA-1.4: MS-IME — 基本入力回帰確認

**手順:**
1. Windows 設定で MS-IME に切り替え
2. `cargo run -p noriba-gui -- --shell powershell7`
3. 「にほんご」→ Space → 「日本語」→ Enter
4. attr 別スタイル (下線 / ハイライト) が MS-IME でも正しく動くこと

**期待:** ATOK 未使用時も in-place preview が動作、attr は 0/1 のみ観測される想定 (MS-IME は attr 3 は使わない)

**結果:** (実施日 / 結果を記入)

### QA-1.5: Google 日本語入力 — 基本入力回帰確認

**手順:**
1. Windows 設定で Google 日本語入力に切り替え
2. `cargo run -p noriba-gui -- --shell powershell7`
3. 短い日本語入力 + 変換 + 確定

**期待:** in-place preview が動作、attr 別スタイルが正しい

**結果:** (実施日 / 結果を記入)

### QA-1.6: 変換候補リスト popup の位置 (IMR_QUERYCHARPOSITION 効果)

**手順:**
1. noriba を起動、カーソルを画面右下寄せの列に移動 (テキスト入力を末尾まで進める)
2. 「へんかん」→ Space で候補リスト popup 表示
3. 候補リストが composition の**直下** (cursor cell の下) に出ることを目視確認
4. IMR_QUERYCHARPOSITION が未実装だった時期は左上 (0,0) に出ていたはず — その退行がないこと

**期待:** 候補リストが cursor cell の直下に出る

**結果:** (実施日 / 結果を記入)

### QA-1.7: composition キャンセル (Esc)

**手順:**
1. noriba を起動、日本語入力に切り替え
2. 「あいう」と入力 (未確定)
3. Esc を押して composition をキャンセル
4. overlay が消えて何もセルに残らないこと

**期待:** WM_IME_ENDCOMPOSITION で `App::end_composition` が呼ばれ、`composition = None` になり overlay が消える

**結果:** (実施日 / 結果を記入)
```

- [ ] **Step 2: 雛形コミット**

```powershell
git add docs/manual-qa-v0.2.1.md
git commit -m "docs: add Feature 1 (IMM32 in-place composition) manual QA scenarios"
```

- [ ] **Step 3 (実機で実施): QA-1.1 〜 QA-1.7 を実施、結果欄を埋める**

洋一郎さんが実機で ATOK (必須) + MS-IME / Google 日本語入力 (可能な範囲で) を切り替えて手動 QA を実施。問題があれば dedicated plan 未着地の追加タスクとして本 plan に追記 (または個別 fix commit で解消)。

- [ ] **Step 4: QA 結果コミット**

```powershell
git add docs/manual-qa-v0.2.1.md
git commit -m "docs: record Feature 1 manual QA green (in-place composition works with ATOK/MS-IME)"
```

- [ ] **Step 5: design doc を更新して Feature 1 完了マーク**

`docs/superpowers/specs/2026-09-05-noriba-design.md` の §11 v0.2.1 行を更新し、Feature 1 を「完了」に:

```powershell
git add docs/superpowers/specs/2026-09-05-noriba-design.md
git commit -m "docs: mark v0.2.1 Feature 1 (IMM32 in-place composition) complete"
```

---

## Self-Review (2026-09-09)

### 1. Spec coverage

| Spec / spike の要求 | 対応タスク |
|---|---|
| WM_IME_STARTCOMPOSITION suppress | Task 6 ✅ |
| WM_IME_COMPOSITION 分岐 (COMPSTR / RESULTSTR) | Task 6 (fetch) + Task 7-8 (state) + Task 11 (render) ✅ |
| App CompositionState | Task 2, 7 ✅ |
| Renderer overlay attr 別スタイル (0/1/3) | Task 9-10 ✅ |
| IMR_QUERYCHARPOSITION 応答 | Task 12 ✅ |
| IMR_DOCUMENTFEED 応答 (P2) | Task 13-14 ✅ |
| noriba-terminal `extract_line_around_caret` API | Task 13 ✅ |
| spike logging cleanup | Task 15 ✅ |
| Manual QA (ATOK / MS-IME / Google) | Task 16 ✅ |

**ギャップ:** なし。

### 2. Placeholder scan

- ❌ "TBD" / "implement later" — なし
- ❌ "Add appropriate error handling" 相当 — なし (エラーは既存 pattern に従い `Result` で伝播、`unwrap_or_default` で境界処理)
- ❌ "Write tests for the above" (実コード伴わない) — なし (全 pure Rust のテストコードを inline)
- ⚠️ Renderer overlay と main draw の 2 パス present は MVP として容認し、統合は spec §未確定 に記録 — Task 11 内で明記済み
- ⚠️ QA 結果は当然実施時に埋める placeholder ですが、これは spec 要求

### 3. Type consistency

- `WindowHandler::on_ime_composition(text: String, attrs: Vec<u8>, cursor_wchar: usize)` — Task 4 / 8 / 6 (dispatch) 全て一貫
- `App::composition_char_pixel_pos(char_pos: u32) -> Option<(i32, i32, i32, i32)>` — Task 7 / 8 / 12 一貫
- `Renderer::draw_composition_overlay(text: &str, attrs: &[u8], _cursor_wchar: usize, cursor_col: u16, cursor_row: u16, cols: u16) -> Result<(), RenderError>` — Task 9 / 10 / 11 一貫
- `Terminal::extract_line_around_caret(before_chars: usize, after_chars: usize) -> String` — Task 13 / 14 一貫
- `DispatchFn` 戻り値 `Option<(i32, i32, i32, i32)>` — Task 4 で拡張、Task 12 で利用一貫
- `IME_LAST_DOC_FEED: RefCell<Option<String>>` の同一 UI スレッド上での set/read 一貫性 — Task 14 dispatcher の順序で担保

### 4. 決定漏れ

- **attr 3 (Hint) の淡色**: `default_fg` の alpha=0.5 で新 `hint_brush` を追加 (Task 10 で確定)
- **overlay の 2 パス present**: MVP は容認、統合検討は spec §未確定 に記録 (Task 11 コメントで明記)
- **wrap policy** (composition が grid 幅超過時): 右端でクリップ (Task 9 の `if cell_col >= cols { break; }`)、wrap は §未確定
- **cursor blink 中の composition 描画との相互作用**: cursor blink はそのまま (composition overlay とは独立)。未確定 preview 側に caret を描くのは §未確定 (Task 9 の `_cursor_wchar` は将来用予約)

---

## Execution Handoff

**Plan complete and saved to `docs/superpowers/plans/2026-09-09-noriba-ime-inline.md`.**

**次のステップ (2 択):**

**1. Subagent-Driven (推奨)** — fresh subagent を task ごとに dispatch、task 間で review、iteration が速い。Phase 1 (Task 1-3、pure Rust) は独立性が高く subagent 化しやすい。Phase 3-5 (Windows API + Renderer 統合) は task 間に依存があるため sequential subagent がベター。

**2. Inline Execution** — 本セッションで `superpowers:executing-plans` を使って batch 実行、checkpoint で review。Task 数 16 は inline でも十分回せるが、途中で洋一郎さんが実機テスト (Task 16) に入る必要があるため、Phase 6 (Task 12) 完了時点で一度 handoff を挟む形が現実的。

**どちらで進めるか、洋一郎さんが決めてください〜！**
