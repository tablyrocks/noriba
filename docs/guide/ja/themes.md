# テーマと配色ガイド（GUI 24 テーマ ＆ ターミナル 15 カラースキーム）

noriba のウィンドウ全体を彩る **GUI テーマ（12 コンセプト × Light / Dark ＝ 全 24 テーマ）** と、ターミナル画面内の文字・ANSI 16 色を決める **ターミナルカラースキーム（全 15 種類）** の全配色・使われ方・コントラスト比を視覚的に一覧できるリファレンスです。

- **GUI テーマの定義場所**: `crates/noriba-gallery/src/tokens/palette.rs` および `crates/noriba-gallery/src/tokens/themes/*.rs`
- **ターミナルカラースキームの定義場所**: `crates/noriba-config/src/color_scheme.rs`

---

## 1. 全 24 GUI テーマ（モダン 16 ＋ 1980s レトロ 8）のサイドバー視認性・一括比較ボード

まずは最も頻繁に目にする **サイドバー（`ProjectRail` のアクティブプロジェクトタイル `[Ac]` vs 非アクティブタイル `[In]`、および `TerminalListItem` のアクティブ行 vs ホバー行）** を全 24 テーマ横並びで比較したビジュアルボードです。

![全 24 GUI テーマのサイドバー比較](themes/gui-active-comparison.svg)

### 1.1 サイドバーのアクティブ識別に関するコントラスト診断表

各テーマにおけるサイドバー背景（`surface`）とアクティブ項目塗りつぶし（`surface_secondary_subtle`）、枠線（`secondary_soft` / `primary_soft`）、文字色（`on_primary_soft`）の WCAG コントラスト比一覧です。

