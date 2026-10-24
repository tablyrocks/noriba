# テーマ配色の視覚ドキュメント化・アクティブ視認性改善・1980s レトロテーマ追加 (Issue #110) 実装計画

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** 全 GUI テーマおよび全 Terminal カラースキームの視覚ドキュメント (`docs/guide/{ja,en}/themes.md` + SVG) を整備し、既存 16 GUI テーマのサイドバーアクティブ視認性と Light テーマの `surface` 表現力を改善したうえで、1980 年代レトロ調の 4 コンセプト（純粋デジタル 8 色の `8-Bit`、単色 CRT の `Green CRT` / `Amber CRT` / `Mono CRT`）を GUI テーマ（+8 テーマ＝計 24 テーマ）と Terminal カラースキーム（+4 スキーム＝計 15 スキーム）の両方に追加する。

**Architecture:** `noriba-config` の `ThemeConcept`（8 → 12 コンセプト）および `BUILTIN_SCHEMES`（11 → 15 スキーム）を拡張し、`noriba-gallery/src/tokens/themes/` に既存 8 モジュールのパレット改善と新規 4 レトロモジュール (`eightbit.rs`, `green_crt.rs`, `amber_crt.rs`, `mono_crt.rs`) を実装する。`noriba-gui` の Appearance タブのタイルキーボード移動を 4×3 グリッドに対応させ、Rust ソースから全 40 枚の SVG と日英ガイド (`docs/guide/{ja,en}/themes.md`) を生成する。

**Tech Stack:** Rust 1.98.1 (edition 2024)、`noriba-config`、`noriba-gallery`、`noriba-render`、`noriba-gui`、SVG 1.1 + GitHub Flavored Markdown。新規 crate 依存は追加しない。

**Spec:** `docs/superpowers/specs/2026-10-24-noriba-issue110-themes-guide-and-retro-palettes-design.md` (以下「spec」)。

## Global Constraints

- ウィジェットの描画ジオメトリ（枠線の太さ・角丸・インジケータ形状）は変更せず、パレットのトークン値のみで視認性と世界観を改善する（spec D1）。
- 全 24 GUI テーマが `noriba-gallery/src/tokens/themes/mod.rs` の 22 ペア WCAG コントラスト規則（アクティブ状態の 4 ペア追加分を含む）をすべて満たすこと。
- `EightBit` GUI テーマ（`Light 8-Bit` / `Dark 8-Bit`）の全コアトークン（`on_danger` を含む）および `retro-8bit` ターミナルスキームは、R・G・B 各チャンネルが `0x00` または `0xFF` の純粋な 8 色のみで構成すること（spec D6）。
- 全 15 Terminal カラースキームが `noriba-render/src/grid/contrast.rs`（IME ターゲット節・選択範囲の可読性）および `noriba-gui/src/viewer/surface.rs`（ビューア CSS 変数の可読性）の単体テストをすべて満たすこと。
- `docs/guide/{ja,en}/themes.md` から参照する SVG は `noriba-viewer` の `..` パス禁止ルールに準拠し、`docs/guide/ja/themes/*.svg` と `docs/guide/en/themes/*.svg` のそれぞれに配置すること（spec §6.6）。
- コミットメッセージは英語 1 行、末尾に `(#110)`。

## Review Focus

1. **`Dark Pro` を含む全 24 GUI テーマでのサイドバー視認性**: `ProjectRail` のアクティブタイル (`surface_secondary_subtle` 塗り + `secondary_soft` 枠 + `on_primary_soft` 文字) と非アクティブタイル (`primary_soft` 枠 + `on_surface_variant` 文字)、および `TerminalListItem` のアクティブ行とホバー行が明確に識別できること → Task 2 `every_theme_meets_the_contrast_rules`。
2. **Light 8 テーマの `surface` の個性表現**: `#FFFFFF` 固定を廃止し、`Light Sky` (`#DCF0FF`)・`Light Ocean` (`#D8F3F6`)・`Light Meadow` (`#E5F7D6`)・`Light Pop` (`#FFF4C2`) 等で各コンセプトの色味が表現されつつ可読性基準（4.5:1 以上）を満たすこと → Task 2。
3. **`8-Bit` テーマの純粋デジタル 8 色制約**: `Light 8-Bit` / `Dark 8-Bit` の全コアトークンに `0x00` / `0xFF` 以外のチャンネル値が 1 つも含まれないこと → Task 3 `eightbit_themes_use_only_pure_digital_8_colors`。
4. **設定画面 Appearance タブの 4×3 グリッド操作と Terminal カラースキーム一覧のスクロール**: 12 コンセプトのタイル間を矢印キーで 3 段目まで移動でき、15 スキームのリストが末尾（`max_scroll = 11`）まで正しくスクロールできること → Task 4 `arrows_move_inside_the_4x2_tiles_without_wrapping`, `mouse_wheel_scrolls_scheme_list`。

---

## Phase 1: 設定・スキーマ拡張 (`noriba-config`)

### Task 1: `ThemeConcept` (12 コンセプト) と `BUILTIN_SCHEMES` (15 スキーム) の拡張

**Files:**
- Modify: `crates/noriba-config/src/appearance.rs`
- Modify: `crates/noriba-config/src/color_scheme.rs`

