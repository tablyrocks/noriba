# noriba TUI アプリ対応 (Alt Screen + Mouse Tracking + `?2026`) 設計書

**作成日:** 2026-09-07
**対象バージョン:** v0.2.0 Feature 3
**Status:** Draft (brainstorming 完了、implementation plan 待ち)

**関連ドキュメント:**
- 上位 design doc: [`docs/superpowers/specs/2026-09-05-noriba-design.md`](2026-09-05-noriba-design.md) §11
- v0.2.0 plan: [`docs/superpowers/plans/2026-09-07-noriba-v0.2.0.md`](../plans/2026-09-07-noriba-v0.2.0.md)
- Phase 1 診断 + 実測結果: [`docs/superpowers/plans/2026-09-07-noriba-tui-support-handoff.md`](../plans/2026-09-07-noriba-tui-support-handoff.md)

---

## 1. Goal

**Claude Code (Ink 製 TUI) / vim / less を noriba 上で問題なく使えるようにする。**

具体的には、以下 5 つの DEC private mode に対応することで、TUI アプリの sticky-bottom-prompt UI、ホイールスクロール、選択、ちらつき制御を成立させる:

- `?1049` — Alternate Screen Buffer + cursor save/restore
- `?1000` — Normal Mouse Tracking (enable/disable)
- `?1002` — Button-event Mouse Tracking (drag)
- `?1006` — SGR extended Mouse encoding
- `?2026` — Synchronized Output (BSU/ESU)

現状の noriba は `?2004` (bracketed paste) 以外の DEC private mode を silently ack しているため、Claude Code のホイールが child process に届かず、Alt Screen も無く scrollback がゴミで膨れる詰み状態。本 Feature でこれを解消する。

## 2. Non-goals

以下は本 Feature の**対象外** (将来別 Feature で検討):

- `?1003` — Any-event Mouse Tracking (常時 motion 送信)。帯域食う & Ink/Claude Code は使わない
- `?47` / `?1047` / `?1048` — legacy alternate screen variants (Claude Code 未使用)
- `?1004` — Focus in/out reporting (未対応でも致命的な破綻なし)
- `?2031` — Color-scheme change reporting (theme 変更 UI が v0.2.0 に無い)
- `?9001` — Win32InputMode (ConPTY 特有、キー入力精度向上、別 Feature 候補)
- **X10 mouse encoding** — 座標 >223 で破綻するレガシー。SGR (`?1006`) のみサポート
- mouse tracking の on/off を `config.toml` に露出すること (config schema 変更が発生するため別途)
- `noriba-pty` / `noriba-render` / `noriba-config` への変更

## 3. Background

Feature 3 の必要性は v0.1.0 完成後の実運用検証で判明。詳細は
[handoff note](../plans/2026-09-07-noriba-tui-support-handoff.md) 参照。要点:

- 2026-09-07 に `handle_private_mode` に `tracing::info!` を仕込んで実測
- Claude Code は `?2026` を 354 対、`?1049`/`?1000`/`?1002`/`?1006` を必ず使う
- パーサー側は multi-param CSI を既に handle 済み — parser 変更不要
- `?25` (DECTCEM cursor visibility) は独立ユースケースを持つため **Feature 2 として先行実装済み** (`3eed70e`)

## 4. 設計判断サマリ

brainstorming で確定した論点と結論を並記 (詳細は §5-9)。

| # | 論点 | 結論 |
|---|---|---|
| 4.1 | スコープ | Alt Screen + Mouse Tracking + `?2026` を **1 Feature で bundle** |
| 4.2 | Alt Screen データモデル | **`Screen` struct を抽出**、Terminal に primary/alternate を並べる |
| 4.3 | Mouse mode 対応範囲 | `?1049` + `?1000` + `?1002` + `?1006` + `?2026` |
| 4.4 | Mouse routing | **App 集中の分岐**、Shift = 常に local (wheel 含む) |
| 4.5 | 選択 UI 併存 | **Shift+ドラッグ = 常に noriba 側の選択** (xterm/WT 互換) |
| 4.6 | `?2026` 実装方式 | **Skip-paint 方式** + 150ms watchdog |

## 5. アーキテクチャ

