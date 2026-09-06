# noriba TUI 対応 (Alt Screen + Mouse Tracking) 引き継ぎノート

> **Status:** 診断のみ完了 (Phase 1 root cause investigation)。
> Brainstorming / writing-plans は未着手。次のエージェントはここから
> `superpowers:brainstorming` → `superpowers:writing-plans` を回すこと。

**作成日:** 2026-09-07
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

---

## 3. 未検証事項 (次のエージェントが最初にやること)

Phase 1 は「コードを読んで欠落を特定」までで止まっている。以下は**実測**が必要:

### 3.1 Claude Code の実際の起動シーケンス
Claude Code が本当にどの private mode を送っているかを PTY 出力ログで確認する。
最小の診断コードは `crates/noriba-terminal/src/terminal.rs` の `handle_private_mode` に
`tracing::debug!("private mode {} {}", p, if enable {"set"} else {"reset"})` を仕込むだけで足りる。
env で `RUST_LOG=noriba_terminal=debug` を設定して観測。

**確認したい仮説:**
- Claude Code は `?1049h` を送るか (alt screen 前提の UI か)
- `?1000` / `?1002` / `?1003` のどれを送るか (mouse tracking の粒度)
- `?1006h` (SGR encoding) を送るか (これがないと座標 >223 が破綻する)
- `?25l` (カーソル hide) を送るか (Ink は多用する)

### 3.2 パーサーの複数パラメータ CSI の挙動
Claude Code は典型的に `\x1b[?1000;1006h` のように**セミコロン区切りで複数のモードを一括**設定する。
`crates/noriba-terminal/src/parser.rs` の CSI パーサーが params を `Vec<u16>` として複数保持するか要確認 (コード上は保持する作りに見えるが、実測が確実)。

### 3.3 現状スクロールバックが本当に「破片」で埋まっているか
今の noriba でも `session.scroll_by()` 自体は動く。Claude Code 実行後に **Shift+PageUp** で
スクロールバックを覗いてみて、想像通り破片状態か / それとも意外と読めるか確認。
これは実装優先度に影響する (完全に破綻していれば alt screen を最優先で入れる根拠になる)。

---

## 4. 設計判断が必要なポイント (brainstorming 対象)

`superpowers:brainstorming` を回すときの論点候補:

### 4.1 スコープの切り方
**選択肢 A: 「Alt Screen + Mouse Tracking」1 Feature でまとめる**
- 利点: Claude Code のような TUI 対応が 1 リリースで揃う。UX 完成度が高い。
- 欠点: 実装量が大きい。テスト面積も大きい。
- 対応: v0.2.0 Feature 8 として独立 plan を書く。

**選択肢 B: 2 つの独立 Feature に分割**
- Feature 8-A: Alt Screen buffer のみ
- Feature 8-B: Mouse Tracking のみ
- 利点: 段階的に main に merge できる。単体で動作確認可能。
- 欠点: Alt Screen だけ入れても Claude Code は動かない (mouse tracking がまだないので)。「途中で使える」効用が薄い。

**選択肢 C: Mouse Tracking を先行**
- 先に mouse tracking を入れると、Claude Code 側の一部の interaction (ホイールで chat scroll) は
  動き始める可能性がある (alt screen なしでも UI 上端が見えるので視覚的な違和感は残るが)。
- ただし alt screen なしで Claude Code を長時間動かすと scrollback がゴミで膨れるので運用は苦しい。

**推奨:** A (1 Feature でまとめる)。Feature 1 の寸法モデル反転と違い、UX 完成度が「使える or 使えない」で 0/1 になるので分割する意味が薄い。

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
  (Feature 2〜7 が TBD で並んでいる。この handoff の Feature を追加するなら Feature 8 相当)
- 既存 design doc: `docs/superpowers/specs/2026-09-05-noriba-design.md` §11
- v0.1.0 Feature 5 (OSC/BEL 検知ログ) の実装: 同じ handle_csi / handle_osc 系の拡張パターンを踏襲できる
- 参考実装: xterm ソース (`XTerm_ctrls.txt`, `ctlseqs.txt`) / WezTerm `termwiz` crate

---

## 7. 次のエージェントの推奨ワークフロー

1. **Phase 1 完了確認**: この handoff doc を読み、§3 の未検証事項を実測で埋める
   (`handle_private_mode` に debug log 仕込んで Claude Code 起動、10 分で終わる作業)
2. **`superpowers:brainstorming` 起票**: §4 の設計判断を洋一郎さんと詰める
3. **`superpowers:writing-plans` 起票**: brainstorming の結論を task 分解して plan doc に落とす
   (`docs/superpowers/plans/2026-09-XX-noriba-tui-support.md` を新規作成、v0.2.0 Feature 1 plan doc と
    同じ章構造を踏襲すること)
4. **`superpowers:subagent-driven-development`** で実装
5. 完了時は既存 plan doc の roadmap 表と design doc §11 を更新

---

## 8. 洋一郎さんの意思決定履歴

- 2026-09-07: 「今回は診断のみ、実装は保留」を選択 (このドキュメントの作成もこの決定の帰結)
- v0.2.0 Feature 1 (寸法モデル反転 + zoom) が最優先。Feature 2〜7 は着手時に個別 brainstorming の方針。
  本件 (TUI 対応) はその Feature リストに未掲載だったので、次回のプランニング時に優先度判断が必要。
