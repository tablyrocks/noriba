# noriba テキスト計測・中央省略 Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use `superpowers:subagent-driven-development` (recommended) or `superpowers:executing-plans` to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** gallery のテキストが矩形からはみ出す問題を根本から解消する — 幅の見積もりを DirectWrite の実測に置き換え、`Text` に中央省略を持たせ、偽ターミナルを背景まで縮める。

**Architecture:** 計測は `TextMeasure` トレイト越しに渡す。純粋なレイアウト計算 (`middle_truncate`、各 widget の `preferred_width`) はこのトレイトだけに依存し、DirectWrite を知らない — 結果としてそれらのテストは非 Windows でも走る。`FontLoader` が唯一の実装で、`IDWriteTextLayout` の実測をスタイル別 2 段ハッシュにキャッシュする。`Text::draw` は「計測関数を束ねて `middle_truncate` に渡す薄い層」になり、面白いロジックは D2D の向こう側に一切残らない。

**Tech Stack:** Rust 1.98.1 (workspace toolchain), `windows` crate `=0.62.2`, DirectWrite (`IDWriteTextLayout`) + Direct2D。`unicode-segmentation` を `noriba-gallery` に追加 (既に workspace 依存、`noriba-terminal` が使用中)。`noriba-terminal` は **削除** される (`windows-numerics` は削除しない — 下記の訂正を参照)。

**Spec:** `docs/superpowers/specs/2026-09-12-noriba-text-measurement-design.md` — 本プランは spec の §3〜§7 を実装する。

## Global Constraints

spec と CLAUDE.md からの引き写し。全タスクの要件に暗黙に含まれる。

- **Rust toolchain:** 1.98.1 (`rust-toolchain.toml`、workspace edition 2024、`resolver = "3"`)。ピンを動かさない。
- **`windows` crate:** `=0.62.2` (workspace pin)。動かさない。
- **依存の増減は本プランが明示するものだけ** — 追加は `unicode-segmentation` のみ、削除は `noriba-terminal` のみ。他は一切触らない。
- **Windows 専用コードは `#[cfg(target_os = "windows")]` でモジュール単位に隔離**。cfg されたコードからしか到達しない item / import には同じ guard が要る。無いと非 Windows ビルドで `dead_code` / `unused_imports` が `-D warnings` に引っかかる。**このマシンでは非 Windows ターゲットをコンパイルできない**ので、cfg の正しさは 4 構成 (Windows/非 Windows × `--tests` あり/なし) の推論で担保する。
- **`crates/noriba-gui/` を変更しない。** `noriba-terminal` / `noriba-input` / `noriba-pty` / `noriba-render` も同様。本プランは `crates/noriba-gallery/` と `docs/` の中で完結する。
- **全ての色は `Palette` 経由** — widget ファイルに hex リテラルを書かない。
- **全ての角丸は `Radius` 経由**、**全てのテキストは `TextStyle` + `FontLoader` 経由**。
- **widget 構造体は D2D のデバイス状態を持たない** — ブラシは draw ごとに作る。
- **`ElevationShadow` をフレーム内で bake しない。**
- **コード内コメントは英語のみ** (`CLAUDE.md` §Programming)。doc コメントは「なぜ」を短く。
- **コミットメッセージは英語 1 行**、その後に空行を置き、末尾に次のトレーラを付ける:
  `Claude-Session: https://claude.ai/code/session_015AHQWB6kHaUz9Zd1ACSPUX`
- **CI green** = 次の 4 つが全て通ること: `cargo test --workspace`、`cargo fmt --all --check`、`cargo clippy --workspace --all-targets -- -D warnings`、`cargo build --workspace`。
  ベースラインは **575 passed / 3 ignored**。ignored 3 件は `noriba-pty` の `conpty_smoke` で実コンソールが要るもの。テスト数は「N passed / M ignored」で報告する。
- **gallery を起動しない。** `cargo run -p noriba-gallery` は Win32 メッセージループのアプリで、サブエージェントのシェルから起動するとウィンドウが閉じられるまでブロックし、ピクセルも見えない。目視確認は洋一郎さんの担当 (Task 7)。

## File Structure

新規:

```
crates/noriba-gallery/src/
├── text_layout.rs                    — Task 1: TextMeasure トレイト + middle_truncate (純粋、全 target)
└── widgets/
    └── terminal_backdrop.rs          — Task 6: TerminalBackdrop (ScaledTerminalRenderer を置換)
```

変更:

- `crates/noriba-gallery/Cargo.toml` — Task 1 で `unicode-segmentation` 追加、Task 6 で `noriba-terminal` 削除
- `crates/noriba-gallery/src/lib.rs` — Task 1: `pub mod text_layout;`
- `crates/noriba-gallery/src/fonts.rs` — Task 2: `impl TextMeasure for FontLoader` + 計測キャッシュ
- `crates/noriba-gallery/src/primitives/text.rs` — Task 3: NO_WRAP + CLIP + 中央省略の適用
- `crates/noriba-gallery/src/primitives/icon.rs` — Task 3: NO_WRAP
- `crates/noriba-gallery/src/widgets/mod.rs` — Task 4: `approx_text_width` とそのテストを削除。Task 6: モジュール登録の差し替え
- `crates/noriba-gallery/src/widgets/pill_button.rs` — Task 4: `preferred_width` が計測を受け取る
- `crates/noriba-gallery/src/widgets/badge.rs` — Task 4: 同上
- `crates/noriba-gallery/src/widgets/project_node.rs` — Task 4: `badge()` が計測を受け取る
- `crates/noriba-gallery/src/widgets/main_terminal_container.rs` — Task 4: `name_pill_rect`。Task 6: 背景の差し替え
- `crates/noriba-gallery/src/widgets/preview_card.rs` — Task 6: 背景の差し替え
- `crates/noriba-gallery/src/widgets/project_header.rs` — Task 4: `shell_*` と `hit_test`。Task 5: `name_rect` を空き幅ベースに
- `crates/noriba-gallery/src/viewer/widget_sections.rs` — Task 6: showcase セクション削除。Task 7: PillButton の幅
- `docs/superpowers/specs/2026-09-11-noriba-ui-reset-design.md` — Task 7: §3.2 #9 と §3.3 の改訂
- `docs/manual-qa-v0.3.0-rc.2.md` — Task 7: 再 QA 用に更新

削除:

- `crates/noriba-gallery/src/widgets/scaled_terminal_renderer.rs` — Task 6

**変更しない:** `crates/noriba-gui/`、`noriba-terminal`、`noriba-input`、`noriba-pty`、`noriba-render`。

### タスクの依存順

```
Task 1  text_layout            — 純粋。依存なし。全 target でテストが走る
Task 2  FontLoader の実測      — Task 1 のトレイトを実装
Task 3  Text / Icon の配線     — Task 1 + 2
Task 4  呼び出し側の計測移行   — Task 1 + 2 (approx_text_width 削除まで一気に、途中で緑を保てないため不可分)
Task 5  ProjectHeader の空き幅 — Task 4
Task 6  TerminalBackdrop       — 独立 (計測に依存しない)。依存 2 つの削除もここ
Task 7  gallery + docs + 検証  — 全部
```

---
## Task 1: `text_layout` モジュール — `TextMeasure` と `middle_truncate`

### 目的

計測の抽象と中央省略のアルゴリズムを、**DirectWrite を一切知らない純粋なモジュール**として作る。
本プランで最も重要な構造判断がここにある (spec §4.2): 計測を引数で受け取ることで、
唯一の複雑なロジックが **全 target で単体テストできる**。

バグ A が 15 レビューを通過した理由は「gallery を誰も実行できなかった」ことだった。
同じ形の再発を防ぐ手段は、**面白いロジックを D2D の向こう側に置かないこと**である。

**Files:**
- Create: `crates/noriba-gallery/src/text_layout.rs`
- Modify: `crates/noriba-gallery/src/lib.rs` — `pub mod text_layout;` 追加
- Modify: `crates/noriba-gallery/Cargo.toml` — `unicode-segmentation` 追加

