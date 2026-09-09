# noriba v0.2.1 手動 QA

v0.2.1 の各 Feature について、実機 (Windows 11 + noriba) で確認した手動 QA の記録。
自動テスト (cargo test) では捕まえられない Windows 依存の振る舞いや、実 TUI アプリとの
相互作用を Feature 単位で記載する。

## Feature 5: 絶対位置 CSI (CHA/HPA/VPA/CNL/CPL)

### QA-5.1: Claude Code の左側再描画バグ解消 (実質 `/diff` レイアウト崩れ)

**手順:**
1. `cargo run -p noriba-gui -- --shell wsl` で noriba を起動
2. WSL 内で `claude` (Claude Code CLI) を起動
3. `/diff` を実行して差分表示
4. 表示が崩れないことを確認

**期待:** 差分表示のレイアウト・文字残骸なし

**結果:** 2026-09-09: ✅ OK (実施済み、当初 CSI 5 種 (CHA/HPA/VPA/CNL/CPL) だけでは `/diff` で「文字残骸+レイアウトぐちゃぐちゃ」が残っていたが、hex dump 調査で Ink が `CSI Ps X` (ECH) を大量使用と判明。ECH 追加後はレイアウト崩れ完全解消。残る `48;5;16m` (index 16 = 純黒 bg) による黒矩形は spec 通りの意図描画で cosmetic difference、noriba に bug なし)

### QA-5.2: Ink ベース TUI (ink-ui のデモ等) の動作確認

**手順:**
1. `cargo run -p noriba-gui -- --shell wsl`
2. `npx create-ink-app my-app` でサンプル生成
3. `cd my-app && npm start`
4. 差分再描画が正しく動作することを確認

**期待:** 描画に破損なし

**結果:** (未実施 — QA-5.1 で Claude Code = Ink ベース差分再描画の実質的検証が緑になったため優先度低、必要時に実施)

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

**結果:** (未実施 — 自動テスト `csi_absolute_position.rs` 17 ケース + `csi_ech.rs` 7 ケースで CSI 単体動作は unit-level で verified、手動確認は QA-5.1 で実 TUI 統合レベル済み)

### QA-5.4: ECH (CSI Ps X) の動作確認 [自動テストで cover 済み]

**背景:** Feature 5 の初期実装 (CHA/HPA/VPA/CNL/CPL 5 種) だけでは Claude Code `/diff` が正しく描画されず、hex dump 調査で ECH の追加実装が必要と判明。commit `5ae9534` で追加。

**自動テスト:** `crates/noriba-terminal/tests/csi_ech.rs` に 7 ケース (default param、指定数、EOL クランプ、cursor 不動、Alt Screen、Ink 差分パターン再現) — 全緑

**結果:** 2026-09-09: ✅ OK (自動テスト 7/7 緑、QA-5.1 で実 TUI 統合効果を確認済み)

### QA-5.5: DECCKM (`\E[?1h/l`) cursor keys application mode

**背景:** hex dump 調査で Ink が起動時に `\E[?1h` を送っているが noriba 未対応と判明。vim/less/Ink 等が「app mode」に切替えて `\EOA/B/C/D` の cursor key encoding を期待するのに、noriba は常に `\E[A/B/C/D` を送っていた。commit `79c4bd4` で対応。

**手順:**
1. `cargo run -p noriba-gui -- --shell wsl` で noriba 起動
2. WSL 内で `vim ~/.bashrc` を起動 (vim は起動時に DECCKM を enable する)
3. Normal mode で `↑` `↓` `←` `→` の 4 方向で navigate — cursor が期待通り 1 行/1 列ずつ動くことを確認
4. `i` で insert mode に入り、その中でも矢印キーで navigate 可能なことを確認
5. `Esc` で normal mode に戻り、`:q!` で quit
6. 通常 PowerShell (app mode 未 enable) に戻って、矢印キーで readline 履歴 navigate も動くことを確認 (回帰なし)

**期待:** vim/PSReadLine の両方で矢印キーが正常動作。vim の insert mode 中に矢印キーで文字化けやゴミ入力が出ないこと。

**結果:** 2026-09-09: ✅ OK (vim テストで問題なし、Normal mode / insert mode 双方の矢印キー navigate が正常)

### QA-5.6: XTVERSION (`\E[>0q`) terminal identification response

**背景:** hex dump 調査で Ink が起動時に `\E[>0q` を送って terminal capability を判定するが、noriba 未応答 = Ink は timeout 待ちで初期化に数百 ms 遅延していた。commit `a4bdb38` で `\EP>|noriba <version>\E\\` (DCS 形式) を応答するように対応。

**手順:**
1. `cargo run -p noriba-gui -- --shell wsl`
2. WSL 内で以下を実行して応答を hex 確認:
   ```bash
   printf '\e[>0q' && sleep 0.3 && printf '\n' | od -c | head -3
   ```
   もしくは:
   ```bash
   stty -icanon -echo; printf '\e[>0q'; sleep 0.3; head -c 32 | xxd; stty sane
   ```
3. `\E P > | n o r i b a   0 . 0 . 1 \E \\` 形式の応答が返ることを確認
4. Claude Code (`claude`) 起動 — 初期化がスムーズに感じるか (subtle、比較用)

**期待:** `\EP>|noriba 0.0.1\E\\` の応答が返る。Claude Code 起動時間が subtle に短縮される (数百 ms)。

**結果:** 2026-09-09: ✅ OK (`printf '\e[>0q' && sleep 0.3 && printf '\n' | od -c | head -3` で `^[P>|noriba 0.0.1^[\\` の応答を確認、期待通り。stty 版は shell state 問題で応答見えず、本題の応答自体は前者で verify 済み)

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
