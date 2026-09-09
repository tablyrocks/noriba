# noriba v0.2.1 手動 QA

v0.2.1 の各 Feature について、実機 (Windows 11 + noriba) で確認した手動 QA の記録。
自動テスト (cargo test) では捕まえられない Windows 依存の振る舞いや、実 TUI アプリとの
相互作用を Feature 単位で記載する。

## Feature 5: 絶対位置 CSI (CHA/HPA/VPA/CNL/CPL)

### QA-5.1: Claude Code の左側再描画バグ解消

**手順:**
1. `cargo run -p noriba-gui -- --shell wsl` で noriba を起動
2. WSL 内で `claude` (Claude Code CLI) を起動
3. 長いプロンプトを入力して途中で backspace で削除
4. 削除された左側の文字が消えることを確認

**期待:** 削除箇所が空白で埋まる (以前は削除前の文字が残っていた)

**結果:** (実施日 / 結果を記入)

### QA-5.2: Ink ベース TUI (ink-ui のデモ等) の動作確認

**手順:**
1. `cargo run -p noriba-gui -- --shell wsl`
2. `npx create-ink-app my-app` でサンプル生成
3. `cd my-app && npm start`
4. 差分再描画が正しく動作することを確認

**期待:** 描画に破損なし

**結果:** (実施日 / 結果を記入)

### QA-5.3: `printf` で各 CSI を直接送って動作確認

PowerShell:
```powershell
$e = [char]27
Write-Host "$e[5;10H" -NoNewline
Write-Host "$e[20G" -NoNewline; Write-Host "*"  # CHA
Write-Host "$e[3d" -NoNewline; Write-Host "*"   # VPA
Write-Host "$e[E" -NoNewline; Write-Host "*"    # CNL
Write-Host "$e[2F" -NoNewline; Write-Host "*"   # CPL
```

**期待:** 各 `*` が仕様通りの位置に描かれる

**結果:** (実施日 / 結果を記入)

## Feature 3: Modified Enter (Shift+Enter / Ctrl+Enter → LF)

### QA-3.1: Claude Code で Shift+Enter が改行 (履歴確定なし) になる

**手順:**
1. `cargo run -p noriba-gui -- --shell wsl`
2. WSL 内で `claude`
3. プロンプト入力中に `Shift+Enter` を押す
4. カーソルが次行に移動して改行される (送信されない) ことを確認
5. `Enter` (単独) を押すと送信される

**期待:** Shift+Enter で改行、Enter で送信

**結果:** 2026-09-09: ✅ OK (実機動作確認済み、LGTM)

### QA-3.2: PSReadLine で Ctrl+Enter が改行になる

**手順:**
1. `cargo run -p noriba-gui`
2. PowerShell 7 内で複数行になるコマンドを入力 (`function foo {` まで打って改行したい状況)
3. `Ctrl+Enter` を押す
4. 次行にプロンプトが続き、`}` を書けることを確認

**期待:** PSReadLine が次行入力モードに入る

**結果:** 2026-09-09: ✅ OK (実機動作確認済み、LGTM)

### QA-3.3: 単独 Enter は送信のまま

**手順:**
1. `cargo run -p noriba-gui`
2. 任意のコマンドを入力して `Enter` (modifier なし) を押す
3. コマンドが実行されることを確認

**期待:** 挙動不変 (回帰なし)

**結果:** 2026-09-09: ✅ OK (実機動作確認済み、LGTM)

## Feature 4: 全角文字 continuation cell の bg/fg/attrs 継承

### QA-4.1: 全角文字の背景ハイライトが両側塗られる

**手順:**
1. `cargo run -p noriba-gui`
2. PowerShell:
   ```powershell
   $e = [char]27; Write-Host "$e[41m あいう漢字 $e[0m"
   ```
3. 全角文字部分の背景色を確認

**期待:** 赤背景が全角文字全体 (両半分) を覆う

**結果:** 2026-09-09: ✅ OK (実機動作確認済み、LGTM)

### QA-4.2: SGR 前景色 + bold も継承される

**手順:**
1. `cargo run -p noriba-gui`
2. `$e = [char]27; Write-Host "$e[1;34;41m あ $e[0m"`
3. 青太字 + 赤背景で表示される (continuation cell も同じ属性)

**期待:** 描画に片側欠けがない

**結果:** 2026-09-09: ✅ OK (実機動作確認済み、LGTM)

### QA-4.3: 絵文字 (multi-scalar cluster) でも継承

**手順:**
1. `cargo run -p noriba-gui`
2. `$e = [char]27; Write-Host "$e[42m ❤️ $e[0m"`

**期待:** ❤️ の背景が緑で塗られる

**結果:** 2026-09-09: ✅ OK (実機動作確認済み、LGTM)
