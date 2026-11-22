# テーマと配色ガイド（GUI 26 テーマ ＆ ターミナル 29 カラースキーム）

noriba のウィンドウ全体を彩る **GUI テーマ（13 コンセプト × Light / Dark ＝ 全 26 テーマ）** と、ターミナル画面内の文字・ANSI 16 色を決める **ターミナルカラースキーム（全 29 種類）** のビジュアルカタログです。

**Settings**（`Ctrl+,` / `⌘,`）の **Appearance** タブで GUI テーマを、**Terminal** タブでターミナルカラースキームを選択できます。

---

## 1. 全 26 GUI テーマ（モダン 18 ＋ 1980s レトロ 8）一括比較ボード

サイドバー（アクティブ／非アクティブなプロジェクトタイル、およびアクティブ行／ホバー行）の見え方を全 26 テーマ横並びで比較したビジュアルボードです。

![全 26 GUI テーマのサイドバー比較](themes/gui-active-comparison.svg)

---

## 2. 全 26 GUI テーマ別ビジュアルプレビュー（モダン 18 ＋ 1980s レトロ 8）

各カードの左側には UI プレビュー（サイドバー、プレビューカード、ボタン・チップ類）、右側には各テーマのカラーパレット見本を表示しています。

パレット見本にはステータスドットの色も含まれます。`status_running`（エージェント作業中）、`status_success`（完了）、`status_failed`（エラー・コマンド失敗）に加え、常に暗いターミナルヘッダー上で別の値が必要なテーマには `(on header)` の見本もあります。待機ドットは `attention` を使います。どのテーマも、コンセプトに合わせて色を調整しつつ、乗る面の上で 3 : 1 以上の読みやすさを保っています。

### Pro テーマ（Dark Pro / Light Pro）

落ち着きのある IDE ライクなグレー＆ブルー（普段使いの標準プロフェッショナル配色）

#### Dark Pro (`pro-dark`)

![Dark Pro 配色と UI プレビュー](themes/gui-pro-dark.svg)

#### Light Pro (`pro-light`)

![Light Pro 配色と UI プレビュー](themes/gui-pro-light.svg)

### Sky テーマ（Dark Sky / Light Sky）

快晴のスカイブルー・白い雲・太陽の光ゴールド（noriba のデフォルトテーマは Light Sky）

#### Dark Sky (`sky-dark`)

![Dark Sky 配色と UI プレビュー](themes/gui-sky-dark.svg)

#### Light Sky (`sky-light`)

![Light Sky 配色と UI プレビュー](themes/gui-sky-light.svg)

### Ocean テーマ（Dark Ocean / Light Ocean）

深遠なコバルトブルー・大海原・白波と水面のアクア

#### Dark Ocean (`ocean-dark`)

![Dark Ocean 配色と UI プレビュー](themes/gui-ocean-dark.svg)

#### Light Ocean (`ocean-light`)

![Light Ocean 配色と UI プレビュー](themes/gui-ocean-light.svg)

### Mountain テーマ（Dark Mountain / Light Mountain）

松のグリーン・スレートの岩肌・アースブラウン

#### Dark Mountain (`mountain-dark`)

![Dark Mountain 配色と UI プレビュー](themes/gui-mountain-dark.svg)

#### Light Mountain (`mountain-light`)

![Light Mountain 配色と UI プレビュー](themes/gui-mountain-light.svg)

### Meadow テーマ（Dark Meadow / Light Meadow）

若草グリーン・たんぽぽイエロー・そよ風ブルー

#### Dark Meadow (`meadow-dark`)

![Dark Meadow 配色と UI プレビュー](themes/gui-meadow-dark.svg)

#### Light Meadow (`meadow-light`)

![Light Meadow 配色と UI プレビュー](themes/gui-meadow-light.svg)

### Cute テーマ（Dark Cute / Light Cute）

ピンク・ピーチ・ライラックのパステルトーン

#### Dark Cute (`cute-dark`)

![Dark Cute 配色と UI プレビュー](themes/gui-cute-dark.svg)

#### Light Cute (`cute-light`)

![Light Cute 配色と UI プレビュー](themes/gui-cute-light.svg)

### Cool テーマ（Dark Cool / Light Cool）

ブラック＆シルバーにレーシングレッドのアクセント

#### Dark Cool (`cool-dark`)

![Dark Cool 配色と UI プレビュー](themes/gui-cool-dark.svg)

#### Light Cool (`cool-light`)

![Light Cool 配色と UI プレビュー](themes/gui-cool-light.svg)

### Pop テーマ（Dark Pop / Light Pop）

ビビッドなマゼンタ・シアン・イエロー

#### Dark Pop (`pop-dark`)

![Dark Pop 配色と UI プレビュー](themes/gui-pop-dark.svg)

#### Light Pop (`pop-light`)

![Light Pop 配色と UI プレビュー](themes/gui-pop-light.svg)