| テーマ | サイドバー背景 (`surface`) | アクティブ塗り (`surface_secondary_subtle`) | アクティブ塗り vs 背景 | アクティブ枠線 (`secondary_soft`) | 非アクティブ枠線 (`primary_soft` vs 背景) | アクティブ文字 (`on_primary_soft` vs 塗り) |
|---|---|---|---|---|---|---|
| **Dark Pro** (`pro-dark`) | `#2B2D30` | `#214B8A` | **1.60:1** (🟢 良好) | `#63A4FF` (3.40:1 vs Fill) | `#233A63` (1.22:1) | `#D6E4FF` (6.73:1) |
| **Light Pro** (`pro-light`) | `#EEF1F6` | `#B0CFFF` | **1.40:1** (🟢 良好) | `#245FD1` (3.64:1 vs Fill) | `#C6DAFA` (1.25:1) | `#0E2F6B` (8.07:1) |
| **Dark Sky** (`sky-dark`) | `#15203A` | `#5E3322` | **1.52:1** (🟢 良好) | `#FF9E66` (5.24:1 vs Fill) | `#1E3561` (1.34:1) | `#D8E9FF` (8.63:1) |
| **Light Sky** (`sky-light`) | `#DCF0FF` | `#FFBA91` | **1.42:1** (🟢 良好) | `#B84818` (3.19:1 vs Fill) | `#B8DCFA` (1.22:1) | `#0A2E5C` (8.14:1) |
| **Dark Ocean** (`ocean-dark`) | `#0B2532` | `#663028` | **1.52:1** (🟢 良好) | `#FF8A73` (4.53:1 vs Fill) | `#0F4050` (1.41:1) | `#C7F3F8` (8.72:1) |
| **Light Ocean** (`ocean-light`) | `#D8F3F6` | `#FFB8AA` | **1.42:1** (🟢 良好) | `#BA3922` (3.43:1 vs Fill) | `#B0DEE8` (1.25:1) | `#042E42` (8.60:1) |
| **Dark Mountain** (`mountain-dark`) | `#1E2428` | `#2A4D3C` | **1.66:1** (🟢 良好) | `#7CC494` (4.58:1 vs Fill) | `#2B3D33` (1.36:1) | `#D9EEDF` (7.75:1) |
| **Light Mountain** (`mountain-light`) | `#E3EDE6` | `#AAD1B7` | **1.40:1** (🟢 良好) | `#285239` (5.31:1 vs Fill) | `#BFD4C7` (1.30:1) | `#17291F` (9.11:1) |
| **Dark Meadow** (`meadow-dark`) | `#172417` | `#524312` | **1.67:1** (🟢 良好) | `#F5C438` (5.91:1 vs Fill) | `#284A1F` (1.61:1) | `#DDF7D0` (8.43:1) |
| **Light Meadow** (`meadow-light`) | `#E5F7D6` | `#FACB3E` | **1.36:1** (🟢 良好) | `#8C5A00` (3.82:1 vs Fill) | `#C2E8B0` (1.20:1) | `#163D0E` (8.01:1) |
| **Dark Cute** (`cute-dark`) | `#2A1B27` | `#662B45` | **1.55:1** (🟢 良好) | `#FF8FC4` (5.00:1 vs Fill) | `#4E2540` (1.29:1) | `#FFE0EF` (8.60:1) |
| **Light Cute** (`cute-light`) | `#FFE6F0` | `#FFB0D2` | **1.44:1** (🟢 良好) | `#B51C66` (3.73:1 vs Fill) | `#FFC4DF` (1.25:1) | `#5E1137` (7.69:1) |
| **Dark Cool** (`cool-dark`) | `#16181C` | `#681C28` | **1.51:1** (🟢 良好) | `#FF5263` (3.72:1 vs Fill) | `#2A2E35` (1.30:1) | `#E1E4E9` (9.23:1) |
| **Light Cool** (`cool-light`) | `#E4E8EE` | `#FFB0BC` | **1.40:1** (🟢 良好) | `#B0152C` (4.08:1 vs Fill) | `#C5CAD4` (1.34:1) | `#0B0C0E` (11.36:1) |
| **Dark Pop** (`pop-dark`) | `#1F1838` | `#114F61` | **1.86:1** (🟢 良好) | `#22D3EE` (5.02:1 vs Fill) | `#4A1940` (1.21:1) | `#FFD6EA` (6.94:1) |
| **Light Pop** (`pop-light`) | `#FFF4C2` | `#8CD9FF` | **1.41:1** (🟢 良好) | `#006891` (3.98:1 vs Fill) | `#FFC4DC` (1.34:1) | `#590626` (9.12:1) |
| **Dark 8-Bit** 🕹️ (`eightbit-dark`) | `#000000` | `#0000FF` | **2.44:1** (🟢 良好) | `#00FFFF` (6.85:1 vs Fill) | `#0000FF` (2.44:1) | `#FFFF00` (8.00:1) |
| **Light 8-Bit** 🕹️ (`eightbit-light`) | `#FFFFFF` | `#00FF00` | **1.37:1** (🟢 良好) | `#0000FF` (6.26:1 vs Fill) | `#00FFFF` (1.25:1) | `#000000` (15.30:1) |
| **Dark Green CRT** 🕹️ (`green-crt-dark`) | `#061308` | `#113B18` | **1.51:1** (🟢 良好) | `#39FF14` (9.32:1 vs Fill) | `#143318` (1.37:1) | `#7CFF7C` (9.90:1) |
| **Light Green CRT** 🕹️ (`green-crt-light`) | `#D8E6C8` | `#A6CC8E` | **1.38:1** (🟢 良好) | `#145922` (4.69:1 vs Fill) | `#9EBD8C` (1.59:1) | `#0B3614` (7.51:1) |
| **Dark Amber CRT** 🕹️ (`amber-crt-dark`) | `#160D03` | `#472804` | **1.44:1** (🟢 良好) | `#FFB81C` (7.71:1 vs Fill) | `#362005` (1.25:1) | `#FFD56B` (9.52:1) |
| **Light Amber CRT** 🕹️ (`amber-crt-light`) | `#F5E2C4` | `#F2BC68` | **1.36:1** (🟢 良好) | `#7A3B00` (4.96:1 vs Fill) | `#D6B485` (1.54:1) | `#421E00` (8.59:1) |
| **Dark Mono CRT** 🕹️ (`mono-crt-dark`) | `#0F1114` | `#2E343D` | **1.51:1** (🟢 良好) | `#D8E0EB` (9.42:1 vs Fill) | `#252A32` (1.31:1) | `#FFFFFF` (12.54:1) |
| **Light Mono CRT** 🕹️ (`mono-crt-light`) | `#EAECEF` | `#B8C0CC` | **1.55:1** (🟢 良好) | `#1E232A` (8.62:1 vs Fill) | `#B4BCC8` (1.62:1) | `#0B0D10` (10.61:1) |


---

## 2. GUI パレット（全 33 トークン）がどの UI 部品に使われるか

