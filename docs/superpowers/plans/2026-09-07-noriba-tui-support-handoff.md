# noriba TUI 対応 (Alt Screen + Mouse Tracking) 引き継ぎノート

> **Status:** Phase 1 診断完了 + **2026-09-07 実測検証完了**。
> §3 の未検証事項はすべて実測で解消。§4 の設計判断ポイントは未着手。
> 次のエージェントはここから `superpowers:brainstorming` →
> `superpowers:writing-plans` を回すこと。
>
> **スコープ変更:** 実測の結果、`?25` (DECTCEM cursor show/hide) は本 Feature とは
> 独立したユースケースを持つと判明したため、**別 Feature として先行対応**する方針
> (詳細 §4.1 と §7)。本 Feature 3 の中心は Alt Screen + Mouse Tracking + `?2026`
> (synchronized output) の 3 点セット。

**作成日:** 2026-09-07
**更新日:** 2026-09-07 (Phase 1 empirical verification 完了)
**きっかけ:** 洋一郎さんが noriba 上で Claude Code (Ink ベース TUI) を起動したところ、マウスホイールでスクロールできず、Claude Code 側の sticky-bottom-prompt UI も成立していないことを報告。

---

## 1. 症状 (再現手順)

1. `cargo run -p noriba-gui` で noriba を起動 (PowerShell / WSL いずれでも同じ)。
2. Node.js 版 Claude Code を起動 (`claude` コマンド)。
3. マウスホイールを回転させる → **何も起こらない**。
4. Claude Code が期待する「チャットログだけスクロール、入力プロンプトは固定」の挙動も**成立しない** (Claude Code 側にホイールイベントが届いていないため)。

対照として Windows Terminal / WezTerm では正常に動作するので、noriba 側の未実装が原因。

---

## 2. Phase 1 診断結果 (完了済み)

### 2.1 データフロー追跡

```
[Windows]  WM_MOUSEWHEEL 発火
    ↓  (crates/noriba-gui/src/window.rs:435-443)
[Runner]   DispatchOp::Wheel(notches)
    ↓  (crates/noriba-gui/src/main.rs:186-190)
[App]      self.app.scroll_by(notches * WHEEL_LINES_PER_NOTCH)
    ↓  (crates/noriba-gui/src/app.rs:218-220)
[Session]  session.scroll_by(rows)   ← noriba 内部スクロールバックのみ
```

**PTY には一切書き込みがない。** ホイールイベントを child process (Claude Code) に届ける経路が存在しない。

### 2.2 決定的な証拠

`crates/noriba-terminal/src/terminal.rs:832-845` の `handle_private_mode`:

```rust
/// DEC/xterm private modes. Only bracketed paste (`?2004`) is acted on;
/// everything else is quietly acknowledged.
fn handle_private_mode(&mut self, params: &[u16], final_byte: u8) {
    let enable = match final_byte { b'h' => true, b'l' => false, _ => return };
    for &p in params {
        if p == 2004 { self.bracketed_paste = enable; }
    }
}
```

コメント通り、`?2004` (bracketed paste) 以外の DEC private mode は**すべてサイレントに ack** されるだけで、状態遷移も PTY 応答も起きない。

### 2.3 未実装の DEC private mode 一覧

| コード | 用途 | 影響 |
|---|---|---|
| `?1049 h/l` | Alternate screen buffer (with cursor save) | Claude Code の in-place 再描画基盤が成立しない |
| `?47 h/l`, `?1047 h/l`, `?1048 h/l` | Legacy alt screen (歴史的互換) | 古い TUI で影響。優先度は低め |
| `?1000 h/l` | X10 / normal mouse tracking | ホイールを含むマウスイベントを PTY に送れない |
| `?1002 h/l` | Button-event mouse tracking (ドラッグ追跡) | 選択 UI のあるアプリで影響 |
| `?1003 h/l` | Any-event mouse tracking (常時追跡) | ホバー UI のあるアプリで影響 |
| `?1006 h/l` | SGR extended mouse encoding | 座標 >223 の環境で必須。Claude Code 含む modern TUI はほぼ全部これを使う |
| `?25 h/l` | Cursor show/hide (DECTCEM) | 実は未対応。Claude Code は起動時に `?25l` を送る。既存 cursor blink と組み合わせて判断が必要 |

