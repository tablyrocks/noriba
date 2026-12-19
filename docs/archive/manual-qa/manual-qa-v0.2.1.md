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

## Feature 1: IMM32 in-place composition + ATOK 推測変換

noriba の in-place composition overlay 実装の手動 QA。IME (ATOK / MS-IME / Google 日本語入力) からの WM_IME_* メッセージに応答して、未確定文字列を overlay で描画し、cursor 直下に candidate list が表示されることを確認する。

### QA-1.1: 短い日本語入力 (あ、かんじ、にほんご) の基本動作

**手順:**
1. `cargo run -p noriba-gui -- --shell powershell7` で noriba 起動
2. 日本語入力に切り替え
3. 「あ」と入力 → Enter で確定
4. 「かんじ」と入力 → Space で変換 → 候補「漢字」を選択 → Enter で確定
5. 「にほんご」と入力 → Space で変換 → 「日本語」確定 → Enter で送信
6. 各段階で overlay (未確定文字列) が cursor の直下/直後に描画されることを確認

**期待:** 各入力段階で in-place overlay が表示される。標準 composition window は出現しない (抑止済み)。変換確定後は overlay が消えて cell に文字が確定される。候補 popup は cursor 直下の適切な位置に出ている。

**結果:** 2026-09-09: ✅ OK (ATOK 実機動作確認済み、LGTM)

### QA-1.2: ATOK 推測変換の観測 (ATOK のみ)

**手順:**
1. `cargo run -p noriba-gui -- --shell powershell7` で noriba 起動
2. 日本語入力を ATOK に設定
3. 何も入力状態なしで「わたし」と入力
4. ATOK が「私は」「私が」等の推測候補を popup で出すか観察
5. overlay に「わたし」(attr=0 下線) が表示されるか、その後推測変換のセグメント (attr=3 淡色《》) が見えるか確認
6. Space 連打で候補が巡回 (「私 → 渡し → 渡 → ...」) することを確認

**期待:** overlay で attr 別の色分け / スタイル (attr 0=下線、attr 1=ハイライト、attr 3=淡色) が区別できる。推測変換のインラインヒント (《》括弧) が淡く表示される。

**結果:** 2026-09-09: ✅ OK (ATOK で推測変換 popup + attr スタイル動作確認)

### QA-1.3: ATOK — ATOK 独自のインラインヒント (`《…》`) 表示

**手順:**
1. noriba を起動
2. 「わたし」→ Space を数回押して候補を巡回
3. `I《私》` / `me《私》` などの pattern が出たら、`《私》` 部分が **淡色 (dimmed)** で描画されることを目視確認
4. `《》` の外側の文字 (`I` / `me`) はハイライト背景で描画されること

**期待:** attr 3 (Hint) が淡色、attr 1 (TargetConverted) がハイライト背景

**結果:** 2026-09-09: ✅ OK (ATOK の 《...》 hint が淡色描画 (attr 3)、変換対象がハイライト (attr 1) を目視確認)

### QA-1.4: MS-IME — 基本入力回帰確認

**手順:**
1. Windows 設定で MS-IME に切り替え
2. `cargo run -p noriba-gui -- --shell powershell7`
3. 「にほんご」→ Space → 「日本語」→ Enter
4. attr 別スタイル (下線 / ハイライト) が MS-IME でも正しく動くこと

**期待:** ATOK 未使用時も in-place preview が動作、attr は 0/1 のみ観測される想定 (MS-IME は attr 3 は使わない)

**結果:** 2026-09-09: ✅ OK (MS-IME 実機動作確認済み、in-place preview + attr styling 動作)

### QA-1.5: Google 日本語入力 — 基本入力回帰確認

**手順:**
1. Windows 設定で Google 日本語入力に切り替え
2. `cargo run -p noriba-gui -- --shell powershell7`
3. 短い日本語入力 + 変換 + 確定

**期待:** in-place preview が動作、attr 別スタイルが正しい

**結果:** 未検証 (Google 日本語入力の実機テストは実施せず、必要時に追加検証)

### QA-1.6: 変換候補リスト popup の位置 (IMR_QUERYCHARPOSITION 効果)

**手順:**
1. noriba を起動、カーソルを画面右下寄せの列に移動 (テキスト入力を末尾まで進める)
2. 「へんかん」→ Space で候補リスト popup 表示
3. 候補リストが composition の**直下** (cursor cell の下) に出ることを目視確認
4. IMR_QUERYCHARPOSITION が未実装だった時期は左上 (0,0) に出ていたはず — その退行がないこと

**期待:** 候補リストが cursor cell の直下に出る

**結果:** 2026-09-09: ✅ OK (candidate popup が cursor cell 直下に anchor される、IMR_QUERYCHARPOSITION + ClientToScreen fix 効果を確認)

### QA-1.7: composition キャンセル (Esc)

**手順:**
1. noriba を起動、日本語入力に切り替え
2. 「あいう」と入力 (未確定)
3. Esc を押して composition をキャンセル
4. overlay が消えて何もセルに残らないこと

**期待:** WM_IME_ENDCOMPOSITION で `App::end_composition` が呼ばれ、`composition = None` になり overlay が消える

**結果:** 2026-09-09: ✅ OK (Esc で composition overlay が消える、cell に文字残らず)

