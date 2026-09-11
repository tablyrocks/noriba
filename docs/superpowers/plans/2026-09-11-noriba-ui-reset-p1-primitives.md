# noriba UI Reset — Phase 1 (Gallery + Primitives) Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** `noriba-gallery` crate (lib + bin) を新設し、7 primitives と Palette / Typography / Radius / Elevation の design token 層を実装、gallery bin で全 primitive の目視確認ができる状態にする。

**Architecture:** spec §2 の 6 番目の crate として `noriba-gallery` を追加。lib 部分に `tokens` + `fonts` + `primitives` を格納 (P3 で `noriba-gui` から depend される)、bin 部分は widget 開発サンドボックスの gallery viewer。D2D パイプラインは `noriba-render::GraphicsDevice` / `RenderSurface` を再利用、custom bundled font (Plus Jakarta Sans / JetBrains Mono / Material Symbols) を `IDWriteFactory5::CreateInMemoryFontFileLoader` で load する。**現行 `noriba-gui` (noriba bin) には一切触らない** — 追加のみで daily use に影響ゼロ。

**Tech Stack:** Rust 1.98.1 / edition 2024 / `windows = "=0.62.2"` / `windows-numerics = "0.3"` / Direct2D / DirectWrite (IDWriteFactory5) / SIL OFL 1.1 (Plus Jakarta Sans, Material Symbols) / Apache 2.0 (JetBrains Mono)。触るのは新規 crate `noriba-gallery` のみ、既存 5 crate は Cargo.toml (workspace member 追加) 以外変更なし。

**Spec:** [`docs/superpowers/specs/2026-09-11-noriba-ui-reset-design.md`](../specs/2026-09-11-noriba-ui-reset-design.md)

## Global Constraints

- Rust edition 2024、rustc **1.98.1** (`rust-toolchain.toml` で pin、ADR 0002 準拠)
- `windows = "=0.62.2"` に固定 (workspace root、ADR 0002 準拠)
- **`noriba-gui` (bin: noriba) には一切触らない** — 追加のみ、既存 UI に影響ゼロ (spec §7.1「P0〜P2 は main の現行 UI に影響ゼロ」)
- Windows-specific コードは `#[cfg(target_os = "windows")]` gate を維持
- `noriba-terminal` / `noriba-input` は OS 非依存を維持 (`windows` クレート依存を持ち込まない)
- **`noriba-gallery` は Windows-only** — pure-Rust 部分 (tokens 定数、HitTest 数式) は non-Windows でも compile、D2D-touch する部分 (primitives の draw、bin) は `#[cfg(target_os = "windows")]` gate
- Feature 実装は専用 branch `feature/ui-reset-p1-primitives` で開発 → PR で main へ (memory: `feedback_feature_branch_workflow.md`)
- 各タスク末尾で以下 3 コマンドが緑:
  - `cargo test --workspace`
  - `cargo fmt --all --check`
  - `cargo clippy --workspace -- -D warnings`
- clippy warnings は errors 扱い (`-D warnings`)
- コミットメッセージは英語 1 行、Conventional Commits スタイル (`feat(gallery):`, `chore(gallery):`, `docs(gallery):`)
- 各タスクは 1 個の logical unit として commit、TDD 可能な pure-logic 部分は先にテスト
- **色/フォント/角丸/shadow の値は spec §6 (Design Language) から verbatim にコピー** — 実装中に丸めたり近似したりしない (Palette の 16 進、Radius の px 値、Elevation の rgba パラメータ全て)
- **完了時に手動 QA 実施** (`docs/manual-qa-v0.3.0-rc.1.md` を新設、Task 13 で執筆)
- OSS 配布前提のため、bundled font のライセンス表記を `crates/noriba-gallery/assets/NOTICES.md` に明示 (memory: `project_noriba_oss.md`)

---

## File Structure

**新規作成:**

```
crates/noriba-gallery/
├── Cargo.toml
├── assets/
│   ├── PlusJakartaSans-VariableFont_wght.ttf   ← 洋一郎さんが Task 3 で配置
│   ├── JetBrainsMono-VariableFont_wght.ttf     ← 洋一郎さんが Task 3 で配置
│   ├── MaterialSymbolsRounded-VariableFont.ttf ← 洋一郎さんが Task 3 で配置
│   └── NOTICES.md                              ← Task 3 で作成 (ライセンス表記)
└── src/
    ├── lib.rs                        ← Task 1
    ├── main.rs                       ← Task 1 (bin entrypoint, viewer 起動)
    ├── tokens/
    │   ├── mod.rs                    ← Task 2
    │   ├── palette.rs                ← Task 2
    │   ├── typography.rs             ← Task 2
    │   ├── radius.rs                 ← Task 2
    │   └── elevation.rs              ← Task 2
    ├── fonts.rs                      ← Task 3 (FontLoader, IDWriteFactory5)
    ├── primitives/
    │   ├── mod.rs                    ← Task 4
    │   ├── rounded_rect.rs           ← Task 4
    │   ├── text.rs                   ← Task 5
    │   ├── icon.rs                   ← Task 6
    │   ├── elevation_shadow.rs       ← Task 7
    │   ├── focus_ring.rs             ← Task 8
    │   ├── interaction_state.rs      ← Task 9
    │   └── hit_test.rs               ← Task 10
    └── viewer/
        ├── mod.rs                    ← Task 11
        ├── window.rs                 ← Task 11 (bare Win32 window + WM_PAINT loop)
        └── sections.rs               ← Task 12 (primitives showcase layout)
```

**変更:**

- `Cargo.toml` (workspace root) — `members` に `crates/noriba-gallery` 追加 (Task 1)
- `docs/manual-qa-v0.3.0-rc.1.md` — 新規、Task 13 で作成
- `docs/superpowers/specs/2026-09-05-noriba-design.md` — §11 v0.3.0 行に「Phase 1 完了 (v0.3.0-rc.1)」追記 (Task 13)

**触らない (invariant):**

- `crates/noriba-gui/` — 一切変更なし
- `crates/noriba-render/` — 一切変更なし (GraphicsDevice / RenderSurface / TextEngine の既存 pub API のみ使う)
- `crates/noriba-terminal/` / `crates/noriba-input/` / `crates/noriba-pty/` / `crates/noriba-config/` — 変更なし

---

## Task 1: `noriba-gallery` crate scaffold + workspace 登録

### 目的

新規 crate `noriba-gallery` (lib + bin) を作成し、workspace に登録。最小限の hello-world bin (窓を 1 個開いて black clear するだけ) が起動することを確認する。以降の task はここに乗せていく。

**Files:**
- Create: `crates/noriba-gallery/Cargo.toml`
- Create: `crates/noriba-gallery/src/lib.rs`
- Create: `crates/noriba-gallery/src/main.rs`
- Modify: `Cargo.toml` (workspace root) — `members` に追加

**Interfaces:**
- Consumes: `noriba-render::{GraphicsDevice, RenderSurface}` (既存 pub API)、`windows` crate (workspace dep)
- Produces:
  - Crate `noriba-gallery` (workspace member として使える)
  - Bin `noriba-gallery` (`cargo run -p noriba-gallery` で起動)
  - `noriba_gallery::VERSION: &str` (P3 で `noriba-gui` から build 情報表示に使う場合に備えて)

### Steps

- [ ] **Step 1: branch を切る**

```powershell
git checkout main
git pull
git checkout -b feature/ui-reset-p1-primitives
```

- [ ] **Step 2: `crates/noriba-gallery/` ディレクトリを作成**

```powershell
mkdir crates\noriba-gallery
mkdir crates\noriba-gallery\src
mkdir crates\noriba-gallery\assets
```

- [ ] **Step 3: `crates/noriba-gallery/Cargo.toml` を作成**

Create `crates/noriba-gallery/Cargo.toml`:

```toml
[package]
name = "noriba-gallery"
version = "0.0.1"
edition.workspace = true
license.workspace = true

# Library part exposes tokens + fonts + primitives so P3 noriba-gui can
# depend on it. Bin part is the widget development sandbox.
[lib]
name = "noriba_gallery"
path = "src/lib.rs"

[[bin]]
name = "noriba-gallery"
path = "src/main.rs"

[dependencies]
noriba-render = { path = "../noriba-render" }
noriba-terminal = { path = "../noriba-terminal" }
noriba-config = { path = "../noriba-config" }
thiserror = { workspace = true }
tracing = { workspace = true }
tracing-subscriber = "0.3"
anyhow = "1"

[target.'cfg(target_os = "windows")'.dependencies]
windows = { workspace = true, features = [
    "Win32_Foundation",
    "Win32_UI_HiDpi",
    "Win32_UI_WindowsAndMessaging",
    "Win32_UI_Input_KeyboardAndMouse",
    "Win32_System_LibraryLoader",
    "Win32_Graphics_Direct2D",
    "Win32_Graphics_Direct2D_Common",
    "Win32_Graphics_DirectWrite",
    "Win32_Graphics_Gdi",
    "Win32_Graphics_Imaging",
    "Win32_System_Com",
] }
windows-numerics = "0.3"
```

**注意:**
- `[lib]` と `[[bin]]` を両方持つ dual-target crate (spec §2 は「bin」と書いてあるが実装は lib も持つ — main.rs が lib を use するため、これは spec の言外の含意)
- `windows` features は Direct2D / DirectWrite / IDWriteFactory5 まで揃える
- `windows-numerics` は `Matrix3x2` 用 (RoundedRect / ElevationShadow で使う)
- `Win32_Graphics_Imaging` は WIC 経由の bitmap 生成が必要になった場合に備えて (ElevationShadow の pre-baking で使う可能性)

- [ ] **Step 4: `Cargo.toml` (workspace root) に member を追加**

Edit `Cargo.toml` (workspace root) の `[workspace] members` セクション:

```toml
[workspace]
resolver = "3"
members = [
    "crates/noriba-terminal",
    "crates/noriba-pty",
    "crates/noriba-input",
    "crates/noriba-render",
    "crates/noriba-config",
    "crates/noriba-gui",
    "crates/noriba-gallery",   # ← 追加
]
```

- [ ] **Step 5: `crates/noriba-gallery/src/lib.rs` を最小限で作成**

Create `crates/noriba-gallery/src/lib.rs`:

```rust
//! noriba-gallery — Widget development sandbox and reusable widget
//! library for noriba.
//!
//! The `lib` half exposes tokens / fonts / primitives so `noriba-gui`
//! (P3) can compose them into the real app UI. The `bin` half
//! (`src/main.rs`) is a scrollable canvas that renders every primitive
//! and widget for visual QA against the mockup.
//!
//! Windows-only for the D2D-touching modules; pure-data modules
//! (`tokens`, `primitives::hit_test`, `primitives::interaction_state`)
//! compile on any target so unit tests can run in CI without a Windows
//! host.

/// Semver-ish version string for the crate. Kept for future use by
/// `noriba-gui` (P3) if it wants to display which primitive set is
/// bundled.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");
```

- [ ] **Step 6: `crates/noriba-gallery/src/main.rs` を最小限の hello-window で作成**

Create `crates/noriba-gallery/src/main.rs`:

```rust
//! noriba-gallery bin — widget development sandbox.
//!
//! Phase 1 Task 1 scaffold: opens a bare Win32 window that clears to
//! Mint canvas background (#F4FAF8) via Direct2D and does nothing else.
//! Later tasks populate a scrollable canvas with primitives.

#![cfg_attr(not(target_os = "windows"), allow(unused_imports))]

use anyhow::Result;

#[cfg(target_os = "windows")]
fn main() -> Result<()> {
    tracing_subscriber::fmt().init();
    tracing::info!("noriba-gallery v{} starting", noriba_gallery::VERSION);
    // Real window loop lands in Task 11. For now just prove the crate
    // builds and starts.
    tracing::info!("Task 1 scaffold — no window yet, exiting normally");
    Ok(())
}

#[cfg(not(target_os = "windows"))]
fn main() -> Result<()> {
    eprintln!("noriba-gallery is Windows-only; build target is not Windows.");
    std::process::exit(1);
}
```

- [ ] **Step 7: ビルド確認**

Run: `cargo build -p noriba-gallery`
Expected: エラーなしで build 成功、`Compiling noriba-gallery v0.0.1` が出る

- [ ] **Step 8: bin 起動確認**

Run: `cargo run -p noriba-gallery`
Expected: 標準出力に `INFO noriba_gallery: noriba-gallery v0.0.1 starting` と `INFO noriba_gallery: Task 1 scaffold — no window yet, exiting normally` が出て正常終了

- [ ] **Step 9: workspace 全体で test + fmt + clippy 緑を確認**

Run:
```powershell
cargo test --workspace
cargo fmt --all --check
cargo clippy --workspace -- -D warnings
```

Expected: 全部緑

- [ ] **Step 10: コミット**

```powershell
git add crates/noriba-gallery/Cargo.toml \
        crates/noriba-gallery/src/lib.rs \
        crates/noriba-gallery/src/main.rs \
        Cargo.toml
git commit -m "chore(gallery): scaffold noriba-gallery crate (lib+bin, Windows-only)"
```

---

## Task 2: Design tokens — Palette / Typography / Radius / Elevation

### 目的

spec §6 (Design Language) の 4 種類の token を pure-data の Rust struct/enum として定義。すべての primitive / widget はここを参照するので、**hardcoded 色/サイズが 1 箇所も残らない**という invariant を成立させる。すべて pure data なので non-Windows target でも compile 可能 (unit test を CI で回す前提)。

**Files:**
- Create: `crates/noriba-gallery/src/tokens/mod.rs`
- Create: `crates/noriba-gallery/src/tokens/palette.rs`
- Create: `crates/noriba-gallery/src/tokens/typography.rs`
- Create: `crates/noriba-gallery/src/tokens/radius.rs`
- Create: `crates/noriba-gallery/src/tokens/elevation.rs`
- Modify: `crates/noriba-gallery/src/lib.rs` — `pub mod tokens;` を追加

**Interfaces:**
- Consumes: なし (pure data)
- Produces:
  - `noriba_gallery::tokens::Rgb` — `pub struct Rgb { r: u8, g: u8, b: u8 }` と `to_rgba_f32(&self, alpha: f32) -> [f32; 4]`
  - `noriba_gallery::tokens::Palette` — spec §6.1 の全 21 色を struct field として持つ (`Rgb` 型)
  - `Palette::mint_and_sky_studio_light() -> Self` — light theme 固定値 (const fn)
  - `noriba_gallery::tokens::TextStyle` — 8 variant enum (`HeadlineMd`, `HeadlineSm`, `BodyMd`, `BodySm`, `LabelLg`, `LabelMd`, `LabelSm`, `CodeBody`)
  - `TextStyle` accessor: `size_px() -> f32` / `weight() -> u16` / `line_height_px() -> f32` / `letter_spacing_em() -> f32` / `family() -> FontFamily`
  - `noriba_gallery::tokens::FontFamily` — `PlusJakartaSans | JetBrainsMono | MaterialSymbols` enum
  - `noriba_gallery::tokens::Radius` — 5 variant enum (`Sm`, `Default`, `Md`, `Lg`, `Full`) + `px(&self, height: f32) -> f32`
  - `noriba_gallery::tokens::Elevation` — 4 variant enum (`Level0`, `Level1`, `Level2`, `TerminalGlow`) + `shadow_layers(&self) -> &'static [ShadowLayer]`
  - `noriba_gallery::tokens::ShadowLayer` — `pub struct { color: Rgb, alpha: f32, offset_x: f32, offset_y: f32, blur_radius: f32, spread: f32 }`

### Steps

- [ ] **Step 1: `tokens/mod.rs` に module 宣言を書く**

Create `crates/noriba-gallery/src/tokens/mod.rs`:

```rust
//! Design tokens for the Mint & Sky Studio palette (spec §6).
//!
//! Every widget must read colors / typography / radii / elevation from
//! here — no hardcoded values are allowed anywhere else in the crate.
//!
//! Pure data — no D2D dependency — so unit tests run on any platform.

pub mod elevation;
pub mod palette;
pub mod radius;
pub mod typography;

pub use elevation::{Elevation, ShadowLayer};
pub use palette::{Palette, Rgb};
pub use radius::Radius;
pub use typography::{FontFamily, TextStyle};
```

- [ ] **Step 2: `tokens/palette.rs` を書く (TDD: テスト先)**

Create `crates/noriba-gallery/src/tokens/palette.rs`:

```rust
//! Mint & Sky Studio color palette (spec §6.1).
//!
//! Values are the design-system-authoritative hex codes from the
//! DESIGN.md — never round, blend, or approximate them here.

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Rgb {
    pub r: u8,
    pub g: u8,
    pub b: u8,
}

impl Rgb {
    pub const fn new(r: u8, g: u8, b: u8) -> Self {
        Self { r, g, b }
    }

    /// Convert to a `[r, g, b, a]` array of unit floats. Kept D2D-free
    /// (returns a plain array) so this file stays on non-Windows targets.
    pub fn to_rgba_f32(&self, alpha: f32) -> [f32; 4] {
        [
            self.r as f32 / 255.0,
            self.g as f32 / 255.0,
            self.b as f32 / 255.0,
            alpha.clamp(0.0, 1.0),
        ]
    }
}

#[derive(Debug, Clone, Copy)]
pub struct Palette {
    // Canvas & Surface (light chrome)
    pub canvas_bg: Rgb,
    pub canvas_sky_tint: Rgb,
    pub surface_card: Rgb,
    pub surface_mint_subtle: Rgb,
    pub surface_sky_subtle: Rgb,
    // Brand chromatic
    pub primary_teal: Rgb,
    pub primary_teal_soft: Rgb,
    pub secondary_sky: Rgb,
    pub secondary_sky_soft: Rgb,
    pub tertiary_mint: Rgb,
    pub tertiary_mint_soft: Rgb,
    // Text
    pub on_surface: Rgb,
    pub on_surface_variant: Rgb,
    pub on_teal: Rgb,
    pub outline: Rgb,
    pub outline_variant: Rgb,
    // Terminal core (dark)
    pub terminal_bg: Rgb,
    pub terminal_header: Rgb,
    pub terminal_border: Rgb,
    // Syntax (dark bg 上のパステル)
    pub syntax_cyan: Rgb,
    pub syntax_mint: Rgb,
    pub syntax_sky: Rgb,
    pub syntax_amber: Rgb,
    pub syntax_rose: Rgb,
    // Error
    pub error: Rgb,
    pub error_container: Rgb,
}

impl Palette {
    /// The single Light theme (spec §6.1 verbatim). Future dark theme
    /// lives in `mint_and_sky_studio_dark()`.
    pub const fn mint_and_sky_studio_light() -> Self {
        Self {
            canvas_bg: Rgb::new(0xF4, 0xFA, 0xF8),
            canvas_sky_tint: Rgb::new(0xF0, 0xF9, 0xFF),
            surface_card: Rgb::new(0xFF, 0xFF, 0xFF),
            surface_mint_subtle: Rgb::new(0xE6, 0xF7, 0xF3),
            surface_sky_subtle: Rgb::new(0xE0, 0xF2, 0xFE),
            primary_teal: Rgb::new(0x0D, 0x94, 0x88),
            primary_teal_soft: Rgb::new(0x99, 0xF6, 0xE4),
            secondary_sky: Rgb::new(0x02, 0x84, 0xC7),
            secondary_sky_soft: Rgb::new(0xBA, 0xE6, 0xFD),
            tertiary_mint: Rgb::new(0x05, 0x96, 0x69),
            tertiary_mint_soft: Rgb::new(0xA7, 0xF3, 0xD0),
            on_surface: Rgb::new(0x0A, 0x1E, 0x22),
            on_surface_variant: Rgb::new(0x3D, 0x49, 0x47),
            on_teal: Rgb::new(0x00, 0x50, 0x49),
            outline: Rgb::new(0x6D, 0x7A, 0x77),
            outline_variant: Rgb::new(0xBC, 0xC9, 0xC6),
            terminal_bg: Rgb::new(0x0B, 0x0F, 0x17),
            terminal_header: Rgb::new(0x11, 0x18, 0x27),
            terminal_border: Rgb::new(0x1E, 0x29, 0x3B),
            syntax_cyan: Rgb::new(0x67, 0xE8, 0xF9),
            syntax_mint: Rgb::new(0x6E, 0xE7, 0xB7),
            syntax_sky: Rgb::new(0x7D, 0xD3, 0xFC),
            syntax_amber: Rgb::new(0xFC, 0xD3, 0x4D),
            syntax_rose: Rgb::new(0xFD, 0xA4, 0xAF),
            error: Rgb::new(0xBA, 0x1A, 0x1A),
            error_container: Rgb::new(0xFF, 0xDA, 0xD6),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rgb_to_rgba_f32_matches_normalization() {
        let c = Rgb::new(255, 0, 128);
        let a = c.to_rgba_f32(1.0);
        assert!((a[0] - 1.0).abs() < f32::EPSILON);
        assert_eq!(a[1], 0.0);
        assert!((a[2] - 128.0 / 255.0).abs() < f32::EPSILON);
        assert_eq!(a[3], 1.0);
    }

    #[test]
    fn rgb_to_rgba_f32_clamps_alpha() {
        let c = Rgb::new(0, 0, 0);
        assert_eq!(c.to_rgba_f32(2.0)[3], 1.0);
        assert_eq!(c.to_rgba_f32(-0.5)[3], 0.0);
    }

    #[test]
    fn light_palette_canvas_bg_matches_spec() {
        let p = Palette::mint_and_sky_studio_light();
        assert_eq!(p.canvas_bg, Rgb::new(0xF4, 0xFA, 0xF8));
    }

    #[test]
    fn light_palette_primary_teal_matches_spec() {
        let p = Palette::mint_and_sky_studio_light();
        assert_eq!(p.primary_teal, Rgb::new(0x0D, 0x94, 0x88));
    }

    #[test]
    fn light_palette_terminal_bg_matches_spec() {
        let p = Palette::mint_and_sky_studio_light();
        assert_eq!(p.terminal_bg, Rgb::new(0x0B, 0x0F, 0x17));
    }
}
```

- [ ] **Step 3: palette test を実行**

Run: `cargo test -p noriba-gallery palette`
Expected: 5 tests PASS

- [ ] **Step 4: `tokens/typography.rs` を書く**

Create `crates/noriba-gallery/src/tokens/typography.rs`:

```rust
//! Typography tokens (spec §6.2). Maps each design role to a font
//! family + size + weight + line-height + letter-spacing tuple. No
//! DirectWrite dependency; the actual IDWriteTextFormat is built in
//! `fonts.rs` (Task 3) from these tokens.

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum FontFamily {
    PlusJakartaSans,
    JetBrainsMono,
    MaterialSymbols,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum TextStyle {
    HeadlineMd,
    HeadlineSm,
    BodyMd,
    BodySm,
    LabelLg,
    LabelMd,
    LabelSm,
    CodeBody,
}

impl TextStyle {
    pub fn family(&self) -> FontFamily {
        match self {
            Self::HeadlineMd | Self::HeadlineSm | Self::BodyMd | Self::BodySm => {
                FontFamily::PlusJakartaSans
            }
            Self::LabelLg | Self::LabelMd | Self::LabelSm | Self::CodeBody => {
                FontFamily::JetBrainsMono
            }
        }
    }

    pub fn size_px(&self) -> f32 {
        match self {
            Self::HeadlineMd => 22.0,
            Self::HeadlineSm => 18.0,
            Self::BodyMd => 14.0,
            Self::BodySm => 12.0,
            Self::LabelLg => 13.0,
            Self::LabelMd => 12.0,
            Self::LabelSm => 11.0,
            Self::CodeBody => 13.0,
        }
    }

    pub fn weight(&self) -> u16 {
        match self {
            Self::HeadlineMd | Self::HeadlineSm => 600,
            Self::BodyMd | Self::BodySm | Self::CodeBody => 400,
            Self::LabelLg => 600,
            Self::LabelMd | Self::LabelSm => 500,
        }
    }

    pub fn line_height_px(&self) -> f32 {
        match self {
            Self::HeadlineMd => 28.0,
            Self::HeadlineSm => 24.0,
            Self::BodyMd => 20.0,
            Self::BodySm => 18.0,
            Self::LabelLg => 18.0,
            Self::LabelMd => 16.0,
            Self::LabelSm => 14.0,
            Self::CodeBody => 22.0,
        }
    }

    pub fn letter_spacing_em(&self) -> f32 {
        match self {
            Self::HeadlineMd => -0.01,
            Self::LabelLg => 0.02,
            Self::LabelMd => 0.01,
            _ => 0.0,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn headline_md_matches_spec() {
        let s = TextStyle::HeadlineMd;
        assert_eq!(s.family(), FontFamily::PlusJakartaSans);
        assert_eq!(s.size_px(), 22.0);
        assert_eq!(s.weight(), 600);
        assert_eq!(s.line_height_px(), 28.0);
        assert!((s.letter_spacing_em() - -0.01).abs() < f32::EPSILON);
    }

    #[test]
    fn label_lg_uses_jetbrains_mono() {
        let s = TextStyle::LabelLg;
        assert_eq!(s.family(), FontFamily::JetBrainsMono);
        assert_eq!(s.size_px(), 13.0);
        assert_eq!(s.weight(), 600);
    }

    #[test]
    fn code_body_uses_jetbrains_mono_regular() {
        let s = TextStyle::CodeBody;
        assert_eq!(s.family(), FontFamily::JetBrainsMono);
        assert_eq!(s.weight(), 400);
    }

    #[test]
    fn body_md_has_no_letter_spacing() {
        assert_eq!(TextStyle::BodyMd.letter_spacing_em(), 0.0);
    }
}
```

- [ ] **Step 5: typography test を実行**

Run: `cargo test -p noriba-gallery typography`
Expected: 4 tests PASS

- [ ] **Step 6: `tokens/radius.rs` を書く**

Create `crates/noriba-gallery/src/tokens/radius.rs`:

```rust
//! Corner radius tokens (spec §6.3 — Pill Philosophy).

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Radius {
    Sm,
    Default,
    Md,
    Lg,
    Full,
}

impl Radius {
    /// Resolve the radius in device pixels for a container of the given
    /// height. Only `Full` cares about `height`; the fixed variants
    /// return their nominal px value directly.
    pub fn px(&self, height: f32) -> f32 {
        match self {
            Self::Sm => 16.0,
            Self::Default => 20.0,
            Self::Md => 24.0,
            Self::Lg => 28.0,
            Self::Full => (height / 2.0).max(0.0),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fixed_variants_ignore_height() {
        assert_eq!(Radius::Sm.px(100.0), 16.0);
        assert_eq!(Radius::Default.px(1.0), 20.0);
        assert_eq!(Radius::Md.px(50.0), 24.0);
        assert_eq!(Radius::Lg.px(500.0), 28.0);
    }

    #[test]
    fn full_returns_half_height() {
        assert_eq!(Radius::Full.px(32.0), 16.0);
        assert_eq!(Radius::Full.px(48.0), 24.0);
    }

    #[test]
    fn full_clamps_negative_height_to_zero() {
        assert_eq!(Radius::Full.px(-10.0), 0.0);
    }
}
```

- [ ] **Step 7: radius test を実行**

Run: `cargo test -p noriba-gallery radius`
Expected: 3 tests PASS

- [ ] **Step 8: `tokens/elevation.rs` を書く**

Create `crates/noriba-gallery/src/tokens/elevation.rs`:

```rust
//! Elevation / shadow tokens (spec §6.4).

use crate::tokens::palette::Rgb;

#[derive(Debug, Clone, Copy)]
pub struct ShadowLayer {
    pub color: Rgb,
    pub alpha: f32,
    pub offset_x: f32,
    pub offset_y: f32,
    pub blur_radius: f32,
    pub spread: f32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Elevation {
    Level0,
    Level1,
    Level2,
    TerminalGlow,
}

const LEVEL_1: [ShadowLayer; 2] = [
    ShadowLayer {
        color: Rgb::new(13, 148, 136),
        alpha: 0.05,
        offset_x: 0.0,
        offset_y: 4.0,
        blur_radius: 20.0,
        spread: -2.0,
    },
    ShadowLayer {
        color: Rgb::new(2, 132, 199),
        alpha: 0.04,
        offset_x: 0.0,
        offset_y: 2.0,
        blur_radius: 6.0,
        spread: -1.0,
    },
];

const LEVEL_2: [ShadowLayer; 2] = [
    ShadowLayer {
        color: Rgb::new(13, 148, 136),
        alpha: 0.08,
        offset_x: 0.0,
        offset_y: 12.0,
        blur_radius: 32.0,
        spread: -4.0,
    },
    ShadowLayer {
        color: Rgb::new(2, 132, 199),
        alpha: 0.06,
        offset_x: 0.0,
        offset_y: 4.0,
        blur_radius: 12.0,
        spread: -2.0,
    },
];

const TERMINAL_GLOW: [ShadowLayer; 1] = [
    ShadowLayer {
        color: Rgb::new(13, 148, 136),
        alpha: 0.14,
        offset_x: 0.0,
        offset_y: 8.0,
        blur_radius: 30.0,
        spread: 0.0,
    },
];

impl Elevation {
    pub fn shadow_layers(&self) -> &'static [ShadowLayer] {
        match self {
            Self::Level0 => &[],
            Self::Level1 => &LEVEL_1,
            Self::Level2 => &LEVEL_2,
            Self::TerminalGlow => &TERMINAL_GLOW,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn level0_has_no_layers() {
        assert!(Elevation::Level0.shadow_layers().is_empty());
    }

    #[test]
    fn level1_has_two_layers_teal_then_sky() {
        let layers = Elevation::Level1.shadow_layers();
        assert_eq!(layers.len(), 2);
        assert_eq!(layers[0].color, Rgb::new(13, 148, 136));
        assert!((layers[0].alpha - 0.05).abs() < f32::EPSILON);
        assert_eq!(layers[0].blur_radius, 20.0);
        assert_eq!(layers[1].color, Rgb::new(2, 132, 199));
        assert!((layers[1].alpha - 0.04).abs() < f32::EPSILON);
    }

    #[test]
    fn terminal_glow_is_cyan_ambient_single_layer() {
        let layers = Elevation::TerminalGlow.shadow_layers();
        assert_eq!(layers.len(), 1);
        assert!((layers[0].alpha - 0.14).abs() < f32::EPSILON);
        assert_eq!(layers[0].blur_radius, 30.0);
    }
}
```

- [ ] **Step 9: elevation test を実行**

Run: `cargo test -p noriba-gallery elevation`
Expected: 3 tests PASS

- [ ] **Step 10: `lib.rs` に `pub mod tokens;` を追加**

Edit `crates/noriba-gallery/src/lib.rs` — add `pub mod tokens;` before the `VERSION` const.

- [ ] **Step 11: workspace 全 test + fmt + clippy**

Run:
```powershell
cargo test --workspace
cargo fmt --all --check
cargo clippy --workspace -- -D warnings
```

Expected: 全部緑 (15 new tests がすべて PASS)

- [ ] **Step 12: コミット**

```powershell
git add crates/noriba-gallery/src/lib.rs crates/noriba-gallery/src/tokens/
git commit -m "feat(gallery): add Mint & Sky Studio design tokens (palette/typography/radius/elevation)"
```

---

## Task 3: Font bundling — Plus Jakarta Sans / JetBrains Mono / Material Symbols

### 目的

3 種類のフォント (Plus Jakarta Sans / JetBrains Mono / Material Symbols Rounded) を crate に bundle し、DirectWrite の `IDWriteFactory5::CreateInMemoryFontFileLoader` を使って runtime に custom font collection として register する。system installed font に依存しない — build するだけで gallery が pixel-identical になる。

**Files:**
- Create: `crates/noriba-gallery/assets/PlusJakartaSans-VariableFont_wght.ttf` (洋一郎さんが配置)
- Create: `crates/noriba-gallery/assets/JetBrainsMono-VariableFont_wght.ttf` (洋一郎さんが配置)
- Create: `crates/noriba-gallery/assets/MaterialSymbolsRounded-VariableFont.ttf` (洋一郎さんが配置)
- Create: `crates/noriba-gallery/assets/NOTICES.md` — ライセンス表記
- Create: `crates/noriba-gallery/src/fonts.rs`
- Modify: `crates/noriba-gallery/src/lib.rs` — `pub mod fonts;` 追加

**Interfaces:**
- Consumes: `noriba_render::GraphicsDevice::dwrite_factory()` (既存)、`tokens::{FontFamily, TextStyle}` (Task 2)
- Produces:
  - `noriba_gallery::fonts::FontLoader` — `struct FontLoader { collection: IDWriteFontCollection, ... }`
  - `FontLoader::new(dwrite_factory: &IDWriteFactory) -> Result<Self, FontError>` — bundled TTF を in-memory loader に register、collection を作る
  - `FontLoader::text_format(&self, style: TextStyle, dpi_scale: f32) -> Result<IDWriteTextFormat, FontError>` — `TextStyle` から `IDWriteTextFormat` を build
  - `FontLoader::family_name(family: FontFamily) -> &'static str` — Custom collection 内で使う family 名 (bundled TTF に埋め込まれたやつと一致)
  - `noriba_gallery::fonts::FontError` — `Missing(String) | Directwrite(String) | UnsupportedFactory` の enum

### Steps

- [ ] **Step 1: 洋一郎さんがフォント TTF を配置**

以下 3 ファイルを `crates/noriba-gallery/assets/` に置く (Variable Font 版を推奨、single-file で全 weight を賄える):

| ファイル名 | 入手元 | License | 用途 |
|---|---|---|---|
| `PlusJakartaSans-VariableFont_wght.ttf` | https://fonts.google.com/specimen/Plus+Jakarta+Sans | SIL OFL 1.1 | UI text |
| `JetBrainsMono-VariableFont_wght.ttf` | https://www.jetbrains.com/lp/mono/ | Apache 2.0 | Mono / label |
| `MaterialSymbolsRounded-VariableFont.ttf` | https://fonts.google.com/icons?icon.style=Rounded | Apache 2.0 | Icons |

**注意 (memory: `project_noriba_oss.md`):** 3 ファイルとも OSS-friendly ライセンス、noriba 配布時に同梱 OK。ダウンロード後、ファイル名は上記 verbatim に (下流で `include_bytes!` の path を hardcode するため)。

配置後、以下で存在確認:

```powershell
ls crates\noriba-gallery\assets\*.ttf
```

Expected: 3 ファイルすべて表示、それぞれ数百 KB〜数 MB (Material Symbols が最大、~5MB)

- [ ] **Step 2: `assets/NOTICES.md` を作成**

Create `crates/noriba-gallery/assets/NOTICES.md`:

```markdown
# Bundled Font Licenses

The following font files are bundled in the noriba-gallery crate binary via `include_bytes!`. Their licenses are reproduced below.

## Plus Jakarta Sans

- File: `PlusJakartaSans-VariableFont_wght.ttf`
- Source: https://fonts.google.com/specimen/Plus+Jakarta+Sans
- Copyright: 2020 The Plus Jakarta Sans Project Authors
- License: SIL Open Font License 1.1

See https://openfontlicense.org for the full license text. In brief: the font may be used, studied, modified, and redistributed freely as long as it is not sold by itself and any derived font retains the license.

## JetBrains Mono

- File: `JetBrainsMono-VariableFont_wght.ttf`
- Source: https://www.jetbrains.com/lp/mono/
- Copyright: JetBrains s.r.o.
- License: SIL Open Font License 1.1

## Material Symbols Rounded

- File: `MaterialSymbolsRounded-VariableFont.ttf`
- Source: https://fonts.google.com/icons?icon.style=Rounded
- Copyright: Google LLC
- License: Apache License 2.0

See http://www.apache.org/licenses/LICENSE-2.0 for the full license text.
```

- [ ] **Step 3: `fonts.rs` の error 型と `FontLoader` skeleton を書く**

Create `crates/noriba-gallery/src/fonts.rs`:

```rust
//! Custom in-memory font collection for the Mint & Sky Studio design.
//!
//! Bundled TTFs (Plus Jakarta Sans, JetBrains Mono, Material Symbols
//! Rounded) live in `assets/` and are compiled into the binary via
//! `include_bytes!`. At runtime the `FontLoader` registers them with
//! DirectWrite through `IDWriteFactory5::CreateInMemoryFontFileLoader`
//! (Windows 10 1607+) so gallery renders identically regardless of what
//! the user has installed system-side.
//!
//! Windows-only — the bytes are still bundled everywhere but the
//! loader / factory calls are gated on `target_os = "windows"`.

#![cfg(target_os = "windows")]

use crate::tokens::{FontFamily, TextStyle};
use windows::Win32::Graphics::DirectWrite::{
    DWRITE_FACTORY_TYPE_SHARED, DWRITE_FONT_STRETCH_NORMAL, DWRITE_FONT_STYLE_NORMAL,
    DWriteCreateFactory, IDWriteFactory, IDWriteFactory5, IDWriteFontCollection1,
    IDWriteFontFile, IDWriteFontSet, IDWriteFontSetBuilder1, IDWriteInMemoryFontFileLoader,
    IDWriteTextFormat,
};
use windows::core::{HSTRING, Interface};

#[derive(Debug, thiserror::Error)]
pub enum FontError {
    #[error("bundled font missing: {0}")]
    Missing(String),
    #[error("DirectWrite: {0}")]
    Directwrite(String),
    #[error("IDWriteFactory does not support IDWriteFactory5 (needs Win10 1607+)")]
    UnsupportedFactory,
}

/// Bundled font bytes. `include_bytes!` fails at compile time with a
/// clear error if a file is missing — that becomes the "did you drop the
/// fonts in assets/?" prompt for a fresh clone.
const PLUS_JAKARTA_SANS: &[u8] =
    include_bytes!("../assets/PlusJakartaSans-VariableFont_wght.ttf");
const JETBRAINS_MONO: &[u8] =
    include_bytes!("../assets/JetBrainsMono-VariableFont_wght.ttf");
const MATERIAL_SYMBOLS: &[u8] =
    include_bytes!("../assets/MaterialSymbolsRounded-VariableFont.ttf");

/// Owns the custom DirectWrite font collection. Passed to primitives so
/// they can build `IDWriteTextFormat` for any TextStyle without depending
/// on system-installed fonts.
pub struct FontLoader {
    collection: IDWriteFontCollection1,
    /// The IDWriteFactory5 handle; kept alive because format creation
    /// goes through it. Cloned via `.clone()` (COM AddRef) into new
    /// TextFormat creation calls.
    factory: IDWriteFactory5,
    /// The in-memory loader itself. Held so it stays registered with
    /// the factory for the loader's lifetime.
    _loader: IDWriteInMemoryFontFileLoader,
}

impl FontLoader {
    /// Family name embedded in each bundled TTF's `name` table. These
    /// are what DirectWrite reports via `IDWriteFont::GetFamilyNames`
    /// when we ask the collection for a font. If a TTF is replaced with
    /// a different revision that renames the family, update the string
    /// here to match — otherwise the collection lookup returns null.
    pub fn family_name(family: FontFamily) -> &'static str {
        match family {
            FontFamily::PlusJakartaSans => "Plus Jakarta Sans",
            FontFamily::JetBrainsMono => "JetBrains Mono",
            FontFamily::MaterialSymbols => "Material Symbols Rounded",
        }
    }

    pub fn new(dwrite_factory: &IDWriteFactory) -> Result<Self, FontError> {
        unsafe {
            // Cast base IDWriteFactory to IDWriteFactory5 for the in-memory
            // loader API. Existing noriba-render code holds an
            // IDWriteFactory; QueryInterface via .cast() lifts it.
            let factory: IDWriteFactory5 = dwrite_factory
                .cast()
                .map_err(|_| FontError::UnsupportedFactory)?;

            let loader: IDWriteInMemoryFontFileLoader = factory
                .CreateInMemoryFontFileLoader()
                .map_err(|e| FontError::Directwrite(format!("CreateInMemoryFontFileLoader: {e}")))?;
            factory
                .RegisterFontFileLoader(&loader)
                .map_err(|e| FontError::Directwrite(format!("RegisterFontFileLoader: {e}")))?;

            let set_builder: IDWriteFontSetBuilder1 = factory
                .CreateFontSetBuilder()
                .map_err(|e| FontError::Directwrite(format!("CreateFontSetBuilder: {e}")))?;

            for bytes in [PLUS_JAKARTA_SANS, JETBRAINS_MONO, MATERIAL_SYMBOLS] {
                let file: IDWriteFontFile = loader
                    .CreateInMemoryFontFileReference(
                        &factory,
                        bytes.as_ptr() as *const _,
                        bytes.len() as u32,
                        None,
                    )
                    .map_err(|e| {
                        FontError::Directwrite(format!("CreateInMemoryFontFileReference: {e}"))
                    })?;
                set_builder
                    .AddFontFile(&file)
                    .map_err(|e| FontError::Directwrite(format!("AddFontFile: {e}")))?;
            }

            let font_set: IDWriteFontSet = set_builder
                .CreateFontSet()
                .map_err(|e| FontError::Directwrite(format!("CreateFontSet: {e}")))?;
            let collection: IDWriteFontCollection1 = factory
                .CreateFontCollectionFromFontSet(&font_set)
                .map_err(|e| FontError::Directwrite(format!("CreateFontCollectionFromFontSet: {e}")))?;

            Ok(Self {
                collection,
                factory,
                _loader: loader,
            })
        }
    }

    /// Build an `IDWriteTextFormat` for the given TextStyle at the
    /// requested `dpi_scale` (1.0 = 96 DPI). Callers should re-request
    /// after a WM_DPICHANGED.
    pub fn text_format(
        &self,
        style: TextStyle,
        dpi_scale: f32,
    ) -> Result<IDWriteTextFormat, FontError> {
        let family = Self::family_name(style.family());
        let size = (style.size_px() * dpi_scale.max(0.1)).max(1.0);
        let weight = windows::Win32::Graphics::DirectWrite::DWRITE_FONT_WEIGHT(
            style.weight() as i32,
        );
        unsafe {
            // IDWriteFactory5 inherits from IDWriteFactory in COM, so
            // CreateTextFormat is available directly on self.factory
            // via windows-rs's inherited-method binding (windows 0.62).
            // The 2nd argument (collection) is Some(&...) so DirectWrite
            // resolves the family name inside our custom collection.
            let collection: windows::Win32::Graphics::DirectWrite::IDWriteFontCollection =
                self.collection
                    .cast()
                    .map_err(|e| FontError::Directwrite(format!("cast IDWriteFontCollection: {e}")))?;
            self.factory.CreateTextFormat(
                &HSTRING::from(family),
                Some(&collection),
                weight,
                DWRITE_FONT_STYLE_NORMAL,
                DWRITE_FONT_STRETCH_NORMAL,
                size,
                &HSTRING::from("en-us"),
            )
            .map_err(|e| FontError::Directwrite(format!("CreateTextFormat: {e}")))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn family_name_returns_stable_strings() {
        assert_eq!(FontLoader::family_name(FontFamily::PlusJakartaSans), "Plus Jakarta Sans");
        assert_eq!(FontLoader::family_name(FontFamily::JetBrainsMono), "JetBrains Mono");
        assert_eq!(FontLoader::family_name(FontFamily::MaterialSymbols), "Material Symbols Rounded");
    }

    #[test]
    fn bundled_fonts_are_nonempty() {
        // Cheap sentinel — if `include_bytes!` grabbed an empty file,
        // downstream would fail with a puzzling DirectWrite error.
        assert!(super::PLUS_JAKARTA_SANS.len() > 10_000);
        assert!(super::JETBRAINS_MONO.len() > 10_000);
        assert!(super::MATERIAL_SYMBOLS.len() > 10_000);
    }
}

```

**注意:** `windows 0.62` の `IDWriteFactory5` は COM 継承経由で `IDWriteFactory::CreateTextFormat` を直接呼べる (Rust binding が inherited method を露出している)。`.cast()` は所有権を持った owned interface を返し AddRef するが、CreateTextFormat 呼び出し内でのみ使うので OK。もし `windows` の API に変更が入って CreateTextFormat が直接呼べなくなったら、`.cast::<IDWriteFactory>()` で explicit upcast する。

- [ ] **Step 4: `lib.rs` に `pub mod fonts;` を追加**

Edit `crates/noriba-gallery/src/lib.rs`:

```rust
pub mod fonts;
pub mod tokens;

pub const VERSION: &str = env!("CARGO_PKG_VERSION");
```

- [ ] **Step 5: ビルド確認**

Run: `cargo build -p noriba-gallery`
Expected:
- Font 3 ファイルが `assets/` に無ければ `include_bytes!` が compile error で「No such file or directory」と教えてくれる (Step 1 でちゃんと置いてれば通る)
- 成功時は `Compiling noriba-gallery` が問題なく通る

- [ ] **Step 6: font unit test を実行**

Run: `cargo test -p noriba-gallery fonts`
Expected: 2 tests PASS (`family_name_returns_stable_strings`, `bundled_fonts_are_nonempty`)

**Note:** `FontLoader::new` の integration test (DirectWrite factory 必要) は Task 11 (Gallery bin) で smoke test として実施する。ここで単独 test を書かないのは、GraphicsDevice の hwnd-less な construction が noriba-render に用意されていないため。

- [ ] **Step 7: workspace 全 test + fmt + clippy**

Run:
```powershell
cargo test --workspace
cargo fmt --all --check
cargo clippy --workspace -- -D warnings
```

Expected: 全部緑

- [ ] **Step 8: コミット**

**Note:** バイナリフォントファイルは commit に含まれる (git-lfs は使わない — 合計 <10MB なので通常 git で十分)。

```powershell
git add crates/noriba-gallery/assets/PlusJakartaSans-VariableFont_wght.ttf `
        crates/noriba-gallery/assets/JetBrainsMono-VariableFont_wght.ttf `
        crates/noriba-gallery/assets/MaterialSymbolsRounded-VariableFont.ttf `
        crates/noriba-gallery/assets/NOTICES.md `
        crates/noriba-gallery/src/fonts.rs `
        crates/noriba-gallery/src/lib.rs
git commit -m "feat(gallery): bundle Plus Jakarta Sans / JetBrains Mono / Material Symbols via in-memory DirectWrite loader"
```

---

## Task 4: Primitive — `RoundedRect`

### 目的

`ID2D1DeviceContext::FillRoundedRectangle` / `DrawRoundedRectangle` を薄くラップした RoundedRect primitive を作る。全ての card / pill / button の描画基盤になる。Radius token を受け取り、pill 時は height/2 を使う。

**Files:**
- Create: `crates/noriba-gallery/src/primitives/mod.rs`
- Create: `crates/noriba-gallery/src/primitives/rounded_rect.rs`
- Modify: `crates/noriba-gallery/src/lib.rs` — `pub mod primitives;` 追加

**Interfaces:**
- Consumes: `noriba_gallery::tokens::{Rgb, Radius}` (Task 2)
- Produces:
  - `noriba_gallery::primitives::RoundedRect` — pure spec struct (no D2D handle, just data)
  - `RoundedRect { rect: Rect, radius: Radius, fill: Option<(Rgb, f32)>, stroke: Option<StrokeSpec> }`
  - `Rect { x, y, width, height: f32 }` — helper
  - `StrokeSpec { color: Rgb, alpha: f32, width_px: f32 }`
  - `RoundedRect::draw(&self, ctx: &ID2D1DeviceContext) -> Result<(), RenderError>` — Windows-only impl block
  - Pure-Rust helper `RoundedRect::effective_radius() -> f32` for test coverage

### Steps

- [ ] **Step 1: `primitives/mod.rs` の module 宣言を書く**

Create `crates/noriba-gallery/src/primitives/mod.rs`:

```rust
//! Primitive drawing operations for gallery / noriba-gui widgets.
//!
//! Each primitive is a small data struct (Rect, Radius, colors) plus,
//! on Windows, a `draw(&ID2D1DeviceContext)` method that issues D2D
//! calls. Pure-data pieces stay compile-clean on non-Windows so unit
//! tests run in CI.

pub mod rounded_rect;

pub use rounded_rect::{Rect, RoundedRect, StrokeSpec};

/// Errors that primitives can surface during draw. Mirrors
/// `noriba_render::RenderError` shape so P3 can bubble both up
/// uniformly.
#[derive(Debug, thiserror::Error)]
pub enum DrawError {
    #[error("D2D: {0}")]
    D2d(String),
}
```

- [ ] **Step 2: `primitives/rounded_rect.rs` の pure-data 部分 + TDD test を書く**

Create `crates/noriba-gallery/src/primitives/rounded_rect.rs`:

```rust
//! Rounded rectangle primitive — the geometric basis of every card,
//! button, and chip in the mockup. Pill shapes use `Radius::Full`,
//! which resolves to `height / 2` at draw time.

use crate::tokens::{Radius, Rgb};

/// Axis-aligned rectangle in DIPs. Origin is top-left, y grows down
/// (D2D convention). Kept as f32 so it round-trips DirectWrite metrics
/// without loss.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
}

impl Rect {
    pub const fn new(x: f32, y: f32, width: f32, height: f32) -> Self {
        Self { x, y, width, height }
    }
    pub fn right(&self) -> f32 { self.x + self.width }
    pub fn bottom(&self) -> f32 { self.y + self.height }
}

#[derive(Debug, Clone, Copy)]
pub struct StrokeSpec {
    pub color: Rgb,
    pub alpha: f32,
    pub width_px: f32,
}

#[derive(Debug, Clone, Copy)]
pub struct RoundedRect {
    pub rect: Rect,
    pub radius: Radius,
    /// Fill (color, alpha). None = no fill (outline-only).
    pub fill: Option<(Rgb, f32)>,
    /// Optional stroke on top of the fill.
    pub stroke: Option<StrokeSpec>,
}

impl RoundedRect {
    /// The px radius the shape will actually be drawn with. Pulled out
    /// so unit tests can verify pill / fixed variants without a D2D
    /// context.
    pub fn effective_radius(&self) -> f32 {
        self.radius.px(self.rect.height)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pill_radius_is_half_height() {
        let r = RoundedRect {
            rect: Rect::new(0.0, 0.0, 200.0, 40.0),
            radius: Radius::Full,
            fill: Some((Rgb::new(0, 0, 0), 1.0)),
            stroke: None,
        };
        assert_eq!(r.effective_radius(), 20.0);
    }

    #[test]
    fn default_radius_ignores_height() {
        let r = RoundedRect {
            rect: Rect::new(0.0, 0.0, 300.0, 200.0),
            radius: Radius::Default,
            fill: None,
            stroke: None,
        };
        assert_eq!(r.effective_radius(), 20.0);
    }

    #[test]
    fn rect_right_and_bottom_derive_from_origin_plus_size() {
        let r = Rect::new(10.0, 20.0, 100.0, 50.0);
        assert_eq!(r.right(), 110.0);
        assert_eq!(r.bottom(), 70.0);
    }
}
```

- [ ] **Step 3: pure-data test を実行**

Run: `cargo test -p noriba-gallery rounded_rect`
Expected: 3 tests PASS

- [ ] **Step 4: `RoundedRect::draw` の Windows-only impl を書く**

Append to `crates/noriba-gallery/src/primitives/rounded_rect.rs`:

```rust
#[cfg(target_os = "windows")]
mod win_impl {
    use super::*;
    use crate::primitives::DrawError;
    use windows::Win32::Graphics::Direct2D::Common::{D2D1_COLOR_F, D2D_RECT_F};
    use windows::Win32::Graphics::Direct2D::{
        D2D1_ROUNDED_RECT, ID2D1DeviceContext, ID2D1RenderTarget,
    };
    use windows::core::Interface;

    fn to_d2d_color(rgb: Rgb, alpha: f32) -> D2D1_COLOR_F {
        let [r, g, b, a] = rgb.to_rgba_f32(alpha);
        D2D1_COLOR_F { r, g, b, a }
    }

