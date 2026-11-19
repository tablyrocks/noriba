# 設計仕様書: Christmas UI テーマ（Light / Dark）およびターミナルカラーテーマの追加

- **Issue**: #254: UI: add Christmas UI theme (Light and Dark) and terminal color schemes
- **ステータス**: 承認済み
- **日付**: 2026-11-20
- **作成者**: Antigravity & Yoichiro
- **対象エリア**: `area:ui`

---

## 1. 背景と課題

現在 noriba には 12 種類の UI テーマコンセプト（`ThemeConcept::ALL` × Light / Dark = 24 テーマ）と 27 種類の組み込みターミナルカラーテーマ（`BUILTIN_SCHEMES`）が用意されているが、クリスマスシーズンを表現した専用テーマが存在しない。

ホリデーシーズンに向けて、アプリ全体の UI（Light / Dark 両対応）とターミナル配色の両方でクリスマスらしさを楽しめるテーマを追加する。

---

## 2. ゴールと非ゴール (Goals & Non-Goals)

### ゴール
1. `ThemeConcept::Christmas`（`id: "christmas"`, `display_name: "Christmas"`）を追加し、Light / Dark の両方で `ThemeCore` を定義する。
2. ターミナルカラーテーマ `BUILTIN_SCHEMES` に `christmas-dark`（`Christmas Dark`）と `christmas-light`（`Christmas Light`）を追加する。
3. Appearance タブの 4 列グリッドおよび矢印キーナビゲーションが 13 番目のタイル（部分的な 4 行目）を破綻なく扱えるようにする。
4. 全 22 項目の UI WCAG コントラスト検証、全 16 スロット＋前景のターミナルコントラスト検証、`status_colors.json`、および QA マニフェスト（`docs/qa/appearance.toml`）・`invariants.md` を整合させる。

### 非ゴール
- Appearance タブのスクロール化や 5 列化などの大規模なレイアウト再設計（4 列のまま 4 行目を収める）。
- クリスマス限定のアニメーションや季節による自動テーマ切替。

---

## 3. アーキテクチャとアプローチ検討

視覚的プレビュー（A/B/C および A1/A2/A3）を比較検討し、以下の 3 案で評価を行った。

| 案 | コンセプト | メリット | トレードオフ |
| :--- | :--- | :--- | :--- |
| **A1** | Pine Base + Christmas Red Primary | モミの木グリーンの背景上で、選択中・ボタンの赤が際立つ | ターミナル枠・ヘッダーが純グリーン寄りで赤の面積がやや控えめ |
| **A2** | Green Primary + Red Frame & Header | ターミナルヘッダー・枠線に赤が常時表示される | 選択中や主要ボタンが緑のままとなり、A と印象差が小さい |
| **A3（採用）** | **Merry Red & Pine Balance** | **Primary にクリスマスレッド、Canvas/Surface/Secondary にモミの木グリーン、ターミナルヘッダー・枠線にワインレッド、アクセントにゴールドを配置し、日常操作で赤・緑・金がバランスよく視認できる** | 特になし（全 22 UI コントラスト・17 ターミナルコントラスト規則を満たす） |

### Appearance タブの 13 タイル表示方式
- 現在のモーダル高さは `600.0` DIP、タイル開始位置は `rect.y + 146.0`、行ストライド `88.0` DIP、タイル高さ `76.0` DIP。
- 4 行目（`row = 3`）の下端は `146.0 + 3 * 88.0 + 76.0 = 486.0` DIP であり、フッター領域より上にそのまま収まるため、**モーダルサイズを変更せず 4 列 × 4 行（最終行 1 タイル）** を採用する。
- キーボードナビゲーションは `ThemeConcept::ALL.len() / 4` の整数除算だと 4 行目に到達できないため、`(row + 1) * 4 + col < ThemeConcept::ALL.len()` および `i + 1 < ThemeConcept::ALL.len()` による境界チェックへ修正する。

---

## 4. セキュリティ影響度判定 (Security Impact Assessment)

- Windows Named Pipes / Unix Domain Sockets / DACL・SDDL: 変更なし
- シェル実行・引数・環境変数: 変更なし
- P2P 暗号・ノンス・鍵ライフサイクル: 変更なし
- WebView2 / WKWebView へのファイル公開・外部リソース読み込み: 変更なし
- ターミナルリンク・OSC 8 / OSC 7501 処理: 変更なし

**Security Review: Not Required**

---

## 5. 詳細設計

1. **`noriba-config` (`crates/noriba-config/src/appearance.rs`, `color_scheme.rs`)**
   - `ThemeConcept::Christmas` を `ThemeConcept::ALL`（サイズ 13）末尾に追加（`id = "christmas"`, `display_name = "Christmas"`）。
   - `BUILTIN_SCHEMES`（サイズ 29）末尾に `christmas-dark` と `christmas-light` を追加。
2. **`noriba-gallery` (`crates/noriba-gallery/src/tokens/themes/christmas.rs`, `mod.rs`)**
   - `christmas::LIGHT` と `christmas::DARK` の `ThemeCore` を定義。
   - `LIGHT` と `DARK` で `status_running` / `status_success` / `status_failed` を区別し、`status_colors_differ_per_theme` および `every_theme_meets_the_contrast_rules` を満たす。
   - `docs/guide/tools/status_colors.json` に `christmas-light` / `christmas-dark` を追加。
3. **`noriba-gui` (`crates/noriba-gui/src/state/modal/terminal_settings/input.rs`)**
   - `ThemeTiles` の矢印キー移動で、部分行を含む 4 列グリッドの境界チェックを行う。
4. **Win / Mac プラットフォーム差分**
   - 両プラットフォームとも `Palette` と `ThemeConfig` を共有するためプラットフォーム固有分岐は不要（`cargo check-win` / `cargo check-mac` で双方を検証）。

---

## 6. 検証戦略

1. **コントラスト・整合性テスト (`noriba-config`, `noriba-gallery`)**
   - `color_scheme_contrast.rs`: 全 29 ターミナルスキームの ANSI 16 色 (>= 2.0:1) と `default_fg` (>= 4.0:1)。
   - `themes::tests::every_theme_meets_the_contrast_rules`: 全 26 UI テーマの 22 WCAG コントラストチェック。
   - `guide_status_colors`: `status_colors.json` と `Palette::for_theme` の完全一致。
2. **UI モーダル・ナビゲーションテスト (`noriba-gui`)**
   - `settings_tabs.rs`: 13 タイルの描画・ヒットテスト、および 4 行目 `Christmas` タイルへの矢印キー移動境界テスト（`arrows_reach_partial_fourth_row_christmas_tile_without_overflow`）。
   - `modal_terminal_settings.rs`: 29 スキームのスクロール上限クランプ。
3. **クロスプラットフォーム・QA ゲート**
   - `cargo fmt --all --check`、`cargo check-win`、`cargo check-mac`、`cargo test --workspace`、`cargo xtask qa lint`。

---

## 7. レビューと承認ゲート

- 配色案 A3 のビジュアルプレビューはビューア上で確認・承認済み。
- 本設計仕様書および対応する実装計画書の承認をもって、コミットおよび Draft PR 作成へ進む。