`Palette` 構造体（`crates/noriba-gallery/src/tokens/palette.rs`）の各フィールドが、実際のどのウィジェット・状態を描画するときに使われるかの完全マッピング表です。

### 2.1 サーフェス＆背景（Canvas & Surfaces）

| トークン名 | 役割・意味 | 実際に使われている UI 部品・状態 |
|---|---|---|
| `canvas` | アプリ最背面のウィンドウ背景 | メインウィンドウ全体の背景、設定モーダルのターミナルプレビュー外枠 |
| `surface` | カード・パネルの標準背景色 | **サイドバー（`Sidebar`）全体の背景**、モーダルウィンドウ背景、トースト背景、非選択ピルボタン背景、プロジェクトレールの実行中ドット（`status_running`）の背面ハロー |
| `surface_subtle` | `tertiary` 寄りの淡いハイライト面 | **ターミナル一覧行（`TerminalListItem`）の Hover（不透明度 60%）／Pressed（不透明度 80%）**、ピルボタン・アイコンボタンの Hover 背景、バッジ背景、スプリッターのドラッグ中ハイライト |
| `surface_secondary_subtle` | `secondary` 寄りの選択・アクティブ面 | **プロジェクトレール（`ProjectRail`）のアクティブタイルの塗りつぶし**、**ターミナル一覧行（`TerminalListItem`）の Active 行の塗りつぶし** |

### 2.2 ブランド＆アクセントカラー（Brand Roles）

| トークン名 | 役割・意味 | 実際に使われている UI 部品・状態 |
|---|---|---|
| `primary` | メインのブランドアクセント色 | プライマリボタン（塗り）、フォーカスリング（`FocusRing`）、アクティブなメインターミナル／ビューアの外枠（2px）、スプリッターのホバー／ドラッグ線、プレビューカード下部グラデーションバーの始点（0%） |
| `primary_soft` | `primary` の淡いティント色 | **サイドバー外枠（1px）**、**プロジェクトレールの非アクティブタイル枠線（1px）**、プレビューカードの Hover 枠線、メインターミナル／ビューアのヘッダー下部境界線 |
| `on_primary` | `primary` 塗りの上に乗る文字・アイコン色 | プライマリボタンのラベル文字、**プロジェクトレールの入力待ちドット（`attention`）内の件数数字（`1`〜`9+`）**、トーストのプライマリバッジ文字 |
| `on_primary_soft` | 選択・ソフト塗りの上に乗る強調文字色 | **プロジェクトレールのアクティブタイル文字（2 文字ラベル）**、**ターミナル一覧行の Active 行のターミナル名文字**、メインターミナル／ビューアのヘッダータイトル文字（フォーカス時） |
| `secondary` | 第 2 アクセント色 | **アクティブな `PreviewCard`（上部カルーセル）の外枠（2px）**、プレビューカード下部グラデーションバーの中間点（50%） |
| `secondary_soft` | `secondary` のソフト枠線・背景色 | **プロジェクトレールのアクティブタイル枠線（1px）**、**ターミナル一覧行の Active 行の枠線（1px）** |
| `tertiary` | 第 3 アクセント色 | プレビューカード下部グラデーションバーの終点（100%） |

### 2.3 テキスト＆境界線（Text & Lines）

| トークン名 | 役割・意味 | 実際に使われている UI 部品・状態 |
|---|---|---|
| `on_surface` | `surface` 上の標準テキスト色 | プロジェクト名ヘッダー、ターミナル一覧行（Idle / Hover / Waiting）のターミナル名、モーダル見出し・本文、ボタン文字 |
| `on_surface_variant` | `surface` 上の補助・セカンダリテキスト色 | **プロジェクトレールの非アクティブタイル文字**、サイドバーのセクション見出し（`Current Project` 等）、ターミナル一覧行のサブテキスト（カレントディレクトリ `~/...` や `host · role`）、アイコンボタン（`+` / `*` / `<<`）の通常時アイコン色 |
| `outline` | コントロールの明瞭な境界線（対 `surface` 3.0:1 以上） | テキスト入力欄（`TextField`）の枠線、アウトラインボタンの枠線、リモート入力パネルやトーストの境界線 |
| `outline_variant` | 控えめな区切り線（ヘアライン） | **プロジェクトレールとサイドバーパネルの間の 1px 縦区切り線**、プロジェクトレール下部のボタンエリア上の 1px 横区切り線、スプリッターの通常線、モーダル内の区切り線 |