3 crate 横断で以下の責務配分:

```
┌─────────────────────────────────────────────────────────────┐
│ noriba-terminal (OS 非依存)                                   │
│  ・Screen struct 新設 (buffer + cursor + viewport + saved)    │
│  ・Terminal に primary/alternate/active を保持                 │
│  ・handle_private_mode 拡張: ?1049 / ?1000 / ?1002 /          │
│    ?1006 / ?2026 の state 遷移                                │
│  ・is_mouse_tracking_active(), mouse_encoding(), is_sync()    │
│    などの pure accessor を公開                                 │
└─────────────────────────────────────────────────────────────┘
                          ↑ (read state)
┌─────────────────────────────────────────────────────────────┐
│ noriba-input (OS 非依存)                                     │
│  ・SGR mouse encoding helpers (encode_mouse_event, encode_    │
│    wheel) を新規追加                                          │
│  ・Modifier flags → bit encoding                              │
└─────────────────────────────────────────────────────────────┘
                          ↑ (call encoder)
┌─────────────────────────────────────────────────────────────┐
│ noriba-gui (Windows 依存)                                    │
│  ・DispatchOp を座標+modifier 込みに拡張                       │
│  ・App::handle_mouse_click/drag/release/wheel を新設          │
│    (Shift 判定 + tracking active 判定 → PTY or local 分岐)     │
│  ・App::render で sync flag チェック → skip-paint             │
│  ・150ms watchdog は SetTimer/WM_TIMER で実装                 │
└─────────────────────────────────────────────────────────────┘
```

**責務分割の原則:**
- **状態は Terminal に集約** — mode flag、screen 切替、sync state。GUI は毎フレーム accessor で読む
- **encoding は noriba-input に集約** — OS 非依存を保つ + pure function として test しやすい
- **UX 判断 (Shift override) は App に集約** — Terminal と Input は「UX policy」を知らない
- **`?2026` の paint gate は App レベル** — Terminal は「同期中」を知らせるだけ、実際の描画スキップは App::render で判断

## 6. コンポーネント

### 6.1 新規型

**`crates/noriba-terminal/src/screen.rs` (新規ファイル):**

```rust
/// One "screen" of a terminal — the buffer and everything that scopes to
/// it. A `Terminal` holds a `primary` (with scrollback) and an
/// `alternate` (fixed viewport, no scrollback) so alt-screen apps can
/// paint transiently without polluting session history.
pub struct Screen {
    buffer: VecDeque<Row>,
    cursor_row: usize,
    cursor_col: u16,
    viewport_top: usize,
    follow_live: bool,
    /// 0 for the alternate screen; equals `defaults.scrollback_lines`
    /// for the primary. Kept per-screen rather than global so `Screen`
    /// can enforce its own buffer growth policy without asking Terminal.
    scrollback_capacity: usize,
    /// Populated by DECSC / ?1049h; consumed by DECRC / ?1049l. Includes
    /// SGR state so the pre-alt-screen appearance is preserved.
    saved_cursor: Option<SavedCursor>,
}

pub struct SavedCursor {
    row: usize,
    col: u16,
    attrs: Attributes,
    fg: Color,
    bg: Color,
}

pub enum ActiveScreen { Primary, Alternate }
```

**`crates/noriba-terminal/src/terminal.rs` (Terminal struct 拡張):**

```rust
pub struct Terminal {
    // 【MOVED into Screen】: buffer, cursor_row, cursor_col, viewport_top,
    //   follow_live, scrollback_capacity are now primary.<field> and
    //   alternate.<field>. All grid mutations go through
    //   self.active_screen_mut() and reads through self.active_screen().
    primary: Screen,
    alternate: Screen,
    active: ActiveScreen,

    // 【UNCHANGED / GLOBAL】: cols, viewport_rows, current_attrs,
    //   current_fg, current_bg, parser, utf8_buf, bracketed_paste,
    //   title, bell_count, cursor_style, cursor_blinking,
    //   cursor_visible, selection

    // 【NEW】: mouse tracking + sync output state
    mouse_tracking: MouseTrackingMode,
    mouse_encoding: MouseEncoding,
    sync_output: SyncOutputState,
}

pub enum MouseTrackingMode {
    Off,
    /// ?1000: report press and release, no motion.
    Normal,
    /// ?1002: report press, release, and drag (motion while a button is held).
    ButtonEvent,
}

pub enum MouseEncoding {
    /// X11 encoding — not implemented; kept as an enum variant so that if
    /// a child app ever explicitly requests it (?1006l) we can log & fall
    /// through to SGR rather than silently break.
    Default,
    /// ?1006: SGR extended encoding. This is what noriba emits regardless
    /// of what state the child requested — modern TUIs always ask for it.
    Sgr,
}

enum SyncOutputState {
    Idle,
    Active { started_at: Instant },
}
```