**Interfaces:**
- Produces:
  ```rust
  // crates/noriba-config/src/appearance.rs
  pub enum ThemeConcept {
      #[default]
      Sky, Ocean, Mountain, Meadow, Cute, Cool, Pro, Pop,
      EightBit, GreenCrt, AmberCrt, MonoCrt,
  }
  impl ThemeConcept {
      pub const ALL: [ThemeConcept; 12] = [ ... ];
  }
  // crates/noriba-config/src/color_scheme.rs
  pub static BUILTIN_SCHEMES: [ColorSchemePreset; 15] = [
      // existing 11 + "retro-8bit", "green-crt", "amber-crt", "mono-crt"
  ];
  ```

- [x] **Step 1: `ThemeConcept` に `EightBit`, `GreenCrt`, `AmberCrt`, `MonoCrt` を追加し、`appearance::tests` を更新**
- [x] **Step 2: `BUILTIN_SCHEMES` に `retro-8bit`, `green-crt`, `amber-crt`, `mono-crt` を追加し、`color_scheme::tests` を更新**
- [x] **Step 3: テスト実行** — `cargo test -p noriba-config --lib` → 142 passed, 0 failed

---

## Phase 2: GUI パレット改善と 1980s レトロテーマ実装 (`noriba-gallery`)

### Task 2: 既存 16 GUI テーマのアクティブ視認性・Light `surface` 改善と WCAG テスト拡張

**Files:**
- Modify: `crates/noriba-gallery/src/tokens/themes/{pro,sky,ocean,mountain,meadow,cute,cool,pop}.rs`
- Modify: `crates/noriba-gallery/src/tokens/themes/mod.rs`

- [x] **Step 1: `themes/mod.rs` の `every_theme_meets_the_contrast_rules` にアクティブ状態の 4 ペア（`on_primary_soft/surface_secondary_subtle >= 4.5`, `on_surface_variant/surface_secondary_subtle >= 3.0`, `secondary_soft/surface >= 3.0`, `secondary_soft/surface_secondary_subtle >= 2.5`）を追加**
- [x] **Step 2: Dark 8 テーマの `surface_secondary_subtle` / `secondary_soft` と Light 8 テーマの `canvas` / `surface` / `surface_subtle` / `surface_secondary_subtle` / `secondary_soft` を更新**

### Task 3: 1980s レトロ GUI テーマ 4 モジュールの新設と純粋 8 色テスト追加

**Files:**
- Create: `crates/noriba-gallery/src/tokens/themes/eightbit.rs`
- Create: `crates/noriba-gallery/src/tokens/themes/green_crt.rs`
- Create: `crates/noriba-gallery/src/tokens/themes/amber_crt.rs`
- Create: `crates/noriba-gallery/src/tokens/themes/mono_crt.rs`
- Modify: `crates/noriba-gallery/src/tokens/themes/mod.rs`

- [x] **Step 1: 4 つの新規テーマモジュールを作成し、`Palette::for_theme` と `ThemeCore::finish`（`danger == #FF0000` 時の `on_danger = #000000`）を更新**
- [x] **Step 2: `eightbit_themes_use_only_pure_digital_8_colors` 単体テストを追加**
- [x] **Step 3: テスト実行** — `cargo test -p noriba-gallery --lib` → 319 passed, 0 failed

---

## Phase 3: 設定モーダル UI とレンダラ・ビューア整合性検証 (`noriba-gui`, `noriba-render`)

### Task 4: Appearance タブ 4×3 グリッド移動と Terminal スキームリストのテスト更新

**Files:**
- Modify: `crates/noriba-gui/src/state/modal/terminal_settings/input.rs`
- Modify: `crates/noriba-gui/tests/settings_tabs.rs`
- Modify: `crates/noriba-gui/tests/modal_terminal_settings.rs`

- [x] **Step 1: `input.rs` の `ThemeTiles` 矢印キー移動 (`VK_DOWN`) を `row + 1 < ThemeConcept::ALL.len() / 4` に更新**
- [x] **Step 2: `settings_tabs.rs`（12 タイル検証・3 段目移動検証）と `modal_terminal_settings.rs`（15 スキーム時の `max_scroll = 11` 検証）を更新**
- [x] **Step 3: レンダラ・ビューア・GUI テスト実行**
  - `cargo test -p noriba-render --lib grid::contrast` → 8 passed, 0 failed
  - `cargo test -p noriba-gui --lib viewer::surface` → 10 passed, 0 failed
  - `cargo test -p noriba-gui --test settings_tabs --test app_themes --test modal_terminal_settings` → 75 passed, 0 failed

---

## Phase 4: ビジュアルガイド (`docs/guide/{ja,en}/themes.md` + SVG 40 枚)

### Task 5: Rust ソースからの SVG プレビュー＆日英ガイド生成と XML 検証

**Files:**
- Create: `docs/guide/ja/themes.md`, `docs/guide/ja/themes/*.svg` (40 files)
- Create: `docs/guide/en/themes.md`, `docs/guide/en/themes/*.svg` (40 files)

- [x] **Step 1: 全 24 GUI テーマと全 15 Terminal カラースキームを Rust ソースからパースして SVG 40 枚（×日英）と `themes.md`（日英）を生成し、全 SVG を `[xml]` パースで検証**
- [x] **Step 2: `noriba-cli view open docs/guide/ja/themes.md:1` で内蔵ビューアに表示し、洋一郎さんのレビュー・LGTM を完了**