### 8-Bit テーマ（Dark 8-Bit / Light 8-Bit） 🕹️【1980s レトロ】

R・G・B がすべて `00` または `FF` の純粋デジタル 8 色（`#000000`, `#0000FF`, `#FF0000`, `#FF00FF`, `#00FF00`, `#00FFFF`, `#FFFF00`, `#FFFFFF`）のみで構成した 1980 年代 8 ビット PC パレット

#### Dark 8-Bit (`eightbit-dark`)

![Dark 8-Bit 配色と UI プレビュー](themes/gui-eightbit-dark.svg)

#### Light 8-Bit (`eightbit-light`)

![Light 8-Bit 配色と UI プレビュー](themes/gui-eightbit-light.svg)

### Green CRT テーマ（Dark Green CRT / Light Green CRT） 🕹️【1980s レトロ】

P1 / P39 蛍光体のグリーンディスプレイ単色 CRT（Dark: 暗緑ブラウン管×蛍光グリーン発光、Light: 80 年代反射型グリーン液晶調）

#### Dark Green CRT (`green-crt-dark`)

![Dark Green CRT 配色と UI プレビュー](themes/gui-green-crt-dark.svg)

#### Light Green CRT (`green-crt-light`)

![Light Green CRT 配色と UI プレビュー](themes/gui-green-crt-light.svg)

### Amber CRT テーマ（Dark Amber CRT / Light Amber CRT） 🕹️【1980s レトロ】

P3 蛍光体のアンバー（オレンジ）単色 CRT（Dark: 焦げ茶ブラウン管×琥珀〜黄金色の発光、Light: ヴィンテージ琥珀セピア＆プラズマアンバー調）

#### Dark Amber CRT (`amber-crt-dark`)

![Dark Amber CRT 配色と UI プレビュー](themes/gui-amber-crt-dark.svg)

#### Light Amber CRT (`amber-crt-light`)

![Light Amber CRT 配色と UI プレビュー](themes/gui-amber-crt-light.svg)

### Mono CRT テーマ（Dark Mono CRT / Light Mono CRT） 🕹️【1980s レトロ】

P4 蛍光体の白黒モノクローム CRT（Dark: カーボンブラック×蛍光ホワイト＆シルバー階調、Light: 初期ワークステーション／Classic Mac 風ペーパーホワイト単色表示）

#### Dark Mono CRT (`mono-crt-dark`)

![Dark Mono CRT 配色と UI プレビュー](themes/gui-mono-crt-dark.svg)

#### Light Mono CRT (`mono-crt-light`)

![Light Mono CRT 配色と UI プレビュー](themes/gui-mono-crt-light.svg)

### Christmas テーマ（Dark Christmas / Light Christmas） 🎄

ヒイラギの赤、モミの木のグリーン、キャンドルのあたたかなゴールド

#### Dark Christmas (`christmas-dark`)

![Dark Christmas 配色と UI プレビュー](themes/gui-christmas-dark.svg)

#### Light Christmas (`christmas-light`)

![Light Christmas 配色と UI プレビュー](themes/gui-christmas-light.svg)

---

## 3. 全 29 ターミナルカラースキーム ビジュアルカタログ

全 29 種類の配色で、ANSI の全スロットの背景色とのコントラスト比を 2.0:1 以上にしていて、文字が背景に溶けて消えることはありません。各カードには、スロットごとの背景色とのコントラスト比 (例: `4.3x`) を載せています。

### 3.1 定番・ビルトインプリセット（既存 15 テーマ・全色コントラスト修正版）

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

---

### 3.2 極端な世界観・自然・和風コンセプト 6 選

どんな人でも「あ、これかわいい！かっこいい！」と直感できる、極端で個性的な色彩の世界観テーマ群です：

#### Sweet Sakura (`sweet-sakura`) 🌸
- **コンセプト**: いちごミルクと桜色に染まった、全力で甘くてかわいいベリーピンクの世界🍰💖
- **デフォルト背景色**: `#2b1424` | **文字色**: `#ffc2e2` | **選択背景**: `#662650`

![Sweet Sakura ターミナル配色](themes/term-sweet-sakura.svg)

#### Clear Sky (`clear-sky`) 🌤️
- **コンセプト**: どこまでも澄み渡る青空と太陽の光。爽快感 120% のシアン＆スカイブルー世界✈️☀️
- **デフォルト背景色**: `#0c2238` | **文字色**: `#bde8ff` | **選択背景**: `#1d4d7d`

![Clear Sky ターミナル配色](themes/term-clear-sky.svg)

#### Deep Ocean (`deep-ocean`) 🌊
- **コンセプト**: 深海の静寂とエメラルドグリーン。発光サンゴやウルトラマリンが輝く神秘の海🐬🏝️
- **デフォルト背景色**: `#041824` | **文字色**: `#9df2ea` | **選択背景**: `#0c3f5e`

![Deep Ocean ターミナル配色](themes/term-deep-ocean.svg)