**Interfaces:**
- Consumes: `crate::tokens::TextStyle`、`unicode_segmentation::UnicodeSegmentation`
- Produces:
  - `pub trait TextMeasure { fn measure(&self, style: TextStyle, text: &str) -> f32; }`
  - `pub const ELLIPSIS: &str = "…";`
  - `pub fn middle_truncate(text: &str, max_w: f32, measure: impl Fn(&str) -> f32) -> String`

### Steps

- [ ] **Step 1: `Cargo.toml` に `unicode-segmentation` を足す**

Edit `crates/noriba-gallery/Cargo.toml` の `[dependencies]` に 1 行:

```toml
unicode-segmentation = { workspace = true }
```

workspace 側 (`Cargo.toml` のルート) には既に
`unicode-segmentation = "=1.11.0"` があり `noriba-terminal` が使っている。
**バージョンを書かない** — workspace のピンに従う。

- [ ] **Step 2: `text_layout.rs` を書く**

Create `crates/noriba-gallery/src/text_layout.rs`:

```rust
//! Pure text layout arithmetic — no Direct2D, no DirectWrite.
//!
//! Widgets need to know how wide a string will be before they can place
//! anything next to it. That measurement can only come from DirectWrite,
//! but everything built on top of it is ordinary arithmetic. Keeping the
//! arithmetic here, behind a trait, is what lets it be unit-tested on any
//! target — the gallery binary cannot be run by CI or by an agent, so
//! logic that hides behind D2D is logic nobody checks.

use crate::tokens::TextStyle;
use unicode_segmentation::UnicodeSegmentation;

/// The one thing layout code needs from the font stack.
///
/// A trait rather than a concrete `&FontLoader` so pure-data geometry and
/// its tests never reach DirectWrite: `FontLoader` owns COM objects and
/// cannot be constructed off-Windows, which would drag every widget's
/// geometry test behind a `cfg`.
pub trait TextMeasure {
    /// Advance width of `text` in `style`, in DIPs at 96 DPI.
    ///
    /// Infallible: a failed measurement must degrade to a slightly wrong
    /// width, never to a missing UI. Implementations log and fall back.
    fn measure(&self, style: TextStyle, text: &str) -> f32;
}

/// The character used to mark elided text. One grapheme, present in both
/// bundled families.
pub const ELLIPSIS: &str = "…";

/// Shorten `text` from the middle until it measures at most `max_w`.
///
/// Middle rather than tail because the strings this elides are terminal
/// and project names, and a terminal name carries its distinguishing part
/// at the end — `Payment Webhook (:4242)` truncated at the tail loses the
/// port that tells it apart from its neighbours.
///
/// `measure` is taken as an argument so this function has no DirectWrite
/// dependency and can be tested with a fake on any target.
pub fn middle_truncate(text: &str, max_w: f32, measure: impl Fn(&str) -> f32) -> String {
    if text.is_empty() {
        return String::new();
    }
    if measure(text) <= max_w {
        return text.to_string();
    }
    if measure(ELLIPSIS) > max_w {
        // The box cannot even hold the marker; drawing a lone ellipsis
        // wider than its rect is worse than drawing nothing.
        return String::new();
    }

    let graphemes: Vec<&str> = text.graphemes(true).collect();

    // Binary search the largest `k` (graphemes kept, split around the
    // ellipsis) that still fits. Invariant: `lo` always fits, `hi` never
    // does. `lo = 0` is the bare ellipsis, checked to fit above; `hi =
    // len` is the whole string plus an ellipsis, which is wider than the
    // whole string and so cannot fit.
    let mut lo = 0usize;
    let mut hi = graphemes.len();
    while lo + 1 < hi {
        let mid = (lo + hi) / 2;
        if measure(&compose(&graphemes, mid)) <= max_w {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    compose(&graphemes, lo)
}

/// Keep `k` graphemes, `ceil(k/2)` from the front and the rest from the
/// back, with the ellipsis between them.
fn compose(graphemes: &[&str], k: usize) -> String {
    let head = k.div_ceil(2);
    let tail = k - head;
    let mut out = String::new();
    for piece in &graphemes[..head] {
        out.push_str(piece);
    }
    out.push_str(ELLIPSIS);
    for piece in &graphemes[graphemes.len() - tail..] {
        out.push_str(piece);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// One unit per grapheme. Deliberately not character or byte based —
    /// it has to agree with what `middle_truncate` splits on.
    fn fake(text: &str) -> f32 {
        text.graphemes(true).count() as f32
    }

    #[test]
    fn text_that_fits_is_returned_unchanged() {
        let out = middle_truncate("abcdef", 6.0, fake);
        assert_eq!(out, "abcdef");
    }

    #[test]
    fn one_unit_over_drops_from_the_middle() {
        // "abcdef" is 6; at 5 the widest fit is 2 head + 2 tail + marker.
        assert_eq!(middle_truncate("abcdef", 5.0, fake), "ab…ef");
    }

    #[test]
    fn result_never_exceeds_the_budget() {
        for max_w in [1.0, 2.0, 3.0, 4.0, 5.0, 6.0, 7.0] {
            let out = middle_truncate("abcdefghij", max_w, fake);
            assert!(
                fake(&out) <= max_w,
                "max_w {max_w} produced {out:?} of width {}",
                fake(&out)
            );
        }
    }

    #[test]
    fn keeps_the_first_and_last_grapheme_when_there_is_room() {
        let out = middle_truncate("Payment Webhook (:4242)", 12.0, fake);
        assert!(out.starts_with('P'), "{out:?}");
        assert!(out.ends_with(')'), "{out:?}");
        assert!(out.contains(ELLIPSIS), "{out:?}");
    }

    #[test]
    fn a_box_narrower_than_the_marker_yields_nothing() {
        assert_eq!(middle_truncate("abcdef", 0.5, fake), "");
    }

    #[test]
    fn empty_input_yields_empty_output() {
        assert_eq!(middle_truncate("", 100.0, fake), "");
    }

    #[test]
    fn never_splits_a_grapheme_cluster() {
        // A ZWJ family emoji is a single grapheme made of several scalars.
        let input = "a👨‍👩‍👦b👩‍💻c";
        let allowed: Vec<&str> = input.graphemes(true).collect();
        for max_w in [1.0, 2.0, 3.0, 4.0, 5.0] {
            let out = middle_truncate(input, max_w, fake);
            for piece in out.graphemes(true) {
                assert!(
                    piece == ELLIPSIS || allowed.contains(&piece),
                    "max_w {max_w} produced {out:?}, which contains {piece:?} — \
                     not a grapheme of the input"
                );
            }
        }
    }

    #[test]
    fn the_ellipsis_is_a_single_grapheme() {
        // `compose` assumes this when it reasons about budgets.
        assert_eq!(ELLIPSIS.graphemes(true).count(), 1);
    }
}
```

- [ ] **Step 3: `lib.rs` に登録**

Edit `crates/noriba-gallery/src/lib.rs` — `pub mod primitives;` の並びに
アルファベット順で追加する:

```rust
pub mod fonts;
pub mod primitives;
pub mod text_layout;
pub mod tokens;
pub mod widgets;
```

- [ ] **Step 4: テストを実行**

Run: `cargo test -p noriba-gallery text_layout`
Expected: 8 tests PASS。

**この 7 本は非 Windows でも走る** — それがこのタスクの存在意義である。

- [ ] **Step 5: ビルド + test + fmt + clippy**

```powershell
cargo build -p noriba-gallery
cargo test --workspace
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
```

Expected: 全部緑。テスト数は 575 + 8 = **583 passed / 3 ignored**。

- [ ] **Step 5: コミット**

```powershell
git add crates/noriba-gallery/src/text_layout.rs `
        crates/noriba-gallery/src/lib.rs `
        crates/noriba-gallery/Cargo.toml
git commit -m "feat(gallery): add pure text_layout module with TextMeasure and middle_truncate

Claude-Session: https://claude.ai/code/session_015AHQWB6kHaUz9Zd1ACSPUX"
```

---
## Task 2: `FontLoader` に実測とキャッシュを実装する

### 目的

`TextMeasure` の唯一の実装を書く。`crates/noriba-gallery/src/fonts.rs` は
13 行目に `#![cfg(target_os = "windows")]` があり**ファイル全体が既に gate されている**ため、
追加の cfg 属性は要らない。

**Files:**
- Modify: `crates/noriba-gallery/src/fonts.rs`
- Create: `crates/noriba-gallery/tests/text_measure_smoke.rs`

**Interfaces:**
- Consumes: `crate::text_layout::TextMeasure` (Task 1)、`crate::tokens::TextStyle`
- Produces: `impl TextMeasure for FontLoader`

### 検証済み API メモ (`windows` = 0.62.2 で実コンパイル確認)

このタスクで踏みやすい罠が 3 つある。**下のコードのまま書くこと。**

- **`HSTRING::as_wide()` は 0.62.2 に存在しない。** `CreateTextLayout` の第 1 引数は
  `&[u16]` だが、`HSTRING: Deref<Target = [u16]>` なので `&wide` をそのまま渡す。
  古い記事の `.as_wide()` はコンパイルを通らない。
- **`GetMetrics` は out-param 方式**で `Result<()>` を返す。
  `let m = layout.GetMetrics()?;` は通らない。`&mut metrics` を渡す。
- **`DWRITE_TEXT_METRICS` のフィールドは camelCase のまま** (`width`,
  `widthIncludingTrailingWhitespace`)。snake_case に「直す」とビルドが壊れる。
- 計測時の折り返し抑止は `maxwidth = f32::MAX` で足りる。
  format 側の `SetWordWrapping` は不要 (それは描画側の話、Task 3)。

### Steps

- [ ] **Step 1: import とフィールドを足す**

Edit `crates/noriba-gallery/src/fonts.rs` の import 群に追加:

```rust
use crate::text_layout::TextMeasure;
use std::cell::RefCell;
use std::collections::HashMap;
use unicode_segmentation::UnicodeSegmentation;
use windows::Win32::Graphics::DirectWrite::DWRITE_TEXT_METRICS;
```

`DWRITE_TEXT_METRICS` は既存の `windows::Win32::Graphics::DirectWrite::{...}` に
アルファベット順で混ぜてよい。

`FontLoader` 構造体にフィールドを 1 つ追加する:

```rust
    /// Measured widths, keyed style-then-string.
    ///
    /// Two levels rather than a `(TextStyle, String)` key so a lookup can
    /// borrow the `&str` instead of allocating a `String` every frame.
    ///
    /// `RefCell` because every caller holds `&FontLoader`; the gallery and
    /// P3's WM_PAINT loop are both single-threaded, so there is no `Sync`
    /// requirement to satisfy.
    ///
    /// No eviction: the key space is bounded by the distinct (style, string)
    /// pairs the UI can show, which is the project count plus the terminal
    /// count plus a fixed set of labels.
    measure_cache: RefCell<HashMap<TextStyle, HashMap<String, f32>>>,
```

`FontLoader::new` の構築式に `measure_cache: RefCell::new(HashMap::new()),` を追加する。

- [ ] **Step 2: 実測とフォールバックを書く**

Append to `crates/noriba-gallery/src/fonts.rs`:

```rust
/// Width estimate used only when DirectWrite measurement fails.
///
/// Deliberately generous. In intrinsic sizing an over-estimate is a
/// slightly wide button, while an under-estimate makes a widget elide its
/// own label — which is precisely the defect this module exists to remove.
fn fallback_width(style: TextStyle, text: &str) -> f32 {
    style.size_px() * 0.75 * text.graphemes(true).count() as f32
}

impl FontLoader {
    /// Uncached measurement. Always at `dpi_scale = 1.0`: layout is done in
    /// DIPs, so measurement has to be too. When P2.5 hands DPI to Direct2D
    /// this stays correct without change.
    fn measure_uncached(&self, style: TextStyle, text: &str) -> Result<f32, FontError> {
        let format = self.text_format(style, 1.0)?;
        let wide = HSTRING::from(text);
        // `&wide` derefs to `&[u16]`; `HSTRING::as_wide()` does not exist
        // in windows 0.62.2.
        let layout = unsafe {
            self.factory
                .CreateTextLayout(&wide, &format, f32::MAX, f32::MAX)
                .map_err(|e| FontError::Directwrite(format!("CreateTextLayout: {e}")))?
        };
        // GetMetrics fills an out-parameter and returns Result<()>.
        let mut metrics = DWRITE_TEXT_METRICS::default();
        unsafe {
            layout
                .GetMetrics(&mut metrics)
                .map_err(|e| FontError::Directwrite(format!("GetMetrics: {e}")))?;
        }
        Ok(metrics.width)
    }
}

impl TextMeasure for FontLoader {
    fn measure(&self, style: TextStyle, text: &str) -> f32 {
        if text.is_empty() {
            return 0.0;
        }
        // Scoped so the shared borrow is released before the miss path can
        // take a mutable one.
        {
            let cache = self.measure_cache.borrow();
            if let Some(hit) = cache.get(&style).and_then(|by_text| by_text.get(text)) {
                return *hit;
            }
        }
        let width = self.measure_uncached(style, text).unwrap_or_else(|e| {
            tracing::warn!("text measurement failed, using a fallback estimate: {e}");
            fallback_width(style, text)
        });
        self.measure_cache
            .borrow_mut()
            .entry(style)
            .or_default()
            .insert(text.to_string(), width);
        width
    }
}
```

`self.factory` は `IDWriteFactory5` だが、COM 継承により `IDWriteFactory` の
`CreateTextLayout` が直接呼べる (既存の `text_format` が `CreateTextFormat` で
同じことをしている)。

- [ ] **Step 3: Windows 統合テストを書く**

Create `crates/noriba-gallery/tests/text_measure_smoke.rs`:

```rust
//! Windows-only smoke test for DirectWrite measurement. Mirrors the shape
//! of `noriba-render/tests/device_smoke.rs`: it needs a real device, so it
//! cannot live in the crate's pure-data unit tests.

#![cfg(target_os = "windows")]

use noriba_gallery::fonts::FontLoader;
use noriba_gallery::text_layout::TextMeasure;
use noriba_gallery::tokens::TextStyle;
use noriba_render::GraphicsDevice;

fn loader() -> FontLoader {
    let device = GraphicsDevice::new().expect("GraphicsDevice::new");
    FontLoader::new(device.dwrite_factory()).expect("FontLoader::new")
}

#[test]
fn empty_text_measures_zero() {
    let fonts = loader();
    assert_eq!(fonts.measure(TextStyle::BodyMd, ""), 0.0);
}

#[test]
fn measuring_twice_returns_the_same_width() {
    // Guards the cache: a hit must not change the answer.
    let fonts = loader();
    let first = fonts.measure(TextStyle::BodyMd, "New Project");
    let second = fonts.measure(TextStyle::BodyMd, "New Project");
    assert_eq!(first, second);
    assert!(first > 0.0);
}

#[test]
fn longer_text_is_wider() {
    let fonts = loader();
    let short = fonts.measure(TextStyle::BodyMd, "PS5");
    let long = fonts.measure(TextStyle::BodyMd, "Payment Webhook (:4242)");
    assert!(long > short, "short {short}, long {long}");
}

#[test]
fn monospace_ignores_glyph_shape_and_proportional_does_not() {
    // The property `approx_text_width` could not express, and the reason
    // this measurement layer exists.
    let fonts = loader();

    let mono_wide = fonts.measure(TextStyle::LabelMd, "MMM");
    let mono_narrow = fonts.measure(TextStyle::LabelMd, "iii");
    assert_eq!(
        mono_wide, mono_narrow,
        "JetBrains Mono must advance identically for every glyph"
    );

    let sans_wide = fonts.measure(TextStyle::BodyMd, "MMM");
    let sans_narrow = fonts.measure(TextStyle::BodyMd, "iii");
    assert!(
        sans_wide > sans_narrow,
        "Plus Jakarta Sans must not: MMM {sans_wide}, iii {sans_narrow}"
    );
}
```

- [ ] **Step 4: テストを実行**

Run: `cargo test -p noriba-gallery --test text_measure_smoke`
Expected: 4 tests PASS。

`monospace_ignores_glyph_shape_and_proportional_does_not` が落ちる場合、
バンドルフォントが正しく読めていないか計測が期待どおりでない。
**定数をいじって通そうとせず報告すること。**

- [ ] **Step 5: ビルド + test + fmt + clippy**

```powershell
cargo build -p noriba-gallery
cargo test --workspace
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
```

Expected: 全部緑。**587 passed / 3 ignored** (583 + 4)。

- [ ] **Step 5: コミット**

```powershell
git add crates/noriba-gallery/src/fonts.rs `
        crates/noriba-gallery/tests/text_measure_smoke.rs
git commit -m "feat(gallery): measure text with DirectWrite and cache the results

Claude-Session: https://claude.ai/code/session_015AHQWB6kHaUz9Zd1ACSPUX"
```

---

## Task 3: `Text` に中央省略を、`Icon` に折り返し禁止を

### 目的

バグ A を直接潰す。`Text` は折り返さず、入らなければ中央省略し、
それでも溢れたらクリップする。

**Files:**
- Modify: `crates/noriba-gallery/src/primitives/text.rs`
- Modify: `crates/noriba-gallery/src/primitives/icon.rs`

**Interfaces:**
- Consumes: `crate::text_layout::{TextMeasure, middle_truncate}` (Tasks 1/2)

### 検証済み API メモ

- `SetWordWrapping` は `Result<()>` を返す。定数は
  `windows::Win32::Graphics::DirectWrite::DWRITE_WORD_WRAPPING_NO_WRAP`。
- `D2D1_DRAW_TEXT_OPTIONS` は `BitOr` を実装済みなので
  `D2D1_DRAW_TEXT_OPTIONS_CLIP | D2D1_DRAW_TEXT_OPTIONS_ENABLE_COLOR_FONT` が
  そのまま書ける。キャストは不要。

### Steps

- [ ] **Step 1: `text.rs` の `win_impl` を書き換える**

`crates/noriba-gallery/src/primitives/text.rs` の `win_impl` の import に追加:

```rust
    use crate::text_layout::{TextMeasure, middle_truncate};
    use windows::Win32::Graphics::Direct2D::D2D1_DRAW_TEXT_OPTIONS_CLIP;
    use windows::Win32::Graphics::DirectWrite::DWRITE_WORD_WRAPPING_NO_WRAP;
```

`Text::draw` の本体を次の形にする。既存のブラシ生成とレイアウト矩形の組み立ては
そのまま残し、**format の設定・描画する文字列・DrawText のオプション**の 3 点を変える:

```rust
        pub fn draw(
            &self,
            ctx: &ID2D1DeviceContext,
            fonts: &FontLoader,
            dpi_scale: f32,
        ) -> Result<(), DrawError> {
            // Truncation compares a DIP-space measurement against a
            // DIP-space rect, so the drawn format has to be at the same
            // scale. P2 passes 1.0 everywhere; P2.5 moves DPI into Direct2D
            // and removes this parameter entirely.
            debug_assert!(
                (dpi_scale - 1.0).abs() < f32::EPSILON,
                "Text::draw measures in DIPs; a dpi_scale other than 1.0 would \
                 make truncation disagree with what is drawn (see P2.5)"
            );

            let format = fonts
                .text_format(self.style, dpi_scale)
                .map_err(|e| DrawError::D2d(format!("text_format: {e}")))?;
            // Single-line UI text never wraps: a second line would be drawn
            // outside the one-line-tall layout rect this widget reserved.
            unsafe {
                format
                    .SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP)
                    .map_err(|e| DrawError::D2d(format!("SetWordWrapping: {e}")))?;
            }

            // Elide from the middle if it does not fit. `middle_truncate`
            // takes the measurement as a closure so its logic stays testable
            // off-Windows; this is the only place the two are joined.
            let shown = middle_truncate(&self.content, self.rect.width, |candidate| {
                fonts.measure(self.style, candidate)
            });

            let rt: ID2D1RenderTarget = ctx
                .cast()
                .map_err(|e| DrawError::D2d(format!("cast ID2D1RenderTarget: {e}")))?;
            let [r, g, b, a] = self.color.to_rgba_f32(self.alpha);
            let brush = unsafe {
                rt.CreateSolidColorBrush(&D2D1_COLOR_F { r, g, b, a }, None)
                    .map_err(|e| DrawError::D2d(format!("CreateSolidColorBrush text: {e}")))?
            };
            let wide = HSTRING::from(&shown);
            let layout_rect = D2D_RECT_F {
                left: self.rect.x,
                top: self.rect.y,
                right: self.rect.right(),
                bottom: self.rect.bottom(),
            };
            unsafe {
                ctx.DrawText(
                    &wide,
                    &format,
                    &layout_rect,
                    &brush,
                    // CLIP is the backstop: truncation should already fit,
                    // but nothing may ever paint outside its own rect.
                    D2D1_DRAW_TEXT_OPTIONS_CLIP | D2D1_DRAW_TEXT_OPTIONS_ENABLE_COLOR_FONT,
                    DWRITE_MEASURING_MODE_NATURAL,
                );
            }
            Ok(())
        }
```

- [ ] **Step 2: `icon.rs` に折り返し禁止を足す**

`crates/noriba-gallery/src/primitives/icon.rs` の `win_impl` で、
既存の `SetTextAlignment` / `SetParagraphAlignment` の隣に 1 つ足す:

```rust
                format
                    .SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP)
                    .map_err(|e| DrawError::D2d(format!("SetWordWrapping: {e}")))?;