**`crates/noriba-input/src/mouse.rs` (新規ファイル):**

```rust
pub struct MouseModifiers { pub shift: bool, pub alt: bool, pub ctrl: bool }

pub enum MouseButton { Left, Middle, Right, WheelUp, WheelDown }

pub enum MouseAction { Press, Release, Move }

/// Encode a mouse event as bytes for the PTY. Callers pass 1-based cell
/// coordinates (`col=1` is the leftmost column). Returns SGR-form bytes
/// like `\x1b[<0;3;2M` (press) or `\x1b[<0;3;2m` (release).
pub fn encode_mouse_event(
    button: MouseButton,
    action: MouseAction,
    col: u16,
    row: u16,
    mods: MouseModifiers,
) -> Vec<u8>;

/// Convenience wrapper for wheel events. Direction maps to xterm's
/// button codes 64 (up) / 65 (down); modifier bits stack on top the
/// same way as `encode_mouse_event`.
pub fn encode_wheel(
    button: MouseButton,   // WheelUp or WheelDown
    col: u16,
    row: u16,
    mods: MouseModifiers,
) -> Vec<u8>;
```

*(Encoding enum は Terminal と Input で重複する可能性あり。cyclic dep 回避のため Input 側にも small mirror enum を持つ設計を優先。詳細は writing-plans で決める。)*

### 6.2 変更ファイル一覧

| Path | 変更内容 |
|---|---|
| `crates/noriba-terminal/src/screen.rs` | **新規**: `Screen`, `SavedCursor`, `ActiveScreen` |
| `crates/noriba-terminal/src/terminal.rs` | Terminal 内部を primary/alternate ベースに refactor + mode state + accessor 群追加。`handle_private_mode` を各モードに対応させる |
| `crates/noriba-terminal/src/lib.rs` | Screen 関連の re-export |
| `crates/noriba-input/src/mouse.rs` | **新規**: SGR mouse encoding |
| `crates/noriba-input/src/lib.rs` | mouse module の re-export |
| `crates/noriba-gui/src/window.rs` | `DispatchOp` を `MouseClick { x, y, button, mods, kind }`, `MouseMove { x, y, mods, buttons }`, `Wheel { notches, x, y, mods }` に拡張。`WM_LBUTTONDOWN`/`WM_LBUTTONUP`/`WM_MOUSEMOVE`/`WM_MOUSEWHEEL` から座標 + modifier を propagate |
| `crates/noriba-gui/src/app.rs` | `App::handle_mouse_click`, `handle_mouse_drag`, `handle_mouse_release`, `handle_wheel` (分岐ロジックの実体)。既存 `scroll_by` は low-level primitive として残す。`App::render` に sync flag チェック |
| `crates/noriba-gui/src/main.rs` | Runner 側は新 DispatchOp を App の new methods にディスパッチするだけ (薄く保つ) |
| `docs/manual-qa-v0.2.0.md` | Feature 3 セクション追記 (Claude Code / vim / less で確認する項目) |
| `docs/superpowers/plans/2026-09-07-noriba-v0.2.0.md` | Feature 3 の status を「別 plan (TBD)」→ 具体的な plan doc へのリンクへ更新 |

**触らないファイル:** `noriba-pty`, `noriba-render`, `noriba-config`

## 7. データフロー

### 7.1 PTY output → Terminal state 遷移

```
ConPTY (Claude Code) → WindowsPty (reader thread) → mpsc → App::pump_pty
                                                            ↓
                                                    Terminal::feed(bytes)
                                                            ↓
                                                        Parser
                                                            ↓
                                                    CSI ? 1049 h  (etc)
                                                            ↓
                                                Terminal::handle_private_mode
                                                            ↓
                          ┌─────────────────────────────────┼─────────────────────────────────┐
                          ↓                                 ↓                                 ↓
                    ?1049h/l                          ?1000h → Normal              ?2026h/l
              save primary cursor →              ?1002h → ButtonEvent          h: sync_output =
              active = Alternate →               ?1000l/?1002l → Off               Active { now() }
              clear alternate                    (排他、最新の set が勝つ)         l: sync_output =
              (l 時は逆)                                                              Idle,
                                                 ?1006h → Sgr encoding                InvalidateRect
              → all subsequent grid              ?1006l → Default (未実装、             → force paint
              writes go to alternate              logged & fallback to Sgr)
              via self.active_screen_mut()
```

### 7.2 User mouse event → PTY or local

```
Windows: WM_LBUTTONDOWN / WM_MOUSEMOVE / WM_MOUSEWHEEL
                    ↓
        window.rs: 座標(x, y) + modifier(shift/alt/ctrl) 抽出
                    ↓
        DispatchOp::MouseClick/MouseMove/Wheel { x, y, mods, ... }
                    ↓
                Runner (main.rs) — 薄いディスパッチャ
                    ↓
        App::handle_mouse_click / handle_mouse_drag / handle_wheel
                    ↓
     ┌──────────────┴───────────────┐
     ↓                              ↓
[mods.shift == true]        [mods.shift == false AND
     ↓                       terminal.mouse_tracking != Off]
既存の selection UI                  ↓
(v0.1.0 Feature 6)         pixel_to_cell_math で cell 座標化 (zoom補正)
または scroll_by                     ↓
                            noriba_input::encode_mouse_event(...)
                                     ↓
                                bytes を PTY へ write
                                     ↓
                        (child process が読んで sync react)
```

**ホイールの特別扱い:** Wheel は Shift 押下時も **local scroll (`scroll_by`)** にフォールバック。xterm 互換で「Shift = 全 mouse tracking bypass」を wheel でも成立させる。

### 7.3 Sync output paint gate

```
WM_NORIBA_WAKE (reader thread からのシグナル) → InvalidateRect → WM_PAINT
                                                                      ↓
                                                            App::render
                                                                      ↓
                                                        terminal.is_sync_active()?
                                                          ├── No → pump_pty → draw
                                                          └── Yes:
                                                              elapsed > 150ms?
                                                                ├── Yes → treat as ESU:
                                                                │        force flag Off,
                                                                │        pump_pty → draw
                                                                └── No → pump_pty (state 更新は進める)
                                                                          but skip Renderer::draw
                                                                          (前フレームが残る)
                                                                        SetTimer(50ms) で
                                                                        次 WM_PAINT を予約
                                                                        (watchdog)
```

**キーポイント:**
- **pump_pty は常に走らせる** — bytes を溜めっぱなしにすると PTY buffer が詰まる/reader thread が blocking する
- **描画だけスキップ** — Terminal 側 state は最新化されている
- **ESU 到達で明示 flag off + InvalidateRect** — 通常はこちらで即描画される
- **50ms watchdog timer** — 150ms 経過検出用。ESU が来ればキャンセル、来なければタイマーで発火して強制再描画

## 8. エッジケース

### 8.1 Screen 切替と副次的 state

| 事象 | 挙動 |
|---|---|
| `?1049h` (Primary → Alternate) | primary の cursor 位置 + SGR (attrs/fg/bg) を SavedCursor に退避 → active = Alternate → alternate の cursor は (0,0)、buffer は空 (前回の残骸を clear)。**selection は clear** (alt では選択できない) |
| `?1049l` (Alternate → Primary) | active = Primary → SavedCursor から cursor + SGR 復元 → primary の buffer/scrollback は変化なし |
| Alternate 有効中の resize | v0.1.0 の `Terminal::resize` 通り、alt/primary 両方の buffer 内容は破棄、cursor / SGR / scrollback は維持。Feature 3 で pri/alt を別 Screen にしたので、両 Screen の buffer を各々 rebuild |
| Alternate 有効中の scrollback API 呼び出し (`scroll_by` 等) | **no-op** (alt は scrollback を持たない)。API 一貫性のため関数自体は呼べるが `tracing::debug!` でログ |

### 8.2 Mouse tracking の異常系

| 事象 | 挙動 |
|---|---|
| `?1000` と `?1002` の関係 | 両者は排他的な tracking mode で、xterm 準拠で **最新の set が勝つ** (`?1000h` 後 `?1002h` なら ButtonEvent)。ButtonEvent は Normal の **superset** — press/release **に加えて** drag も送る。`?1000l` / `?1002l` を送ると tracking mode は Off に落ちる |
| `?1006` (SGR) が set されないまま tracking on | v0.2.0 では常に SGR encoding で送信 (Default/X11 encoding は non-goal)。実測で Ink/Claude Code は必ず ?1006 を先に set しているので実害なし。`tracing::debug!` でログのみ |
| Tracking on 中に選択 UI がアクティブ | 選択は保持 (勝手に消さない)。Shift+ドラッグで新規選択を上書き可能 |
| Tracking on 中にホイールで PTY 送信 → 直後 Shift+ホイール | Shift 押下時は PTY へは何も送らず local `scroll_by` — シームレスに local に fall back |
| 座標が cell グリッド外 (負 or 超過) | `pixel_to_cell_math` の既存 clamp と同じルール — 0 に張り付き / 最終 cell に張り付き。1-based の SGR encoding では最小 `1;1`、最大 `cols;rows` |

### 8.3 `?2026` Sync output の異常系

| 事象 | 挙動 |
|---|---|
| BSU 後 150ms 以上 ESU が来ない | watchdog 発火 → 強制 flag off + InvalidateRect。App 側 `tracing::warn!` でログ (デバッグ時に検出しやすく) |
| BSU が二重に来る (`?2026h` → `?2026h`) | `started_at` を最初の BSU の時刻に固定 (2回目は無視)。累積 delay を防ぐ |
| ESU が BSU なしで来る (`?2026l` 単独) | flag は既に Idle。**no-op** (safe idempotent) |
| Sync 中に画面 resize | resize 完了後に強制 InvalidateRect → 次 render で sync flag チェック。resize と sync は直交、特別扱いしない |

### 8.4 マルチパラム CSI の後方互換

実測では Ink は 1 モード 1 CSI で送信するが、既存 parser の `csi_multi_params_separated_by_semicolons` が multi-param `?1000;1002;1006h` も handle 済み → 既存動作を維持 (回帰させない)。テストで確認。

### 8.5 レガシー encoding fallback ポリシー

X10 encoding は完全に実装しない (座標 >223 で破綻するため)。もし child が `?1006l` (SGR off) を送ってきても、noriba は常に SGR で応答 — 実用上 modern TUI で問題にならない。本 spec の §2 に non-goal として明記済み。

## 9. テスト戦略

### 9.1 Layer 別テスト

**noriba-terminal (pure Rust, high coverage):**

| テスト対象 | 想定テスト |
|---|---|
| Screen struct | 独立: buffer/cursor/scrollback 操作が primary/alternate に閉じている |
| `?1049h` 遷移 | active → Alternate, primary cursor が SavedCursor に退避、alternate buffer が空、SGR は unchanged |
| `?1049l` 遷移 | active → Primary, cursor 復元、primary buffer/scrollback 変化なし |
| Screen 独立性 | primary に書き込み → active=Alternate → 書き込み → active=Primary で内容確認 → 相互汚染なし |
| `?1000/?1002/?1006` set/reset | 対応する mode flag が正しく遷移。ORed multi-param CSI (`?1000;1006h`) も handle |
| `?2026h/l` | `sync_output` state 遷移、`is_sync_active()` accessor、`sync_started_at()` 返却 |
| 既存機能の回帰なし | `?2004` bracketed paste, `?25` cursor visible, DECSCUSR cursor style, OSC BEL などが Screen refactor 後も動く |

**noriba-input (pure Rust, unit test):**

| テスト対象 | 想定テスト |
|---|---|
| `encode_mouse_event` (SGR) | Press: `\x1b[<0;3;2M`、Release: `\x1b[<0;3;2m` (小文字 m)、正しい CSI |
| Modifier encoding | Shift/Alt/Ctrl の bit OR (4/8/16) が button code に足される |
| `encode_wheel` | Up: button=64、Down: button=65、SGR 形式 |
| ButtonEvent drag | Move + button held: button=32 with base button |
| 1-based 座標 | 内部 0-based → wire 1-based 変換の境界テスト |

**noriba-gui (Windows-only, subset unit + smoke):**

| テスト対象 | 想定テスト |
|---|---|
| `App::handle_mouse_click` 分岐 | tracking Off → 選択 UI (既存)。tracking On + no Shift → PTY write。tracking On + Shift → 選択 UI |
| `App::handle_wheel` 分岐 | 同上ロジック、wheel も Shift で local に fallback |
| DispatchOp 拡張 | `Wheel { notches, x, y, mods }` が正しく WM_MOUSEWHEEL から propagate (mock 化) |
| Sync paint gate | pure helper `should_skip_paint(sync_state, elapsed) -> bool` に切り出して unit test。150ms watchdog の境界 |

**Windows-integration smoke (`crates/*/tests/`):**
- Existing `conpty_smoke.rs` / `device_smoke.rs` に **追加なし** — Feature 3 の core logic は unit test で十分カバー
- 実際のシェル起動を伴う test は追加せず、代わりに手動 QA で §9.2 を検証

### 9.2 手動 QA (docs/manual-qa-v0.2.0.md に追記)

**必須シナリオ:**

| # | シナリオ | 期待動作 |
|---|---|---|
| 1 | `noriba` 起動 → `claude` 起動 | Alt Screen に切替、cursor は Ink 制御下 |
| 2 | Claude Code 内でホイールスクロール | チャットログのみスクロール、入力プロンプトは固定 (sticky-bottom-prompt が成立) |
| 3 | Claude Code 内で `/quit` | Primary 画面に復帰、restore された scrollback に PowerShell prompt が見える |
| 4 | Claude Code 内でクリック (input field) | フォーカス移動 (Ink 側 UI 反応) |
| 5 | Claude Code 内で **Shift+ドラッグ** | noriba 側の選択が発動、Ctrl+C でクリップボードコピー |
| 6 | Claude Code 内で **Shift+ホイール** | noriba 側の local scrollback が動く (Ink は反応しない) |
| 7 | `vim tmp.txt` → j/k で長文編集 → `:q` | Alt Screen 遷移、抜けたら primary buffer 破壊なし |
| 8 | `less <長いファイル>` → PageDown/PageUp → q | Alt Screen 遷移、抜けたら primary 復帰 |
| 9 | 素の PowerShell (Feature 3 前と同じ状態) | tracking off、既存の scrollback UI が回帰していない |
| 10 | ちらつき目視 | Claude Code の急な再描画で目に見えるちらつきがない (`?2026` skip-paint が効いている) |

**Non-goal 確認 (期待されない):**
- btop でマウスホバーが効かない (`?1003` 未対応、正常)
- Windows のフォーカス変化が child に通知されない (`?1004` 未対応、正常)

## 10. Rollout / Rollback

- **Rollout:** 単一 PR で Feature 3 全体を main へ merge。段階リリースはしない (bundle 決定済み)。
- **Rollback:** 問題があれば `git revert` で当該 merge commit を取り消し。Screen 分離は refactor だが、`?2004` (bracketed paste) 等の既存機能を壊さないように既存テストで保護。
- **Config schema 変更なし** — v0.2.0 内で config schema_version は据え置き。

## 11. Open questions (writing-plans に持ち込むもの)

- `noriba-input` の `MouseEncoding` を Terminal 側 enum と重複させるか共通 crate に持たせるか — cyclic dep 回避策の詳細
- `App::render` の sync paint gate を pure helper `should_skip_paint(state, elapsed) -> Decision` に切り出す境界の切り方
- `SetTimer` の handle 管理 (App に owned させるか、Runner に持たせるか) — 既存 `WM_NORIBA_WAKE` パターンとの整合
- Task 分割の粒度 (Screen 抽出 refactor を先行 commit → mode 追加を段階 commit する順序)
