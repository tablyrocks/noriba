# PoC-C Phase A: Zoom (SetTransform) approach による thumbnail 描画 feasibility 検証

> **段階 spike の 1 本目 (D approach、A → B fallback)。** Phase A で ClearType 縮小時の判読性が実用ラインに達すれば PoC-C は Phase A で GO 判定。判読不能なら Phase B (Bitmap cache + high-quality downscale) に進む。
>
> **後続 PoC:** 判定後 → PoC-A (UI framework 選定) → v0.3.0 multi-terminal workspace spec (2026-09-10 洋一郎さんの roadmap 準拠)。

**Goal:** 現行の Direct2D + DirectWrite ClearType 描画において、`ID2D1DeviceContext::SetTransform` で pane 単位に `scale < 1.0` を適用したとき、**縮小された terminal grid の文字が判読可能な品質を保てるか** を実測して判定する。thumbnail は「live 更新される非 active pane の縮小プレビュー」を目的とし、read-only は既存の active_idx routing により追加実装なしで達成される。

**Architecture:** `Renderer::draw_grid_layout` に `pane_zooms: &[f32]` パラメータを追加。pane ごとに `Translate(pane_offset) * Scale(z)` の合成 matrix を `SetTransform` で切り替え、cell 描画コード自体は既存のまま流用する。**注: 当初 plan では `MIN_ZOOM = 0.2` 緩和を予定していたが、実装過程で per-pane zoom は `MIN_ZOOM` の clamp を経由しない (`draw_grid_layout` に生 `&[f32]` を渡す) と判明したため、global zoom の `MIN_ZOOM = 0.5` はそのまま維持し、per-pane zoom のみ CLI 側 (`main.rs`) で `[0.1, 1.0)` に clamp する形に変更。** `noriba-gui` に `--thumbnail-scale <f32>` CLI を追加、Grid 2x2 レイアウトで **非 active pane を全部同一 scale で縮小** する feasibility 検証用の挙動を実装する (実際の "1 active + N thumbnail" 非等分レイアウトは v0.3 本実装で扱う、Phase A の scope 外)。