```

import に `DWRITE_WORD_WRAPPING_NO_WRAP` を追加する。
1 グリフは折り返しようがないが、クラスごと閉じておく。

- [ ] **Step 3: ビルド + test + fmt + clippy**

```powershell
cargo build -p noriba-gallery
cargo test --workspace
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
```

Expected: 全部緑、**587 passed / 3 ignored** (このタスクはテストを増やさない —
`middle_truncate` の挙動は Task 1 で、計測は Task 2 で既に検証済み)。

> **この時点で見た目が中間状態になる。** 幅の見積もりはまだ `approx_text_width` の
> ままなので、"New Project" は溢れる代わりに早めに省略される (`New … ject` のように)。
> **これは想定どおり**で、はみ出すよりは厳密に良い。Task 4 で幅が正確になると解消する。

- [ ] **Step 4: コミット**

```powershell
git add crates/noriba-gallery/src/primitives/text.rs `
        crates/noriba-gallery/src/primitives/icon.rs
git commit -m "fix(gallery): stop text wrapping out of its rect, elide from the middle instead

Claude-Session: https://claude.ai/code/session_015AHQWB6kHaUz9Zd1ACSPUX"
```

---

## Task 4: 幅の見積もりを実測に置き換える

### 目的

`approx_text_width` を削除し、intrinsic sizing を全て `TextMeasure` 経由の実測にする。
**これは不可分な 1 タスク**である — ヘルパを消すのと呼び出し側を移すのを分けると、
途中でビルドが壊れる。