### QA-1.8: IME composition while scrolled into history

**手順:**
1. `cargo run -p noriba-gui -- --shell powershell7` で noriba 起動
2. 何行かコマンド実行 (プロンプトが増えて scrollback ができる)
3. 日本語入力に切り替え
4. `Shift+PgUp` 等で scrollback に戻る (履歴表示中)
5. その状態で「あいう」と入力
6. overlay が cursor 位置 (live viewport の位置、履歴表示中は見えないところ) にどう出るかを目視確認
7. Enter で確定、live に戻して結果を確認

**期待:** overlay は viewport_cursor が Some の間表示される。scroll 中で cursor 行がまだ画面内にある場合は overlay が見え、完全に off-screen なら見えない。実害なければ OK。

**結果:** 2026-09-09: ✅ OK (scrollback 中の IME composition overlay 挙動確認、実害なし)

### QA-1.9: IME composition under DECTCEM ?25l (cursor hidden)

**手順:**
1. `cargo run -p noriba-gui -- --shell wsl` で WSL 起動 (or PowerShell)
2. `printf '\x1b[?25l'` でカーソル非表示
3. その状態で「わたし」と入力 → 変換
4. overlay が cursor 非表示なのに出るかを目視確認
5. `printf '\x1b[?25h'` で戻す

**期待:** cursor 非表示だが overlay は出る (ship as-is per QA-fix review)。違和感があるなら v0.3.x で reconsider。

**結果:** 2026-09-09: ✅ OK (DECTCEM ?25l 下でも overlay 表示、実害なし)

---

## Feature 2: Precision Touchpad スムーズスクロール

### QA-2.1: マウスホイール 1 notch = OS 設定行数

**Prereqs:** Windows「設定 → デバイス → マウス → マウスホイールを回転させたときにスクロールする行数」を **3** にセット (default)。noriba を PowerShell で起動、`Get-ChildItem C:\Windows\System32 | Select-Object -First 200` などで scrollback を貯める。

**手順:** viewport の live 状態でマウスホイールを 1 notch 上方向に回す。

**期待:** 3 行分 scrollback に遡る (viewport 上端が 3 行分過去のコンテンツを表示)。逆方向 1 notch で live に戻る (last 行が最下段に来る)。

**結果:** 2026-09-09: ✅ OK (マウスホイール 1 notch = 3 行スクロール、逆方向で live 復帰確認)

### QA-2.2: タッチパッド 2 本指スクロールが丸め落ちしない

**Prereqs:** Precision Touchpad 搭載機 (ThinkPad / Surface / MacBook + Windows 等)。上記と同じ scrollback が貯まっている状態。

**手順:** 2 本指でごく短く縦スワイプ (指の移動が数 mm) → 徐々に長いスワイプ → 長いスワイプを試す。

**期待:** 短いスワイプでも scrollback が動く (v0.2.0 では `delta<120` が丸め落ちて「動かない」だった状態から解消)。長いスワイプはスワイプ量に比例して行数が動く。逆方向スワイプは即座に反応 (accumulator の direction-reversal reset)。

**結果:** 2026-09-09: ✅ OK (Precision Touchpad 短スワイプで scrollback が動く、v0.2.0 の丸め落ち解消)

### QA-2.3: マウス設定変更が次のスクロールから反映

**手順:** noriba を起動したまま Windows 設定 → 「マウスホイールを回転させたときにスクロールする行数」を **3 → 8** に変更 → 設定画面を閉じる。noriba に戻り、マウスホイール 1 notch。

**期待:** 8 行スクロールする (再起動不要)。`WM_SETTINGCHANGE` → `on_settings_wheel_changed` → `App::set_scroll_lines` の経路が実時間で走ることの確認。

**結果:** 2026-09-09: ✅ OK (Windows 設定 3→8 変更後、次のスクロールから 8 行反映、再起動不要)

### QA-2.4: mouse tracking 有効 TUI (?1000/?1002) で 1 notch = 1 wheel event

**Prereqs:** WSL Ubuntu で `less /var/log/syslog` を起動 (mouse tracking 有効になる TUI)。

**手順:** マウスホイール 1 notch 上方向 → 3 notches 一気に下方向。

**期待:** less の画面が 1 行 (up)、3 行 (down) 動く (less は 1 wheel event = 1 line が default)。**行数が OS 設定 (`cached_scroll_lines`) に影響されないこと** — PTY 転送経路は「1 notch = 1 event」の xterm 互換を保つ設計 (mouse tracking 有効時の scroll lines は TUI 側の領分)。

**結果:** 2026-09-09: ✅ OK (less 内で 1 notch = 1 行、OS 設定に影響されず xterm 互換保持)

### QA-2.5: Shift+wheel の局所スクロール bypass 動作維持

**Prereqs:** QA-2.4 と同じ less 起動状態 (mouse tracking 有効)。

**手順:** Shift を押しながらマウスホイール 1 notch。

**期待:** less 側は反応せず、noriba の scrollback がスクロールする (§7.2 の xterm-compat 挙動)。行数は QA-2.1 と同じ `cached_scroll_lines` に従う。

**結果:** 2026-09-09: ✅ OK (Shift+wheel で less bypass、noriba scrollback へルーティング)