#### Deep Forest (`deep-forest`) 🌲
- **コンセプト**: 針葉樹林の深い緑、木漏れ日、野生の木の実。圧倒的な森林浴体験をターミナルに🍃🦉
- **デフォルト背景色**: `#0f2016` | **文字色**: `#d4eed8` | **選択背景**: `#234731`

![Deep Forest ターミナル配色](themes/term-deep-forest.svg)

#### Cosmic Nebula (`cosmic-nebula`) 🌌
- **コンセプト**: 漆黒の宇宙空間に浮かぶ紫の星雲、超新星爆発のネオン、きらめく星々の光芒🪐✨
- **デフォルト背景色**: `#0a0817` | **文字色**: `#e8e0ff` | **選択背景**: `#35265c`

![Cosmic Nebula ターミナル配色](themes/term-cosmic-nebula.svg)

#### Uji Matcha (`uji-matcha`) 🍵
- **コンセプト**: 宇治抹茶の濃厚な深緑に、和三盆糖の上品な甘みと小豆の渋みを添えた和菓子調🍵🍡
- **デフォルト背景色**: `#1b2117` | **文字色**: `#e2dfce` | **選択背景**: `#3b4a32`

![Uji Matcha ターミナル配色](themes/term-uji-matcha.svg)

---

### 3.3 現代のスタンダード大人気テーマ 6 選

現代のエディタ・ターミナル界隈で絶大な支持を集める大人気パレット群です：

#### Catppuccin Mocha (`catppuccin-mocha`) ☕
- **コンセプト**: 世界中で大人気のパステル調ダーク。ラベンダーやピーチなど優しい色合い🌸
- **デフォルト背景色**: `#1e1e2e` | **文字色**: `#cdd6f4` | **選択背景**: `#585b70`

![Catppuccin Mocha ターミナル配色](themes/term-catppuccin-mocha.svg)

#### Catppuccin Latte (`catppuccin-latte`) 🍨
- **コンセプト**: ふんわり柔らかい白基調のパステルライト。目に優しく最高にキュート🍰
- **デフォルト背景色**: `#eff1f5` | **文字色**: `#4c4f69` | **選択背景**: `#bcc0cc`

![Catppuccin Latte ターミナル配色](themes/term-catppuccin-latte.svg)

#### Rosé Pine (`rose-pine`) 💐
- **コンセプト**: ダスティローズ、ライラック、ゴールド。洗練されたお洒落な上品ダーク💐
- **デフォルト背景色**: `#191724` | **文字色**: `#e0def4` | **選択背景**: `#403d52`

![Rosé Pine ターミナル配色](themes/term-rose-pine.svg)

#### Tokyo Night (`tokyo-night`) 🌃
- **コンセプト**: 深い夜空に東京のビル群とネオンが輝く、超スタイリッシュな定番ダーク🌃✨
- **デフォルト背景色**: `#1a1b26` | **文字色**: `#a9b1d6` | **選択背景**: `#33467c`

![Tokyo Night ターミナル配色](themes/term-tokyo-night.svg)

#### Kanagawa Wave (`kanagawa-wave`) 🌊
- **コンセプト**: 葛飾北斎『富嶽三十六景 神奈川沖浪裏』の海と空を思わせる、日本の伝統色テーマ🌊🗻
- **デフォルト背景色**: `#1f1f28` | **文字色**: `#dcd7ba` | **選択背景**: `#2d4f67`

![Kanagawa Wave ターミナル配色](themes/term-kanagawa-wave.svg)

#### Synthwave '84 (`synthwave-84`) ⚡
- **コンセプト**: ビビッドなネオンピンク＆シアンが暗闇に浮かぶ、サイバーパンク感全開の個性派⚡🕹️
- **デフォルト背景色**: `#262335` | **文字色**: `#ffffff` | **選択背景**: `#614d85`

![Synthwave '84 ターミナル配色](themes/term-synthwave-84.svg)

---

### 3.4 季節のテーマ

ホリデーシーズンを彩る、季節限定気分の配色です：

#### Christmas Dark (`christmas-dark`) 🎄
- **コンセプト**: 常緑樹の夜にヒイラギの赤、モミの木のグリーン、キャンドルのゴールドが灯る、あたたかなクリスマスの夜🎅✨
- **デフォルト背景色**: `#0f1a14` | **文字色**: `#eae6df` | **選択背景**: `#632229`

![Christmas Dark ターミナル配色](themes/term-christmas-dark.svg)

#### Christmas Light (`christmas-light`) 🎁
- **コンセプト**: 霧がかったやわらかなセージに、深いヒイラギの赤とモミの木のグリーン、アンティークゴールドを添えた昼のクリスマス🎁❄️
- **デフォルト背景色**: `#d8e5d6` | **文字色**: `#162118` | **選択背景**: `#e3bfc4`

![Christmas Light ターミナル配色](themes/term-christmas-light.svg)
