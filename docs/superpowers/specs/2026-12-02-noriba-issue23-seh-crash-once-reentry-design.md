# 設計仕様書: Windows SEH フィルタの CRASH_ONCE 同一スレッド再入デッドロック修正

- **Issue**: [#23: Windows: an SEH exception on a thread already inside CRASH_ONCE deadlocks](https://github.com/tablyrocks/noriba/issues/23)
- **ステータス**: 無人承認 (noriba-bugfix-autopilot、2026-12-02)
- **日付**: 2026-12-02
- **対象エリア**: `area:crash`, `os:windows`
- **ブランチ**: `fix/23-seh-crash-once-reentry`

## 1. 不具合と原因

### 再現手順
1. `crates/noriba-gui/tests/crash_seh_windows.rs` の子プロセスで、`include_action_history: true`・`generate_minidump: false` を設定し、`StateSnapshotSource::snapshot` 内でヌルポインタへの volatile 書き込み（`EXCEPTION_ACCESS_VIOLATION`）を発生させるソースを `state_hook::register` で登録する。
2. `install_panic_hook_early()` と `seh_handler::install_seh_handler()` の両方をインストールして `panic!` を起こす。
3. panic hook が `CRASH_IN_PROGRESS` を獲得して `CRASH_ONCE.call_once` に入り、`writer::write_crash_report` から `state_hook::try_snapshot` を呼び出した瞬間に同一スレッドでアクセス違反が発生する。
4. Windows が同一スレッド上で `seh_filter` を呼び出し、`seh_filter` が無条件に `CRASH_ONCE.call_once` を呼ぶため、子プロセスは終了せずにデッドロックする。

### 根本原因
- `crates/noriba-gui/src/crash/seh_handler.rs` の `seh_filter`（30〜31 行目）が `super::mark_crash_in_progress()` を呼んだ後、現在のスレッドがすでに `CRASH_ONCE` の実行中かどうかを確認せずに `super::panic_hook::CRASH_ONCE.call_once(...)` を無条件に呼び出している。
- `std::sync::Once::call_once` は非再入であり、すでに `call_once` クロージャを実行中の同一スレッドから再度呼ばれると自分自身の完了を永久に待ち続けてデッドロックする。

## 2. ゴールと非ゴール

### ゴール
- すでに `CRASH_ONCE` 内を実行しているスレッドで SEH 例外が発生した場合、`seh_filter` が `CRASH_ONCE.call_once` に再入せず即座に `EXCEPTION_EXECUTE_HANDLER` を返してプロセスを終了させること。
- 通常の単一クラッシュ（SEH 単独、panic 単独）および別スレッドで同時に SEH 例外が起きた場合のレポート出力完了待ち動作を壊さないこと。

### 非ゴール
- インプロセス minidump 生成のハング対策（#22）。
- クラッシュレポートのフォーマット、ダイアログ文言、UI 表示の変更。
- macOS のシグナルハンドラやクラッシュ処理の変更。

## 3. 直し方

### 採用する修正
- `crates/noriba-gui/src/crash/panic_hook.rs` に、`const { Cell::new(false) }` を使ったスレッドローカル再入ガード `IN_CRASH_ONCE` と RAII ガード `CrashOnceGuard`、および共通ヘルパー `pub(super) fn run_in_crash_once(once: &Once, write: impl FnOnce())` を追加する。
- `run_in_crash_once` は `IN_CRASH_ONCE.get()` が `true` なら何もせず即座にリターンし、`false` なら `once.call_once(|| { let _guard = CrashOnceGuard::enter(); write(); })` を実行する。
- `panic_hook::write_report_once` は `claimed` が `true` のときに `run_in_crash_once(once, write)` を呼ぶようにし、`seh_handler::seh_filter` も直接 `CRASH_ONCE.call_once` を呼ぶ代わりに `super::panic_hook::run_in_crash_once(&super::panic_hook::CRASH_ONCE, || { ... })` を呼ぶ。
- `const { Cell::new(false) }` は Windows MSVC でロックやヒープ確保を伴わないネイティブ COFF TLS に配置されるため、SEH フィルタ内からも安全に参照できる。

### 検討して捨てた直し方
- **`seh_filter` で `claim_crash_in_progress()` を使い、失敗時に `CRASH_ONCE` を飛ばす案**: 同一スレッド再入は防げるが、スレッド A が `CRASH_ONCE` 内でレポートを書き込んでいる最中に別のスレッド B が SEH 例外を起こした場合、スレッド B が `CRASH_ONCE` の完了を待たずに即座に `EXCEPTION_EXECUTE_HANDLER` を返してプロセスを終了させ、スレッド A のレポート書き込みを途中で断ち切ってしまう。また、スレッド A が `claim_crash_in_progress()` 後に `CRASH_ONCE` へ入る前に SEH 例外を起こすとレポートが 0 件になる。スレッドローカルガードならこれらを避けつつ同一スレッド再入デッドロックを確実に解消できる。

## 4. セキュリティ影響度判定
`Security Review: Not Required`

根拠: Issue #23 に `security` ラベルはなく、変更対象は Windows のクラッシュハンドラ（`crates/noriba-gui/src/crash/panic_hook.rs`、`seh_handler.rs`）のみであり、`.agents/rules/process.md` の Security Review Focus 対象サブシステム（PTY、viewer IPC、messaging、links、terminal IPC、browser）に該当しない。外部入力の解析や権限境界にも触れない。

## 5. 検証
- **修正前に失敗するテスト**: `noriba-gui[test:crash_seh_windows]::seh_exception_inside_panic_crash_once_terminates_without_deadlock`
  - 実行コマンド: `cargo test -p noriba-gui --test crash_seh_windows -- seh_exception_inside_panic_crash_once_terminates_without_deadlock`
  - 修正前の失敗出力:
    ```text
    thread 'seh_exception_inside_panic_crash_once_terminates_without_deadlock' panicked at crates\noriba-gui\tests\crash_seh_windows.rs:172:13:
    crash_seh_reentry_from_panic_child_entry: child deadlocked and did not exit within 10s
    ```
- **追加するテスト**:
  - `noriba-gui[test:crash_seh_windows]::seh_exception_inside_panic_crash_once_terminates_without_deadlock`（子プロセスで panic hook 内 `CRASH_ONCE` 実行中に SEH アクセス違反を起こし、デッドロックせず `EXCEPTION_ACCESS_VIOLATION` で終了することを検証）
  - `noriba-gui[lib]::crash::panic_hook::tests::run_in_crash_once_skips_same_thread_reentry_without_deadlock`（`run_in_crash_once` の同一スレッド再入がデッドロックせずスキップされ、正常終了後にガードが解除されることを検証）
- **QA マニフェストの行**: `docs/qa/crash-diagnostics.toml` に `CRASH-018`（`introduced = "v0.11.1"`, `os = ["windows"]`, `kind = "auto"`）を追加。
- **この機械で検証できない OS**: macOS（ただし `cargo check-mac` でクロスコンパイル検証し、ピア検証が可能であれば Phase 5 で `mac` ピアが全テストを実行する）。

## 6. 無人で下した判断
| 判断 | 理由 | 間違っていた場合の影響 |
|---|---|---|
| `seh_filter` で `claim_crash_in_progress()` に切り替えるのではなく、`CRASH_ONCE` にスレッドローカル再入ガード（`run_in_crash_once`）を導入する | 同一スレッド再入（panic→SEH / SEH→SEH）のデッドロックを確実に防ぎつつ、別スレッドで同時に SEH 例外が起きた際に実行中のレポート書き込み完了を待てるため | もし別スレッドの SEH でもハング中のレポート書き込みを待たず即終了させたい場合は #22 の領域であり、後から `claim_crash_in_progress()` へ容易に切り替えられる |