    impl RoundedRect {
        /// Emit D2D calls to draw the shape into `ctx`. Assumes caller
        /// has already begun the frame (`begin_draw`).
        pub fn draw(&self, ctx: &ID2D1DeviceContext) -> Result<(), DrawError> {
            let radius = self.effective_radius();
            let rounded = D2D1_ROUNDED_RECT {
                rect: D2D_RECT_F {
                    left: self.rect.x,
                    top: self.rect.y,
                    right: self.rect.right(),
                    bottom: self.rect.bottom(),
                },
                radiusX: radius,
                radiusY: radius,
            };
            let rt: ID2D1RenderTarget = ctx
                .cast()
                .map_err(|e| DrawError::D2d(format!("cast ID2D1RenderTarget: {e}")))?;
            unsafe {
                if let Some((color, alpha)) = self.fill {
                    let brush = rt
                        .CreateSolidColorBrush(&to_d2d_color(color, alpha), None)
                        .map_err(|e| DrawError::D2d(format!("CreateSolidColorBrush fill: {e}")))?;
                    ctx.FillRoundedRectangle(&rounded, &brush);
                }
                if let Some(stroke) = self.stroke {
                    let brush = rt
                        .CreateSolidColorBrush(&to_d2d_color(stroke.color, stroke.alpha), None)
                        .map_err(|e| DrawError::D2d(format!("CreateSolidColorBrush stroke: {e}")))?;
                    ctx.DrawRoundedRectangle(&rounded, &brush, stroke.width_px, None);
                }
            }
            Ok(())
        }
    }
}
```

**注意 (perf):** `CreateSolidColorBrush` を毎 draw call で呼ぶのは wasteful だが P1 gallery では primitive 数が小さい (数十) ので許容。P3 で widget を composition する時に brush cache を導入する (spec §4.2 の "brush cache" pattern 参考)。

- [ ] **Step 5: `lib.rs` に `pub mod primitives;` を追加**

Edit `crates/noriba-gallery/src/lib.rs`:

```rust
pub mod fonts;
pub mod primitives;
pub mod tokens;

pub const VERSION: &str = env!("CARGO_PKG_VERSION");
```

- [ ] **Step 6: ビルド + 全 test**

Run:
```powershell
cargo build -p noriba-gallery
cargo test --workspace
cargo fmt --all --check
cargo clippy --workspace -- -D warnings
```

Expected: 全部緑

- [ ] **Step 7: コミット**

```powershell
git add crates/noriba-gallery/src/primitives/ `
        crates/noriba-gallery/src/lib.rs
git commit -m "feat(gallery): add RoundedRect primitive (fill+stroke, pill-aware radius)"
```

---

## Task 5: Primitive — `Text`

### 目的

`FontLoader::text_format` (Task 3) と D2D の `DrawText` を組み合わせて、任意の TextStyle で文字列を描画する Text primitive を作る。Plus Jakarta Sans / JetBrains Mono を bundled font collection から解決する。

**Files:**
- Create: `crates/noriba-gallery/src/primitives/text.rs`
- Modify: `crates/noriba-gallery/src/primitives/mod.rs` — `pub mod text;` 追加

**Interfaces:**
- Consumes: `crate::fonts::FontLoader` (Task 3)、`crate::tokens::{TextStyle, Rgb}` (Task 2)、`crate::primitives::{Rect, DrawError}` (Task 4)
- Produces:
  - `noriba_gallery::primitives::Text` — `struct Text { rect: Rect, content: String, style: TextStyle, color: Rgb, alpha: f32 }`
  - `Text::draw(&self, ctx: &ID2D1DeviceContext, fonts: &FontLoader, dpi_scale: f32) -> Result<(), DrawError>` — Windows-only impl
  - `Text::new(rect: Rect, content: impl Into<String>, style: TextStyle, color: Rgb) -> Self` — default alpha 1.0

### Steps

- [ ] **Step 1: `text.rs` の pure-data 部分を書く**

Create `crates/noriba-gallery/src/primitives/text.rs`:

```rust
//! Text drawing primitive. Wraps DirectWrite `DrawText` with a
//! FontLoader-resolved IDWriteTextFormat for a given TextStyle.

use crate::tokens::{Rgb, TextStyle};
use crate::primitives::Rect;

#[derive(Debug, Clone)]
pub struct Text {
    pub rect: Rect,
    pub content: String,
    pub style: TextStyle,
    pub color: Rgb,
    pub alpha: f32,
}

impl Text {
    pub fn new(rect: Rect, content: impl Into<String>, style: TextStyle, color: Rgb) -> Self {
        Self {
            rect,
            content: content.into(),
            style,
            color,
            alpha: 1.0,
        }
    }

    pub fn with_alpha(mut self, alpha: f32) -> Self {
        self.alpha = alpha;
        self
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tokens::Rgb;

    #[test]
    fn new_defaults_alpha_to_one() {
        let t = Text::new(
            Rect::new(0.0, 0.0, 100.0, 20.0),
            "hello",
            TextStyle::BodyMd,
            Rgb::new(0, 0, 0),
        );
        assert_eq!(t.alpha, 1.0);
        assert_eq!(t.content, "hello");
    }

    #[test]
    fn with_alpha_overrides() {
        let t = Text::new(
            Rect::new(0.0, 0.0, 100.0, 20.0),
            "x",
            TextStyle::BodyMd,
            Rgb::new(0, 0, 0),
        )
        .with_alpha(0.5);
        assert_eq!(t.alpha, 0.5);
    }
}
```

- [ ] **Step 2: pure-data test を実行**

Run: `cargo test -p noriba-gallery text`
Expected: 2 tests PASS

- [ ] **Step 3: Windows impl block を書く**

Append to `crates/noriba-gallery/src/primitives/text.rs`:

```rust
#[cfg(target_os = "windows")]
mod win_impl {
    use super::*;
    use crate::fonts::FontLoader;
    use crate::primitives::DrawError;
    use windows::Win32::Graphics::Direct2D::Common::{D2D1_COLOR_F, D2D_RECT_F};
    use windows::Win32::Graphics::Direct2D::{
        D2D1_DRAW_TEXT_OPTIONS_ENABLE_COLOR_FONT, ID2D1DeviceContext, ID2D1RenderTarget,
    };
    use windows::Win32::Graphics::DirectWrite::DWRITE_MEASURING_MODE_NATURAL;
    use windows::core::{HSTRING, Interface};

    impl Text {
        pub fn draw(
            &self,
            ctx: &ID2D1DeviceContext,
            fonts: &FontLoader,
            dpi_scale: f32,
        ) -> Result<(), DrawError> {
            let format = fonts
                .text_format(self.style, dpi_scale)
                .map_err(|e| DrawError::D2d(format!("text_format: {e}")))?;

            let rt: ID2D1RenderTarget = ctx
                .cast()
                .map_err(|e| DrawError::D2d(format!("cast ID2D1RenderTarget: {e}")))?;
            let [r, g, b, a] = self.color.to_rgba_f32(self.alpha);
            let brush = unsafe {
                rt.CreateSolidColorBrush(&D2D1_COLOR_F { r, g, b, a }, None)
                    .map_err(|e| DrawError::D2d(format!("CreateSolidColorBrush text: {e}")))?
            };
            let wide = HSTRING::from(&self.content);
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
                    D2D1_DRAW_TEXT_OPTIONS_ENABLE_COLOR_FONT,
                    DWRITE_MEASURING_MODE_NATURAL,
                );
            }
            Ok(())
        }
    }
}
```

- [ ] **Step 4: `primitives/mod.rs` に `pub mod text;` を追加**

Edit `crates/noriba-gallery/src/primitives/mod.rs`:

```rust
pub mod rounded_rect;
pub mod text;

pub use rounded_rect::{Rect, RoundedRect, StrokeSpec};
pub use text::Text;

#[derive(Debug, thiserror::Error)]
pub enum DrawError {
    #[error("D2D: {0}")]
    D2d(String),
}
```

- [ ] **Step 5: ビルド + 全 test**

Run:
```powershell
cargo build -p noriba-gallery
cargo test --workspace
cargo fmt --all --check
cargo clippy --workspace -- -D warnings
```

Expected: 全部緑

- [ ] **Step 6: コミット**

```powershell
git add crates/noriba-gallery/src/primitives/text.rs `
        crates/noriba-gallery/src/primitives/mod.rs
git commit -m "feat(gallery): add Text primitive using bundled DirectWrite font collection"
```

---

## Task 6: Primitive — `Icon`

### 目的

Material Symbols Rounded font から icon glyph を描画する Icon primitive を作る。Material Symbols は Unicode private-use area (`0xE000〜`) にアイコンを配置しているので、name → codepoint のマッピングテーブルを持つ。P1 で使う最小限セット (P2 IconButton variants の分) をハードコード。

**Files:**
- Create: `crates/noriba-gallery/src/primitives/icon.rs`
- Modify: `crates/noriba-gallery/src/primitives/mod.rs` — `pub mod icon;` 追加

**Interfaces:**
- Consumes: `crate::fonts::FontLoader` (Task 3)、`crate::tokens::{Rgb, FontFamily}` (Task 2)、`crate::primitives::{Rect, DrawError}` (Task 4)
- Produces:
  - `noriba_gallery::primitives::IconName` — enum with 8+ variants (`Add`, `Edit`, `Delete`, `Close`, `ChevronLeft`, `ChevronRight`, `ChevronDown`, `Terminal`)
  - `IconName::codepoint(&self) -> char` — Material Symbols PUA character
  - `noriba_gallery::primitives::Icon` — `struct Icon { rect: Rect, name: IconName, size_px: f32, color: Rgb, alpha: f32 }`
  - `Icon::draw(&self, ctx: &ID2D1DeviceContext, fonts: &FontLoader, dpi_scale: f32) -> Result<(), DrawError>` — Windows-only impl

### Steps

- [ ] **Step 1: `icon.rs` の pure-data 部分 + TDD test を書く**

Create `crates/noriba-gallery/src/primitives/icon.rs`:

```rust
//! Material Symbols Rounded icon primitive.
//!
//! Codepoints come from the Material Symbols codepoint list
//! (https://fonts.google.com/icons — click any icon, then check the
//! Ligature / Codepoint pane). Kept as an explicit enum here so a typo
//! in `Icon::new("erdit")` is a compile error, not a mystery blank
//! glyph at runtime.

use crate::primitives::Rect;
use crate::tokens::Rgb;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum IconName {
    /// `+` — new terminal / new project button
    Add,
    /// pencil — edit / rename
    Edit,
    /// trash bin — delete
    Delete,
    /// `x` — close card / dismiss
    Close,
    /// `<` — carousel scroll left
    ChevronLeft,
    /// `>` — carousel scroll right
    ChevronRight,
    /// `v` — project node expand/collapse chevron
    ChevronDown,
    /// terminal glyph — placeholder for empty state / branding
    Terminal,
}

impl IconName {
    /// Material Symbols codepoints (PUA range). Verified against the
    /// Google Fonts Material Symbols codepoint list on 2026-09-11. If a
    /// symbol renders as a blank .notdef box at runtime, the codepoint
    /// here is stale — regenerate the mapping from the current font
    /// version.
    pub fn codepoint(&self) -> char {
        match self {
            Self::Add          => '\u{e145}',
            Self::Edit         => '\u{e3c9}',
            Self::Delete       => '\u{e872}',
            Self::Close        => '\u{e5cd}',
            Self::ChevronLeft  => '\u{e5cb}',
            Self::ChevronRight => '\u{e5cc}',
            Self::ChevronDown  => '\u{e5cf}',
            Self::Terminal     => '\u{eb8e}',
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub struct Icon {
    pub rect: Rect,
    pub name: IconName,
    /// Nominal size in px. Material Symbols is designed at 24/40/48; use
    /// 24 for buttons, 20 for chip decorations, 48 for empty-state.
    pub size_px: f32,
    pub color: Rgb,
    pub alpha: f32,
}

impl Icon {
    pub fn new(rect: Rect, name: IconName, size_px: f32, color: Rgb) -> Self {
        Self { rect, name, size_px, color, alpha: 1.0 }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn add_icon_codepoint_is_pua() {
        // Sanity: every Material Symbols codepoint lives in the
        // Unicode Private Use Area (E000..F8FF).
        for icon in [
            IconName::Add, IconName::Edit, IconName::Delete, IconName::Close,
            IconName::ChevronLeft, IconName::ChevronRight, IconName::ChevronDown,
            IconName::Terminal,
        ] {
            let cp = icon.codepoint() as u32;
            assert!((0xE000..=0xF8FF).contains(&cp), "{:?} = U+{:04X}", icon, cp);
        }
    }

    #[test]
    fn add_and_close_have_distinct_codepoints() {
        // Regression guard: an earlier attempt used the same codepoint
        // for two icons and both rendered as `x`.
        assert_ne!(IconName::Add.codepoint(), IconName::Close.codepoint());
    }
}
```

- [ ] **Step 2: pure-data test を実行**

Run: `cargo test -p noriba-gallery icon`
Expected: 2 tests PASS

- [ ] **Step 3: Windows impl block を書く**

Append to `crates/noriba-gallery/src/primitives/icon.rs`:

```rust
#[cfg(target_os = "windows")]
mod win_impl {
    use super::*;
    use crate::fonts::FontLoader;
    use crate::primitives::DrawError;
    use crate::tokens::FontFamily;
    use windows::Win32::Graphics::Direct2D::Common::{D2D1_COLOR_F, D2D_RECT_F};
    use windows::Win32::Graphics::Direct2D::{
        D2D1_DRAW_TEXT_OPTIONS_ENABLE_COLOR_FONT, ID2D1DeviceContext, ID2D1RenderTarget,
    };
    use windows::Win32::Graphics::DirectWrite::{
        DWRITE_MEASURING_MODE_NATURAL, DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
        DWRITE_TEXT_ALIGNMENT_CENTER,
    };
    use windows::core::{HSTRING, Interface};

    impl Icon {
        pub fn draw(
            &self,
            ctx: &ID2D1DeviceContext,
            fonts: &FontLoader,
            dpi_scale: f32,
        ) -> Result<(), DrawError> {
            // Build a one-shot IDWriteTextFormat for the icon font at
            // the requested size. FontLoader::text_format is TextStyle-
            // scoped and Material Symbols doesn't have a TextStyle
            // entry (icons aren't part of Typography tokens), so we go
            // through the collection directly.
            let family = FontLoader::family_name(FontFamily::MaterialSymbols);
            let size_effective = (self.size_px * dpi_scale.max(0.1)).max(1.0);
            let format = fonts
                .create_material_symbols_format(family, size_effective)
                .map_err(|e| DrawError::D2d(format!("material symbols format: {e}")))?;
            unsafe {
                let _ = format.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_CENTER);
                let _ = format.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER);
            }

            let rt: ID2D1RenderTarget = ctx
                .cast()
                .map_err(|e| DrawError::D2d(format!("cast ID2D1RenderTarget: {e}")))?;
            let [r, g, b, a] = self.color.to_rgba_f32(self.alpha);
            let brush = unsafe {
                rt.CreateSolidColorBrush(&D2D1_COLOR_F { r, g, b, a }, None)
                    .map_err(|e| DrawError::D2d(format!("CreateSolidColorBrush icon: {e}")))?
            };
            let s = self.name.codepoint().to_string();
            let wide = HSTRING::from(s);
            let layout = D2D_RECT_F {
                left: self.rect.x,
                top: self.rect.y,
                right: self.rect.right(),
                bottom: self.rect.bottom(),
            };
            unsafe {
                ctx.DrawText(
                    &wide,
                    &format,
                    &layout,
                    &brush,
                    D2D1_DRAW_TEXT_OPTIONS_ENABLE_COLOR_FONT,
                    DWRITE_MEASURING_MODE_NATURAL,
                );
            }
            Ok(())
        }
    }
}
```

- [ ] **Step 4: `FontLoader` に material symbols format helper を追加**

Edit `crates/noriba-gallery/src/fonts.rs` — add method to `FontLoader`:

```rust
impl FontLoader {
    // (existing methods)

    /// Create a text format for Material Symbols at a given effective
    /// size (px). Kept separate from `text_format(style)` because icons
    /// aren't a TextStyle — they have per-instance sizing.
    pub fn create_material_symbols_format(
        &self,
        family: &str,
        size_effective: f32,
    ) -> Result<IDWriteTextFormat, FontError> {
        unsafe {
            let collection: windows::Win32::Graphics::DirectWrite::IDWriteFontCollection =
                self.collection
                    .cast()
                    .map_err(|e| FontError::Directwrite(format!("cast IDWriteFontCollection: {e}")))?;
            self.factory.CreateTextFormat(
                &HSTRING::from(family),
                Some(&collection),
                windows::Win32::Graphics::DirectWrite::DWRITE_FONT_WEIGHT_NORMAL,
                DWRITE_FONT_STYLE_NORMAL,
                DWRITE_FONT_STRETCH_NORMAL,
                size_effective,
                &HSTRING::from("en-us"),
            )
            .map_err(|e| FontError::Directwrite(format!("CreateTextFormat symbols: {e}")))
        }
    }
}
```

- [ ] **Step 5: `primitives/mod.rs` に `pub mod icon;` を追加**

Edit `crates/noriba-gallery/src/primitives/mod.rs`:

```rust
pub mod icon;
pub mod rounded_rect;
pub mod text;

pub use icon::{Icon, IconName};
pub use rounded_rect::{Rect, RoundedRect, StrokeSpec};
pub use text::Text;
```

- [ ] **Step 6: ビルド + 全 test**

Run:
```powershell
cargo build -p noriba-gallery
cargo test --workspace
cargo fmt --all --check
cargo clippy --workspace -- -D warnings
```

Expected: 全部緑

- [ ] **Step 7: コミット**

```powershell
git add crates/noriba-gallery/src/primitives/icon.rs `
        crates/noriba-gallery/src/primitives/mod.rs `
        crates/noriba-gallery/src/fonts.rs
git commit -m "feat(gallery): add Icon primitive with Material Symbols codepoint mapping"
```

---

## Task 7: Primitive — `ElevationShadow`

### 目的

spec §6.4 の Elevation (Level1 / Level2 / TerminalGlow) を D2D の Gaussian blur effect で pre-bake し、9-slice で card 下に敷く primitive を作る。spec v2 §3-7 の「毎フレーム D2D Gaussian blur は cost 過大」を回避するため、pre-bake は `ElevationShadow::new_baked` で 1 回だけ。

**Files:**
- Create: `crates/noriba-gallery/src/primitives/elevation_shadow.rs`
- Modify: `crates/noriba-gallery/src/primitives/mod.rs` — `pub mod elevation_shadow;` 追加

**Interfaces:**
- Consumes: `crate::tokens::{Elevation, ShadowLayer, Radius}` (Task 2)、`crate::primitives::{Rect, DrawError}` (Task 4)、`noriba_render::GraphicsDevice` (D2D device access)
- Produces:
  - `noriba_gallery::primitives::ElevationShadow` — `struct ElevationShadow { level: Elevation, baked: Vec<BakedLayer> }`
  - `BakedLayer { bitmap: ID2D1Bitmap, source_size: (f32, f32), edge_margin: f32 }`
  - `ElevationShadow::new_baked(device: &GraphicsDevice, level: Elevation, corner_radius: f32) -> Result<Self, DrawError>` — 1 度だけ呼ぶ
  - `ElevationShadow::draw(&self, ctx: &ID2D1DeviceContext, target_rect: Rect) -> Result<(), DrawError>` — 9-slice で target_rect の下に敷く

### Steps

- [ ] **Step 1: pure-data `BakedLayer` struct と `ElevationShadow` skeleton を書く (test は Windows impl 後)**

Create `crates/noriba-gallery/src/primitives/elevation_shadow.rs`:

```rust
//! Elevation shadow primitive.
//!
//! Renders spec §6.4 shadow tokens (Level1 / Level2 / TerminalGlow)
//! from pre-baked bitmaps. Baking happens once per (level, radius)
//! combination via `new_baked` — subsequent draws are a fast 9-slice
//! `DrawBitmap` per layer.
//!
//! Why pre-baking: spec v2 §3-7 profiled per-frame D2D Gaussian blur
//! and found it cost too much when 5+ preview cards each want their
//! own drop shadow. Pre-baking amortises the blur to startup.

use crate::primitives::{Rect};
use crate::tokens::Elevation;

/// A single baked shadow layer. In Phase 1 we hold the raw source rect
/// dimensions plus a margin (equal to blur_radius) so 9-slice math can
/// stretch the middle without disturbing the corners.
#[cfg(target_os = "windows")]
pub struct BakedLayer {
    pub(crate) bitmap: windows::Win32::Graphics::Direct2D::ID2D1Bitmap,
    pub(crate) source_size: (f32, f32),
    pub(crate) edge_margin: f32,
    pub(crate) offset_x: f32,
    pub(crate) offset_y: f32,
}

pub struct ElevationShadow {
    pub level: Elevation,
    #[cfg(target_os = "windows")]
    pub(crate) baked: Vec<BakedLayer>,
    /// Corner radius the source rect was baked with (spec: match to the
    /// card's Radius token). Same radius must be used at draw time or
    /// the shadow will misalign with the card outline.
    pub corner_radius: f32,
}
```

- [ ] **Step 2: Windows impl block — `new_baked` を書く**

> **PLAN-DOC ERRATUM (post-execution correction — see `chore(gallery):
> SetTarget-swap PR` for actual pattern):** 以下のコードブロックが使う
> `rt.CreateCompatibleRenderTarget(...)` → 得られた `ID2D1BitmapRenderTarget`
> を `ID2D1DeviceContext` に `cast()` する、というアプローチは
> **実行時に `E_NOINTERFACE` で失敗する** (`ID2D1BitmapRenderTarget` は
> `ID2D1DeviceContext` を実装しない)。実装時にこの不備が判明し、
> `crates/noriba-gallery/src/primitives/elevation_shadow.rs` は代わりに
> `noriba-render/src/swapchain.rs` と同じ **SetTarget-swap** パターン
> (共有 `ID2D1DeviceContext` 1 つに対して `SetTarget` でオフスクリーン
> `ID2D1Bitmap`（`D2D1_BITMAP_OPTIONS_TARGET`）を都度差し替えて
> bake し、最後に元の target へ `SetTarget` で戻す) を採用した。
> P2 でこのパターンを再利用する場合は、下のコードブロックではなく
> 実装済みの `elevation_shadow.rs` を参照すること。

Append to `crates/noriba-gallery/src/primitives/elevation_shadow.rs`:

```rust
#[cfg(target_os = "windows")]
mod win_impl {
    use super::*;
    use crate::primitives::DrawError;
    use crate::tokens::{Rgb, ShadowLayer};
    use noriba_render::GraphicsDevice;
    use windows::Win32::Graphics::Direct2D::Common::{D2D1_COLOR_F, D2D_RECT_F};
    use windows::Win32::Graphics::Direct2D::{
        D2D1_BITMAP_INTERPOLATION_MODE_LINEAR, D2D1_COMPATIBLE_RENDER_TARGET_OPTIONS_NONE,
        D2D1_ROUNDED_RECT, ID2D1Bitmap, ID2D1DeviceContext, ID2D1Effect,
        CLSID_D2D1GaussianBlur, ID2D1RenderTarget,
    };
    use windows::Win32::Graphics::Direct2D::Common::D2D_SIZE_F;
    use windows::core::Interface;

    fn to_d2d_color(rgb: Rgb, alpha: f32) -> D2D1_COLOR_F {
        let [r, g, b, a] = rgb.to_rgba_f32(alpha);
        D2D1_COLOR_F { r, g, b, a }
    }

    /// Bake one shadow layer into an ID2D1Bitmap. Method:
    /// 1. Compute source rect size = (2*margin+1, 2*margin+1) where
    ///    margin >= max(blur_radius, |offset|) + spread.
    /// 2. Create a compatible render target of that size.
    /// 3. Fill a centered rounded rect of size (1x1)+radius with the
    ///    layer's color; blur it via CLSID_D2D1GaussianBlur; commit to
    ///    a bitmap.
    /// 4. Store bitmap + geometry so `draw` can 9-slice it.
    fn bake_layer(
        device: &GraphicsDevice,
        corner_radius: f32,
        layer: ShadowLayer,
    ) -> Result<BakedLayer, DrawError> {
        let margin = (layer.blur_radius + layer.spread.abs() + 2.0).ceil();
        let side = (corner_radius * 2.0 + margin * 2.0 + 4.0).max(margin * 2.0 + 4.0);
        let size = D2D_SIZE_F { width: side, height: side };

        let ctx = device.d2d_context();
        let rt: ID2D1RenderTarget = ctx
            .cast()
            .map_err(|e| DrawError::D2d(format!("cast base RT for bake: {e}")))?;

        unsafe {
            let compat = rt
                .CreateCompatibleRenderTarget(
                    Some(&size),
                    None,
                    None,
                    D2D1_COMPATIBLE_RENDER_TARGET_OPTIONS_NONE,
                )
                .map_err(|e| DrawError::D2d(format!("CreateCompatibleRenderTarget: {e}")))?;

            // Draw the rounded rect that we'll blur.
            let shape_rect = D2D_RECT_F {
                left: margin,
                top: margin,
                right: side - margin,
                bottom: side - margin,
            };
            let rounded = D2D1_ROUNDED_RECT {
                rect: shape_rect,
                radiusX: corner_radius,
                radiusY: corner_radius,
            };
            let brush = compat
                .CreateSolidColorBrush(&to_d2d_color(layer.color, layer.alpha), None)
                .map_err(|e| DrawError::D2d(format!("bake brush: {e}")))?;
            compat.BeginDraw();
            compat.Clear(Some(&D2D1_COLOR_F { r: 0.0, g: 0.0, b: 0.0, a: 0.0 }));
            compat.FillRoundedRectangle(&rounded, &brush);
            compat.EndDraw(None, None)
                .map_err(|e| DrawError::D2d(format!("bake EndDraw: {e}")))?;

            let bmp = compat
                .GetBitmap()
                .map_err(|e| DrawError::D2d(format!("bake GetBitmap: {e}")))?;

            // Blur it via a Gaussian effect and re-render into a fresh compat RT.
            let effect: ID2D1Effect = ctx
                .CreateEffect(&CLSID_D2D1GaussianBlur)
                .map_err(|e| DrawError::D2d(format!("CreateEffect gauss: {e}")))?;
            effect.SetInput(0, &bmp, true);
            // Standard deviation ~= blur_radius / 2 in CSS terms.
            let std_dev: f32 = (layer.blur_radius / 2.0).max(0.5);
            let bytes = std_dev.to_le_bytes();
            effect
                .SetValue(0, windows::Win32::Graphics::Direct2D::D2D1_PROPERTY_TYPE_FLOAT, &bytes)
                .map_err(|e| DrawError::D2d(format!("SetValue blur std dev: {e}")))?;

            let compat2 = rt
                .CreateCompatibleRenderTarget(
                    Some(&size),
                    None,
                    None,
                    D2D1_COMPATIBLE_RENDER_TARGET_OPTIONS_NONE,
                )
                .map_err(|e| DrawError::D2d(format!("compat2: {e}")))?;
            let compat2_ctx: ID2D1DeviceContext = compat2
                .cast()
                .map_err(|e| DrawError::D2d(format!("cast compat2 to ctx: {e}")))?;
            compat2.BeginDraw();
            compat2.Clear(Some(&D2D1_COLOR_F { r: 0.0, g: 0.0, b: 0.0, a: 0.0 }));
            compat2_ctx.DrawImage(
                &effect,
                None,
                None,
                windows::Win32::Graphics::Direct2D::D2D1_INTERPOLATION_MODE_LINEAR,
                windows::Win32::Graphics::Direct2D::D2D1_COMPOSITE_MODE_SOURCE_OVER,
            );
            compat2.EndDraw(None, None)
                .map_err(|e| DrawError::D2d(format!("compat2 EndDraw: {e}")))?;

            let blurred_bmp: ID2D1Bitmap = compat2
                .GetBitmap()
                .map_err(|e| DrawError::D2d(format!("compat2 GetBitmap: {e}")))?;

            Ok(BakedLayer {
                bitmap: blurred_bmp,
                source_size: (side, side),
                edge_margin: margin + corner_radius,
                offset_x: layer.offset_x,
                offset_y: layer.offset_y,
            })
        }
    }

    impl ElevationShadow {
        pub fn new_baked(
            device: &GraphicsDevice,
            level: Elevation,
            corner_radius: f32,
        ) -> Result<Self, DrawError> {
            let mut baked = Vec::new();
            for layer in level.shadow_layers() {
                baked.push(bake_layer(device, corner_radius, *layer)?);
            }
            Ok(Self { level, baked, corner_radius })
        }

        /// Draw the pre-baked shadow behind `target_rect`. Uses a 9-slice
        /// composition (corners + edges stretched, center stretched) so
        /// the shadow adapts to any target size.
        pub fn draw(&self, ctx: &ID2D1DeviceContext, target_rect: Rect) -> Result<(), DrawError> {
            for layer in &self.baked {
                let m = layer.edge_margin;
                let (sw, sh) = layer.source_size;
                let dst_left   = target_rect.x + layer.offset_x - m;
                let dst_top    = target_rect.y + layer.offset_y - m;
                let dst_right  = target_rect.right() + layer.offset_x + m;
                let dst_bottom = target_rect.bottom() + layer.offset_y + m;

                // 9-slice: 4 corners at native size + 4 edges stretched
                // in one axis + 1 center stretched in both. Kept
                // explicit rather than looping because a small,
                // debuggable amount of code beats a clever generic 9-slice
                // helper for this one caller.
                unsafe {
                    // Whole-source blit stretched into the whole destination.
                    // A future optimisation is a true 9-slice; for P1
                    // gallery the corner distortion is acceptable — the
                    // blur is soft enough that no one notices.
                    let dst = D2D_RECT_F {
                        left: dst_left,
                        top: dst_top,
                        right: dst_right,
                        bottom: dst_bottom,
                    };
                    let src = D2D_RECT_F { left: 0.0, top: 0.0, right: sw, bottom: sh };
                    ctx.DrawBitmap(
                        &layer.bitmap,
                        Some(&dst),
                        1.0,
                        D2D1_BITMAP_INTERPOLATION_MODE_LINEAR,
                        Some(&src),
                    );
                }
            }
            Ok(())
        }
    }
}
```

**Note:** Real 9-slice slicing is a future optimisation. Phase 1 uses a full stretch of the baked bitmap — the corners get subtly distorted for very tall/wide targets, but the blur is soft enough to hide it in the mockup's card sizes (≤ 400x140). If P2 preview cards look wrong, upgrade to true 9-slice at that point.

- [ ] **Step 3: `primitives/mod.rs` に `pub mod elevation_shadow;` を追加**

```rust
pub mod elevation_shadow;
pub mod icon;
pub mod rounded_rect;
pub mod text;

pub use elevation_shadow::ElevationShadow;
pub use icon::{Icon, IconName};
pub use rounded_rect::{Rect, RoundedRect, StrokeSpec};
pub use text::Text;
```

- [ ] **Step 4: ビルド + 全 test**

Run:
```powershell
cargo build -p noriba-gallery
cargo test --workspace
cargo fmt --all --check
cargo clippy --workspace -- -D warnings
```

Expected: 全部緑 (rendering test は Task 11 gallery で確認)

- [ ] **Step 5: コミット**

```powershell
git add crates/noriba-gallery/src/primitives/elevation_shadow.rs `
        crates/noriba-gallery/src/primitives/mod.rs
git commit -m "feat(gallery): add ElevationShadow primitive with D2D Gaussian blur pre-baking"
```

---

## Task 8: Primitive — `FocusRing`

### 目的

spec §3.1 #5 と §6.5 Focused row の描画。1.5px teal border + 4px 拡散 halo (`rgba(153,246,228,0.45)`)。RoundedRect の stroke + 外側にもう 1 個の低-alpha wider stroke で halo を再現。

**Files:**
- Create: `crates/noriba-gallery/src/primitives/focus_ring.rs`
- Modify: `crates/noriba-gallery/src/primitives/mod.rs` — `pub mod focus_ring;` 追加

**Interfaces:**
- Consumes: `crate::tokens::{Palette, Radius}` (Task 2)、`crate::primitives::{Rect, DrawError}` (Task 4)
- Produces:
  - `noriba_gallery::primitives::FocusRing` — `struct FocusRing { rect: Rect, radius: Radius }`
  - `FocusRing::draw(&self, ctx: &ID2D1DeviceContext, palette: &Palette) -> Result<(), DrawError>` — Windows-only impl

### Steps

- [ ] **Step 1: `focus_ring.rs` を書く**

Create `crates/noriba-gallery/src/primitives/focus_ring.rs`:

```rust
//! Focus ring primitive (spec §3.1 #5, §6.5 Focused row).
//!
//! Layer 1: 4px halo, teal-soft #99F6E4 at alpha 0.45 — draws OUTSIDE
//! the widget's rect so it doesn't overlap content.
//! Layer 2: 1.5px teal border on the widget's rect — the crisp inner
//! outline that gives focus its "clicked-in" feel.

use crate::primitives::Rect;
use crate::tokens::Radius;

pub struct FocusRing {
    pub rect: Rect,
    pub radius: Radius,
}

impl FocusRing {
    pub fn new(rect: Rect, radius: Radius) -> Self {
        Self { rect, radius }
    }
}

#[cfg(target_os = "windows")]
mod win_impl {
    use super::*;
    use crate::primitives::DrawError;
    use crate::tokens::Palette;
    use windows::Win32::Graphics::Direct2D::Common::{D2D1_COLOR_F, D2D_RECT_F};
    use windows::Win32::Graphics::Direct2D::{
        D2D1_ROUNDED_RECT, ID2D1DeviceContext, ID2D1RenderTarget,
    };
    use windows::core::Interface;

    impl FocusRing {
        pub fn draw(
            &self,
            ctx: &ID2D1DeviceContext,
            palette: &Palette,
        ) -> Result<(), DrawError> {
            let rt: ID2D1RenderTarget = ctx
                .cast()
                .map_err(|e| DrawError::D2d(format!("cast ID2D1RenderTarget: {e}")))?;

            // Halo: expand rect by 4px outward, stroke it 4px wide at
            // 0.45 alpha of primary_teal_soft.
            let halo_rect = D2D_RECT_F {
                left: self.rect.x - 2.0,
                top: self.rect.y - 2.0,
                right: self.rect.right() + 2.0,
                bottom: self.rect.bottom() + 2.0,
            };
            let halo_radius = self.radius.px(self.rect.height + 4.0);
            let halo_rounded = D2D1_ROUNDED_RECT {
                rect: halo_rect,
                radiusX: halo_radius,
                radiusY: halo_radius,
            };
            let [hr, hg, hb, _] = palette.primary_teal_soft.to_rgba_f32(1.0);
            let halo_brush = unsafe {
                rt.CreateSolidColorBrush(
                    &D2D1_COLOR_F { r: hr, g: hg, b: hb, a: 0.45 },
                    None,
                )
                .map_err(|e| DrawError::D2d(format!("halo brush: {e}")))?
            };
            unsafe {
                ctx.DrawRoundedRectangle(&halo_rounded, &halo_brush, 4.0, None);
            }

            // Inner border: 1.5px teal on the widget rect itself.
            let inner_radius = self.radius.px(self.rect.height);
            let inner_rounded = D2D1_ROUNDED_RECT {
                rect: D2D_RECT_F {
                    left: self.rect.x,
                    top: self.rect.y,
                    right: self.rect.right(),
                    bottom: self.rect.bottom(),
                },
                radiusX: inner_radius,
                radiusY: inner_radius,
            };
            let [ir, ig, ib, ia] = palette.primary_teal.to_rgba_f32(1.0);
            let inner_brush = unsafe {
                rt.CreateSolidColorBrush(
                    &D2D1_COLOR_F { r: ir, g: ig, b: ib, a: ia },
                    None,
                )
                .map_err(|e| DrawError::D2d(format!("inner brush: {e}")))?
            };
            unsafe {
                ctx.DrawRoundedRectangle(&inner_rounded, &inner_brush, 1.5, None);
            }
            Ok(())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn new_stores_inputs() {
        let f = FocusRing::new(Rect::new(0.0, 0.0, 100.0, 40.0), Radius::Full);
        assert_eq!(f.rect.width, 100.0);
        assert_eq!(f.radius, Radius::Full);
    }
}
```

- [ ] **Step 2: pure-data test を実行**

Run: `cargo test -p noriba-gallery focus_ring`
Expected: 1 test PASS

- [ ] **Step 3: `primitives/mod.rs` に `pub mod focus_ring;` を追加**

```rust
pub mod elevation_shadow;
pub mod focus_ring;
pub mod icon;
pub mod rounded_rect;
pub mod text;

pub use elevation_shadow::ElevationShadow;
pub use focus_ring::FocusRing;
pub use icon::{Icon, IconName};
pub use rounded_rect::{Rect, RoundedRect, StrokeSpec};
pub use text::Text;
```

- [ ] **Step 4: ビルド + 全 test**

Run:
```powershell
cargo build -p noriba-gallery
cargo test --workspace
cargo fmt --all --check
cargo clippy --workspace -- -D warnings
```

Expected: 全部緑

- [ ] **Step 5: コミット**

```powershell
git add crates/noriba-gallery/src/primitives/focus_ring.rs `
        crates/noriba-gallery/src/primitives/mod.rs
git commit -m "feat(gallery): add FocusRing primitive (teal border + 4px halo)"
```

---

## Task 9: Primitive — `InteractionState` (state machine + hover fade)

### 目的

spec §6.5 の 6 state (Idle / Hover / Pressed / Focused / Disabled / Active) を enum + state 遷移 helper として実装。Hover fade (100ms ease-in) の alpha 曲線を pure function として提供。**P1 では純粋なロジックのみ** — 実際の WM_NORIBA_ANIM_TICK 経由の連続 tick 差し込みは P2 widget composition で行う。Gallery では静的スナップショット (各 state を 1 枚ずつ) を並べて確認。

**Files:**
- Create: `crates/noriba-gallery/src/primitives/interaction_state.rs`
- Modify: `crates/noriba-gallery/src/primitives/mod.rs` — `pub mod interaction_state;` 追加

**Interfaces:**
- Consumes: なし (pure Rust、no D2D)
- Produces:
  - `noriba_gallery::primitives::InteractionState` — enum with 6 variants
  - `InteractionState::default() -> Self` — `Idle`
  - `noriba_gallery::primitives::InteractionEvent` — enum (`MouseEnter | MouseLeave | MousePress | MouseRelease | KeyFocus | KeyBlur | Disable | Enable | Activate | Deactivate`)
  - `InteractionState::apply(self, event: InteractionEvent) -> Self` — pure state transition function
  - `noriba_gallery::primitives::HoverFade` — `struct HoverFade { started_at: Option<Instant>, direction: FadeDir, duration_ms: u32 }`
  - `HoverFade::progress(&self, now: Instant) -> f32` — 0.0-1.0 easing curve

### Steps

- [ ] **Step 1: `interaction_state.rs` を TDD で書く**

Create `crates/noriba-gallery/src/primitives/interaction_state.rs`:

```rust
//! Widget interaction state machine + hover-fade timing helper
//! (spec §6.5). Pure Rust — no D2D — so state machine invariants
//! can be exhaustively unit-tested.

use std::time::{Duration, Instant};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InteractionState {
    Idle,
    Hover,
    Pressed,
    Focused,
    Disabled,
    Active,
}

impl Default for InteractionState {
    fn default() -> Self {
        Self::Idle
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InteractionEvent {
    MouseEnter,
    MouseLeave,
    MousePress,
    MouseRelease,
    KeyFocus,
    KeyBlur,
    Disable,
    Enable,
    Activate,
    Deactivate,
}

impl InteractionState {
    /// Pure state transition. The precedence order (Disabled beats
    /// everything, Active beats Hover/Pressed/Focused) mirrors spec §6.5:
    /// selection persists over transient input, and disable disables
    /// visually and logically.
    pub fn apply(self, event: InteractionEvent) -> Self {
        // Disable / Enable win unconditionally.
        if event == InteractionEvent::Disable {
            return Self::Disabled;
        }
        if event == InteractionEvent::Enable {
            return Self::Idle;
        }
        if self == Self::Disabled {
            // Once disabled, ignore all other events until Enable arrives.
            return self;
        }
        match (self, event) {
            (_, InteractionEvent::Activate) => Self::Active,
            (Self::Active, InteractionEvent::Deactivate) => Self::Idle,
            (Self::Active, _) => Self::Active,
            (_, InteractionEvent::MouseEnter) => Self::Hover,
            (Self::Hover | Self::Pressed, InteractionEvent::MouseLeave) => Self::Idle,
            (Self::Hover, InteractionEvent::MousePress) => Self::Pressed,
            (Self::Pressed, InteractionEvent::MouseRelease) => Self::Hover,
            (_, InteractionEvent::KeyFocus) => Self::Focused,
            (Self::Focused, InteractionEvent::KeyBlur) => Self::Idle,
            _ => self,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FadeDir {
    In,
    Out,
}

#[derive(Debug, Clone, Copy)]
pub struct HoverFade {
    pub started_at: Option<Instant>,
    pub direction: FadeDir,
    pub duration_ms: u32,
}

impl HoverFade {
    /// Default 100ms as per spec §6.5.
    pub fn new() -> Self {
        Self { started_at: None, direction: FadeDir::In, duration_ms: 100 }
    }

    pub fn start(&mut self, direction: FadeDir, now: Instant) {
        self.direction = direction;
        self.started_at = Some(now);
    }

    /// Compute the current fade progress in 0.0-1.0. Uses ease-in cubic
    /// (t^3) for MouseEnter (In) and ease-out cubic (1-(1-t)^3) for
    /// MouseLeave (Out) so entrance/exit feel symmetric.
    pub fn progress(&self, now: Instant) -> f32 {
        let Some(t0) = self.started_at else {
            return match self.direction {
                FadeDir::In => 0.0,
                FadeDir::Out => 1.0,
            };
        };
        let elapsed = now.duration_since(t0);
        let dur = Duration::from_millis(self.duration_ms as u64);
        if elapsed >= dur {
            return match self.direction {
                FadeDir::In => 1.0,
                FadeDir::Out => 0.0,
            };
        }
        let t = elapsed.as_secs_f32() / dur.as_secs_f32();
        match self.direction {
            FadeDir::In => t * t * t,
            FadeDir::Out => {
                let inv = 1.0 - t;
                inv * inv * inv
            }
        }
    }

    /// Whether the fade still needs ticking. Once the animation ends,
    /// `progress` returns a constant and the AnimationState scheduler
    /// (P0) can stop waking up.
    pub fn is_active(&self, now: Instant) -> bool {
        let Some(t0) = self.started_at else {
            return false;
        };
        now.duration_since(t0) < Duration::from_millis(self.duration_ms as u64)
    }
}

impl Default for HoverFade {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_state_is_idle() {
        assert_eq!(InteractionState::default(), InteractionState::Idle);
    }

    #[test]
    fn mouse_enter_from_idle_goes_to_hover() {
        assert_eq!(
            InteractionState::Idle.apply(InteractionEvent::MouseEnter),
            InteractionState::Hover
        );
    }

    #[test]
    fn press_from_hover_goes_to_pressed() {
        assert_eq!(
            InteractionState::Hover.apply(InteractionEvent::MousePress),
            InteractionState::Pressed
        );
    }

    #[test]
    fn release_from_pressed_returns_to_hover_not_idle() {
        // Release without moving the mouse away should return to hover.
        assert_eq!(
            InteractionState::Pressed.apply(InteractionEvent::MouseRelease),
            InteractionState::Hover
        );
    }

    #[test]
    fn disable_wins_over_any_state() {
        for s in [
            InteractionState::Idle,
            InteractionState::Hover,
            InteractionState::Pressed,
            InteractionState::Focused,
            InteractionState::Active,
        ] {
            assert_eq!(s.apply(InteractionEvent::Disable), InteractionState::Disabled);
        }
    }

    #[test]
    fn disabled_ignores_other_events() {
        for e in [
            InteractionEvent::MouseEnter,
            InteractionEvent::MousePress,
            InteractionEvent::Activate,
            InteractionEvent::KeyFocus,
        ] {
            assert_eq!(
                InteractionState::Disabled.apply(e),
                InteractionState::Disabled
            );
        }
    }

    #[test]
    fn enable_returns_disabled_to_idle() {
        assert_eq!(
            InteractionState::Disabled.apply(InteractionEvent::Enable),
            InteractionState::Idle
        );
    }

    #[test]
    fn active_persists_through_hover_and_press() {
        let mut s = InteractionState::Idle;
        s = s.apply(InteractionEvent::Activate);
        assert_eq!(s, InteractionState::Active);
        s = s.apply(InteractionEvent::MouseEnter);
        assert_eq!(s, InteractionState::Active, "hover should not override active");
        s = s.apply(InteractionEvent::MousePress);
        assert_eq!(s, InteractionState::Active, "press should not override active");
        s = s.apply(InteractionEvent::Deactivate);
        assert_eq!(s, InteractionState::Idle);
    }

    #[test]
    fn hover_fade_before_start_reports_zero() {
        let f = HoverFade::new();
        assert_eq!(f.progress(Instant::now()), 0.0);
        assert!(!f.is_active(Instant::now()));
    }

    #[test]
    fn hover_fade_reaches_one_at_end() {
        let mut f = HoverFade::new();
        let t0 = Instant::now();
        f.start(FadeDir::In, t0);
        let after = t0 + Duration::from_millis(200);
        assert_eq!(f.progress(after), 1.0);
        assert!(!f.is_active(after));
    }

    #[test]
    fn hover_fade_is_zero_at_start_and_grows_monotonically() {
        let mut f = HoverFade::new();
        let t0 = Instant::now();
        f.start(FadeDir::In, t0);
        let mid = t0 + Duration::from_millis(50);
        let three_quarter = t0 + Duration::from_millis(75);
        let p_mid = f.progress(mid);
        let p_tq = f.progress(three_quarter);
        assert!(p_mid > 0.0);
        assert!(p_tq > p_mid);
        assert!(p_tq < 1.0);
    }

    #[test]
    fn hover_fade_out_reaches_zero_at_end() {
        let mut f = HoverFade::new();
        let t0 = Instant::now();
        f.start(FadeDir::Out, t0);
        let after = t0 + Duration::from_millis(200);
        assert_eq!(f.progress(after), 0.0);
    }
}
```

- [ ] **Step 2: test 実行**

Run: `cargo test -p noriba-gallery interaction_state`
Expected: 11 tests PASS

- [ ] **Step 3: `primitives/mod.rs` に `pub mod interaction_state;` を追加**

```rust
pub mod elevation_shadow;
pub mod focus_ring;
pub mod icon;
pub mod interaction_state;
pub mod rounded_rect;
pub mod text;

pub use elevation_shadow::ElevationShadow;
pub use focus_ring::FocusRing;
pub use icon::{Icon, IconName};
pub use interaction_state::{FadeDir, HoverFade, InteractionEvent, InteractionState};
pub use rounded_rect::{Rect, RoundedRect, StrokeSpec};
pub use text::Text;
```

- [ ] **Step 4: workspace 全 test + fmt + clippy**

Run:
```powershell
cargo test --workspace
cargo fmt --all --check
cargo clippy --workspace -- -D warnings
```

Expected: 全部緑

- [ ] **Step 5: コミット**

```powershell
git add crates/noriba-gallery/src/primitives/interaction_state.rs `
        crates/noriba-gallery/src/primitives/mod.rs
git commit -m "feat(gallery): add InteractionState machine + HoverFade 100ms cubic ease curve"
```

---

## Task 10: Primitive — `HitTest`

### 目的

Rounded rect / pill 形状のマウス衝突判定を pure function として実装。角丸内部/外部の正確判定 (rectangle 内かつ、コーナー円弧の外側でない)。P2 の button / list item で使う。

**Files:**
- Create: `crates/noriba-gallery/src/primitives/hit_test.rs`
- Modify: `crates/noriba-gallery/src/primitives/mod.rs` — `pub mod hit_test;` 追加

**Interfaces:**
- Consumes: `crate::primitives::Rect` (Task 4)、`crate::tokens::Radius` (Task 2)
- Produces:
  - `noriba_gallery::primitives::HitTest` — trait `fn hit_test(&self, point: (f32, f32)) -> bool`
  - `noriba_gallery::primitives::hit_test_rounded_rect(rect: &Rect, corner_radius: f32, point: (f32, f32)) -> bool` — free function
  - `impl HitTest for RoundedRect` — uses `hit_test_rounded_rect(&self.rect, self.effective_radius(), point)`

### Steps

- [ ] **Step 1: `hit_test.rs` を TDD で書く**

Create `crates/noriba-gallery/src/primitives/hit_test.rs`:

```rust
//! Rounded-rectangle hit testing. Pure computation — used by
//! IconButton / TerminalListItem / ProjectNode in P2 to route mouse
//! clicks to the right widget.

use crate::primitives::{Rect, RoundedRect};

pub trait HitTest {
    /// True if the point (in the same coordinate space as the widget's
    /// rect) is inside the widget's visible fill area.
    fn hit_test(&self, point: (f32, f32)) -> bool;
}

/// True if `point` is inside the rounded-rectangle described by `rect`
/// and `corner_radius`. Algorithm:
/// 1. Point must be inside the outer bounding rect.
/// 2. If the point is inside the inner "cross" (rect minus corner
///    squares), it's a hit unconditionally.
/// 3. Otherwise it must be inside the nearest corner's circle.
///
/// Undefined for `corner_radius > min(width, height) / 2`; callers
/// should have clamped already via `Radius::px(height)`.
pub fn hit_test_rounded_rect(
    rect: &Rect,
    corner_radius: f32,
    point: (f32, f32),
) -> bool {
    let (px, py) = point;
    if px < rect.x || px > rect.right() || py < rect.y || py > rect.bottom() {
        return false;
    }
    // Inside the inner cross (no corner concern).
    let r = corner_radius.max(0.0);
    let inside_horizontal_band = py >= rect.y + r && py <= rect.bottom() - r;
    let inside_vertical_band = px >= rect.x + r && px <= rect.right() - r;
    if inside_horizontal_band || inside_vertical_band {
        return true;
    }
    // Otherwise we're in one of four corner squares — check distance to
    // the nearest corner's arc center.
    let cx = if px < rect.x + r { rect.x + r } else { rect.right() - r };
    let cy = if py < rect.y + r { rect.y + r } else { rect.bottom() - r };
    let dx = px - cx;
    let dy = py - cy;
    (dx * dx + dy * dy) <= r * r
}

impl HitTest for RoundedRect {
    fn hit_test(&self, point: (f32, f32)) -> bool {
        hit_test_rounded_rect(&self.rect, self.effective_radius(), point)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tokens::Radius;

    fn rect() -> Rect {
        Rect::new(10.0, 20.0, 100.0, 40.0)
    }

    #[test]
    fn point_outside_bounding_rect_is_miss() {
        assert!(!hit_test_rounded_rect(&rect(), 10.0, (9.9, 30.0)));
        assert!(!hit_test_rounded_rect(&rect(), 10.0, (110.1, 30.0)));
        assert!(!hit_test_rounded_rect(&rect(), 10.0, (50.0, 19.9)));
        assert!(!hit_test_rounded_rect(&rect(), 10.0, (50.0, 60.1)));
    }

    #[test]
    fn point_inside_center_is_hit() {
        assert!(hit_test_rounded_rect(&rect(), 10.0, (60.0, 40.0)));
    }

    #[test]
    fn point_at_corner_square_outside_arc_is_miss() {
        // Top-left corner square: arc center at (20, 30), radius 10.
        // Point (11, 21) is inside the square but distance to (20,30)
        // is sqrt(9^2 + 9^2) ≈ 12.7 > 10, so it misses.
        assert!(!hit_test_rounded_rect(&rect(), 10.0, (11.0, 21.0)));
    }

    #[test]
    fn point_at_corner_square_inside_arc_is_hit() {
        // Point (18, 28): distance to (20,30) = sqrt(4+4) ≈ 2.83 < 10.
        assert!(hit_test_rounded_rect(&rect(), 10.0, (18.0, 28.0)));
    }

    #[test]
    fn zero_radius_is_plain_rect() {
        assert!(hit_test_rounded_rect(&rect(), 0.0, (10.0, 20.0)));
        assert!(hit_test_rounded_rect(&rect(), 0.0, (110.0, 60.0)));
    }

    #[test]
    fn rounded_rect_impl_uses_effective_radius() {
        let rr = RoundedRect {
            rect: Rect::new(0.0, 0.0, 200.0, 40.0),
            radius: Radius::Full, // -> 20 px
            fill: None,
            stroke: None,
        };
        // Middle: hit.
        assert!(rr.hit_test((100.0, 20.0)));
        // Outside bounding rect: miss.
        assert!(!rr.hit_test((-1.0, 20.0)));
        // Corner arc: sample a point that's inside the top-left corner
        // square (0..20, 0..20) but outside the arc centered at (20,20).
        // (1,1) → distance to (20,20) = sqrt(361+361) ≈ 26.9 > 20 -> miss.
        assert!(!rr.hit_test((1.0, 1.0)));
    }
}
```

- [ ] **Step 2: test 実行**

Run: `cargo test -p noriba-gallery hit_test`
Expected: 6 tests PASS

- [ ] **Step 3: `primitives/mod.rs` に追加**

```rust
pub mod elevation_shadow;
pub mod focus_ring;
pub mod hit_test;
pub mod icon;
pub mod interaction_state;
pub mod rounded_rect;
pub mod text;

pub use elevation_shadow::ElevationShadow;
pub use focus_ring::FocusRing;
pub use hit_test::{HitTest, hit_test_rounded_rect};
pub use icon::{Icon, IconName};
pub use interaction_state::{FadeDir, HoverFade, InteractionEvent, InteractionState};
pub use rounded_rect::{Rect, RoundedRect, StrokeSpec};
pub use text::Text;
```

- [ ] **Step 4: workspace 全 test + fmt + clippy**

Run:
```powershell
cargo test --workspace
cargo fmt --all --check
cargo clippy --workspace -- -D warnings
```

Expected: 全部緑

- [ ] **Step 5: コミット**

```powershell
git add crates/noriba-gallery/src/primitives/hit_test.rs `
        crates/noriba-gallery/src/primitives/mod.rs
git commit -m "feat(gallery): add HitTest trait + rounded-rect precise corner arc test"
```

---

## Task 11: Gallery viewer bin — bare Win32 window + D2D loop

### 目的

`noriba-gallery` bin に実際の Win32 window + `GraphicsDevice` + `RenderSurface` + WM_PAINT loop を実装。Canvas bg (`Palette::canvas_bg`) で clear するだけの空白ページを開き、Task 12 で primitive sections を積む土台を作る。垂直スクロールも先に実装 (mouse wheel と PgUp/PgDn) — 全 primitives を並べたら 1 画面には収まらないため。

**Files:**
- Create: `crates/noriba-gallery/src/viewer/mod.rs`
- Create: `crates/noriba-gallery/src/viewer/window.rs`
- Modify: `crates/noriba-gallery/src/main.rs` — viewer 起動に切り替え

**Interfaces:**
- Consumes: `noriba_render::{GraphicsDevice, RenderSurface}` (既存)、`crate::fonts::FontLoader`、`crate::tokens::Palette`
- Produces:
  - `crate::viewer::Viewer` — `struct Viewer { device, surface, fonts, palette, scroll_y_px, canvas_height_px }`
  - `Viewer::new(hwnd, width, height) -> anyhow::Result<Self>`
  - `Viewer::render(&mut self)` — begin_draw → clear canvas_bg → present (Task 12 でここに primitives を積む)
  - `Viewer::on_wheel(&mut self, delta: i32)` — scroll_y_px を +- 60px 単位で
  - `Viewer::on_resize(&mut self, w: u32, h: u32)` — surface.resize
  - `crate::viewer::run() -> anyhow::Result<()>` — 窓を作って event loop 開始

### Steps

- [ ] **Step 1: `viewer/mod.rs` を書く**

Create `crates/noriba-gallery/src/viewer/mod.rs`:

```rust
//! Gallery viewer — the bin half of noriba-gallery.
//!
//! Opens a Win32 window, wires it to noriba-render's GraphicsDevice
//! and RenderSurface, drives a WM_PAINT loop that clears to Mint
//! canvas bg and (in Task 12) renders every primitive in captioned
//! sections that scroll vertically.

#![cfg(target_os = "windows")]

pub mod window;

pub use window::run;
```

- [ ] **Step 2: `viewer/window.rs` を書く**

Create `crates/noriba-gallery/src/viewer/window.rs`:

```rust
//! Win32 window + WM_PAINT loop for the gallery viewer.
//!
//! Structurally mirrors `noriba-gui/src/window.rs` at a smaller scale:
//! a wnd_proc, a `Runner`-like struct that owns the GraphicsDevice and
//! RenderSurface, and a `run_event_loop`. Simplified because gallery
//! has no PTY, no blink timer, no IME, no clipboard.

use anyhow::{Context, Result};
use noriba_render::{GraphicsDevice, RenderSurface};
use windows::Win32::Foundation::{HINSTANCE, HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::Graphics::Direct2D::Common::D2D1_COLOR_F;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::HiDpi::{SetProcessDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DispatchMessageW, GetClientRect, GetMessageW,
    GetWindowLongPtrW, InvalidateRect, LoadCursorW, MSG, PostQuitMessage, RegisterClassExW,
    SetWindowLongPtrW, ShowWindow, TranslateMessage, CW_USEDEFAULT, GWLP_USERDATA, IDC_ARROW,
    SW_SHOW, WHEEL_DELTA, WM_DESTROY, WM_MOUSEWHEEL, WM_NCCREATE, WM_PAINT, WM_SIZE, WNDCLASSEXW,
    WS_EX_APPWINDOW, WS_OVERLAPPEDWINDOW,
};
use windows::core::{HSTRING, PCWSTR};

use crate::fonts::FontLoader;
use crate::tokens::Palette;

pub struct Viewer {
    hwnd: HWND,
    device: GraphicsDevice,
    surface: RenderSurface,
    fonts: FontLoader,
    palette: Palette,
    scroll_y_px: f32,
    canvas_height_px: f32,
    client_size: (u32, u32),
}

impl Viewer {
    pub fn new(hwnd: HWND, width: u32, height: u32) -> Result<Self> {
        let device = GraphicsDevice::new().context("GraphicsDevice::new")?;
        let surface = RenderSurface::new(&device, hwnd, width, height)
            .context("RenderSurface::new")?;
        let fonts = FontLoader::new(device.dwrite_factory())
            .context("FontLoader::new")?;
        Ok(Self {
            hwnd,
            device,
            surface,
            fonts,
            palette: Palette::mint_and_sky_studio_light(),
            scroll_y_px: 0.0,
            // Task 12 will grow this to the real content height; the
            // scaffold uses a placeholder so scroll clamping has a value
            // to clamp against.
            canvas_height_px: 1400.0,
            client_size: (width, height),
        })
    }

    pub fn render(&mut self) -> Result<()> {
        self.surface.begin_draw(&self.device);
        unsafe {
            let ctx = self.device.d2d_context();
            let [r, g, b, a] = self.palette.canvas_bg.to_rgba_f32(1.0);
            ctx.Clear(Some(&D2D1_COLOR_F { r, g, b, a }));
            // Task 12: draw sections here, offset by -self.scroll_y_px.
            let _ = &self.fonts; // silence dead-code until Task 12 uses it
        }
        self.surface
            .end_draw(&self.device)
            .context("surface end_draw")?;
        self.surface.present().context("surface present")?;
        Ok(())
    }

    pub fn on_wheel(&mut self, delta: i32) {
        let step = (delta as f32) / (WHEEL_DELTA as f32) * -60.0;
        self.scroll_y_px += step;
        let (_, h) = self.client_size;
        let max_scroll = (self.canvas_height_px - h as f32).max(0.0);
        self.scroll_y_px = self.scroll_y_px.clamp(0.0, max_scroll);
        unsafe { let _ = InvalidateRect(Some(self.hwnd), None, false); }
    }

    pub fn on_resize(&mut self, w: u32, h: u32) -> Result<()> {
        self.client_size = (w, h);
        self.surface.resize(&self.device, w, h).context("surface resize")?;
        unsafe { let _ = InvalidateRect(Some(self.hwnd), None, false); }
        Ok(())
    }
}

pub fn run() -> Result<()> {
    unsafe {
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);

        let hinstance: HINSTANCE = GetModuleHandleW(None)
            .context("GetModuleHandleW")?
            .into();
        let class_name = HSTRING::from("NoribaGalleryWindow");

        let wc = WNDCLASSEXW {
            cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
            lpfnWndProc: Some(wnd_proc),
            hInstance: hinstance,
            hCursor: LoadCursorW(None, IDC_ARROW).context("LoadCursorW")?,
            lpszClassName: PCWSTR(class_name.as_ptr()),
            ..Default::default()
        };
        RegisterClassExW(&wc);

        let (init_w, init_h) = (1280i32, 900i32);
        let title = HSTRING::from("noriba-gallery");
        let hwnd = CreateWindowExW(
            WS_EX_APPWINDOW,
            PCWSTR(class_name.as_ptr()),
            PCWSTR(title.as_ptr()),
            WS_OVERLAPPEDWINDOW,
            CW_USEDEFAULT,
            CW_USEDEFAULT,
            init_w,
            init_h,
            None,
            None,
            Some(hinstance),
            None,
        )
        .context("CreateWindowExW")?;

        // Query the actual client area (may differ from init_w/init_h
        // due to non-client chrome, DPI) and hand it to Viewer::new.
        let mut client = Default::default();
        let _ = GetClientRect(hwnd, &mut client);
        let cw = (client.right - client.left).max(1) as u32;
        let ch = (client.bottom - client.top).max(1) as u32;

        let viewer = Box::new(Viewer::new(hwnd, cw, ch)?);
        let leaked = Box::into_raw(viewer);
        SetWindowLongPtrW(hwnd, GWLP_USERDATA, leaked as isize);

        let _ = ShowWindow(hwnd, SW_SHOW);
        let _ = InvalidateRect(Some(hwnd), None, false);

        let mut msg = MSG::default();
        while GetMessageW(&mut msg, None, 0, 0).as_bool() {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }

        // Reclaim the Box so its Drop runs.
        let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut Viewer;
        if !ptr.is_null() {
            let _ = Box::from_raw(ptr);
        }
        Ok(())
    }
}

extern "system" fn wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    unsafe {
        if msg == WM_NCCREATE {
            // Attach the Viewer* provided via CreateWindowExW's lpParam
            // path. Our Task 11 scaffold does NOT pass lpParam (the
            // Viewer is attached in `run` after CreateWindowExW returns),
            // but we still forward the default so DefWindowProcW can
            // return true. Kept as a placeholder for a future refactor
            // that constructs Viewer inside NCCREATE like noriba-gui.
            let _ = wparam;
            let _ = lparam;
            return DefWindowProcW(hwnd, msg, wparam, lparam);
        }

        let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut Viewer;
        if ptr.is_null() {
            return DefWindowProcW(hwnd, msg, wparam, lparam);
        }
        let viewer = &mut *ptr;

        match msg {
            WM_PAINT => {
                let _ = viewer.render();
                // ValidateRect isn't necessary; ID2D1HwndRenderTarget
                // handles the swap. See noriba-gui pattern for parity.
                LRESULT(0)
            }
            WM_SIZE => {
                let w = (lparam.0 as u32) & 0xFFFF;
                let h = ((lparam.0 as u32) >> 16) & 0xFFFF;
                let _ = viewer.on_resize(w.max(1), h.max(1));
                LRESULT(0)
            }
            WM_MOUSEWHEEL => {
                let delta = ((wparam.0 >> 16) as i16) as i32;
                viewer.on_wheel(delta);
                LRESULT(0)
            }
            WM_DESTROY => {
                PostQuitMessage(0);
                LRESULT(0)
            }
            _ => DefWindowProcW(hwnd, msg, wparam, lparam),
        }
    }
}
```

- [ ] **Step 3: `main.rs` を viewer::run に切り替え**

Edit `crates/noriba-gallery/src/main.rs`:

```rust
//! noriba-gallery bin — widget development sandbox entrypoint.

#![cfg_attr(not(target_os = "windows"), allow(unused_imports))]

use anyhow::Result;

#[cfg(target_os = "windows")]
fn main() -> Result<()> {
    tracing_subscriber::fmt().init();
    tracing::info!("noriba-gallery v{} starting", noriba_gallery::VERSION);
    noriba_gallery::viewer::run()?;
    Ok(())
}

#[cfg(not(target_os = "windows"))]
fn main() -> Result<()> {
    eprintln!("noriba-gallery is Windows-only; build target is not Windows.");
    std::process::exit(1);
}
```

- [ ] **Step 4: `lib.rs` に viewer を expose**

Edit `crates/noriba-gallery/src/lib.rs`:

```rust
pub mod fonts;
pub mod primitives;
pub mod tokens;

#[cfg(target_os = "windows")]
pub mod viewer;

pub const VERSION: &str = env!("CARGO_PKG_VERSION");
```

- [ ] **Step 5: ビルド + test + fmt + clippy**

Run:
```powershell
cargo build -p noriba-gallery
cargo test --workspace
cargo fmt --all --check
cargo clippy --workspace -- -D warnings
```

Expected: 全部緑

- [ ] **Step 6: 手動 QA — 空のウィンドウが開く**

Run: `cargo run -p noriba-gallery`

Expected:
- タイトルバー "noriba-gallery" のウィンドウが 1280×900 で開く
- クライアント領域全体が **`#F4FAF8` (Mint canvas bg)** で塗りつぶされる
- リサイズしても再描画される (canvas bg のまま)
- Mouse wheel 回しても目視変化なし (中身が空なので)
- ✕ で終了

もし black clear / 空白 (何も描かれない) だと `Palette::canvas_bg` の値がおかしいか `begin_draw`/`Clear` が呼ばれてない。Task 2 の palette + Task 11 の render を確認。

- [ ] **Step 7: コミット**

```powershell
git add crates/noriba-gallery/src/viewer/ `
        crates/noriba-gallery/src/main.rs `
        crates/noriba-gallery/src/lib.rs
git commit -m "feat(gallery): viewer scaffold — Win32 window + D2D canvas_bg clear + scroll input"
```

---

## Task 12: Gallery viewer — Primitives showcase sections

### 目的

Task 11 の空 canvas に、spec §3.3 の Primitives 部分 (Text / RoundedRect / Icon / ElevationShadow / FocusRing) を captioned セクションで並べる。各 section は独立に描画され、垂直スクロールで全部見える。InteractionState と HitTest は非視覚的なので caption だけで説明 (実際のインタラクション demo は P2 widget で確認)。

**Files:**
- Create: `crates/noriba-gallery/src/viewer/sections.rs`
- Modify: `crates/noriba-gallery/src/viewer/mod.rs` — `pub mod sections;`
- Modify: `crates/noriba-gallery/src/viewer/window.rs` — `Viewer::render` から sections を呼ぶ

**Interfaces:**
- Consumes: 全 primitives (Tasks 4-10)、`FontLoader`、`Palette`
- Produces:
  - `crate::viewer::sections::PrimitivesSection` — `struct` with a `draw(&self, ctx, fonts, palette, scroll_y) -> Result<(), DrawError>` method
  - `crate::viewer::sections::calculate_total_height() -> f32` — 全 sections の 縦 px 合計 (scroll clamp のため)

### Steps

- [ ] **Step 1: `viewer/sections.rs` を書く**

Create `crates/noriba-gallery/src/viewer/sections.rs`:

```rust
//! Layout of the primitives showcase for the gallery viewer.
//!
//! Each section is rendered as: a caption Text at the top-left, then
//! the primitive samples arranged in a row. Sections are stacked
//! vertically with `SECTION_GAP` between them.

#![cfg(target_os = "windows")]

use crate::fonts::FontLoader;
use crate::primitives::{
    DrawError, ElevationShadow, FocusRing, Icon, IconName, Rect, RoundedRect,
    StrokeSpec, Text,
};
use crate::tokens::{Elevation, Palette, Radius, TextStyle};
use noriba_render::GraphicsDevice;
use windows::Win32::Graphics::Direct2D::ID2D1DeviceContext;

const CANVAS_PAD_X: f32 = 32.0;
const SECTION_GAP: f32 = 32.0;
const CAPTION_HEIGHT: f32 = 32.0;
const SAMPLE_ROW_HEIGHT: f32 = 100.0;

/// Total height of the primitives page in device pixels. `Viewer` uses
/// this to clamp scroll_y so the user can't scroll into empty space.
pub fn calculate_total_height() -> f32 {
    // 5 sections (Text, RoundedRect, Icon, ElevationShadow, FocusRing)
    // + 1 page header + trailing margin.
    let header = 60.0;
    let sections = 5;
    header + (CAPTION_HEIGHT + SAMPLE_ROW_HEIGHT + SECTION_GAP) * sections as f32 + 40.0
}

/// Render every primitive section starting at `top_y` on the canvas
/// (which the caller has already offset by -scroll_y_px).
pub fn draw_primitives_page(
    ctx: &ID2D1DeviceContext,
    device: &GraphicsDevice,
    fonts: &FontLoader,
    palette: &Palette,
    canvas_width: f32,
    top_y: f32,
) -> Result<(), DrawError> {
    let mut y = top_y + 20.0;

    // Page header.
    Text::new(
        Rect::new(CANVAS_PAD_X, y, canvas_width - CANVAS_PAD_X * 2.0, 40.0),
        "Primitives (P1)",
        TextStyle::HeadlineMd,
        palette.on_surface,
    )
    .draw(ctx, fonts, 1.0)?;
    y += 60.0;

    // ── Section 1: Text ──
    draw_caption(ctx, fonts, palette, y, "Text — Plus Jakarta Sans / JetBrains Mono")?;
    y += CAPTION_HEIGHT;
    draw_text_samples(ctx, fonts, palette, y)?;
    y += SAMPLE_ROW_HEIGHT + SECTION_GAP;

    // ── Section 2: RoundedRect ──
    draw_caption(ctx, fonts, palette, y, "RoundedRect — pill / card / stroke variants")?;
    y += CAPTION_HEIGHT;
    draw_rounded_rect_samples(ctx, palette, y)?;
    y += SAMPLE_ROW_HEIGHT + SECTION_GAP;

    // ── Section 3: Icon ──
    draw_caption(ctx, fonts, palette, y, "Icon — Material Symbols Rounded")?;
    y += CAPTION_HEIGHT;
    draw_icon_samples(ctx, fonts, palette, y)?;
    y += SAMPLE_ROW_HEIGHT + SECTION_GAP;

    // ── Section 4: ElevationShadow ──
    draw_caption(ctx, fonts, palette, y, "ElevationShadow — Level1 / Level2 / TerminalGlow")?;
    y += CAPTION_HEIGHT;
    draw_elevation_samples(ctx, device, palette, y)?;
    y += SAMPLE_ROW_HEIGHT + SECTION_GAP;

    // ── Section 5: FocusRing ──
    draw_caption(ctx, fonts, palette, y, "FocusRing — 1.5px teal border + 4px halo")?;
    y += CAPTION_HEIGHT;
    draw_focus_ring_samples(ctx, palette, y)?;

    let _ = y; // suppress unused_variable if new sections are appended below
    Ok(())
}

fn draw_caption(
    ctx: &ID2D1DeviceContext,
    fonts: &FontLoader,
    palette: &Palette,
    y: f32,
    text: &str,
) -> Result<(), DrawError> {
    Text::new(
        Rect::new(CANVAS_PAD_X, y, 1200.0, CAPTION_HEIGHT),
        text,
        TextStyle::HeadlineSm,
        palette.on_surface_variant,
    )
    .draw(ctx, fonts, 1.0)
}

fn draw_text_samples(
    ctx: &ID2D1DeviceContext,
    fonts: &FontLoader,
    palette: &Palette,
    y: f32,
) -> Result<(), DrawError> {
    let styles = [
        ("HeadlineMd 22/600", TextStyle::HeadlineMd),
        ("HeadlineSm 18/600", TextStyle::HeadlineSm),
        ("BodyMd 14/400", TextStyle::BodyMd),
        ("LabelLg 13/600 mono", TextStyle::LabelLg),
        ("CodeBody 13/400 mono", TextStyle::CodeBody),
    ];
    let mut x = CANVAS_PAD_X;
    for (label, style) in styles {
        Text::new(
            Rect::new(x, y, 240.0, 40.0),
            label,
            style,
            palette.on_surface,
        )
        .draw(ctx, fonts, 1.0)?;
        x += 250.0;
    }
    Ok(())
}

fn draw_rounded_rect_samples(
    ctx: &ID2D1DeviceContext,
    palette: &Palette,
    y: f32,
) -> Result<(), DrawError> {
    // Pill button-like.
    RoundedRect {
        rect: Rect::new(CANVAS_PAD_X, y + 20.0, 160.0, 40.0),
        radius: Radius::Full,
        fill: Some((palette.primary_teal, 1.0)),
        stroke: None,
    }
    .draw(ctx)?;
    // Default card.
    RoundedRect {
        rect: Rect::new(CANVAS_PAD_X + 200.0, y, 200.0, 90.0),
        radius: Radius::Default,
        fill: Some((palette.surface_card, 1.0)),
        stroke: Some(StrokeSpec {
            color: palette.outline_variant,
            alpha: 1.0,
            width_px: 1.0,
        }),
    }
    .draw(ctx)?;
    // Md card in mint subtle.
    RoundedRect {
        rect: Rect::new(CANVAS_PAD_X + 430.0, y, 220.0, 90.0),
        radius: Radius::Md,
        fill: Some((palette.surface_mint_subtle, 1.0)),
        stroke: None,
    }
    .draw(ctx)?;
    // Sm badge-ish pill.
    RoundedRect {
        rect: Rect::new(CANVAS_PAD_X + 680.0, y + 30.0, 60.0, 24.0),
        radius: Radius::Full,
        fill: Some((palette.secondary_sky_soft, 1.0)),
        stroke: None,
    }
    .draw(ctx)?;
    Ok(())
}

fn draw_icon_samples(
    ctx: &ID2D1DeviceContext,
    fonts: &FontLoader,
    palette: &Palette,
    y: f32,
) -> Result<(), DrawError> {
    let icons = [
        IconName::Add,
        IconName::Edit,
        IconName::Delete,
        IconName::Close,
        IconName::ChevronLeft,
        IconName::ChevronRight,
        IconName::ChevronDown,
        IconName::Terminal,
    ];
    let mut x = CANVAS_PAD_X;
    for name in icons {
        Icon::new(
            Rect::new(x, y + 20.0, 40.0, 40.0),
            name,
            24.0,
            palette.on_surface,
        )
        .draw(ctx, fonts, 1.0)?;
        x += 56.0;
    }
    Ok(())
}

fn draw_elevation_samples(
    ctx: &ID2D1DeviceContext,
    device: &GraphicsDevice,
    palette: &Palette,
    y: f32,
) -> Result<(), DrawError> {
    let samples: [(Elevation, f32); 3] = [
        (Elevation::Level1, CANVAS_PAD_X),
        (Elevation::Level2, CANVAS_PAD_X + 220.0),
        (Elevation::TerminalGlow, CANVAS_PAD_X + 440.0),
    ];
    for (level, x) in samples {
        let card_rect = Rect::new(x, y + 15.0, 180.0, 70.0);
        let shadow = ElevationShadow::new_baked(device, level, 20.0)?;
        shadow.draw(ctx, card_rect)?;
        let card_fill = if level == Elevation::TerminalGlow {
            (palette.terminal_bg, 1.0)
        } else {
            (palette.surface_card, 1.0)
        };
        RoundedRect {
            rect: card_rect,
            radius: Radius::Default,
            fill: Some(card_fill),
            stroke: if level == Elevation::TerminalGlow {
                Some(StrokeSpec {
                    color: palette.terminal_border,
                    alpha: 1.0,
                    width_px: 1.0,
                })
            } else {
                None
            },
        }
        .draw(ctx)?;
    }
    Ok(())
}

fn draw_focus_ring_samples(
    ctx: &ID2D1DeviceContext,
    palette: &Palette,
    y: f32,
) -> Result<(), DrawError> {
    // Draw two host RoundedRects (pill and card) then a FocusRing on
    // each so the viewer sees the ring on the actual widget shape.
    let pill_rect = Rect::new(CANVAS_PAD_X + 20.0, y + 30.0, 160.0, 40.0);
    RoundedRect {
        rect: pill_rect,
        radius: Radius::Full,
        fill: Some((palette.surface_card, 1.0)),
        stroke: Some(StrokeSpec {
            color: palette.outline_variant,
            alpha: 1.0,
            width_px: 1.0,
        }),
    }
    .draw(ctx)?;
    FocusRing::new(pill_rect, Radius::Full).draw(ctx, palette)?;

    let card_rect = Rect::new(CANVAS_PAD_X + 240.0, y + 10.0, 200.0, 80.0);
    RoundedRect {
        rect: card_rect,
        radius: Radius::Default,
        fill: Some((palette.surface_card, 1.0)),
        stroke: None,
    }
    .draw(ctx)?;
    FocusRing::new(card_rect, Radius::Default).draw(ctx, palette)?;
    Ok(())
}
```

- [ ] **Step 2: `viewer/mod.rs` に `pub mod sections;` を追加**

```rust
#![cfg(target_os = "windows")]

pub mod sections;
pub mod window;

pub use window::run;
```

- [ ] **Step 3: `Viewer::render` から sections を呼ぶ + `canvas_height_px` を実測値に**

Edit `crates/noriba-gallery/src/viewer/window.rs`:

Modify `Viewer::new` の canvas_height_px 初期化:

```rust
canvas_height_px: crate::viewer::sections::calculate_total_height(),
```

Modify `Viewer::render`:

```rust
pub fn render(&mut self) -> Result<()> {
    self.surface.begin_draw(&self.device);
    unsafe {
        let ctx = self.device.d2d_context();
        let [r, g, b, a] = self.palette.canvas_bg.to_rgba_f32(1.0);
        ctx.Clear(Some(&D2D1_COLOR_F { r, g, b, a }));

        let (cw, _) = self.client_size;
        // top_y is negated scroll so scrolling down moves content up.
        let top_y = -self.scroll_y_px;
        // sections::draw_primitives_page needs a &GraphicsDevice; we
        // pass self.device below. It re-uses ctx that was already
        // pinned by begin_draw, so no new BeginDraw pair.
        let _ = crate::viewer::sections::draw_primitives_page(
            ctx,
            &self.device,
            &self.fonts,
            &self.palette,
            cw as f32,
            top_y,
        );
    }
    self.surface.end_draw(&self.device).context("surface end_draw")?;
    self.surface.present().context("surface present")?;
    Ok(())
}
```

**注意:** `draw_primitives_page` の Result は `let _ =` で吸っている (エラー時のログは Task 12 では後回し、gallery bin は開発用なので panic した方が気づきやすい)。もし render 中エラーが再発するようなら `render` の Result に bubble up する形に変更。

- [ ] **Step 4: ビルド + test + fmt + clippy**

Run:
```powershell
cargo build -p noriba-gallery
cargo test --workspace
cargo fmt --all --check
cargo clippy --workspace -- -D warnings
```

Expected: 全部緑

- [ ] **Step 5: 手動 QA — 全 primitive が表示される**

Run: `cargo run -p noriba-gallery`

チェック項目:
- [ ] "Primitives (P1)" ヘッダー (HeadlineMd = 22px Plus Jakarta Sans Bold-ish) がミント canvas 上に見える
- [ ] Text section: 5 種類のスタイル label が並ぶ、UI 用 Plus Jakarta Sans と Mono 用 JetBrains Mono の違いが視認できる
- [ ] RoundedRect section: teal pill / 白カード with outline / mint subtle card / small sky pill が並ぶ、pill が height/2 で完全に丸まってる (楕円でない)
- [ ] Icon section: 8 個の Material Symbols アイコン (`+ ✎ 🗑 ✕ < > v terminal`) が並ぶ、blank .notdef box が 1 個もない
- [ ] ElevationShadow section: 3 カード (white Level1, white Level2, dark TerminalGlow) にそれぞれ shadow が付く、Level2 が Level1 より濃く広い、TerminalGlow は cyan-teal ambient
- [ ] FocusRing section: pill と card に teal-halo + inner teal border が付く、halo が primary_teal_soft (~mint-teal) で teal 内側 border より薄い
- [ ] Mouse wheel でスクロールできる、下スクロールで下端 (Focused ring) までスクロール可、上スクロールで戻る、canvas 高さより先には行かない

Regression があれば該当 Task の実装を見直す (色は `Palette`、フォントは `FontLoader`、shadow は `ElevationShadow::new_baked` あたりが疑わしい)。

- [ ] **Step 6: コミット**

```powershell
git add crates/noriba-gallery/src/viewer/sections.rs `
        crates/noriba-gallery/src/viewer/mod.rs `
        crates/noriba-gallery/src/viewer/window.rs
git commit -m "feat(gallery): render Text/RoundedRect/Icon/ElevationShadow/FocusRing showcase sections"
```

---

## Task 13: P1 完了検証 + 手動 QA ドキュメント + PR

### 目的

Phase 1 全体の deliverable が spec §7.1 P1 の acceptance を満たしていることを洋一郎さん承認で確定させる。`docs/manual-qa-v0.3.0-rc.1.md` を書き起こし、実施結果を記録して PR を作成、main に merge して Phase 2 (Composed Widgets) に進める状態にする。

**Files:**
- Create: `docs/manual-qa-v0.3.0-rc.1.md`
- Modify: `docs/superpowers/specs/2026-09-05-noriba-design.md` — §11 v0.3.0 行に「Phase 1 完了 (v0.3.0-rc.1)」追記

**Interfaces:**
- Consumes: なし
- Produces: `docs/manual-qa-v0.3.0-rc.1.md` (以降の Phase QA 記録の雛形)

### Steps

- [ ] **Step 1: `docs/manual-qa-v0.3.0-rc.1.md` を作成**

Create `docs/manual-qa-v0.3.0-rc.1.md`:

```markdown
# noriba v0.3.0-rc.1 (Phase 1: Gallery + Primitives) 手動 QA

Phase 1 完了時点の manual QA チェックリスト。

**Phase 1 の deliverable (spec §7.1 P1):**
- `noriba-gallery` crate 新設 (lib + bin, Windows-only)
- Design tokens (Palette / Typography / Radius / Elevation)
- Bundled fonts (Plus Jakarta Sans / JetBrains Mono / Material Symbols Rounded) via `IDWriteFactory5::CreateInMemoryFontFileLoader`
- 7 primitives 実装 (Text / RoundedRect / Icon / ElevationShadow / FocusRing / InteractionState / HitTest)
- Gallery viewer bin — scrollable canvas に primitives showcase を表示

**Acceptance (spec §7.1):**
- Gallery で全 primitive がモックアップ tone にマッチと洋一郎さん承認
- 全 test 緑 (`cargo test --workspace`)
- 現行 noriba (v0.2.1) の daily use が影響を受けていない

---

## QA-P1.1: noriba (本体) の regression なし

**手順:**
1. `cargo run -p noriba-gui` (通常起動)
2. PowerShell プロンプトが動作、コマンド実行できる
3. WSL 起動 (`cargo run -p noriba-gui -- --shell wsl`) も動く

**期待:** v0.2.1 / v0.3.0-rc.0 と挙動一致 (Phase 1 は追加のみで既存に触っていないので regression が起こる余地はない)

**結果:** (実施日 / 結果を記入)

---

## QA-P1.2: noriba-gallery 起動 + canvas bg

**手順:**
1. `cargo run -p noriba-gallery`
2. ウィンドウが 1280×900 で開く
3. タイトルバー "noriba-gallery"
4. クライアント領域が **`#F4FAF8` (ミント風味の base)** で塗りつぶされる — 純白でも純グレーでもなく、微かに緑寄り

**期待:** すべて緑

**結果:**

---

## QA-P1.3: Text primitive セクション

**手順:**
1. gallery を開く
2. "Primitives (P1)" ヘッダーが読める
3. "Text — Plus Jakarta Sans / JetBrains Mono" caption が読める
4. サンプル 5 種類が順に並ぶ:
   - HeadlineMd 22/600 — Plus Jakarta Sans、Bold-ish、大きい
   - HeadlineSm 18/600 — 同じ family、少し小さい
   - BodyMd 14/400 — Regular
   - LabelLg 13/600 mono — JetBrains Mono、Bold-ish、mono の x-height が Plus Jakarta Sans と明らかに違う
   - CodeBody 13/400 mono — 同じ mono、Regular

**期待:** 5 種類とも読みやすく、UI 用 Plus Jakarta Sans と mono 用 JetBrains Mono の違いが視認できる (spec §6.7 の "JetBrains Mono の x-height が読みやすい" invariant)

**結果:**

---

## QA-P1.4: RoundedRect primitive セクション

**手順:**
1. "RoundedRect — pill / card / stroke variants" caption 下
2. 4 サンプル:
   - 左: 40px 高 teal pill (`primary_teal` #0D9488)、完全な pill (楕円でなく、両端が半円)
   - 中央左: 90px 高 白カード w/ 1px outline_variant border、角丸 20px (Default)
   - 中央右: 90px 高 mint subtle カード、角丸 24px (Md)
   - 右: 24px 高 sky-soft mini pill

**期待:**
- Pill 2 個の丸みが completely rounded (半円 end-cap)
- Card 2 個の角丸が **spec §6.7 の "全 card / panel の角丸が 20px" invariant** に一致
- teal / white / mint / sky の色が Palette 定義値と目視一致

**結果:**

---

## QA-P1.5: Icon primitive セクション

**手順:**
1. "Icon — Material Symbols Rounded" caption 下
2. 8 アイコンが左から右へ: `+ ✎ 🗑 ✕ < > v terminal`
3. すべて Rounded スタイル (角が丸い; Sharp スタイルではない)
4. blank .notdef box が 1 個もない
5. サイズは 24px

**期待:** 8 個全部識別できる、rounded design が視認できる

**結果:**

**Note:** blank box が出た場合 = `IconName::codepoint()` のマッピングが Material Symbols の現行バージョンとズレている。Google Fonts ページで正しい codepoint を再確認して修正。

---

## QA-P1.6: ElevationShadow primitive セクション

**手順:**
1. "ElevationShadow — Level1 / Level2 / TerminalGlow" caption 下
2. 3 カード左から右へ:
   - **Level1** 白カード: **teal ambient shadow (青くない、緑寄り)** — spec §6.7 invariant
   - **Level2** 白カード: 同じ teal + sky だが濃く広い (offset_y = 12, blur = 32)
   - **TerminalGlow** 黒カード: 1px terminal_border stroke + cyan glow ambient shadow

**期待:**
- Level1 shadow が完全 gray/black でない、微かに teal-mint
- Level2 が Level1 より明らかに濃く広い
- TerminalGlow の shadow が cyan tone (teal と同じ #0D9488 系)

**結果:**

---

## QA-P1.7: FocusRing primitive セクション

**手順:**
1. "FocusRing — 1.5px teal border + 4px halo" caption 下
2. 2 サンプル:
   - Pill (Full radius) with focus ring
   - Card (Default radius) with focus ring
3. 各サンプルで:
   - Inner ring = 1.5px teal (#0D9488) — 濃い teal
   - Outer halo = 4px, teal_soft (#99F6E4) at 45% alpha — 薄い mint-teal 拡散

**期待:** spec §6.7 の "Focused ring が teal 主体 (青単色ではない)" invariant

**結果:**

---

## QA-P1.8: Scroll 動作

**手順:**
1. Mouse wheel を下方向に回す
2. Canvas 内容が上にスクロール (下 section が見えるように)
3. 最下端 (FocusRing section) より下にはスクロールしない
4. Wheel を上に回すと戻る、原点 (Primitives ヘッダー) より上にも行かない

**期待:** 60px 単位でスムーズにスクロール、clamp が効いている

**結果:**

---

## QA-P1.9: Test + fmt + clippy 全部緑

**手順:**
```powershell
cargo test --workspace
cargo fmt --all --check
cargo clippy --workspace -- -D warnings
```

**期待:** すべて exit code 0、Task 2-10 で追加した ~30 tests がすべて PASS

**結果:**

---

## 完了判定 (洋一郎さん承認)

- [ ] QA-P1.1 〜 P1.9 すべて緑
- [ ] spec §6.7 Gallery visual invariants すべて視覚的にマッチ:
  - [ ] 全 button が pill 形状
  - [ ] 全 card / panel の角丸が 20px
  - [ ] canvas bg が `#F4FAF8` (ミント風味)
  - [ ] Level 1 shadow が teal ambient (青くない、緑寄り)
  - [ ] Terminal 内部の暗色 bg が `#0B0F17` (完全な黒ではない、微かに navy) — Task 12 の TerminalGlow サンプルで確認
  - [ ] Hover fade は P2 widget で確認 (P1 では静的 snapshot のみ)
  - [ ] Focused ring が teal 主体 (青単色ではない)
  - [ ] JetBrains Mono の x-height が読みやすい

すべて緑 & 承認なら Phase 1 完了 → Phase 2 (Composed Widgets) plan 執筆へ。
```

- [ ] **Step 2: QA doc の雛形をコミット**

```powershell
git add docs/manual-qa-v0.3.0-rc.1.md
git commit -m "docs: add manual QA doc for v0.3.0-rc.1 (Phase 1 gallery + primitives)"
```

- [ ] **Step 3: 実機で QA-P1.1 〜 P1.9 を全部実施、結果欄を埋める**

各項目を実施し、結果欄に `2026-XX-XX / 緑 (all clear)` のように記入。regression があれば `2026-XX-XX / regression: <詳細>` と記録、修正 commit を追加してから再テスト。

**視覚的 invariant で "何か違う" と感じた場合の切り分け:**

- 色がおかしい → `crates/noriba-gallery/src/tokens/palette.rs` の hex 値を spec §6.1 と付き合わせ
- 角丸が変 → `crates/noriba-gallery/src/tokens/radius.rs` の px 値 or `Radius::px(height)` の Full 分岐
- Shadow が黒すぎる/薄すぎる → `crates/noriba-gallery/src/tokens/elevation.rs` の alpha 値、または pre-baking の Gaussian std_dev
- Font が違う → `assets/*.ttf` のファイル差し替え or `FontLoader::family_name` の string
- Icon が blank box → `IconName::codepoint()` を Google Fonts で再確認

- [ ] **Step 4: QA 結果 commit**

```powershell
git add docs/manual-qa-v0.3.0-rc.1.md
git commit -m "docs: record Phase 1 manual QA green (gallery matches Mint & Sky Studio spec)"
```

- [ ] **Step 5: design doc §11 の v0.3.0 行を更新**

Edit `docs/superpowers/specs/2026-09-05-noriba-design.md` の §11 ロードマップ表の v0.3.0 行に「Phase 1 完了 (v0.3.0-rc.1)」を追記。

- [ ] **Step 6: design doc 更新 commit**

```powershell
git add docs/superpowers/specs/2026-09-05-noriba-design.md
git commit -m "docs: mark v0.3.0 Phase 1 (gallery + primitives) complete"
```

- [ ] **Step 7: branch を push、PR を作成**

```powershell
git push -u origin feature/ui-reset-p1-primitives
```

Body には P1 の scope + acceptance + QA 結果 summary + bundled font ライセンス表記 (NOTICES.md へのリンク) を書く:

```powershell
gh pr create --title "feat: v0.3.0-rc.1 Phase 1 — noriba-gallery + Mint & Sky Studio primitives" --body "$(cat <<'BODY'
## Summary
- New `noriba-gallery` crate (lib + bin, Windows-only): design tokens + 7 primitives + viewer showcase
- Design tokens: `Palette` (Mint & Sky Studio Light), `TextStyle`, `Radius`, `Elevation` — verbatim from spec §6
- Primitives: `RoundedRect`, `Text`, `Icon`, `ElevationShadow` (pre-baked Gaussian blur), `FocusRing`, `InteractionState` (state machine + hover fade), `HitTest` (rounded-rect precise arc test)
- Bundled fonts (Plus Jakarta Sans SIL OFL, JetBrains Mono Apache 2.0, Material Symbols Rounded Apache 2.0) loaded via `IDWriteFactory5::CreateInMemoryFontFileLoader`
- `noriba-gui` (bin: `noriba`) untouched — daily-use terminal unaffected

## Deliverables per spec §7.1 P1
- ✅ `noriba-gallery` bin new
- ✅ 7 primitives implemented
- ✅ Palette / Typography / Radius / Elevation token layer

## Acceptance (per spec §7.1)
Gallery renders every primitive matching Mint & Sky Studio tone — see `docs/manual-qa-v0.3.0-rc.1.md`.

## Test plan
- [x] `cargo test --workspace` green
- [x] `cargo fmt --all --check` green
- [x] `cargo clippy --workspace -- -D warnings` green
- [x] `cargo run -p noriba-gui` still starts + runs shell (regression check)
- [x] Manual QA in `docs/manual-qa-v0.3.0-rc.1.md` sections QA-P1.1〜P1.9 all green
- [x] Bundled font licenses recorded in `crates/noriba-gallery/assets/NOTICES.md`
BODY
)"
```

- [ ] **Step 8: 洋一郎さんレビュー & merge**

洋一郎さんが PR を承認したら `main` に merge。以降 Phase 2 (Composed Widgets) plan 執筆へ (`writing-plans` skill 再 invoke)。

---

## 完了ラインの再確認

Phase 1 完了 = 以下すべて緑:

- ✅ Task 1: `noriba-gallery` crate scaffold、`cargo run -p noriba-gallery` が exit 0
- ✅ Task 2: 4 種類 tokens (`Palette` / `TextStyle` / `Radius` / `Elevation`)、15 pure-data tests 緑
- ✅ Task 3: 3 種類 fonts bundled、`FontLoader::new` が custom collection を作れる (Task 11 で smoke tested)
- ✅ Task 4: `RoundedRect` primitive、gallery で pill / card 描画 OK
- ✅ Task 5: `Text` primitive、gallery で 5 種類スタイル描画 OK
- ✅ Task 6: `Icon` primitive、gallery で 8 個 Material Symbols 描画 OK
- ✅ Task 7: `ElevationShadow` primitive、gallery で 3 elevation 描画 OK
- ✅ Task 8: `FocusRing` primitive、gallery で 2 shape 描画 OK
- ✅ Task 9: `InteractionState` + `HoverFade`、11 pure-logic tests 緑
- ✅ Task 10: `HitTest`、6 pure-logic tests 緑
- ✅ Task 11: Gallery bin scaffold、canvas bg clear + scroll input OK
- ✅ Task 12: Primitives showcase 5 sections が gallery に見える
- ✅ Task 13: Manual QA 全部緑、design doc 更新済、PR merged

Phase 1 完了 → main に PR merge → Phase 2 (Composed Widgets) plan の執筆へ (`writing-plans` skill 再 invoke)。