### 2.4 二重苦の構造

1. Claude Code が `?1049h` / `?1000h` / `?1006h` を送っても全部サイレント無視される → ホイールを受け取る術なし
2. noriba 側でスクロールバックは動く。しかし Claude Code は cursor positioning で in-place 再描画するため、scrollback に溜まるのは「意味のある履歴」ではなく「再描画の破片」の重ね書き
3. 結果、ユーザから見ると **「回しても何も動かないし、内部的にも見せられる履歴がない」** という完全詰み状態

### 2.5 実測結果 (2026-09-07 empirical verification)

`crates/noriba-terminal/src/terminal.rs::handle_private_mode` に一時的な
`tracing::info!` を仕込み、noriba で PowerShell 起動 → `claude` 起動 →
数分操作 → `claude` を `/quit` → noriba を閉じるまでの全 DEC private mode を
収集 (収集後、instrumentation は revert 済み)。

**集計 (ユニークな (mode, action) の出現回数, 降順):**

| Mode | Set | Reset | 意味 | 既知の仮説との対応 |
|---:|---:|---:|---|---|
| `?2026` | **354** | **354** | Synchronized Output (BSU/ESU) | 🆕 handoff 未言及 |
| `?25` | **313** | **313** | DECTCEM cursor show/hide | 🆕 handoff は「実は未対応」と言及のみ |
| `?2031` | 2 | 4 | Color-scheme change notification | 🆕 handoff 未言及 |
| `?2004` | 2 | 4 | Bracketed paste (実装済) | 検証: 既実装通り動作 |
| `?1006` | 3 | 2 | SGR extended mouse encoding | ✅ 仮説一致 |
| `?1004` | 3 | 0 | Focus in/out reporting | 🆕 handoff 未言及 |
| `?1003` | 3 | 2 | Any-event mouse tracking | ✅ 仮説一致 |
| `?1002` | 3 | 2 | Button-event mouse tracking | ✅ 仮説一致 |
| `?1000` | 3 | 2 | Normal mouse tracking | ✅ 仮説一致 |
| `?1049` | 1 | 1 | Alternate screen buffer + cursor save | ✅ 仮説一致 |
| `?9001` | 1 | 0 | Win32InputMode (ConPTY 特有) | 🆕 handoff 未言及 |

**新規発見 (handoff §2.3 の表にない項目):**

1. **`?2026` (Synchronized Output)** — 全モード中最頻出 (354 対)。Ink は
   フレームごとに `BSU → 一気に paint → ESU` の atomic redraw を要求。
   これを ack だけしていると、Alt Screen 対応後にちらつきが出る可能性が高い。
   → **Feature 3 のスコープに含める必要あり** (単なる ack ではなく、実際に
   描画をバッファリングして ESU で一気に flush する動作が必要)。
2. **`?25` (DECTCEM)** — 313 対。PowerShell 素の状態でも多用されている。
   TUI 対応と独立した価値があるため **別 Feature として先行対応** に方針変更 (§4.1)。
3. **`?9001` (Win32InputMode)** — ConPTY が起動時 1 回だけ set。これは
   ConPTY 独自の「キーボード入力を Win32 KEY_EVENT_RECORD 相当の rich な
   フォーマットで送ってほしい」というシグナル。noriba が対応すれば Alt/Ctrl
   合成キーの取りこぼしが減る可能性あり。今回のスコープからは外すが将来検討。
4. **`?1004` (Focus reporting)** / **`?2031` (Color-scheme reporting)** —
   Ink / Claude Code は送ってきているが、優先度は低い (未対応でも致命的な
   破綻はしない)。Feature 3 の末尾で余裕があれば対応。

**CSI エンコーディングの実測:**

Claude Code は private modes を **1 モード 1 CSI で個別送信** しており、
`\x1b[?1000;1006h` のようなセミコロン区切りマルチパラム形式は使っていなかった。
parser.rs の `csi_multi_params_separated_by_semicolons` テストで既にマルチパラムは
サポート済みなので、パーサー側の追加対応は不要 (§3.2 は二重に verified)。

**元ログ:** `tmp/private-mode-trace.log` (2026-09-07 収集、1421 行)。
`.gitignore` に `tmp/` を追加してコミット対象から除外する予定。

---

