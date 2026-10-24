# Issue #110: テーマ配色の視覚ドキュメント化・アクティブ視認性改善・1980s レトロテーマ追加 — 設計書

- 日付: 2026-10-24
- Issue: tablyrocks/noriba#110「Themes: document all GUI/Terminal palettes visually in docs/guide and make active sidebar/project states clearly distinguishable across all themes」
- 関連仕様: [`2026-10-09-noriba-v0.5.3-app-themes-design.md`](2026-10-09-noriba-v0.5.3-app-themes-design.md)
- 状態: 洋一郎さん LGTM 承認済み・実装完了

## 1. 目的と背景

洋一郎さんが普段 `Dark Pro` テーマを使って開発する中で、**サイドバーのプロジェクトレール (`ProjectRail`) でどのプロジェクトがアクティブなのか、またターミナル一覧 (`SidebarPanel`) でどのターミナル行がアクティブなのかが背景色と同化して識別しにくい**という開発者体験上の最大のペインポイントが判明した。

調査の結果、以下の 3 つの課題が明らかになった:

1. **Dark テーマ群でのアクティブ塗りの同化**:
   - `ProjectRail` のアクティブタイルおよび `TerminalListItem` のアクティブ行は、塗りつぶしに `surface_secondary_subtle`、1px 枠線に `secondary_soft`、文字色に `on_primary_soft` を使用している。
   - しかし既存の Dark 8 テーマすべてにおいて、`surface`（サイドバー背景）と `surface_secondary_subtle`（アクティブ塗り）の WCAG コントラスト比が **1.02:1 〜 1.12:1**（`Dark Pro` では `#2B2D30` 対 `#262B35` で **1.05:1**）しかなく、人間の目にはほぼ同じ色にしか見えなかった。さらに `secondary_soft` も暗い色だったため、1px 枠線も背景に沈んでいた。
2. **Light テーマ群での `surface` 色の無個性化（すべて `#FFFFFF`）**:
   - 既存の Light 8 テーマでは、サイドバーやモーダルの面積の大部分を占める `surface` が **全テーマ共通で純白 (`#FFFFFF`)** になっており、`canvas` もごく薄い白に近い色だったため、`Light Sky` で「澄んだ空」、`Light Ocean` で「海」、`Light Meadow` で「若草の草原」といった各テーマ本来の特徴が表現できていなかった。
3. **1980 年代レトロコンピューティング配色の不在**:
   - 既存の 8 コンセプトはいずれも現代的なトーンであり、1980 年代からコンピューターを使ってきた洋一郎さんにとって愛着のある **8 ビット PC の原色デジタル RGB（R/G/B 各 0 または 255 の 8 色）** や、**単色ブラウン管ディスプレイ（P1/P39 グリーン CRT、P3 アンバー CRT、P4 モノクロ CRT）** のテーマが存在しなかった。

また、これまで GUI 各テーマ（33 トークン）や Terminal 各カラースキーム（ANSI 16 色＋背景・前景・選択色）が「どの UI 部品にどう使われ、実際にどう見えるか」を一覧できる視覚ドキュメントが存在しなかったため、`docs/guide/` 配下にビジュアルリファレンスを整備し、それをビューアで見ながら配色を決定・レビューするワークフローを確立する。

## 2. ゴール

1. `docs/guide/{ja,en}/themes.md` および SVG プレビューカード群 (`docs/guide/{ja,en}/themes/*.svg`) を新設し、全 GUI テーマと全 Terminal カラースキームの配色・トークンマッピング・コントラスト比を視覚的かつ直感的に把握できるようにする。
2. 既存の Dark 8 テーマ・Light 8 テーマすべてにおいて、**ウィジェットの形状・線幅・レイアウトは一切変更せず（パレットの色調整のみ＝案 A）**、サイドバーのアクティブタイルおよびアクティブ行が一目で識別できるようにする（`surface_secondary_subtle` vs `surface` 比 **1.36:1 以上**、`secondary_soft` vs `surface_secondary_subtle` 比 **2.50:1 以上**）。
3. Light 8 テーマすべての `surface` / `canvas` / `surface_subtle` に各コンセプト固有の色味を持たせ、`#FFFFFF` 一辺倒を脱却してテーマの世界観（空・海・山・草原・パステル・クール・プロ・ポップ）を明確に表現する。
4. 1980 年代レトロ調の 4 コンセプト（**`8-Bit` / `Green CRT` / `Amber CRT` / `Mono CRT`**）を **GUI テーマ（Light/Dark 計 8 テーマ、設定画面のタイルは 4×3＝12 コンセプトへ拡張）** と **Terminal カラースキーム（4 プリセット、計 15 スキームへ拡張）** の両方に追加する。
5. 特に **`8-Bit` GUI テーマ（Light / Dark 両方）および `Retro 8-Bit RGB` ターミナルスキーム** は、中間色を一切使わず **R・G・B の各チャンネルが `0x00`（0）または `0xFF`（255）の純粋なデジタル 8 色（`#000000`, `#0000FF`, `#FF0000`, `#FF00FF`, `#00FF00`, `#00FFFF`, `#FFFF00`, `#FFFFFF`）のみ** で全 24 コアトークンおよび ANSI 16 色を構成し、かつ全 22 項目の WCAG コントラストテストをクリアする。

