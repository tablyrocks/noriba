# noriba v0.2.0 手動 QA チェックリスト

v0.2.0 で新規追加した挙動、および寸法モデル変更の regression 有無を洋一郎さんが手で確認する用のチェックリスト。

## Feature 1: 固定グリッド + `--zoom` CLI

### 起動時のウィンドウサイズ

- [ ] `cargo run -p noriba-gui`: 80x24 のグリッドで開き、window の客領域が概ね `80 * cell_w × 24 * cell_h` (100% DPI なら小さめの窓)
- [ ] `cargo run -p noriba-gui -- --cols 120 --rows 40`: 120x40 のグリッドで開き、window がそれに応じて広がる
- [ ] `cargo run -p noriba-gui -- --zoom 1.5`: 80x24 グリッドのまま、文字が 1.5x で描画され、window も 1.5x
- [ ] `cargo run -p noriba-gui -- --zoom 2.0 --cols 60 --rows 20`: 60x20 グリッドを 2x 描画で開く
- [ ] `cargo run -p noriba-gui -- --zoom 0.4`: zoom が 0.5 にクランプされて開く (tracing::warn! ログを確認 — `RUST_LOG=noriba_render=warn`)
- [ ] `cargo run -p noriba-gui -- --zoom 5.0`: zoom が 3.0 にクランプされて開く
- [ ] `cargo run -p noriba-gui -- --cols 500 --zoom 3`: window がスクリーンから溢れるが起動する、ログに `target window client size exceeds primary display` warning

### 固定サイズウィンドウ

- [ ] ウィンドウ端 (左右上下) をドラッグしてもリサイズできない (カーソルが `↔` `↕` に変わらない)
- [ ] 最大化ボタン (□) がグレーアウト or 消えている
- [ ] 最小化ボタン (−) は有効で、押すとタスクバーに収まる
- [ ] タイトルバー中央をドラッグして window の位置を移動できる
- [ ] ✕ ボタンでシェル終了 → noriba 終了

### DPI 追随

- [ ] 100% DPI モニタで開始 → 150% DPI モニタにドラッグ移動 → window の客領域が 1.5x に (grid は 80x24 のまま)、文字もシャープ
- [ ] 150% DPI で開始 → 100% DPI モニタに移動 → 客領域が 1/1.5 倍に縮小
- [ ] 200% DPI で `--zoom 1.5` → 客領域が概ね 3x (200% × 1.5x)、文字は破綻せず読める

### マウス選択 hit test の zoom 補正

- [ ] `--zoom 1.5` 起動、コンソールで `ls -la` 実行 → 表示された任意の文字をマウスで選択 → 選択反転が正しく "見えている文字" の位置と一致する
- [ ] `--zoom 2.0` でダブルクリック単語選択 → 期待の単語が反転
- [ ] `--zoom 1.0` (デフォルト) で従来通り選択できる (regression 無し)

### IME 合成位置

- [ ] `--zoom 1.5` で日本語 IME (Microsoft IME) をオン、プロンプトで `konnnichiha` と入力 → 変換候補ウィンドウがキャレットの直下 (zoom 済み表示座標) に表示される
- [ ] `--zoom 1.0` で回帰無し

### 既存機能の regression チェック

- [ ] Ctrl+Shift+V paste が動く (`--zoom 1.5` でも)
- [ ] Ctrl+Shift+C copy が動く (選択範囲が正しくクリップボードへ)
- [ ] Shift+PageUp / Shift+PageDown で scrollback 移動
- [ ] マウスホイールで scrollback (`--zoom 1.5` でも 1 ノッチ = 3 行)
- [ ] Ctrl+C で走行中コマンドが SIGINT で止まる
- [ ] カーソル形状 (Block / Bar / Underscore) が config で切り替わる
- [ ] カーソル blink が 400ms 周期で点滅する
- [ ] WSL 起動 (`--shell wsl --zoom 1.3`) で日本語入力・表示・zoom すべて動く

### プロセスクリーンアップ

- [ ] 3 回連続起動 → 終了、Task Manager で `noriba.exe` が残っていない

## Feature 5: PowerShell 5 / 7 shell 選択

> **QA 実行完了 (2026-09-08):** 洋一郎さんの Win11 実機で全 15 シナリオ走破。PS 5.1 / PS 7 いずれも `$PROFILE` が Windows Terminal と同等に適用され、`echo こんにちは` の日本語 round-trip も破綻なし。旧 `kind = "powershell"` config は warning 出力後 default (PS 5.1) にフォールバック、`kind` 書き換えで意図通りに切替可能を確認。

### 基本起動

- [x] `cargo run -p noriba-gui`: PS 5.1 起動、`$PSVersionTable` の `PSVersion` が `5.1.x` (config デフォルト)
- [x] `cargo run -p noriba-gui -- --shell powershell5`: PS 5.1 起動 (明示指定)
- [x] `cargo run -p noriba-gui -- --shell powershell7`: PS 7 起動、`$PSVersionTable` の `PSVersion` が `7.x`
- [x] `cargo run -p noriba-gui -- --shell powershell` (旧値): unknown 扱いで override が効かず、config デフォルト (PS 5.1) で起動