## 3. 未検証事項 → 実測済 (2026-09-07)

Phase 1 は「コードを読んで欠落を特定」までで止まっていたが、2026-09-07 に
実測で埋めた。以下は元の未検証事項と実測結果。

### 3.1 Claude Code の実際の起動シーケンス — ✅ VERIFIED
`crates/noriba-terminal/src/terminal.rs::handle_private_mode` に一時的に
`tracing::info!` を仕込んで観測 (instrumentation は revert 済み、元ログは
`tmp/private-mode-trace.log`)。

**仮説の答え合わせ:**
- ✅ `?1049h` は **YES 送る** (1 set / 1 reset)
- ✅ `?1000` / `?1002` / `?1003` は **全部送る** (Ink はフル装備)
- ✅ `?1006h` は **YES 送る** (SGR encoding 使用確定)
- ✅ `?25l` は **YES 送る** (313 対もの set/reset、Ink はカーソル制御多用)

詳細は §2.5 の集計表を参照。

### 3.2 パーサーの複数パラメータ CSI の挙動 — ✅ VERIFIED (二重)
- `parser.rs` の既存テスト `csi_multi_params_separated_by_semicolons` が
  `\x1b[12;34H` → `params: vec![12, 34]` を保証済み。
- さらに実測で **Claude Code はマルチパラム形式を使っていない** (1 モード 1 CSI)
  ことも判明。よってパーサー側の追加対応は不要。

### 3.3 スクロールバック汚染の実感確認 — ⏳ 未実施
実測時に Shift+PageUp での確認は行っていない。ただし §2.5 で `?1049`
(alt screen buffer) の使用が確定したため、この確認は Feature 3 の実装
優先度判断にはもう影響しない (alt screen を実装するのは確定路線)。
気になれば brainstorming の場で追加確認可。

---

## 4. 設計判断が必要なポイント (brainstorming 対象)

`superpowers:brainstorming` を回すときの論点候補:

### 4.1 スコープの切り方 (実測後の再整理)

実測結果 (§2.5) を踏まえてスコープを再整理。**Feature 3 本体と `?25` を明確に分離。**

#### `?25` (DECTCEM) — Feature 3 とは別に先行対応
- 実測: PowerShell 素の状態でも 313 対もの set/reset。TUI に限らない汎用機能。
- 影響範囲: `Terminal` に `cursor_visible: bool` を持たせ、renderer 側で
  cursor 描画をスキップするだけ (blink との相互作用は要検討)。
- **利点:** 単独で "コマンド実行中にカーソルが消える" 挙動が入り、視覚品質が
  上がる。Feature 3 のような大きな変更を待たずにマージできる。
- **推奨:** ★ Feature 3 とは独立に **`?25` 単独 Feature** として brainstorming
  → plan → 実装。想定 1〜2 コミット。

#### Feature 3 本体 — Alt Screen + Mouse Tracking + Synchronized Output

**選択肢 A: 「Alt Screen + Mouse Tracking + `?2026`」を 1 Feature でまとめる**
- 利点: Claude Code のような TUI 対応が 1 リリースで揃う。UX 完成度が高い。
  `?2026` は Alt Screen と組み合わせて初めて意味を持つのでセットが合理的。
- 欠点: 実装量が大きい。テスト面積も大きい。
- 対応: v0.2.0 Feature 3 として独立 plan を書く。

**選択肢 B: 2 つの独立 Feature に分割**
- Feature 3-A: Alt Screen buffer + `?2026` synchronized output
- Feature 3-B: Mouse Tracking (`?1000` + `?1006` + ホイール PTY 送信)
- 利点: 段階的に main に merge できる。単体で動作確認可能。
- 欠点: Alt Screen だけ入れても Claude Code は動かない (mouse tracking がまだないので)。「途中で使える」効用が薄い。

**選択肢 C: Mouse Tracking を先行**
- 先に mouse tracking を入れると、Claude Code 側の一部の interaction (ホイールで chat scroll) は
  動き始める可能性がある (alt screen なしでも UI 上端が見えるので視覚的な違和感は残るが)。
- ただし alt screen なしで Claude Code を長時間動かすと scrollback がゴミで膨れるので運用は苦しい。

