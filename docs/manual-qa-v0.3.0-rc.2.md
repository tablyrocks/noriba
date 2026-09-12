# Manual QA — v0.3.0-rc.2 (UI Reset Phase 2: Composed Widgets)

対象: `noriba-gallery` の Widgets ページ (spec §3.2 の 13 widget)。
起動: `cargo run -p noriba-gallery` → マウスホイールで下方向にスクロール。

本フェーズでは `noriba-gui` (本体 app) に一切変更を入れていない。
`cargo run -p noriba-gui` の挙動が v0.3.0-rc.1 から変わっていないことも併せて確認する。

## 0. 前提チェック

- [ ] `cargo run -p noriba-gui` が従来どおり起動し、PowerShell セッションが使える
- [ ] `cargo run -p noriba-gallery` が起動し、Primitives ページが P1 と同じに見える

## 1. Buttons & Badges

- [ ] `PillButton` Primary / Secondary / Ghost の 3 行がある
- [ ] 各行に Idle / Hover / Pressed / Focused / Active / Disabled の 6 状態が並ぶ
- [ ] **Active 列が Idle 列と同じ見た目** — これは仕様通り。spec §6.5 の Active は
      「list item bg = ...」と list 行に限定されており、ボタンは選択対象ではない
      (`TerminalListItem` / `ProjectNode` の Active でのみ sky 系に変わる)
- [ ] すべて **pill 形状** (角が完全な半円)
- [ ] Hover は mint 系の薄いウォッシュ、Pressed はそれより濃い
- [ ] Focused に teal の枠 + 外側のハロが出ている
- [ ] Disabled が約 40% の不透明度に落ちている
- [ ] `IconButton` Ghost 行は Idle で背景なし、Filled 行は Idle でも teal-soft のチップが出る
- [ ] 右側のアイコン一覧 (edit / delete / close / chevron×3 / terminal) が
      **どれも豆腐 (□) になっていない**
- [ ] `Badge` の 1 / 10 / 999 が桁数に応じて横に伸びる、数字が中央に来ている
- [ ] `PillButton` のラベルがボタンからはみ出していない (3 行 × 6 状態すべて)

## 2. Sidebar family

- [ ] `SidebarHeader` に "PROJECTS" と右端の `+` ボタンがある
- [ ] ヘッダ下端に 1px の区切り線がある
- [ ] `TerminalListItem` の active だけが **sky 系の背景 + 水色の枠 + 濃い teal 文字**
- [ ] hover は mint ウォッシュ、idle は背景なし
- [ ] `ProjectNode` collapsed は chevron が右向き、expanded は下向き
- [ ] expanded の子ターミナル行が **2px の縦レール** の右にインデントして並ぶ
- [ ] hover 列にだけ赤い 🗑 が出ている
- [ ] **Default project 列には 🗑 が出ていない** (下の「判断確認」参照)
- [ ] `Sidebar` が白カード + teal の細枠 + やわらかい teal 影で、角丸が 20px
- [ ] Sidebar の中身が**カードの外にはみ出していない** (下端で切れている)

## 3. Right side family

- [ ] `ProjectHeader` にプロジェクト名 + ✎ + 🗑 + 右端に `+ PS5` `+ PS7` `+ WSL`
- [ ] 3 つの shell ボタンが右端で揃って終わっている
- [ ] `+ PS5` `+ PS7` `+ WSL` の 3 つとも 1 行で収まっている
- [ ] `ProjectHeader` のプロジェクト名が 1 行で、✎ と 🗑 が shell pill に重なっていない
- [ ] 名前が長すぎる場合、**末尾ではなく中央**が `…` で省略される
      (`Payment Webhook (:4242)` → `Payment…4242)` のように、末尾のポート番号が残る)。
      これは仕様であってバグではない
- [ ] `PreviewCard` の active だけ **下端に teal→sky→mint のグラデーションバー**がある
- [ ] グラデーションバーがカードの丸角からはみ出していない
- [ ] `PreviewCard` ヘッダの `✕` ボタンを **hover した状態**で見て、窮屈すぎないか判断してほしい。
      `HEADER_HEIGHT_PX` = 28.0 に対して Sm の IconButton も 28.0 なので縦オフセットが
      `(28 - 28) / 2 = 0`。**idle では chip が描かれないので問題は見えず、hover した瞬間だけ**
      `Radius::Full` の 28px 円がヘッダ帯の上下辺にちょうど接する（はみ出しかけて見えるはず）。
      詰まって見えるなら **`HEADER_HEIGHT_PX` を 32.0 に上げるのが最も素直** — 上下 2px の余白が
      でき、body は 112 − 32 = 80px 残るので 0.45x グリッドには十分足りる。
      `IconButtonSize::Xs` を新設する案は 13 widget に波及するので現時点では過剰。
      (Task 10 レビュー + 最終レビューの指摘、severity は Minor / visual)
