# 設計仕様書: Alt+キー長押しの WM_SYSCHAR がリピート回数を無視する

- **Issue**: [#12: Windows: held Alt+key (WM_SYSCHAR) ignores the message's repeat count](https://github.com/tablyrocks/noriba/issues/12)
- **ステータス**: 無人承認 (noriba-bugfix-autopilot、2026-12-03)
- **日付**: 2026-12-03
- **対象エリア**: area:input, os:windows
- **ブランチ**: `fix/12-syschar-repeat-count`

## 1. 不具合と原因

**再現**: Windows で Alt+B のような文字キーを押し続け、メッセージキューが混んでいて Windows が複数のオートリピートを 1 通の `WM_SYSCHAR` (lParam のビット 0-15 = リピート回数) にまとめたとき、シェルには `ESC b` が 1 回しか届かない。テスト `sys_char_repeat_count_sends_every_meta_char` (`crates/noriba-gui/tests/win_runner_e2e.rs`) はリピート回数 3 の `WM_SYSCHAR` を本物の `wnd_proc` に送り、PTY への出力が `ESC b` × 3 であることを確かめる。直す前は `ESC b` 1 回だけで失敗する。

**根本原因**: リピート回数が 2 か所で落ちている。

- `crates/noriba-gui/src/platform/windows/wnd_proc.rs` の `WM_SYSCHAR` の腕は `DispatchOp::SysChar(wparam.0 as u16)` だけを渡し、`repeat_count(lparam)` を読まない。`DispatchOp::SysChar` (`dispatcher.rs`) と `WindowHandler::on_sys_char` (`platform/windows/mod.rs`) にもリピート回数の引数がない。
- `InputRouter::on_sys_char` (`crates/noriba-gui/src/app/input/char_input.rs`) は `on_meta_scalar` を 1 回呼ぶだけで、`on_meta_scalar` は `app.handle_key` で Alt 付きの `KeyEvent` を 1 回送る。

v0.5.10 で `WM_KEYDOWN` / `WM_CHAR` / `WM_SYSKEYDOWN` はリピート回数を渡すようになった (`send_key_repeated`、最大 `MAX_KEY_REPEAT = 64`) が、`WM_SYSCHAR` の経路だけが取り残された。

## 2. ゴールと非ゴール

**ゴール**: `WM_SYSCHAR` のリピート回数を `wnd_proc` から `InputRouter` まで渡し、PTY には `ESC` + 文字をその回数 (1..=64 に丸める) だけ送る。`WM_CHAR` の経路 (`send_scalar`) と同じ扱いにする。

**非ゴール**:
- macOS の Option-as-Meta (`on_meta_scalar` の macOS からの呼び出し) の挙動を変えること。macOS の `insertText:` にリピート回数はない。
- Alt+キーの他の扱い (制御文字の WM_SYSCHAR を捨てる、モーダル中は捨てる、Alt+F4、Alt+テンキー) を変えること。
- リピート回数の上限 64 を変えること。

## 3. 直し方

**採用**:
1. `DispatchOp::SysChar(u16)` を `DispatchOp::SysChar(u16, u16)` (文字, リピート回数) にし、`wnd_proc` の `WM_SYSCHAR` の腕で `repeat_count(lparam)` を渡す。
2. `WindowHandler::on_sys_char(&mut self, ch: u16, repeat: u16)` にし、`Runner` と `RecordingHandler` (`test_synth.rs`、`RecordedOp::SysChar(u16, u16)`) を合わせる。
3. `InputRouter::on_sys_char(&mut self, app, ch, repeat)` にする。モーダルのチェックと制御文字の除外はそのまま先に行う。送信は新しい private な `send_meta_scalar(app, scalar, repeat)` に任せる: モーダルの `dispatch_key_maybe_modal` と返事欄の `remote_input_char` は 1 回だけ受け取り、シェルには `app.send_key_repeated(ev, repeat)` で送る (`send_scalar` と同じ形)。`on_meta_scalar(app, scalar)` は `send_meta_scalar(app, scalar, 1)` を呼ぶだけにする。

`send_key_repeated` はリモート端末が前面のとき何もせず、`handle_key` → `send_key_to` もリモート端末には何も送らないので、`on_meta_scalar` (macOS を含む) が送るバイトは変わらない。違いは一つだけで、リモート端末が前面のとき、今は `schedule_frame_after_key(KeySent::default())` が出していた不要な再描画の依頼が出なくなる (`send_scalar` と同じ)。画面に見える違いはない。

**捨てた案**: `on_sys_char` で `on_meta_scalar` を `repeat` 回ループする。返事欄に開いているとき同じ文字が複数回入力され、`invariants.md` の「リピート回数は PTY 送信だけに効く」に反する。上限 64 の丸めも別に書く必要がある。

## 4. セキュリティ影響度判定

`Security Review: Not Required`。変更はキー入力のリピート回数の受け渡しだけで、`process.md` の Security Review Focus に挙がる subsystem (PTY の起動、ビューア、メッセージング、リンク、CLI ターミナル、ブラウザ) に触れない。送るバイトは既存の Alt キーのエンコードのままで、回数は既存の上限 64 に丸められる。Issue に `security` ラベルもない。

## 5. 検証

- 失敗するテスト: `noriba-gui[test:win_runner_e2e]::sys_char_repeat_count_sends_every_meta_char`。直す前の出力:
  ```
  assertion `left == right` failed: one Meta char per repeat
    left: [27, 98]
   right: [27, 98, 27, 98, 27, 98]
  ```
- 追加するテスト:
  - `win_runner_e2e::sys_char_repeat_count_is_clamped_to_64` (リピート回数 1000 で `ESC b` × 64)。
  - `wnd_proc_translation::sys_char_is_forwarded_and_consumed` を `RecordedOp::SysChar(u16::from(b'b'), 1)` に更新し、新しいテスト `wnd_proc_translation::sys_char_carries_the_lparam_repeat_count` (リピート回数 5 の `WM_SYSCHAR` が `RecordedOp::SysChar(.., 5)` になる) を加える。
  - `win_runner_e2e::a_repeated_sys_char_with_a_modal_open_is_dropped_whole` (モーダル中のリピート回数 3 の `WM_SYSCHAR` は何も送らず何も入力しない)。`tests/input_router.rs` は既に 1,000 行を超えているので、そこには足さない。
- 既存のテスト `key_frames::every_pty_key_path_waits_for_the_echo` が `on_meta_scalar` の描画の扱いを固めている。`cargo test -p noriba-gui --lib` で確かめる。
- QA マニフェスト: `docs/qa/windows-events.toml` の末尾に新しい行 WEV-023 (`introduced = "v0.12.1"`、仮) を加える。
- 古くなる文書: `.agents/rules/invariants.md` の Key Repeat Counts に `WM_SYSCHAR` を加える。
- この機械で検証できない OS: macOS。変更は Windows 専用のファイルと、macOS からも呼ばれる `on_meta_scalar` の中身の移動だけ。macOS は `cargo check-mac` で型検査し、テストは peer (`mac` 端末) の `verify` に任せる。

## 6. 無人で下した判断

| 判断 | 理由 | 間違っていた場合の影響 |
|---|---|---|
| モーダルと返事欄はリピートされた Alt+文字を 1 回だけ受け取り、シェルにだけ回数分送る | `invariants.md` の Key Repeat Counts が「リピート回数は PTY 送信だけに効く」と定め、`WM_CHAR` の経路 (`send_scalar`) が既にそうしている | 返事欄で Alt+キーを押し続けたとき 1 文字しか入らない (今と同じ) |
| `WM_SYSCHAR` のリピート回数も `WM_CHAR` と同じく 1..=64 に丸める | 同じ不変条件と `send_key_repeated` / `MAX_KEY_REPEAT` | なし |
| モーダル中のリピートされた `WM_SYSCHAR` のテストを足す | 確認役のエージェントが、モーダルのチェックがリピートの処理より先に残ることをテストで固めるよう勧めた。挙動は変えない | なし |