## 3. 非ゴール

- ウィジェットの描画ロジック・レイアウト・枠線の太さ（1px → 2px 等）やインジケータ形状の変更（色以外の要素の同時変更は行わない）。
- ユーザー定義のカスタムテーマ作成機能（TOML からの任意パレット読み込み等）。
- OS のダークモード自動追従。

## 4. アンチゴール (技術的に動いても失敗とみなすもの)

- アクティブ状態を強調した結果、アクティブタイル内の文字 (`on_primary_soft`) やサブテキスト (`on_surface_variant`) が背景 (`surface_secondary_subtle`) に対して読みづらくなること（WCAG コントラスト比低下）。
- Light テーマの `surface` に色味をつけた結果、本文テキスト (`on_surface` / `on_surface_variant`) の可読性基準（4.5:1 以上）を割り込むこと。
- `8-Bit` テーマに `#0A0E1C` や `#3366FF` のような「8 ビット風の中間色」が 1 トークンでも混ざること（純粋な `0x00` / `0xFF` の 8 色限定を厳守する）。

## 5. 決定事項 (洋一郎さんとの合意)

| # | 論点 | 決定 |
|---|---|---|
| D1 | 視認性改善の手段 | **案 A（パレットの色トークン調整のみ）**。ウィジェット側の線幅変更や左バー追加などの形状変更は同時に行わない |
| D2 | レビュー手順 | `docs/guide/{ja,en}/themes.md` と SVG ビジュアルプレビューを先に生成・更新し、`noriba` の内蔵ビューア上で洋一郎さんが視覚的にレビューして LGTM が出てから Rust コードへ反映する |
| D3 | Light テーマの `surface` | 既存の `#FFFFFF` 固定をやめ、`Light Sky` なら空色 (`#DCF0FF`)、`Light Ocean` なら浅瀬のアクア (`#D8F3F6`)、`Light Meadow` なら若草色 (`#E5F7D6`)、`Light Pop` ならサンシャインイエロー (`#FFF4C2`) など、各テーマの個性を `surface` と `canvas` の両方で表現する |
| D4 | レトロテーマの追加範囲 | **GUI テーマ（4 コンセプト × Light/Dark ＝ 8 テーマ追加、計 24 テーマ）** と **Terminal カラースキーム（4 プリセット追加、計 15 スキーム）** の **両方** に追加する |
| D5 | レトロ 4 コンセプトのラインナップ | ① **`8-Bit`** (3-bit Digital RGB 8 色) / ② **`Green CRT`** (P1/P39 緑蛍光体) / ③ **`Amber CRT`** (P3 琥珀蛍光体) / ④ **`Mono CRT`** (P4 白黒蛍光体) |
| D6 | `8-Bit` の純粋 8 色制約 | `Dark 8-Bit` / `Light 8-Bit` の全 24 コアトークン（＋ `on_danger`）および `retro-8bit` ターミナルスキームは、**RGB 各チャンネルが `0x00` または `0xFF` の 8 色のみ** で構成する |

## 6. 詳細設計

### 6.1 アクティブ視認性のためのコントラスト基準 (`noriba-gallery`)

`crates/noriba-gallery/src/tokens/themes/mod.rs` の単体テスト `every_theme_meets_the_contrast_rules` を従来の 18 ペアから **22 ペア** に拡張し、以下の 4 つのアクティブ状態コントラスト基準を全 24 GUI テーマに強制する:

1. `on_primary_soft / surface_secondary_subtle >= 4.5`（アクティブタイル・アクティブ行のメイン文字の可読性）
2. `on_surface_variant / surface_secondary_subtle >= 3.0`（アクティブ行のサブテキスト `~/...` の可読性）
3. `secondary_soft / surface >= 3.0`（アクティブ枠線のサイドバー背景に対する明瞭さ）
4. `secondary_soft / surface_secondary_subtle >= 2.5`（アクティブ枠線のアクティブ塗りに対する輪郭の明瞭さ）

さらにドキュメント生成スクリプト側では `surface_secondary_subtle / surface >= 1.36` を「🟢 良好」の基準とし、全 24 テーマが「🟢 良好」を満たすよう設計する。

### 6.2 既存 16 GUI テーマの配色調整

