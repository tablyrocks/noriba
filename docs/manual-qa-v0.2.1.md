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