**Files:**
- Modify: `crates/noriba-gallery/src/text_layout.rs` — テスト用の偽計測を追加
- Modify: `crates/noriba-gallery/src/widgets/mod.rs` — `approx_text_width` とそのテストを削除
- Modify: `crates/noriba-gallery/src/widgets/pill_button.rs`
- Modify: `crates/noriba-gallery/src/widgets/badge.rs`
- Modify: `crates/noriba-gallery/src/widgets/project_node.rs`
- Modify: `crates/noriba-gallery/src/widgets/main_terminal_container.rs`
- Modify: `crates/noriba-gallery/src/widgets/project_header.rs`
- Modify: `crates/noriba-gallery/src/viewer/widget_sections.rs` — 呼び出しの追随のみ

### Steps

- [ ] **Step 0: `middle_truncate` に単調性の事前条件を書き足す**

Task 1 のレビュー指摘。`middle_truncate` の二分探索は
「`hi = len` は収まらない」を前提に始まるが、これは
`compose(graphemes, len)` が元の文字列に grapheme を 1 つ挿入したものである以上、
**`measure` が grapheme 数に対して単調非減少である**ときにのみ成り立つ。
実際の advance 幅計測では常に真だが、どこにも書かれていない。

`middle_truncate` の doc コメントの末尾に 1 行足す:

```rust
/// Assumes `measure` is monotonic non-decreasing in the number of
/// graphemes — the search's upper bound (the whole string plus an
/// ellipsis cannot fit if the whole string did not) rests on it.
```

**`TextMeasure` トレイト側には書かない。** トレイトは任意の文字列の幅を返すだけで、
順序性はそれを消費する探索アルゴリズム固有の要求である。

- [ ] **Step 1: テスト用の偽計測を `text_layout.rs` に足す**

`crate::text_layout` の `mod tests` の**外側**に、`#[cfg(test)]` 付きで置く。
こうすると**クレート内の他モジュールのテストからも使える**。

```rust
/// A `TextMeasure` for unit tests: every grapheme is `per_grapheme` wide.
///
/// Lets widget geometry tests keep running on every target — `FontLoader`
/// owns COM objects and cannot be built off-Windows.
#[cfg(test)]
pub(crate) struct FixedAdvance {
    pub per_grapheme: f32,
}

#[cfg(test)]
impl FixedAdvance {
    pub fn new(per_grapheme: f32) -> Self {
        Self { per_grapheme }
    }
}

#[cfg(test)]
impl TextMeasure for FixedAdvance {
    fn measure(&self, _style: TextStyle, text: &str) -> f32 {
        self.per_grapheme * text.graphemes(true).count() as f32
    }
}
```

- [ ] **Step 2: 各 widget のシグネチャを移す**

いずれも `&dyn TextMeasure` を受け取る形にし、本体の `approx_text_width(style, s)` を
`m.measure(style, s)` に置き換える。`draw` からは `fonts` をそのまま渡せる
(`FontLoader` が `TextMeasure` を実装しているため)。

| ファイル | 変更前 | 変更後 |
|---|---|---|
| `pill_button.rs` | `pub fn preferred_width(&self) -> f32` | `pub fn preferred_width(&self, m: &dyn TextMeasure) -> f32` |
| `badge.rs` | `pub fn preferred_width(count: u32) -> f32` | `pub fn preferred_width(count: u32, m: &dyn TextMeasure) -> f32` |
| `project_node.rs` | `pub fn badge(&self) -> Badge` | `pub fn badge(&self, m: &dyn TextMeasure) -> Badge` |
| `main_terminal_container.rs` | `pub fn name_pill_rect(&self) -> Rect` | `pub fn name_pill_rect(&self, m: &dyn TextMeasure) -> Rect` |
| `project_header.rs` | `fn shell_group_width(&self) -> f32` | `fn shell_group_width(&self, m: &dyn TextMeasure) -> f32` |
| `project_header.rs` | `pub fn shell_button(&self, index) -> Option<PillButton>` | `pub fn shell_button(&self, index: usize, m: &dyn TextMeasure) -> Option<PillButton>` |
| `project_header.rs` | `pub fn name_rect(&self) -> Rect` | `pub fn name_rect(&self, m: &dyn TextMeasure) -> Rect` — **本体はこのタスクでは変えない**。引数を通し `approx_text_width` を `m.measure` に置き換えるだけ。空き幅ベースへの変更は Task 5 |
| `project_header.rs` | `fn action_rect(&self, slot) -> Rect` | `fn action_rect(&self, slot: usize, m: &dyn TextMeasure) -> Rect` |
| `project_header.rs` | `pub fn rename_button(&self) -> Option<IconButton>` | `pub fn rename_button(&self, m: &dyn TextMeasure) -> Option<IconButton>` |
| `project_header.rs` | `pub fn delete_button(&self) -> Option<IconButton>` | `pub fn delete_button(&self, m: &dyn TextMeasure) -> Option<IconButton>` |
| `project_header.rs` | `pub fn hit_test(&self, point) -> Option<ProjectHeaderHit>` | `pub fn hit_test(&self, point: (f32, f32), m: &dyn TextMeasure) -> Option<ProjectHeaderHit>` |

`badge.rs` の本体は次のように変える:

```rust
    /// Minimum width to fit `count`, with 8px of horizontal padding on each
    /// side. Measured rather than estimated: a badge that under-sizes its
    /// own digits would elide them.
    pub fn preferred_width(count: u32, m: &dyn TextMeasure) -> f32 {
        16.0 + m.measure(TextStyle::LabelSm, &count.to_string())
    }
```

`TextStyle` を `badge.rs` の pure-data 側の import に足す
(現在は `win_impl` 側にしかない可能性があるので確認すること)。

`pill_button.rs`:

```rust
    pub fn preferred_width(&self, m: &dyn TextMeasure) -> f32 {
        let icon = if self.leading_icon.is_some() {
            Self::LEADING_ICON_SIZE_PX + self.icon_label_gap()
        } else {
            0.0
        };
        self.horizontal_pad() * 2.0 + icon + m.measure(self.text_style, &self.label)
    }
```

`win_impl` の `draw` 内の `crate::widgets::approx_text_width(self.text_style, &self.label)` も
`fonts.measure(self.text_style, &self.label)` に置き換える。

- [ ] **Step 3: `approx_text_width` を削除する**

`crates/noriba-gallery/src/widgets/mod.rs` から次を削除する:

- `use crate::tokens::{FontFamily, TextStyle};`
- `pub(crate) fn approx_text_width(...)` 全体
- `#[cfg(test)] mod tests { ... }` 全体 (3 本とも `approx_text_width` のテスト)

削除後、`mod.rs` はモジュール宣言と re-export だけのファイルに戻る。

- [ ] **Step 4: 既存テストを偽計測に載せ替える**

`approx_text_width` を使っていた、あるいは幅に依存していたテストを
`FixedAdvance` を使う形に直す。例:

```rust
    use crate::text_layout::FixedAdvance;

    #[test]
    fn preferred_width_accounts_for_the_leading_icon() {
        let m = FixedAdvance::new(10.0);
        let plain = PillButton::new(Rect::new(0.0, 0.0, 0.0, 32.0), "PS5");
        let with_icon = plain.clone().with_leading_icon(IconName::Add);
        let delta = with_icon.preferred_width(&m) - plain.preferred_width(&m);
        assert!(
            (delta - (PillButton::LEADING_ICON_SIZE_PX + plain.icon_label_gap())).abs() < 0.01,
            "delta was {delta}"
        );
    }
```

**これらのテストは引き続き全 target で走る** — それが `&dyn TextMeasure` を
`&FontLoader` の代わりに使う理由である。

`project_header.rs` のレイアウトテストは `FixedAdvance` で幅が決まるようになるため、
期待値を計算し直すこと。`shell_probe` のラベルは `PS5` / `PS7` / `WSL` で
いずれも 3 grapheme なので、`FixedAdvance::new(w)` なら全て同じ幅 `3w` になる。

- [ ] **Step 5: 呼び出し側 (`widget_sections.rs`) を追随させる**

`ProjectHeader` / `ProjectNode` / `MainTerminalContainer` の `draw` は内部で
`self.xxx(fonts)` を呼ぶよう直す。gallery 側で直接 `preferred_width` を
呼んでいる箇所があれば `fonts` を渡す。

- [ ] **Step 6: ビルド + test + fmt + clippy**

```powershell
cargo build -p noriba-gallery
cargo test --workspace
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
```

Expected: 全部緑。`approx_text_width` のテスト 3 本が消えるので
**586 passed / 3 ignored**。