### 2.4 ターミナルカード外枠（Terminal Card Chrome — 全テーマ共通でダーク調）

| トークン名 | 役割・意味 | 実際に使われている UI 部品・状態 |
|---|---|---|
| `terminal_bg` | ターミナルカード本体の背景色 | `MainTerminalContainer`・`PreviewCard`・`ViewerContainer` のベース背景 |
| `terminal_header` | ターミナルカード上部ヘッダー帯の背景色 | メインターミナル（32px 高）、プレビューカード（28px 高）、ファイルビューアのヘッダーバー背景 |
| `terminal_border` | ターミナルカードの通常時枠線 | 非アクティブ時のメインターミナル・プレビューカード・ビューアの 1px 外枠 |
| `terminal_fg` | ターミナルヘッダー内の標準文字色 | 非アクティブなプレビューカードのタイトル、メインターミナルヘッダーの補助文字 |
| `terminal_accent_1` | ターミナルヘッダー強調色（Mint トーン） | **アクティブな `PreviewCard` のヘッダータイトル文字色**、ターミナル背景ダミーグリッド（`TerminalBackdrop`）のアクセント文字 1 |
| `terminal_accent_2` | ターミナル背景補助色（Sky トーン） | ターミナル背景ダミーグリッド（`TerminalBackdrop`）のアクセント文字 2 |

### 2.5 ステータス＆固定ルール色（Status & Fixed Rules）

| トークン名 | 役割・意味 | 実際に使われている UI 部品・状態 |
|---|---|---|
| `attention` | 入力待ち（Waiting）のアンバー強調色 | **プロジェクトレールの入力待ちドット（右上の丸バッジ）塗り**、**ターミナル一覧の Waiting 行の左端 3px バー＆右端の経過時間文字**、Waiting 状態のプレビューカード 2px 枠線 |
| `attention_soft` | 入力待ち（Waiting）の淡い背景色 | **ターミナル一覧の Waiting 行（非アクティブ時）の背景塗り（不透明度 75%）** |
| `danger` / `error` | 破壊的操作・エラーの赤系アクセント | 削除確認モーダル等の Danger ボタン塗り、プロジェクトヘッダーのエラー表示 |
| `on_danger` | `danger` ボタン上の文字色 | Light モードでは `#FFFFFF`、Dark モードでは `#1F0A0A`（純粋 8-Bit の `#FF0000` 上では `#000000`） |
| `status_running` | コマンド実行中ステータス色（`#3B82F6` 固定） | **プロジェクトレール右下の実行中ドット（青丸）**、ヘッダーステータスラベル |
| `status_success` | コマンド正常終了ステータス色（`#22C55E` 固定） | 完了トースト・ステータスラベル（緑） |
| `status_failed` | コマンド異常終了ステータス色（`#EF4444` 固定） | 失敗トースト・ステータスラベル（赤） |
| `scrim` / `bell_flash` | モーダル背景幕（`#000000`）／ベルフラッシュ（`#FFFFFF`） | モーダル表示時の背景暗転オーバーレイ、ビジュアルベル点滅 |

---

## 3. 全 24 GUI テーマ別ビジュアル＆パレット詳細（モダン 16 ＋ 1980s レトロ 8）

各カードの **左側には実際の UI 配置を再現したミニプレビュー（サイドバーの Active/Inactive タイル、Active/Hover/Waiting/Idle 行、アクティブ PreviewCard、ボタン・チップ類）**、**右側には 24 個のテーマトークンすべての色見本と HEX コード** を表示しています。

### Pro テーマ（Dark Pro / Light Pro）

落ち着きのある IDE ライクなグレー＆ブルー（普段使いの標準プロフェッショナル配色）（実装ファイル: `crates/noriba-gallery/src/tokens/themes/pro.rs`）

#### Dark Pro (`pro-dark`)

![Dark Pro 配色と UI プレビュー](themes/gui-pro-dark.svg)

#### Light Pro (`pro-light`)

![Light Pro 配色と UI プレビュー](themes/gui-pro-light.svg)
### Sky テーマ（Dark Sky / Light Sky）

澄んだ空のペールブルー・白い雲・朝焼けピーチ（実装ファイル: `crates/noriba-gallery/src/tokens/themes/sky.rs`）

#### Dark Sky (`sky-dark`)