**Spec:** 本 doc の [判定 threshold](#判定-threshold) 参照。正式 spec doc は作らず、2026-09-10 の brainstorming で洋一郎さんと合意した probe plan を spec surrogate とする。

---

## 判定 threshold

Probe plan (2026-09-10 対話) で洋一郎さんと合意した判定基準:

| レベル | 内容 | 後続アクション |
|---|---|---|
| **PASS** | 0.4x 以上で英字/日本語ともに判読可能、live 更新も違和感なし | A で v0.3 実装 GO、PoC-C 完了 |
| **PARTIAL** | 0.5x でのみ判読可能、それ以下は NG | A 採用可 (thumbnail サイズに制約あり)、PoC-C 完了 |
| **FAIL** | 0.5x でも判読困難、または ClearType 崩れが実用外 | Phase B (Bitmap cache) spike に進む |

**用途前提:** 判読 required (非 active pane の直近 shell output が実際に読める品質を目指す、awareness only ではない)。

---

## Scope

**In scope:**
- pane 単位 SetTransform による縮小描画
- ClearType 描画の判読性実測 (scale 0.5 / 0.4 / 0.3 / 0.25)
- 英字 / 日本語 / 数値 / live 更新 の 4 種コマンドで検証

**Out of scope (Phase A では扱わない):**
- 実 UI 配置 ("1 active + N thumbnail" 非等分レイアウト) — v0.3 本実装
- Bitmap cache + downscale (Phase B の scope)
- 専用 low-DPI TextEngine (approach C の scope)
- Hover 拡大、動的 thumbnail 追加/削除
- Performance 定量計測 (fps / VRAM)

---

## Implementation summary

**Branch:** `spike/poc-c-thumbnail-zoom` (main から分岐、PR 化しない前提)

| Task | Commit | 内容 |
|---|---|---|
| Task 1 | `01e5011` | spike doc スケルトン (本 doc) |
| Task 2a | `c529ff7` | chore(clippy): pre-existing `--all-targets` warning fix (terminal.rs iter::repeat + renderer.rs assert_eq!/false)。spike/poc-d から継承した既存 warning を潰し、Phase A の CI 相当 check をクリーンに保つため |
| Task 2b | `47046f6` | feat(render): `Renderer::draw_grid_layout` に `pane_zooms: &[f32]` 追加、`pane_transform_matrix` helper 新設、per-pane `SetTransform`、`draw_split_h` wrapper 更新 |
| Task 3 | `349339d` | feat(gui): `App::thumbnail_scale` フィールド + `new_multi` param + `render_grid_layout` で pane_zooms 構築、CLI `--thumbnail-scale <F>` (clamp `[0.1, 1.0)`) |
| Task 4 | 本 commit | findings 記録 (QA 結果 + screenshot + 判定) |

**総変更:** 4 commits、+228 / -6 lines (docs skeleton 除く実装分は render 70/2 + gui 75/4 + clippy 2/2 = 147/8)

---

## Findings

### 実行環境

| 項目 | 値 |
|---|---|
| 実施日 | 2026-09-10 |
| Host | DANDY |
| OS | Microsoft Windows 11 Pro 10.0.26200 |
| CPU | AMD Ryzen 7 5800X 8-Core Processor (8 cores / 16 logical) |
| RAM | 63.9 GB |
| noriba commit | `349339d` (feat gui HEAD of `spike/poc-c-thumbnail-zoom`) |

**QA 方法:** 洋一郎さん実機で release build を対話的に手動確認。Grid 2x2 で 4 セッションを起動、`Alt+1..4` で active pane を切り替えながら「非 active pane が thumbnail (指定 scale で縮小) として判読可能か」を目視評価。各 scale で screenshot を 1 枚ずつ取得。

### 検証コマンド

各 pane に事前投入して thumbnail 化される content:

1. session-00 (左上): `Get-ChildItem` — 英字ファイル名の識別性
2. session-01 (右上): `Get-Process | Select-Object -First 20` — 等幅カラムの識別性 (実際には `-Frist` typo で赤字 error になったが、赤字の判読性検証も兼ねる結果に)
3. session-02 (左下): `Get-ChildItem 'C:\Users\yoichiro\Desktop\obsidian'` — 日本語判読性 (`ディレクトリ:` 見出し + フォルダ名)
4. session-03 (右下): `ping -t 8.8.8.8` — 数値判読 + live 更新の違和感

### scale = 0.5

| 検証項目 | 結果 | 備考 |
|---|---|---|
| 英字ファイル名判読 | ✅ 読める | 番地・時間くっきり、"Reply from 8.8.8.8: bytes=32 time=5ms" 判別可 |
| 等幅カラム識別 | ✅ 読める | `Mode` / `LastWriteTime` / `Length` header と data 行が分離判読可 |
| 日本語判読 | ✅ ほぼ読める | `ディレクトリ` 判別可、細部 (`obsidian` の "b" と "d") が若干融合気味 |
| 数値判読 | ✅ 読める | ping 数値の桁数と `ms` 単位まで判別可 |
| live 更新 | ✅ 違和感なし | flicker / artifact なし、SetTransform を pane 単位で頻繁に呼んでも問題なし |
| ClearType 色縁 | ⚠️ 少し目立つ | 日本語文字の縁に色 fringe、実用は許容範囲 |

### scale = 0.4

| 検証項目 | 結果 | 備考 |
|---|---|---|
| 英字ファイル名判読 | ✅ 読める (要集中) | ping の数値まで判読可、視線を寄せる必要あり |
| 等幅カラム識別 | ⚠️ ほぼ読める | header と data 行の分離やや厳しい |
| 日本語判読 | ⚠️ **かろうじて判読** | `ディレクトリ` の "リ" と "ト" が融合気味、洋一郎さん実機評: 「かろうじて判別できる」 |
| 数値判読 | ✅ 読める | ping 数値判別可 |
| live 更新 | ✅ 違和感なし | |
| ClearType 色縁 | ⚠️ 目立つ | 特に日本語で fringe 顕著 |

### scale = 0.3

| 検証項目 | 結果 | 備考 |
|---|---|---|
| 英字ファイル名判読 | ❌ 詳細判読困難 | ping の行パターンは分かるが個別数値の識別困難 |
| 等幅カラム識別 | ❌ header 判別困難 | `Mode` / `LastWriteTime` が融合 |
| 日本語判読 | ❌ 不能 | 個々の文字識別困難 |
| 数値判読 | ⚠️ パターンのみ | 「Reply」の行数は分かるが数字読めず |
| live 更新 | ✅ 違和感なし | パターン変化で更新は確認可 |
| ClearType 色縁 | ❌ 全体 blur 気味 | フォントが小さすぎて subpixel の意味が失われる |

### scale = 0.25

| 検証項目 | 結果 | 備考 |
|---|---|---|
| 英字ファイル名判読 | ❌ 不能 | ping パターンだけ、詳細不能 |
| 等幅カラム識別 | ❌ 不能 | `Mode` / `LastWriteTime` も融合 |
| 日本語判読 | ❌ 不能 | 文字判読不能 |
| 数値判読 | ❌ 不能 | |
| live 更新 | ✅ 違和感なし | 変化は分かる (awareness のみ) |
| ClearType 色縁 | ❌ 完全 blur | pixel soup |

### Screenshot

- ![scale=0.5](assets/poc-c-phase-a-scale-05.png) — 実用ライン、英字・日本語とも判読可
- ![scale=0.4](assets/poc-c-phase-a-scale-04.png) — かろうじて判読、日本語が厳しい境目
- ![scale=0.3](assets/poc-c-phase-a-scale-03.png) — awareness only、詳細判読不能
- ![scale=0.25](assets/poc-c-phase-a-scale-025.png) — 完全に awareness only

---

## 判定

- [ ] **PASS**: 0.4x 以上で判読可能、A で v0.3 実装 GO
- [x] **PARTIAL**: 0.5x でのみ判読可能、A 採用可 (制約あり)
- [ ] **FAIL**: 0.5x でも判読困難、Phase B spike に進む

**判定根拠:**
1. 0.5x は英字・日本語とも実用判読可能 (私 objective + 洋一郎実機の両者合意)
2. 0.4x は英字は判読可、日本語は「かろうじて判別」 (洋一郎実機評)。PASS threshold の「実用判読可能」ではなく境界ライン
3. 0.3x 以下は awareness only、判読 required 用途には不足
4. live 更新は全 scale で違和感なし → **A approach の SetTransform 経路は live thumbnail の requirement を満たす**
5. ClearType 色縁は 0.4x 以下で日本語に顕著、subpixel rendering の性質上 non-integer scale では避けられない

**次のステップ:**
1. **PoC-C 完了 (Phase B spike は発動しない)** — Phase A の PARTIAL 判定で判読 required 用途は成立、Bitmap cache への追加投資は「日本語判読を 0.3x 以下でも可能にしたい」という明確な要件が出た時点で再検討
2. **v0.3 本実装への持ち込み事項:**
   - thumbnail scale の下限を **0.5x** に固定 (デフォルト値の推奨)、UI 上で下限を 0.4x まで許容 (英字が読めれば十分な場面)
   - 5-10 pane workspace は 2x2 or 3x3 grid で 0.5x が現実的、4x4=16 pane は現構成では厳しい
   - ClearType 色縁を減らしたい場合は "grayscale antialias に切り替え" の option を検討 (`SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE)`)、subpixel 崩れは緩和されるがトレードオフで細部 sharpness が落ちる
   - **hover で拡大** パターン (0.3-0.4x thumbnail + hover 時に 1.0x に展開) は Phase A で成立するので v0.3 UX の選択肢に含めてよい
3. **PoC-A (UI framework 選定) への影響:**
   - 現構成 (Direct2D + DirectWrite + Win32) で thumbnail 実装可能 → framework 移行の必要性は下がる
   - ただし Bitmap cache による判読性向上を望むなら Slint / iced の GPU アクセラレータ利用の方が実装コスト低の可能性、PoC-A で比較軸に含めるべき

---

## 発見された制約と v0.3 本実装への持ち込み事項

### Phase A で意図的に out of scope

1. **実 UI 配置 (非等分レイアウト):** 現状 Grid 2x2 で全 pane 等分、"1 active 大 + N thumbnail 小" の配置は v0.3 で `Layout::ActiveWithThumbnails { active_ratio, thumbnails: Vec<PaneRect> }` 等を追加。`draw_grid_layout` は "同サイズ pane を row-major grid に" 前提なので、非等分は別 render path が必要
2. **Bitmap cache による ClearType 崩れ回避:** Phase B の scope。日本語判読を 0.3x 以下でも欲しい場合のみ発動
3. **hover 拡大 (Zoom-on-hover):** 実装は Phase A の pane_zooms を動的に変更するだけで可能、hover state を App が持つ必要あり
4. **thumbnail の text selection / interaction:** 現状 thumbnail に click しても focus 遷移のみ、selection は begin しない (PoC-D と同じ制約)

### Phase A 実装中に発見した副次的知見

1. **`pane_transform_matrix` の合成式は clean だった:** `Translate * Scale` 合成を単一 affine matrix で表現 (`M31 = global_zoom * pane_ox * (1 - pane_zoom)`)、追加の SetTransform 呼び出しなし。pane_zoom=1.0 で自動的に `scale_matrix(global, global)` に reduce するので backward compatible
2. **per-pane zoom は `MIN_ZOOM` clamp を bypass:** 当初 plan の "MIN_ZOOM 0.2 緩和" は不要と判明、global zoom (`self.zoom_factor`) は clamp を維持しつつ per-pane zoom は生 `&[f32]` を渡す 2 系統設計に落ち着いた。global zoom は user setting の暴走防止、per-pane zoom は internal API として caller (`main.rs`) 側で clamp
3. **`--thumbnail-scale >= 1.0` は None にフォールド:** 「thumbnail 効果なし」= `None` を通過させるため、`1.0` 以上の値は `None` に変換。ゼロ検出と "無効値扱い" の両立が clean
4. **seam 描画は plain global-zoom transform に restore:** pane 単位 SetTransform 後、seam pass の直前に `SetTransform(scale_matrix(global, global))` に戻す 1 行が必要。seam は pane 境界を跨ぐので pane 個別 transform では正しい pixel 位置に描けない
5. **CLI 側 clamp `[0.1, 1.0)`:** `main.rs` で `and_then(|z| if z.is_nan() || z >= 1.0 { None } else { Some(z.clamp(0.1, 1.0)) })`。NaN と 1.0 以上を先に排除してから range clamp、判読可能な下限は spike 結果を踏まえ 0.1 (v0.3 では 0.4 or 0.5 に絞る)

### Production 側で気になった点

1. **`draw_grid_layout` の signature 破壊的変更:** `pane_zooms: &[f32]` パラメータ追加は既存 caller の全て更新が必要。spike branch は `draw_split_h` wrapper で backward compat 維持したが、v0.3 で `PaneView` に `zoom: f32` フィールドを持たせて caller が構築時に指定する形が cleaner (パラメータ数減らせる)
2. **ClearType 色縁は DirectWrite の subpixel を non-integer scale で使う限り避けられない:** `SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE)` に切り替える option を config か per-pane に持たせる案あり、ただし active pane の subpixel sharpness と thumbnail の color fringe 低減はトレードオフ
3. **live 更新の視覚的違和感なし:** SetTransform を pane 単位で毎 frame 切り替えても Direct2D の pipeline は問題なく吸収、fps 影響も screenshot からは観察できず (定量計測は out of scope)

---

## Self-Review (writing-plans skill 準拠)

**1. Spec coverage:** 判定 3 レベル (PASS/PARTIAL/FAIL) すべての threshold に対し、scale 4 段階 (0.5/0.4/0.3/0.25) × 検証項目 6 種 (英字/等幅カラム/日本語/数値/live 更新/ClearType 色縁) で目視 QA + screenshot 記録済み。私 objective + 洋一郎実機評の 2 独立評価で合意した判定。

**2. Placeholder scan:** すべての commit がテスト green、fmt clean、clippy `--all-targets -D warnings` clean。TBD / TODO 残なし。

**3. Type consistency:** `pane_transform_matrix(global_zoom, pane_zoom, pane_ox, pane_oy) -> Matrix3x2`、`draw_grid_layout(&[PaneView], grid_rows, grid_cols, active_idx, pane_zooms: &[f32])`、`App::thumbnail_scale: Option<f32>` は全 crate で一貫。CLI clamp `[0.1, 1.0)` は `main.rs` に集約。

**4. Global Constraints 遵守:**
- production コード変更あり (`renderer.rs` の signature 破壊的変更、`App::new_multi` の param 追加) — spike branch に保管、main への merge は洋一郎さん判断待ち
- windows-rs =0.58.0 pin 遵守
- Windows only ✅
- clippy warnings zero (`--all-targets -D warnings`) ✅
- Conventional Commits (`feat(render):` / `feat(gui):` / `chore(clippy):` / `docs(spike):`) ✅

問題なし。spike PARTIAL 判定で PoC-A (UI framework 選定) に進める状態。

---

## PR 化判断

**候補:** PoC-C Phase A の findings は「Direct2D + SetTransform で thumbnail 実装可能 (下限 0.5x)、判読 required なら現構成継続で GO」という結論と、副次知見 (`pane_transform_matrix` の合成式、CLI clamp の 2 系統設計、ClearType 色縁の性質) の両方を含んでいる。**PR 化候補として妥当**。

**利点:**
- v0.3 実装が begin する時、`draw_grid_layout(..., pane_zooms)` の signature と `pane_transform_matrix` helper はそのまま流用可能
- `App::thumbnail_scale` + CLI `--thumbnail-scale` は v0.3 でも実験用途に残せる
- PoC-D の findings と合わせて v0.3 spec doc の "参考実装" セクションに引ける

**懸念:**
- production `App::new_multi` signature 変更 (`thumbnail_scale: Option<f32>` param 追加) は v0.3 で本格実装する前に「thumbnail state を App に持たせる」設計判断を先に固めた方が良いかも → PR review で洋一郎さんに判断委ねる
- `main.rs` の CLI clamp ロジックは spike-only、v0.3 では config file 側に移す

**推奨:** PoC-D と同様、spike branch は保管、findings doc のみ main に cherry-pick する形が safe。実装 commits (`c529ff7` / `47046f6` / `349339d`) は v0.3 実装時に参考として reference する運用。洋一郎さん最終判断待ち。