(数え直し: Task 2 の修正ラウンドが 2 本テストを足したため、Task 3 終了時点の
実測は 587 ではなく 589 だった。589 - 3 = 586。)

`grep -rn approx_text_width crates/` が**何も返さない**ことを確認すること。

- [ ] **Step 7: コミット**

```powershell
git add crates/noriba-gallery/src/text_layout.rs `
        crates/noriba-gallery/src/widgets/ `
        crates/noriba-gallery/src/viewer/widget_sections.rs
git commit -m "refactor(gallery): replace width estimates with measured text throughout

Claude-Session: https://claude.ai/code/session_015AHQWB6kHaUz9Zd1ACSPUX"
```

---
## Task 5: `ProjectHeader::name_rect` を空き幅ベースにする

### 目的

幅モデル (spec §2) の徹底。プロジェクト名の幅を**内容ではなく空き幅**から決める。
名前が長ければ中央省略され、rename / delete が shell pill に押し込まれなくなる。

これは P2 の最終レビューが **M6** として挙げた欠陥の構造的な解消でもある。

**Files:**
- Modify: `crates/noriba-gallery/src/widgets/project_header.rs`

### Steps

- [ ] **Step 1: 失敗するテストを先に書く**

`project_header.rs` の `mod tests` に追加:

```rust
    #[test]
    fn a_long_name_never_pushes_the_actions_into_the_shell_group() {
        let m = FixedAdvance::new(10.0);
        let h = ProjectHeader::new(
            Rect::new(0.0, 0.0, 900.0, ProjectHeader::HEIGHT_PX),
            "an absurdly long project name that cannot possibly fit in the bar",
        );
        let delete = h.delete_button(&m).expect("non-default project has delete");
        let leftmost_shell = h.shell_button(0, &m).expect("PS5").rect;
        assert!(
            delete.rect.right() <= leftmost_shell.x,
            "delete ends at {} but the shell group starts at {}",
            delete.rect.right(),
            leftmost_shell.x
        );
    }

    #[test]
    fn a_short_name_is_not_padded_out_to_the_available_space() {
        let m = FixedAdvance::new(10.0);
        let h = ProjectHeader::new(Rect::new(0.0, 0.0, 900.0, ProjectHeader::HEIGHT_PX), "ab");
        // 2 graphemes at 10.0 each.
        assert!((h.name_rect(&m).width - 20.0).abs() < 0.01);
    }
```

- [ ] **Step 2: テストが落ちることを確認**

Run: `cargo test -p noriba-gallery project_header`
Expected: `a_long_name_never_pushes_the_actions_into_the_shell_group` が **FAIL**。
現在の `name_rect` は内容幅をそのまま返すため、アクションが右へ流れる。

- [ ] **Step 3: `name_rect` を書き換える**

```rust
    /// The name takes whatever is left between the left inset and the shell
    /// pill group, minus the action buttons that sit after it. Content never
    /// widens this widget — a terminal or project name arrives from the user
    /// (spec §1.2: OSC 0/2) and has no length bound, so letting it size the
    /// box would let one long name push the shell buttons off screen.
    pub fn name_rect(&self, m: &dyn TextMeasure) -> Rect {
        let lh = Self::NAME_STYLE.line_height_px();
        let left = self.rect.x + Self::PAD_X;
        let actions = if self.is_default {
            0.0
        } else {
            (IconButtonSize::Sm.dim_px() + Self::GAP_PX) * 2.0
        };
        let shell_left = self.rect.right() - Self::PAD_X - self.shell_group_width(m);
        let available = (shell_left - Self::GAP_PX - actions - left).max(0.0);
        let natural = m.measure(Self::NAME_STYLE, &self.project_name);
        Rect::new(
            left,
            self.rect.y + (self.rect.height - lh) / 2.0,
            natural.min(available),
            lh,
        )
    }
```

`Text` が中央省略するので (Task 3)、`natural > available` のとき名前は
`NextGen E-… merce` のように切られ、アクションは境界に収まる。

- [ ] **Step 4: テストが通ることを確認**

Run: `cargo test -p noriba-gallery project_header`
Expected: 全て PASS (既存 8 本 + 新規 2 本)。

既存の `non_default_project_shows_rename_then_delete_after_the_name` は
`FixedAdvance` の下でも成立するはずだが、落ちたら**期待値を計算し直す**こと。
`name_rect` の意味が変わったので、テストが古い前提を持っている可能性がある。

- [ ] **Step 5: ビルド + test + fmt + clippy**

Expected: 全部緑、**588 passed / 3 ignored** (586 + 2)。

その後 controller が `is_default` 分岐の幅を固定するテストを 1 本追加したので、
Task 6 が始まる時点の実測ベースラインは **589 passed / 3 ignored**。

- [ ] **Step 5: コミット**

```powershell
git add crates/noriba-gallery/src/widgets/project_header.rs
git commit -m "fix(gallery): bound the project name by available space, not by its content

Claude-Session: https://claude.ai/code/session_015AHQWB6kHaUz9Zd1ACSPUX"
```

---

## Task 6: `ScaledTerminalRenderer` を `TerminalBackdrop` に置き換える

### 目的

345 行の劣化した複製を、正直な背景 (約 60 行) に縮める。
`CELL_W_PX = 7.8` が消えることで**ターミナル本文の行重なりが原因ごと無くなる**。
セル描画ループも `SetTransform` も持たなくなるため、Task 9 で足した依存 2 つが戻る。

背景の役割は `PreviewCard` / `MainTerminalContainer` の**枠を評価すること**であり、
中身の忠実さではない。忠実な描画は P2.5 で本物のレンダラーが担う (spec §7.1)。

**Files:**
- Create: `crates/noriba-gallery/src/widgets/terminal_backdrop.rs`
- Delete: `crates/noriba-gallery/src/widgets/scaled_terminal_renderer.rs`
- Modify: `crates/noriba-gallery/src/widgets/mod.rs`
- Modify: `crates/noriba-gallery/src/widgets/preview_card.rs`
- Modify: `crates/noriba-gallery/src/widgets/main_terminal_container.rs`
- Modify: `crates/noriba-gallery/src/viewer/widget_sections.rs`
- Modify: `crates/noriba-gallery/Cargo.toml`

### Steps

- [ ] **Step 1: `terminal_backdrop.rs` を書く**