| テーマ | `canvas` | `surface` | `surface_subtle` | `surface_secondary_subtle` (Active Fill) | `secondary_soft` (Active Border) | ActiveFill vs Surface 比 |
|---|---|---|---|---|---|---|
| **Dark Pro** | `#1E1F22` | `#2B2D30` | `#233A63` | `#214B8A` | `#63A4FF` | **1.60:1** |
| **Light Pro** | `#DCE2EC` | `#EEF1F6` | `#C6DAFA` | `#B0CFFF` | `#245FD1` | **1.40:1** |
| **Dark Sky** | `#0C1426` | `#15203A` | `#1E3561` | `#5E3322` | `#FF9E66` | **1.52:1** |
| **Light Sky** | `#BFE3FF` | `#DCF0FF` | `#B8DCFA` | `#FFBA91` | `#B84818` | **1.42:1** |
| **Dark Ocean** | `#061822` | `#0B2532` | `#0F4050` | `#663028` | `#FF8A73` | **1.52:1** |
| **Light Ocean** | `#B8E6EC` | `#D8F3F6` | `#B0DEE8` | `#FFB8AA` | `#BA3922` | **1.42:1** |
| **Dark Mountain** | `#14191C` | `#1E2428` | `#2B3D33` | `#2A4D3C` | `#7CC494` | **1.66:1** |
| **Light Mountain** | `#CEDBD2` | `#E3EDE6` | `#BFD4C7` | `#AAD1B7` | `#285239` | **1.40:1** |
| **Dark Meadow** | `#0F1910` | `#172417` | `#284A1F` | `#524312` | `#F5C438` | **1.67:1** |
| **Light Meadow** | `#CCF0B6` | `#E5F7D6` | `#C2E8B0` | `#FACB3E` | `#8C5A00` | **1.36:1** |
| **Dark Cute** | `#1D111B` | `#2A1B27` | `#4E2540` | `#662B45` | `#FF8FC4` | **1.55:1** |
| **Light Cute** | `#FFD1E4` | `#FFE6F0` | `#FFC4DF` | `#FFB0D2` | `#B51C66` | **1.44:1** |
| **Dark Cool** | `#0D0F12` | `#16181C` | `#2A2E35` | `#681C28` | `#FF5263` | **1.51:1** |
| **Light Cool** | `#CFD5DF` | `#E4E8EE` | `#C5CAD4` | `#FFB0BC` | `#B0152C` | **1.40:1** |
| **Dark Pop** | `#140F26` | `#1F1838` | `#4A1940` | `#114F61` | `#22D3EE` | **1.86:1** |
| **Light Pop** | `#FFE89E` | `#FFF4C2` | `#FFC4DC` | `#8CD9FF` | `#006891` | **1.41:1** |

### 6.3 新規 1980s レトロ GUI テーマ（4 コンセプト × Light/Dark ＝ 8 テーマ）

#### 1. `EightBit` (`id = "eightbit"`, `display_name = "8-Bit"`, `themes/eightbit.rs`)
- **設計方針**: R・G・B の各チャンネルが `0x00` または `0xFF` の **純粋デジタル 8 色のみ** で全 24 コアトークンを構成する。
- `ThemeCore::finish` において `self.danger == Rgb::new(0xFF, 0x00, 0x00)` の場合は `on_danger` を `Rgb::new(0x00, 0x00, 0x00)` とし（コントラスト比 5.25:1 >= 4.5）、`on_danger` を含めて 100% 純粋 8 色を維持する。
- 単体テスト `eightbit_themes_use_only_pure_digital_8_colors` で全チャンネルが `0x00` または `0xFF` であることを検証する。

| モード | `canvas` | `surface` | `surface_subtle` | `surface_secondary_subtle` | `primary` / `primary_soft` | `secondary` / `secondary_soft` | `on_surface` / `on_surface_variant` |
|---|---|---|---|---|---|---|---|
| **Dark 8-Bit** | `#000000` | `#000000` | `#0000FF` | `#0000FF` (2.44:1) | `#00FFFF` / `#0000FF` | `#FFFF00` / `#00FFFF` | `#FFFFFF` / `#00FF00` |
| **Light 8-Bit** | `#00FFFF` | `#FFFFFF` | `#FFFF00` | `#00FF00` (1.37:1) | `#0000FF` / `#00FFFF` | `#FF00FF` / `#0000FF` | `#000000` / `#0000FF` |

#### 2. `GreenCrt` (`id = "green-crt"`, `display_name = "Green CRT"`, `themes/green_crt.rs`)
- **Dark**: P1/P39 蛍光体のグリーン CRT（`canvas: #020803`, `surface: #061308`, `surface_secondary_subtle: #113B18`, `primary: #33FF33`, `secondary_soft: #39FF14`, `on_surface: #66FF66`）。
- **Light**: 1980 年代の反射型 STN グリーン液晶・ポケコン／初代ゲームボーイ調（`canvas: #C2D1B2`, `surface: #D8E6C8`, `surface_secondary_subtle: #A6CC8E`, `primary: #165B24`）。