![Dark Sky 配色と UI プレビュー](themes/gui-sky-dark.svg)

#### Light Sky (`sky-light`)

![Light Sky 配色と UI プレビュー](themes/gui-sky-light.svg)
### Ocean テーマ（Dark Ocean / Light Ocean）

深いマリンブルー・コーラル・波のティール（実装ファイル: `crates/noriba-gallery/src/tokens/themes/ocean.rs`）

#### Dark Ocean (`ocean-dark`)

![Dark Ocean 配色と UI プレビュー](themes/gui-ocean-dark.svg)

#### Light Ocean (`ocean-light`)

![Light Ocean 配色と UI プレビュー](themes/gui-ocean-light.svg)
### Mountain テーマ（Dark Mountain / Light Mountain）

松のグリーン・スレートの岩肌・アースブラウン（実装ファイル: `crates/noriba-gallery/src/tokens/themes/mountain.rs`）

#### Dark Mountain (`mountain-dark`)

![Dark Mountain 配色と UI プレビュー](themes/gui-mountain-dark.svg)

#### Light Mountain (`mountain-light`)

![Light Mountain 配色と UI プレビュー](themes/gui-mountain-light.svg)
### Meadow テーマ（Dark Meadow / Light Meadow）

若草グリーン・たんぽぽイエロー・そよ風ブルー（実装ファイル: `crates/noriba-gallery/src/tokens/themes/meadow.rs`）

#### Dark Meadow (`meadow-dark`)

![Dark Meadow 配色と UI プレビュー](themes/gui-meadow-dark.svg)

#### Light Meadow (`meadow-light`)

![Light Meadow 配色と UI プレビュー](themes/gui-meadow-light.svg)
### Cute テーマ（Dark Cute / Light Cute）

ピンク・ピーチ・ライラックのパステルトーン（実装ファイル: `crates/noriba-gallery/src/tokens/themes/cute.rs`）

#### Dark Cute (`cute-dark`)

![Dark Cute 配色と UI プレビュー](themes/gui-cute-dark.svg)

#### Light Cute (`cute-light`)

![Light Cute 配色と UI プレビュー](themes/gui-cute-light.svg)
### Cool テーマ（Dark Cool / Light Cool）

ブラック＆シルバーにレーシングレッドのアクセント（実装ファイル: `crates/noriba-gallery/src/tokens/themes/cool.rs`）

#### Dark Cool (`cool-dark`)

![Dark Cool 配色と UI プレビュー](themes/gui-cool-dark.svg)

#### Light Cool (`cool-light`)

![Light Cool 配色と UI プレビュー](themes/gui-cool-light.svg)
### Pop テーマ（Dark Pop / Light Pop）

ビビッドなマゼンタ・シアン・イエロー（実装ファイル: `crates/noriba-gallery/src/tokens/themes/pop.rs`）

#### Dark Pop (`pop-dark`)

![Dark Pop 配色と UI プレビュー](themes/gui-pop-dark.svg)

#### Light Pop (`pop-light`)

![Light Pop 配色と UI プレビュー](themes/gui-pop-light.svg)
### 8-Bit テーマ（Dark 8-Bit / Light 8-Bit） 🕹️【1980s レトロ】

【1980s レトロ】R・G・B がすべて 00 または FF の純粋デジタル 8 色（#000000, #0000FF, #FF0000, #FF00FF, #00FF00, #00FFFF, #FFFF00, #FFFFFF）のみで全 24 トークンを構成した真の 8 ビット PC パレット（実装ファイル: `crates/noriba-gallery/src/tokens/themes/eightbit.rs`）

#### Dark 8-Bit (`eightbit-dark`)

![Dark 8-Bit 配色と UI プレビュー](themes/gui-eightbit-dark.svg)

#### Light 8-Bit (`eightbit-light`)

![Light 8-Bit 配色と UI プレビュー](themes/gui-eightbit-light.svg)
### Green CRT テーマ（Dark Green CRT / Light Green CRT） 🕹️【1980s レトロ】

【1980s レトロ】P1 / P39 蛍光体のグリーンディスプレイ単色 CRT（Dark: 暗緑ブラウン管×蛍光グリーン発光、Light: 80年代反射型グリーン液晶・ポケコン／ゲームボーイ風セージグリーン）（実装ファイル: `crates/noriba-gallery/src/tokens/themes/green_crt.rs`）