```rust
//! A dark, terminal-looking backdrop for the preview and main terminal
//! cards (spec §5).
//!
//! Not a renderer. Its only job is to give the card chrome — header strip,
//! close button, accent bar, border, glow — something to be judged
//! against. Real grid rendering belongs to `noriba-render`, which cannot
//! be nested inside another frame until P2.5 splits frame ownership out of
//! it; the previous attempt at reimplementing the cell loop here produced
//! a worse renderer and a hardcoded cell width that overlapped its own
//! lines.

use crate::primitives::Rect;
use crate::tokens::TextStyle;

/// Which palette colour a sample line is drawn in. Three tones is enough
/// to read as terminal output without pretending to be SGR support.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BackdropTone {
    Body,
    Mint,
    Sky,
}

/// Canned output.
///
/// Every line is kept to 22 graphemes or fewer so it fits the NARROWEST
/// consumer without eliding. The standalone `PreviewCard` in the gallery
/// is 180px wide, leaving 164px inside the padding; at `LabelSm` (11px
/// JetBrains Mono, 6.6px advance) that is ~24 characters. `Text` elides
/// from the middle now, and a mid-string ellipsis in terminal output
/// would read as a rendering fault rather than as design.
///
/// The focused terminal is far wider and will show these short lines with
/// room to spare — which is what real log output looks like anyway.
const SAMPLE: &[(&str, BackdropTone)] = &[
    ("$ pnpm dev", BackdropTone::Body),
    ("ready on :3000", BackdropTone::Mint),
    ("env loaded .env.local", BackdropTone::Body),
    ("compiled in 412ms", BackdropTone::Body),
    ("GET /api/v1/cart 200", BackdropTone::Sky),
    ("GET /api/session 200", BackdropTone::Sky),
    ("compiled /checkout", BackdropTone::Body),
    ("fast refresh enabled", BackdropTone::Body),
];

#[derive(Debug, Clone, Copy)]
pub struct TerminalBackdrop {
    pub rect: Rect,
    /// Size is chosen by style, not by a transform. `LabelSm` for a preview
    /// card, `CodeBody` for the focused terminal — no `SetTransform`
    /// anywhere, so nothing can collide with a future global DPI transform.
    pub style: TextStyle,
}

impl TerminalBackdrop {
    pub const PAD_PX: f32 = 8.0;

    pub fn new(rect: Rect, style: TextStyle) -> Self {
        Self { rect, style }
    }

    /// How many sample lines fit, capped by how many exist.
    pub fn visible_lines(&self) -> usize {
        let usable = (self.rect.height - Self::PAD_PX * 2.0).max(0.0);
        let per_line = self.style.line_height_px().max(1.0);
        ((usable / per_line).floor() as usize).min(SAMPLE.len())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_taller_backdrop_shows_at_least_as_many_lines() {
        let short = TerminalBackdrop::new(Rect::new(0.0, 0.0, 200.0, 40.0), TextStyle::LabelSm);
        let tall = TerminalBackdrop::new(Rect::new(0.0, 0.0, 200.0, 200.0), TextStyle::LabelSm);
        assert!(tall.visible_lines() >= short.visible_lines());
    }

    #[test]
    fn line_count_never_exceeds_the_sample() {
        let huge = TerminalBackdrop::new(Rect::new(0.0, 0.0, 200.0, 10_000.0), TextStyle::LabelSm);
        assert_eq!(huge.visible_lines(), SAMPLE.len());
    }

    #[test]
    fn a_backdrop_smaller_than_its_padding_shows_nothing() {
        let tiny = TerminalBackdrop::new(Rect::new(0.0, 0.0, 200.0, 4.0), TextStyle::LabelSm);
        assert_eq!(tiny.visible_lines(), 0);
    }
}

#[cfg(target_os = "windows")]
mod win_impl {
    use super::*;
    use crate::fonts::FontLoader;
    use crate::primitives::{DrawError, Text};
    use crate::tokens::{Palette, Rgb};
    use windows::Win32::Graphics::Direct2D::Common::{D2D_RECT_F, D2D1_COLOR_F};
    use windows::Win32::Graphics::Direct2D::{
        D2D1_ANTIALIAS_MODE_PER_PRIMITIVE, ID2D1DeviceContext,
    };

    fn tone_color(tone: BackdropTone, palette: &Palette) -> Rgb {
        match tone {
            BackdropTone::Body => palette.terminal_fg,
            BackdropTone::Mint => palette.syntax_mint,
            BackdropTone::Sky => palette.syntax_sky,
        }
    }

    impl TerminalBackdrop {
        pub fn draw(
            &self,
            ctx: &ID2D1DeviceContext,
            fonts: &FontLoader,
            palette: &Palette,
            dpi_scale: f32,
        ) -> Result<(), DrawError> {
            let clip = D2D_RECT_F {
                left: self.rect.x,
                top: self.rect.y,
                right: self.rect.right(),
                bottom: self.rect.bottom(),
            };
            // Mint the brush BEFORE pushing the clip: a `?` between push and
            // pop would return with the clip still stacked on the shared
            // context and corrupt the rest of the frame.
            let [r, g, b, a] = palette.terminal_bg.to_rgba_f32(1.0);
            let bg = unsafe {
                ctx.CreateSolidColorBrush(&D2D1_COLOR_F { r, g, b, a }, None)
                    .map_err(|e| DrawError::D2d(format!("terminal bg brush: {e}")))?
            };
            // PushAxisAlignedClip / PopAxisAlignedClip return `()`.
            unsafe {
                ctx.PushAxisAlignedClip(&clip, D2D1_ANTIALIAS_MODE_PER_PRIMITIVE);
                ctx.FillRectangle(&clip, &bg);
            }

            let line_h = self.style.line_height_px();
            let mut result = Ok(());
            for (index, (text, tone)) in SAMPLE.iter().take(self.visible_lines()).enumerate() {
                let line = Rect::new(
                    self.rect.x + Self::PAD_PX,
                    self.rect.y + Self::PAD_PX + index as f32 * line_h,
                    (self.rect.width - Self::PAD_PX * 2.0).max(0.0),
                    line_h,
                );
                result = Text::new(line, *text, self.style, tone_color(*tone, palette))
                    .draw(ctx, fonts, dpi_scale);
                if result.is_err() {
                    break;
                }
            }
            unsafe { ctx.PopAxisAlignedClip() };
            result
        }
    }
}
```

- [ ] **Step 2: 古いファイルを消し、モジュールを差し替える**

```powershell
git rm crates/noriba-gallery/src/widgets/scaled_terminal_renderer.rs
```

`crates/noriba-gallery/src/widgets/mod.rs` の module 一覧と re-export で
`scaled_terminal_renderer` の 2 行を `terminal_backdrop` に置き換える
(アルファベット順は `terminal_backdrop` が `terminal_list_item` の直前):

```rust
pub mod terminal_backdrop;
...
pub use terminal_backdrop::{BackdropTone, TerminalBackdrop};
```

`FakeGridSample` と `ScaledTerminalRenderer` の re-export は削除する。

- [ ] **Step 3: 2 つの利用側を差し替える**

`preview_card.rs`:
- `terminal_renderer()` を削除し、代わりに
  `pub fn backdrop(&self) -> TerminalBackdrop { TerminalBackdrop::new(self.body_rect(), TextStyle::LabelSm) }`
- `draw` から `sample: &FakeGridSample` 引数を削除し、
  `self.terminal_renderer().draw(ctx, fonts, palette, sample, dpi_scale)?` を
  `self.backdrop().draw(ctx, fonts, palette, dpi_scale)?` に
- `PREVIEW_SCALE` 定数を削除
- `terminal_renderer_fills_the_body_at_preview_scale` テストを
  `backdrop_fills_the_body` に書き換える (rect の一致だけを見る)

`main_terminal_container.rs`:
- 同様に `backdrop()` を `TextStyle::CodeBody` で用意し、`draw` から `sample` を削除
- `terminal_renderer_is_unscaled_and_fills_the_body` テストを同様に書き換える

`preview_carousel.rs`:
- `PreviewCarousel::draw` **自身の `sample: &FakeGridSample` 引数を削除**する
  (中で `PreviewCard::draw` に渡していただけなので、受け取る理由が無くなる)
- `FakeGridSample` の import を削除する

`viewer/widget_sections.rs` — **ここで showcase セクションごと消す。**
`sample` を消すだけだと、それを使っている ScaledTerminalRenderer のセクションが
残ってビルドが壊れるため、両方を同じタスクで行う:

- キャプション `"ScaledTerminalRenderer — 0.4x / 0.5x / 0.6x"` と、その下の 3 つの
  `ScaledTerminalRenderer::new(...).draw(...)` を削除
- `let sample = FakeGridSample::dev_server();` を削除
- `PreviewCard` / `PreviewCarousel` / `MainTerminalContainer` の `draw` 呼び出しから
  `&sample` を落とす
- `calculate_total_height` から ScaledTerminalRenderer のぶんの項
  (`+ CAPTION_HEIGHT + 160.0 + SECTION_GAP` のうち該当する 1 箇所) を削除
- **高さの机上検証をやり直す** — 式の各項を手で足し、`draw_widgets_page` が実際に
  行う `y` の前進と突き合わせ、**式の値が実コンテンツ以上**であることを
  レポートに書く。式が小さいと最下段までスクロールできなくなる

- [ ] **Step 4: 依存 2 つを削除する**

`crates/noriba-gallery/Cargo.toml` から次の 1 行を削除する:

```toml
noriba-terminal = { path = "../noriba-terminal" }
```

**削除の根拠**: `Row` / `Cell` / `Color` を使う唯一のコードが消えた。
P2.5 で本物のレンダラーを繋ぐ際に再び必要になる見込みだが、
使っていない依存を残すより実態に合わせる。