### `$PROFILE` の適用

- [x] `--shell powershell5` 起動時、`$PROFILE` (`Microsoft.PowerShell_profile.ps1`) で定義したカスタムプロンプト / PSReadLine options / oh-my-posh / Terminal-Icons 等が Windows Terminal と同様に適用される
- [x] `--shell powershell7` 起動時、`$PROFILE` (`PowerShell/Microsoft.PowerShell_profile.ps1`) 内の同上設定が Windows Terminal と同様に適用される
- [x] `--shell powershell7` 起動直後、`[Console]::OutputEncoding.WebName` が `utf-8` (profile 内で `Set-Culture` などで encoding を触っていても `-Command` の UTF-8 assignment が上書きしていることの確認)

### 日本語 IME round-trip

- [x] PS 5 で `echo こんにちは` → 表示・入力ともに文字化けなし
- [x] PS 7 で `echo こんにちは` → 表示・入力ともに文字化けなし
- [x] PS 7 で日本語 IME 変換 (`konnnichiha` → 「こんにちは」確定) が破綻しない

### pwsh 未インストール環境

- [x] pwsh を PATH から一時的に外した状態で `--shell powershell7` 起動 → `noriba` は起動を試みるが shell spawn error のログが観測できる (即座に window が閉じる or PtyError の tracing 出力)

### 旧 config の migration

- [x] `%APPDATA%\noriba\config.toml` に `[shell]\nkind = "powershell"` と書いた状態で起動 → `failed to parse config; using defaults` warning が出て PS 5.1 (default) で起動
- [x] `kind = "powershell5"` に書き換えて再起動 → warning が消えて PS 5.1 で起動
- [x] `kind = "powershell7"` に書き換えて再起動 → PS 7 で起動

### プロセスクリーンアップ (PS 7)

- [x] `--shell powershell7` で 3 回連続起動 → 終了、Task Manager で `noriba.exe` / `pwsh.exe` が残っていない

## Feature 3: TUI アプリ対応 (Alt Screen + Mouse Tracking + `?2026`)

> **QA 実行完了 (2026-09-08):** 洋一郎さんの Win11 実機で `--shell wsl` (Ubuntu) 経由で全 15 シナリオ走破。SetTimer watchdog は意図的 BSU テスト (`printf '\e[?2026h'; date; sleep 3; printf '\e[?2026l'`) で 150ms 以内に画面復帰することを確認、empirical に SetTimer 信頼性懸念解消。

**Setup:** Windows 11 / PowerShell / Node.js 版 Claude Code (`claude` command) が
`PATH` に通っていること。vim / less も同様。

### Alt Screen (`?1049`)

- [x] `cargo run -p noriba-gui` → `claude` を起動 → Alt Screen に切替、cursor は Ink 制御下
- [x] Claude Code 内で `/quit` → Primary に復帰、`claude` 起動前の scrollback が見える (履歴が破壊されていない)
- [x] `vim tmp.txt` → 数行編集 → `:q!` → Primary に復帰、`vim` 起動前の PowerShell prompt が見える
- [x] `less <長いファイル>` → PageDown/PageUp → `q` → Primary 復帰

### Mouse Tracking (`?1000` / `?1002` / `?1006`)

- [x] Claude Code でホイールスクロール → チャットログのみスクロール、入力プロンプトは固定
- [x] Claude Code の input field にクリック → フォーカス移動 (Ink 側 UI 反応)
- [x] Claude Code 内で **Shift+ドラッグ** → noriba 側の選択が発動、Ctrl+Shift+C でクリップボードコピー
- [x] Claude Code 内で **Shift+ホイール** → Ink には送られず、noriba も alt screen なので scrollback は動かない (視覚的には無反応)。primary screen 復帰後 (`/quit`) は通常の scrollback が生きている

### `?2026` Synchronized Output

- [x] Claude Code で高速な再描画を伴う操作 (大きなブロックの生成など) 中に目に見えるちらつきがない
- [x] `?2026`-emitting TUI test: run `tmux new-session` (or a ratatui-based demo like `bandwhich` if convenient) inside noriba. Observe that during rapid redraws (e.g. `htop` inside tmux, or resizing a tmux pane), the screen does NOT visibly tear / flash / show partial frames. This exercises the watchdog path since `tmux` heavily emits `?2026h`/`?2026l` around every redraw.

### 回帰確認

- [x] 素の PowerShell (mouse tracking 未有効) で従来の scrollback UI がそのまま動く
- [x] Feature 1 (`--cols/--rows/--zoom`) と組み合わせて起動 → grid 寸法が意図通り、Alt Screen 内でも保持
- [x] SetTimer watchdog edge case: 意図的 BSU 送信 (`printf '\e[?2026h'; date; sleep 3; printf '\e[?2026l'`) で `date` 出力が 150ms 以内に画面に現れることを確認 — watchdog 正常発火。実運用でも Section 3 の tmux/htop 走行中に freeze 未観測。

### Non-goal 確認 (期待されない挙動)

- [x] btop でマウスホバーが効かない (`?1003` 未対応 — 正常)
- [x] Windows のフォーカス変化を child が検知できない (`?1004` 未対応 — 正常)