- [ ] active カードの枠が sky 色で 2px、idle は暗いグレー 1px
- [ ] `PreviewCarousel` に 5 枚ぴったり収まっている (6 枚目が見切れている状態ではない)
- [ ] `<` が押せない見た目 (index 1 なので `<` は有効、`>` も有効)
- [ ] カードがビューポートの外に漏れていない
- [ ] `MainTerminalContainer` の角丸が 20px、ヘッダ帯の**上端が丸い**
- [ ] セッション名が teal のピル型チップに入っている
- [ ] 窓の周囲に cyan 寄りのやわらかいグローがある
- [ ] ターミナル背景の行が重なっていない
- [ ] ターミナル背景のサンプル行が暗色背景 (`#0B0F17`) の上に読める文字で出ている
      (`PreviewCard` 側と `MainTerminalContainer` 側の両方)
- [ ] **省略された名前の `…` が □ (豆腐) になっていない** — バンドルフォントに
      U+2026 のグリフが無い場合 `.notdef` が描かれる。`.notdef` にも幅があるため
      **計測では検出できず、目で見るしかない**
- [ ] `Splitter` の idle は点 3 つだけ、hover で薄い帯、dragging で teal の帯 + 濃い点

## 4. Design Language invariants (spec §6.7 の P2 版)

- [ ] 全ボタンが pill 形状
- [ ] 全カード / パネルの角丸が 20px
- [ ] canvas の地色が `#F4FAF8` (わずかにミント)
- [ ] Level 1 影が teal 寄り (青くない)
- [ ] ターミナル内部の暗色が `#0B0F17` (真っ黒ではない)
- [ ] Focused リングが teal 主体
- [ ] JetBrains Mono のセッション名が読みやすい

## 5. 洋一郎さんに判断してほしい項目 (P2 での設計判断)

1. **Default project の 🗑 / ✎ は「非表示」で良いか。**
   spec §3.2 #8 は非表示、spec §6.5 は「opacity 0.4 の Disabled」と書いており
   矛盾していた。P2 は非表示を採用 (絶対に有効化されないボタンはノイズのため)。
2. **SidebarHeader に背景の帯色を敷いていない。**
   mockup の `#f0fdfa` は白との差が 1% 未満で spec §6.1 に token が無く、
   最も近い `surface_mint_subtle` は明らかに濃すぎるため、1px の区切り線のみにした。
3. **ProjectHeader の shell ボタンは `IconButton` ではなく `PillButton`。**
   spec §3.2 #8 は `IconButton×3` と書きつつラベルを `[+ PS5]` 等と指定しており、
   アイコンのみでは区別できないため leading icon 付きの pill にした。
4. **ProjectHeader のプロジェクト名は `HeadlineSm` (18px)。**
   mockup は 14px bold 相当だが、spec §6.2 に 14px の太字 sans token が無い。
5. **`Palette` に `terminal_fg` (`#D1D5DB`) を追加した。**
   spec §6.1 にターミナル本文色の token が無く、ハードコード禁止の制約に抵触したため。
6. **PreviewCard の active グラデーションバーは全幅ではなく左右 16px インセット。**
   角丸 20px のカードでは全幅バーの両端が楔形に切れてしまうため。

## 6. 既知の P2 スコープ外

- マウス操作は一切効かない (P2 は静的スナップショットのみ、ルーティングは P3)
- アニメーション (hover fade / carousel translateX) は動かない (spec §4.5 は P3)
- `noriba-gui` 本体の UI は従来のまま (spec §7.1: P0〜P2 は影響ゼロ)
- **絶対サイズと文字の可読性は判定保留** — gallery は DPI を扱っておらず、
  150% 環境では本来の 1/1.5 の大きさで表示される。サイズ感の判定は P2.5
  (DPI 対応) の完了後に行う。今回見てほしいのは**比率・色・状態遷移・レイアウト**まで
  → rc.3 で回収済み ([`manual-qa-v0.3.0-rc.3.md`](manual-qa-v0.3.0-rc.3.md))
- ターミナル背景は本物のレンダラーではなく静的なサンプル行 (P2.5 で本物に差し替え)