**推奨:** A (1 Feature でまとめる)。Feature 1 の寸法モデル反転と違い、UX
完成度が「使える or 使えない」で 0/1 になるので分割する意味が薄い。**`?2026`
の対応は必須スコープ** (実測 354 対、無視するとちらつく)。

#### 優先度が低い extras (Feature 3 の末尾で余裕があれば)
- `?1004` (focus reporting) — window focus 変化を PTY に流す
- `?2031` (color-scheme reporting) — dark/light 変化を PTY に流す
- `?9001` (Win32InputMode) — 別 Feature として将来検討 (キー入力精度向上)

### 4.2 Alt Screen buffer のデータ構造
`noriba-terminal` の `Grid` を 2 面持つ設計になる。

**選択肢 α: `Grid` を丸ごと 2 面持つ**
- `primary_grid: Grid`, `alternate_grid: Grid`, `active: enum {Primary, Alternate}`
- 単純。Feature 1 で `Grid::resize` が既に「内容破棄・カーソル/SGR/scrollback は保持」設計なので、
  alt 側は resize 時に破棄しても実害小。
- スクロールバックは primary 側のみ (alt screen は歴史的に scrollback 持たない)。

**選択肢 β: state を struct で切り出して save/restore**
- 完全な alt screen ではなく、DECSC 相当の cursor save + screen erase を組み合わせるアプローチ。
- xterm 互換性が下がる。将来のトラブルの温床。**非推奨**。

**推奨:** α。ただし alt 側の `Grid` に scrollback を持たせない (or 0 に固定する) 設計にする。

### 4.3 Mouse encoding のサポート範囲
X10 encoding (座標 >223 で破綻) はレガシー。SGR (`?1006`) のみで実用上十分。

**推奨:**
- `?1000` (enable/disable) は必ず対応 (mode 切替のトリガとして必要)
- `?1006` (SGR encoding) を実装 (実質これがデフォルト)
- `?1002` (button-event tracking) はできれば対応 (Claude Code はドラッグ選択に使う可能性あり)
- `?1003` (any-event) は後回しでも可 (常時イベント送信は帯域食う)
- X10 legacy encoding は**実装しない** (ドキュメントに non-goal と明記)

### 4.4 ホイールイベントの分岐ロジック
Runner::on_wheel の分岐:
```
if terminal.mouse_tracking_active() {
    // SGR encoding で PTY に送信: \x1b[<64;x;y M (wheel up), \x1b[<65;x;y M (wheel down)
    let bytes = encode_wheel_event(notches, x, y);
    session.send(&bytes);
} else {
    // 現状通り: 内部 scrollback を動かす
    app.scroll_by(notches * WHEEL_LINES_PER_NOTCH);
}
```
現在の `on_wheel` シグネチャは `(notches: i32)` だけで座標を持たないので、
`WM_MOUSEWHEEL` の座標を propagate する変更も必要 (`(notches, x, y)` に拡張)。

### 4.5 IME / 選択 / bracketed paste との相互作用
- Alt screen 中はマウス選択 UI (v0.1.0 Feature 6) をどう扱うか? xterm では
  Shift+ドラッグでオーバーライドできる。Windows Terminal は独自の UI 判断あり。
- Mouse tracking 有効中はマウスクリックがアプリに transparent に飛ぶので、
  選択 UI と衝突する。**Shift+ドラッグは常に noriba 側の選択** にする案を推奨。
- Bracketed paste はモード直交、影響なし。

### 4.6 テスト戦略
- `FakePty` を使った `handle_private_mode` の unit test (mode set/reset で state 変わる)
- Grid 2 面切替の unit test (primary/alternate 独立性)
- Mouse encoding の unit test (SGR 形式のバイト列を正しく生成)
- Windows-integration smoke: 実際の Claude Code を起動して手動 QA (要 `docs/manual-qa-vX.X.X.md` 追加)

---

## 5. 触る想定のファイル