#### Dark Green CRT (`green-crt-dark`)

![Dark Green CRT 配色と UI プレビュー](themes/gui-green-crt-dark.svg)

#### Light Green CRT (`green-crt-light`)

![Light Green CRT 配色と UI プレビュー](themes/gui-green-crt-light.svg)
### Amber CRT テーマ（Dark Amber CRT / Light Amber CRT） 🕹️【1980s レトロ】

【1980s レトロ】P3 蛍光体のアンバー（オレンジ）単色 CRT（Dark: 焦げ茶ブラウン管×琥珀〜黄金色の発光、Light: ヴィンテージ琥珀セピア＆プラズマアンバー調）（実装ファイル: `crates/noriba-gallery/src/tokens/themes/amber_crt.rs`）

#### Dark Amber CRT (`amber-crt-dark`)

![Dark Amber CRT 配色と UI プレビュー](themes/gui-amber-crt-dark.svg)

#### Light Amber CRT (`amber-crt-light`)

![Light Amber CRT 配色と UI プレビュー](themes/gui-amber-crt-light.svg)
### Mono CRT テーマ（Dark Mono CRT / Light Mono CRT） 🕹️【1980s レトロ】

【1980s レトロ】P4 蛍光体の白黒モノクローム CRT（Dark: カーボンブラック×蛍光ホワイト＆シルバー階調、Light: 初期ワークステーション／Classic Mac 風ペーパーホワイト単色表示）（実装ファイル: `crates/noriba-gallery/src/tokens/themes/mono_crt.rs`）

#### Dark Mono CRT (`mono-crt-dark`)

![Dark Mono CRT 配色と UI プレビュー](themes/gui-mono-crt-dark.svg)

#### Light Mono CRT (`mono-crt-light`)

![Light Mono CRT 配色と UI プレビュー](themes/gui-mono-crt-light.svg)


---

## 4. 全 15 ターミナルカラースキーム（モダン 11 ＋ 1980s レトロ 4）

ターミナル内部の描画に使われる全 15 種類のプリセット（`crates/noriba-config/src/color_scheme.rs` の `BUILTIN_SCHEMES`）です。

### 4.1 ターミナル配色の構造と使われ方

| フィールド | 役割・使われ方 |
|---|---|
| `default_bg` | ターミナル画面のデフォルト背景色（SGR 49 リセット時の背景） |
| `default_fg` | ターミナル画面のデフォルト文字色（SGR 39 リセット時の文字） |
| `selection_bg` | マウスドラッグ等でテキストを選択した際の選択範囲ハイライト背景色 |
| `palette[0..7]` | 標準 ANSI 8 色（0: Black, 1: Red, 2: Green, 3: Yellow, 4: Blue, 5: Magenta, 6: Cyan, 7: White — SGR 30〜37 / 40〜47） |
| `palette[8..15]` | 高輝度（Bright）ANSI 8 色（8: BrBlack/コメントやグレー文字によく使われる, 9: BrRed, 10: BrGreen, 11: BrYellow, 12: BrBlue, 13: BrMagenta, 14: BrCyan, 15: BrWhite — SGR 90〜97 / 100〜107） |
| `preview_dots[0..2]` | 設定モーダルのテーマ選択ドロップダウン等に表示される 3 色プレビュードット（背景・前景・アクセント） |

### 4.2 全 15 ターミナルカラースキームのコントラスト一覧

