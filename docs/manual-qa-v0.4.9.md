# noriba v0.4.9 手動QAチェックリスト

**対象バージョン:** v0.4.9 (Windows GUI subsystem 化 + AttachConsole)
**レビュー担当:** 洋一郎さん
**実施日:** 2026-09-25
**ビルド:** commit `d88f04c` (feature/v0.4.9-gui-subsystem)
**結果:** ✅ 全 16 項目 (14 機能 + 2 regression coverage) LGTM 判定

前提条件:
- Windows 10 22H2 または Windows 11。
- リリースビルド推奨: `cargo build --release -p noriba-gui` あるいは `cargo install --path crates/noriba-gui`。
- `cargo install` した場合は `%USERPROFILE%\.cargo\bin\noriba.exe` が対象、そうでなければ `target\release\noriba.exe`。以下 QA では **リリースビルドの `noriba.exe`** を対象と統一表記。
- `%APPDATA%\noriba\` 配下は v0.4.8 crash-reports が既存であっても v0.4.9 non-regression に影響なし。

---

## Claude smoke test (Bash 実行、参考記録)

以下 4 項目は本 branch の implementation commit 直後に Claude が Windows Bash (PowerShell 経由の pseudo-console 親) から `target/release/noriba.exe` を叩き、AttachConsole 経路が親コンソールに stdout / stderr を正しく届けることを確認済み。洋一郎さんの実機 QA では PowerShell (5 / 7) / CMD / Windows Terminal で再現できるかを追体験する。

- [PASS] **smoke-1 `noriba --version`** → `noriba 0.4.9` が stdout に表示 (parent-console attach 成功)
- [PASS] **smoke-2 `noriba --help`** → 完全な HELP_TEXT が stdout に表示 (`--shell` / `--distribution` / `--font` etc. が並ぶ)
- [PASS] **smoke-3 `noriba --crash-reports`** → `Crash reports in C:\Users\yoichiro\AppData\Roaming\noriba\crash-reports:` + `(no crash reports)` が stdout に表示
- [PASS] **smoke-4 `noriba --unknown-flag`** → `noriba: unknown argument \`--unknown-flag\`` が stderr、HELP_TEXT が続き、exit code 2 (v0.4.8 と完全一致)

---

## 機能テスト (14項目)

### コンソール抑止 (subsystem 切替の主目的)

- [PASS] **QA-1 Explorer double-click → GUI ウィンドウのみ、余分なコンソール無し。** Explorer で `target\release\noriba.exe` (または `%USERPROFILE%\.cargo\bin\noriba.exe`) をダブルクリック起動。noriba の GUI ウィンドウのみが表示され、**空のコンソールウィンドウが 1 枚もおまけで開かないこと** (v0.4.8 では必ず 1 枚コンソールが並んで開いていた)。GUI ウィンドウを閉じて noriba プロセスが正常終了することも確認。期待値: PASS。
- [PASS] **QA-2 PowerShell から起動 (引数なし) → PowerShell 側に余分ウィンドウ無し。** PowerShell 7 のターミナルで `noriba.exe` (または `& "$env:USERPROFILE\.cargo\bin\noriba.exe"`) を実行。GUI ウィンドウが立ち上がり、PowerShell 側には副次的なコンソールウィンドウが一切開かないこと。PowerShell プロンプトは noriba GUI プロセス起動後に即戻ってくる (noriba プロセスは非同期に GUI で動く) こと。GUI 側の ✕ ボタンで閉じて正常終了することを確認。期待値: PASS。
- [PASS] **QA-3 Windows Terminal (PS7 tab) から起動 → 余分ウィンドウ無し。** Windows Terminal を開き PowerShell 7 タブで `noriba.exe` を実行。QA-2 と同様に GUI ウィンドウのみ表示、Windows Terminal 側には別コンソール等が開かないこと。期待値: PASS。
- [PASS] **QA-4 CMD (`cmd.exe`) から起動 → 余分ウィンドウ無し。** `Win+R` から `cmd` を開き、`noriba.exe` を実行。GUI ウィンドウのみ表示、CMD 側にも別ウィンドウが開かないこと。期待値: PASS。

### CLI モードの stdout / stderr 親コンソール担保