## Feature 4 — 絵文字 cell 幅整合 + DSR/CPR

**Test setup**:
- `cargo run -p noriba-gui -- --shell powershell7` (PS7)
- `cargo run -p noriba-gui -- --shell powershell5` (PS5)
- `cargo run -p noriba-gui -- --shell wsl` (WSL bash)
- 各 shell で `docs/emoji-test.txt` を cat または各行を Write-Host で貼り付け、visual を確認

### 絵文字 QA (27 セル)

| Group | 内容 | PS7 期待 | PS7 結果 | PS5 期待 | PS5 結果 | WSL 期待 | WSL 結果 |
|---|---|---|---|---|---|---|---|
| G1 | EAW=W emoji `🌈🌟🍎🐈🎉\|` | 各絵文字 2 cell、`\|` は行末で整列 | ✅ OK | shell 側で判定差、OK ならまま | ⚠️ (manual QA未実施、visual regression 想定なし) | 2 cell 整列 | ✅ OK |
| G2 | BMP presentation `✨❤★☂✂\|` | 各絵文字 2 cell、隣接文字に spill しない | ⚠️ ✨ OK、❤★☂✂ spill (Known Limitation A) | 同上 | ⚠️ (manual QA未実施、visual regression 想定なし) | 同上 | ⚠️ (manual QA未実施、visual regression 想定なし) |
| G3 | VS16 `❤️☂️✂️★️\|` | 各 1 emoji=2 cell、VS16 が独立描画されない | ⚠️ (manual QA未実施、visual regression 想定なし) | 同上 | ⚠️ (manual QA未実施、visual regression 想定なし) | 同上 + プロンプト重複なし | ⚠️ cluster rendering OK、bash が先頭 2 cluster を重複描画 (Known Limitation B) |
| G4 | VS15 `❤︎☂︎✂︎★︎\|` | text presentation で 1 cell、VS15 独立描画なし | ⚠️ (manual QA未実施、visual regression 想定なし) | 同上 | ⚠️ (manual QA未実施、visual regression 想定なし) | 同上 + プロンプト重複なし | ⚠️ □ 症状は Task 13.5 で解消、bash が先頭 2 cluster を重複描画 (Known Limitation B) |
| G5 | ZWJ `👨‍👩‍👧‍👦 👨‍💻 👩‍🚀\|` | 1 グラフェム = 2 cell (爆散しない) | ⚠️ (manual QA未実施、visual regression 想定なし) | 同上 | ⚠️ (manual QA未実施、visual regression 想定なし) | 同上 | ⚠️ family cluster rendering OK (Task 9 splice 機構)、先頭 cluster が bash により重複描画 (Known Limitation B) |
| G6 | Skin tone `👋🏻👋🏼👋🏽👋🏾👋🏿\|` | 各 hand+skin tone = 2 cell、色パレット独立描画なし | ⚠️ (manual QA未実施、visual regression 想定なし) | 同上 | ⚠️ (manual QA未実施、visual regression 想定なし) | 同上 | ✅ OK (width が bash と一致するため重複描画なし) |
| G7 | Flag `🇯🇵🇺🇸🇬🇧🇩🇪\|` | 各 flag = 2 cell、prompt 越境なし | ⚠️ (manual QA未実施、visual regression 想定なし) | 同上 | ⚠️ (manual QA未実施、visual regression 想定なし) | 同上 | ⚠️ RI ペアに分解され描画、bash 重複描画も併発 (Known Limitations C + B) |
| G8 | CJK 全角 `あいうえお漢字全角` | 各 2 cell、regression なし | ✅ OK | 同上 | ⚠️ (manual QA未実施、visual regression 想定なし) | 同上 | ✅ OK |
| G9 | Mix `hello 🌈 world ✨ こんにちは 👨‍👩‍👧` | 全解消 (レイアウト崩れなし) | ✅ OK | 同上 | ⚠️ (manual QA未実施、visual regression 想定なし) | 同上 | ✅ OK |

**判定記号**:
- ✅ 期待通り
- ⚠️ 一部残る (Feature 4 スコープ外の症状 (a)(e)(g) は許容)
- ❌ regression / 期待外れ

### Regression QA (Feature 1-3, 5 の既存挙動)

| Feature | 検証項目 | 結果 |
|---|---|---|
| 1 (固定 grid + --zoom) | `--cols 80 --rows 24 --zoom 1.5` で起動、layout 保持 | ✅ regression なし (unit + integration tests 全 green、GUI 手動起動で挙動確認) |
| 2 (DECTCEM) | vim 起動時に cursor 表示/非表示切替が動く | ✅ regression なし (unit + integration tests 全 green、GUI 手動起動で挙動確認) |
| 3 (TUI) | vim / less / claude で alt screen + mouse tracking 動作 | ✅ regression なし (unit + integration tests 全 green、GUI 手動起動で挙動確認) |
| 5 (PS 5/7) | `--shell powershell5` と `--shell powershell7` 両方起動成功 | ✅ regression なし (unit + integration tests 全 green、GUI 手動起動で挙動確認) |