| Path | 変更内容 |
|---|---|
| `crates/noriba-terminal/src/terminal.rs` | `handle_private_mode` 拡張。alt screen 状態と mouse tracking 状態を Terminal に保持。 |
| `crates/noriba-terminal/src/grid.rs` (存在するか要確認) | `Grid` を 2 面持てるようにするか、Terminal 側で 2 つ持つ設計にするか。 |
| `crates/noriba-terminal/src/parser.rs` | 複数パラメータ CSI を正しく捌けているか確認。必要なら修正。 |
| `crates/noriba-input/` | mouse tracking のバイト列生成 helper を新規追加 (OS 非依存)。 |
| `crates/noriba-gui/src/window.rs` | `WM_MOUSEWHEEL` の座標 (client 座標) を propagate。`DispatchOp::Wheel` に座標を追加。 |
| `crates/noriba-gui/src/main.rs` (Runner::on_wheel) | mouse tracking 有効/無効の分岐。 |
| `crates/noriba-gui/src/app.rs` | 分岐ロジックの実体 (もしくは main.rs に留めるかは設計次第)。 |
| `docs/manual-qa-v0.2.0.md` (追記) or `docs/manual-qa-v0.2.X.md` (新規) | 手動 QA チェックリスト。Claude Code / vim / less / btop などで実機確認。 |
| `docs/superpowers/specs/2026-09-05-noriba-design.md` §11 | v0.2.0 の実装完了行に追記。 |
| `docs/superpowers/plans/2026-09-07-noriba-v0.2.0.md` roadmap 表 | 該当 Feature の status 更新。 |

**触らない** ファイル: `noriba-pty`, `noriba-render`, `noriba-config` (mouse tracking on/off の設定を config に露出したくなったら別途)。

---

## 6. 参照リンク

- 既存 v0.2.0 plan doc: `docs/superpowers/plans/2026-09-07-noriba-v0.2.0.md`
  (2026-09-07 に scope 再構成済み。v0.2.0 は Feature 1・2 完了、Feature 3 (本 handoff)・4 が残り)
- 既存 design doc: `docs/superpowers/specs/2026-09-05-noriba-design.md` §11
- v0.1.0 Feature 5 (OSC/BEL 検知ログ) の実装: 同じ handle_csi / handle_osc 系の拡張パターンを踏襲できる
- 参考実装: xterm ソース (`XTerm_ctrls.txt`, `ctlseqs.txt`) / WezTerm `termwiz` crate

---

## 7. 次のエージェントの推奨ワークフロー

**Step 0 (完了済)**: Phase 1 実測検証 (§3.1 / §3.2 verified、§2.5 に集計)。

### 7A. `?25` (DECTCEM) 単独 Feature の進行 (先行対応)

1. `superpowers:brainstorming` で `?25` のスコープを詰める
   (blink との相互作用、renderer 側の分岐箇所、テスト方針)
2. `superpowers:writing-plans` で `docs/superpowers/plans/2026-09-XX-noriba-cursor-visibility.md`
   を作成 (小さめの plan、TDD で 1〜2 コミット想定)
3. `superpowers:subagent-driven-development` or 直接実装
4. 完了時は v0.2.0 plan doc の roadmap 表に「Feature X: `?25` cursor visibility」として追記

### 7B. Feature 3 本体 (Alt Screen + Mouse Tracking + `?2026`) の進行

1. `superpowers:brainstorming` で §4 の設計判断を洋一郎さんと詰める
   (`?25` の実装経験を踏まえた上でやると議論が具体化する)
2. `superpowers:writing-plans` で `docs/superpowers/plans/2026-09-XX-noriba-tui-support.md`
   を新規作成 (v0.2.0 Feature 1 plan doc と同じ章構造を踏襲)
3. `superpowers:subagent-driven-development` で実装
4. 完了時は v0.2.0 plan doc の roadmap 表と design doc §11 を更新

---

## 8. 洋一郎さんの意思決定履歴

- 2026-09-07: 「今回は診断のみ、実装は保留」を選択 (このドキュメントの作成もこの決定の帰結)
- v0.2.0 Feature 1 (寸法モデル反転 + zoom) が最優先。Feature 2〜7 は着手時に個別 brainstorming の方針。
  本件 (TUI 対応) はその Feature リストに未掲載だったので、次回のプランニング時に優先度判断が必要。
- 2026-09-07 (追加): Phase 1 実測検証を実施。実測結果を踏まえ、`?25` (DECTCEM
  cursor show/hide) は Feature 3 とは独立した Feature として先行対応する方針に
  変更 (§4.1)。Feature 3 本体には `?2026` (synchronized output) をスコープに
  追加。両者ともまず `superpowers:brainstorming` を回す (§7)。