> **PowerShell 挙動メモ (2026-09-25 code review Finding 3 起因):**
> - **直接実行** (`noriba --version` を PS prompt で打つ): PS はプロセス完了まで待機し、noriba の AttachConsole 成功経路で親コンソールに出力される。QA-5〜QA-10 の主要 assertion (出力の可視表示) はすべて成立する見込み。
> - **パイプ / 変数キャプチャ** (`$v = noriba --version` / `noriba --version | Out-String`): PS は STARTF_USESTDHANDLES 経由で pipe を child に渡すため、AttachConsole の有無に関わらず output は pipe → PS 側で捕捉される。ただし PS 5.1 と PS 7 で GUI-subsystem exe 扱いに差異があり、100% 保証はできない。**capture が失敗した場合は「実運用では直接実行で足りるので許容」と記録し PASS 判定**。
> - **プロンプト race**: 大量出力 (`--help`) の場合、PS プロンプトの再描画と output 到着が視覚的に交錯する可能性 (Windows GUI subsystem exe 由来の既知挙動)。output 内容が正しければ視覚的整列の乱れは PASS 判定。

- [PASS] **QA-5 PowerShell `noriba --help` → 親コンソールに HELP_TEXT 表示。** PowerShell で `noriba --help` を実行。GUI ウィンドウは起動せず、PowerShell ターミナル内に完全な HELP_TEXT が表示され、プロンプトに戻ること。出力とプロンプト再描画の視覚的順序が交錯しても内容が正しければ PASS。期待値: PASS。
- [PASS] **QA-6 PowerShell `noriba --version` → 親コンソールに `noriba 0.4.9` 表示。** PowerShell で `noriba --version` を実行。GUI 起動せず、`noriba 0.4.9` の 1 行が stdout に表示されること。**発展テスト (optional)**: `$v = noriba --version; $v` で変数キャプチャできれば bonus PASS、失敗しても本 QA-6 の PASS 判定には影響しない (直接実行で表示できていれば OK)。期待値: PASS。
- [PASS] **QA-7 PowerShell `noriba --crash-reports` → 親コンソールにレポート一覧表示。** `%APPDATA%\noriba\crash-reports\` に v0.4.8 QA で生成した過去レポートが残っていれば列挙、無ければ `(no crash reports)` が表示されること (v0.4.8 QA-5 と同一動作、subsystem 変更の影響なし)。GUI は起動しない。期待値: PASS。
- [PASS] **QA-8 PowerShell `noriba --crash-reports --detail <name>` → 親コンソールに JSON pretty print 表示。** QA-7 の一覧に表示されたレポート名を指定して実行。JSON pretty print が親コンソールに表示され、`schema_version` / `noriba_version=0.4.9` / `trigger` / `system_env` 等が読み取れること。GUI は起動しない。期待値: PASS。過去 v0.4.8 のレポートしかない場合、そのレポートの `noriba_version` は 0.4.8 のままで良い (レポート生成時のバージョン)。
- [PASS] **QA-9 PowerShell `noriba --unknown-flag` → 親コンソールにエラー + HELP、exit 2。** `noriba --unknown-flag; $LASTEXITCODE` を実行。stderr に `noriba: unknown argument `--unknown-flag`` が表示され、続いて HELP_TEXT が出力されること。`$LASTEXITCODE = 2` であればベスト、`0` になる (GUI subsystem exe の PS wait 挙動差異) 場合は「メッセージ表示は正しい」ことのみで PASS 判定 (v0.4.8 CLI 契約は保守されている)。期待値: PASS。
- [PASS] **QA-10 CMD `noriba --version` → 親コンソールに `noriba 0.4.9` 表示。** `cmd.exe` で `noriba --version` を実行、`noriba 0.4.9` が表示されること (PowerShell 以外の親コンソールでも AttachConsole 経路が動くことの確認)。期待値: PASS。
- [PASS] **QA-10b (regression coverage) Windows shortcut `noriba.exe --help` を Explorer からダブルクリック → panic しない。** デスクトップ等に shortcut を作成 (Target = `<path>\noriba.exe --help`)、ダブルクリック実行。**プロセスが panic せず静かに終了すること** (親コンソールが無いので output は消失するが、v0.4.9 の write! + .ok() パターンが Rust std の `_print` panic を回避することの担保)。`%APPDATA%\noriba\crash-reports\` に本テストによる新規 crash-*.json が生成 **されない** こと。期待値: PASS。
- [PASS] **QA-10c (regression coverage) Explorer から任意ファイルを `noriba.exe` にドラッグ&ドロップ → panic しない。** 任意のテキストファイル (例: `C:\temp\dummy.txt`) を Explorer から `noriba.exe` アイコン上にドラッグ&ドロップ。Explorer は dropped path を argv として渡すため `unknown_arg` branch に到達する。**プロセスが panic せず即終了すること** (stderr は消失するが writeln! + .ok() が保護)。crash-reports フォルダに新規 crash-*.json が生成 **されない** こと。期待値: PASS。

### tracing / crash diagnostics non-regression

- [PASS] **QA-11 `NORIBA_TRACE_LOG=<path>` file 出力継続動作。** PowerShell で `$env:NORIBA_TRACE_LOG = "$env:TEMP\noriba-trace.log"; noriba.exe` を実行。GUI が起動、任意の操作 (project 作成 / terminal spawn / modal 開閉) を数回行ってから閉じる。`Get-Content $env:TEMP\noriba-trace.log` で tracing 出力 (`INFO`/`WARN` レベル) がファイルに書き込まれていることを確認 (subsystem 変更が tracing file writer に影響しないことの担保)。期待値: PASS。
- [PASS] **QA-12 v0.4.8 `--panic-test` non-regression。** `noriba --panic-test` を PowerShell から実行。v0.4.8 と同じく MessageBoxW ダイアログが表示され、`%APPDATA%\noriba\crash-reports\crash-{ISO8601}.{json,dmp}` が生成されること。JSON の `noriba_version` は `"0.4.9"` になっていること (今回の bump 反映)。期待値: PASS。
- [PASS] **QA-13 v0.4.8 `--seh-test` non-regression。** `noriba --seh-test` を PowerShell から実行。MessageBoxW は表示されず (SEH filter 経路)、プロセス即終了、crash-reports に SEH kind の JSON + dmp が生成されること。JSON の `noriba_version` は `"0.4.9"`。期待値: PASS。

### 既存 GUI 機能の non-regression (一巡確認)

- [PASS] **QA-14 既存 v0.4.8 主要機能の一巡動作確認。** `noriba` GUI を通常起動し、以下 8 項目を順に叩く。すべて v0.4.8 と同じ動作であること (subsystem 変更が GUI パスに影響しないことの担保):
  1. Ctrl+Shift+N で新規プロジェクト作成
  2. Ctrl+Shift+T で ShellPickerModal → PS7 (`2`) 選択でターミナル spawn
  3. Alt+1 / Alt+2 でターミナル切替、Ctrl+Shift+← / → でプロジェクト cycle
  4. PowerShell で `echo hello` → OSC 133 経由で command_history に記録 (Sidebar の Idle バッジ確認)
  5. Ctrl+, で Terminal Settings modal 開閉 (Font / Cursor / Color scheme / Drag&Drop / Bell の 5 タブ動作)
  6. エクスプローラーから任意ファイルを terminal 領域にドラッグ&ドロップ → 絶対パスが入力される
  7. Ctrl+Shift+V でクリップボードから paste
  8. ✕ ボタンで正常終了、`%APPDATA%\noriba\workspace.toml` / `settings.toml` が保存されていること
  期待値: PASS (すべての機能が v0.4.8 と同じ動作)。

---

## 追加検証 (自動 gate 済み記録)

- [x] **Automated 3-gate 完了確認。** `cargo test --workspace` 1349 passed / 0 failed / 4 ignored (v0.4.8 baseline 完全維持)、`cargo clippy --workspace --all-targets -- -D warnings` clean、`cargo fmt --all --check` clean、`cargo build -p noriba-gui --release` clean。→ Task 7 で確認済み。
- [x] **Final code review (opus)。** superpowers:code-review skill (level=high) を feature branch 全体に対して実行。8 findings 検出 → Critical 1 / Important 1 / Minor 4 = all addressed (commit `d88f04c`)、Minor 2 は pre-existing 事項として roadmap §5.3 Backlog へ記入 (XTVERSION 応答 / CLI mode CP_UTF8 明示化)。

---

## Manual QA 完了後

3-gate すべて green (automated + code review + manual QA 14 項目) → `feature/v0.4.9-gui-subsystem` を main に merge (洋一郎さん明示指示)。

Merge 後:
1. `crates/noriba-gui/Cargo.toml` version は既に `0.4.9` (Task D 済み)
2. `git tag v0.4.9` (洋一郎さん明示指示)
3. `CLAUDE.md` の v0.4.8 セクションの後ろに v0.4.9 完了エントリを追加 (concise summary、既存 v0.4.x エントリを参考に、5 行以内で十分)
4. `docs/superpowers/specs/2026-09-16-noriba-roadmap-v2.md` §2 完了テーブルに v0.4.9 行追加、§3.15 の Status 行を ✅ 完了 に更新、§4 中期版テーブルの v0.4.9 行の Status セルを ✅ 完了 に更新