#### 3. `AmberCrt` (`id = "amber-crt"`, `display_name = "Amber CRT"`, `themes/amber_crt.rs`)
- **Dark**: P3 蛍光体のアンバー CRT（`canvas: #0A0601`, `surface: #160D03`, `surface_secondary_subtle: #472804`, `primary: #FFB000`, `secondary_soft: #FFB81C`, `on_surface: #FFC845`）。
- **Light**: ヴィンテージ琥珀セピア＆プラズマアンバー調（`canvas: #E8CFA8`, `surface: #F5E2C4`, `surface_secondary_subtle: #F2BC68`, `primary: #8C4600`）。

#### 4. `MonoCrt` (`id = "mono-crt"`, `display_name = "Mono CRT"`, `themes/mono_crt.rs`)
- **Dark**: P4 蛍光体の白黒ブラウン管（`canvas: #050607`, `surface: #0F1114`, `surface_secondary_subtle: #2E343D`, `primary: #E8EEF5`, `secondary_soft: #D8E0EB`, `on_surface: #F1F5F9`）。
- **Light**: Classic Mac / 初期ワークステーションのペーパーホワイト CRT（`canvas: #D4D8DE`, `surface: #EAECEF`, `surface_secondary_subtle: #B8C0CC`, `primary: #1E232A`）。

### 6.4 新規 1980s レトロ Terminal カラースキーム（4 プリセット）

`crates/noriba-config/src/color_scheme.rs` の `BUILTIN_SCHEMES`（11 → 15 プリセット）に追加する:

1. **`retro-8bit` (`"Retro 8-Bit RGB"`)**:
   - `default_bg: #000000`, `default_fg: #FFFFFF`, `selection_bg: #0000FF`。
   - `palette[0..15]` すべてが `#000000`, `#FF0000`, `#00FF00`, `#FFFF00`, `#0000FF`, `#FF00FF`, `#00FFFF`, `#FFFFFF` の純粋デジタル 8 色（`ANSI 8 BrBlack` は `#00FFFF` で黒背景上のコメント視認性を確保）。
2. **`green-crt` (`"Green CRT (P1)"`)**:
   - `default_bg: #030A04`, `default_fg: #33FF33`, `selection_bg: #144518`。
   - ANSI 16 色すべてを P1/P39 緑蛍光体の輝度グラデーション（`#051407` 〜 `#B8FFB8`）で構成。
3. **`amber-crt` (`"Amber CRT (P3)"`)**:
   - `default_bg: #0D0702`, `default_fg: #FFB000`, `selection_bg: #4A2804`。
   - ANSI 16 色すべてを P3 琥珀蛍光体の輝度グラデーション（`#1A0E04` 〜 `#FFE6A3`）で構成。
4. **`mono-crt` (`"Mono CRT (P4)"`)**:
   - `default_bg: #08090B`, `default_fg: #E2E8F0`, `selection_bg: #2D3542`。
   - ANSI 16 色すべてを P4 白黒蛍光体のグレースケール階調（`#12151A` 〜 `#FFFFFF`）で構成。

### 6.5 設定モーダル Appearance タブの 4×3 グリッド対応 (`noriba-gui`)

- `crates/noriba-gui/src/state/modal/view_build.rs` の `theme_tiles` は `ThemeConcept::ALL` を 1 行 4 列 (`i % 4`, `i / 4`) で自動配置しており、3 段目 (`y = rect.y + 146.0 + 2 * 88.0 = rect.y + 322.0`、高さ `76.0` → 下端 `rect.y + 398.0`) はモーダルフッターより十分な余裕をもって収まる。
- `crates/noriba-gui/src/state/modal/terminal_settings/input.rs` の `VK_DOWN` ハンドラのみ `row < 1` から `row + 1 < ThemeConcept::ALL.len() / 4`（3 段目＝`row == 2` まで移動可能）へ更新する。

### 6.6 ビジュアルガイド (`docs/guide/{ja,en}/themes.md`)

- 内蔵ビューア (`noriba-viewer`) のセキュリティポリシー (`resolve.rs` が `..` を含む相対パスを HTTP 403 で拒否する仕様) に準拠し、SVG アセットは各言語ディレクトリ直下の `docs/guide/ja/themes/*.svg` および `docs/guide/en/themes/*.svg` に配置する。
- 全 24 GUI テーマの一括比較 SVG (`gui-active-comparison.svg`)、各 GUI テーマの UI プレビュー＋24 トークンスウォッチ SVG (`gui-<concept>-<mode>.svg` × 24 枚)、および各 Terminal カラースキームのプレビュー SVG (`term-<id>.svg` × 15 枚) の計 40 枚を XML 検証付きで生成する。
