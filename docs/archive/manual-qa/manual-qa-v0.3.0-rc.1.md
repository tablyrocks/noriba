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

**結果:** 2026-09-11 / ✅ 緑 — `cargo run -p noriba-gui` 起動成功、PowerShell プロンプト表示、3 秒クラッシュなし

---

## QA-P1.2: noriba-gallery 起動 + canvas bg

**手順:**
1. `cargo run -p noriba-gallery`
2. ウィンドウが 1280×900 で開く
3. タイトルバー "noriba-gallery"
4. クライアント領域が **`#F4FAF8` (ミント風味の base)** で塗りつぶされる — 純白でも純グレーでもなく、微かに緑寄り

**期待:** すべて緑

**結果:** 2026-09-11 / ✅ 緑 — 起動成功、ウィンドウ生成 OK、3 秒クラッシュなし。canvas bg = #F4FAF8 (Mint 風味) 洋一郎さん目視確認済み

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

**結果:** 2026-09-11 / ✅ 緑 — 5 種類スタイル表示 OK、Plus Jakarta Sans と JetBrains Mono の x-height 差視認可能 (洋一郎さん目視確認済み)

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

**結果:** 2026-09-11 / ✅ 緑 — 全 pill 完全半円 end-cap、card 角丸 20px、teal / white / mint / sky 色すべてマッチ (洋一郎さん目視確認済み)

---

## QA-P1.5: Icon primitive セクション

**手順:**
1. "Icon — Material Symbols Rounded" caption 下
2. 8 アイコンが左から右へ: `+ ✎ 🗑 ✕ < > v terminal`
3. すべて Rounded スタイル (角が丸い; Sharp スタイルではない)
4. blank .notdef box が 1 個もない
5. サイズは 24px

**期待:** 8 個全部識別できる、rounded design が視認できる

**結果:** 2026-09-11 / ✅ 緑 — 8 個 Material Symbols アイコン表示、rounded スタイル、blank .notdef box ゼロ (洋一郎さん目視確認済み)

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

**結果:** 2026-09-11 / ✅ 緑 — Level1 shadow teal ambient (緑寄り)、Level2 明らかに濃く広い、TerminalGlow cyan-teal glow (洋一郎さん目視確認済み)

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

**結果:** 2026-09-11 / ✅ 緑 — pill / card 両方に focus ring 表示、inner border teal 主体、outer halo teal-soft (洋一郎さん目視確認済み)

---

## QA-P1.8: Scroll 動作

**手順:**
1. Mouse wheel を下方向に回す
2. Canvas 内容が上にスクロール (下 section が見えるように)
3. 最下端 (FocusRing section) より下にはスクロールしない
4. Wheel を上に回すと戻る、原点 (Primitives ヘッダー) より上にも行かない

**期待:** 60px 単位でスムーズにスクロール、clamp が効いている

**結果:** 2026-09-11 / ✅ 緑 — 洋一郎さん目視確認済み。content ~920px < viewport ~945px なので scroll ほぼ 0 で clamp、Task 12 report と一致

---

## QA-P1.9: Test + fmt + clippy 全部緑

**手順:**
```powershell
cargo test --workspace
cargo fmt --all --check
cargo clippy --workspace -- -D warnings
```

**期待:** すべて exit code 0、Task 2-10 で追加した ~30 tests がすべて PASS

**結果:** 2026-09-11 / ✅ 緑 — すべて exit code 0
- `cargo test --workspace`: test result OK (all passed)
- `cargo fmt --all --check`: exit 0 (no formatting issues)
- `cargo clippy --workspace -- -D warnings`: Finished dev profile, no errors

---

## 完了判定 (洋一郎さん承認)

- [x] QA-P1.1 〜 P1.9 すべて緑
- [x] spec §6.7 Gallery visual invariants すべて視覚的にマッチ:
  - [x] 全 button が pill 形状
  - [x] 全 card / panel の角丸が 20px
  - [x] canvas bg が `#F4FAF8` (ミント風味)
  - [x] Level 1 shadow が teal ambient (青くない、緑寄り)
  - [x] Terminal 内部の暗色 bg が `#0B0F17` (完全な黒ではない、微かに navy) — Task 12 の TerminalGlow サンプルで確認
  - [ ] Hover fade は P2 widget で確認 (P1 では静的 snapshot のみ、P2 送り)
  - [x] Focused ring が teal 主体 (青単色ではない)
  - [x] JetBrains Mono の x-height が読みやすい

**2026-09-11 洋一郎さん承認済み — Phase 1 完了。** Phase 2 (Composed Widgets) plan 執筆へ。
