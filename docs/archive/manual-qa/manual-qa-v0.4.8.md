# noriba v0.4.8 手動QAチェックリスト

**対象バージョン:** v0.4.8 (Crash Diagnostics)
**レビュー担当:** ___________
**実施日:** YYYY-MM-DD
**ビルド:** commit `_______`

前提条件:
- Windows 10 22H2 または Windows 11。
- リリースビルド推奨: `cargo build --release -p noriba-gui`
- `%APPDATA%\noriba\crash-reports\` を最初にクリアしておくと rotation テストが分かりやすい (`Remove-Item $env:APPDATA\noriba\crash-reports\* -Force -ErrorAction SilentlyContinue`)
- `%APPDATA%\noriba\settings.toml` はオプションで削除し、フレッシュな default 状態でスタートするのも可 (privacy default `false` の検証が明確になる)

## 機能テスト (10項目)

- [PASS] **QA-1 `--panic-test` → JSON + dmp ペア生成。** `cargo run --release -p noriba-gui -- --panic-test`。MessageBoxW ダイアログが表示され、本文末尾に「A crash report has been saved to: `%APPDATA%\noriba\crash-reports\crash-*.json`」の行が含まれること。OK クリックでプロセス終了。Explorer で `%APPDATA%\noriba\crash-reports\` を開くと `crash-{ISO8601}.json` と `crash-{ISO8601}.dmp` のペアが生成されていること。JSON を任意のエディタで開き、`"trigger": { "kind": "rust_panic", "message": "Manual QA panic test triggered by --panic-test flag", ... }` を確認、`state_snapshot` は `null` (opt-in default false)。`.dmp` を hex viewer で開くと先頭 4 バイトが `MDMP` (77 44 4D 50) であること。期待値: PASS。
- [PASS] **QA-2 `--seh-test` → JSON + dmp 生成 (SEH kind)。** `cargo run --release -p noriba-gui -- --seh-test`。MessageBoxW は表示されない (SEH filter 経路)。プロセスは即座に終了する。`crash-reports/` に新しい `crash-{ISO8601}.json` と `.dmp` ペアが生成されていること。JSON の `"trigger": { "kind": "seh_exception", "exception_code": 3221225477, "exception_name": "EXCEPTION_ACCESS_VIOLATION", "fault_address": 0, "instruction_pointer": ..., "backtrace": [] }` を確認 (exception_code は 0xC0000005 = 3221225477 の decimal 表現)。`.dmp` の magic bytes が `MDMP` であること。期待値: PASS。
  - **2026-09-24 post-QA hotfix**: 初回 QA でプロセスが終了せず通常起動する現象を検出。root cause は `*(std::ptr::null_mut::<u32>()) = 42;` が Rust release build で UB として LLVM optimizer に eliminate されていたこと (dead code)。fix: `std::ptr::write_volatile(std::ptr::null_mut::<u32>(), 42u32)` に置換 (write_volatile は intrinsic なので optimizer が絶対に削除しない → 確実に AV 発火 → SEH filter catch)。再検証: JSON に `"kind": "seh_exception"` / `"exception_code": 3221225477` / `"exception_name": "EXCEPTION_ACCESS_VIOLATION"` / `.dmp` 生成 / `state_snapshot: null` all confirmed。commit: post-QA hotfix。
- [PASS] **QA-3 opt-in 有効 → state snapshot が含まれる。** `%APPDATA%\noriba\settings.toml` を編集し、`[crash_diagnostics]` セクションに `include_pty_output = true` および `include_action_history = true` を追加。noriba を再起動し (`cargo run --release -p noriba-gui`)、PowerShell 7 のターミナルで `Get-ChildItem $HOME` を実行 (何行か出力させる)、いくつかの操作 (プロジェクト切替 / モーダル開閉 / 文字入力) を行う。その後 `cargo run --release -p noriba-gui -- --panic-test` (別プロセスとして) 実行してクラッシュ。生成された JSON の `state_snapshot` が `null` でないこと。`state_snapshot.pty_output_tails` に最新セッションの `Get-ChildItem` の出力行が含まれていること。`state_snapshot.action_history` に KeyDown / Click / ModalOpen などの操作ログが含まれていること。**注意事項**: opt-in の有効化は spawn 時のみ反映されるため (Review Focus item 5)、settings 変更後は既存セッションを close/spawn し直す必要あり。期待値: PASS。
- [PASS] **QA-4 opt-in default (false) → state snapshot が null。** `%APPDATA%\noriba\settings.toml` から `[crash_diagnostics]` セクションを削除 (または `include_pty_output = false` / `include_action_history = false` に戻す)。noriba を再起動し `cargo run --release -p noriba-gui -- --panic-test`。生成された JSON の `state_snapshot` が `null` であること (privacy default 検証)。期待値: PASS。
- [PASS] **QA-5 `--crash-reports` リスト表示。** `cargo run --release -p noriba-gui -- --crash-reports`。GUI は起動せず、stdout にレポート一覧が日時降順で表示されること。各行に `<timestamp>  <RustPanic|SEH>:  <summary 60 chars>  [+dmp <size>MB]` または `[no dmp]` が含まれていること。末尾に `<N> reports (max retention: 20). Use --detail <filename> for full contents.` が表示されること。期待値: PASS。
- [PASS] **QA-6 `--crash-reports --detail <filename>` 詳細表示。** QA-5 で表示された最新レポートのファイル名 (拡張子 `.json` 付きでも無しでも可) を指定: `cargo run --release -p noriba-gui -- --crash-reports --detail crash-{ISO8601}`。GUI は起動せず、stdout に JSON pretty print が表示されること。schema_version / timestamp / noriba_version=0.4.8 / rust_toolchain / trigger / system_env / state_snapshot (null or populated) / minidump_filename が含まれること。期待値: PASS。
- [PASS] **QA-7 起動時トースト — 前回クラッシュ検知 → CTA。** QA-1 または QA-2 でクラッシュを発生させた後、noriba を通常起動 (`cargo run --release -p noriba-gui`)。起動直後、右下に amber 系の warning toast「⚠ Previous session crashed」が表示され、本文に summary (「Manual QA panic test...」等) が含まれること。`[Open reports folder]` をクリック → Explorer で `%APPDATA%\noriba\crash-reports\` が開くこと。トーストが自動的に dismiss されること。もう一度クラッシュを発生させて起動すると再度トーストが表示されること (`last_launch.txt` のタイムスタンプ更新が effect)。期待値: PASS。
- [PASS] **QA-8 rotation — 21 件目書き出しで最古ペア削除。** `%APPDATA%\noriba\crash-reports\` をクリアしてから `cargo run --release -p noriba-gui -- --panic-test` を **21 回** 繰り返す (PowerShell one-liner: `1..21 | ForEach-Object { & "target\release\noriba.exe" --panic-test 2>$null; Start-Sleep -Milliseconds 100 }` — MessageBoxW は消せないので手動 OK クリック x 21 回)。実行後、`Get-ChildItem $env:APPDATA\noriba\crash-reports\*.json | Measure-Object` でファイル数が 20 に丸められていること。同様に `.dmp` も 20 個 (ペア片方欠損 dmp 生成失敗を除く)。最古の (最初に作った) 1 ペアが削除されていること。期待値: PASS。
- [PASS] **QA-9 minidump 失敗経路 — dbghelp.dll 非在時の JSON 継続。** 通常 `dbghelp.dll` は Windows System32 に存在し常に見つかるため、この項目は「意図的失敗」の再現が難しい。代替検証: JSON の `minidump_filename` フィールドが常に populate されていることを QA-1 / QA-2 の結果で確認。dbghelp.dll を退避してテストする場合は Administrator PowerShell で `Rename-Item C:\Windows\System32\dbghelp.dll dbghelp.dll.bak` (テスト後必ず戻す!) → `--panic-test` 実行 → JSON の `minidump_filename` が `null`、`.dmp` ファイルが生成されていないこと。**警告**: dbghelp.dll は他の Windows プロセスも使用するため、リネームは Windows 起動中は失敗する可能性大 (ファイルロック)。実運用では skip 可 (SKIP と記録)。期待値: PASS (either verified or SKIP)。
- [PASS] **QA-10 v0.4.2 SessionCrash + v0.4.8 StartupCrash 共存。** QA-1 でクラッシュ発生 → 通常起動 → StartupCrash トーストが表示された状態で、いずれかのターミナルを意図的に強制終了 (`Get-Process | Where-Object { $_.MainWindowTitle -like "*bash*" } | Stop-Process` 等、対象 PID を目視確認して kill) して v0.4.2 SessionCrash toast も表示させる。右下スタックに両方のトースト variant が混在表示されること (最大 3 件枠共有)。StartupCrash の `[Open reports folder]` / `[✕]` と SessionCrash の `[Reconnect]` / `[Delete]` / `[✕]` それぞれ独立して動作すること。期待値: PASS。

## 追加検証 (推奨)

- [ ] **Automated 3-gate 完了確認。** `cargo test --workspace` 全 pass (baseline 1,239+ 件 + 追加 ~40 件)、`cargo clippy --workspace --all-targets -- -D warnings` clean、`cargo fmt --all --check` clean。→ Task 25 controller run で確認済み。
- [ ] **Final code review (opus)。** ブランチ全体を opus モデルでレビュー、Critical / Important all addressed。→ workflow の final review dispatch で確認。

## Manual QA 完了後

3-gate すべて green (automated + code review + manual QA) → `feature/v0.4.8-crash-diagnostics` を main に merge (洋一郎さん明示指示)。

Merge 後:
1. `crates/noriba-gui/Cargo.toml` version は既に `0.4.8` (Task 23 済み)
2. `git tag v0.4.8` (洋一郎さん明示指示)
3. `CLAUDE.md` の v0.4.7 セクションの後ろに v0.4.8 完了エントリを追加 (concise summary、既存 v0.4.x エントリを参考に)
4. `docs/superpowers/specs/2026-09-16-noriba-roadmap-v2.md` §2 完了テーブルに v0.4.8 行追加、§3.14 完了マーク