**訂正 (実行中に発覚)**: 本タスクは当初 `windows-numerics` も削除する予定だったが、
**これは誤りだった**。`windows_numerics::Vector2` を `preview_card.rs` の
`draw_gradient_bar` が線形グラデーションブラシのために使っており、これは
ターミナルレンダラーとは無関係な既存コードである。削除すればビルドが壊れる。
`windows-numerics` は**残す**。消えるのは `Matrix3x2` の利用だけなので、
依存の上のコメントを `Vector2` が現役であることが分かる文言に更新する。

確認: `grep -rn "noriba_terminal\|Matrix3x2\|SetTransform" crates/noriba-gallery/src/`
が**散文コメント以外に何も返さない**こと。`windows_numerics` は
`preview_card.rs` の 1 件だけがヒットするのが正しい状態。

- [ ] **Step 5: ビルド + test + fmt + clippy**

Expected: 全部緑。`scaled_terminal_renderer` のテスト **11 本**が消え
(`FakeGridSample` の 4 本と `resolve_fg` の 5 本を含む。ファイルごと消えるため
全部が対象)、`terminal_backdrop` の 3 本が入るので
589 - 11 + 3 = **581 passed / 3 ignored**。

- [ ] **Step 5: コミット**

```powershell
git add -A crates/noriba-gallery/
git commit -m "refactor(gallery): replace the duplicated cell loop with a terminal backdrop

Claude-Session: https://claude.ai/code/session_015AHQWB6kHaUz9Zd1ACSPUX"
```

---

## Task 7: gallery ページ・上位 spec・QA doc の更新と最終検証

### 目的

呼び出し側の最後の是正、spec の改訂 (spec §7)、再 QA 用のドキュメント更新。

**Files:**
- Modify: `crates/noriba-gallery/src/viewer/widget_sections.rs`
- Modify: `docs/superpowers/specs/2026-09-11-noriba-ui-reset-design.md`
- Modify: `docs/manual-qa-v0.3.0-rc.2.md`

### Steps

- [ ] **Step 1: gallery の PillButton をハードコード幅から外す**

`widget_sections.rs` の PillButton セクションで、`Rect::new(..., 132.0, 36.0)` を
`preferred_width()` ベースに変える:

```rust
    for (row, variant) in [...].into_iter().enumerate() {
        let row_y = y + row as f32 * BUTTON_ROW_H;
        for (col, state) in STATES.into_iter().enumerate() {
            // Size the pill to its own label. 132.0 was hardcoded here and
            // was 6px short of what "New Project" needs, which is how the
            // wrapping bug first showed up.
            let probe = PillButton::new(Rect::new(0.0, 0.0, 0.0, 36.0), "New Project")
                .with_variant(variant)
                .with_leading_icon(IconName::Add);
            let w = probe.preferred_width(fonts);
            let mut b = probe.with_state(state);
            // `rect` is a public field and `PillButton` has no `with_rect`
            // builder — assign it directly rather than inventing one.
            b.rect = Rect::new(CANVAS_PAD_X + col as f32 * COLUMN_PITCH, row_y, w, 36.0);
            b.draw(ctx, fonts, palette, 1.0)?;
        }
    }
```

列間隔は現在 `150.0` のリテラルだが、実測幅が 150 を超えると隣の列と重なる。
セクション先頭で `const COLUMN_PITCH: f32 = 170.0;` を定義して使うこと。
列数は 6 のままなので `calculate_total_height` (行数ベース) には影響しない。
ただし右端が `canvas_width` を超えないことは確認する
(`CANVAS_PAD_X + 5 * 170 + 幅` が 1280 を超えるようなら pitch を詰める)。

- [ ] **Step 2: 上位 spec を改訂する**

> ScaledTerminalRenderer の showcase セクションと `calculate_total_height` の
> 該当項は **Task 6 で削除済み**である (`sample` を消すのと同じタスクで行わないと
> ビルドが壊れるため)。このタスクでは触らない。

`docs/superpowers/specs/2026-09-11-noriba-ui-reset-design.md`:

§3.2 の表の 9 行目を次に置き換える:

```markdown
| 9 | `ScaledTerminalRenderer` | **P2.5 へ移動** — 既存 `Renderer::draw_grid` はフレーム所有 (`begin_draw`/`present`) を内包するため入れ子にできない。P2 は `TerminalBackdrop` (静的背景) で代替。詳細は [テキスト計測・省略設計 §5](2026-09-12-noriba-text-measurement-design.md) |
```

§3.3 の showcase リストから次の 1 行を削除する:

```
  ScaledTerminalRenderer (0.4x / 0.5x / 0.6x)
```

§3.2 の見出し「13 種類、P2 で実装」を
「13 種類 (うち #9 は P2.5、P2 は 12 種類)」に直す。

- [ ] **Step 3: QA doc を更新する**

`docs/manual-qa-v0.3.0-rc.2.md`:

- §3 から ScaledTerminalRenderer の項目を削除
- §6「既知の P2 スコープ外」に 2 項目追加:

```markdown
- **絶対サイズと文字の可読性は判定保留** — gallery は DPI を扱っておらず、
  150% 環境では本来の 1/1.5 の大きさで表示される。サイズ感の判定は P2.5
  (DPI 対応) の完了後に行う。今回見てほしいのは**比率・色・状態遷移・レイアウト**まで
- ターミナル背景は本物のレンダラーではなく静的なサンプル行 (P2.5 で本物に差し替え)
```

- §1〜§3 に折り返し修正の確認項目を追加:

```markdown
- [ ] `PillButton` のラベルがボタンからはみ出していない (3 行 × 6 状態すべて)
- [ ] `+ PS5` `+ PS7` `+ WSL` の 3 つとも 1 行で収まっている
- [ ] `ProjectHeader` のプロジェクト名が 1 行で、✎ と 🗑 が shell pill に重なっていない
- [ ] ターミナル背景の行が重なっていない
- [ ] **省略された名前の `…` が □ (豆腐) になっていない** — バンドルフォントに
      U+2026 のグリフが無い場合 `.notdef` が描かれる。`.notdef` にも幅があるため
      **計測では検出できず、目で見るしかない**
```

- [ ] **Step 4: 最終検証**

```powershell
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
cargo build --workspace
```

4 つとも exit 0 であること。**581 passed / 3 ignored** (このタスクはテストを増減しない)。
1 つでも落ちたら**次に進まず報告**する。

あわせて次を確認する:

```powershell
Select-String -Path crates\noriba-gallery\src\*.rs,crates\noriba-gallery\src\**\*.rs -Pattern "approx_text_width|ScaledTerminalRenderer|CELL_W_PX|SetTransform|Matrix3x2"
```

ヒットが **`terminal_backdrop.rs` の doc comment 1 件だけ**であること
(spec の受け入れ条件)。その 1 件は「backdrop は `SetTransform` を持たない」と
設計意図を記録している散文であり、**消してはならない** — 消すと「ここに
スケール変換を足せばいいのでは」という再発を防いでいる文が失われる。
確認したいのは、コードとしての `SetTransform` / `Matrix3x2` / `CELL_W_PX` /
`ScaledTerminalRenderer` / `approx_text_width` の利用が残っていないこと。

- [ ] **Step 5: コミット**

```powershell
git add crates/noriba-gallery/src/viewer/widget_sections.rs `
        docs/superpowers/specs/2026-09-11-noriba-ui-reset-design.md `
        docs/manual-qa-v0.3.0-rc.2.md
git commit -m "docs(gallery): size showcase pills to content and move widget 9 to P2.5

Claude-Session: https://claude.ai/code/session_015AHQWB6kHaUz9Zd1ACSPUX"
```

- [ ] **Step 6: 洋一郎さんの目視 QA (実装者は実行しない)**

**gallery を起動するのは洋一郎さんである。** Win32 メッセージループのアプリなので
サブエージェントからは起動できず、ピクセルも見えない。

実装者はここで止まり、「Step 7 は人間の担当」と報告して終わる。