| スキーム名 (`id`) | 背景 (`default_bg`) | 文字 (`default_fg` ＆ 対背景比) | 選択背景 (`selection_bg` ＆ 対背景比) | ANSI 8 (`BrBlack` ＆ 対背景比) |
|---|---|---|---|---|
| **noriba Dark** (`noriba-dark`) | `#181818` | `#DCDCDC` (**12.95:1**) | `#3A5B8F` (**2.60:1**) | `#555555` (2.38:1) |
| **noriba Light** (`noriba-light`) | `#F8F9FA` | `#212529` (**14.63:1**) | `#B3D7FF` (**1.41:1**) | `#666666` (5.45:1) |
| **Campbell** (`campbell`) | `#0C0C0C` | `#CCCCCC` (**12.18:1**) | `#FFFFFF` (**19.56:1**) | `#767676` (4.31:1) |
| **Campbell PowerShell** (`campbell-powershell`) | `#012456` | `#CCCCCC` (**9.42:1**) | `#FFFFFF` (**15.13:1**) | `#767676` (3.33:1) |
| **One Half Dark** (`one-half-dark`) | `#282C34` | `#DCDFE4` (**10.48:1**) | `#474E5D` (**1.68:1**) | `#5C6370` (2.32:1) |
| **One Half Light** (`one-half-light`) | `#FAFAFA` | `#383A42` (**10.86:1**) | `#BFCEE9` (**1.52:1**) | `#4F525D` (7.46:1) |
| **Nord** (`nord`) | `#2E3440` | `#D8DEE9` (**9.25:1**) | `#434C5E` (**1.45:1**) | `#4C566A` (1.69:1) |
| **Dracula** (`dracula`) | `#282A36` | `#F8F8F2` (**13.36:1**) | `#44475A` (**1.56:1**) | `#6272A4` (3.03:1) |
| **Solarized Dark** (`solarized-dark`) | `#002B36` | `#839496` (**4.75:1**) | `#073642` (**1.15:1**) | `#002B36` (1.00:1) |
| **Solarized Light** (`solarized-light`) | `#FDF6E3` | `#657B83` (**4.13:1**) | `#EEE8D5` (**1.14:1**) | `#FDF6E3` (1.00:1) |
| **Monokai** (`monokai`) | `#272822` | `#F8F8F2` (**13.94:1**) | `#49483E` (**1.61:1**) | `#75715E` (3.03:1) |
| **Retro 8-Bit RGB** 🕹️【1980s レトロ】 (`retro-8bit`) | `#000000` | `#FFFFFF` (**21.00:1**) | `#0000FF` (**2.44:1**) | `#00FFFF` (16.75:1) |
| **Green CRT (P1)** 🕹️【1980s レトロ】 (`green-crt`) | `#030A04` | `#33FF33` (**14.77:1**) | `#144518` (**1.81:1**) | `#22992E` (5.40:1) |
| **Amber CRT (P3)** 🕹️【1980s レトロ】 (`amber-crt`) | `#0D0702` | `#FFB000` (**10.93:1**) | `#4A2804` (**1.52:1**) | `#B36B00` (4.79:1) |
| **Mono CRT (P4)** 🕹️【1980s レトロ】 (`mono-crt`) | `#08090B` | `#E2E8F0` (**16.16:1**) | `#2D3542` (**1.61:1**) | `#788394` (5.19:1) |


### 4.3 各ターミナルカラースキームのビジュアルプレビュー

### noriba Dark (`noriba-dark`)

![noriba Dark ターミナル配色](themes/term-noriba-dark.svg)
### noriba Light (`noriba-light`)

![noriba Light ターミナル配色](themes/term-noriba-light.svg)
### Campbell (`campbell`)

![Campbell ターミナル配色](themes/term-campbell.svg)
### Campbell PowerShell (`campbell-powershell`)

![Campbell PowerShell ターミナル配色](themes/term-campbell-powershell.svg)
### One Half Dark (`one-half-dark`)

![One Half Dark ターミナル配色](themes/term-one-half-dark.svg)
### One Half Light (`one-half-light`)

![One Half Light ターミナル配色](themes/term-one-half-light.svg)
### Nord (`nord`)

![Nord ターミナル配色](themes/term-nord.svg)
### Dracula (`dracula`)

![Dracula ターミナル配色](themes/term-dracula.svg)
### Solarized Dark (`solarized-dark`)

![Solarized Dark ターミナル配色](themes/term-solarized-dark.svg)
### Solarized Light (`solarized-light`)

![Solarized Light ターミナル配色](themes/term-solarized-light.svg)
### Monokai (`monokai`)

![Monokai ターミナル配色](themes/term-monokai.svg)
### Retro 8-Bit RGB (`retro-8bit`) 🕹️【1980s レトロ】

![Retro 8-Bit RGB ターミナル配色](themes/term-retro-8bit.svg)
### Green CRT (P1) (`green-crt`) 🕹️【1980s レトロ】

![Green CRT (P1) ターミナル配色](themes/term-green-crt.svg)
### Amber CRT (P3) (`amber-crt`) 🕹️【1980s レトロ】

![Amber CRT (P3) ターミナル配色](themes/term-amber-crt.svg)
### Mono CRT (P4) (`mono-crt`) 🕹️【1980s レトロ】

![Mono CRT (P4) ターミナル配色](themes/term-mono-crt.svg)
