# noriba 開発ロードマップ v2 (2026-09-16 再構成)

> **2026-10-18: このファイルは凍結した。今後は更新しない。** 既知の不具合・機能追加・性能改善は [GitHub Issues](https://github.com/tablyrocks/noriba/issues)、完了の記録は `docs/history.md`、長期の構想は `docs/vision.md`。§4 の v0.5.11+ と §5.3 の行の `→ #N` は移行先の Issue。

**Status:** 承認済み (洋一郎さん LGTM 2026-09-16; 2026-09-17 に 5 度追記あり; 2026-09-18 キャレット表示改善を新 v0.3.7 に昇格、Session crash recovery を v0.4.1 へ後倒し; 2026-09-19 v0.4.0 ターミナル設定 UI 完了に伴う進捗反映; 2026-09-19 洋一郎さん指示によりサイドバーのアクティブプロジェクト自動展開を新 v0.4.1 に設定、Session crash recovery を v0.4.2 へ後倒し; 2026-09-19 v0.4.2 Session crash recovery 完了に伴う進捗反映; 2026-09-19 洋一郎さん指示によりターミナル名表示ルール＆カレントディレクトリ名連動を新 v0.4.3 に追加; 2026-09-19 洋一郎さん指示によりベル対応を新 v0.4.4 に追加; 2026-09-19 洋一郎さん指示により長大ファイル分割リファクタリングを新 v0.4.5 に追加; 2026-09-19 洋一郎さん指示によりシェル統合 (OSC 133) によるセッション状態検知・完了通知を新 v0.4.6 に追加; 2026-09-19 洋一郎さん指示により省電力・バッテリー最適化を新 v0.4.7 に追加; 2026-09-20 v0.4.3 ターミナル名表示ルール＆カレントディレクトリ名連動完了に伴う進捗反映; 2026-09-21 v0.4.4 ベル対応完了に伴う進捗反映; 2026-09-21 (2nd pass) v0.4.5 コードベースリファクタリング完了に伴う進捗反映; 2026-09-22 洋一郎さん指示により v0.5.0 [コマンドパレット / 履歴検索 / ブロック単位履歴] を §4 中期版から §5.2 Backlog へ降格; 2026-09-22 (2nd pass) v0.4.6 シェル統合 (OSC 133) 完了に伴う進捗反映; 2026-09-23 v0.4.7 省電力・バッテリー最適化完了に伴う進捗反映; 2026-09-23 洋一郎さん指示によりクラッシュ診断情報収集 (Crash Diagnostics) を新 v0.4.8 に追加; 2026-09-24 洋一郎さん指示によりターミナル追加ボタンの統合 (現行 3 shell pill [PS5/PS7/WSL] を単一 "+" ボタン + ShellPickerModal 起動に統合) を新 v0.4.9 に追加; 2026-09-25 v0.4.8 クラッシュ診断情報収集完了に伴う進捗反映; 2026-09-25 (2nd pass) 洋一郎さん指示により Windows GUI subsystem 化 (crate install した noriba.exe 実行時の余分なコンソールウィンドウ抑止) を新 v0.4.9 に追加、既存 v0.4.9 [ターミナル追加ボタンの統合] を v0.4.10 へ後倒し; 2026-09-25 (3rd pass) v0.4.9 Windows GUI subsystem 化完了に伴う進捗反映; 2026-09-25 (4th pass) 洋一郎さん指示によりキーボードショートカット体系の再設計 (mnemonic 統一) を新 v0.4.10 に追加、既存 v0.4.10 [ターミナル追加ボタン統合] を v0.4.11 へ後倒し、patch runway v0.4.11/v0.4.12 → v0.4.12/v0.4.13 shift、rebase 時に重複していた §3.16 (v0.4.10 unified shell launch と v0.5.0-mac.0) を §3.17 / §3.18 に整理; 2026-09-25 (5th pass) v0.4.10 キーボードショートカット体系再設計完了に伴う進捗反映; 2026-09-26 v0.4.11 ターミナル追加ボタン統合完了に伴う進捗反映 + stale 箇所整理 [§2 v0.4.11 行追加 / §3.19 baseline 更新 / §8 次アクション刷新]; 2026-10-02 (5th pass) v0.4.19 モーダルダイアログの OS モーダルウィンドウ化の実装に伴う進捗反映; 2026-10-03 v0.4.19 全体レビューの修正 wave を反映し、Gate 1 / Gate 3 前のため「完了」を「実装済み・QA 待ち」に訂正; 2026-10-04 v0.4.19 の Gate 1 / Gate 3 通過に伴い完了を反映; 2026-10-04 (3rd pass) 洋一郎さん指示により macOS のモーダルの OS ウィンドウ化を新 v0.4.20 に設定、重複起動抑止を v0.4.21、入力待ちの可視化を v0.4.22 へ後倒し; 2026-10-05 v0.4.20 macOS のモーダルのシート化の実装に伴う進捗反映 (Gate 1 / Gate 3 待ち); 2026-10-05 (2nd pass) v0.4.20 の Gate 1 / Gate 3 通過に伴い完了を反映; 2026-10-05 (4th pass) v0.4.21 の Gate 1 / Gate 2 / Gate 3 通過に伴い完了を反映; 2026-10-05 (6th pass) v0.4.22 の Gate 1 / Gate 2 通過に伴い完了を反映; 2026-10-06 (4th pass) 洋一郎さん指示により Windows のメニューバーと About ダイアログの改善を新 v0.4.24 に追加; 2026-10-06 (6th pass) v0.4.24 の Gate 1 / Gate 2 通過に伴い完了を反映; 2026-10-06 v0.5.0-mac.6 ローカルでの .app 化完了に伴う進捗反映; 2026-10-08 v0.5.0 ファイルビューアの Gate 1 / Gate 2 通過と tag `v0.5.0` に伴い完了を反映; 2026-10-08 (3rd pass) 洋一郎さん指示によりサイドバーの折りたたみを新 v0.5.1 に追加; 2026-10-08 (5th pass) v0.5.1 サイドバーの折りたたみの Gate 1 / Gate 2 通過と tag `v0.5.1` に伴い完了を反映; 2026-10-09 v0.5.2 OS 通知の Gate 1 / Gate 2 通過と tag `v0.5.2` に伴い完了を反映; 2026-10-10 v0.5.3 アプリテーマの Gate 1 / Gate 2 通過と tag `v0.5.3` に伴い完了を反映)
**作成日:** 2026-09-16
**Author:** 洋一郎さん (方針提示) + Claude Code (draft)

**Revision history:**
- 2026-09-16: 初版承認
- 2026-09-17: v0.3.3 完了に伴う進捗反映 + 洋一郎さん指示による 2 機能追加 (Window geometry persist を新 v0.3.6 に挿入、既存 v0.3.6 = P4 hardening を v0.3.7 へ後倒し、v0.4.0 主軸を「ターミナル設定 UI (Font + Theme + Cursor)」に確定、Backlog "dark theme" を Theme プリセット選択として v0.4.0 に統合)
- 2026-09-17 (2nd pass): v0.3.4 と v0.3.6 を swap — Window geometry (小、独立、実運用即恩恵) を先行 v0.3.4 に、Keyboard shortcut inventory (中規模、shortcut 定着の学習コスト後回し可能) を v0.3.6 に。依存関係は独立 (Window geometry: v0.3.1 persist / Shortcuts: v0.3.3 modal、どちらも既に完了) のため swap 副作用なし
- 2026-09-17 (3rd pass): v0.3.5 と v0.3.6 を swap — Keyboard shortcut inventory (日常操作の生産性向上に直結) を先行 v0.3.5 に、Session crash recovery (異常系 UX) を v0.3.6 に。依存関係は独立 (どちらも完了済みの v0.3.3 modal 基盤に依存) のため swap 副作用なし
- 2026-09-17 (4th pass): 外部ファイルドラッグ＆ドロップ機能 (ウィンドウ外からの D&D でメインターミナルへ絶対パス入力) を新 v0.3.5 として挿入。既存 v0.3.5〜v0.3.7 を 1 つずつ後倒し (v0.3.6: ショートカット, v0.3.7: crash recovery, v0.3.8: P4 backlog)
- 2026-09-17 (5th pass): 洋一郎さん指示により「macOS 対応」を Backlog (§5.4) に追加
- 2026-09-18: 洋一郎さん指示により「マルチバイト文字上のボックスキャレット幅連動」をロードマップに追加 (v0.3.8 残 P4 backlog 消化、または v0.4.0 カーソル設定/表示改善スコープとして整理)
- 2026-09-18 (2nd pass): 洋一郎さん指示により Session crash recovery (旧 v0.3.7) を v0.4.1 (中期マイルストーン) へ後倒し。新 v0.3.7 として「キャレット表示改善 (全角/マルチバイト文字上のボックス・下線キャレット幅連動)」を昇格・直近着手に設定
- 2026-09-19: v0.4.0 (ターミナル設定 UI: Font 検索/ホイール/ドラッグ, Font size, Cursor style/blink, 11 color schemes リストUI + 16色パレット/ミニターミナルプレビュー, WSL D&D path translation, live update & settings.toml 永続化, Ctrl+, & ⚙ icon) 完了に伴う進捗反映
- 2026-09-19 (2nd pass): v0.4.1 (サイドバーのアクティブプロジェクト自動展開: 切替時先頭移動＋所属ターミナル展開, 手動折りたたみ維持, 他展開維持, Chevron / 行ヒットターゲット分離, 5 項目 manual QA all pass) 完了に伴う進捗反映
- 2026-09-19 (3rd pass): v0.4.2 (Session crash recovery / notification UX: PTY 異常終了検知, `DEAD` バッジ, ToastNotification [Reconnect/Delete/Dismiss], バッファ保持＋再接続 pathway, バックグラウンド通知, スタック表示, 7 項目 manual QA all pass) 完了に伴う進捗反映
- 2026-09-19 (4th pass): 洋一郎さん指示により「ターミナル名表示ルールのドキュメント化＆カレントディレクトリ名連動」を新 v0.4.3 として追加。直近着手予定 §3.9 に設定
- 2026-09-19 (5th pass): 洋一郎さん指示により「ベル対応 (Visual & Audio Bell)」を新 v0.4.4 として追加。直近着手予定 §3.10 に設定
- 2026-09-19 (6th pass): 洋一郎さん指示により「コードベースリファクタリング (長大ファイルのモジュール分割・関心の分離)」を新 v0.4.5 として追加。直近着手予定 §3.11 に設定
- 2026-09-19 (7th pass): 洋一郎さん指示により「シェル統合 (OSC 133) によるセッション状態検知と UI 可視化 / コマンド完了通知」を新 v0.4.6 として追加。直近着手予定 §3.12 に設定
- 2026-09-19 (8th pass): 洋一郎さん指示により「省電力・バッテリー最適化 (Power & Battery Optimization)」を新 v0.4.7 として追加。直近着手予定 §3.13 に設定
- 2026-09-20: v0.4.3 (ターミナル名表示ルール＆カレントディレクトリ名連動: `display_dir_name` 純粋関数 + Windows/POSIX/UNC edge case, event-driven Last-Change-Wins 調停, `Session::last_synced_title` gate による固定タイトル抑制, `TerminalSpec::plant` spawn 時 cwd plant, `shell_display_name` exhaustive-match fallback, `TerminalSpec::display_name` centralized helper で 4 UI 穴 [Sidebar/PreviewCard/name_pill/Toast] 閉塞, restore-path spec.name repair, `is_pathlike_title` heuristic による shell auto-emit exe path 抑制。QA 補正: `Terminal::take_title_update` 消費型イベント通知, シェルプロンプト連動による ConPTY タイトル重複排除の解消。全 automated + code review + 16 項目 manual QA 3-gate pass) 完了に伴う進捗反映
- 2026-09-21: v0.4.4 (ベル対応 [Visual & Audio Bell]: `BellStyle` enum [All / Audible / Visual / Off] & `settings.toml` 永続化, Win32 `MessageBeep(MB_OK)` 音声ビープ, `MainTerminalContainer` 120ms 白オーバーレイ Visual Bell, `FlashWindowEx` タスクバー点滅, `AppState::unread_bells` 未読管理, `IconName::Bell` [`\u{e7f4}`] Material Symbols アイコン, Sidebar / PreviewCard アンバーベルバッジ & middle-elision 20px 減算マージン, Terminal Settings modal 540×520 2カラム横並び [Drag & Drop / Bell Notification] マウス循環 & キーボード `←`/`→`/`1..4` 制御, noriba-gallery primitives/widgets/modals 実装。全 automated + 9 項目 manual QA 整備) 完了に伴う進捗反映
- 2026-09-21 (2nd pass): v0.4.5 (コードベースリファクタリング [長大ファイルのモジュール分割・関心の分離]: 6 段階の順次モジュール分割 — `noriba-terminal/src/terminal.rs` [4,377 行] → `terminal/{mod,types,width,ops,vt/{csi,osc},tests/*}`、`noriba-gui/src/widget_tree/draw.rs` [2,039 行] → `draw/{mod,helpers,sidebar,preview,main_terminal,project_header,toast,modal,terminal_settings,tests}`、`noriba-gui/src/state/modal.rs` [1,252 行] → `modal/{mod,project_crud,confirm,shell_picker,tests}`、`noriba-gallery/src/viewer/modal_sections.rs` [1,171 行] → `modal_sections/{mod,project_crud,terminal_settings,confirm,shell_picker,tests}`、`noriba-gui/src/window.rs` [1,524 行] → `platform/{mod,windows/{mod,wnd_proc,input,timer,geometry,tests}}` + 30 行 shim、`noriba-gui/src/app.rs` [3,678 行] → `app/{mod,types,lifecycle,sync,input/{keyboard,mouse,dnd},modal_ops,terminal_ops,render,tests/*}`。`platform/` OS 抽象化レイヤ新設・Win32 API 経由呼び出しを `Window::{invalidate,post_wake_message,get_client_rect,cancel_ime_composition,notify_ime_position,read_clipboard,write_clipboard,get_window_placement,post_quit_message}` メソッドへ全カプセル化。1,000 行超ファイル 0 件・全 `pub use` 経路互換維持・全 automated (`cargo test --workspace` / clippy `-D warnings` / fmt) baseline pass count 維持・全 8 項目 manual QA all pass) 完了に伴う進捗反映
- 2026-09-22: 洋一郎さん指示により v0.5.0 (コマンドパレット / 履歴検索 / ブロック単位履歴) を §4 中期版テーブルから §5.2 UI 依存機能 Backlog へ降格。復活条件を「モックアップ discovery 完了 **かつ** 洋一郎さんの明示 GO」に明確化。v0.4.6 (OSC 133) 内の「v0.5.0 ブロック単位履歴への布石データ構造」記述は Backlog 群への布石として保持。v0.4.7 の次期バージョン番号 (v0.5.0) は未定枠として維持し、洋一郎さんが別スコープを充てるまで空けておく
- 2026-09-22 (2nd pass): v0.4.6 (シェル統合 [OSC 133 FTCS]: `noriba-terminal` の OSC 133 A/B/C/D/E パースによる `SessionStatus::{Unknown, Idle, Running, Finished}` 検知、`crates/noriba-gui/src/shell_integration/{powershell.ps1, wsl.sh}` 外部化シェルスクリプト [`include_str!` 埋め込み]、Session 単位 `command_history: VecDeque<CommandRecord>` 100件キャップリングバッファ、`AppState::{unread_failures, completion_toasts}` 通知パイプライン [最大3件スタック、v0.4.2 crash toast と共存、5秒以上 かつ 非アクティブ/バックグラウンド条件でトリガー、バックグラウンド時のみタスクバー点滅]、`Spinner` primitive / `IconName::Failed` / `TerminalBadges` [Sidebar 右→左 DEAD→Failed→Bell→Spinner] / PreviewCard ヘッダーバッジ＋Running/Finished オーバーレイ / MainTerminal ヘッダーステータスラベル、1秒 tick invalidate による経過秒数表示、`SettingsState.shell_integration.enabled` [default true] / `notification.long_command_threshold_secs` [default 5] / `--no-shell-integration` CLI AND 合成。28項目 manual QA [12機能 + 3性能 (v0.4.5 baseline比較) + 12 WSL rcfile flow + 1 toast dismiss UX] all pass、性能閾値テスト3件 [parser <5ms/1000イベント (2026-09-23 threshold loosening 後)、sync <5ms/100セッション、リングバッファ境界] 追加、`cargo test --workspace` 1239件 pass、clippy `-D warnings` clean、fmt clean) 完了に伴う進捗反映
- 2026-09-23: v0.4.7 (省電力・バッテリー最適化 [Power & Battery Optimization]: `AppState.window_state: WindowState { focused, minimized, power_source }` を Win32 イベント [`WM_ACTIVATE` / `WM_SIZE(SIZE_MINIMIZED/RESTORED)` / `WM_POWERBROADCAST(PBT_APMPOWERSTATUSCHANGE)`] からキャッシュ、`BLINK_TICK_WAKE` condvar による cursor blink スレッドの park/wake (5条件 composite predicate: `cursor_blinking && focused && !minimized && modal_stack.is_empty() && active_terminal.is_some()`)、`App::render` の Phase A [pump/sync/reap/notification、常時実行] / Gate 1 [`minimized` バイパス] / Phase B [GPU パイプライン] 分離により OSC 133 完了 toast・crash toast・taskbar flash・dead session 検知は最小化中も継続、`Window::invalidate_body_rect(rect_dip, dpi)` + D2D `PushAxisAlignedClip`/`PopAxisAlignedClip` ブラケットによる cursor blink 時の MainTerminal `body_rect` 部分描画 (`walk_and_draw` エラーパス Pop 保証)、`spinner_tick_interval_ms` による DC + non-foreground 時の 66ms→500ms defer (default on、`[power] battery_defer_background_ticks` opt-out 可、`PowerSource::Unknown` は 66ms fallback で safe)、`CursorStyle::Block` の非focus時 hollow 矩形描画 (Windows Terminal / iTerm2 派、`Underscore`/`Bar` は不変)、`Win32_System_Power` Cargo feature を noriba-gui に追加 [pin `=0.62.2` 維持]、`refresh_blink_tick_awake` 5 wiring sites [push_modal/pop_modal/spawn_terminal/close_terminal/commit_terminal_settings]、`RenderSurface::present_count` テストカウンタ、AppState-level 8 tests + 5 geometry tests + 4 integration tests + 3 hollow cursor tests + 3 transition tests、`cargo test --workspace` all pass、clippy `-D warnings` clean、fmt clean、opus final review = Ready to merge [Critical 0 / Important 0]) 完了に伴う進捗反映
- 2026-09-23: 洋一郎さん指示によりクラッシュ診断情報収集 (Crash Diagnostics) を新 v0.4.8 として追加。直近着手予定 §3.14 に設定
- 2026-09-24: 洋一郎さん指示によりターミナル追加ボタンの統合 (現行 ProjectHeaderBar の 3 shell pill [PS5/PS7/WSL] を Material Symbols `add` の単一 "+" ボタンに置換し、クリックで v0.3.6 導入済み ShellPickerModal を起動する UX 一元化) を新 v0.4.9 として追加。直近着手予定 §3.15 に設定。キーボード `Ctrl+Shift+T` 経路とマウス経路の UX 二重化解消および Backlog §5.4 macOS 対応時の shell リスト分岐 hook 準備を副次目的とする
- 2026-09-25 (2nd pass): 洋一郎さん指示により Windows GUI subsystem 化 (crate install した `noriba.exe` を Explorer / PowerShell から実行した際に別コンソールウィンドウがおまけで開く問題の抑止: Rust バイナリのデフォルト `console` subsystem を `windows` subsystem に切り替え、`AttachConsole(ATTACH_PARENT_PROCESS)` で PowerShell 起動時の CLI 3モード [`--help` / `--version` / `--crash-reports [--detail]`] の stdout 出力を親コンソールに担保) を新 v0.4.9 として追加。§3.15 に設定。既存 v0.4.9 (ターミナル追加ボタンの統合) を v0.4.10 へ後倒し (§3.16)、§4 中期版テーブルも同期
- 2026-09-25 (5th pass): v0.4.10 (キーボードショートカット体系の再設計 [mnemonic 統一]: `crates/noriba-gui/src/shortcut.rs::key_to_shortcut()` の pattern match 書換のみで Alt-only case 完全削除 + Ctrl+Shift case を数字 1..9 / arrow ↑↓ / letter D で拡張、2 大例外 [Ctrl+, / Shift+PgUp/PgDn] は慣習尊重で維持、空間 mnemonic [横=terminal / 縦=project]、Delete key 正規化 [Ctrl+Shift+Delete → Ctrl+Shift+D で project N/R/D 三位一体]、副次効果として Alt 修飾を PTY に完全開放 [bash/zsh/PSReadLine の readline バインド Alt+B/F/D/./Backspace/U/L/T が使えるように]、macOS 対応 [v0.5.0-mac.4] 時の Cmd 主体 shortcut mirror hook 準備 [Ctrl+Shift+X → Cmd+X の 1:1 対応]。SDD [subagent-driven-development] 経由で 3 tasks + 1 fix round [Task 3 plan defect: integration tests `shortcut_integration.rs` が旧 Alt bindings を hardcode、controller-side ruling で修復] + 1 final-review fix wave [opus 3 Minor: module doc v0.3.6→v0.4.10 note + enum banner "Alt-modified"→"Ctrl+Shift-modified" + 冗長 test 削除]、洋一郎さん ruling 3 件 [Task 3 plan defect / Task 6 cargo install skip → release binary 直接 QA / Task 7 fix-pre-merge] を progress ledger に記録、`cargo test --workspace` 1357 passed / 0 failed / 4 ignored [v0.4.9 baseline 1349 + 8 net]、clippy `-D warnings` clean、fmt clean、release build clean、opus final whole-branch review all findings addressed、20 項目 manual QA [8 categories: 新 mapping / 既存 Ctrl+Shift non-regression / 2 大例外 non-regression / bash+zsh+PS7 Alt PTY passthrough / 旧 shortcut 廃止確認 / Modal focus trap non-regression / IME 変換中干渉なし / doc 反映確認] all pass) 完了に伴う進捗反映
- 2026-09-25 (4th pass): 洋一郎さん指示によりキーボードショートカット体系の再設計 (mnemonic 統一 = 全 shortcut を Ctrl+Shift 修飾に集約、2 大例外 [Ctrl+, / Shift+PgUp/PgDn] は慣習尊重で維持、空間 mnemonic [横=terminal / 縦=project]、Delete key 正規化 Ctrl+Shift+D、副次効果として Alt PTY 完全開放で shell の Alt+B/F/D/. が使えるように) を新 v0.4.10 として追加。§3.16 に設定。既存 v0.4.10 (ターミナル追加ボタン統合) を v0.4.11 へ後倒し (§3.17)、patch runway v0.4.11/v0.4.12 → v0.4.12/v0.4.13 shift。副次的に v0.4.9 rebase 時に生じた §3.16 重複 (v0.4.10 unified shell launch と v0.5.0-mac.0) を清算し §3.17 (v0.4.11) と §3.18 (v0.5.0-mac.0)、§3.19 (v0.5.0-mac.1) にリナンバー
- 2026-09-25 (3rd pass): v0.4.9 (Windows GUI subsystem 化 [別コンソールウィンドウ抑止]: `#![windows_subsystem = "windows"]` + `AttachConsole(ATTACH_PARENT_PROCESS)` [Pattern B, tracing init 後配置で `tracing::debug!` 経由の失敗診断可能]、`Win32_System_Console` feature 追加 [`windows =0.62.2` pin 維持]、opus code review Critical fix: CLI branch の `print!`/`println!`/`eprintln!` を `write!`/`writeln! + .ok()` パターンに置換 [main.rs 3 + crash/cli.rs 6 = 9 sites、Explorer 経由 shortcut `noriba.exe --help` / drag-drop-file → NULL stdio → Rust std `_print` panic の regression 回避]、Roadmap §5.3 に Backlog 2 件追加 [Finding 4 XTVERSION 応答が noriba-terminal v0.0.1 のまま / Finding 8 CLI mode 出力の CP_UTF8 明示化、いずれも pre-existing]、実装本体 15 行 + Cargo.toml 2 行の極小 diff、`cargo test --workspace` 1349 passed / 0 failed / 4 ignored [v0.4.8 baseline 完全維持]、clippy `-D warnings` clean、fmt clean、release build clean、opus final review all findings addressed、16 項目 manual QA [14 機能 + 2 regression coverage QA-10b Windows shortcut / QA-10c Explorer drag-drop-file panic 抑止] all pass) 完了に伴う進捗反映
- 2026-09-25: v0.4.8 (クラッシュ診断情報収集 [Crash Diagnostics]: panic hook + SEH filter 共通 `CrashWriter` による JSON レポート + minidump 自動保存 [`%APPDATA%\noriba\crash-reports\`], two-phase config swap [`install_panic_hook_early` → `apply_settings` → `install_seh_handler`], `std::sync::Once` 共有で 1 crash → 1 report 保証, privacy first opt-in default [`include_pty_output`/`include_action_history = false` — OSS 公開想定], `ActionHistoryRing` 100件 [AtomicBool fast path] + `Session.output_tail` 50行 + `AppSharedState`/`StateSnapshotSource` trait [Arc<Weak<dyn>> で App の Send 制約非汚染], `ActionKind::KeyDown` 仮想キーコードのみ [Unicode scalar 絶対不含], `ToastItem` enum 化 [`SessionCrash` + `StartupCrash` variants, v0.4.2 wire-up 完全継承], 起動時 `last_launch.txt` timestamp diff で前回クラッシュ検出 → v0.4.2 toast パイプライン再利用, `noriba --crash-reports [--detail <name>]` CLI 閲覧, retention 20件 pure fn rotation, `SystemEnv` 収集 [RtlGetVersion/GlobalMemoryStatusEx/K32GetProcessMemoryInfo/DXGI/EnumDisplayMonitors LPARAM-based/GetDpiForSystem], `build.rs` `RUSTC_VERSION` 埋め込み, windows-rs 0.62.2 API 対応 [`HANDLE(*mut c_void)`, `Option<*const T>` on MiniDumpWriteDump, 8 features 追加, pin `=0.62.2` 維持], `WidgetId`/`WidgetAction` Copy 除去 + 15+ 箇所 clone 化, 新規 crate 依存追加なし [`chrono`/`dirs` 禁止 — Howard Hinnant `civil_from_days` で自前 ISO8601 formatter], SDD subagent-driven 25 tasks + 3 fix rounds [Task 1 日本語コメント / Task 11 unnecessary unsafe impl / Task 19 split trailing '\n' artifact], opus final whole-branch review all findings addressed [I1/I2/M1/M2 fix + post-QA hotfix `write_volatile` for `--seh-test`], `cargo test --workspace` 1349 passed / 0 failed [baseline 1239 + 110 新規], clippy `-D warnings` clean, fmt clean, 10項目 manual QA all pass) 完了に伴う進捗反映
- 2026-09-25 (2nd pass): 洋一郎さん指示により macOS 対応を Backlog §5.4 から §4 中期版へ昇格。バージョニングは **suffix 並走 (案B)** を採用し `v0.5.0-mac.1` 〜 `v0.5.0-mac.6` の **6 フェーズ** (Foundation & 抽象化 / PoC / GUI コア統合 / IME + Cocoa UX / Feature parity + Polish / 配布基盤) で段階的に実施。Windows 側は **macOS 全 phase 完了まで v0.5.0 を release しない (B-i 運用)** とし、macOS 対応期間中は Windows patch bump (v0.4.10 / v0.4.11 / ...) で新機能・改善を吸収する「ゆるい semver」運用を受け入れ (noriba は binary 配布で crate publish しないため実害なし)。全 macOS phase 完了時に **v0.5.0 (Windows + macOS 同時 release)** で cross-platform 初回、**v1.0.0 で cross-platform 統合安定版**を目指す。v0.4.9 (`+` ボタン統合) と v0.5.0-mac.1 (Foundation) は独立 feature branch で並走可能。設計書 [`2026-09-23-noriba-macos-support-design.md`](2026-09-23-noriba-macos-support-design.md) の 4 フェーズ (P1 抽象化 / P2 PoC / P3 GUI 統合 / P4 配布) を尊重しつつ P3 を「GUI コア」「IME + UX」「Feature parity」の 3 段に分割して IME および v0.4.6/4.7/4.8 の macOS port リスクを局所化
- 2026-09-25 (3rd pass): 洋一郎さん指示により、v0.5.0-mac.1 (Foundation & 抽象化) の**前段階**として **v0.5.0-mac.0 (技術検証 PoC / Technology Spike)** を新設し **7 フェーズ構成** (mac.0〜mac.6) に拡張。分割 spike 方式 (**案B**) で各技術要素を独立に検証: spike-01 NSWindow + イベントループ / spike-02 CAMetalLayer + 矩形描画 / spike-03 CoreText グリフ描画 (英数/CJK/絵文字) / spike-04 portable-pty unix backend + zsh 対話 / spike-05 NSTextInputClient + IME (marked text) / spike-06 Metal partial redraw (設計書 Q5 検証) / spike-07 `.app` bundle + `codesign` + `notarize` dry-run。**意思決定ゲート**として位置付け: PoC 結果次第で (a) 設計変更 (アプローチB: wgpu/Skia 採用等) / (b) スコープ縮小 / (c) macOS 対応延期 の分岐可能。既存の v0.5.0-mac.2 (旧 "PoC (Spike)") は意味を revise し「mac.1 で作った `RenderBackend` trait 等の抽象を実際に macOS で動かす **initial integration** (mac.0 の分離 spike を統合ターミナル 1 画面として組み上げる場)」に位置付け直し。spike/macos-tech-poc ブランチで実施、findings は `docs/superpowers/spikes/YYYY-MM-DD-macos-tech-poc-findings.md` に集約。Phase 1 の抽象化設計は PoC の学びを反映してから確定する順序に変更
- 2026-09-25 (4th pass): **v0.5.0-mac.0 完了** — 全 7 spike Pass (5 spike ✅ Pass + 2 spike ⚠️ Pass with concerns [spike-02 FPS visual-only, spike-03 全角 2x 幅 visual-only])、PIVOT trigger 0 件、Runtime fix 3 件 (`f5a11d2` layerClass→setLayer / `02c4e54` kCTForegroundColorAttributeName / `2f113b1` IME callback panic→graceful) は全て "実装中の詳細発見と修正" 範疇。Mini-gate ✅ GO (2026-09-25 approval `ee7dae1`)、Full-gate ✅ GO (2026-09-25 approval `814bc76`)、洋一郎さん sign-off 完了。🎉 **Q5 positive finding**: Metal partial redraw が macOS で動作 (Windows v0.4.7 対称の positive difference、v0.5.0-mac.5 で cursor blink partial redraw に活用予定)。⚠️ **Critical Foundation finding**: NSTextInputClient conform だけでは何も起きない → `keyDown:` override + `-interpretKeyEvents:` forward 必須 (Apple docs 未記載)。Findings/decision/evidence/notes を main へ cherry-pick、spike code は `archive/spike-macos-tech-poc-2026-09-25` tag で保存、release tag `v0.5.0-mac.0` on main。次: v0.5.0-mac.1 (Foundation & 抽象化) brainstorming skill 起動へ
- 2026-09-26: **v0.4.11 完了** (ターミナル追加ボタンの統合 [3 pill → 単一 "+" ボタン + ShellPickerModal 起動]: ProjectHeaderBar の PS5/PS7/WSL 3 pill を単一の Material Symbols add ボタンに置換し、クリックで ShellPickerModal を起動。キーボード Ctrl+Shift+T 経路とマウス経路の UX 二重化を一元化。右端専有幅が大幅削減 [~176px ➔ 52px] されプロジェクト名表示領域が拡大。プラットフォーム別シェル一覧抽象化 Provider `available_picker_shells` 導入。QA 中に洋一郎さんフィードバックを反映してボタンを Filled スタイルに昇格しティールチップでプライマリアフォーダンスを強調。全 automated tests 1357 passed / clippy clean / fmt clean / opus review clean / 11 項目 manual QA all pass)
- 2026-09-26: v0.5.0-mac.1 を mac.1a (周辺基盤 + クロスチェック Gate、spec 2026-09-26-noriba-v0.5.0-mac.1a-foundation-design.md) / mac.1b (RenderBackend・TextLayoutEngine・FontLoader 抽象化) に分割。macOS のシェルは login shell 1 種類に訂正 (Zsh/Bash/Fish 列挙を撤回)。branch は phase 単位 feature/mac-1a-foundation に変更
- 2026-09-26: **v0.5.0-mac.1a 完了** (周辺基盤 & クロスチェック Gate: `cargo check-mac` 新設、noriba-gui のモジュール単位 gate 化 + bin 分割 [`main.rs` dispatcher / `main_windows.rs`]、`NativePty` 共通化、`dirs` 経由 path 解決、font default platform 分岐、macOS login shell 1 種類 [`LoginShell`] + 可用性判定 / fallback、`platform/macos/` 骨組み + objc2 依存。1386 passed / check-mac clean / 14 項目 manual QA all pass)。次は mac.1b brainstorming
- 2026-09-26: **v0.4.12 完了** (crash writer テストの間欠ハング修正: DbgHelp の `MiniDumpWriteDump` はシングルスレッド前提なのに、並列テストスレッドから同時に self-dump してデッドロックしていた。`crash/minidump.rs` の process-wide `DBGHELP_LOCK` で直列化 + 専用 binary の並行回帰テスト `tests/minidump_concurrency.rs` 追加。1387 passed。out-of-process minidump 化は §5.3 Backlog へ)
- 2026-09-27: **v0.5.0-mac.1b 完了** (描画・テキスト抽象化: `RenderBackend`/`Canvas`/`FontLoader` trait への全面移行、68 call sites migrated、Metal/CoreText stub 追加、Windows 側 0 差分ピクセル snapshot gate、1450 passed / check-mac clean / 14 項目 manual QA all pass)。次: v0.5.0-mac.2
- 2026-09-27 (2nd pass): **v0.5.0-mac.2 完了** (Initial Integration: Apple Silicon Mac 実機で `NSWindow`/`CAMetalLayer`/`MetalBackend`/`CoreTextFontLoader`/`portable-pty` Unix backend を統合し、統合ターミナル 1 画面がシェルとリアルタイム対話 [キー入力・DSR/CPR write-back・日本語 IME 完全統合・リサイズ・exit] を達成。3-gate all green、10 項目 manual QA all pass)。次: v0.5.0-mac.3
- 2026-09-28: **v0.5.0-mac.3 完了** (GUI コア統合: 中間見直しレビューで旧 Task 5〜8 の Cocoa ⇔ `App` 接合部を実行不能と判定し Rev.2 re-plan [`3401f6d`, D7〜D21] で仕切り直し。Windows `Runner` から共有 `InputRouter` を抽出し Windows/macOS 双方で使用 (Windows 挙動非破壊、実機検証済み)、実 macOS `Window` サービス群 + `RedrawScheduler` + `TerminalView` への `App` ホスティングでマルチターミナル・マルチプロジェクト GUI コアを macOS で完全動作させた。`cargo check-win` gate 新設。Gate 3 実機 QA で発覚した PTY 背圧欠如・ESC intermediate 未対応・角丸クリップ近似・CoreText フォント列挙スタブの 4 件を mac.3 内で修正 [Task 11c/11d/11e/11f]。3-gate all green [macOS 1309 passed / Windows W-1〜W-4 pass / macOS QA-0〜21 + S-1〜8 all pass]、詳細 §3.22)。次: v0.5.0-mac.4 (Cocoa UX)
- 2026-09-29: 洋一郎さんの実運用報告 (「コマンド実行中に文字選択がすぐ解除され、クリップボードにコピーできない」) を受けて **v0.4.13 (文字選択の保持)** を新設、§3.23 に詳細、§4 の Windows patch 枠を v0.4.14 以降へ shift。root cause は `Terminal::feed` が PTY 出力のチャンクを受け取るたびに無条件で選択を破棄していたこと。macOS 対応 (mac.4 進行中) とは独立の `feature/v0.4.13-selection-persist` で着手し、同日 3-gate all green で完了 (1505 passed、17 項目 manual QA all pass)
- 2026-09-29: **v0.5.0-mac.4 完了** (Cocoa UX + IME 発展: 共有 `InputRouter` の `MOD_*` 語彙に `MOD_CMD` を追加し `shortcut.rs` に OS 選択式 `ShortcutScheme` [Windows `Ctrl+Shift+X` ↔ Mac `Cmd+X` 1:1] を新設、`performKeyEquivalent:` がルーターに先問い合わせすることで束縛済み ⌘ chord の二重発火を防止。Left-Option-as-Meta (`option_as_meta`: Left/Both/Off) で shell readline バインドを PTY に開放しつつ、モーダル表示中は Meta 変換をスキップして AppKit の dead key 合成を優先 (final review finding M4)。`NSMenu` (noriba/Shell/Edit/View/Window) を `shortcut::key_equivalent_for` 由来のキー等価表示で新設し `App::dispatch_menu` 経由でルーターと同一のクリップボード helper を共有。`applicationShouldTerminate:` (`QUIT_CONFIRMED` 未設定なら `NSTerminateCancel` を返し main queue で `App::on_close_request` に再問い合わせ) → ExitApp modal による安全な ⌘Q/Dock Quit/logout 終了を実装、final review fix `close_request_brings_app_forward` (`06ab504`) でバックグラウンド/最小化中の Dock Quit・ログアウト時にアプリを前面化して ExitApp modal を可視化。`~/Library/Application Support/noriba/` への settings.toml/workspace.toml 永続化と `crates/noriba-gui/src/cocoa_geometry.rs` (`CocoaFrame`/`GeometryTracker`) によるウィンドウジオメトリ永続化 (オフスクリーンフォールバックはセンタリング、final review fix `675718b` で初回起動/フォールバック後の再起動でも正しくセンタリング維持)。Finder D&D は Windows の `format_drop_payload` POSIX quoting を再利用 (`DropQuoting`)。macOS はシェルが login shell 1 種類のため `available_picker_shells()` が単一候補を返し ⌘T / "+" ボタンが即座に起動 (ShellPicker モーダルなし)。IME 変換の文節ごと属性装飾 (thin underline + フォーカス文節ハイライト + 文節間ギャップ) を Windows (IMM32 `ImmGetCompositionString` 属性/クローズ offset) と macOS (`NSAttributedString` thick-underline run、フォールバックあり) 双方で共有モデル化。whole-branch review = "With fixes" [Critical 0 / Important 2 / Minor 7] → 1 fix wave (7 commits: `06ab504`/`675718b`/`40b0819`/`c653b8a`/`b8cd634`/`9051738`/`2276b11`) → re-review 全 7 件解消。`NORIBA_REQUIRE_METAL=1 cargo test --workspace` 1509 passed / 0 failed / 0 ignored [mac.3 baseline 1309 + 198 + fix wave 2]、clippy/`cargo check-win`/`cargo check-mac`/fmt clean。macOS 50 項目 manual QA [M-1〜M-50 + M-12a] + Windows manual QA [Task 7 後の中間チェックポイント `7082b37` + 最終 `675718b` の W-2〜W-20、ATOK/MS-IME/Google 日本語入力 IME 含む、pixel snapshot 0 差分] all pass (`docs/manual-qa-v0.5.0-mac.4.md`)。次: v0.5.0-mac.5
- 2026-09-29 (2nd pass): 洋一郎さん指示により **v0.5.0-mac.6 の Developer ID 署名と Apple 公証を v1.0.0 へ見送り**。mac.6 は `.app` バンドル / `Info.plist` / `.icns` / `entitlements.plist` / ad-hoc 署名 (`codesign --sign -`) / build CI に縮小し、Developer ID Application 署名・`notarytool` 公証 + `stapler`・CI の署名/公証ステップ・証明書/App-Specific Password の GitHub Secrets 管理を §4 v1.0.0 行へ移動。v0.5.0 の macOS 版は未公証の ad-hoc 署名で配布 (初回起動時の Gatekeeper 回避手順を配布手順に明記)
- 2026-09-29 (3rd pass): 洋一郎さん指示により **§5.5 AI コーディングエージェント連携 (Claude Code / Codex CLI / Antigravity CLI)** を Backlog に新設し 3 項目を追加 — ① ファイルビューア (ターミナル内でのファイル閲覧・変更の自動反映、ドキュメントを見ながらエージェントに指示) / ② Attention 状態 (OSC 9 / 777 / 99 等による入力待ち検知 + バッジ + ジャンプ) / ③ エージェント間メッセージング。3 項目は個別に spec → plan → 実装、推奨順 ① → ② → ③ (① は v0.5.0-mac.5 との衝突リスク最小、② の GUI 側は mac.5 merge 後、③ は ② が土台)。着手は洋一郎さんの明示 GO 待ち
- 2026-09-30: **v0.5.0-mac.5a 完了** (Feature parity — OS 境界: 旧 mac.5 を 5a [OS 境界] / 5b [描画系] に分割 (洋一郎さん決定 Q1、mac.1a/1b と同じ理屈)。Task 0 で `platform/macos/event_loop.rs` (1,604 行) と `tests.rs` を behaviour-neutral に分割 (§5.3 の mac.4 M7 を消化)。`PtySpec.env` 追加、hook を両 OS 共通の `<data_local_dir>/noriba/shell-integration/` に移設、zsh は `.zshenv` shim (kitty / Ghostty 方式、ユーザー起動順を完全維持、PS1 マーキングは precmd 先頭 + 末尾維持の `_noriba_precmd_mark` + `zle line-init` fallback の 3 段で p10k 等にも耐える)、bash は `--rcfile` + login エミュレート (bash 3.2 互換)、WSL zsh の `~/.zshenv` 漏れを同時修正、OSC 7 percent-encode。IOKit による AC/Battery probe + Low Power Mode を spinner 省電力条件に追加、`NSBeep` / Dock 1 回バウンス / Finder で reports folder、`windowDidChangeScreen:` と画面構成変化時の救出移動。`TriggerKind::Signal` + async-signal-safe signal handler (`PreparedCrashContext`、`CRASH_IN_PROGRESS`、`.ips` は OS に委任) + 実 SystemEnv + 起動時 crash toast + `CFUserNotificationDisplayAlert` + `--native-crash-test`。DEAD toast に signal 名 (`Terminated by signal: Segmentation fault: 11`、Windows 表示不変)。whole-branch review "With fixes" (Critical 0 / Important 1 / Minor 6) → fix wave 1 回 (`98e15e3`, `e567e31`, `0d65e43`, `3d0e8d2`, `884b3c0`) → re-review all addressed。post-QA fix `83acd69` (並行 panic で report が 0 件になる問題) も re-review clean。`NORIBA_REQUIRE_METAL=1 cargo test --workspace` 1655 passed / 0 failed / 0 ignored [mac.4 baseline 1509 + 146]、clippy/`cargo check-win`/`cargo check-mac`/fmt clean。macOS 47 項目 (✅ 38 + ➖ N/A 9) + Windows 17 項目 manual QA all pass (`docs/manual-qa-v0.5.0-mac.5a.md`)。QA 中に判明した既存不具合 (macOS で vim/less/htop/tmux がスクロールしない = VT scroll region 未実装) は v0.4.14 相当の別ブランチ修正へ。次: v0.4.14 (VT scroll region) → v0.5.0-mac.5b
- 2026-09-30 (2nd pass): **v0.4.14 (VT scroll region) 実装完了** (`feature/v0.4.14-vt-scroll-region`。DECSTBM / IND / NEL / RI / SU / SD / IL / DL / ICH / DCH / REP / DECOM / DECAWM / DECSC・DECRC + 明示的な `pending_wrap` (最終列の EL 1 / ED 1 panic 修正) + macOS `TERM=xterm-256color`。macOS 1,773 passed / 0 failed / 1 ignored、whole-branch review fix wave 済み。BCE と RIS は §5.3。Windows ホストでのテスト・pixel snapshot と手動 QA は 3rd pass で完了)
- 2026-09-30 (3rd pass): **v0.4.14 手動 QA all pass、完了** (macOS M-1..M-18 = 18/18、Windows W-1..W-8 = 8/8 (Windows ホストの `cargo test --workspace` / clippy `-D warnings` green、pixel snapshot 0 差分を含む)、QA は HEAD `b130adb` で実施、[`docs/manual-qa-v0.4.14.md`](../../manual-qa-v0.4.14.md))。§4 / §8 を完了に更新し、次の実装フェーズは v0.5.0-mac.5b (`app/lifecycle.rs` / `state/shell_choice.rs` の behaviour-neutral 分割を先に実施)
- 2026-09-30 (4th pass): 洋一郎さんの要望により **v0.4.15 (マウスだけでコピー / ペースト)** を新設し §3.26 に詳細を追加 — ドラッグで選択したら自動でクリップボードへコピー、ターミナル上の右クリックで貼り付け。どちらも初期値は有効で、Terminal Settings モーダルで ON / OFF を切り替えられる (`settings.toml` の `[clipboard]` 節)。コード確認で右ボタンは両 OS ともまだ受け取っていないことが分かったので、スコープに右ボタンの受け取りを含めた。§4 に v0.4.15 行を追加し Windows patch 枠を v0.4.16 以降へ shift、§8 を更新
- 2026-09-30 (5th pass): **v0.5.0-mac.5b 完了** (main へ merge 時に v0.4.15 の §3.26 と衝突したため mac.5b の節を §3.27 に付け替え) (描画系 Polish: `state/shell_choice/` と `app/lifecycle/` の behaviour-neutral 分割、フレーム統計 `NORIBA_FRAME_STATS=1`、Metal 解析的 shadow、Metal 部分フレーム [前フレーム texture 保持 + blit + `LoadAction::Load`]、`DirtyRegion` と cursor blink のカーソルセル部分描画 (Windows は全面のまま)、遮蔽ウィンドウのレンダリングスキップ。SF Mono は Menlo 維持、`CAMetalDisplayLink` / Apple Silicon 最適化は §5.3 へ。`NORIBA_REQUIRE_METAL=1 cargo test --workspace` 1833 passed / 0 failed / 1 ignored、fmt / clippy / check-win / check-mac clean。手動 QA (macOS M-1..M-14 / M-16..M-19、Windows W-1..W-5) は 洋一郎さん が実施し all pass、M-15 と省電力の測定 S1..S5 は見送り。QA で見つかった既存不具合 (正常終了したターミナルに Reconnect / Delete の toast が残る) は `aaaef56` で修正 ([`docs/manual-qa-v0.5.0-mac.5b.md`](../../manual-qa-v0.5.0-mac.5b.md))。§3.27 新設、§4 / §5.3 / §8 更新)
- 2026-09-30 (6th pass): **v0.4.15 (マウスだけでコピー / ペースト) 手動 QA all pass、完了** (`feature/v0.4.15-mouse-clipboard`。Windows ホストの `cargo test --workspace` 1,886 passed / 0 failed / 6 ignored、Mac 実機の自動ゲート pass、macOS M-1..M-17 = 17/17、Windows W-1..W-18 = 18/18、[`docs/manual-qa-v0.4.15.md`](../../manual-qa-v0.4.15.md))。§3.26 / §4 / §8 を完了に更新し、whole-branch review で見つかった既存の問題 3 件 (構造的な widget の左クリックがマウスアプリに届く / 短いウィンドウで Terminal Settings の Clipboard 行がフッターと重なる / 左ボタンの release を取りこぼすと右クリックが次の左クリックまで効かない) を §5.3 に追加
- 2026-10-01: **v0.4.16 (QA-1: QA 自動化の基盤) / v0.4.17 (QA-2: Windows OS イベント合成) の完了と v0.4.18 (QA-3: macOS OS イベント合成 + Metal snapshot) の着手を反映** — §4 の 3 行 (完了 2 行に tag `v0.4.16` / `v0.4.17` を記載、v0.4.16 の項目数を最終レビュー修正後の値 [178 項目、手動 55] に訂正、v0.4.18 は macOS ホストで着手) と §8 次アクションを更新し、patch 枠の参照を v0.4.19 以降に直した
- 2026-10-02: **v0.4.18 (QA-3: macOS OS イベント合成 + Metal snapshot) の完了を反映** — §4 の v0.4.18 行を完了 (tag `v0.4.18`) に更新、§5.3 に v0.4.18 の持ち越し (gallery `widgets-t3` の空タイル、最終レビューの Minor) を追加、§8 次アクションを更新
- 2026-10-02 (2nd pass): **§5.5 ① ファイルビューアの決定事項を追記** (洋一郎さんとの検討) — 表示対象 (Markdown / コードのシンタックスハイライト / PDF)、自前の `Canvas` 描画 (WebView はモーダルが下に隠れるため不採用)、最初から PDFium (`pdfium-render` + `pdfium-binaries` の V8 なし版)、PDF 注釈のユースケース (エージェントが注釈を書き込み、noriba が自動反映) と要件 A〜D、落とし穴 (Windows のファイルロック / 書き込み途中のファイル / 見た目データのない注釈)、未決の論点 (プロセス内か別プロセスか / 配布方法 / スレッド設計)、spike の確認項目 5 つ。着手は引き続き明示 GO 待ち
- 2026-10-02 (3rd pass): **洋一郎さん指示により §5.5 ② 入力待ちの可視化 (Attention 状態) を v0.4.19 に昇格** — §3.28 を新設 (想定スコープ、決定 = 対象は許可待ち + 次の指示待ち、既存コードの調査結果、OSC 9 の 2 つの意味、エージェントごとの通知方法は未確認、未決の論点)、§4 に v0.4.19 行を追加して patch 枠を v0.4.20 以降へ shift、§5.5 ② に昇格を注記、§8 に次アクションを追加。brainstorming は質問 1 まで進めて中断
- 2026-10-02 (4th pass): **洋一郎さん指示により「モーダルダイアログの OS モーダルウィンドウ化 (Native Modal Window)」を新 v0.4.19 として追加し直近着手に設定、既存 v0.4.19 (入力待ちの可視化 / Attention 状態、OSC 9 / 777 / 99) を v0.4.20 へ後倒し** — 将来的な WebView2 / WKWebView 等の外部ネイティブコンポーネント配置時の Airspace 問題 (Direct2D / Metal によるウィンドウ内インライン描画モーダルが WebView の背面に隠れる問題) を解消するための先行基盤整備。§3.28 を新設、既存 §3.28 (Attention 状態) を §3.29 へリナンバー、§4 中期版テーブルの v0.4.19 / v0.4.20 行を更新、patch 枠を v0.4.21 以降へ shift、§8 次アクションを更新
- 2026-10-02 (5th pass): **v0.4.19 (モーダルダイアログの OS モーダルウィンドウ化) 実装** — Win32 `ModalWindow`、DWM ダークモード、モダリティガード、メッセージルーティング、Direct2D 描画、`App` 結合、QA マニフェスト `modal-window.toml` (当時の記述。2026-10-03 に訂正、下記)
- 2026-10-03 (2nd pass): **洋一郎さん指示により「ターミナルのタイトルが変わるたびに `workspace.toml` を書き直す」を §5.3 Backlog に追加** — v0.4.19 の QA で QAT-004 (テストが本物のファイルを触らない) を確かめた際、使用中の noriba が `workspace.toml` を数秒おきに書き直していると判明。原因は OSC 0/2 のタイトル変更 → `TerminalSpec.name` 更新 → `mark_dirty()` (500 ms debounce の保存)
- 2026-10-03: **v0.4.19 全体レビュー (コード / テスト / ドキュメント / QA) の修正 wave を反映し、ステータスを「実装済み・QA 待ち」に訂正** (2026-10-02 の「完了」は Gate 1 / Gate 3 の前だった)。修正: 閉じる順番 (オーナーを有効にしてから破棄)、モーダルの入力を main の `wnd_proc` → `InputRouter` に通す (IME / サロゲートペア / スクロールバー / ホイール / hover が main と同じになる)、ネイティブウィンドウの生成・破棄をハンドラ呼び出しの外へ遅延、生成失敗時のインライン表示へのフォールバック、モーダルの DPI 変更、macOS のスクリムを元に戻す、テスト用ウィンドウが前面を奪わない、など (spec Rev.2 §8)。§3.28 / §4 / §5.3 / §8 を更新
- 2026-10-04: **洋一郎さん指示により「メインウィンドウの重複起動抑止 (Single Instance)」を新 v0.4.20 として追加、既存 v0.4.20 (入力待ちの可視化 / Attention 状態) を v0.4.21 へ後倒し** — 誤操作や外部呼び出しによる重複プロセス起動を防止し既存ウィンドウを最前面化。ドッグフーディング版 (`~/.cargo/bin`) と開発ビルド (`cargo run`) の平和な共存のため、実行ファイルパスのハッシュに基づくロック境界 (Windows: Named Mutex / macOS: flock ロックファイル) を採用し、重複検出時はメッセージを出さずサイレントに exit 0 して既存ウィンドウをアクティブ化する。§3.29 を新設、既存 §3.29 (Attention 状態) を §3.30 へリナンバー、§4 中期版テーブルの v0.4.20 / v0.4.21 行を更新、patch 枠を v0.4.22 以降へ shift、§5.5 ② の参照先更新、§8 次アクションを更新
- 2026-10-04 (2nd pass): **v0.4.19 (モーダルダイアログの OS モーダルウィンドウ化) の完了を反映** — macOS の `qa run --record v0.4.19` (`8f93cc8`、11/11 ゲート、2,146 / 0 / 2) で Gate 1 が両 OS そろい、`qa merge` / `qa status` を `--allow-mixed` で実行 (Windows の記録 `a35ddea` との差は roadmap の 2 行だけ、洋一郎さん判断)、手動 21 行すべて OK で Gate 3 も通過。§3.28 / §4 / §8 を更新 (main の v0.4.20 Single Instance 追加とマージ)
- 2026-10-04 (3rd pass): **洋一郎さん指示により「macOS のモーダルダイアログの OS ウィンドウ化 (Native Modal Window for macOS)」を新 v0.4.20 として追加し次に着手、既存 v0.4.20 (重複起動抑止 / Single Instance) を v0.4.21、既存 v0.4.21 (入力待ちの可視化 / Attention 状態) を v0.4.22 へ後倒し** — 洋一郎さん「v0.4.19 で行ったことを macOS 向けにもやらないといけません。これはもう次のバージョンでやってしまいたいです」。§5.3 Backlog の「macOS のモーダルを別ウィンドウ (NSPanel / シート) にする」を昇格。§3.29 を新設 (v0.4.19 から引き継ぐもの、未決の論点 = シートか `NSPanel` か、Metal の描画先、`MacHost` → `InputRouter` への入力の受け渡し、AppKit 呼び出しでの再入、`RedrawScheduler`、メニューと終了、`MacHarness` でのテスト、Retina / ディスプレイ移動)、既存 §3.29 (Single Instance) を §3.30、§3.30 (Attention 状態) を §3.31 へリナンバー、§4 中期版テーブルに v0.4.20 行を追加して v0.4.21 / v0.4.22 行を更新、patch 枠を v0.4.23 以降へ shift、§5.3 の該当行に昇格を注記、§5.5 ② と §8 次アクションを更新
- 2026-10-05: **v0.4.20 (macOS のモーダルダイアログの OS ウィンドウ化) 実装、Gate 1 / Gate 3 待ち** — macOS のモーダル (New / Rename / Delete Project, Close Terminal, Exit App, Terminal Settings) をメインウィンドウに付くシート (`beginSheet:completionHandler:`、`NSWindowStyleMaskTitled`) にした。`App` の宣言 (`ModalSurfaceSpec`) を `platform/macos/modal.rs` のシートホストがメインキューの 1 ターンで適用 (`apply_sheets`) し、シートごとの `ModalView` (`CAMetalLayer` + `RedrawScheduler`) と、メインの `CoreTextFontLoader` を共有する `MetalBackend::new_with_fonts` で描く。入力は `ModalView` で解釈せずメインの `TerminalView` の経路 (`InputRouter`) に渡す。メインと自分のシートの間の key の移動はフォーカスの変化にしない。宣言と差分の判定は OS 共通の `modal_surface.rs` に移した (Windows は挙動を変えない)。spike (Task 0) の結果を spec §10 に記録。シートを開く時間はハーネスで中央値約 310 ms (ほぼ `beginSheet:` の中、Metal の生成は約 1.4 ms) のため Metal の共有は昇格しない。シートが中身なしで出てくる可能性は手動 QA の行 (MODAL-046) で確かめる。QA: `modal-window.toml` に MODAL-021..048 (自動 18 行、手動 9 行、計測 1 行)、MODAL-016 を「両 OS のインラインのフォールバック」に書き直し、`macos-events.toml` に MEV-017..025。macOS の `cargo test --workspace` は 2,190 passed / 0 failed / 3 ignored (v0.4.19 時点 2,146 / 0 / 2)。§3.29 / §4 / §8 を更新
- 2026-10-05 (2nd pass): **v0.4.20 (macOS のモーダルダイアログの OS ウィンドウ化) の完了を反映** — Gate 1 は両 OS ともタグ `v0.4.20` のコミット `b79ff63` で記録 (macOS 11/11 ゲート、2,193 / 0、Windows 11/11 ゲート、2,196 / 0 / 6、pixel 差分なし)。同じコミットのため `--allow-mixed` は不要。`qa merge` / `qa status v0.4.20` で手動 39 行 (Windows 14、macOS 25、計測の MODAL-048 / RENDER-010 を含む) すべて OK、Gate 3 も通過。§3.29 / §4 / §8 を更新
- 2026-10-05 (3rd pass): **v0.4.21 (メインウィンドウの重複起動抑止 / Single Instance) 実装、Gate 1 (macOS) / Gate 2 / Gate 3 待ち** — 実行ファイルパスのハッシュに基づく同期境界 (Windows: Named Mutex / macOS: flock ロックファイル) で多重起動を防ぎ、既存ウィンドウを最前面化。Windows の `qa run --record v0.4.21` は 11/11 ゲート (`a814600`、2,200 / 0)。v0.4.20 の完了後に main をブランチへマージし、先行していた「完了」表記とバージョン 0.4.21 への更新を取り消した (リリースは main へのマージ後)。§3.30 / §4 / §8 を更新
- 2026-10-05 (4th pass): **v0.4.21 (メインウィンドウの重複起動抑止 / Single Instance) の完了を反映** — Gate 2 の再レビューは "With fixes" (Windows で START-010 のテストの紐付け漏れなどを修正、Mac 側で macOS のロックファイルを launchd のユーザー一時ディレクトリ `confstr(_CS_DARWIN_USER_TEMP_DIR)` に移す修正 `ce8f644`)。Gate 1 は両 OS とも `ce8f644` で 11/11 ゲート (Windows 2,209 / 0 / 6、macOS 2,206 / 0)、`--allow-mixed` は不要。Gate 3 は `qa status v0.4.21` exit 0 (手動 32 行すべて OK、START-011 は両 OS)。main へマージ (`7bb4bff`) → バージョンを 0.4.21 に更新 (`5faf0b7`) → tag `v0.4.21`。§3.30 / §4 / §8 を更新
- 2026-10-05 (5th pass): **洋一郎さん指示により手動 QA を完了の条件から外した** — 完了 = Gate 1 (両 OS の `qa run --record` と `qa merge` / `qa status` の自動判定) + Gate 2 (ブランチ全体のレビュー)。ユーザーが洋一郎さんだけのため、日々のドッグフーディングで見つける (v0.4.22 の Esc / Alt の回帰はそうして見つかり、v0.4.10 の手動 QA は壊れていた Alt キーを PASS と記録していた)。manifest の `manual` 行は自動化できていない範囲の一覧として残し、必要なときだけ `--with-manual` で確認する。普段使いで通らない経路は自動テストで押さえる。他のユーザーが増えたら見直す。xtask の `qa merge` / `qa status` は既定で自動判定だけになった (QAT-013、v0.4.22 で実装)
- 2026-10-05 (6th pass): **v0.4.22 (囲み文字の 1 セル描画 + Windows のキー入力の修正) の完了を反映** — 手動 QA を外した新しい基準 (Gate 1 + Gate 2) で初めての完了。Gate 1 は macOS `577a7b9` / Windows `906441f` (差は記録ファイルだけ) で各 11/11 ゲート、`qa merge` / `qa status v0.4.22` exit 0。Gate 2 はブランチ全体のレビュー "With fixes" → 修正、Mac 側の Metal のテスト (RENDER-021) と方針変更の追加レビューもコードの不具合なし。方針変更 (`caf44f1`) と文書の修正 (`1c03678`) は記録のあとに入った (macOS の 2 回目の記録を避ける洋一郎さんの判断、テストは Windows のゲートで pass)。main へマージ (`1982d1d`) → バージョンを 0.4.22 に更新 (`709f41b`) → tag `v0.4.22`。§3.31 / §4 / §8 を更新
- 2026-10-05 (7th pass): **v0.4.23 (入力待ちの可視化) の brainstorming を再開し、途中で中断** — 調査 (ConPTY の透過テスト + エージェントごとの出力、[`docs/superpowers/spikes/2026-10-05-agent-attention-signals-findings.md`](../spikes/2026-10-05-agent-attention-signals-findings.md))、検知方式 (案 A: タイトル判定 + 通知 OSC + DECSET 1004)、知らせ方、バッジの消え方、移動のショートカット、UI (全バッジをカラー絵文字 ✋ / 🔄 / 🔊 / 🔺 / 👻 に、入力待ちの行を Amber で強調)、設計セクション 1 (検知) まで決定。§3.32 に決定と「再開時の手順」を記録、§4 の v0.4.23 行と §8 次アクションを更新
- 2026-10-06: **v0.4.23 の brainstorming を完了し、spec を作成** — 設計セクション 2 (UI と通知の組み込み) と 3 (テストとリスク) を承認。実行中のバッジは 🔄 ではなく ⏳ (洋一郎さんの希望)、BEL が原因の入力待ちでは 🔊 を付けない、移動キーは `Ctrl+Shift+J` / `⌘J` で確定。spec [`2026-10-06-noriba-v0.4.23-attention-design.md`](2026-10-06-noriba-v0.4.23-attention-design.md)。§3.32 / §4 / §8 を更新
- 2026-10-06 (2nd pass): **v0.4.23 (入力待ちの可視化) の実装を完了 (Gate 待ち)** — OSC 9 / 777 / 99 と DECSET 1004、`noriba_gui::attention` (分類 / tracker / ジャンプ)、Phase A `run_notification_syncs`、フォーカス報告、絵文字バッジ、`Ctrl+Shift+J` / `⌘J`、QA 行 ATTN-001〜011 を実装。Antigravity CLI (agy 1.2.17) を実測: 既定ではタイトルを出さず、`notifications: true` のときだけ `OSC 9` ("Antigravity CLI is ready for input") を出す。承認プロンプトは何も出さないので検知できない (spec §7 R11)。§3.32 / §4 / §8 を更新
- 2026-10-06 (3rd pass): **v0.4.23 (入力待ちの可視化) の完了を反映** — Gate 1 は Windows `da67131` (11/11 ゲート、2,320 passed / 0 failed / 7 ignored、QA 項目 120 pass) と macOS `a253d01` (差は記録ファイルだけ) で、`qa merge` / `qa status v0.4.23` は自動判定の問題 0 件。Gate 2 はブランチ全体のレビュー "With fixes" (Important 2: タイトルが原因の待ちが OSC 133 D なしでは消えない、amber の線が角丸からはみ出す) → 修正 1 回 (入力で待ちが消えるルールを「今のタイトルがまだ待ちを示していなければ消える」に統一ほか) → 範囲を絞った再レビューで全項目対応済み。R2 (Windows のネイティブ Codex にフォーカス通知が届くか) は洋一郎さんの実機確認で解消 (✋ と BEL を確認)。main へマージ (`0ba81a9`) → バージョンを 0.4.23 に更新 (`5fc84d7`) → tag `v0.4.23`。§3.32 / §4 / §8 を更新
- 2026-10-06 (4th pass): **洋一郎さん指示により「Windows のメニューバー + About ダイアログの改善」を新 v0.4.24 (§3.33) として追加** — patch 枠を v0.4.25 以降へ shift。§4 / §8 を更新。brainstorming はこれから
- 2026-10-06 (5th pass): **v0.4.24 (Windows のメニューバー + About ダイアログ) の実装を完了 (Gate 待ち)** — HMENU のメニューバー (File / Edit / View / Help、マウス専用)、両 OS の自前 About モーダル、QA 行 WEV-013〜017 / MODAL-051〜052。ダークなメニューバーと Cargo.toml の repository のずれを §5.3 に追加
- 2026-10-06 (6th pass): **v0.4.24 (Windows のメニューバー + About ダイアログ) の完了を反映** — Gate 1 は Windows `c03ad69` (11/11 ゲート、2,346 passed / 0 failed / 7 ignored、QA 項目 126 pass) と macOS `8122e12` (11/11 ゲート、2,317 passed / 0 failed / 3 ignored。差は記録ファイルだけ) で、`qa merge` / `qa status v0.4.24` は自動判定の問題 0 件。Gate 2 はブランチ全体のレビュー "With fixes" (Important 1: `git gc` で refs がまとめられた後のコミットで `build.rs` が再実行されず、About の commit が古くなる → `logs/HEAD` も見張る) → 修正 1 回 → 範囲を絞った再レビューで全項目対応済み。新しい pixel の場面 `modal-about` / `modal-window-about` は両 OS で bless 済み (既存の場面は差分 0)。main へマージ → バージョンを 0.4.24 に更新 → tag `v0.4.24`。§3.33 / §4 / §8 を更新
- 2026-10-06 (7th pass): **洋一郎さん指示により v0.5.0 をファイルビューア (§5.5 ①) に再定義** — 機能追加は minor を上げる方針から、ファイルビューアを v0.5.0 とし、最初の両 OS 同時公開も兼ねる (旧定義「mac.6 完了時の初回同時リリース」を置き換え。`v0.5.0-mac.6` は名前を変えずに macOS 側で進行中、v0.5.0 のタグは mac.6 の merge 後に打つ)。範囲は **WebView の土台 + Markdown だけ** (コードのハイライト / PDF / 画像 / Quote コピーは v0.5.x)。方式は 2026-10-04 のブレストの合意 (WebView2 のビジュアル方式 / WKWebView、[`2026-10-01-noriba-file-viewer-discussion.md`](2026-10-01-noriba-file-viewer-discussion.md)) で、§5.5 ① の「自前 Canvas + PDFium」(2026-10-02) は古い決定になった。**macOS の WKWebView spike ([`../spikes/2026-10-06-wkwebview-file-viewer-spike-plan.md`](../spikes/2026-10-06-wkwebview-file-viewer-spike-plan.md)) の結果が出るまで設計は止める。** Windows の残課題 (終了処理 / DPI) は同日の spike ([`../spikes/2026-10-06-webview2-exit-dpi-spike.md`](../spikes/2026-10-06-webview2-exit-dpi-spike.md)) で確かめた: DPI は追従する。WebView2 の COM オブジェクトを `main` を抜ける前に手放さないと、終了のたびにクラッシュレポートが残る (`Close()` してから手放せば起きない)。§4 / §5.5 ① / §8 を更新
- 2026-10-07: **v0.5.0 ② Windows の WebView2 完了** (feature/v0.5.0-file-viewer: ビジュアル方式の WebView2 ホスト、PageSync によるページへの送り込み、画像リソース、マウス / キー / フォーカス、トーストの DComp オーバーレイ、終了処理 [`shutdown_viewers`]、Runtime 不在・クラッシュの表示。QA は `docs/qa/viewer.toml` VIEW-022..035、VIEW-034 のメモリ測定は手動で後日)。**v0.5.0 の Gate 1 (両 OS の `qa run --record`) と Gate 2 (ブランチ全体のレビュー) は ③ macOS の WKWebView の後**
- 2026-10-07 (2nd pass): **v0.5.0 ③ macOS の WKWebView 完了** (feature/v0.5.0-viewer-macos: `ContainerView` の中に下から `TerminalView` / WKWebView (`NoribaPageView`) / トーストの `OverlayView`、`noriba-viewer://app/` の scheme handler、PageSync によるページへの送り込み、⌘ キーの判定は `ContainerView` で 1 回だけ、ページのフォーカスは first responder に従う、⌘ を離したときの flagsChanged のローカルモニター、WebContent の終了時の再読み込みと Windows と共通の `viewer::crash` の規則、`applicationWillTerminate:` でのページの解放、`.app` への `noriba-cli` の同梱 [先に CLI を署名、エンタイトルメントなし]。QA は `docs/qa/viewer.toml` の VIEW-022..028 / 032 / 035 に macOS のテストを足し、VIEW-036..042 を新設、`docs/qa/macos-events.toml` MEV-027..038、`docs/qa/app-bundle.toml` BUNDLE-015 / 016。macOS の pixel のベースラインを bless した: GUI の `viewer` / `viewer-badge` を追加 (既存 22 枚は差分 0)、ギャラリーの widgets-t2 / t3 は ① で widgets ページの最後に足した ViewerContainer の節 (e8b7d6c、ea77523 で最後へ移動) の分だけ変わる。これで §5.3 の「widgets-t3 が空の padding タイル」は macOS では中身のあるタイルになった)。**次は `feature/v0.5.0-file-viewer` への取り込み (洋一郎さんの指示待ち) と v0.5.0 の Gate 1 (両 OS の `qa run --record v0.5.0`) / Gate 2 (ブランチ全体のレビュー)**
- 2026-10-08: **v0.5.0 の Gate 2 完了とバージョン 0.5.0** — ③ を `feature/v0.5.0-file-viewer` に取り込み、ブランチ全体のレビュー (With fixes、Critical 0 / Important 4) → 修正 1 回 → 再レビューで All addressed。`noriba-gui` / `noriba-viewer` を 0.5.0 に上げた。次は両 OS の Gate 1。
- 2026-10-08 (2nd pass): **v0.5.0 (ファイルビューア) の完了を反映** — Gate 1 は Windows `644b0f0` (11/11 ゲート、2,630 passed / 0 failed / 10 ignored) と macOS `6ecc1ef` (11/11 ゲート、2,608 passed / 0 failed / 5 ignored、Gate 2 の修正の上で記録し直し `d69252c`) で、`qa status v0.5.0` は自動判定の問題 0 件。main へマージ (`141209b`) → tag `v0.5.0`。あわせて tag `v0.5.0-mac.6` (`52bd4b4`) も作成済みであることを反映。§3.34 / §4 / §5.5 ① / §8 を更新
- 2026-10-08 (3rd pass): **洋一郎さん指示により「サイドバーを折りたたむ」を新 v0.5.1 (§3.35) として追加** — ファイルビューアでメインターミナルが狭くなるので、作業中はサイドバーを「文字 1 文字分」の幅までたためるようにする。ファイルビューアの拡張 (v0.5.x) は v0.5.2 以降。§3.35 / §4 / §8 を更新。brainstorming はこれから
- 2026-10-08 (4th pass): **v0.5.1 (サイドバーを折りたたむ) の実装完了を反映** — たたんだ列 (`SidebarRail`、48 DIP)、`Ctrl+Shift+B` / `⌘B` / `«` `»` / View > Toggle Sidebar、`workspace.toml` の `sidebar_collapsed`、`Sidebar::MIN_WIDTH_PX` 200 -> 216 を `feature/v0.5.1-sidebar-collapse` に実装。Gate 1 / Gate 2 待ち。§3.35 / §4 / §5.3 (サイドバーのスクロールを見送り) / §8 を更新
- 2026-10-08 (5th pass): **v0.5.1 (サイドバーを折りたたむ) の完了を反映** — Gate 1 は Windows `46c0554` (11/11 ゲート、QA 項目 175 pass、2,677 passed / 0 failed / 10 ignored) と macOS `31f5faa` (2,654 passed / 0 failed / 5 ignored。差は記録ファイルだけ) で、`qa merge v0.5.1` / `qa status v0.5.1` とも自動判定の問題 0 件。Gate 2 は Windows (Critical 1 = Windows の Ctrl+Shift+英字が `WM_CHAR` をシェルに漏らす、を修正) と macOS (Important 2 = QA 行の言い過ぎ、を修正) の 2 回。`noriba-gui` / `noriba-viewer` を 0.5.1 に上げ、`main` にマージ。§3.35 / §4 / §8 を更新
- 2026-10-08 (6th pass): **洋一郎さん指示により v0.5.2 を OS 通知 (§3.36) に決定** — ファイルビューアの拡張 (PDF ほか) は v0.5.3 以降へ。OS 通知の brainstorming を始め、目的 (入力待ちに気付く・通知の本文を読む・クリックでそのターミナルへ)、出す条件 (背面のとき + 裏のターミナル)、設定 (オン / オフ + 本文を隠す) を決めたところで中断。討議メモ [`2026-10-08-noriba-v0.5.2-os-notifications-discussion.md`](2026-10-08-noriba-v0.5.2-os-notifications-discussion.md) (PDF 表示の spike の推奨も §7 に記録)。v0.5.x の行の「Quote コピー」は v0.5.0 で実装済みだったので外した。§3.36 / §4 / §8 を更新
- 2026-10-09: **v0.5.2 (OS 通知) の Windows の spike 完了** — 洋一郎さんが案 A (各 OS のネイティブ API) と「spec の前に spike」を決めた。Windows はレジストリの AUMID だけでアプリ名とアイコン付きのトーストが出て、クリックで noriba を前に出せることを確かめた ([`../spikes/2026-10-09-os-notifications-windows-spike.md`](../spikes/2026-10-09-os-notifications-windows-spike.md))。macOS の手順書 ([`../spikes/2026-10-09-os-notifications-macos-spike-plan.md`](../spikes/2026-10-09-os-notifications-macos-spike-plan.md)) を書き、その結果が出てから設計に入る。§3.36 / §4 / §8 を更新
- 2026-10-09 (2nd pass): **v0.5.2 (OS 通知) の macOS の spike 完了** — ad-hoc 署名 + Hardened Runtime (entitlements なし) の `.app` で、`UNUserNotificationCenter` の許可が取れ、noriba のアイコンとアプリ名付きのバナーが背面でも前面 (`willPresentNotification:`) でも出て、クリックはメインスレッドの delegate に `userInfo` 付きで届き、`activate()` + `deminiaturize:` で前に出せることを確かめた ([`../spikes/2026-10-09-os-notifications-macos-spike.md`](../spikes/2026-10-09-os-notifications-macos-spike.md))。注意点: 許可の問い合わせは macOS 26 ではバナーで、拒否されると二度と聞けない。許可がなくても投稿はエラーにならない。バンドルの外では `currentNotificationCenter()` が abort するので `bundleIdentifier` で先に判定する。終了後のクリックで noriba が起動する。許可はバンドル ID に結び付き、作り直しても残る。両 OS の spike が揃ったので設計に入る。§3.36 / §4 / §8 を更新
- 2026-10-09 (3rd pass): **v0.5.2 (OS 通知) の spec 承認** — 設計の各節 (構成、出す・置き換える・消すのルール、Windows、macOS、設定、テスト) を洋一郎さんが承認し、spec [2026-10-09-noriba-v0.5.2-os-notifications-design.md](2026-10-09-noriba-v0.5.2-os-notifications-design.md) を書いた。追加の決定: 解除したら通知センターから消す、終了時はこのインスタンスの通知を全部消す、macOS の許可は最初の入力待ちのときに求める、後から届いた本文は置き換えてもう一度知らせる。§3.36 / §4 / §8 を更新
- 2026-10-09 (4th pass): **v0.5.2 (OS 通知) を `feature/v0.5.2-os-notifications` に Windows 側だけ実装** — Task 0-7 (OSC 9 / 777 / 99 の本文、本文と題の規則、通知の計画 `OsNotifyPlanner`、Terminal Settings のボタン、Windows のトースト、クリックの経路) が済み、手動 smoke を通した (2026-10-09)。QA は `docs/qa/os-notify.toml` (macOS の行 OSNOTIFY-008 / 010 は Task 8 で足す)。macOS (Task 8) は Mac ホストで未実装、Gate 1 / Gate 2 は未了。§3.36 / §4 / §8 を更新
- 2026-10-09 (5th pass): **v0.5.2 (OS 通知) の macOS 側を実装し、手動 smoke を通した** — `UNUserNotificationCenter` で通知を出し、許可は最初の入力待ちのときに求め、クリックで noriba を前に出してそのターミナルへ移る (Task 8)。macOS の手動 smoke は 2026-10-09 に通過した。洋一郎さんの決定: 同じバンドル ID `rocks.tably.noriba` の noriba が 2 つ同時に動いているとき (例: `target/bundle/noriba.app` と `/Applications/noriba.app`)、通知のクリックがもう一方に届くことがある (smoke で確認) が、既知の制約として直さない (開発用のバンドル ID か IPC での転送は後で検討)。§5.3 に記録。Gate 1 / Gate 2 は未了。§3.36 / §4 / §8 を更新
- 2026-10-09 (6th pass): **v0.5.2 (OS 通知) の完了を反映** — Gate 2 (ブランチ全体のレビュー) は「With fixes」で Critical / Important なし。洋一郎さんの判断でコードの小さな指摘 (U+FFFE / U+FFFF、開いている Terminal Settings の案内の追従、不正な id のテスト) も直し、Gate 1 を取り直した: Windows `3c6032f` (11/11 ゲート、2,726 passed / 0 failed / 10 ignored) と macOS `b9ae0a4` (11/11 ゲート、2,710 passed / 0 failed / 5 ignored。差は記録ファイルだけ)。§5.3 に gallery のシーン、depth 0 の flush のテスト、小さなテストの穴、`viewer_exit_windows` の不安定なテストの行を足した。
- 2026-10-10: **v0.5.3 (アプリテーマ) の完了を反映** — Gate 1 は Windows `f5acbf1` (11/11 ゲート、2,762 passed / 0 failed / 10 ignored、QA 項目 188 pass) と macOS `02e2f99` (11/11 ゲート) で、`qa merge` / `qa status v0.5.3` とも自動判定の問題 0 件。Gate 2 はブランチ全体のレビュー Ready to merge (Critical 0 / Important 0 / Minor 0)。`noriba-gui` / `noriba-viewer` を 0.5.3 に更新。§3.37 / §4 / §8 を更新
- 2026-10-15 (2nd pass): 洋一郎さんの判断で v0.5.8 から注釈の一覧パネルとヘッダーの注釈数のチップを外した (注釈はページ上のポップアップで読む)。§3.40 / §4 / §8 項目 30 の記述を直し、§5.3 のパネル・チップだけの項目を削除
- 2026-10-15: v0.5.8 ファイルビューアの PDF 対応 (§3.40) を新設、§4 の v0.5.8+ 行を v0.5.8 と v0.5.9+ に分け、§5.3 に v0.5.8 の先送りと macOS 14.x の実機確認を追加、§8 に項目 30 を追加 (Gate 1 / Gate 2 待ち)
- 2026-10-16: v0.5.9 変換中の文字の色分けと選択範囲の読みやすさ (§3.41) を新設、§4 の v0.5.9+ 行を v0.5.9 と v0.5.10+ に分け、§8 に項目 31 を追加、同日 Gate 1 + Gate 2 を通って完了
- 2026-10-17: v0.5.10 描画の軽量化 (§3.42) を新設、§4 の v0.5.10+ 行を v0.5.10 (描画の軽量化) と v0.5.11+ (ファイルビューアの拡張の残り) に分け、§5.3 に `render` 内の invalidate が `ValidateRect` で消える件の解決、Windows の Running スピナー、1,000 行の目安を超えたファイルを追加、§8 に項目 32 を追加、同日 Gate 1 + Gate 2 を通って完了
- 2026-10-17 (2nd pass): v0.5.10 の最終レビューの先送り項目を §5.3 に追加、`session.rs` は分割して 1,000 行の目安の内に戻ったので §5.3 の超過ファイルの行から外した

**本 doc が supersede する既存 doc の範囲:**
- [`docs/superpowers/specs/2026-09-05-noriba-design.md`](2026-09-05-noriba-design.md) §11 開発ロードマップ (v0.3.1 以降)
- [`docs/superpowers/specs/2026-09-11-noriba-ui-reset-design.md`](2026-09-11-noriba-ui-reset-design.md) §9 v0.4.0 以降のロードマップ再構成
- [`docs/superpowers/specs/2026-09-11-noriba-ui-reset-design.md`](2026-09-11-noriba-ui-reset-design.md) §7.1 P5 行の Deliverable 記述 (Project CRUD / shortcuts を含むと明記されているが、実際は cwd tracking のみで着地した点)
- [`CLAUDE.md`](../../../CLAUDE.md) line 13 の "cwd tracking and Project CRUD UI are v0.3.2" 記述 (実際は cwd tracking のみ v0.3.2 完了)

v0.3.0〜v0.3.2 の完了記録および元 roadmap の履歴情報は **元の場所に残す**。本 doc は v0.3.3 以降の再優先化と、既存 doc の stale 箇所への supersede pointer を提供する。

---

## 1. 再構成の背景

1. **v0.3.0-v0.3.2 の実績と、v0.3.2 スコープの実態乖離**
   - v0.3.0 (P0-P3, 2026-09-15 tag): 複数セッション統合 UI
   - v0.3.1 (P4, 2026-09-15 tag): Persist (workspace.toml)
   - v0.3.2 (P5, 2026-09-16 tag): cwd tracking (OSC 7 injection)
   - v0.3.2-perf1 (2026-09-16 main HEAD, 未 tag): grid render performance
   - ui-reset spec §7.1 P5 行の Deliverable 欄には "Project 追加/rename/delete UI、キーボードショートカット" が含まれるが、実際の P5 plan (`2026-09-15-noriba-ui-reset-p5-cwd.md` §1308) で明示的 non-goal として除外された。
   - 結果、Project CRUD UI とキーボードショートカット inventory (Open Item #2) が未実装のまま残っている。

2. **Shell backend 系機能 (SSH / fish / nushell) の優先度見直し**
   - 元 v0.4.0 の主軸は SSH shell (接続プロファイル、ブックマーク、SSH key/agent 統合) だった。
   - 洋一郎さんが日常的にこれらを使わないため、優先度を下げる判断 (2026-09-16 洋一郎さん決裁)。
   - noriba は OSS 公開予定 ([`MEMORY.md` project_noriba_oss](../../../.claude/projects/C--Users-yoichiro-projects-noriba/memory/project_noriba_oss.md))、公開後の user demand をトリガーに復活を判定する運用が可能。

3. **未実装機能の可視化と再優先化**
   - 洋一郎さんは日常操作に直結する機能 (Project CRUD、shortcuts、削除確認) を優先したい。
   - shell backend より内部 UI 機能の充実を優先する方針を明確化。

---

## 2. 完了済みバージョン (要約)

詳細は [design doc §11](2026-09-05-noriba-design.md#11-開発ロードマップ) を参照。

| Version | 内容 | Status | Tag |
|---|---|---|---|
| v0.0.1 - v0.2.1 | 単一セッション体験の完成 (Direct2D PoC 〜 IME inline 〜 TUI 対応) | ✅ 実装完了 | 各種 tag (詳細は design doc §11 参照) |
| v0.2.2 | UI Reset P0-P2.5 (gallery / render prep / text measurement) | ✅ 2026-09-14 tag | `v0.2.2` |
| v0.3.0 | 複数セッション統合 UI (Sidebar + PreviewCarousel + MainTerminal, N sessions, splitter, animations, 3-way sync) | ✅ 2026-09-15 tag | `v0.3.0` |
| v0.3.1 | Persist (workspace.toml, debounced save, restore) | ✅ 2026-09-15 tag | `v0.3.1` |
| v0.3.2 | cwd tracking (OSC 7 injection for PowerShell 5/7, cmd.exe, WSL bash, WSL zsh) | ✅ 2026-09-16 tag | `v0.3.2` |
| v0.3.2-perf1 | Grid render performance (背景 RLE span coalescing + UTF-16 stack encoding) | ✅ 2026-09-16 main HEAD、未 tag | — |
| v0.3.3 | Modal 基盤 (Scrim / ModalFrame / TextField / Modal buttons / focus trap / open+close animation / IME 対応) + Project CRUD (New / Rename / Delete cascade) + 削除確認 modal (CloseTerminal / ExitApp) + panic hook。2026-09-17 spec revision で Sidebar 行の rename/delete icon を廃止し `ProjectHeaderBar` に一本化 | ✅ 2026-09-17 main HEAD、未 tag | — |
| v0.3.4 | ウィンドウジオメトリ (x/y/width/height/maximized) の保存/復元 (`WINDOWPLACEMENT` 経由)、`%APPDATA%\noriba\settings.toml` 新設、`SaveHandle<T: Persistable>` generic 化、off-screen fallback (primary monitor center + 1280×800) | ✅ 2026-09-17 main HEAD、未 tag | — |
| v0.3.5 | 外部ファイル drag & drop (Explorer → MainTerminal): `WM_DROPFILES` → gate (modal / active session / body_rect) → `format_drop_payload` (空白 quote + 空 opt-in WSL 変換) → `send_as_paste` (paste path と共通化)、`settings.toml` に `[drag_drop] wsl_translate_paths` (default false) を追加、Enter 自動送信なし、26 項目 manual QA all pass | ✅ 2026-09-17 main HEAD、未 tag | — |
| v0.3.6 | キーボードショートカット inventory (Alt+1..9 / Alt+←→ terminal, Ctrl+Shift+←→ Alt+Tab-style MRU project cycle, Ctrl+Shift+T/W/N/R/Delete CRUD) + ShellPickerModal (PS5/PS7/WSL, 1/2/3 即確定 + focus preservation via `last_spawned_shell` settings.toml persist) + `WM_SYSKEYDOWN`/`WM_KEYUP` wnd_proc + SC_KEYMENU 抑制 + preview-bar gradient sync on keyboard nav + encoder xterm `CSI 1;<mod><letter>` for modified arrows/Home/End (`Ctrl+←/→` shell word-navigation preservation)、47 項目 manual QA all pass | ✅ 2026-09-18 tag | `v0.3.6` |
| v0.3.7 | キャレット表示改善 (マルチバイト文字幅連動): `Row::cursor_span_at` による全角/マルチバイト文字 (2セル幅) および絵文字クラスターのセル幅追従、継続セル (2セル目) の先行セル同期、`GridPainter::draw_cursor` による Block / Underscore 幅連動 (`cw * span`) と反転再スタンプ、Bar 左端維持、7 項目 manual QA all pass | ✅ 2026-09-18 tag | `v0.3.7` |
| v0.3.8 | 残 P4 backlog 消化 (save fail backoff / partial parse / backup rotation) | ⏭️ 2026-09-18 スキップ確定 (実運用での問題報告なしのため、ロードマップ規定に従いスキップして v0.4.0 へ直進) | — |
| v0.4.0 | ターミナル設定 UI (Font 検索/ホイール/ドラッグ, Font size, Cursor style/blink, 11 color schemes リストUI + 16色パレット/ミニターミナルプレビュー, WSL D&D path translation, live update & settings.toml 永続化, Ctrl+, & ⚙ icon、48 項目 manual QA all pass) | ✅ 2026-09-19 tag | `v0.4.0` |
| v0.4.1 | サイドバーのアクティブプロジェクト自動展開 (切替時先頭移動＋自動展開、手動折りたたみ維持、他プロジェクト展開維持、Chevron / 行ヒットターゲット分離、5 項目 manual QA all pass) | ✅ 2026-09-19 tag | `v0.4.1` |
| v0.4.2 | Session crash recovery / notification UX (PTY 異常終了検知、PreviewCard の "DEAD" バッジ表示、画面右下永続トースト通知 [Reconnect/Delete/Dismiss CTA]、スクロールバック保持＋元 PtySpec による再接続 pathway、バックグラウンド異常終了通知、最大3件スタック表示、7 項目 manual QA all pass) | ✅ 2026-09-19 完了 | `v0.4.2` |
| v0.4.3 | ターミナル名表示ルール＆カレントディレクトリ名連動 (`display_dir_name` 純粋関数 [Windows drive-root / POSIX root / UNC share / 末尾セパレータ / multibyte 対応], event-driven Last-Change-Wins 調停 [OSC 7 cwd + OSC 0/2 title], `Terminal::take_title_update` 消費型イベント通知, `is_fixed_prompt_title` gate による固定タイトル再送抑制, シェルプロンプト連動による ConPTY ウィンドウタイトル同期と重複排除解消, `TerminalSpec::plant` spawn 時 `PtySpec.cwd → spec.cwd` plant, `shell_display_name(&ShellChoice)` exhaustive-match fallback [`PowerShell 5/7` / `WSL (Ubuntu)` 等], `TerminalSpec::display_name` centralized helper で 4 UI 穴 [Sidebar/PreviewCard/name_pill/Toast] 閉塞, restore-path spec.name repair, `is_pathlike_title` UTF-8 safe heuristic による shell auto-emit exe path 抑制。3-gate all pass: automated + final code review [opus] + 16 項目 manual QA) | ✅ 2026-09-20 完了 | `v0.4.3` |
| v0.4.4 | ベル対応 (Visual & Audio Bell: `BellStyle` [All / Audible / Visual / Off] & `settings.toml` 永続化, Win32 `MessageBeep` 音声ビープ, 120ms 白フェード Visual Bell, `FlashWindowEx` タスクバー点滅, `AppState::unread_bells` による未読管理, Sidebar / PreviewCard のアンバーベルバッジ [`#F59E0B`] & middle-elision 20px 調整, Terminal Settings modal 540×520 DIP 2カラム配置 [Drag & Drop / Bell Notification] マウス循環 & キーボード `←`/`→`/`1..4` 操作, noriba-gallery primitives/widgets/modals 対応。9項目 manual QA all pass) | ✅ 2026-09-21 完了 | `v0.4.4` |
| v0.4.5 | コードベースリファクタリング (長大ファイル 6 モジュール分割: `noriba-terminal/src/terminal.rs` [4,377 行] / `noriba-gui/src/widget_tree/draw.rs` [2,039 行] / `noriba-gui/src/state/modal.rs` [1,252 行] / `noriba-gallery/src/viewer/modal_sections.rs` [1,171 行] / `noriba-gui/src/window.rs` [1,524 行] / `noriba-gui/src/app.rs` [3,678 行] を関心別サブモジュールへ分割、インラインテスト外部化、`platform/` OS 抽象化レイヤ新設 (`platform/windows/{mod,wnd_proc,input,timer,geometry,tests}`) + `window.rs` 30 行 shim 化、Win32 API 呼び出しを `Window` メソッドへ全カプセル化。1,000 行超ファイル 0 件・全 `pub use` 経路互換維持・全 automated (`cargo test --workspace` / clippy `-D warnings` / fmt) baseline pass count 維持・8 項目 manual QA all pass) | ✅ 2026-09-21 完了 | `v0.4.5` |
| v0.4.6 | シェル統合 (OSC 133 FTCS) によるセッション状態検知と UI 可視化 / コマンド完了通知 (`noriba-terminal` の OSC 133 A/B/C/D/E パース → `SessionStatus::{Unknown, Idle, Running, Finished}`、PowerShell/WSL への外部化シェルスクリプト注入 [`include_str!`]、`command_history` 100件リングバッファ、`unread_failures`/`completion_toasts` 通知パイプライン [max 3 stack、5秒以上＋非アクティブ/バックグラウンド条件]、`Spinner`/`IconName::Failed`/`TerminalBadges` UI、`shell_integration.enabled` 設定 + `--no-shell-integration` CLI。28 項目 manual QA + 性能閾値テスト3件 all pass、`cargo test --workspace` 1239件 pass) | ✅ 2026-09-22 完了 | `v0.4.6` |
| v0.4.7 | 省電力・バッテリー最適化 (Power & Battery Optimization): `AppState.window_state { focused, minimized, power_source }` キャッシュ + Win32 event routing [`WM_ACTIVATE` / `WM_SIZE` / `WM_POWERBROADCAST`]、`BLINK_TICK_WAKE` condvar による cursor blink スレッド park (5条件 composite predicate)、`App::render` Phase A/B split + Gate 1 [minimized bypass] で OSC 133 通知/crash/bell/dead-session は最小化中も継続かつ GPU Present 完全停止、`invalidate_body_rect` + D2D `PushAxisAlignedClip` による cursor blink 時 MainTerminal `body_rect` 部分描画 (walk error パスでも Pop 保証)、`spinner_tick_interval_ms` による DC + non-foreground 時 66ms→500ms defer (default on、`[power] battery_defer_background_ticks` opt-out、Unknown→66ms fallback)、`CursorStyle::Block` 非focus 時 hollow 矩形 (Windows Terminal 派、Underscore/Bar は不変)、`Win32_System_Power` Cargo feature 追加 [`windows =0.62.2` pin 維持]、`refresh_blink_tick_awake` 5 wiring sites、`RenderSurface::present_count` テストカウンタ、new tests: 8 predicate matrix + 5 geometry + 4 integration + 3 hollow cursor + 3 transition + 1 Runner smoke + 1 blink park smoke + 1 power source smoke + 5 config tests。opus final review = Ready to merge [Critical 0 / Important 0]、15 項目 manual QA all pass | ✅ 2026-09-23 完了 | `v0.4.7` |
| v0.4.8 | クラッシュ診断情報収集 (Crash Diagnostics): panic hook + SEH filter 共通 `CrashWriter` による構造化 JSON レポート + Windows minidump 自動保存 (`%APPDATA%\noriba\crash-reports\`)、`SetUnhandledExceptionFilter` + `EXCEPTION_EXECUTE_HANDLER` (WER 抑止)、two-phase config swap (`install_panic_hook_early` → `apply_settings` → `install_seh_handler`)、`std::sync::Once` (CRASH_ONCE) 共有で 1 crash → 1 report 保証、**privacy first opt-in default** (`[crash_diagnostics] include_pty_output/include_action_history = false` — OSS 公開想定)、有効時のみ `ActionHistoryRing` (100件、AtomicBool fast path で無効時 Mutex ロック回避) + `Session.output_tail` (50行 VecDeque) + `AppSharedState`/`StateSnapshotSource` trait (Arc<Weak<dyn>> で App の Send 制約非汚染)、5 wire points (dispatch/route_key/click/modal/switch)、`ActionKind::KeyDown { vk }` 仮想キーコードのみで Unicode scalar 絶対不含 (password 漏洩防止)、`ToastItem` struct → enum 化 (`SessionCrash` + `StartupCrash` variants、v0.4.2 wire-up 完全継承)、起動時 `last_launch.txt` timestamp diff で前回クラッシュ検出 → v0.4.2 toast パイプライン (3件枠共有) に `StartupCrash` push、CTA `[Open reports folder]` (`ShellExecuteW`) + retain-based dismiss、`noriba --crash-reports [--detail <name>]` CLI 閲覧 (GUI 未起動)、retention 20件 pure fn `compute_rotation` (newest-first split)、`SystemEnv` 収集 (RtlGetVersion / GlobalMemoryStatusEx / K32GetProcessMemoryInfo / DXGI adapter / EnumDisplayMonitors LPARAM-based / GetDpiForSystem)、`build.rs` `RUSTC_VERSION` 埋め込み、windows-rs 0.62.2 API 対応多数 (`HANDLE(*mut c_void)`, `Option<*const T>` on MiniDumpWriteDump, `LPTOP_LEVEL_EXCEPTION_FILTER` `*const EXCEPTION_POINTERS`, `EXCEPTION_EXECUTE_HANDLER: i32 = 1` no cast、features `Win32_System_Diagnostics_Debug` / `Win32_System_ProcessStatus` / `Win32_System_Kernel` / `Win32_Storage_FileSystem` / `Win32_UI_Shell` / `Win32_System_SystemInformation` / `Win32_Graphics_Dxgi` / `Wdk_System_SystemServices` 追加)、`WidgetId`/`WidgetAction` Copy 除去 + 15+ 箇所 clone 化 (String/PathBuf variants 追加のため)、新規 crate 依存追加なし (`chrono`/`dirs` 禁止 — Howard Hinnant `civil_from_days` で自前 ISO8601 formatter)。SDD subagent-driven 25 tasks + 3 fix rounds (Task 1 日本語コメント / Task 11 unnecessary unsafe impl / Task 19 split trailing '\n' artifact)、opus final whole-branch review all findings addressed (I1: `--panic-test`/`--seh-test` を `App::new` 後に移動 / I2: `AppSharedState::snapshot` poison-tolerant lock / M1: doc/code disagreement / M2: 失敗時空 .dmp 削除)、`cargo test --workspace` 1349 passed / 0 failed (baseline 1239 + 110 新規)、clippy `-D warnings` clean、fmt clean、10項目 manual QA all pass (2026-09-24 post-QA hotfix: QA-2 `--seh-test` NG を検出、`*(std::ptr::null_mut::<u32>()) = 42;` が Rust release build で UB として LLVM optimizer に eliminate されていたため `std::ptr::write_volatile` に置換で解決) | ✅ 2026-09-25 完了 | `v0.4.8` |
| v0.4.9 | Windows GUI subsystem 化 (別コンソールウィンドウ抑止): `#![windows_subsystem = "windows"]` で Rust バイナリの PE Subsystem を `IMAGE_SUBSYSTEM_WINDOWS_GUI` (2) に切替、`main()` 冒頭 (tracing init 直後) で `AttachConsole(ATTACH_PARENT_PROCESS)` [Pattern B, `Win32_System_Console` feature 追加、`windows =0.62.2` pin 維持] を呼び出して PowerShell / CMD 起動時の CLI 3 モード (`--help` / `--version` / `--crash-reports [--detail]`) の stdout / stderr を親コンソールに担保、`AllocConsole` フォールバックは意図的に非採用、`tracing::debug!` 経由の失敗診断 (`RUST_LOG=debug` / `NORIBA_TRACE_LOG` で参照可)。opus code review Critical fix: CLI branch の `print!`/`println!`/`eprintln!` を `write!`/`writeln!(std::io::stdout()/stderr(), ...).ok()` パターン (main.rs 3 + crash/cli.rs 6 = 9 sites) に置換 — Explorer 経由 shortcut `noriba.exe --help` / drag-drop-file → NULL stdio → Rust std `_print` panic の regression 回避。実装本体 15 行 + `Cargo.toml` 2 行の極小 diff (feature 追加 + version bump 0.4.8 → 0.4.9)、`NORIBA_TRACE_LOG` file fallback は subsystem 非依存で継続動作、v0.4.8 crash diagnostics (panic hook / SEH filter / crash-reports 保存) は subsystem 変更に対して透明。Roadmap §5.3 Backlog に 2 件追加 (Finding 4: XTVERSION 応答が noriba-terminal v0.0.1 のまま / Finding 8: CLI mode 出力の CP_UTF8 明示化、いずれも pre-existing で v0.4.9 スコープ外)、`cargo test --workspace` 1349 passed / 0 failed / 4 ignored (v0.4.8 baseline 完全維持)、clippy `-D warnings` clean、fmt clean、release build clean、opus final review all findings addressed (Critical 1 + Important 1 + Minor 4 all fixed、Minor 2 as pre-existing Backlog)、16 項目 manual QA (14 機能 + 2 regression coverage: QA-10b Windows shortcut `--help` panic 抑止 / QA-10c Explorer drag-drop-file panic 抑止) all pass | ✅ 2026-09-25 完了 | `v0.4.9` |
| v0.4.10 | キーボードショートカット体系の再設計 (mnemonic 統一): v0.3.6 で確立した shortcut inventory (Alt 群 5 + Ctrl+Shift 群 7 + Ctrl 単独群 1) の修飾キー使い分けが機能カテゴリと弱くしか対応していなかった問題を解消。全 shortcut を `Ctrl+Shift+X` 修飾に集約する統一原則、2 大例外 (`Ctrl+,` = VS Code 慣習 / `Shift+PgUp/PgDn` = terminal universal 慣習) は doc 明記で維持、空間 mnemonic (横 `←→` = terminal 前後 / 縦 `↑↓` = project MRU cycle) で 4 方向を意味のある軸に対応、Delete key 正規化 (`Ctrl+Shift+Delete` → `Ctrl+Shift+D` で project N/R/D 三位一体)。実装は `crates/noriba-gui/src/shortcut.rs::key_to_shortcut()` の pattern match 書換のみ (Alt-only case block 完全削除 + Ctrl+Shift case に数字 1..9 / arrow ↑↓ / letter D 追加)、`main.rs` inline handling / `ShortcutAction` enum / `App::dispatch_shortcut` / workspace.toml など他クレート/他モジュール波及なし。副次効果として Alt 修飾を PTY に完全開放、bash/zsh/PSReadLine の readline / Emacs バインド (`Alt+B` backward-word / `Alt+F` forward-word / `Alt+D` kill-word / `Alt+.` yank-last-arg / `Alt+Backspace` backward-kill-word / `Alt+U`/`L` case 変換 / `Alt+T` transpose-words 等) が使えるようになる (v0.3.6 では noriba 側で吸収されていた)。macOS 対応 (v0.5.0-mac.4) 時の Cmd 主体 shortcut mirror hook として Ctrl+Shift+X → Cmd+X の 1:1 対応が明確化 (shortcut.rs は元々 pure Rust で cfg-independent)。SDD (subagent-driven-development skill) 経由で 3 tasks + 1 fix round (Task 3 plan defect: integration tests `shortcut_integration.rs` が旧 Alt bindings を hardcode、controller-side ruling で修復) + 1 final-review fix wave (opus 3 Minor: module doc + enum banner + 冗長 test 削除)、洋一郎さん ruling 3 件 (Task 3 plan defect / Task 6 cargo install skip → release binary 直接 QA / Task 7 fix-pre-merge) を progress ledger に記録。`cargo test --workspace` 1357 passed / 0 failed / 4 ignored (v0.4.9 baseline 1349 + 8 net)、clippy `-D warnings` clean、fmt clean、release build clean、opus final whole-branch review = Ready to merge (Critical 0 / Important 0 / 3 Minor all addressed pre-merge)、20 項目 manual QA (8 categories: 新 mapping / 既存 Ctrl+Shift non-regression / 2 大例外 non-regression / bash+zsh+PS7 Alt PTY passthrough / 旧 shortcut 廃止確認 / Modal focus trap non-regression / IME 変換中干渉なし / doc 反映確認) all pass | ✅ 2026-09-25 完了 | `v0.4.10` |
| v0.4.11 | ターミナル追加ボタンの統合 (3 pill → 単一 "+" ボタン + ShellPickerModal 起動): ProjectHeaderBar 右端の PS5/PS7/WSL 3 pill を 36×36 `IconButtonVariant::Filled` の単一 `+` ボタン (Material Symbols `add`、`label: "New Terminal (Ctrl+Shift+T)"`) に集約、クリック / `Ctrl+Shift+T` の両経路から共通 `ShellPickerModal` を起動、右端専有幅 約 176px → 52px。プラットフォーム別シェル一覧 provider (`available_picker_shells`) 導入で macOS 分岐 hook を準備、`ModalFormView::ShellPicker` のボタン生成を動的 `Vec<ButtonView>` 化 + non-Windows fallback。QA 中に洋一郎さん指示で `Ghost` → `Filled` スタイル昇格。`cargo test --workspace` 1357 passed / 0 failed / 4 ignored、clippy `-D warnings` clean、fmt clean、release build clean、11 項目 manual QA all pass | ✅ 2026-09-26 完了 | `v0.4.11` |

---

## 3. 直近着手予定 (優先順)

### 3.1 v0.3.3 — Modal 基盤 + Project CRUD UI + 削除確認 modal

**Scope**
- **モーダル基盤** (foundation): ui-arch spec §359 準拠、別 HWND なしの自前オーバーレイ層
  - 背景 dim / focus trap / Esc close / 中央配置 / タブフォーカス管理
  - 描画は既存 widget tree の overlay として乗る (taffy layout + hit test 統合)
- **Project CRUD**
  - Project 新規作成 modal (name 入力、初期 terminal 選択)
  - Project rename modal (in-place inline edit or modal — brainstorming 対象)
  - Project delete 確認 modal (子 terminal 数 warning 含む)
- **削除確認 modal** (Terminal close, App exit)
  - PreviewCard の ✕ クリック時の確認 (誤操作防止、shift+click で bypass)
  - Window 閉じ ✕ 時の "全 terminal を閉じる？" 確認

**依存関係と実装順序**
1. Modal 基盤 → 単独で implementable、gallery で単独 QA 可能
2. Project CRUD → modal 基盤の最初の適用先
3. 削除確認 modal → Project CRUD で確立した pattern を Terminal 側にも適用

**Branch**: `feature/v0.3.3-project-crud` 単一 (MEMORY [`feedback_feature_branch_workflow`](../../../.claude/projects/C--Users-yoichiro-projects-noriba/memory/feedback_feature_branch_workflow.md) 準拠)

**成果物**
- spec: `docs/superpowers/specs/YYYY-MM-DD-noriba-v0.3.3-project-crud-design.md` (要 brainstorming 後執筆)
- plan: `docs/superpowers/plans/YYYY-MM-DD-noriba-v0.3.3-project-crud.md`
- QA: `docs/manual-qa-v0.3.3.md`

**Non-goals**
- コマンドパレット (v0.5.0 送り、モックアップ discovery 待ち)
- キーボードショートカット inventory (v0.3.6 送り、Project CRUD の flow を参照可能にしてから設計)
- Undo/redo (v0.4.0+ 送り、P4 §640 準拠)

**推定作業量**: 中〜大 (modal 基盤の greenfield + 3 種 modal + delete confirm 2 種)

---

### 3.2 v0.3.4 — ウィンドウジオメトリ (サイズ + 位置) 保存/復元 【2026-09-17 追加、同日 swap で v0.3.6 → v0.3.4】

**Scope**
- **グローバル 1 セット** (アプリ全体で同一。per-workspace override は Backlog、洋一郎さん 2026-09-17 決裁)
- 保存対象: window の x / y / width / height / maximized フラグ
- 保存タイミング: `WM_EXITSIZEMOVE` (移動/リサイズ完了) をトリガに debounced save (v0.3.1 async writer 再利用)
- 復元タイミング: 起動時に読み込み → `CreateWindowExW` の初期 rect に反映
- 保存先: **`settings.toml` を新設** (user-global、`workspace.toml` とは分離)
  - `workspace.toml` はプロジェクト構造専用の意味論を保つため、user-global 設定は別ファイルに切り出す
  - 場所は `%APPDATA%\noriba\settings.toml` (Windows convention)
- Multi-monitor / DPI 変化への robust fallback:
  - 保存された rect が現行モニタ配置から完全に外れていたら primary monitor 中央にフォールバック
  - `WM_DPICHANGED` 発火時は OS 提示 suggested rect を優先し、保存 rect は非適用
  - Maximized 状態で保存されていた場合は復元後即 `ShowWindow(SW_MAXIMIZE)`

**依存関係**: v0.3.1 debounced writer / TOML schema loader を settings.toml 側にも展開 (共通化 or ミラー実装は brainstorming で判断)

**Branch**: `feature/v0.3.4-window-geometry` 単一 (MEMORY [`feedback_feature_branch_workflow`](../../../.claude/projects/C--Users-yoichiro-projects-noriba/memory/feedback_feature_branch_workflow.md) 準拠)

**成果物**
- spec: `docs/superpowers/specs/YYYY-MM-DD-noriba-v0.3.4-window-geometry-design.md`
- plan: `docs/superpowers/plans/YYYY-MM-DD-noriba-v0.3.4-window-geometry.md`
- QA: `docs/manual-qa-v0.3.4.md`

**Non-goals**
- Per-workspace の window override (v0.4.0+ 保留、まず global で運用フィードバック取る)
- Multi-window (v1.0+ 保留)
- Snap layout / タイル配置 (Windows 11 native 機能に任せる)

**推定作業量**: 小 (persist 拡張 + Win32 rect capture のみ、UI 追加なし)

---

### 3.3 v0.3.5 — 外部ファイルドラッグ＆ドロップ (絶対パス入力) 【2026-09-17 追加】

**Scope**
- noriba ウィンドウ外（エクスプローラー等）からのファイルドラッグ＆ドロップ対応
- **ドロップ受付判定**:
  - `DragAcceptFiles(hwnd, TRUE)` による Win32 `WM_DROPFILES` 処理
  - ドロップ位置が `MainTerminalContainer`（グリッド領域）内の場合のみ処理。Sidebar や PreviewCarousel 上でのドロップは無視 (no-op)
- **絶対パス入力**:
  - `DragQueryFileW` でドロップされた全ファイルの絶対パスを取得
  - 空白含有パスは自動でダブルクォート (`"C:\path with spaces\file.txt"`) で囲む
  - 複数ファイル同時ドロップ時はスペース区切りで連結
  - アクティブな PTY セッションに入力文字列として送信 (キーボード入力やペーストと同等)

**依存関係**: なし (Win32 API + 既存 hit-test + PTY 入力のみ、新規 UI ウィジェット描画なし)

**Branch**: `feature/v0.3.5-drag-drop` 単一 (MEMORY [`feedback_feature_branch_workflow`](../../../.claude/projects/C--Users-yoichiro-projects-noriba/memory/feedback_feature_branch_workflow.md) 準拠)

**成果物**
- spec: `docs/superpowers/specs/YYYY-MM-DD-noriba-v0.3.5-drag-drop-design.md`
- plan: `docs/superpowers/plans/YYYY-MM-DD-noriba-v0.3.5-drag-drop.md`
- QA: `docs/manual-qa-v0.3.5.md`

**Non-goals**
- ファイル内容の読み込みやアップロード転送 (パス文字列の入力のみ)
- OLE `IDropTarget` によるドラッグオーバー時のカーソル変更やハイライト視覚フィードバック (将来の改善候補)
- ディレクトリ個別展開や glob 展開 (OS から渡された絶対パスをそのまま渡す)

**推定作業量**: 小 (Win32 drop メッセージ + hit-test 判定 + PTY write のみ)

---

### 3.4 v0.3.6 — キーボードショートカット inventory 【2026-09-17 リナンバー: 旧 v0.3.5】

**Scope**
- Open Item #2 (ui-reset spec §8) の完全消化
- 対象アクション
  - Project 切替 (Ctrl+1..9、Ctrl+Tab / Ctrl+Shift+Tab)
  - Terminal focus 移動 (Ctrl+←/→)
  - Terminal spawn (Ctrl+T、shell 種別選択は modal 経由)
  - Terminal close (Ctrl+W → 削除確認 modal 経由)
  - Project CRUD 起動 (Ctrl+Shift+N / F2 rename / Ctrl+Shift+Delete)
- mutation を伴うショートカットは `mark_dirty` 経由で workspace.toml に反映 (P4 spec §665 準拠)

**依存関係**: v0.3.3 の Project CRUD + 削除確認 modal が入っていること (shortcut のトリガー対象になる)

**Branch**: `feature/v0.3.6-shortcuts` 単一

**Non-goals (Backlog 送り)**
- Chord bindings (Ctrl+K Ctrl+X 等) — 需要が明確化してから
- User-configurable key map — v0.6.0+ polish
- Vim/Emacs mode — 出て来たら別 spike

**推定作業量**: 小〜中 (key event → action dispatch の table 追加、既存 dispatch loop の拡張)

---

### 3.5 v0.3.7 — キャレット表示改善 (マルチバイト文字幅連動) 【2026-09-18 新設】

**Scope**
- 全角・マルチバイト文字（CJK 等の 2 セル幅文字）上にキャレットがある場合の描画幅連動
  - **ボックスキャレット (`CursorStyle::Block`)**:
    - 対象文字のセル幅 (`cluster_cell_width` / `char_cell_width`、通常 2 セル) に連動し、反転塗りつぶし矩形の幅を `cw * span` に拡大
    - 背景色で再描画するグリフも文字幅 (`span`) に合わせて正しくレンダリング
  - **アンダーラインキャレット (`CursorStyle::Underscore`)**:
    - 下線ストライプの幅を文字のセル幅に合わせて `cw * span`（2 セル幅）に拡大
  - **バーキャレット (`CursorStyle::Bar`)**:
    - 文字左端の縦線ストライプ描画のためセル幅変更なし (既存 1〜3px のまま維持)
  - **2セル文字の後続セル（spacer cell）上のキャレット考慮**:
    - カーソルがマルチバイト文字の 2 セル目に位置する場合のエッジケース (先行セルを参照して文字全体をカバーするか、整合性のある挙動にするかの整理)
  - **IME preedit overlay との競合防止**:
    - 既存の IME preedit overlay 描画との競合がないことの検証

**依存関係**: なし (`noriba-render` の `GridPainter::draw_cursor` および文字幅判定処理)

**Branch**: `feature/v0.3.7-caret-display` 単一 (MEMORY [`feedback_feature_branch_workflow`](../../../.claude/projects/C--Users-yoichiro-projects-noriba/memory/feedback_feature_branch_workflow.md) 準拠)

**成果物**
- spec: `docs/superpowers/specs/YYYY-MM-DD-noriba-v0.3.7-caret-display-design.md`
- plan: `docs/superpowers/plans/YYYY-MM-DD-noriba-v0.3.7-caret-display.md`
- QA: `docs/manual-qa-v0.3.7.md`

**Non-goals**
- Settings modal によるカーソル形状/点滅のユーザー設定 UI (v0.4.0 で実施)
- カーソル点滅アニメーションタイマーの刷新 (現状のタイマー・VT シーケンスを維持)

**推定作業量**: 小 (`noriba-render` の `draw_cursor` + テスト更新)

---

### 3.6 v0.3.8 — 残 P4 backlog 消化 【2026-09-18 スキップ確定】

**Status**: ⏭️ **スキップ確定 (2026-09-18)**
- 洋一郎さんとの確認により、実運用上で該当する問題（save fail やファイル破損等）の発生がないことを確認。
- 本節の規定（「なければ **v0.3.8 スキップ** → v0.4.0 へ直進」）に従い、未着手のままスキップして **v0.4.0（ターミナル外観設定 UI）** へ直進する。

**Scope (参考記録)**
- P4 spec §10.2 で「実運用ケース報告待ち」として繰延した項目群を一括見直し
  - Save fail backoff 戦略 (現状 unlimited retry、warn log 溢れ懸念)
  - Partial parse (破損 project/terminal 単位 skip、design doc §9.2 完全実装)
  - 自動 backup / snapshot rotation
- 将来必要性が生じた場合は個別メンテナンスタスクとして再評価する。

**依存関係**: なし

**Branch**: なし (スキップ)

**推定作業量**: 0

---

### 3.7 v0.4.1 — サイドバーのアクティブプロジェクト自動展開 【2026-09-19 新設】

**Scope**
- アクティブプロジェクト変更時（Sidebar のプロジェクト行クリック、ショートカット `Ctrl+Shift+←/→` による MRU サイクル、新規プロジェクト作成時など）の表示・展開挙動の改善
- **アクティブプロジェクトの自動展開 (Auto-expand)**:
  - 新規にアクティブになったプロジェクトがツリーの先頭に配置される際、必ず所属しているターミナル一覧が表示された状態（`expanded_projects` に含め、常に展開状態）にする
  - もし切り替え対象のプロジェクトが折りたたまれていた場合でも、アクティブ化に伴って自動的に展開する
  - これにより、アクティブ化されたプロジェクトの所属ターミナルが即座に可視化され、クリックやショートカットでのターミナル選択・状況把握がスムーズになる
- **非アクティブプロジェクトの状態維持**:
  - 切り替え前にアクティブだった旧プロジェクトやその他のプロジェクトの展開状態（明示的に折りたたまれていたか、展開されていたか）の維持方針の整理（ユーザーが明示的に折りたたんだ非アクティブプロジェクトは折りたたまれたまま維持する等）

**依存関係**: なし（既存の Sidebar / `AppState` / `expanded_projects` 状態管理のみ）

**Branch**: `feature/v0.4.1-sidebar-auto-expand` 単一 (MEMORY [`feedback_feature_branch_workflow`](../../../.claude/projects/C--Users-yoichiro-projects-noriba/memory/feedback_feature_branch_workflow.md) 準拠)

**成果物**
- spec: `docs/superpowers/specs/YYYY-MM-DD-noriba-v0.4.1-sidebar-auto-expand-design.md`
- plan: `docs/superpowers/plans/YYYY-MM-DD-noriba-v0.4.1-sidebar-auto-expand.md`
- QA: `docs/manual-qa-v0.4.1.md`

**Non-goals**
- サイドバーのツリー階層構造の大規模刷新
- プロジェクトの手動ドラッグ＆ドロップ並び替え

**推定作業量**: 小（`AppState` / `App` のアクティブ化パスでの `expanded_projects` 更新ロジック + 単体テスト + manual QA）

---

### 3.8 v0.4.2 — Session crash recovery / notification UX 【2026-09-18 後倒し: 旧 v0.3.7、2026-09-19 リナンバー: 旧 v0.4.1、同日完了】

**Scope**
- PTY 死亡時の通知 UI (右下オーバーレイのトースト通知、再接続 / 削除 / 無視 CTA)
- 元 `PtySpec` による再接続 pathway
- PreviewCard の "dead" バッジ表示 (Open Item #6 の解消)

**依存関係**: v0.3.3 の Modal / UI 基盤
**Branch**: `feature/v0.4.2-session-crash-recovery` 単一 (MEMORY [`feedback_feature_branch_workflow`](../../../.claude/projects/C--Users-yoichiro-projects-noriba/memory/feedback_feature_branch_workflow.md) 準拠)
**成果物**
- spec: `docs/superpowers/specs/2026-09-19-noriba-v0.4.2-session-crash-recovery-design.md`
- plan: `docs/superpowers/plans/2026-09-19-noriba-v0.4.2-session-crash-recovery.md`
- QA: `docs/manual-qa-v0.4.2.md`

**推定作業量**: 中

---

### 3.9 v0.4.3 — ターミナル名表示ルールのドキュメント化＆カレントディレクトリ名連動 【2026-09-19 新設、2026-09-20 完了】

**Scope**
- **既存ターミナル名表示ルールのドキュメント化 (仕様明文化)**:
  - ターミナル名のデータ管理構造 (`TerminalSpec.name`、新規時初期値 `""`、`workspace.toml` 永続化/復元)
  - シェルからの `OSC 0` / `OSC 2` エスケープシーケンスによる動的更新メカニズム (`App::sync_terminal_names`、`!title.is_empty()` フィルタ)
  - UI 5 箇所での表示条件とフォーマット:
    1. Sidebar (`TerminalListItem`): 所属プロジェクト展開時、1行リストアイテム (middle-elision)
    2. PreviewCarousel (`PreviewCard`): アクティブプロジェクト所属かつカルーセル可視内、カードヘッダー (clip)
    3. MainTerminalContainer (`name_pill`): アクティブターミナル、ヘッダーピル (middle-elision)
    4. ToastNotification: 異常終了時、`⚠ {terminal_name}`
    5. CloseTerminal modal: 削除確認時、`Close "{terminal_name}"?`
- **カレントディレクトリ変化時のディレクトリ名自動反映 (Cwd-to-Name sync)**:
  - ターミナル内でカレントディレクトリが変化した際 (OSC 7 cwd tracking による検知)、そのディレクトリ名 (パス末尾のフォルダ名 / basename) をターミナル名として表示に反映
  - ルートディレクトリ (例: `C:\` や `/`) やドライブ直下などのエッジケース表示
  - 明示的タイトル設定 (`OSC 0/2` による `title my-task` やシェル独自タイトル) と cwd 由来の名前の優先順位・相互作用ポリシーの整理
  - `workspace.toml` 永続化との整合性
- **QA 補正とエッジケース解消**:
  - `TerminalSpec::display_name` による UI 描画の一元化と `is_pathlike_title` による `.exe` / パス文字列の抑制・復元時修復
  - `Terminal::take_title_update` による消費型イベント通知モデル（同一カスタムタイトルの再反映担保）
  - シェルプロンプト連動（PowerShell `$Host.UI.RawUI.WindowTitle` / WSL `printf '\e]0;...\a'`）による ConPTY 内部タイトル同期と重複排除解消

**依存関係**: v0.3.2 (OSC 7 cwd tracking 基盤) および既存の `sync_terminal_names` / `sync_terminal_cwds`  
**Branch**: `feature/v0.4.3-terminal-naming` 単一 (MEMORY [`feedback_feature_branch_workflow`](../../../.claude/projects/C--Users-yoichiro-projects-noriba/memory/feedback_feature_branch_workflow.md) 準拠)  
**成果物**
- spec: [`docs/superpowers/specs/2026-09-19-noriba-v0.4.3-terminal-naming-design.md`](2026-09-19-noriba-v0.4.3-terminal-naming-design.md)
- plan: [`docs/superpowers/plans/2026-09-20-noriba-v0.4.3-terminal-naming.md`](../plans/2026-09-20-noriba-v0.4.3-terminal-naming.md)
- QA: [`docs/manual-qa-v0.4.3.md`](../manual-qa-v0.4.3.md) (16 項目全件合格)

**Status**: ✅ 2026-09-20 完了 (`v0.4.3`)  
**作業量実績**: 小〜中 (仕様ドキュメント化 + cwd_sync 拡張 + 単体・統合テスト + QA フィードバック対応 + manual QA)

---

### 3.10 v0.4.4 — ベル対応 (Visual & Audio Bell) 【2026-09-19 新設、2026-09-21 完了】

**Scope**
- **ベル受信イベントのハンドリング拡張**:
  - 現状の `tracing::info!` ログ出力のみから、ユーザーへの能動的フィードバック（音声・視覚）への拡張
  - アクティブターミナルだけでなく、バックグラウンドセッションでの BEL (0x07) 受信の確実な検知とディスパッチ
- **音声ベル (Audio Bell)**:
  - Windows API (`MessageBeep(MB_OK)` 等) によるシステムビープ音再生
- **視覚ベル (Visual Bell)**:
  - 画面またはアクティブターミナル領域の一瞬のフラッシュ（120ms 白オーバーレイフェード描画）
  - ウィンドウ非アクティブ時やバックグラウンドセッション時のタスクバー点滅 (`FlashWindowEx`)
  - バックグラウンドターミナルでのベル発生時、Sidebar リストアイテムや PreviewCard へのベルインジケータ表示（未読ベルの可視化）
- **設定 UI (`settings.toml` / Terminal Settings modal)**:
  - ベル動作モード（All / Audible / Visual / Off）の設定
  - `settings.toml` 永続化と Terminal Settings modal への設定項目追加 (540×520 2カラムレイアウト、マウス循環およびキーボード `←`/`→`/`1..4` 制御)

**依存関係**: v0.4.0 (Terminal Settings modal 基盤)
**Branch**: `feature/v0.4.4-bell-notification` 単一 (MEMORY [`feedback_feature_branch_workflow`](../../../.claude/projects/C--Users-yoichiro-projects-noriba/memory/feedback_feature_branch_workflow.md) 準拠)
**成果物**
- spec: [`docs/superpowers/specs/2026-09-20-noriba-v0.4.4-bell-notification-design.md`](2026-09-20-noriba-v0.4.4-bell-notification-design.md)
- plan: [`docs/superpowers/plans/2026-09-20-noriba-v0.4.4-bell-notification.md`](../plans/2026-09-20-noriba-v0.4.4-bell-notification.md)
- QA: [`docs/manual-qa-v0.4.4.md`](../manual-qa-v0.4.4.md) (9 項目全件合格)

**Status**: ✅ 2026-09-21 完了 (`v0.4.4`)
**作業量実績**: 小〜中 (Win32 API 連携 + フラッシュ描画 / インジケータ + 2カラム Modal UI + gallery 実装 + 9項目 manual QA)

---

### 3.11 v0.4.5 — コードベースリファクタリング (長大ファイルのモジュール分割・関心の分離) 【2026-09-19 新設、2026-09-21 完了】

**Scope**
- **1,000行超の長大ファイルの責務分析とモジュール分割**:
  - `crates/noriba-terminal/src/terminal.rs` (~3,985行):
    - コアエミュレーション (`Terminal` struct, state, cursor)
    - 画面バッファ・行/セル操作 (`buffer`, `row`, `cell`, `scrollback`)
    - エスケープシーケンスハンドラ (VT/CSI/OSC/DSR handlers)
    - ユニットテスト (`mod tests` ~1,580行) の外部テストファイル (`terminal/tests.rs` 等) 分離
  - `crates/noriba-gui/src/app.rs` (~3,289行):
    - `App` コアライフサイクル (初期化、メインループ)
    - 入力イベントルーティング (マウス、キーボード、ドラッグ＆ドロップ)
    - セッション・プロジェクト同期 / ライフサイクル
    - タイマー / アニメーション管理
    - インラインテスト群の外部ファイル化
  - `crates/noriba-gui/src/widget_tree/draw.rs` (~1,865行):
    - UI コンポーネント別 (Sidebar, PreviewCarousel, MainTerminal, Modal, Toast 等) の描画モジュール分離
  - `crates/noriba-gui/src/window.rs` (~1,397行):
    - Win32 ウィンドウ基盤と `wndproc` メッセージカテゴリ別ディスパッチャ（マウス、キーボード、D&D、システム/ウィンドウ状態、IME 等）の関数/モジュール分離
  - `crates/noriba-gui/src/state/modal.rs` (~1,148行):
    - 共通モーダルステートマシンと個別モーダル定義（New/Rename/Delete Project, Close Terminal, Exit App, ShellPicker 等）のサブモジュール化 (`modal/` ディレクトリ配下へ分割)
  - `crates/noriba-gallery/src/viewer/modal_sections.rs` (~1,074行):
    - ギャラリービューア内モーダルプレビューセクションの分割
- **公開 API 互換性の維持**:
  - 各クレート・モジュールのルートで `pub use` による re-export を徹底し、他モジュール・クレートからの参照パス互換性を最大限維持
- **テスト網羅性と動作リグレッションの完全防止**:
  - 既存のすべての単体テスト・結合テスト (`cargo test --workspace`) の継続通過を担保
  - 画面描画・入力・モーダル操作など基本動作の non-breaking を manual QA で検証

**依存関係**: v0.4.4 (機能追加を一巡終えたタイミングでのコード健全化)
**Branch**: `feature/v0.4.5-refactoring` 単一 (MEMORY [`feedback_feature_branch_workflow`](../../../.claude/projects/C--Users-yoichiro-projects-noriba/memory/feedback_feature_branch_workflow.md) 準拠)
**成果物**
- spec: [`docs/superpowers/specs/2026-09-21-noriba-v0.4.5-refactoring-design.md`](2026-09-21-noriba-v0.4.5-refactoring-design.md)
- plan: [`docs/superpowers/plans/2026-09-21-noriba-v0.4.5-refactoring.md`](../plans/2026-09-21-noriba-v0.4.5-refactoring.md)
- QA: [`docs/manual-qa-v0.4.5.md`](../manual-qa-v0.4.5.md) (8 項目全件合格)

**Non-goals**
- 新機能の追加や UI 仕様・振る舞いの変更 (純粋なリファクタリングに徹する)
- クレート境界の再編 (既存クレート構成は維持)

**Status**: ✅ 2026-09-21 完了 (`v0.4.5`)
**作業量実績**: 中〜大 (6 段階順次分割 + `platform/` OS 抽象化レイヤ新設 + Win32 API 呼び出しの `Window::*` メソッドカプセル化 + 全 automated baseline pass count 維持 + 8 項目 manual QA)

---

### 3.12 v0.4.6 — シェル統合 (OSC 133) によるセッション状態検知と UI 可視化 / コマンド完了通知 【2026-09-19 新設、2026-09-22 完了】

**Scope**
- **OSC 133 (FinalTerm Shell Integration / FTCS) エスケープシーケンスの受信・パース**:
  - `noriba-terminal` に OSC 133 パースハンドラを追加:
    - `OSC 133 ; A` (Prompt start: プロンプト描画開始)
    - `OSC 133 ; B` (Prompt end / Command line start: プロンプト表示完了、入力待ち開始) → 状態: `SessionStatus::Idle`
    - `OSC 133 ; C` (Command executed: Enter 押下、コマンド実行開始) → 状態: `SessionStatus::Running { start_time, command_line }`
    - `OSC 133 ; D [; <exit_code>]` (Command finished: コマンド終了・リターンコード通知) → 状態: `SessionStatus::Finished { exit_code, duration }`
    - `OSC 133 ; E [; <commandline>]` (Command line text 取得、オプション)
- **シェル起動時の自動フック注入 (Shell Integration Producer)**:
  - PowerShell 5.1 / 7: `prompt` 関数フック (既存の OSC 7 cwd tracking 注入と統合)
  - WSL (bash): `PROMPT_COMMAND` (プロンプト表示) ＋ `trap '...' DEBUG` (コマンド実行前フック)
  - WSL (zsh): `precmd_functions` (プロンプト前) ＋ `preexec_functions` (実行前) フック
  - cmd.exe: `prompt` による入力待ち検知のベストエフォート対応
- **UI 可視化 (Session Status UX)**:
  - **PreviewCard / Sidebar**:
    - 実行中ステータス表示 (⏳ スピナーアニメーション / 実行中アイコン、実行コマンド名または経過時間)
    - 入力待ち状態 (🟢 アイドルアイコン)
    - コマンド完了バッジ (成功: 緑チェック `exit 0` / エラー: 赤アイコン `exit != 0`)
  - **MainTerminal**:
    - ヘッダーバー (`name_pill` 隣等) でのセッション状態表示
- **バックグラウンドコマンド完了通知 (Background Task Completion)**:
  - 非アクティブなターミナルで実行中だったコマンドが終了した際 (`Running` → `Finished` 遷移時):
    - 画面右下トースト通知 (例: `✓ cargo build completed in 8.4s` / `⚠ npm test failed (exit 1)`)
    - ウィンドウ非アクティブ時のタスクバー点滅 (`FlashWindowEx`、v0.4.4 ベル基盤と連携)
    - `settings.toml` および Settings modal での通知有効/無効トグル
- **Backlog (§5.2) ブロック単位履歴 UI への布石データ構造** 【2026-09-22 v0.5.0 が Backlog へ降格に伴い表現調整】:
  - プロンプト・コマンド・出力の境界 (スクロールバック行範囲) をメタデータとして記録・保持するデータ構造の整備
  - 将来 §5.2 の「コマンドパレット / 履歴検索 / ブロック単位履歴」が復活した際の下地として保持

**依存関係**: v0.4.4 (通知・ベル基盤), v0.4.5 (リファクタリング後のモジュール構成)
**Branch**: `feature/v0.4.6-shell-integration` 単一 (MEMORY [`feedback_feature_branch_workflow`](../../../.claude/projects/C--Users-yoichiro-projects-noriba/memory/feedback_feature_branch_workflow.md) 準拠)
**成果物**
- spec: [`docs/superpowers/specs/2026-09-22-noriba-v0.4.6-shell-integration-design.md`](2026-09-22-noriba-v0.4.6-shell-integration-design.md)
- plan: [`docs/superpowers/plans/2026-09-22-noriba-v0.4.6-shell-integration.md`](../plans/2026-09-22-noriba-v0.4.6-shell-integration.md)
- QA: [`docs/manual-qa-v0.4.6.md`](../manual-qa-v0.4.6.md) (28 項目全件合格)

**Non-goals**
- コマンドパレットやブロック単位履歴 UI（v0.5.0 で実装）
- cmd.exe の完全なコマンド開始・終了検知（cmd.exe のアーキテクチャ制約による）

**Status**: ✅ 2026-09-22 完了 (`v0.4.6`)
**作業量実績**: 中 (OSC 133 パース + 各シェル注入スクリプト外部化 + セッション状態/通知パイプライン + UI ステータス表示 + 完了通知 + 28項目 manual QA + 性能閾値テスト3件)

---

### 3.13 v0.4.7 — 省電力・バッテリー最適化 (Power & Battery Optimization) 【2026-09-19 新設】

**Scope**
- **非アクティブ時・最小化時のカーソル点滅スレッド & 描画完全停止**:
  - ウィンドウフォーカス喪失時 (`WM_ACTIVATE` / `WM_KILLFOCUS`):
    - カーソル点滅スレッドからの `WM_NORIBA_BLINK` 送出を休止 (condvar による park) し、カーソルを steady (非点滅) 描画に固定
  - ウィンドウ最小化時 (`IsIconic(hwnd)` / `WM_SIZE` `SIZE_MINIMIZED`):
    - 一切の `InvalidateRect` および Direct2D 描画ループを完全バイパス
  - カーソル点滅設定 OFF (steady) 時:
    - 点滅スレッドを常時 park 状態にし、無駄な `WM_NORIBA_BLINK` 送出と毎秒 2 回のフル再描画を根絶
- **部分描画 (Dirty Rect / Partial Invalidation)**:
  - カーソル点滅時に `InvalidateRect(..., None, false)` でウィンドウ全体（Sidebar, 全 PreviewCards, MainTerminal）を無条件に再描画していた問題を解消
  - カーソルセル（または MainTerminal body_rect）のみの部分領域 invalidation に局所化し、GPU 描画負荷とメモリ帯域消費を激減
- **GPU 描画パイプラインの完全アイドル化**:
  - 入力・PTY 出力・アニメーションのないアイドル状態において、Direct2D / DXGI SwapChain への描画・Present 呼び出しを完全に停止し、CPU/GPU が低電力ステート（C-states / P-states）に深く滞留できるように改善
- **バッテリー駆動 (DC 電源) への追従 (Power Awareness)**:
  - `WM_POWERBROADCAST` による電源状態検知（AC / バッテリー）
  - バッテリー駆動時における不要なバックグラウンド再描画抑制や点滅レート自動調整

**依存関係**: なし (独立したパフォーマンス・省電力施策)
**Branch**: `feature/v0.4.7-power-optimization` 単一 (MEMORY [`feedback_feature_branch_workflow`](../../../.claude/projects/C--Users-yoichiro-projects-noriba/memory/feedback_feature_branch_workflow.md) 準拠)
**成果物**
- spec: `docs/superpowers/specs/YYYY-MM-DD-noriba-v0.4.7-power-optimization-design.md` (brainstorming 後に執筆)
- plan: `docs/superpowers/plans/YYYY-MM-DD-noriba-v0.4.7-power-optimization.md`
- QA: `docs/manual-qa-v0.4.7.md` (アイドル時 CPU/GPU 負荷およびバッテリー消費プロファイル計測)

**Non-goals**
- Direct2D レンダリングエンジンそのものの刷新
- Windows 以外のプラットフォームでの電源管理（macOS 等は Backlog §5.4 対象）

**推定作業量**: 小〜中 (Win32 メッセージハンドリング + タイマースレッド制御 + 部分描画領域絞り込み)

---

### 3.14 v0.4.8 — クラッシュ診断情報収集 (Crash Diagnostics) 【2026-09-23 新設、2026-09-25 完了】

**Status**: ✅ 2026-09-25 完了 (`v0.4.8`)。設計は [`docs/superpowers/specs/2026-09-24-noriba-v0.4.8-crash-diagnostics-design.md`](2026-09-24-noriba-v0.4.8-crash-diagnostics-design.md)、実装計画は [`docs/superpowers/plans/2026-09-24-noriba-v0.4.8-crash-diagnostics.md`](../plans/2026-09-24-noriba-v0.4.8-crash-diagnostics.md)、Manual QA 結果は [`docs/manual-qa-v0.4.8.md`](../../manual-qa-v0.4.8.md) (10 項目 all pass)、CLAUDE.md v0.4.8 段落参照。SDD subagent-driven 25 tasks + 3 fix rounds、opus final whole-branch review all findings addressed (I1/I2/M1/M2 fix commit + post-QA hotfix `write_volatile` 置換で QA-2 pass)。`cargo test --workspace` 1349 passed / 0 failed (baseline 1239 + 110 新規)、clippy `-D warnings` clean、fmt clean、3-Gate Completion all green で merge 済み。

**Scope**
- **パニック時のクラッシュレポート永続化**:
  - 現状の `install_panic_hook()` は `MessageBoxW` 表示 + stderr 出力のみで、ダイアログ閉了後に情報が失われる
  - パニック発生時に構造化クラッシュレポート (JSON) を `%APPDATA%\noriba\crash-reports\` ディレクトリに自動保存
  - レポート内容: パニックメッセージ、発生位置 (file:line)、完全なバックトレース (`std::backtrace::Backtrace`)、タイムスタンプ、noriba バージョン
  - ファイル名: `crash-{ISO8601-timestamp}.json` (タイムスタンプによるユニーク化)
  - 古いレポートの自動ローテーション (最新 N 件保持、デフォルト 20 件)
- **Windows ミニダンプ (.dmp) 自動生成**:
  - `dbghelp.dll` の `MiniDumpWriteDump` API によるプロセスメモリダンプの自動生成
  - ミニダンプタイプ: `MiniDumpWithDataSegs | MiniDumpWithHandleData | MiniDumpWithThreadInfo` (WinDbg / Visual Studio で事後解析可能な最小構成)
  - クラッシュレポートと同一ディレクトリに `crash-{timestamp}.dmp` として保存
  - ミニダンプ生成はベストエフォート (dbghelp.dll ロード失敗時は warn ログのみで続行)
- **アプリケーション状態スナップショット**:
  - クラッシュ時点の以下の情報をクラッシュレポートに含める:
    - ワークスペース構成 (プロジェクト数、セッション数、各セッションの状態 [Alive/Dead/Running/Idle])
    - 直近の PTY 出力 (各セッションの最終 N 行、デフォルト 50 行)
    - 直近のユーザー操作履歴 (最終 N イベント、デフォルト 100 件のリングバッファ: キー入力種別、マウスクリック位置、モーダル開閉、プロジェクト/セッション切替等)
    - `settings.toml` および `workspace.toml` の内容サマリ
- **システム環境情報の自動収集**:
  - OS バージョン (`RtlGetVersion`)、ビルド番号
  - GPU / ディスプレイアダプタ情報 (DXGI adapter description)
  - 物理メモリ / プロセスメモリ使用量 (`GlobalMemoryStatusEx` / `GetProcessMemoryInfo`)
  - DPI 設定、モニター構成 (解像度、スケーリング、マルチモニター配置)
  - Rust toolchain バージョン (コンパイル時埋め込み)
- **SEH (構造化例外処理) ハンドラ**:
  - Rust の `std::panic` が捕捉できない Windows SEH 例外 (access violation `EXCEPTION_ACCESS_VIOLATION`、stack overflow `EXCEPTION_STACK_OVERFLOW` 等) を `SetUnhandledExceptionFilter` で捕捉
  - SEH 例外発生時も上記と同様のクラッシュレポート + ミニダンプを生成
  - 例外コード、フォルト先アドレス、レジスタコンテキスト (instruction pointer) をレポートに含める
- **クラッシュレポート閲覧 CLI**:
  - `noriba --crash-reports` コマンドで `crash-reports/` ディレクトリ内の最近のレポート一覧を表示 (日時、パニックメッセージ要約、ミニダンプ有無)
  - `noriba --crash-reports --detail <filename>` で特定レポートの詳細表示
- **起動時クラッシュ通知**:
  - 前回プロセスが正常終了 (`WM_CLOSE` → `PostQuitMessage`) しなかった場合の検知 (PID ファイルまたはロックファイルベース)
  - クラッシュ後の初回起動時にトースト通知で「前回クラッシュが発生しました。クラッシュレポート: {path}」を表示
  - トースト CTA: [レポートフォルダを開く] / [無視]

**依存関係**: なし (既存 panic hook の拡張 + Win32 API のみ、新規 UI ウィジェットはトースト通知のみで v0.4.2 基盤を再利用)
**Branch**: `feature/v0.4.8-crash-diagnostics` 単一 (MEMORY [`feedback_feature_branch_workflow`](../../../.claude/projects/C--Users-yoichiro-projects-noriba/memory/feedback_feature_branch_workflow.md) 準拠)
**成果物**
- spec: `docs/superpowers/specs/YYYY-MM-DD-noriba-v0.4.8-crash-diagnostics-design.md` (brainstorming 後に執筆)
- plan: `docs/superpowers/plans/YYYY-MM-DD-noriba-v0.4.8-crash-diagnostics.md`
- QA: `docs/manual-qa-v0.4.8.md` (`--panic-test` による強制クラッシュ → レポート生成検証、SEH テスト、CLI 閲覧、起動時通知)

**Non-goals**
- 外部クラッシュレポーティングサービス (Sentry, Crashpad 等) への送信 (noriba はローカル完結、OSS 公開後に需要があれば opt-in テレメトリとして検討)
- GUI でのクラッシュレポートビューア (CLI 表示 + エクスプローラーでのフォルダ閲覧で十分)
- 自動リカバリ / ウォッチドッグプロセスによる再起動 (v0.4.2 のセッション単位クラッシュリカバリで対応済み、アプリ全体の再起動は将来課題)

**推定作業量**: 中 (panic hook 拡張 + MiniDumpWriteDump 連携 + 状態スナップショット収集 + SEH ハンドラ + CLI サブコマンド + 起動時検知/通知)

---

### 3.15 v0.4.9 — Windows GUI subsystem 化 (別コンソールウィンドウ抑止) 【2026-09-25 新設】

**背景と目的**
- `crate install` した `noriba.exe` を Explorer からダブルクリック、あるいは PowerShell / CMD から起動すると、noriba の GUI ウィンドウとは別に **空のコンソールウィンドウが 1 枚おまけで開いてしまう**
- 原因: Rust バイナリはデフォルトで Windows の **`console` subsystem** としてリンクされるため、GUI アプリでも必ずコンソールウィンドウがアタッチされる
- 洋一郎さんからの直接指摘 (2026-09-25): "noriba を crate install して exe を実行すると、noriba のウィンドウだけでなく、別のウィンドウも出てきてしまいます"
- **v0.4.8 までの CLI モード資産 (`--help` / `--version` / `--crash-reports [--detail]`) の stdout 出力は現行運用で活用されている** ため、subsystem 切り替えのみでは PowerShell 実行時に stdout が見えなくなり退行する。CLI モードの stdout を親コンソールへ吐く両立方針が必要

**Scope**
- **`#![windows_subsystem = "windows"]` の追加**:
  - `crates/noriba-gui/src/main.rs` 先頭 (現行 `#![cfg(target_os = "windows")]` の直後) に追加
  - Rust linker が GUI subsystem として PE ヘッダを生成し、Explorer 起動時の余分なコンソールウィンドウを完全に抑止
- **`AttachConsole(ATTACH_PARENT_PROCESS)` による親コンソール接続 (Pattern B)**:
  - `main()` 冒頭 (`tracing_subscriber::fmt().init()` より前) で呼び出し
  - PowerShell / CMD から起動された場合: 親コンソールの stdout/stderr にアタッチ成功 → `--help` / `--version` / `--crash-reports` の `println!` / `print!` および `eprintln!` (unknown_arg エラー) が親コンソールに正常表示される
  - Explorer からダブルクリックで起動された場合: 親コンソールが存在しないため Attach は失敗するが、その戻り値は無視 (GUI ウィンドウのみが起動される正しい挙動)
  - `AllocConsole` フォールバックは **意図的に行わない** (Explorer 起動時に強制的にコンソールを開くと、洋一郎さんの元の問題そのものに逆戻りする)
- **`crates/noriba-gui/Cargo.toml` の windows-rs feature 追加**:
  - `AttachConsole` / `ATTACH_PARENT_PROCESS` は `Win32::System::Console` モジュールに属する
  - 現行 `noriba-gui` の windows features に `"Win32_System_Console"` を 1 行追加
  - windows-rs `=0.62.2` の pin は維持 (ADR 0002 準拠)
- **CLI モード出力の担保 (実運用ワークフロー)**:
  - PowerShell から `noriba --help` / `noriba --version` / `noriba --crash-reports [--detail <name>]` を叩いたときに、v0.4.8 まで同様に stdout がターミナルに表示されること
  - `eprintln!` による `noriba: unknown argument` エラーメッセージも同様に親コンソール stderr へ流れること
- **tracing 出力 fallback**:
  - `NORIBA_TRACE_LOG=<path>` 環境変数指定時: これまでどおり指定ファイルへ書き込み (subsystem 変更の影響を受けない)
  - 未指定時: PowerShell 起動時は親コンソール stderr に流れる (`AttachConsole` 成功経路)、Explorer 起動時は消える (許容範囲、開発時は `cargo run` で Cargo が stderr を拾う既存ワークフロー継続)
- **バージョン bump**:
  - `crates/noriba-gui/Cargo.toml` の `version = "0.4.8"` を `"0.4.9"` に更新 (MEMORY [`feedback_release_version_bump_before_tag`](../../../.claude/projects/C--Users-yoichiro-projects-noriba/memory/feedback_release_version_bump_before_tag.md) 準拠、tag 前に確実に bump)

**依存関係**: なし (`crates/noriba-gui/src/main.rs` と `Cargo.toml` のみへのローカライズされた変更、他クレート・他モジュールへの波及なし)

**Branch**: `feature/v0.4.9-gui-subsystem` 単一 (MEMORY [`feedback_feature_branch_workflow`](../../../.claude/projects/C--Users-yoichiro-projects-noriba/memory/feedback_feature_branch_workflow.md) 準拠)

**成果物**
- spec: `docs/superpowers/specs/2026-09-25-noriba-v0.4.9-gui-subsystem-design.md`
- plan: `docs/superpowers/plans/2026-09-25-noriba-v0.4.9-gui-subsystem.md`
- QA: `docs/manual-qa-v0.4.9.md` (Explorer 起動 × 4 CLI モード網羅 + PowerShell 起動 × 4 CLI モード網羅 + tracing stderr 動作 + `NORIBA_TRACE_LOG` file 出力 + 既存 v0.4.8 機能の non-regression)

**Non-goals**
- `AllocConsole` による Explorer 起動時のコンソール強制表示 (元問題への逆行のため意図的に見送り)
- Windows manifest (`.manifest`) 経由の subsystem 宣言 (Rust の `#![windows_subsystem]` 属性で十分、manifest 追加は maintainer 負担増)
- CLI モード出力の GUI ウィンドウ内表示 (現行 `print!` / `println!` を tracing macro に置換等の刷新は範囲外、既存 CLI モード契約は不変)
- `.exe` メタデータ (`FileDescription` / `CompanyName` 等) の埋め込み (Windows resource 埋め込みは別 version 検討事項)
- SEH / panic hook 挙動の変更 (v0.4.8 で確立した crash diagnostics パイプラインは subsystem 変更に対して透明、影響なし)

**推定作業量**: 極小 (`main.rs` 2 行追加 + `Cargo.toml` feature 1 行追加 + version bump 1 行、実装本体は 5 行未満)

**Status**: ✅ 2026-09-25 完了 (`v0.4.9`)。設計は [`docs/superpowers/specs/2026-09-25-noriba-v0.4.9-gui-subsystem-design.md`](2026-09-25-noriba-v0.4.9-gui-subsystem-design.md)、実装計画は [`docs/superpowers/plans/2026-09-25-noriba-v0.4.9-gui-subsystem.md`](../plans/2026-09-25-noriba-v0.4.9-gui-subsystem.md)、Manual QA 結果は [`docs/manual-qa-v0.4.9.md`](../../manual-qa-v0.4.9.md) (16 項目 [14 機能 + 2 regression coverage] all pass)、CLAUDE.md v0.4.9 段落参照。opus final whole-branch review all findings addressed (Critical 1 + Important 1 + Minor 4 all fixed in commit `d88f04c`、Minor 2 as pre-existing Backlog rows in §5.3)。`cargo test --workspace` 1349 passed / 0 failed / 4 ignored (v0.4.8 baseline 完全維持)、clippy `-D warnings` clean、fmt clean、release build clean、3-Gate Completion all green で merge 済み。実装本体は 15 行 (main.rs) + Cargo.toml 2 行の極小 diff。**作業量実績**: 極小 (見積通り、コード変更は 5 分、QA & doc は数時間)。

---

### 3.16 v0.4.10 — キーボードショートカット体系の再設計 (mnemonic 統一) 【2026-09-25 新設】

**背景と目的**
- v0.3.6 で確立した shortcut inventory (Alt 群 5 + Ctrl+Shift 群 7 + Ctrl 単独群 1 = 計 13 + main.rs inline の Ctrl+Shift+V/C + Shift+PgUp/PgDn) は、修飾キー (Alt / Ctrl+Shift / Ctrl 単独) の使い分けが機能カテゴリと対応していない
  - Terminal 系操作が Alt (1..9, ←→) と Ctrl+Shift (T, W) の 2 群に分散
  - Project 系操作と Terminal 系操作が同じ Ctrl+Shift 群に混在
  - 矢印キー (Alt+←→ = terminal nav / Ctrl+Shift+←→ = project cycle) が同じキーで mod だけ違い、学習コストが高い
- 洋一郎さん (2026-09-25 決裁) により、**「全 shortcut を Ctrl+Shift 修飾に集約」する統一原則を確立し、mnemonic の一貫性を高める** 方針が固まった
- 副次目的:
  - Alt 修飾を shortcut 用途から完全撤退 → Alt 単独 key が PTY に完全開放され、shell 側の Alt+B/F (word navigation) / Alt+D (delete word) / Alt+. (yank last arg) が使えるようになる (bash / zsh / PSReadLine 標準機能)
  - macOS 対応 (v0.5.0-mac.4) での Cmd 主体 shortcut 導入時、Windows Ctrl+Shift → macOS Cmd への 1:1 対応が明確化 (cfg 分岐 hook 単純化)

**Scope**
- **統一原則**: 全 shortcut を `Ctrl+Shift+X` 修飾に集約
- **2 大例外 (慣習尊重、doc 明記)**:
  - `Ctrl+,` (Terminal Settings) → VS Code / Chrome / 一般アプリ慣習尊重で現状維持
  - `Shift+PgUp / PgDn` (scroll) → tmux / iTerm2 / Windows Terminal / bash 慣習尊重で現状維持
- **空間 mnemonic (arrow keys)**: 横 `←→` = terminal 前後 (小分類) / 縦 `↑↓` = project 前後 (大分類)
- **Delete key 正規化**: `Ctrl+Shift+Delete` (project delete) → `Ctrl+Shift+D` に変更、project 群 (N / R / D) の letter 三位一体で対称性向上
- **変更 6 shortcut**:
  1. `Alt+1..9` → `Ctrl+Shift+1..9` (SelectTerminalByIndex)
  2. `Alt+←` → `Ctrl+Shift+←` (FocusPrevTerminal、横=terminal)
  3. `Alt+→` → `Ctrl+Shift+→` (FocusNextTerminal、横=terminal)
  4. `Ctrl+Shift+←` → `Ctrl+Shift+↑` (CycleProjectPrev、縦=project)
  5. `Ctrl+Shift+→` → `Ctrl+Shift+↓` (CycleProjectNext、縦=project)
  6. `Ctrl+Shift+Delete` → `Ctrl+Shift+D` (DeleteActiveProject、letter 統一)
- **現状維持** (Ctrl+Shift 群、既に統一原則準拠): `Ctrl+Shift+T / W / N / R / V / C` (計 6)
- **実装変更**: `crates/noriba-gui/src/shortcut.rs` の `key_to_shortcut()` から Alt 群を完全削除 + Ctrl+Shift 群を拡張 (数字 / arrow 4 方向 / letter D 追加) + 全 unit test を新 mapping に沿って書き直し + 副次効果 (Alt PTY 開放) の regression coverage テスト追加
- **変更なし** (実装的に impact なし): `main.rs` (Ctrl+Shift+V/C / Shift+PgUp/PgDn は inline 処理で不変)、`app.rs::dispatch_shortcut` (`ShortcutAction` enum 経由の dispatch は不変)、workspace.toml / settings.toml (shortcut は runtime 判定で永続化なし)

**依存関係**: v0.3.6 (現行 shortcut inventory)、v0.4.5 (`platform/` 抽象化レイヤ、shortcut.rs は元々 pure Rust なので cfg-independent)

**Branch**: `feature/v0.4.10-shortcut-mnemonic` 単一 (MEMORY [`feedback_feature_branch_workflow`](../../../.claude/projects/C--Users-yoichiro-projects-noriba/memory/feedback_feature_branch_workflow.md) 準拠)

**成果物**
- spec: `docs/superpowers/specs/2026-09-25-noriba-v0.4.10-shortcut-mnemonic-design.md`
- plan: `docs/superpowers/plans/2026-09-25-noriba-v0.4.10-shortcut-mnemonic.md`
- QA: `docs/manual-qa-v0.4.10.md` (7 項目想定: 新 mapping 全 6 変更 shortcut / 既存 Ctrl+Shift 系 non-regression / 例外 shortcut non-regression / Alt PTY 完全透過 verify [bash Alt+B/F/D/.] / IME 変換中干渉なし / Modal focus trap non-regression / doc 反映確認)

**Non-goals**
- Alias 期間 (backwards compat) — 一発切替、旧 Alt shortcut への alias 提供なし (洋一郎さんは唯一のユーザー、pre-OSS)
- User-configurable keymap — Backlog §5.3 / v0.6.0+ (別 scope)
- Chord bindings (Ctrl+K Ctrl+X 等) — Backlog、需要明確化まで
- macOS Cmd mapping — v0.5.0-mac.4 で対応、v0.4.10 では Windows のみ
- v0.4.11 unified shell launch button (別 slot、mouse 経路と keyboard 経路の一元化は v0.4.11 で対応)
- ボタンのビジュアル刷新や settings modal での keymap 表示 — 別 version (documentation only は本 version 内で対応)

**推定作業量**: 極小 (`shortcut.rs` の pattern match 書換 + tests 全更新のみ、実装本体は 30 行未満想定)

**Status**: ✅ 2026-09-25 完了 (`v0.4.10`)。設計は [`docs/superpowers/specs/2026-09-25-noriba-v0.4.10-shortcut-mnemonic-design.md`](2026-09-25-noriba-v0.4.10-shortcut-mnemonic-design.md)、実装計画は [`docs/superpowers/plans/2026-09-25-noriba-v0.4.10-shortcut-mnemonic.md`](../plans/2026-09-25-noriba-v0.4.10-shortcut-mnemonic.md)、Manual QA 結果は [`docs/manual-qa-v0.4.10.md`](../../manual-qa-v0.4.10.md) (8 categories × 20 items all pass)、CLAUDE.md v0.4.10 段落参照。SDD (subagent-driven-development skill) 経由で 3 tasks + 1 fix round (Task 3 plan defect: integration tests `shortcut_integration.rs` が旧 Alt bindings を hardcode、controller-side `cargo test --workspace` verification で発見、洋一郎さんの ruling で修復) + 1 final-review fix wave (opus 3 Minor all addressed: module doc v0.3.6→v0.4.10 note + enum banner "Alt-modified"→"Ctrl+Shift-modified" + 冗長 test `ctrl_shift_arrows_no_longer_cycle_project` 削除)。opus final whole-branch review = Ready to merge (Critical 0 / Important 0 / Minor 3 all fixed in commit `23fa65d`)。`cargo test --workspace` 1357 passed / 0 failed / 4 ignored (v0.4.9 baseline 1349 + 8 net = shortcut.rs 新規 6 + Task 2 -4+5 + Task 3 +2 + Task 7 -1 = +8)、clippy `-D warnings` clean、fmt clean、release build clean、20 項目 manual QA all pass、3-Gate Completion all green で merge 済み。実装本体は `shortcut.rs` の pattern match 書換 30 行未満 + Cargo.toml version bump のみ、他クレート/他ファイル波及なし。**作業量実績**: 極小 (見積通り)。

---

### 3.17 v0.4.11 — ターミナル追加ボタンの統合 (3 pill → 単一 "+" ボタン + ShellPickerModal) 【2026-09-24 新設、2026-09-25 v0.4.9 → v0.4.10 → v0.4.11 リナンバー (2nd pass で v0.4.10、4th pass で v0.4.10 shortcut 見直しに slot を譲って v0.4.11)】

**背景と目的**
- 現状、ProjectHeaderBar の右側には `NEW_TERMINAL_SHELLS` (PS5 / PS7 / WSL) の 3 つの pill が並び、クリックで直接 `WidgetAction::NewTerminal(shell)` を dispatch して即 spawn している
- 一方、v0.3.6 で導入された `Ctrl+Shift+T` キーボードショートカット経路は ShellPickerModal (PS5/PS7/WSL + `1`/`2`/`3` 数字キー即確定 + `last_spawned_shell` initial focus + Enter 確定) を起動する
- **同一の "新規ターミナルを追加" というユーザー意図に対して、mouse 経路と keyboard 経路で二重の UX が並立している状態を解消する**
- 副次目的:
  - 将来的な Backlog §5.4 (macOS 対応) 時の shell リスト分岐 hook を集約
  - 将来的な Backlog §5.1 (SSH / fish / nushell / cmd.exe first-class) 追加時のヘッダ横幅圧迫を回避
  - ProjectHeaderBar 右側スペースの節約 (プロジェクト名表示可読領域の拡張余地)

**Scope**
- **単一 "+" IconButton の追加**:
  - Material Symbols `add` (Unicode `\u{e145}`) アイコンを持つ単一 IconButton を新規追加
  - 配置は現行 3 pill と同一位置 (ProjectHeaderBar 右側) にそのまま置換 (レイアウト計算・スロット定義の変更を最小化)
  - hover / press 状態のフィードバックは既存 IconButton primitive を再利用
- **クリック時に ShellPickerModal を起動**:
  - 新規 `WidgetAction::OpenShellPicker` (仮称) を dispatch → v0.3.6 で確立した Modal 起動フックに合流
  - キーボード `Ctrl+Shift+T` 経路と mouse 経路が完全に同一の Modal 起動フローに一元化される
  - Modal 内の既存挙動 (`last_spawned_shell` initial focus / Enter 確定 / 数字キー `1`/`2`/`3` 即確定 / Esc close / focus trap) は全て変更なしで継承
- **既存 3 pill 実装の削除**:
  - `NEW_TERMINAL_SHELLS` 定数 (現状 `widget_tree/draw.rs` に配置) の削除
  - `WidgetAction::NewTerminal(shell)` の直接 dispatch 経路の削除 (Modal 経由に一本化)
  - 上記に伴う hit_test / dispatch matrix のテスト更新
- **shell リスト provider の集約 (macOS 対応 hook 準備)**:
  - shell 種別リスト定義を ShellPickerModal 内 (もしくは `state/shell_choice.rs` の provider 関数) に集約し、将来の `#[cfg(target_os = "windows")]` / `#[cfg(target_os = "macos")]` 分岐箇所を単一化
  - 本 v0.4.11 では macOS 実装そのものは行わず、集約による分岐 hook 準備のみ
- **アクセシビリティ / tooltip**:
  - "+" ボタンの accessible name (仮: "新規ターミナル")
  - tooltip primitive 実装は本 version のスコープ外 (別 version)

**依存関係**: v0.3.6 (ShellPickerModal + `last_spawned_shell` persist + 数字キー即確定), v0.4.5 (`platform/` OS 抽象化レイヤ), 既存 IconButton primitive / Modal 基盤

**Branch**: `feature/v0.4.11-unified-shell-launch` 単一 (MEMORY [`feedback_feature_branch_workflow`](../../../.claude/projects/C--Users-yoichiro-projects-noriba/memory/feedback_feature_branch_workflow.md) 準拠)

**成果物**
- spec: [`docs/superpowers/specs/2026-09-26-noriba-v0.4.11-unified-shell-launch-design.md`](2026-09-26-noriba-v0.4.11-unified-shell-launch-design.md)
- plan: [`docs/superpowers/plans/2026-09-26-noriba-v0.4.11-unified-shell-launch.md`](../plans/2026-09-26-noriba-v0.4.11-unified-shell-launch.md)
- QA: [`docs/manual-qa-v0.4.11.md`](../../manual-qa-v0.4.11.md)

**Non-goals**
- Split-button (last_spawned_shell アイコン + `▾` chevron の 2-in-1 ボタン) — 実装複雑度に対する UX 恩恵が薄いため、v0.4.11 では採用せず。将来需要が明確化した時点で別 version 送り
- Tooltip primitive の実装 — 新規 primitive 追加は v0.4.11 スコープ外
- shell backend の追加 (SSH / fish / nushell / cmd.exe first-class) — §5.1 Backlog のまま、OSS 公開後の user demand 3件以上で復活判定
- macOS 対応そのものの実装 — §5.4 Backlog のまま、本 v0.4.11 では provider 集約による分岐 hook 準備のみ
- ボタンのビジュアル選択肢 B (split-button) / C (tooltip 付き) — brainstorming 前に洋一郎さん決裁済み (2026-09-24)、選択肢 A (シンプル "+" アイコン) 単独で確定 (QA 中に Filled スタイル昇格)

**推定作業量**: 小 (pill 削除 + 単一 IconButton 追加 + 既存 ShellPickerModal 起動フックへの合流のみ、新規 UI primitive の追加なし、既存 v0.3.6 Modal 挙動の変更なし)

**Status**: ✅ 2026-09-26 完了 (`v0.4.11`)。設計は [`docs/superpowers/specs/2026-09-26-noriba-v0.4.11-unified-shell-launch-design.md`](2026-09-26-noriba-v0.4.11-unified-shell-launch-design.md)、実装計画は [`docs/superpowers/plans/2026-09-26-noriba-v0.4.11-unified-shell-launch.md`](../plans/2026-09-26-noriba-v0.4.11-unified-shell-launch.md)、Manual QA 結果は [`docs/manual-qa-v0.4.11.md`](../../manual-qa-v0.4.11.md) (11 項目 all pass)、CLAUDE.md v0.4.11 段落参照。SDD 経由で 4 tasks (Task 1: noriba-gallery + ボタン / Task 2: Provider & ShellPickerModal / Task 3: WidgetId & dispatch / Task 4: version bump & QA) + Gate 2 review fix (ModalFormView dynamic Vec<ButtonView> & non-Windows fallback) + 手動 QA フィードバック対応 (洋一郎さん指示による + ボタンの Filled スタイル昇格でティールチップ付与)。`cargo test --workspace` 1357 passed / 0 failed / 4 ignored、clippy `-D warnings` clean、fmt clean、release build clean、3-Gate Completion all green で merge 済み。**作業量実績**: 小 (見積通り)。

---

### 3.18 v0.5.0-mac.0 — macOS Phase 0: 技術検証 PoC (Technology Spike / 意思決定ゲート) 【2026-09-25 新設、4th pass で §3.16 → §3.18 リナンバー (v0.4.9 rebase 時に生じた重複 §3.16 の解消 + v0.4.10 shortcut 見直し挿入)、5th pass で 2026-09-25 同日完了 ✅】

**Status**: ✅ **2026-09-25 完了** (`v0.5.0-mac.0` release tag)、Mini-gate approval `ee7dae1`、Full-gate approval `814bc76`。**全 7 spike Pass、PIVOT trigger 0 件**。Findings: [`../spikes/2026-09-25-macos-tech-poc-findings.md`](../spikes/2026-09-25-macos-tech-poc-findings.md)、Decision: [`../decisions/2026-09-25-macos-poc-gate-decision.md`](../decisions/2026-09-25-macos-poc-gate-decision.md)、spike code archive: `archive/spike-macos-tech-poc-2026-09-25` tag。

**主要 finding sample**: 🎉 Metal partial redraw が macOS で動作 (Windows v0.4.7 と対称の positive difference、v0.5.0-mac.5 で採用可)。⚠️ NSTextInputClient conform だけでは何も起きない、`-interpretKeyEvents:` forward 必須 (v0.5.0-mac.1 Foundation で組み込み方針確立)。

以下は当初 spec 内容 (履歴保存):



**背景と目的**
- macOS 対応は noriba 史上最大規模の開発であり、設計書 [`2026-09-23-noriba-macos-support-design.md`](2026-09-23-noriba-macos-support-design.md) §5 に **未検証の Open Question が 7 つ**残っている:
  - Q1: `objc2` バインディング (直接 vs `winit` 経由)
  - Q2: CoreText と DirectWrite のフォントメトリクス差異 (line-height / ascent / descent / CJK・絵文字 wide 判定食い違い)
  - Q3: CI/CD における Apple Developer 秘密鍵運用
  - Q4: titlebar / traffic light UX (標準 vs 完全カスタム)
  - Q5: `FLIP_SEQUENTIAL` (Win) と Metal drawable の partial redraw semantics 非対称性
  - Q6: VoiceOver / NSAccessibility 対応工数
  - Q7: `dirs` crate 依存追加タイミング
- **Phase 1 の抽象化 (`RenderBackend` / `TextLayoutEngine` trait) は Metal/CoreText の実際の API 形状を知らないと空振る可能性が高い** — 実際に触ってから抽象を切るのが唯一の正解
- **macOS 対応自体を再判断できる意思決定ゲート**として位置付け、PoC 結果次第で: (a) 設計変更 (アプローチB: wgpu/Skia 採用等) / (b) スコープ縮小 / (c) macOS 対応延期 の分岐を許容

**Scope (分割 spike 方式、案B)**

各技術要素を **独立の tiny sample program** として検証。統合 spike ではなく分離することで、問題箇所の切り分けと撤退判断が明確化する:

| Spike | 検証対象 | ゴール |
|---|---|---|
| spike-01 | **`NSWindow` + イベントループ** | `NSApplication` + `NSWindow` を Rust (`objc2`) から立ち上げ、close ボタンで終了できる |
| spike-02 | **`CAMetalLayer` + 矩形描画** | `NSView` に `CAMetalLayer` を attach、`MTLDevice` + `MTLCommandQueue` で色付き矩形を 1 個 draw |
| spike-03 | **CoreText グリフ描画** | 英数字 / CJK (漢字/かな) / 絵文字 (Apple Color Emoji) を `CTFont` + `CTLine` で描画、`unicode-width` との wide 判定食い違いを実測記録 (Q2) |
| spike-04 | **`portable-pty` unix backend** | `openpty` + zsh を fork、`Session::pump` 相当のループでシェルと対話 (`ls` / `echo` / Ctrl+C) |
| spike-05 | **`NSTextInputClient` + IME** | 日本語入力 marked text の受け取り (`hasMarkedText` / `markedRange` / `setMarkedText:selectedRange:replacementRange:`)、変換確定文字列の反映、`firstRectForCharacterRange:actualRange:` の追従 |
| spike-06 | **Metal partial redraw** | `CAMetalLayer.framebufferOnly = false` + 明示 blit で、前フレーム内容を保持したまま特定領域のみ再描画する挙動を確認 (v0.4.7 の Windows partial invalidate 撤回の轍を踏まないため、Q5) |
| spike-07 | **`.app` bundle + `codesign` + `notarize` dry-run** | 手作りの最小 `.app` を build、Developer ID 証明書取得 (もしくは self-signed で代替)、`codesign --options runtime` 実行、`xcrun notarytool submit --dry-run` 相当の疎通確認 (Q3) |

**各 spike の完了基準**
- 動作を実機 (Apple Silicon Mac + macOS 14+) で確認
- **`docs/superpowers/spikes/2026-XX-XX-macos-tech-poc-findings.md`** に findings レポート (成功/失敗 / 想定と実測の差 / 次 phase への示唆 / 学んだ macOS API の癖) を集約
- **NG の spike があった場合**: (i) 深掘り可能性を評価、(ii) 代替技術の spike を追加、(iii) 撤退が妥当なら **§4 で macOS 対応自体を再判断**

**意思決定ゲート**

全 spike 完了後、以下の 3 択を明示的に判断:
1. **GO (現行方針で継続)**: 全 spike 成功 or 些細な調整のみ → v0.5.0-mac.1 (Foundation) 着手
2. **PIVOT (設計方針変更)**: 一部 spike で致命的問題 → 設計書を revise (例: `objc2` 断念 → `winit` へ切替、Metal 直叩き断念 → wgpu 経由へ切替、`NSTextInputClient` 不完全 → IME 対応スコープ縮小) → v0.5.0-mac.1 を revise 後着手
3. **ABANDON (macOS 対応延期)**: 複数 spike で致命的問題 → §4 中期版から macOS 対応を後退させ Backlog §5.4 へ戻す判断も許容

**Non-goals (v0.5.0-mac.0)**
- 統合ターミナル 1 画面の組み立て (v0.5.0-mac.2 で initial integration として実施)
- `RenderBackend` / `TextLayoutEngine` trait 設計 (v0.5.0-mac.1 で PoC 学びを反映して確定)
- noriba 本体の workspace への spike コード取り込み (spike は捨てるコード、`spike/macos-tech-poc` ブランチ限定)
- 完璧な実装品質 (feasibility 検証が目的、production quality は不要)

**依存関係**: なし (v0.4.9 完了を待たずに開始可能)  
**Branch**: `spike/macos-tech-poc` (long-lived、各 spike は `spike-XX/` サブディレクトリで分離)  
**成果物**:
- 各 spike の tiny Rust program (`spike/macos-tech-poc/spike-{01..07}/`)
- **findings doc**: `docs/superpowers/spikes/2026-XX-XX-macos-tech-poc-findings.md` (各 spike のゴール / 実測 / 想定との差 / 次 phase 影響)
- **意思決定 doc**: `docs/superpowers/decisions/2026-XX-XX-macos-poc-gate-decision.md` (GO / PIVOT / ABANDON 判断とその根拠)

**推定作業量**: 中 (各 spike は小〜中、7 spike で合計 1〜2 週間程度想定 — Apple Silicon 実機作業に慣れる時間 + Developer ID 証明書取得のリードタイム含む)

---

### 3.19 v0.5.0-mac.1a — macOS Phase 1a: 周辺基盤 & クロスチェック Gate 【2026-09-25 新設 (旧 v0.5.0-mac.1)、3rd pass で §3.16 → §3.17、4th pass で §3.17 → §3.19 リナンバー (v0.4.10 shortcut 見直し挿入 + 重複 §3.16 解消)、2026-09-26 コード実測を受けて mac.1a (本節) / mac.1b (§3.20) に分割】

**Status**: ✅ **2026-09-26 完了** — 3-gate all green (`cargo test --workspace` 1386 passed / 0 failed / 4 ignored、clippy / fmt / `cargo check-mac` clean、opus whole-branch review → final fix wave 適用、14 項目 manual QA all pass [`docs/manual-qa-v0.5.0-mac.1a.md`])。

**背景と目的**
- noriba は Windows ネイティブターミナルとして高い完成度を築いてきた (Direct2D/DirectWrite/ConPTY/IMM32)
- macOS 対応の設計は [`2026-09-23-noriba-macos-support-design.md`](2026-09-23-noriba-macos-support-design.md) で確立済み (アプローチA: Metal + CoreText、Apple Silicon 専用、`platform/macos` レイヤ)
- 大規模開発のため 6 phase (`v0.5.0-mac.1` 〜 `v0.5.0-mac.6`) に分割し着手したが、mac.1 のコード実測 (`ctx: &ID2D1DeviceContext` 引数 68 箇所等) で描画抽象化が他作業と桁違いに重いと判明したため、2026-09-26 洋一郎さんの決裁で低リスク・先行 merge の **mac.1a** (本節) と高リスクの **mac.1b** (§3.20) に分割
- **v0.4.12 以降の Windows patch 枠と並走可能** な独立 feature branch で進行 (旧記述の「v0.4.9 `+` ボタン統合」は v0.4.11 として 2026-09-26 完了済み)

**Scope**: 詳細設計は [`2026-09-26-noriba-v0.5.0-mac.1a-foundation-design.md`](2026-09-26-noriba-v0.5.0-mac.1a-foundation-design.md) §1.2 を参照。要約すると、(1) クロスチェック Gate の新設 (`rust-toolchain.toml` に `aarch64-apple-darwin` target 追加 + `cargo check-mac` alias)、(2) `noriba-gui` の crate 全体 gate → モジュール単位 gate への移行と non-Windows stub `main`、(3) `noriba-gallery` の non-Windows dead code 3 件解消、(4) `noriba-pty` の OS 共通化 (`conpty.rs` → `native.rs`、`WindowsPty` → `NativePty`)、(5) `noriba-config` の `dirs` crate 経由 path 解決 (純粋関数 + 薄い wrapper)、(6) フォント default の platform 分岐 (Windows `Cascadia Mono` / macOS `Menlo`)、(7) macOS login shell 対応の型追加 (`ShellKind::Login` / `PersistedShellChoice::LoginShell` / `ShellChoice::LoginShell` / `NewTerminalShell::LoginShell`) と `resolve_login_shell` 純粋関数、(8) シェルの platform 可用性判定 (`is_available` / `platform_default`) と fallback、(9) `platform/macos/` 骨組み (9 ファイル、`todo!()` + PoC 由来の契約 doc comment) と objc2 系依存の macOS target 限定追加、(10) roadmap 本節の分割・訂正と CLAUDE.md 更新、を Windows セッション上で `aarch64-apple-darwin` へのクロスチェックのみで進める (macOS 実機不要)。

**Non-goals (v0.5.0-mac.1a)**
- macOS 実機での動作 (v0.5.0-mac.2)
- Metal / CoreText 実装 (v0.5.0-mac.2)
- AppKit / NSWindow / NSView の実装 (v0.5.0-mac.2)
- 新規 UI 機能追加 (純粋な抽象化とスケルトンのみ)
- `RenderBackend` / `TextLayoutEngine` / `FontLoader` trait 設計・実装、`ctx: &ID2D1DeviceContext` 68 箇所の置換、CoreText binding 選定 (→ mac.1b、§3.20)

**依存関係**: **v0.5.0-mac.0 (技術検証 PoC) の GO 判定** (PIVOT 判定の場合は本 phase のスコープも revise)、v0.4.5 (`platform/` OS 抽象化レイヤ)、v0.4.8 (crash diagnostics の privacy first pattern)  
**Branch**: phase 単位 `feature/mac-1a-foundation` (git worktree) → 3-gate green → main へ local merge (旧記述の長期 `feature/macos-support` は不採用。mac.1a は Windows 非破壊なので早期 merge が安全、mac.1b 以降は別 branch で継続)  
**Baseline 完全非破壊の担保**:
- `cargo test --workspace` 全 pass (v0.4.11 baseline 1357 passed / 0 failed / 4 ignored 維持 + 新規テスト分増加)
- clippy `--workspace --all-targets -- -D warnings` clean
- `cargo fmt --all --check` clean
- 🆕 `cargo check-mac` (= `clippy --workspace --all-targets --target aarch64-apple-darwin -- -D warnings`) clean
- Windows 側 manual QA smoke (`noriba` 起動 → 全 UI 表示 → 基本操作 → 終了) all pass

**成果物**
- spec: [`2026-09-26-noriba-v0.5.0-mac.1a-foundation-design.md`](2026-09-26-noriba-v0.5.0-mac.1a-foundation-design.md)
- plan: `docs/superpowers/plans/2026-09-26-noriba-v0.5.0-mac.1a-foundation.md`
- QA: `docs/manual-qa-v0.5.0-mac.1a.md` (Windows 側 non-regression 検証中心)

**推定作業量**: 中 (クロスチェック Gate 新設 + `noriba-gui` モジュール単位 gate 化 + `noriba-pty`/`noriba-config` 共通化 + `platform/macos/` 骨組み — 描画抽象化 [mac.1b] を含まないため mac.1 全体より軽量)

---

### 3.20 v0.5.0-mac.1b — macOS Phase 1b: 描画・テキスト抽象化 【2026-09-26 新設 (mac.1 分割の後半)】

**背景**: mac.1 のコード実測で `RenderBackend` / `TextLayoutEngine` / `FontLoader` trait 設計・実装 (`ctx: &ID2D1DeviceContext` 引数 68 箇所の置換を含む) が mac.1a の周辺基盤作業と桁違いに重いことが判明したため分離した高リスク後半フェーズ。詳細設計は mac.1a merge 後に brainstorming skill で起草する。

**Scope (mac.1a spec §1.2 「含まない (→ mac.1b)」より)**:
- `RenderBackend` / `TextLayoutEngine` / `FontLoader` trait 設計と実装
- `ctx: &ID2D1DeviceContext` 68 箇所の置換、gallery primitive / widget の trait 経由化
- `FontMetrics` の trait / struct 決定、`layout_line` の color 引数有無
- CoreText binding 選定 (servo 系 `core-text` vs objc2 系)
- `begin_partial_frame` の Direct2D 側 fallback 設計
- DirectWrite 側 Q2 font metrics 計測テスト

**依存関係**: v0.5.0-mac.1a merge

**Status**: ✅ **2026-09-27 完了** — 3-gate all green (`cargo test --workspace` 1450 passed / 0 failed / 5 ignored、clippy / fmt / `cargo check-mac` clean、snapshot gate 0 differing pixels on 34 scenes、opus whole-branch review → final fix wave `5bc257e` 適用、14 項目 manual QA all pass [`docs/manual-qa-v0.5.0-mac.1b.md`])。次 = v0.5.0-mac.2 (Initial integration)

---

### 3.21 v0.5.0-mac.2 — macOS Phase 2: Initial integration (統合ターミナル 1 画面 + 日本語 IME) 【2026-09-25 新設、2026-09-27 完了 ✅】

**Status**: ✅ **2026-09-27 完了** (`v0.5.0-mac.2`) — 3-gate all green (`cargo test --workspace` 100% pass [227+ tests], `cargo check-mac` clean, `cargo clippy --workspace --all-targets -- -D warnings` clean, `cargo fmt --all --check` clean, whole-branch code review Approved, 10 項目 manual QA all pass on Apple Silicon Mac [`docs/manual-qa-v0.5.0-mac.2.md`])。次 = v0.5.0-mac.3 (GUI コア統合)

**背景と目的**:
mac.1b で確立した `RenderBackend` / `Canvas` / `FontLoader` trait 等の抽象を、Apple Silicon Mac 実機上で実際に動作させる **initial integration**。独立 spike (mac.0) で検証した各技術要素（Metal, CoreText, AppKit NSWindow/NSView, portable-pty Unix backend）を正式なプロダクションコードとして統合し、**「macOS 上で統合ターミナル 1 画面が立ち上がり、シェルとリアルタイムに対話できる」** 状態を達成する。さらに洋一郎さんとの協議により、`spike-05` の検証成果を活用して `NSTextInputClient` 日本語 IME を前倒しで完全統合。

**Scope**:
- `noriba-config`: macOS でのデフォルトフォントファミリー (`Menlo`) のテスト期待値を platform-agnostic に調整。
- `noriba-render::coretext`: `FontLoader` trait に適合する `CoreTextFontLoader` 実装 (`terminal_font`, `metrics`, `measure`, `system_families`)。
- `noriba-render::metal`: `MetalBackend`, `MetalFrame`, `MetalCanvas` の実装。MSL シェーダー（solid / textured）、パイプラインステートキャッシュ、グリフキャッシュ（正立 UV 座標）、透過アルファブレンド、中空枠線描画 (`stroke_rect`)。
- `noriba-gui`: AppKit `NSApplication`, `NSWindow` (1024×640 DIP, title "noriba"), `TerminalView` (`CAMetalLayer` layer hosting, `isFlipped` 左上原点座標系統一), `AppDelegate` (ウィンドウ閉鎖時の terminate)。
- PTY・入力・再描画ループ: `NativePty::spawn_with_wake` バックグラウンドスレッドからの wake 通知を GCD main queue (`dispatch2`) 経由でディスパッチ (`AtomicBool` wake 合体)、DSR/CPR レスポンス自動書き戻し（コマンド完了後のフリーズ完全解消）、`drawRect:` / `render` による Metal 描画ループ (`GridPainter` 連携)、ハイブリッド `keyDown:` 入力ルーティング（制御キー直接 PTY 送信＋通常文字 Cocoa IME 委譲）、シェル終了時のプロセス安全終了 (`exit 0`)。
- 日本語 IME 完全統合 (`NSTextInputClient` 11 メソッド): 未確定文字列 (`marked_text`) のインライン下線付きオーバーレイ描画 (`GridPainter::paint` composition 連携)、変換候補ウィンドウのカーソル直下スクリーン追従 (`firstRectForCharacterRange:actualRange:`)、確定文字列の PTY 送信 (`insertText:`)。

**成果物**:
- spec: [`docs/superpowers/specs/2026-09-27-noriba-v0.5.0-mac.2-initial-integration-design.md`](2026-09-27-noriba-v0.5.0-mac.2-initial-integration-design.md)
- plan: [`docs/superpowers/plans/2026-09-27-noriba-v0.5.0-mac.2-initial-integration.md`](../plans/2026-09-27-noriba-v0.5.0-mac.2-initial-integration.md)
- IME spec: [`docs/superpowers/specs/2026-09-27-noriba-v0.5.0-mac.2-ime-design.md`](2026-09-27-noriba-v0.5.0-mac.2-ime-design.md)
- IME plan: [`docs/superpowers/plans/2026-09-27-noriba-v0.5.0-mac.2-ime.md`](../plans/2026-09-27-noriba-v0.5.0-mac.2-ime.md)
- QA: [`docs/manual-qa-v0.5.0-mac.2.md`](../../manual-qa-v0.5.0-mac.2.md) (10 項目 all pass)

---

### 3.22 v0.5.0-mac.3 — macOS Phase 3: GUI コア統合 【2026-09-25 新設、2026-09-28 完了 ✅】

**Status**: ✅ **2026-09-28 完了** (`v0.5.0-mac.3`, ブランチ `feature/mac-3-gui-core`) — 3-gate all green (macOS `NORIBA_REQUIRE_METAL=1 cargo test --workspace` 1309 passed / 0 failed / 0 ignored、clippy / `cargo check-win` / fmt clean、Windows 実機 test + clippy pass、macOS QA-0〜21 + S-1〜8 / Windows W-1〜W-4 all pass [`docs/manual-qa-v0.5.0-mac.3.md`])。次 = v0.5.0-mac.4 (Cocoa UX)

**背景と目的**:
mac.2 の単一ターミナル画面統合を受けて、noriba の中核である **マルチターミナル・マルチプロジェクト GUI コア (`App`, Taffy `WidgetTree`, `HitTestMap`, `noriba-gallery` 描画パイプライン)** を Apple Silicon Mac 実機で完全統合するフェーズ。中間見直しレビュー (3 並列レビュアー + 改訂版への adversarial 検証) が旧 Task 5〜8 の Cocoa ⇔ `App` 接合部を実行不能と判定し、Rev.2 re-plan (commit `3401f6d`, D7〜D21) で仕切り直した。

**成果 (Rev.2 実行分)**:
- **共有 `InputRouter`** (`app/input/router.rs` + `InputHost` trait) を Windows bin の `Runner` から抽出し Windows/macOS 双方で使用 (Windows は挙動非破壊、実機で洋一郎さん検証済み)。
- **6b**: 非アクティブセッションも含む全セッションへの DSR/CPR write-back。
- **Task 7/8**: 実 macOS `Window` サービス群 (coalesced `RedrawScheduler`、condvar tick スレッド → GCD post、`NSPasteboard` クリップボード、テスト用 `Window::headless`) と `TerminalView` への `App` ホスティング (起動シーケンス / resize・DPI / focus・minimize・close、D8: exit 挙動を Windows と同一に統一)。
- **Task 9/10**: マウス / ホバー / ホイールおよびキーボード + `NSTextInputClient` を `InputRouter` 経由でルーティング (単一 `App` composition model)、`unmarkText` は Apple 契約どおり確定 (cancel ではない)。
- **Task 11 系 (品質)**: Metal LRU グリフキャッシュ、`VAlign::Top`、フォント weight、空クリップ処理、`MetalBackend::new` の `Result` 化。Gate 3 実機 QA で発覚した 4 件の不具合を mac.3 内で修正: Task 11c (`BottomRounded` の SDF discard クリップ, `611e774`)、Task 11d (PTY 256 KiB 背圧付き有界キュー + O(1) 消費、pump 最悪 78ms→0.79ms / Ctrl+C 後 backlog 68MiB→0, `bf93441`+`4824aab`)、Task 11e (ESC intermediate 解析 + DEC Special Graphics 罫線, `f4d9960`)、Task 11f (CoreText フォントファミリー列挙 248 件, `8d24c23`)。
- 新規 gate エイリアス `cargo check-win` (Mac ホストから Windows ターゲットを clippy 型検査)。
- Persistence は D9 により mac.3 では無効のまま (mac.4 で有効化予定)。

**成果物**:
- spec (Rev.2): [`docs/superpowers/specs/2026-09-28-noriba-v0.5.0-mac.3-gui-core-design.md`](2026-09-28-noriba-v0.5.0-mac.3-gui-core-design.md)
- plan: [`docs/superpowers/plans/2026-09-28-noriba-v0.5.0-mac.3-gui-core.md`](../plans/2026-09-28-noriba-v0.5.0-mac.3-gui-core.md)
- QA: [`docs/manual-qa-v0.5.0-mac.3.md`](../../manual-qa-v0.5.0-mac.3.md) (macOS 30 項目 + Windows 4 項目 all pass)

---

### 3.23 v0.4.13 — 文字選択の保持 (出力中も選択が解除されない) 【2026-09-29 新設・完了 ✅】

**Status**: ✅ **2026-09-29 完了** (ブランチ `feature/v0.4.13-selection-persist`、`main` から分岐。mac.4 とは独立) — 3-gate all green (`cargo test --workspace` 1505 passed / 0 failed / 5 ignored、clippy `-D warnings` / fmt / `cargo check-mac` clean、subagent コードレビュー Critical 0 件・指摘は全件対応、17 項目 manual QA all pass [`docs/manual-qa-v0.4.13.md`])

**背景 (洋一郎さんの実運用報告)**:
シェルが入力待ちのときは文字選択が安定するが、コマンド実行中は選択してもすぐ解除され、クリップボードにコピーできないことが多い。

**Root cause**:
`crates/noriba-terminal/src/terminal/mod.rs` の `Terminal::feed` が、PTY 出力のチャンク (空でないもの) を受け取るたびに無条件で `self.selection = None` していた。コマンド実行中はログ・プログレスバー・スピナーの出力が数十 ms 間隔で届くため、そのたびに選択が消える。さらに `update_selection` は選択が `None` だと何もしないので、ドラッグ途中に出力が挟まるとドラッグを続けても選択が復活せず、`Ctrl+Shift+C` 直前に出力が来るとコピーも失敗する。消していた理由は「scrollback 上限超過時の `pop_front` で選択の絶対行番号がずれる」対策で、コメントにあった「主要ターミナルも出力で選択を消す」は事実と異なる (Windows Terminal / iTerm2 は出力中も選択を保持する)。

**修正方針 (案 A、2026-09-29 洋一郎さん決裁)**:
1. `feed` での無条件クリアを撤去する。
2. `extend_buffer_by_one` の front eviction に合わせて選択の行番号を同じ数だけずらす (`cursor_row` / `viewport_top` と同じパターン)。どちらかの端点の行が追い出されたら選択を破棄する。
3. 代替スクリーンを抜けたとき (`?1049l`) も選択を破棄する (これまでは `feed` の全クリアに暗黙に依存していた)。resize (reflow) と代替スクリーンに入るときの破棄は既存のまま。
4. PTY に送るキー入力と IME 確定で選択を解除する (`Session::prepare_for_typing`)。これまでエコー出力の副作用で成り立っていた「打鍵で選択が外れる」挙動を明示化する (Windows Terminal と同じ)。コピー (`Ctrl+Shift+C`)・スクロール (`Shift+PgUp/PgDn`)・修飾キー単独では解除しない。
5. 同じ理由で、貼り付け / ファイル D&D (`send_as_paste`)、マウストラッキング中のアプリへ転送するクリック / ホイール (vim `mouse=a`、`less`、`htop` など、アプリ側の再描画で選択と中身がずれる) でも選択を解除する。
6. 画面全体の消去 (ED 2/3: `clear`、`watch`、再ビルド時に画面を消す dev server など) が選択行と重なったら選択を破棄する。scrollback だけにある選択は残す。

(5 と 6 は 2026-09-29 の subagent コードレビューの指摘で追加。QA-6 / QA-9 の手順も、キー入力による解除と区別できる形に修正した。)

**スコープ外 (Backlog 候補)**: 選択範囲のセルが部分的に上書きされたら破棄する alacritty 方式 (ED 0/1、EL、行単位の書き換えなど)。案 A の実運用後に必要なら検討する。

**影響範囲**: `noriba-terminal` (pure Rust) と `noriba-gui` の `Session` / `app/input/{keyboard,mouse,dnd}.rs` のみ。OS 非依存なので Windows / macOS 両方に効く。

**成果物**:
- QA: [`docs/manual-qa-v0.4.13.md`](../../manual-qa-v0.4.13.md)

---

### 3.24 v0.5.0-mac.4 — macOS Phase 4: Cocoa UX + IME 発展 【2026-09-25 新設、2026-09-29 完了 ✅】

**Status**: ✅ **2026-09-29 完了** (`v0.5.0-mac.4`, ブランチ `feature/mac-4-cocoa-ux`) — macOS `NORIBA_REQUIRE_METAL=1 cargo test --workspace` 1509 passed / 0 failed / 0 ignored、clippy / `cargo check-win` / `cargo check-mac` / fmt clean、Windows 中間チェックポイント (`7082b37`) + 最終 Windows QA (`675718b`) all pass、macOS M-1〜M-50 + M-12a all pass ([`docs/manual-qa-v0.5.0-mac.4.md`](../../manual-qa-v0.5.0-mac.4.md))。次 = v0.5.0-mac.5

**背景と目的**:
mac.3 で GUI コアが macOS で動いたのを受けて、noriba を「Cocoa アプリとして完成」させるフェーズ (洋一郎さん決定 Q1、1 フェーズ・1 spec)。7 本の柱 A〜G を SDD (subagent-driven-development) で 14 タスク + Windows 中間チェックポイント + whole-branch review fix wave として実行。

**成果**:
- **A. ⌘ ショートカット + Option as Meta**: `MOD_CMD` と `ShortcutScheme` (Windows `Ctrl+Shift+X` ↔ Mac `Cmd+X` の 1:1 ミラー、Mac では `Ctrl+Shift+X` を PTY へ)。`performKeyEquivalent:` がルーターに先問い合わせ (ルーターが唯一のキー窓口、Q10)。`[keyboard] option_as_meta = off / left / both` (既定 `left`、JIS ¥ は常に非 Meta、⌥←/→ は常に単語移動、モーダル表示中は Meta をスキップ)、Settings モーダル左下を Mac では Option セレクタに差し替え。
- **B. NSMenu**: noriba / Shell / Edit / View / Window。キー表示は shortcut 表から逆引き (`key_equivalent_for`)、`validateMenuItem:` → `App::menu_item_enabled`、クリップボード処理はルーターと共有 helper。
- **C. 安全終了**: ⌘Q / メニュー / Dock / ログアウト → `applicationShouldTerminate:` → `NSTerminateCancel` + `App::on_close_request` (✕ と同じ関数)、`post_quit` が `QUIT_CONFIRMED` を立てて `terminate:`。バックグラウンド / 最小化中はアプリを前面化して ExitApp モーダルを可視化。
- **D. 永続化**: 起動時読み込みを共有 `app/boot.rs` に抽出 (Windows 挙動不変、実機チェックポイントで確認)、macOS で workspace / settings を `~/Library/Application Support/noriba/` に保存。ウィンドウジオメトリは `settings.toml [window]` 統一 (`cocoa_geometry.rs`: 座標換算・画面外判定・zoom / full screen 追跡)。
- **E. Finder D&D**: `NSDraggingDestination` + `DropQuoting::PosixBackslash` (Windows 出力はバイト単位で不変)、受け入れ不可の場所では禁止カーソル。
- **F. IME 文節表示 (両 OS)**: `CompositionState.clauses` + `CompositionView`、文節境界に約 1 DIP の下線の隙間、注目文節はハイライト背景 (案 A)。macOS は `NSMarkedClauseSegment` / `NSUnderlineStyle`、Windows は `GCS_COMPCLAUSE`。
- **G. ShellPicker**: `new_terminal_plan` で候補 1 件なら即起動 (macOS)、`App::request_new_terminal` に入口を一本化。
- whole-branch review = "With fixes" (Critical 0 / Important 2 / Minor 7) → 1 fix wave (7 commits) → re-review 全件解消。見送った Minor と `event_loop.rs` 分割は §5.3 Backlog に記録。

**成果物**:
- spec: [`docs/superpowers/specs/2026-09-28-noriba-v0.5.0-mac.4-cocoa-ux-design.md`](2026-09-28-noriba-v0.5.0-mac.4-cocoa-ux-design.md)
- plan: [`docs/superpowers/plans/2026-09-28-noriba-v0.5.0-mac.4-cocoa-ux.md`](../plans/2026-09-28-noriba-v0.5.0-mac.4-cocoa-ux.md)
- QA: [`docs/manual-qa-v0.5.0-mac.4.md`](../../manual-qa-v0.5.0-mac.4.md) (macOS 51 項目 + Windows 20 項目 all pass)

### 3.25 v0.5.0-mac.5a — macOS Phase 5a: Feature parity (OS 境界) 【2026-09-29 新設 (旧 mac.5 の分割前半)、2026-09-30 完了 ✅】

**Status**: ✅ **2026-09-30 完了** (`v0.5.0-mac.5a`, ブランチ `feature/mac-5a-feature-parity`) — macOS `NORIBA_REQUIRE_METAL=1 cargo test --workspace` 1655 passed / 0 failed / 0 ignored、clippy / `cargo check-win` / `cargo check-mac` / fmt clean、macOS M-1〜M-47 (38 ✅ + 9 ➖ N/A: 外部ディスプレイ / fish / p10k / AC↔バッテリー) + Windows W-1〜W-17 all pass ([`docs/manual-qa-v0.5.0-mac.5a.md`](../../manual-qa-v0.5.0-mac.5a.md))。次 = v0.4.14 相当の VT scroll region 修正 (別ブランチ) → v0.5.0-mac.5b

**背景と目的**:
Windows で既に動いている「OS 境界の機能」を macOS に接続し、noriba を Mac の常用ターミナル品質にするフェーズ。共有パイプライン (OSC 133 / OSC 7 パーサ、SessionStatus、完了 toast、DEAD バッジ、blink park、最小化 Gate) は mac.3 時点で macOS でも動いており、欠けていたのは hook 注入・電源 probe・ベル・クラッシュ診断・画面構成変化といった macOS の端だけだった。描画系 (Q5 partial redraw / 遮蔽ウィンドウ / `CAMetalDisplayLink` / Metal shadow / SF Mono 判断) は桁違いに重いため mac.5b に分離 (洋一郎さん決定 Q1)。

**成果**:
- **0. `event_loop.rs` 分割**: `platform/macos/event_loop/{mod,pending,input_host,host,view,app_delegate,run}.rs` + `platform/macos/tests/` (behaviour-neutral、公開パス不変、単独レビュー済み)。Task 6 で `view.rs` の 1,000 行予算を守るため helper 本体を兄弟ファイル `event_loop/view_callbacks.rs` に配置。
- **A. シェル統合**: `PtySpec.env`、hook dir 共通化 (`shell_integration::hook_dir`)、zsh `.zshenv` shim + `noriba-integration.zsh`、bash `--rcfile` + `NORIBA_BASH_LOGIN` login エミュレート、`to_pty_spec(.., hook_dir)` の zsh / bash / その他 振り分け、`TERM_PROGRAM=noriba`、WSL wrapper の `ZDOTDIR` export (WSL zsh の `~/.zshenv` 漏れ修正。WSL zsh は `ZDOTDIR` 未設定 = native 既定で動くようになった)、OSC 7 percent-encode。zsh は `_noriba_precmd_mark` を `precmd_functions` 末尾に保ち + `zle line-init` fallback で p10k / oh-my-zsh でも PS1 マーク維持。bash は DEBUG trap が `PROMPT_COMMAND` でも発火して毎プロンプト余計な 133;E/C/D が出ていた v0.4.6 の不具合を `_noriba_bash_prompt_ready` で修正 (WSL にも効く)。`launch_spec` は hook ファイルが消えていたら `shell_integration::hook_dir_if_complete` で素の `-l` 起動にフォールバックする。
- **既知の制約 (文書化済み、kitty / Ghostty / VS Code と同等の妥協)**: `/etc/zshenv` が `ZDOTDIR` を設定していると shim が上書きされ無効化される / `exec zsh` で hook が外れる / ユーザーの DEBUG trap (bash-preexec, atuin) は置換される / bash ≥ 5.1 の配列 `PROMPT_COMMAND` は要素 0 のみ包む / bash の 133;E `cmd=` は `a; b` / `a | b` の最初の単純コマンドのみ / bash の `bind -x` widget (fzf Ctrl-R, atuin) が偽のコマンドを開始する / macOS の bash login エミュレートは non-login (`logout` 不可、`~/.bash_logout` 不実行、`shopt login_shell` off)。
- **B. 電源**: `platform/macos/power.rs` (IOKit AC/Battery、`power_source_from_type`) + `WindowState.low_power_mode` を spinner の 500ms 条件に追加 (`battery_defer_background_ticks` の意味を「省電力状態」に拡張、キー名不変)。
- **C. ベル / Dock / Finder**: `NSBeep`、`requestUserAttention` Informational (1 回バウンス)、`NSWorkspace` で reports folder を開く。
- **D. 画面構成変化**: `windowDidChangeScreen:` → `GeometryChanged` 再発行、`NSApplicationDidChangeScreenParametersNotification` → `cocoa_geometry::rescue_frame` でメイン画面中央へ救出。
- **E. クラッシュ診断**: `TriggerKind::Signal`、async-signal-safe signal handler (`PreparedCrashContext` + `AtomicPtr`、固定バッファ JSON、前ハンドラへのチェーン → `SIG_DFL` re-raise で `.ips` 維持)、`CRASH_IN_PROGRESS` で 1 crash → 1 report (panic hook は `claim_crash_in_progress` で claim を取り、勝った時だけ `CRASH_ONCE` に入る)、signal-only レポートは macOS 起動時に `crash::rotate_reports_on_startup` で rotate、実 SystemEnv、起動時 crash toast、`CFUserNotificationDisplayAlert`、`--native-crash-test` (両 OS)。制約: signal レポートは state snapshot を持たず、プロセス RSS は最後の context refresh 時点 (古い場合あり) / alternate signal stack を持たないスレッド (GCD / AppKit) のスタックオーバーフローでは JSON が出ない (`.ips` は出る)。
- **F. DEAD toast の signal 名**: `ProcessExitStatus.signal` (portable-pty の Display から `signal_from_display` で抽出) → `Dead { exit_code, signal }` → `crash_toast_subtitle`。Windows は表示・pixel snapshot とも不変。
- **QA で判明した既存不具合 (mac.5a 起因ではない)**: macOS で全画面アプリ (vim / less / htop / tmux) がスクロールしない。`noriba-terminal` に DECSTBM (`CSI r`)、IL/DL (`CSI L/M`)、SU/SD (`CSI S/T`)、RI/IND (`ESC M/D`)、ICH/DCH (`CSI @/P`) が未実装。Windows は ConPTY が画面を再描画するため隠れている (Windows の vim は確認済み OK)。**決定**: 別ブランチで v0.4.14 相当の VT 修正として対応 (§4 v0.4.14 行)、mac.5b より前。
- whole-branch review "With fixes" (Critical 0 / Important 1 / Minor 6) → fix wave 1 回 (`98e15e3`, `e567e31`, `0d65e43`, `3d0e8d2`, `884b3c0`) → re-review all addressed。post-QA fix `83acd69` (並行 panic で report が 0 件になる問題) も re-review clean。per-task fix round: Task 2 `da96d9f` [bash extdebug DEBUG-trap status + user PROMPT_COMMAND `$?`] / Task 3 `86c3dff` [e2e drain race, TERM_PROGRAM assert, English comments] / Task 4 `8e71561` [honest FFI smoke tests, post-install re-probe, kCFRunLoopCommonModes] / Task 8 `ece6294` [raw errno in handler, stack-overflow chaining test]。

**成果物**:
- spec: [`docs/superpowers/specs/2026-09-29-noriba-v0.5.0-mac.5a-feature-parity-design.md`](2026-09-29-noriba-v0.5.0-mac.5a-feature-parity-design.md)
- plan: [`docs/superpowers/plans/2026-09-29-noriba-v0.5.0-mac.5a-feature-parity.md`](../plans/2026-09-29-noriba-v0.5.0-mac.5a-feature-parity.md)
- QA: [`docs/manual-qa-v0.5.0-mac.5a.md`](../../manual-qa-v0.5.0-mac.5a.md) (macOS 47 項目 [38 ✅ + 9 ➖ N/A: 外部ディスプレイ M-21〜M-24・M-43、fish M-7、oh-my-zsh / p10k M-4・M-45、AC↔電池 M-12] + Windows 17 項目 all pass)

---

### 3.26 v0.4.15 — マウスだけでコピー / ペースト (選択したら自動コピー + 右クリックで貼り付け) 【2026-09-30 新設、2026-09-30 完了 ✅】

**Status**: ✅ **2026-09-30 完了** (ブランチ `feature/v0.4.15-mouse-clipboard`) — Windows ホストの `cargo test --workspace` 1,886 passed / 0 failed / 6 ignored、fmt / clippy `-D warnings` / `cargo check-mac` clean、Mac 実機の自動ゲート pass。9 件の task review approved、whole-branch review (opus) "With fixes" (Critical 0 / Important 0 / Minor 9) → fix wave 1 回 → re-review で fix wave 内の Important 1 件 (mouse move で `dragging` を下ろす自動回復が、macOS で遅れて届く `mouseDragged:` のせいで自動コピーを取りこぼす) → 洋一郎さんの判断でその自動回復を外した。手動 QA macOS M-1..M-17 + Windows W-1..W-18 all pass ([`docs/manual-qa-v0.4.15.md`](../../manual-qa-v0.4.15.md))。以下の「現状」「brainstorming で決めること」は着手前の記録で、決定内容は spec にある。

**背景 (洋一郎さんの要望)**:
今はコピーが `Ctrl+Shift+C` (macOS `⌘C`)、貼り付けが `Ctrl+Shift+V` (macOS `⌘V`) か Edit メニューで、マウスで選んだ後にキーボードへ手を戻す必要がある。コピーと貼り付けをもっと手軽にしたい。

**スコープ**:
1. **選択したら自動コピー (copy on select)**: マウスのドラッグで文字列を選んでボタンを離したら、すぐに選択した文字列をクリップボードへ書き込む。書き込みは既存の `App::copy_selection_to_clipboard` を使う。コピーしても選択は画面に残す (いつ選択が外れるかは v0.4.13 のルールのまま)。
2. **右クリックで貼り付け**: ターミナル上 (MainTerminal の本体) で右クリックしたら、クリップボードの文字列を貼り付ける。既存のキーボード貼り付けと同じ `App::paste_clipboard` → `send_as_paste` を通す (bracketed paste、貼り付け時に選択を外す動作もそのまま)。
3. **設定**: `settings.toml` に `[clipboard]` 節を新設し、`copy_on_select` と `right_click_paste` の 2 項目を置く (初期値はどちらも `true` = 有効)。Terminal Settings モーダルに ON / OFF を切り替える UI を追加し、既存の設定項目と同じく即時反映 + 保存する。既存の `Ctrl+Shift+C/V` (`⌘C/V`) と Edit メニューは今まで通り残す。

**現状 (2026-09-30 にコードで確認)**:
- **右ボタンはどちらの OS でもまだ受け取っていない**。Windows の `wnd_proc` が扱うのは `WM_LBUTTONDOWN` / `WM_LBUTTONUP` / `WM_MOUSEMOVE` / `WM_MOUSEWHEEL` だけで、macOS の `TerminalView` (`platform/macos/event_loop/view.rs`) も `mouseDown:` / `mouseUp:` だけ。`InputRouter::on_mouse_up` のコメントにも「今つないでいるボタンは 1 つだけ」とある。なので、`WM_RBUTTONDOWN` / `WM_RBUTTONUP` と `rightMouseDown:` / `rightMouseUp:` を OS 側に追加し、共有の `InputRouter` に渡すところから作る。どのボタンをどう扱うかは router に一度だけ書き、OS 側には書かない (CLAUDE.md の「Input routing」の原則)。
- ドラッグ選択の終わりは `InputRouter::on_mouse_up` (`app/input/router.rs`) の左ボタンの処理。自動コピーはここにつなぐのが第一候補。
- 設定の型は `crates/noriba-config/src/settings.rs` (`SettingsState`)。

**brainstorming で決めること**:
- a. **自動コピーの範囲**: ドラッグだけか、ダブルクリック (単語) / トリプルクリック (行) の選択も含めるか。クリックしただけで何も選ばれていないときはクリップボードを上書きしない。
- b. **マウスを使うアプリ (vim `mouse=a` / htop / tmux など) が動いているとき**: 右クリックは今の左クリックと同じくアプリへ送るのか。Shift+右クリックで noriba 側の貼り付けを優先させるか (Shift+ドラッグで選択が優先されるのと同じ考え方)。Shift+ドラッグで選択したときも自動コピーするか。
- c. **選択がある状態で右クリックしたとき**: 常に貼り付けるか、Windows Terminal のように「選択があればコピーして選択を外し、なければ貼り付け」にするか。
- d. **macOS での扱い**: macOS では右クリック (2 本指クリック / Ctrl+クリック) でコンテキストメニューを出すのが普通 (Terminal.app / iTerm2)。macOS でも初期値を有効にするか、Ctrl+クリックをどう扱うか。
- e. **クリップボードの上書き**: Windows / macOS には X11 のような「選択専用のバッファ」がないので、自動コピーは普通のクリップボードを上書きする。別の場所でコピーしておいた内容が消えることを設定の説明に書くか。
- f. **設定モーダルの配置**: 下の段には Drag & Drop / Bell (macOS はさらに Option as Meta) が並んでいる。トグル 2 つをどこに置くか (モーダルを大きくするか、段を増やすか)。UI なのでモックアップから決める (MEMORY [`feedback_mockup_first_ui_discovery`](../../../.claude/projects/C--Users-yoichiro-projects-noriba/memory/feedback_mockup_first_ui_discovery.md))。
- g. **誤って貼り付けたときの安全策**: 右クリックは押し間違えやすく、bracketed paste に対応していないシェルでは複数行を貼るとそのまま実行される。複数行の貼り付けで確認を出すかどうか (今回入れるか、Backlog にするか)。

**影響範囲 (予定)**: `noriba-config` (設定の型 + serde)、`noriba-gui` (`InputRouter`、Windows / macOS の右ボタン受け取り、設定モーダルの状態と反映)、`noriba-gallery` (設定モーダルの描画)。`noriba-terminal` は変更なしの見込み。

**成果物**:
- spec: [`docs/superpowers/specs/2026-09-30-noriba-v0.4.15-mouse-clipboard-design.md`](2026-09-30-noriba-v0.4.15-mouse-clipboard-design.md)
- plan: [`docs/superpowers/plans/2026-09-30-noriba-v0.4.15-mouse-clipboard.md`](../plans/2026-09-30-noriba-v0.4.15-mouse-clipboard.md)
- QA: [`docs/manual-qa-v0.4.15.md`](../../manual-qa-v0.4.15.md) (Windows + macOS)

---

### 3.27 v0.5.0-mac.5b — macOS Phase 5b: 描画系 Polish 【2026-09-29 新設 (旧 mac.5 の分割後半)、2026-09-30 完了 ✅ (main merge 時に §3.26 → §3.27)】

**Status**: ✅ **2026-09-30 完了** (ブランチ `feature/mac-5b-render-polish`、`main` へ local merge) — 手動 QA は macOS M-1..M-14 / M-16..M-19 と Windows W-1..W-5 が all pass、M-15 と省電力の測定は見送り。QA で見つかった既存不具合 (正常終了時の EOF と exit status の競合で crash toast が出て残る) は `aaaef56` で修正 (`app/exit_reap.rs`、`AppState::forget_terminal_notifications`)。macOS `NORIBA_REQUIRE_METAL=1 cargo test --workspace` 1833 passed / 0 failed / 1 ignored (baseline 1773)、fmt / clippy `-D warnings` / `cargo check-win` / `cargo check-mac` は各 Task で clean。Windows ホストの `cargo test --workspace` + clippy + pixel snapshot 0 差分は merge 条件 (QA W-1..W-5)。

**スコープ (成果)**:
- **Task 1 / 2**: `state/shell_choice.rs` → `state/shell_choice/`、`app/lifecycle.rs` → `app/lifecycle/` の behaviour-neutral 分割 (`fb253db`, `337ef63`。`337ef63` が測定の before ビルド)。
- **Task 3**: フレーム統計 (`app/frame_stats.rs`、`NORIBA_FRAME_STATS=1` で 10 秒ごとに `full / partial / skipped_hidden` を INFO `noriba_gui::render` に出力) (`36d9d6c`, `4cac28a`)。
- **Task 4**: Metal の Elevation shadow (`metal/shadow.rs`: `ShadowStore` / `shadow_quads` / 解析的 erf の `shadow_fragment`、`backend.rs::shadow_spec_key` を D2D と共有) (`1ec7c88`)。
- **Task 5**: Metal 部分フレーム (`MetalBackend::begin_partial_frame` / `open_frame`、`RetainedFrame`、前フレーム texture の blit + `LoadAction::Load`、`MetalCanvas::push_root_clip` の pop 不能 root scissor、`metal/partial.rs::dirty_to_px`、scissor culling `MetalCanvas::visible`、`partial_frame_count`。条件を満たさない場合は全面フレームへフォールバック) (`c28d569`)。
- **Task 6**: `DirtyRegion { Clean, Partial, Full }` (`crates/noriba-gui/src/dirty_region.rs`)、`RedrawScheduler::{request_partial, take_dirty}`、macOS `Window::get_update_rect` が dirt を取り出す (Clean / Full → `None` = 全面)、`Window::supports_partial_redraw` (macOS true / Windows false) (`b52bd3a`, `cdcdf89`)。
- **Task 7**: cursor blink をカーソルセル矩形のみの部分フレームに (`app/blink_rect.rs`: `cursor_cell_rect`、`BLINK_DIRTY_MARGIN_DIP = 2.0`、`App::blink_dirty_rect`。全角セルは 2 セル幅) (`45c5719`)。
- **Task 8**: 遮蔽ウィンドウのレンダリングスキップ (`WindowState::{occluded, is_hidden}`、`App::set_window_occluded`、`windowDidChangeOcclusionState:` → `PendingInput::Occluded`。Gate 1 / blink park / anim tick の各述語が `is_hidden()` を参照) (`023f0c5`)。**Windows の意図的変更**: anim tick スレッドが最小化中に park し、復元で再開する (QA W-5)。
- **決定**: SF Mono は Menlo 維持 (spec §1.3。`SF Mono` は `NSFontManager` の 248 ファミリーに含まれず、隠しファミリー `.AppleSystemUIFontMonospaced` のみ)。`CAMetalDisplayLink` と Apple Silicon 最適化は §5.3 Backlog へ。
- **不変条件**: macOS で新しい再描画トリガーを足す場合は、rect 内に限定されることが証明できない限り `RedrawScheduler::request` (全面) を使う。PTY 出力で変わり得る内容に `request_partial` を呼ばない。

**測定 (before `337ef63` / after `023f0c5`、S1〜S5)**: 今回は見送り (洋一郎さん判断、2026-09-30)。`docs/manual-qa-v0.5.0-mac.5b.md` の表は空欄のまま。

**成果物**:
- spec: [`docs/superpowers/specs/2026-09-30-noriba-v0.5.0-mac.5b-render-polish-design.md`](2026-09-30-noriba-v0.5.0-mac.5b-render-polish-design.md)
- plan: [`docs/superpowers/plans/2026-09-30-noriba-v0.5.0-mac.5b-render-polish.md`](../plans/2026-09-30-noriba-v0.5.0-mac.5b-render-polish.md)
- QA: [`docs/manual-qa-v0.5.0-mac.5b.md`](../../manual-qa-v0.5.0-mac.5b.md) (macOS M-1..M-19 + Windows W-1..W-5、M-15 と測定を除き all pass)

### 3.28 v0.4.19 — モーダルダイアログの OS モーダルウィンドウ化 (Native Modal Window) 【2026-10-02 新設】

**Status**: ✅ 2026-10-04 完了 (3 ゲートすべて pass、main へ merge、tag `v0.4.19`)。Gate 1: Windows `a35ddea` 11/11 ゲート、`cargo test --workspace` 2,191 passed / 0 failed / 6 ignored、macOS `8f93cc8` 11/11 ゲート、149 項目 pass、2,146 / 0 / 2。2 つの記録の差は roadmap の 2 行だけなので、`qa merge` / `qa status` は `--allow-mixed` で実行 (洋一郎さん判断)。Gate 3: `qa status v0.4.19 --allow-mixed` exit 0、手動 21 行 (Windows 16、macOS 5) すべて OK (`docs/qa/results/v0.4.19-manual.md`)。洋一郎さん指示により OSC 9 (Attention 状態) に先行して実施。v0.4 系の patch 枠で扱う。spec: [`2026-10-02-noriba-v0.4.19-native-modal-window-design.md`](2026-10-02-noriba-v0.4.19-native-modal-window-design.md) (Rev.2)

**実際のスコープ (2026-10-03)**: Windows のみ。モーダルはメインウィンドウを所有者とする `WS_OVERLAPPED | WS_CAPTION | WS_SYSMENU` の別ウィンドウ (タスクバーには出ない) に表示し、表示中はメインウィンドウを `EnableWindow(FALSE)`。入力は main の `wnd_proc` → `InputRouter` の経路をそのまま使う。macOS は従来どおりスクリム付きのインライン描画で、NSPanel / シート化と `platform/` 共通の抽象化は §5.3 に登録し、2026-10-04 に v0.4.20 (§3.29) へ昇格。下の「想定スコープ」は着手前のメモ。

**背景 (洋一郎さん談)**: 「現在モーダルダイアログは noriba のウィンドウ内に描画しています。これだと、将来 WebView コンポーネントなどを配置した際に、モーダルをウィンドウ内の前面に描画することが困難になる可能性があります。OS が提供するウィンドウの仕組みを利用して、モーダルダイアログを noriba のメインウィンドウとは別のモーダルウィンドウとして表示するように変更することは可能でしょうか？」。
Win32 / AppKit の描画モデルでは、WebView (WebView2 / WKWebView) 等の子ウィンドウコントロールを配置した場合、親ウィンドウの Direct2D / Metal サーフェスに描画した内容が子ウィンドウの背面に隠れてしまう「Airspace 問題」が発生する。これを解決し、将来の WebView 導入やリッチなコンポーネント配置を可能にするため、モーダルダイアログを独立した OS ウィンドウとして分離する。

**想定スコープ**:
- **Windows (Win32)**:
  - メインウィンドウをオーナー (`hWndParent = main_hwnd`) とする Owned Window を生成 (実装は `WS_OVERLAPPED | WS_CAPTION | WS_SYSMENU`)。オーナー付きウィンドウのためタスクバーには個別表示されず、最小化・復元・Z-order (常にメインウィンドウの前面) が連動。
  - モーダル表示時に `EnableWindow(main_hwnd, FALSE)` を呼び、メインウィンドウおよびその子ウィンドウ (将来の WebView 含む) へのマウス・キーボード入力を OS レベルでブロック。閉じる時に `EnableWindow(main_hwnd, TRUE)` ＋ フォーカス復帰。
  - モーダルウィンドウ専用の Direct2D レンダーターゲットを初期化し、既存の `draw_modal` / taffy レイアウト / コンポーネント (`noriba-gallery` primitives) 資産をそのまま描画。
  - スクリム (背景暗幕) の扱いを検討 (OS ネイティブ流にドロップシャドウ付きダイアログとして暗幕を省略するか、半透明レイヤーウィンドウを被せるか)。
- **macOS (AppKit)**:
  - `NSPanel` またはシートダイアログ (`beginSheet:completionHandler:`) として表示。Metal レンダーターゲットで描画。
- **プラットフォーム共通**:
  - `platform/` 抽象化レイヤでのマルチウィンドウ管理・モーダルウィンドウ制御 API の整備。
  - 既存の `ModalForm` / `AppState.modal_stack` / ショートカット・キー入力ルーティングとの統合。

### 3.29 v0.4.20 — macOS のモーダルダイアログの OS ウィンドウ化 (Native Modal Window for macOS) 【2026-10-04 新設 (§5.3 から昇格)】

**Status**: ✅ 2026-10-05 完了 (tag `v0.4.20`)。Gate 1: macOS / Windows とも `b79ff63` で 11/11 ゲート (macOS 2,193 / 0、Windows 2,196 / 0 / 6)。Gate 3: `qa status v0.4.20` exit 0 (手動 39 行すべて OK、MODAL-046 のシートが中身なしで出る現象も問題なしと確認)。表示の形はシート (`beginSheet:completionHandler:`) に決定 (spec Rev.1 §1.1)。spec [`2026-10-05-noriba-v0.4.20-macos-native-modal-window-design.md`](2026-10-05-noriba-v0.4.20-macos-native-modal-window-design.md)、plan [`../plans/2026-10-05-noriba-v0.4.20-macos-native-modal-window.md`](../plans/2026-10-05-noriba-v0.4.20-macos-native-modal-window.md)。Gate 1 は macOS **と Windows** の `qa run --record v0.4.20` (Windows のコードも Task 2 / 3 で変わった)、Gate 3 は `qa status v0.4.20`。既知の制限: ハーネスでシートを開く時間が約 310 ms (ほぼ `beginSheet:` の中)、最初のフレームは `beginSheet:` が返った後に描くためシートが中身なしで出てくる可能性がある (手動 MODAL-046 で確認)。2026-10-04 洋一郎さん指示により、v0.4.19 で Windows だけ行ったモーダルの別ウィンドウ化を macOS にも行う。§5.3 Backlog の「macOS のモーダルを別ウィンドウ (NSPanel / シート) にする」を昇格。v0.4 系の patch 枠で扱う。

**背景 (洋一郎さん談)**: 「v0.4.19 で行ったことを macOS 向けにもやらないといけません。これはもう次のバージョンでやってしまいたいです」。v0.4.19 (§3.28) は Windows だけを対象にし、macOS はスクリム付きのインライン描画 (`ModalPresentation::Inline`) のまま残した。macOS でも WKWebView などの子ビューを置くと、Metal に描いたインラインのモーダルがその下に隠れる (Airspace 問題)。ファイルビューア (§5.5 ①) などで子ビューを置く前に、両 OS のモーダルを OS のウィンドウにそろえる。

**v0.4.19 から引き継ぐもの**:
- 役割分担: `App` は欲しいモーダルウィンドウを `ModalSurfaceSpec` の一覧で宣言するだけ (`app/native_modal.rs`) で、ウィンドウの生成・破棄・描画先は platform 層が持つ。macOS 側には Windows の `Window::set_modal_surfaces` / `platform/windows/modal.rs` に当たるものを AppKit で足す。
- 描画とヒット領域はインラインと共通 (`draw_modal_contents` / `push_modal_hits`)。ネイティブ表示のときは `build_widget_tree` がスクリムとモーダルを置かない (`AppState::modal_presentation` = `NativeWindow`)。
- 入力はモーダルのウィンドウで独自に解釈せず、メインと同じ `InputRouter` の経路に渡す (フォーカストラップ、ショートカット、IME、クリック回数)。
- 生成に失敗したときはインライン描画に戻る。macOS のインライン描画 (スクリム付き) はフォールバックとして残す。
- QA は `docs/qa/modal-window.toml` に macOS の行を足す。新しい AppKit のセレクタには MEV-* の行と `crates/noriba-gui/tests/macos_events/` のテストを付ける。

**未決の論点 (brainstorming で決める)**:
- 表示の形: メインウィンドウに付くシート (`beginSheet:completionHandler:`、タイトルバーの下から出てメインウィンドウと一緒に動く、macOS の標準の見た目) か、独立した `NSPanel` (Windows と同じく中央に出る、タイトルバーと閉じるボタンを持てる) か。✕ / Esc / ⌘W / ⌘. でキャンセルする経路もこれで変わる。
- 描画: モーダルごとに `CAMetalLayer` を持つビューと描画先を作るか、メインの `MetalBackend` のデバイスを共有するか (Windows はモーダルごとにデバイスを作っている、§5.3 に共有案あり)。
- 入力: モーダル側のビューで `keyDown:` / `performKeyEquivalent:` / `NSTextInputClient` / マウスを受けて、メインの `TerminalView` と同じ `MacHost` → `InputRouter` の経路に渡す方法。IME の候補ウィンドウの位置 (`firstRectForCharacterRange:`) をモーダル側の座標で返すこと。
- 再入: Windows で `CreateWindowExW` 等が同期でメッセージを送って `&mut App` 中に再入した問題 (v0.4.19 spec Rev.2 §8) と同じく、AppKit の呼び出しも delegate を同期で呼ぶことがある。`RefCell<App>` の借用を AppKit の呼び出しをまたいで持たない規則 (CLAUDE.md) の中で、ウィンドウの生成・破棄をいつ行うか。
- 再描画: モーダルのウィンドウにも `RedrawScheduler` を通すか (macOS の再描画はすべて `RedrawScheduler` を通す規則)。部分再描画 (mac.5b) と `FramePolicy` の扱い。
- メニューと終了: モーダル表示中のメニューバー (⌘Q、⌘, など) の無効化。`applicationShouldTerminate:` → ExitApp モーダルの流れ (mac.4) と、モーダルの上に ExitApp モーダルが重なるとき。
- テスト: `MacHarness` (`OffscreenWindow` を背面に置く) でモーダルのウィンドウもテストする方法。前面を奪わないこと (v0.4.18 の教訓)。
- Retina とディスプレイ間の移動 (`backingScaleFactor` の変化)、フルスクリーン / Space 切り替え時の動き。

**関連**: v0.4.19 spec [`2026-10-02-noriba-v0.4.19-native-modal-window-design.md`](2026-10-02-noriba-v0.4.19-native-modal-window-design.md) (Rev.2、特に §8 の修正点)、§3.28、§5.3 (ネイティブのモーダルがデバイスを共有する案 / 開くときのフェード)。

### 3.30 v0.4.21 — メインウィンドウの重複起動抑止 (Single Instance) 【2026-10-04 新設、同日 v0.4.20 → v0.4.21 へ後倒し】

**Status**: ✅ 2026-10-05 完了 (tag `v0.4.21`)。Gate 1: Windows / macOS とも `ce8f644` で 11/11 ゲート (Windows 2,209 / 0 / 6、macOS 2,206 / 0)。Gate 3: `qa status v0.4.21` exit 0 (手動 32 行すべて OK)。経緯: 最初の実装はブランチ全体のレビューで "Not ready" (結合テストが実バイナリを起動して本物の workspace / settings / `last_launch.txt` に触れていた、前面化を後発が自分で行っていた、など)。spec Rev.2 §0 のとおり直した (テストはテストのバイナリ自身を子プロセスにする、前面化は先発が自分で行う: Windows は登録メッセージ、macOS は分散通知、パスの正規化と FNV-1a、テスト用フラグは対象外)。再レビュー後、Mac 側で macOS のロックファイルを launchd のユーザー一時ディレクトリに移した (`ce8f644`)。

**背景 (洋一郎さん談)**:
noriba を日常的に利用する中で、誤って複数回起動してしまったり、外部から複数回起動された際に別々のウィンドウが重複して立ち上がってしまうのを防ぎたい。また、開発中のドッグフーディング版 (`cargo install` された `~/.cargo/bin/noriba.exe`) と、ソースコード開発時のテスト起動 (`cargo run` の `target/debug/noriba.exe`) が互いに干渉せず、開発作業が妨げられないように両立させたい。

**決定事項 (2026-10-04)**:
- **スコープ**: Phase 1 として最小限の重複起動防止 + 既存ウィンドウのフォアグラウンド化（引数渡しの IPC は将来のファイルビューア等のタイミングで実施）。
- **インスタンス識別境界**: 実行ファイルパス (`std::env::current_exe()`) の正規化パスのハッシュをロック名に含める。これにより、インストール版と開発テスト版が自動的に分離され、`cargo run` がドッグフーディング中の noriba を拾ってしまう事故を完全に防止する。
- **重複検出時の動作**: コンソールには何も出力せず（サイレント、`tracing` ログのみ記録）、既存のウィンドウをアクティブ化（最小化時は復元）した上で、後から起動したプロセスは即座に `exit(0)` で正常終了する。
- **プラットフォーム共通抽象化**:
  - `platform/` に `acquire_single_instance()` / `SingleInstanceGuard` を新設。
  - Windows: `Local\noriba-instance-<hash>` Named Mutex + `SetForegroundWindow` / `ShowWindow(SW_RESTORE)`。
  - macOS: `$TMPDIR/noriba-instance-<hash>.lock` への `flock` + PID 記録 + `NSRunningApplication::activateWithOptions:` による前面化。
  - `main_windows.rs` および `main_macos.rs` の起動直後（CLI 解析直後）でガードを取得し、失敗時は即 `Ok(())` で終了する。

### 3.31 v0.4.22 — 囲み文字・機種依存文字の表示（Enclosed Alphanumerics & CJK Symbols の文字幅適正化） 【2026-10-05 新設】

**Status**: ✅ 2026-10-05 完了 (tag `v0.4.22`)。Gate 1: macOS `577a7b9` / Windows `906441f` で各 11/11 ゲート、`qa merge` / `qa status v0.4.22` exit 0。Gate 2: ブランチ全体のレビュー "With fixes" → 修正。手動 QA は行わない (2026-10-05 の方針変更、実シェルでの確認はドッグフーディング)。

**背景 (洋一郎さん談)**:
「一部の全角文字（おそらく機種依存文字）の表示が正しくない気がしています。例えば、数字を丸で囲った文字（①、②など）を入力すると、表示がされません。また、エージェントがそれらの文字を表示すると、半角の幅だけ右にずれている（その次の文字と重なって表示される）、といった問題がありそうです。」

**原因と最終実装方針**:
- 丸数字・囲み文字のうち U+2460..=U+24FF / U+2776..=U+2793 は `unicode-width` で幅 1 と判定されるが、日本語フォールバックフォントのグリフが約 2 セル幅になり、後続文字との重なりやカーソルによる上書きを起こす。
- 当初の「囲み文字を幅 2 として配置する」案は、幅 1 を前提とするシェル・CLI のカーソル位置とずれるため撤回。文字幅判定は従来どおり維持し、該当する幅 1 の囲み文字だけ描画時に横方向を 0.5 倍に縮小し、2 セル幅のレイアウト領域をクリップして 1 セル内に収める。
- `GridPainter::draw_glyph` は単一グリフの折り返しを無効化。縮小は描画前の変換と合成し、描画後に元の変換を復元するため、プレビューの縮小・移動や後続文字の描画を維持する。文字上のブロックカーソルの再描画にも同じ処理を使う。
- CJK の囲み文字 (`㈱` / `㉑` 等) は従来の幅 2、罫線は幅 1、絵文字クラスタの既存の幅判定も維持する。

**Windows 入力経路の追加修正 (2026-10-05)**:
- `cargo run` の版でも agy 1.2.16 に丸数字を入力できないと報告。実 ConPTY の診断で、従来の UTF-8 送信では agy が `①` を再描画せず、Win32 Unicode 入力パケットで送ると入力欄に残ることを再現した。
- 実コンソールの `Console.ReadKey` では `①` / `⑳` の文字値自体は正しいが、ConPTY が仮想キーコードを 18 (`VK_MENU`、Alt キー) に逆変換していた。描画の縮小では解消できない入力側の問題だった。
- Windows の `NativePty::write` で非 ASCII の BMP 文字を仮想キー 0・修飾なしの Win32 Unicode 入力パケットに変換する。Unicode 文字直前の ESC も文字イベントとして送って、Alt 入力の ESC が ConPTY に消費されるのを防ぐ。ConPTY は win32-input-mode のシーケンスを一度受け取ると、末尾の単独 ESC を Escape キーとして確定しなくなる (日本語入力後に Claude Code / agy で Esc が効かなくなる回帰を 2026-10-05 に確認)。同じ理由で Alt+`[` / `]` / `O` / `P` / `X` / `^` / `_` も末尾で未完了のシーケンスとなり、消えるか、`]` / `P` では文字列状態に入って以降の入力まで飲み込まれる。そのためセッション単位のフラグを持ち、フラグが立った後は書き込み末尾の ESC の連続を `ESC[27;1;27;1;0;1_` (Escape キーイベント)、末尾の ESC + 上記 1 文字を Alt 付き文字イベント、末尾の ESC DEL (Alt+Backspace、同じく消える) を Alt 付き VK_BACK イベントで送る。BMP 文字を一度も送っていないセッションの送信バイトは変えない (VT-016)。ASCII の通常入力・制御シーケンス、無効 / 不完全な UTF-8、補助平面文字の既存 UTF-8 送信、unix PTY の送信方式は維持する。
- プロトコルの根拠: [Microsoft の ConPTY 入力仕様](https://github.com/microsoft/terminal/blob/main/doc/specs/%234999%20-%20Improved%20keyboard%20handling%20in%20Conpty.md)。ConPTY の入力境界に閉じた処理であり、全キーの win32-input-mode 対応を導入するものではない。
- VT-015 の実コンソールテストで仮想 Alt キーへの誤変換と、VT モードでの丸数字・日本語・貼り付けマーカー・ESC 接頭辞の保持を検証。追加の WSL 実環境テスト (`unicode_paste_and_meta_text_round_trip_through_wsl`、通常は ignored) で絵文字を含む 26 バイトの一致も確認した。
- 実 agy 入力欄で、修正前は `①` 入力後の出力 0 バイト・丸数字セルなし、修正後は出力 `①` (3 バイト)・入力欄の丸数字セルとカーソルの 1 セル前進を確認した。依頼を送信する Enter は使っていない。実 IME 操作・各フォントの見た目は引き続き RENDER-020 の手動 QA で確認する。
- 診断中に Windows の VT `ReadFile` で絵文字が 2 つの置換文字になる挙動も観測したが、今回の送信修正を無効化しても同一結果だった。補助平面文字の送信は従来の UTF-8 を維持し、この既存の ConPTY 挙動は今回の丸数字修正の完了根拠に含めない。

**Windows の Alt キー透過 (2026-10-05)**:
- Esc 修正の確認中に、Windows では Alt+B / Alt+Backspace 等の Alt キーがシェルに一切届いていないことが判明 (v0.3.6 以来の既存不具合。v0.4.10 の「Alt を PTY に完全開放」は shortcut 表から外しただけで、`InputRouter::route_key` が shortcut 以外の `WM_SYSKEYDOWN` を破棄し、`WM_SYSCHAR` も未処理のまま `DefWindowProc` → `SC_KEYMENU` 抑止で捨てられていた。v0.4.10 手動 QA-4 の PASS 記録は実挙動と食い違う)。
- 修正: `wnd_proc` / ネイティブモーダルの `modal_wnd_proc` が `WM_SYSCHAR` を `InputRouter::on_sys_char` へ渡し、印字文字を macOS の Option-as-Meta と共通の `on_meta_scalar` で `ESC + 文字` として送る。文字を持たないキー (Alt+Backspace / Enter / 矢印 / Home、Alt なしの F10) は `WM_SYSKEYDOWN` の段階で修飾付きにエンコードし、対応する制御文字の `WM_SYSCHAR` は捨てて二重送信を防ぐ。Alt+F4 は送らず、モーダル表示中は Alt キーを一切シェルへ送らない。Alt+Space は `ESC SP` を送るようになった (従来は `SC_KEYMENU` として破棄)。テンキーの Alt コード入力 (Alt+0233) は、NumLock オフで数字キーが拡張ビットなしのナビゲーションキーとして届くため、`wnd_proc` でルーターに渡さず捨てる (レビューで指摘、e2e で漏れを再現してから修正)。NumLock オンの `VK_NUMPAD0..9` は `WM_SYSCHAR` を生まないことを e2e で確認。
- 検証: KEY-014 (ルーター単体 + 実 `wnd_proc` / `TranslateMessage` 経由の e2e、ネイティブモーダル)、WEV-002 に `WM_SYSCHAR` の転送を追加、実キーボード確認は KEY-015 (manual)。

**検証**:
- `docs/qa/terminal-vt.toml` の VT-014: 囲み文字の幅 1 とカーソル前進、CJK 幅 2、罫線幅 1。
- `docs/qa/render.toml` の RENDER-018: Windows の実 DirectWrite ピクセル比較で、100/150/200% DPI の代表的な囲み文字の可視性・セル内包含、後続文字とカーソルの画素維持、カーソルによる文字の消失防止。
- RENDER-019: 両 OS 共通の描画命令テストで、移動・縮小されたプレビューのセル境界と変換復元、囲み文字上のカーソル再描画を検証。macOS の実 Metal 描画の画素検証を意味するものではない。
- RENDER-020: 両 OS の実シェルでの移動・削除・挿入、標準フォントと日本語フォント、メインターミナルとプレビューの見た目は手動確認する。すでに半角幅の囲みグリフを持つフォントでは固定 0.5 倍で細くなるため、読みやすさも確認する。
- 回帰テストの検出力: 縮小処理を一時的に無効化すると `enclosed_character_fits_in_single_cell_without_bleeding` が `①` の隣セルへのはみ出しで失敗し、処理を復元すると通過した。

### 3.32 v0.4.23 — 入力待ちの可視化 (Attention 状態) 【2026-10-02 新設 (§5.5 ② から昇格)、同日 v0.4.19 → v0.4.20 へ後倒し、2026-10-04 v0.4.20 → v0.4.21 → v0.4.22 へ後倒し、2026-10-05 v0.4.22 → v0.4.23 へ後倒し】

**Status**: ✅ 2026-10-06 完了 (tag `v0.4.23`)。Gate 1 は Windows `da67131` (11/11 ゲート、2,320 passed / 0 failed / 7 ignored、QA 項目 120 pass) と macOS `a253d01` (差は記録ファイルだけ) で、`qa merge` / `qa status v0.4.23` は自動判定の問題 0 件。Gate 2 はブランチ全体のレビュー "With fixes" (Important 2: タイトルが原因の待ちが OSC 133 D なしでは消えない、amber の線が角丸からはみ出す) → 修正 1 回 (入力で待ちが消えるルールを「今のタイトルがまだ待ちを示していなければ消える」に統一ほか) → 範囲を絞った再レビューで全項目対応済み。R2 (Windows のネイティブ Codex にフォーカス通知が届くか) は洋一郎さんの実機確認で解消 (✋ と BEL を確認)。main へマージ (`0ba81a9`) → バージョンを 0.4.23 に更新 (`5fc84d7`) → tag `v0.4.23`。Antigravity CLI は既定ではタイトルを出さず、`notifications: true` のときだけ OSC 9 を出すので、その設定のときだけ検知できる (spec §7 R11、ATTN-004 / ATTN-010)。以下は経緯:2026-10-02 に質問 1 (対象の場面) まで決めて中断し (v0.4.19〜v0.4.22 を先行)、2026-10-05 に再開して設計セクション 1 まで決め、2026-10-06 に設計セクション 2 / 3 を承認して spec [`2026-10-06-noriba-v0.4.23-attention-design.md`](2026-10-06-noriba-v0.4.23-attention-design.md) を書き、同日 plan → Subagent-driven で実装した。v0.4 系の patch 枠で扱う。分類は Architectural (spec → plan → 実装)。

**背景 (洋一郎さん談、§5.5 ②)**: 「複数のエージェントを並べていると、どれが止まって入力を待っているのかわからない」。AI エージェント CLI は起動中ずっと 1 つの長いコマンドなので、OSC 133 では Running のままで区別できない。

**想定スコープ**:
- `noriba-terminal`: デスクトップ通知のシーケンス OSC 9 / OSC 777 / OSC 99 の解析 (OS 非依存)。既存の `take_bell_events` / `take_shell_events` と同じ「受け取ったら消える」API で GUI に渡す。
- `noriba-gui`: 通知 + タイトル変化 + BEL から「入力待ち」状態を決め、Sidebar / PreviewCard にバッジ表示 (`TerminalBadges` に 1 種類追加)、「次の入力待ちのターミナルへジャンプ」ショートカット (`shortcut.rs`、Windows `Ctrl+Shift+X` / macOS `Cmd+X` の 1:1 対応)、既存のタスクバー点滅 (macOS は Dock バウンス) の経路に乗せる。~~ターミナルを見たら消す~~ → 2026-10-05 の決定で「状態として表示」に変更 (下の決定を参照)。

**決定 (2026-10-02)**:
- 「入力待ち」として拾う場面は **(b) 許可待ち + ひと仕事終わって次の指示待ちの両方**。ただしエージェント側の通知は場面を区別しないことが多いため、実装は「通知が来たら要対応」に近くなる見込み。

**既存コードの調査結果 (2026-10-02)**:
- OSC の解釈は `crates/noriba-terminal/src/terminal/vt/osc.rs` の `handle_osc`。対応は `0` / `2` (タイトル)・`7` (cwd)・`133` (シェル統合) のみで、OSC 9 / 777 / 99 は無視している。
- GUI 側の通知の振り分けは `crates/noriba-gui/src/app/sync.rs` の `sync_bell_events` (未読ベル `unread_bells`・音・画面フラッシュ・タスクバー点滅) と `sync_shell_integration_events` (完了トースト最大 3 件・失敗バッジ)。未読の消去は `AppState::mark_terminal_seen`。
- バッジは `TerminalBadges` が Sidebar / PreviewCard に右から合成 (DEAD → Failed → Bell → Spinner)。

**注意点**:
- **OSC 9 は意味が 2 つある**: iTerm2 では `OSC 9;<メッセージ>` が通知、ConEmu / Windows Terminal では `OSC 9;4;…` が進捗バー、`OSC 9;9;…` が cwd。数字で始まる副コマンドを通知と取り違えない。

**調査 (spike, 2026-10-05)**: 詳細は [`docs/superpowers/spikes/2026-10-05-agent-attention-signals-findings.md`](../spikes/2026-10-05-agent-attention-signals-findings.md)。要点:
- ConPTY (Windows 11 build 26300) は OSC 9 / 9;4 / 777 / 99 / BEL / 0 / 133 をすべてそのまま通す (PowerShell 7 と WSL zsh で確認)。ただし文字との順番は保たれない。ConPTY 自身が起動時に `ESC[?1004h` を送ってくる。Windows 10 22H2 では未確認 (リスク)。
- **エージェントを初期設定のまま使うと、通知 OSC はほとんど来ない**: Claude Code の `auto` は iTerm2 / kitty / Ghostty / Apple Terminal 以外では何も出さない (`TERM_PROGRAM=noriba` も対象外)。Codex は未知の端末に BEL を出すが、出すのは非フォーカスのときだけで、noriba は DECSET 1004 フォーカス通知を実装していないので結局出ない。Antigravity は `notifications` が初期値 false。
- **設定なしで一番確かな手がかりはタイトル**: Claude Code は作業中 `◐` / `◑`、入力待ち・許可待ちとも `✳`。Codex は作業中が点字スピナー、承認待ちが `[ ! ] Action Required` (`[ . ]` と点滅)、完了後は記号なし。Antigravity の初期タイトル文字列は不明 (実機で記録が必要)。

**決定 (2026-10-05)**:
- 使うエージェントと環境: Claude Code / Codex CLI / Antigravity CLI × PowerShell 7 / WSL zsh / macOS zsh。
- **検知方式 = 案 A「重ね合わせ」**: (1) タイトルの判定ルール表 + (2) OSC 9 / 777 / 99 / BEL の解析 + (3) DECSET 1004 フォーカス通知の実装。エージェントを設定しなくても動き、設定してあればさらに確実になる。案 B (通知 OSC だけ。エージェント側の設定が前提) と案 C (noriba がフックを配る) は採らない (C は将来の追加候補)。
- **知らせ方**: バッジ + (noriba が背面のとき) タスクバー点滅 / Dock バウンス。トーストは出さない。
- **バッジの消え方 = 状態として表示**: 入力待ちの間はずっと出し、作業に戻ったら消える。ターミナルを見ても消えない (`mark_terminal_seen` の対象にしない)。
- **移動のショートカット**: 「次の入力待ちへ移動」は全プロジェクトが対象で、待ち始めが古い順に移動する。押すたびに次へ進み、最後まで行ったら最初に戻る。キーは Windows `Ctrl+Shift+J` / macOS `⌘J` (J = Jump、どちらも未使用。2026-10-06 確定)。
- **UI** (Visual Companion のモックアップで決定。モックアップは `.superpowers/brainstorm/` にあり、git では無視される):
  - **バッジを線画のアイコンから全部カラー絵文字に替える**: ✋ 入力待ち / ~~🔄~~ ⏳ 実行中 (今の Hourglass。2026-10-06 洋一郎さん: スピナーではなく砂時計がよい) / 🔊 ベル (今の Bell) / 🔺 失敗 (今の Failed) / 👻 DEAD (Sidebar の今の ✕ と、PreviewCard の赤い「DEAD」ピルの両方)。黄色は ✋ だけにして、色で見分けられるようにする (洋一郎さん: 黄色の絵文字ばかりだと見分けにくい)。✋ が出ている間は ⏳ を出さない。重なったときの並びは右から 👻 → 🔺 → ✋ → 🔊 → ⏳。
  - **強調は Amber で、入力待ちの行だけ**: Sidebar の行に薄い amber の背景 + 左端の線、PreviewCard の枠を amber で光らせる。アクティブな行が入力待ちになったときは、行の色はアクティブの青のままで ✋ だけ出す。
  - **メインターミナルのヘッダー**: 入力待ちの間は `✋ Waiting for input — 2m` (amber)。既存の表示も絵文字をそろえる: `⏳ Running — 47s` (今のまま)、`🔺 exit 1 in 3s`。成功の `✓` は今のまま。
  - 描画: Windows は `TextRun::color_glyphs` (`D2D1_DRAW_TEXT_OPTIONS_ENABLE_COLOR_FONT`) で、macOS は CoreText が RGBA に描く経路のままでカラー絵文字が出る (コードで確認)。絵柄は OS ごとに違う (Segoe UI Emoji / Apple Color Emoji)。既存バッジを替えるので、pixel baseline の取り直し (`qa bless`) が両 OS で必要。
  - 却下した案: 💀 (グロい)、⛔ (意味が違う)、❌ と ⚠️ (黄色が多すぎる / 洋一郎さんが別案を希望)、丸い色チップの上に絵文字を載せる案 (16px では絵文字が潰れる)。
- **設計セクション 1 (検知) は承認済み**:
  1. `noriba-terminal`: OSC 9 / 777 / 99 を解析して `take_notifications()` で渡す (受け取ったら消える API)。`9;数字;…` は通知として扱わない。`777` は `notify;<title>;<body>` だけ。OSC 99 は Claude Code が同じ `i=<id>` で 3 回送るので、`d=1` か `d` なしを 1 件と数える。DECSET 1004 のモードを覚え、`ESC[I` / `ESC[O` を作る関数を用意する。
  2. `noriba-gui`: 「ウィンドウがアクティブ **かつ** そのターミナルがアクティブ」のセッションだけフォーカスありとし、変わったときに 1004 を有効にしたセッションへ `ESC[I` / `ESC[O` を書く (これで背面のタブの Codex が BEL を出す)。
  3. 新しい純粋モジュール `attention/`: タイトル判定表 `classify_title(title) -> Working | Waiting | 不明` を 1 か所にまとめ、テストで固定する。Claude Code (`◐` / `◑` → Working、`✳` → Waiting)、Codex (点字スピナー U+2800..28FF → Working、`[ ! ]` / `[ . ] Action Required` → Waiting、Working だった後に記号がなくなったら Waiting)、Gemini CLI (`✦` / `⏲` → Working、`✋` / `◇` → Waiting)。Antigravity は plan の最初のタスクで実機のタイトルを記録してから決める。
  4. ターミナルごとの状態 `Attention::{None, Waiting { since, source }}`。**入る**: タイトルが Waiting になった / 通知 OSC が来た / BEL が来た (BEL は、一度タイトル判定に合って「エージェントだ」と分かったセッションだけ。普通のシェルの Tab 補完の BEL を誤検知しないため)。**出る**: タイトルが Working に戻った / 通知・BEL で入った場合はそのターミナルに入力したとき / セッション終了 / OSC 133 D (エージェントが終わってシェルに戻った)。Claude Code は起動直後のタイトルが `✳ Claude Code` なので、すぐに入力待ちになる (実際に入力を待っているので正しい)。

**決定 (2026-10-06)**:
- 設計セクション 2 (UI と通知の組み込み) と 3 (テストとリスク) を承認。詳細は spec。
- BEL が原因の入力待ちでは 🔊 (未読ベル) を付けない。音と画面フラッシュは `BellStyle` どおり。
- 移動先は状態を持たない純粋関数で決める (`(since, tid)` の古い順で、今アクティブなターミナルの次へ)。
- 次の手順: 洋一郎さんの spec レビュー → writing-plans。plan の最初のタスクは「Antigravity CLI の実機のタイトルを記録する」。

### 3.33 v0.4.24 — Windows のメニューバー + About ダイアログの改善 【2026-10-06 新設】

**Status**: ✅ 2026-10-06 完了 (tag `v0.4.24`)。Gate 1 は Windows `c03ad69` (11/11 ゲート、2,346 passed / 0 failed / 7 ignored、QA 項目 126 pass) と macOS `8122e12` (11/11 ゲート、2,317 passed / 0 failed / 3 ignored。差は記録ファイルだけ) で、`qa merge` / `qa status v0.4.24` は自動判定の問題 0 件。Gate 2 はブランチ全体のレビュー "With fixes" (Important 1: `git gc` で refs がまとめられた後のコミットで `build.rs` が再実行されず、About の commit が古くなる → `logs/HEAD` も見張る) → 修正 1 回 → 範囲を絞った再レビューで全項目対応済み。新しい pixel の場面 `modal-about` / `modal-window-about` は両 OS で bless 済み (既存の場面は差分 0)。spec: [2026-10-06-noriba-v0.4.24-menu-bar-about-design.md](2026-10-06-noriba-v0.4.24-menu-bar-about-design.md)、plan: [../plans/2026-10-06-noriba-v0.4.24-menu-bar-about.md](../plans/2026-10-06-noriba-v0.4.24-menu-bar-about.md)

**要望 (洋一郎さん談)**:
- 「Windows 版で macOS 版のようなメニューをメインウィンドウに設置したい」
- 「About モーダルダイアログをまともにしたい」

**既存コードの調査結果 (2026-10-06)**:
- メニューの OS 共通部分は v0.5.0-mac.4 の時点でもうある: `crates/noriba-gui/src/app/menu.rs` の `MenuCommand` / `MENU_COMMANDS` (13 項目) / `App::menu_item_enabled` / `App::dispatch_menu`、表示するキーは `menu_key_equivalent` (shortcut 表からの逆引き、Windows の `ShortcutScheme` でもテスト済み)。macOS の `platform/macos/menu.rs` は AppKit に翻訳しているだけなので、Windows も同じ定義を Win32 に翻訳すればよい。
- macOS のメニュー構成: noriba (About / Settings… / Hide / Quit) ・ Shell (New Terminal / Close Terminal / New・Rename・Delete Project) ・ Edit (Copy / Paste) ・ View (Previous・Next Terminal / Next Waiting Terminal / Previous・Next Project / Enter Full Screen) ・ Window。
- **About の現状**: macOS は AppKit 標準の `orderFrontStandardAboutPanel:` を呼んでいるだけで、`.app` 化 (v0.5.0-mac.6) 前は中身がほとんど出ない。**Windows には About がない**。
- Windows のメインウィンドウは `WS_OVERLAPPEDWINDOW` の標準タイトルバー。モーダルは v0.4.19 から別の OS ウィンドウ (`platform/windows/modal.rs`、macOS は v0.4.20 からシート) なので、About も同じ仕組みに乗せられる。

**brainstorming で決めること**:
- **メニューバーの作り方**: Win32 標準の HMENU (`SetMenu` + `WM_COMMAND`) は簡単で、キーボード操作やスクリーンリーダーにも OS が対応する。ただしメニューバーは**ダークモードにならない** (公式 API がなく、暗くするには非公開の UAH メッセージで自前描画する必要がある)。ほかの案: widget tree に自前で描いて、ドロップダウンだけ `TrackPopupMenu` / ハンバーガーボタンから `TrackPopupMenu`。
- **Alt / F10 とのぶつかり**: v0.4.22 で Alt+文字 と F10 はシェルに送るようにした (`wnd_proc` の `SC_KEYMENU` 抑止も含む)。普通の Win32 メニューは Alt / F10 で開くので、キーボードでメニューを開く方法をどうするか。
- **メニューの中身**: macOS と同じ項目にするか (Windows 流に File / Edit / View / Help に並べ直す、Exit を足す、Hide / Window メニューは外す、など)。
- **About に出す内容**: バージョン、ビルド情報 (commit / rustc / OS)、アイコン、ライセンス、リンクなど。macOS も標準パネルをやめて noriba 自前のモーダルにそろえるか。


**決定 (2026-10-06)**:
- メニューは Win32 標準の HMENU (`SetMenu`)。マウス専用で、Alt / F10 はこれまでどおりシェルに送る (キーボードではメニューを開かない)。
- 項目は File / Edit / View / Help の 4 つ (Windows 流)。macOS は既存の構成のまま。
- About は両 OS とも自前のモーダルにする (Windows はモーダルウィンドウ、macOS はシート)。
- About の中身はバージョン + ビルド情報 (commit / rustc / OS · arch) だけ。

### 3.34 v0.5.0-mac.6 — ローカルでの .app 化 【2026-10-06 新設】

**Status**: ✅ 2026-10-06 完了。Gate 1 は macOS `9d8dd29` (11/11 ゲート、QA 項目 205 pass、2,350 passed / 0 failed / 3 ignored) と Windows `b86d7d8` (11/11 ゲート、2,371 passed / 0 failed / 7 ignored。差は記録ファイルだけ) で、`qa merge` / `qa status v0.5.0-mac.6` は自動判定の問題 0 件 (`--allow-mixed` なし)。Gate 2 はブランチ全体のレビュー "With fixes" (Important 1: entitlements なしを確かめるテストが、codesign の出力が XML でなく `[Key]` 形式のため決して失敗しない → `--xml` に変え、失敗することを確かめるテストを追加、`verify` も entitlements を拒否。Minor: 実行中チェックが失敗時に通してしまう、README の `xattr -dr`、roadmap の状態、テストのコメント) → 修正 1 回 → 再レビューで全項目対応済み。タスク単位のレビューでは Task 8 の修正で過大な QA タイトルを狭めた (BUNDLE-009/010 を macOS 専用に分離)。2026-10-06 に `/Applications/noriba.app` へ実際にインストール済み (新規、ad-hoc、`flags=0x10002(adhoc,runtime)`、version 0.4.24)。tag `v0.5.0-mac.6` は `52bd4b4` に作成済み。既知の限界: ad-hoc 署名は再インストールのたびに TCC のプライバシー許可を失う (README に自己署名の code-signing 証明書の作り方あり)、未公証 (他の Mac では Gatekeeper、`xattr -dr com.apple.quarantine`)、`AppleLocale` が `zh-Hans_CN` のようにスクリプト部を含むと `en_US.UTF-8` に戻る、CI と GitHub Releases は §5.3 Backlog。QA: `docs/qa/app-bundle.toml` BUNDLE-001..010 auto、BUNDLE-011..014 manual (任意)。spec: [2026-10-06-noriba-v0.5.0-mac.6-app-bundle-design.md](2026-10-06-noriba-v0.5.0-mac.6-app-bundle-design.md)、plan: [../plans/2026-10-06-noriba-v0.5.0-mac.6-app-bundle.md](../plans/2026-10-06-noriba-v0.5.0-mac.6-app-bundle.md)

noriba を `cargo run` ではなく `/Applications/noriba.app` として Finder / Dock / Spotlight から日常的に使えるようにする。2026-10-06 洋一郎さんの指示でスコープをローカルでの `.app` 化に絞り、CI と GitHub Releases は **Backlog §5.3 へ移した**。

**スコープ (spec §0 成功の基準)**:
1. `cargo xtask bundle` で `target/bundle/noriba.app` ができ、`codesign --verify --strict` が通り、Hardened Runtime が有効 (entitlements は付けない)。署名の identity は `--sign` → `NORIBA_CODESIGN_IDENTITY` → ad-hoc の順で決め、空文字は未設定として扱う。
2. `cargo xtask bundle --install` で `/Applications/noriba.app` を安全に置き換える。起動中の noriba と、bundle id が `rocks.tably.noriba` でないアプリは置き換えを拒否する。
3. Finder / Dock から起動した noriba のログインシェルに、ロケール変数が 1 つも無いときだけ地域設定から決めた UTF-8 の `LANG` を渡す (launchd は何も設定しないため)。
4. 自己署名の証明書で署名すれば、`--install` で更新してもプライバシー許可 (TCC) が残る (ad-hoc は cdhash で識別されるので、ビルドのたびに許可を取り直す)。
5. Windows の振る舞いは変えない (xtask の macOS 専用部分は `cfg(target_os = "macos")` で切り分け、`cargo check-win` を通す)。

**QA**: `docs/qa/app-bundle.toml` の BUNDLE-001..010 は `auto`、BUNDLE-011..014 は `manual` (任意)。完了の条件は Gate 1 + Gate 2 (手動 QA は条件に入らない)。

**やらないこと**: CI (GitHub Actions)、GitHub Releases、`.dmg` / zip の作成 (§5.3 の Backlog)、Developer ID 署名と公証 (v1.0.0)、`sudo` を使うインストール、Windows の配布物。

### 3.35 v0.5.1 — サイドバーを折りたたむ (作業領域を広げる) 【2026-10-08 新設】

**Status**: ✅ 2026-10-08 完了 (tag `v0.5.1`)。Gate 1 は Windows `46c0554` / macOS `31f5faa` (差は記録ファイルだけ)、`qa status v0.5.1` は自動判定の問題 0 件。spec: [2026-10-08-noriba-v0.5.1-sidebar-collapse-design.md](2026-10-08-noriba-v0.5.1-sidebar-collapse-design.md)、plan: [../plans/2026-10-08-noriba-v0.5.1-sidebar-collapse.md](../plans/2026-10-08-noriba-v0.5.1-sidebar-collapse.md)

**要望 (洋一郎さん談)**:
- 「ファイルビューアを開いたときには、もちろんメインターミナルの幅も狭まります。できるだけ作業領域を広くするためには、作業に没頭している際にはサイドバーの表示内容にはほとんど興味を示さないことがほとんどです。そのため、サイドバーをたためる機能を作ると良さそうです」
- 「サイドバーの幅は、プロジェクト名の頭文字、ターミナルごとの状況を示す絵文字、といった『文字1文字分』程度の幅にまで縮められると良い」

**既存コードの調査結果 (2026-10-08)**:
- サイドバーの幅は `AppState::sidebar_width` (既定 288 px、`Sidebar::MIN_WIDTH_PX` 200 〜 `MAX_WIDTH_PX` 500) で、スプリッターのドラッグ (`noriba-gallery` `widgets/splitter.rs`、`app/input/mouse.rs`) で変わる。`workspace.toml` の `sidebar_width` に保存される (`state/persist.rs`)。
- レイアウトは taffy の widget tree (`crates/noriba-gui/src/layout.rs`) が `state.sidebar_width` をサイドバーのノードに入れて決める。右側 (ProjectHeaderBar / PreviewCarousel / MainTerminal / v0.5.0 のビューア) は残りの幅を使う。
- ターミナルの状況を示すバッジは v0.4.23 の絵文字 (👻 🔺 ✋ 🔊 ⏳、`TerminalBadges::stack`) がすでにある。

**brainstorming で決めること**:
- **たたんだときの見た目**: 1 文字幅の列に何を並べるか (プロジェクトの頭文字、ターミナルごとの状況の絵文字、アクティブの印)。プロジェクトとターミナルの階層をどう見せるか、たたんだ列のクリックでできること (プロジェクト / ターミナルの切り替え)。
- **切り替え方**: ボタン、ショートカット (`Ctrl+Shift+X` / `⌘X` の空きキー)、メニュー項目、スプリッターのドラッグで最小幅より狭めたらたたむ、など。
- **自動でたたむか**: ビューアを開いたときにたたむか、手動だけにするか。
- **保存**: たたんだ状態を `workspace.toml` に残すか。たたむ前の幅に戻せるか。
- **macOS / Windows の差**: 両 OS とも同じ widget tree なので共通にできる見込み。

### 3.36 v0.5.2 — OS 通知 (入力待ちを OS の通知で知らせる) 【2026-10-08 新設】

**Status**: ✅ 2026-10-09 完了 (tag `v0.5.2`)。Gate 2 (ブランチ全体のレビュー) は「With fixes」で、Critical / Important なし。洋一郎さんの判断で小さなコードの指摘も直し、Gate 1 を取り直した: Windows `3c6032f` / macOS `b9ae0a4` (差は記録ファイルだけ)、`qa status v0.5.2` は自動判定の問題 0 件。`feature/v0.5.2-os-notifications` に両 OS を実装した (Task 0-9)、手動 smoke は両 OS で通過。 経緯: **spec 承認済み (2026-10-09)**: [2026-10-09-noriba-v0.5.2-os-notifications-design.md](2026-10-09-noriba-v0.5.2-os-notifications-design.md)。以下はそこまでの経緯: brainstorming (設計は未承認だった)。2026-10-09 に案 A (各 OS のネイティブ API) と「spec の前に spike」が決まり、Windows の spike は完了 (成り立つ: [../spikes/2026-10-09-os-notifications-windows-spike.md](../spikes/2026-10-09-os-notifications-windows-spike.md))。macOS の spike も同日に完了 (成り立つ: [../spikes/2026-10-09-os-notifications-macos-spike.md](../spikes/2026-10-09-os-notifications-macos-spike.md))。**次は設計** (討議メモ §6 の 3・4)。討議メモ: [2026-10-08-noriba-v0.5.2-os-notifications-discussion.md](2026-10-08-noriba-v0.5.2-os-notifications-discussion.md)

**決まったこと (洋一郎さんの回答)**:
- 目的: (1) 入力待ちに気付けない (タスクバーの点滅 / Dock のバウンスだけでは弱い)、(2) エージェントが送る通知の本文 (OSC 9 / 777 / 99) を読みたい、(3) 通知のクリックでそのターミナルへ。長いコマンドの完了は今回の目的に入れない。
- 出す条件: noriba が背面のとき (別のアプリが前、最小化) + noriba が前にあってもアクティブでないターミナルが入力待ちになったとき。
- 設定: Terminal Settings と `settings.toml` に OS 通知のオン / オフ (既定オン) と「本文を隠す」。タスクバーの点滅 / Dock のバウンスは残す。

**再開時に決めること**: 実現方法 (Claude の推しは案 A = 各 OS のネイティブ API: Windows は WinRT `ToastNotificationManager` + HKCU の AUMID 登録、macOS は `UNUserNotificationCenter` で .app からの起動時だけ)、spec の前に spike (Windows のレジストリだけの AUMID、macOS の ad-hoc 署名での許可とクリック、.app の外での呼び出し) をやるか、その後の設計の各節。

### 3.37 v0.5.3 — アプリテーマ (App Themes: 8 concepts × Light / Dark) 【2026-10-09 新設】

**Status**: 完了 ✅ (2026-10-10 洋一郎さん承認、Gate 1 + Gate 2 通過、tag `v0.5.3`)。
Spec `docs/superpowers/specs/2026-10-09-noriba-v0.5.3-app-themes-design.md` 承認済み。

**スコープ**:
- GUI カラーテーマを 8 コンセプト (Sky, Ocean, Mountain, Meadow, Cute, Cool, Pro, Pop) × Light / Dark = 16 テーマから選択可能に (既定: Sky Light)。
- Settings モーダルを 3 タブ (Terminal, Appearance, Notifications) に分割 (540 × 600 DIP)。
- Dark テーマ選択時はウィンドウのタイトルバー / 外観もダーク化 (Windows DWM `DwmSetWindowAttribute` / macOS AppKit `NSAppearanceNameDarkAqua`)。
- 全 UI カラーおよびシャドウの陰影色味を `Palette` に集約。
- `[appearance]` 設定セクションの追加 (手動編集 typo に対する寛容なデシリアライズ)。

---

### 3.38 v0.5.4 — ターミナル間メッセージング (LAN 上のターミナル同士が passcode で認証して文字列を送り合う) 【2026-10-11 新設】

**Status**: 実装完了 (2026-10-13)。Gate 2 (2026-10-12) の Critical 7 件 + Important、および Gate 2 再レビュー
(2026-10-13) の Important 9 件 (ロール宛て送信の誘導、送信側の絶対期限、TXT 値のサニタイズ、pipe-busy の
無限ループ、macOS auto-enter の LF、エラー文の重なり、起動失敗の誤報告、`Drop` の UI 停止、MSG-004) を修正済み
(記録 `docs/superpowers/reviews/2026-10-12-noriba-v0.5.4-terminal-messaging-review.md` §10 / §11)。
✅ **2026-10-13 完了** (Gate 1: Windows `65df582` / macOS `afa0e65` で 11/11 gates pass、
`qa merge` / `qa status v0.5.4` 0 automated problems; Gate 2: 再レビュー + 検証で Critical / Important 0)。
Spec `docs/superpowers/specs/2026-10-11-noriba-v0.5.4-terminal-messaging-design.md`。

**スコープ**:
- プロジェクト単位の passcode (プロジェクトモーダル、マスク表示、`workspace.toml` に永続化)。
- `noriba-cli msg join / leave / status / list / send` (エージェントの非 TTY シェルから使える)。
- `noriba-messaging` クレート: Argon2id マスター鍵、一方向 project hash、HMAC 相互認証、HKDF + ChaCha20-Poly1305、mDNS (`_noriba._tcp.local.` + サブタイプ)。
- 受信者主権: `--auto-enter` の端末だけが Enter を押す (送信側 `--no-enter` が常に優先)。ブラケットペーストで 1 回の貼り付け、ESC / C0 / C1 は除去。
- サイドバー / プレビューカード / ヘッダーの ⚡ / ⏸️ バッジ (ヘッダーは attention ラベルを先頭に併記)。

---

### 3.39 v0.5.7 — メッセージの送信者ヘッダ 【2026-10-14 新設】

**Status**: ✅ **2026-10-14 完了** (Gate 1: Windows `a5346c4d` / macOS `8044a0e0` で 11/11 gates pass、`qa merge` / `qa status v0.5.7` 0 automated problems; Gate 2: `docs/superpowers/reviews/2026-10-14-noriba-v0.5.7-msg-sender-header-review.md`、ブランチ全体レビューの Important 1 件 (join していない送信者には返信できない — docs) を修正済み)。Spec `docs/superpowers/specs/2026-10-14-noriba-v0.5.7-msg-sender-header-design.md`、plan `docs/superpowers/plans/2026-10-14-noriba-v0.5.7-msg-sender-header.md`。

**決定** (洋一郎さん、2026-10-14):
1. 受信した本文の前に送信者を名乗る 1 行のヘッダを貼る (受信したエージェントが、ユーザーの入力と区別でき、返信先も分かるように)。
2. ヘッダの有無は受信側が join 時に決める (`msg join --raw` で外す、既定は付ける、送信側のフラグはなし)。
3. ターミナル ID は 36 文字の UUID を省略せずに載せる。

**スコープ**:
- ワイヤ: `MessagePayload.sender_role` (`#[serde(default)]`、`WIRE_VERSION` は 1 のまま)。ロールは UI スレッドで送信元ターミナルの join 状態から解決する。
- ヘッダ形式: `[noriba msg from <role|->@<host> <id|->]` + LF + 本文を 1 回のブラケットペーストで貼る (各値は `txt_value` を通す)。
- `msg join --raw` (ヘッダなしの素の本文)、`msg status` に `Sender-Header: ON | OFF`、改名によるホスト再構築でも `raw` を保つ。
- UI の変更なし。

---

### 3.40 v0.5.8 — ファイルビューアの PDF 対応 【2026-10-14 新設】

**Status**: ✅ **2026-10-15 完了** (Gate 1: WSL の修正 `822a860d`、ポップアップの修正 `11cbef07` / `c2a602e8`、注釈一覧パネルの削除 `3cc53488` のあとに取り直し、Windows `a40c0a4b` (記録 `b1fb90ab`) / macOS `b1fb90ab` (記録 `e7a47421`) で 11/11 gates pass、`qa merge` / `qa status v0.5.8` 0 automated problems; Gate 2: `docs/superpowers/reviews/2026-10-15-noriba-v0.5.8-pdf-viewer-review.md`、ブランチ全体レビューの Important 2 件を修正済み)。ブランチ `feature/v0.5.8-pdf-viewer`。Spec `docs/superpowers/specs/2026-10-14-noriba-v0.5.8-pdf-viewer-design.md`、plan `docs/superpowers/plans/2026-10-14-noriba-v0.5.8-pdf-viewer.md`、spike `docs/superpowers/spikes/2026-10-14-pdfjs-wkwebview-spike.md` (macOS + Windows、spec の前に実施)。

**決定** (洋一郎さん、2026-10-14、spec §1 の D1〜D15): 範囲は表示 + 注釈の読み出し + ページ番号付き引用 + 読み直し (新着マーカーは次の版)。今の殻に pdf.js を載せ `DocumentKind` で分岐する。modern build (6.4.299) のみ同梱し、古い WebKit では「更新が必要」と出す。バイトは `pdf/<version>` (ローダーのスナップショット) + `getDocument({data})`。PDF の上限は 50 MB (Markdown は 10 MB のまま)。canvas だけ仮想化。位置は `{page, y_ratio, zoom}` で `pdf_page` / `pdf_zoom` に保存。**2026-10-15 変更** (洋一郎さん): 注釈の一覧パネルとヘッダーの注釈数のチップは不要として外した。注釈はページ上のアイコンとポップアップで読む (spec D2 の改訂)。

**スコープ**:
- `noriba-viewer`: `DocumentKind`、`Quote` の `p.N` / `p.N-M`、`pdf-position` / `pdf-info` / `pdf-error` メッセージ、pdf.js の同梱と `build.rs` の表、CSP。
- `noriba-gui`: PDF のバイトの読み込みと `pdf/<version>` の配信、`PageSync` の PDF push、状態 (位置 / ページ数 / エラー)、`workspace.toml` の `pdf_page` / `pdf_zoom`。
- `noriba-gallery`: PDF のヘッダー (`p.N / M`)。
- QA: VIEW-044〜051 (051 は manual)。

**spike で分かったこと**: macOS の `openjpeg.wasm` は relaxed SIMD で JavaScriptCore が拒む (pdf.js が JS fallback に落ちる)、`{url}` と `{data}` は同速、全ページ canvas は 100 MB で 2 GB (仮想化と 50 MB 上限が必須)。

### 3.41 v0.5.9 — 変換中の文字の色分けと選択範囲の読みやすさ 【2026-10-16 新設】

**Status**: ✅ **2026-10-16 完了** (Gate 1: Windows `71f68a19` (記録 `dabb880d`) / macOS `dabb880d` (記録 `d0f7bd92`) で 11/11 gates pass、`qa merge` / `qa status v0.5.9` 0 automated problems; Gate 2: [`../reviews/2026-10-16-noriba-v0.5.9-ime-composition-colors-review.md`](../reviews/2026-10-16-noriba-v0.5.9-ime-composition-colors-review.md)、Important 1 件 = 選択範囲の文字色をセルごとに計算していた件を修正)。`feature/v0.5.9-ime-composition-colors`。spec [`2026-10-16-noriba-v0.5.9-ime-composition-colors-design.md`](2026-10-16-noriba-v0.5.9-ime-composition-colors-design.md)、plan [`../plans/2026-10-16-noriba-v0.5.9-ime-composition-colors.md`](../plans/2026-10-16-noriba-v0.5.9-ime-composition-colors.md)。

**スコープ**:
- 変換中の文字を、属性ではなくモード (属性 1 が 1 つでもあれば変換モード) で色分けする。入力モードは点線の下線、変換モードは変換中の文節がスキームの青の背景 + 読める文字色、他の文節は実線の下線 (文節の隙間あり)。
- 入力モードでは `cursor_wchar` の位置にキャレット (幅 2 物理ピクセル) を描く。
- 色はスキームから WCAG のコントラストで自動計算する (`noriba-render` の `grid/contrast.rs`、スキームごとの上書きや設定項目はなし)。
- マウスで選択した文字も、4.5 : 1 未満のときだけ読める色に替える (Campbell の白い選択範囲、Solarized)。
- QA: IME-005 改、IME-008〜011 (011 は manual)、RENDER-022。

### 3.42 v0.5.10 — 描画の軽量化 (入力・ホイール・カーソルキーの押しっぱなし) 【2026-10-17 新設】

**Status**: ✅ **2026-10-17 完了** (Gate 1: Windows `b4a24d47` (記録 `06f47e87`) / macOS `06f47e87` (記録 `d232c0db`) で 11/11 gates pass、`qa merge` / `qa status v0.5.10` 0 automated problems; Gate 2: [`../reviews/2026-10-17-noriba-v0.5.10-render-latency-review.md`](../reviews/2026-10-17-noriba-v0.5.10-render-latency-review.md))。`feature/v0.5.10-render-latency`。spec [`2026-10-17-noriba-v0.5.10-render-latency-design.md`](2026-10-17-noriba-v0.5.10-render-latency-design.md)、plan [`../plans/2026-10-17-noriba-v0.5.10-render-latency.md`](../plans/2026-10-17-noriba-v0.5.10-render-latency.md)。fmv (AKICHI) の計測の表は `docs/history.md` の v0.5.10 の節。

**スコープ**:
- グリッドの文字を `Canvas::draw_grid_glyph` に通し、Direct2D ではグリフをビットマップに焼いて貼る (`D2dGlyphCache`、焼き用コンテキストはフレームと別)。Windows の文字は premultiplied のスワップチェーンのため ClearType ではなく白黒。
- プレビューカードのグリッドを `draw_cached_layer` + `PreviewCardCache` で使い回す (内容が変わったときだけ、最大 100 ms 遅れ)。
- `render` の中から次のフレームを頼める (`Window::request_frame_after_render` / `request_frame_at`、期限のウェイカー `WM_NORIBA_DEADLINE`)。シェルに送っただけのキーは描かず、エコーの wake か `ECHO_FALLBACK` (32 ms) で描く。
- `WM_KEYDOWN` / `WM_CHAR` のリピート回数を PTY に送る (最大 64)、キー入力でカーソルの点滅をやり直す、動かなかったホイールは描かない。
- 計測 (fmv): 中身が届いてから Present まで p50 65 → 14.9 ms、p95 85 → 18.5 ms (最終計測 `5a02f424`)、フレーム p50 45 → 10.7〜11.1 ms。計測 #3 (電池) でカーソルを隠すだけのチャンクの後ろの待ちが p50 5.5 ms 残ったので、Task 13 (キーのエコー待ちのあいだ、カーソルの表示の切り替えだけの出力では描かない) を実施した (最終計測で、キーがカーソル非表示だけのフレームの後ろで待つ回数は 300 回中 0)。
- QA: RENDER-023〜032 (031 は manual)、WEV-018〜021、KEY-017、CLIP-037。

---

## 4. 中期版 (v0.4.0 以降)

| バージョン | スコープ | 判断根拠 |
|---|---|---|
| **v0.4.0** 【2026-09-17 主軸確定、2026-09-18 スコープ明確化、2026-09-19 完了】 | **ターミナル設定 UI** — Settings modal を新設し、以下 4 軸を runtime 変更 + `settings.toml` 永続化: (1) Font (family + size、インクリメンタル検索・マウスホイール/スクロールバードラッグ対応リスト)、(2) **Theme プリセット選択** (Campbell, Campbell PowerShell, One Half Dark, One Half Light, Nord, Dracula, Solarized Dark/Light, Monokai, noriba default light/dark の計 11 プリセットをリスト形式で選択 + 16色 ANSI パレットおよびミニターミナルプレビュー)、(3) Cursor shape (Block / Underline / Bar) + blink on/off、(4) WSL D&D path translation 設定トグル。※ボックスキャレット等のマルチバイト文字幅連動は v0.3.7 で先行完了済み。全セッション即時反映、48 項目 manual QA all pass | ✅ 2026-09-19 完了 (`v0.4.0`) |
| **v0.4.1** 【2026-09-19 新設、同日完了】 | **サイドバーのアクティブプロジェクト自動展開** — アクティブプロジェクトが変更された際 (Sidebar クリック、ショートカット `Ctrl+Shift+←/→` 等)、新規にアクティブになるプロジェクトがツリーの先頭に配置されると同時に、必ず所属しているターミナル一覧が表示された状態 (`expanded_projects` に含め、常に展開状態) になるようにする。非アクティブプロジェクトの Chevron クリック時はプロジェクトをアクティブ化せず純粋に開閉トグルのみ行うヒットターゲット分離も完了。5 項目 manual QA all pass | ✅ 2026-09-19 完了 (`v0.4.1`) |
| **v0.4.2** 【2026-09-18 後倒し: 旧 v0.3.7、2026-09-19 リナンバー: 旧 v0.4.1、同日完了】 | **Session crash recovery / notification UX** — PTY 異常終了検知、PreviewCard の "DEAD" バッジ表示 (Open Item #6 の完全解消)、右下オーバーレイの永続トースト通知 (再接続 / 削除 / 無視 CTA)、スクロールバック保持＋元 `PtySpec` による再接続 pathway、バックグラウンド異常終了通知、最大3件スタック表示、7 項目 manual QA all pass | ✅ 2026-09-19 完了 (`v0.4.2`) |
| **v0.4.3** 【2026-09-19 新設、2026-09-20 完了】 | **ターミナル名表示ルール＆カレントディレクトリ名連動** — event-driven Last-Change-Wins 調停 (OSC 7 cwd + OSC 0/2 title)、`Terminal::take_title_update` 消費型イベント通知、ConPTY タイトル重複排除解消 (シェルプロンプト連動)、spawn plant + shell 種別名 fallback による empty-name 4 UI 穴閉塞、`TerminalSpec::display_name` centralized helper、restore-path repair、`is_pathlike_title` heuristic による shell auto-emit exe path 抑制 (UTF-8 safe)。16 項目 manual QA all pass | ✅ 2026-09-20 完了 (`v0.4.3`) |
| **v0.4.4** 【2026-09-19 新設、2026-09-21 完了】 | **ベル対応 (Visual & Audio Bell)** — シェルからの BEL (0x07) 受信時の音声ビープ (`MessageBeep`)、視覚フラッシュ、非アクティブ時のタスクバー点滅 (`FlashWindowEx`)、バックグラウンドターミナルのベルインジケータ、Settings modal での動作切替 (`settings.toml`) | ✅ 2026-09-21 完了 (`feature/v0.4.4-bell-notification`) |
| **v0.4.5** 【2026-09-19 新設、2026-09-21 完了】 | **コードベースリファクタリング (長大ファイルのモジュール分割・関心の分離)** — 6 段階順次モジュール分割 (`crates/noriba-terminal/src/terminal.rs` [4,377 行] / `crates/noriba-gui/src/widget_tree/draw.rs` [2,039 行] / `crates/noriba-gui/src/state/modal.rs` [1,252 行] / `crates/noriba-gallery/src/viewer/modal_sections.rs` [1,171 行] / `crates/noriba-gui/src/window.rs` [1,524 行] / `crates/noriba-gui/src/app.rs` [3,678 行])、インラインテスト外部化、`platform/` OS 抽象化レイヤ新設 (`platform/windows/{mod,wnd_proc,input,timer,geometry,tests}` + `window.rs` 30 行 shim 化)、Win32 API 呼び出しの `Window::{invalidate,post_wake_message,get_client_rect,cancel_ime_composition,notify_ime_position,read_clipboard,write_clipboard,get_window_placement,post_quit_message}` メソッドカプセル化。1,000 行超ファイル 0 件・全 `pub use` 経路互換維持・全 automated (`cargo test --workspace` / clippy `-D warnings` / fmt) baseline pass count 維持・8 項目 manual QA all pass | ✅ 2026-09-21 完了 (`v0.4.5`) |
| **v0.4.6** 【2026-09-19 新設、2026-09-22 完了】 | **シェル統合 (OSC 133) によるセッション状態検知と UI 可視化 / コマンド完了通知** — PowerShell / WSL (bash/zsh) への OSC 133 (FTCS) フック注入により、入力待ち (Idle) / 実行中 (Running) / コマンド成否 (exit code) / 実行時間を検知。Sidebar / PreviewCard へのステータス・スピナー表示、バックグラウンド完了トースト通知・タスクバー点滅、Backlog (§5.2) ブロック単位履歴 UI 復活時のための布石データ構造。28 項目 manual QA + 性能閾値テスト3件 all pass | ✅ 2026-09-22 完了 (`v0.4.6`) |
| **v0.4.7** 【2026-09-19 新設、2026-09-23 完了、2026-09-24 QA-6 hotfix】 | **省電力・バッテリー最適化 (Power & Battery Optimization)** — 非アクティブ時/最小化時のカーソル点滅スレッド休止 (park) & 描画バイパス、カーソル点滅 OFF 時の無駄な再描画根絶、カーソル点滅時の部分描画 (MainTerminal `body_rect` 粒度 + D2D clip、walk error パス Pop 保証)、`WM_ACTIVATE`/`WM_SIZE` イベントによる `AppState.window_state.focused`/`minimized` キャッシュ、`App::render` Phase A/B split + Gate 1 minimized バイパス (OSC 133/crash/bell/dead-session は最小化中も継続)、`WM_POWERBROADCAST` + `GetSystemPowerStatus` による DC 検知 + spinner tick 66ms→500ms defer (foreground/AC/Unknown → 66ms fallback)、非focus 時 hollow `CursorStyle::Block` (Windows Terminal 派、Underscore/Bar 不変)、opus final review = Ready to merge [Critical 0 / Important 0]、15 項目 manual QA all pass (QA-6 は 2026-09-24 post-QA hotfix で `wnd_proc` の `WM_NORIBA_WAKE` iconic 経路の直接 `DispatchOp::Paint` dispatch 化 + QA コマンド訂正で最終 pass、design §9.2 参照) | ✅ 2026-09-23 完了 (`v0.4.7`) + 2026-09-24 QA-6 hotfix |
| **v0.4.8** 【2026-09-23 新設、2026-09-25 完了】 | **クラッシュ診断情報収集 (Crash Diagnostics)** — panic hook + SEH filter 共通 `CrashWriter` による JSON レポート + minidump 自動保存、two-phase config swap、privacy first opt-in default (`include_pty_output`/`include_action_history = false` — OSS 公開想定)、`ActionHistoryRing` 100件 (AtomicBool fast path で opt-in 無効時 Mutex ロック回避) + `Session.output_tail` 50行 + `AppSharedState`/`StateSnapshotSource` trait (Arc<Weak<dyn>> で App の Send 制約非汚染)、`ActionKind::KeyDown` 仮想キーコードのみ (Unicode scalar 絶対不含)、`ToastItem` enum 化 + `StartupCrash` variant、起動時 `last_launch.txt` timestamp diff で前回クラッシュ検出 + v0.4.2 toast パイプライン再利用、`noriba --crash-reports [--detail <name>]` CLI 閲覧、retention 20件 pure fn rotation、`SystemEnv` 収集 (RtlGetVersion/DXGI/etc.)、`build.rs` `RUSTC_VERSION` 埋め込み、windows-rs 0.62.2 API 対応 (8 features 追加、pin `=0.62.2` 維持)、SDD subagent-driven 25 tasks + 3 fix rounds、opus final review all findings addressed、10項目 manual QA all pass (post-QA hotfix: QA-2 `--seh-test` NG を検出、`*(null_ptr) = 42` が release build で UB として eliminate → `std::ptr::write_volatile` に置換で解決) | ✅ 2026-09-25 完了 (`v0.4.8`) |
| **v0.4.9** 【2026-09-25 新設、同日完了】 | **Windows GUI subsystem 化 (別コンソールウィンドウ抑止)** — `crate install` した `noriba.exe` を Explorer / PowerShell から起動した際に別コンソールウィンドウがおまけで開く問題を解消。`crates/noriba-gui/src/main.rs` 先頭に `#![windows_subsystem = "windows"]` を追加し Rust バイナリのデフォルト `console` subsystem を GUI subsystem へ切替 + `main()` 冒頭 (tracing init 直後) で `AttachConsole(ATTACH_PARENT_PROCESS)` (`Win32_System_Console` feature 追加) を呼び出して PowerShell 起動時の CLI 3モード (`--help` / `--version` / `--crash-reports [--detail]`) の stdout / stderr を親コンソールに担保 (Pattern B: `AllocConsole` フォールバックは意図的に非採用、失敗は `tracing::debug!` 経由診断可)。opus code review Critical fix: CLI branch の `print!`/`println!`/`eprintln!` を `write!`/`writeln! + .ok()` パターン (9 sites) に置換し Explorer 経由 shortcut `--help` / drag-drop-file → NULL stdio → `_print` panic の regression 回避。`NORIBA_TRACE_LOG` fallback は既存挙動維持、v0.4.8 crash diagnostics 透明。実装本体 15 行 + Cargo.toml 2 行の極小 diff、`cargo test --workspace` 1349 passed / 0 failed / 4 ignored (v0.4.8 baseline 完全維持)、opus final review all findings addressed、16 項目 manual QA (14 機能 + 2 regression coverage) all pass | ✅ 2026-09-25 完了 (`v0.4.9`) |
| **v0.4.10** 【2026-09-25 新設、同日完了】 | **キーボードショートカット体系の再設計 (mnemonic 統一)** — v0.3.6 で確立した shortcut inventory (Alt 群 5 + Ctrl+Shift 群 7 + Ctrl 単独群 1) の修飾キー使い分けが機能カテゴリと弱くしか対応していない問題を解消。**「全 shortcut を Ctrl+Shift 修飾に集約」する統一原則** を確立、2 大例外 (`Ctrl+,` = Settings [VS Code 慣習尊重] / `Shift+PgUp/PgDn` = Scroll [terminal 慣習尊重]) は doc 明記で維持。空間 mnemonic (横=terminal / 縦=project) で `Ctrl+Shift+←→` = terminal 前後 / `Ctrl+Shift+↑↓` = project cycle、Delete key 正規化で `Ctrl+Shift+D` = delete project (letter 三位一体 N/R/D)。副次効果として Alt 修飾が PTY に完全開放 → shell の Alt+B/F (word nav) / Alt+D / Alt+. が使えるようになる。macOS 対応 (v0.5.0-mac.4) 時の Cmd 主体 shortcut mirror hook 準備。実装本体は `shortcut.rs` の pattern match 書換のみで 30 行未満、他クレート/他ファイル波及なし。SDD 経由で 3 tasks + 1 fix round (plan defect: integration tests 更新漏れ) + 1 final-review fix wave (opus 3 Minor pre-merge 修復)、洋一郎さん ruling 3 件を ledger 記録、`cargo test --workspace` 1357 passed / 0 failed / 4 ignored、opus final review Ready to merge、20 項目 manual QA (8 categories) all pass | ✅ 2026-09-25 完了 (`v0.4.10`) |
| **v0.4.11** 【2026-09-24 新設、2026-09-25 v0.4.9 → v0.4.10 → v0.4.11 リナンバー、2026-09-26 完了】 | **ターミナル追加ボタンの統合 (3 pill → 単一 "+" ボタン + ShellPickerModal 起動)** — 現行 ProjectHeaderBar の PS5/PS7/WSL 3 pill を Material Symbols `add` (`\u{e145}`) の単一 IconButton に置換 (配置は現行位置のまま)、クリックで v0.3.6 導入済み ShellPickerModal (`last_spawned_shell` initial focus + Enter 確定 + 数字キー即確定) を起動、キーボード `Ctrl+Shift+T` 経路 (v0.4.10 で mnemonic 統一済み) と mouse 経路の UX 二重化を解消、shell リスト provider を集約して macOS 対応 (§4 v0.5.0-mac.4/.5) 時の分岐 hook を準備。ボタン視覚は選択肢 A (シンプル "+" アイコン) 単独で確定 (2026-09-24 洋一郎さん決裁、QA 中に Filled スタイル昇格)。macOS 対応 (v0.5.0-mac.1〜) と独立 feature branch で並走可能 | ✅ 2026-09-26 完了 (`v0.4.11`) |
| **v0.4.12** 【2026-09-26 新設・完了】 | **Crash writer 並列 self-dump デッドロック修正** — `crates/noriba-gui/tests/crash_writer.rs` が間欠的にハング (main c2058b6 で単独 8 回中 3 回、v0.4.8 由来)。実験 (並列 4/12 hang vs `--test-threads=1` 0/12、dump のみ直列化で 0/20) で「DbgHelp は single-threaded (MSDN: 複数スレッド呼び出しは呼び出し側で同期必須)」に反した `MiniDumpWriteDump` の同時呼び出しが root cause と確定。`crash/minidump.rs` に process-wide `static DBGHELP_LOCK: Mutex<()>` (poison-tolerant) を追加。回帰テスト `tests/minidump_concurrency.rs` (8 thread × 5 dump、60s deadline、fix 前 3/5 FAIL → fix 後 0/20) は lib の ~380 unit test と同居させると無関係スレッドとの self-dump deadlock を誘発するため専用 binary に隔離。`cargo test --workspace` 1387 passed / 0 failed / 4 ignored、clippy / fmt / check-mac clean | ✅ 2026-09-26 完了 (`v0.4.12`) |
| **v0.4.13** 【2026-09-29 新設】 | **文字選択の保持 (出力中も選択が解除されない)** — `Terminal::feed` の PTY 出力ごとの無条件選択クリアを撤去し、scrollback eviction に合わせて選択の行番号をずらす (端点の行が追い出されたら破棄)。代替スクリーンを抜けたとき / 画面全体の消去 (ED 2/3) で破棄、PTY に送るキー入力 / IME 確定 (`Session::prepare_for_typing`)・貼り付け / D&D・マウストラッキング中のクリック / ホイール転送で選択を解除。OS 非依存 (Windows / macOS 両方に効く)。1505 passed / 0 failed / 5 ignored、17 項目 manual QA all pass。詳細 §3.23 | ✅ 2026-09-29 完了 (`v0.4.13`) |
| **v0.4.14** 【2026-09-30 新設・2026-09-30 完了 (v0.5.0-mac.5a QA で判明)】 | **VT scroll region / line insert-delete** — `noriba-terminal` に DECSTBM (`CSI r`、画面外の bottom は画面最下行に切り詰め)、IND / NEL / RI、VT / FF (LF 扱い)、SU / SD、マージン対応の CUU / CUD / CNL / CPL、DECOM (`?6`)、IL / DL、ICH / DCH (全角の分割修復付き)、REP、DECAWM (`?7`)、DECSC / DECRC (`ESC 7/8`, `CSI s/u`) を実装。最終列の状態を明示的な `Screen::pending_wrap` にし、最終列での EL 1 / ED 1 の index panic も修正。macOS のログインシェルは `TERM=xterm-256color` で起動。モデル: 画面全体が領域なら `extend_buffer_by_one` / scrollback、部分領域は live 画面内で行を回転 (履歴には積まない)。行の移動は `terminal/{scroll,edit}.rs` の関数に集約し、`rotate_selection` / `wrapped` / `last_leader` の整合を保つ。ランダム不変条件テスト (24 seed × 2,000 step) が既存の 3 バグ (`Screen::clear` / `?1049l` のカーソル復元 / CUF の u16 overflow) を検出し修正。実アプリ出力の golden replay テスト (`tests/vt_golden.rs`、5 fixture、`cargo run -p noriba-pty --example vt_record` で録画、期待値は手書き + tmux 3.7c で照合、pre-fix main で 5 件中 4 件が fail)。ASCII print の性能は base +15% 以内 (195 ms → 187 ms)。BCE は §5.3 へ見送り。macOS `NORIBA_REQUIRE_METAL=1 cargo test --workspace` 1,773 passed / 0 failed / 1 ignored (ベンチマーク。base 1,655)、fmt / clippy / `cargo check-win` / `cargo check-mac` clean。10 件の task review approved、whole-branch review (opus) "With fixes" (Critical 0 / Important 3 / Minor 6) → fix wave 1 回 → re-review all addressed。Windows ホストの `cargo test --workspace` / clippy `-D warnings` と pixel snapshot 0 差分も pass、手動 QA 26 項目 (macOS M-1..M-18 + Windows W-1..W-8) all pass ([`docs/manual-qa-v0.4.14.md`](../../manual-qa-v0.4.14.md))。不変条件: 画面バッファの行を挿入 / 削除 / 置換する処理は `Terminal::selection` (絶対行) をずらすか破棄すること (v0.4.13 参照) | ✅ 2026-09-30 完了 (`v0.4.14`) |
| **v0.4.15** 【2026-09-30 新設・2026-09-30 完了】 | **マウスだけでコピー / ペースト** — 左ボタンでのドラッグ / ダブルクリック (単語) / トリプルクリック (行) の選択を、ボタンを離した時点でクリップボードへ自動コピー (copy on select、クリックだけで選択がなければ上書きしない)。ターミナル本体 (`MainTerminalBody`) の右クリックでクリップボードの文字列を貼り付け (既存の `App::paste_clipboard` → `send_as_paste`)。マウスアプリ (vim `mouse=a` / tmux `mouse on`) には右クリックを SGR のボタン 2 番として送り、Shift+右クリックは noriba 側の貼り付け。左以外のボタンは `MainTerminalBody` でだけ、左ボタンの操作 (選択 / splitter / スクロールバーのドラッグ) 中でないときだけ処理し、motion は `pressed_route` が `Pty` のボタンだけ送る (`InputRouter` に一度だけ書き、platform 層は Windows `WM_RBUTTONDOWN/UP` (左右でマウスキャプチャを共有) と macOS `rightMouseDown/Dragged/Up` の変換だけ)。`settings.toml` の新しい `[clipboard]` 節 (`copy_on_select` / `right_click_paste`、初期値はどちらも有効、schema version は上げない) と、Terminal Settings モーダル (540×580 DIP に拡大) の Clipboard 行の ON / OFF。テスト用 App では 2 機能とも OFF にし、Windows のテストは本物のクリップボードに触らない (中身を見るテストは macOS だけ)。Windows ホストの `cargo test --workspace` 1,886 passed / 0 failed / 6 ignored、Mac 実機の自動ゲート pass、pixel snapshot は Terminal Settings の場面だけに差分、手動 QA 35 項目 (macOS M-1..M-17 + Windows W-1..W-18) all pass ([`docs/manual-qa-v0.4.15.md`](../../manual-qa-v0.4.15.md))。詳細は §3.26 | ✅ 2026-09-30 完了 (`v0.4.15`) |
| **v0.4.16** 【2026-09-30 新設・2026-10-01 完了】 | **QA-1: QA 自動化の基盤** — 手動 QA の項目を `docs/qa/<area>.toml` のマニフェストに移し、`cargo xtask qa run` (lint / build / test / link / clippy / fmt / pixel) を両 OS で 1 コマンドにする。v0.4.13〜mac.5b の手動 QA 242 項目を分類して 178 マニフェスト項目 (auto 123 / manual 54 / measure 1、最終レビューの修正で VT-013 / RENDER-016 を追加した後の値) に移植、手動は 55 項目 (Before 242 → After 55) に削減。pixel ベースラインはリポ外 (`<data_local_dir>/noriba-qa/baselines/`)。3-gate は「両 OS の `qa run --record` が exit 0 / review / `qa status` が exit 0」に変更。spec: [`2026-09-30-noriba-v0.4.16-qa-automation-design.md`](2026-09-30-noriba-v0.4.16-qa-automation-design.md) | ✅ 2026-10-01 完了 (`v0.4.16`) (記録: Windows 2,075 / 0 / 6・11/11 gates、macOS 2,052 / 0 / 1、`qa status v0.4.16` exit 0) |
| **v0.4.17** 【2026-09-30 新設・2026-10-01 完了】 | **QA-2: Windows OS イベント合成** — `Runner` / `WinInputHost` を lib へ移し、本物の `wnd_proc` を持つ非表示ウィンドウへ `SendMessageW` でキー・マウス・D&D (HDROP) を合成、IME は `ImeReader` trait で偽装する。受け入れ条件: Windows の `reason = "os-event"` 項目の 7 割以上を `auto` に昇格 (現在 `automate_in = "v0.4.17"` は 5 行) | ✅ 2026-10-01 完了 (`v0.4.17`) (Windows の os-event 項目 5 件を auto へ昇格、新規 `windows-events.toml` の WEV-001..011 も auto、Windows の os-event 手動行は 5 → 0 (+ when-touched 4: CRASH-014 / CRASH-015 / WEV-012 / WIN-011)。記録: Windows 2,142 / 0 / 6・11/11 gates、macOS 2,052 / 0 / 1、`qa status v0.4.17` exit 0) |
| **v0.4.18** 【2026-09-30 新設・2026-10-02 完了】 | **QA-3: macOS OS イベント合成 + Metal snapshot** — NSEvent → `PendingInput` 変換を純粋関数化し、ライブ OS 状態を差し替え可能にする。`harness = false` のメインスレッド専用テストバイナリでセレクタ配線のスモーク、macOS 版 `App::test_render_offscreen` と Metal pixel snapshot (`pixel-gui` を macOS でも有効化)。受け入れ条件: macOS の `os-event` 項目の 7 割以上を `auto` に昇格し、macOS pixel ゲートをランナーに組み込む (現在 `automate_in = "v0.4.18"` は 21 行) | ✅ 2026-10-02 完了 (`v0.4.18`) (macOS の AppKit セレクタ → `PendingInput` → `MacHost` / `InputRouter` / `App` の翻訳層を、本物の `NSApplication` / `NSWindow` / `TerminalView` を通るプロセス内テストで検証。`harness = false` のメインスレッド専用バイナリ `crates/noriba-gui/tests/macos_events/` (`MacHarness`、`noriba_gui::test_runner`)、ライブな OS 状態は `platform/macos/os_state`、OS への副作用は `platform/macos/side_effects`、`App::new_test_app_on` 系の起動口、テスト用 `OffscreenWindow` (`constrainFrameRect:toScreen:` を素通しにするサブクラスを `build_main_window` に注入)。Task 0 の spike で、キー ウィンドウは作れない / key equivalent は window → main menu の順 / 一度も表示しないウィンドウにはマウスもスクロールも届かない / 合成キーは入力メソッドを通らない (KEY-013 は手動) と分かり、題名を絞った。`MetalBackend::render_offscreen` と Metal の pixel snapshot を入れ、`qa run` の `pixel-gui` / `pixel-gallery` が macOS で動く (初回 bless 済み、ベースラインはリポジトリ外)。`automate_in = "v0.4.18"` の 21 行をすべて auto に昇格、`docs/qa/macos-events.toml` に MEV-001..016、`when-touched` の manual 分割 7 行、macOS の manual 行 41 → 27、`os-event` の manual 行 23 → 9。フレーク 2 件を修正 (Mission Control が最前面のウィンドウの持ち主を最前面にする → `ShowMode::OffscreenBack`、AppKit の cold start 約 4 秒 → 遅延 warm-up)。最終レビュー "With fixes" (Critical 0 / Important 3 / Minor 8) → fix wave 1 回 → 再レビュー clean。記録: Windows `e472a5a` 11/11 gates・2,157 / 0 / 6・pixel 0 差分、macOS `472b7e5` (結果だけの差分) 11/11 gates・148 項目 pass・2,141 / 0 / 2 (基準 2,052 / 0 / 1)。手動 QA 31 行すべて OK (`qa status v0.4.18` exit 0)。設計 [`2026-10-01-noriba-v0.4.18-macos-event-synthesis-design.md`](2026-10-01-noriba-v0.4.18-macos-event-synthesis-design.md) 9 章) |
| **v0.4.19** 【2026-10-02 新設】 | **モーダルダイアログの OS モーダルウィンドウ化 (Native Modal Window)** — 将来の WebView コンポーネント配置時の Airspace 問題 (Direct2D でインライン描画したモーダルが子ウィンドウの下に隠れる問題) を解消するため、Windows のモーダルをメインウィンドウとは別の OS ウィンドウ (メインウィンドウが所有者、`WS_OVERLAPPED \| WS_CAPTION \| WS_SYSMENU`、タイトル `noriba v{version}`、オーナーのダークモードを引き継ぐ) に表示し、表示中はメインウィンドウを `EnableWindow(FALSE)` で無効にする。`App` は欲しいモーダルウィンドウの一覧を `Window::set_modal_surfaces` で宣言するだけで、生成・破棄は一番外側のハンドラ呼び出しの後に `platform/windows/modal.rs` が行う。入力 (キー / 文字 / IME / マウス) は main の `wnd_proc` → `Runner` → `InputRouter` にそのまま渡す。描画とヒット領域はインラインと共通 (`draw_modal_contents` / `push_modal_hits`)。生成に失敗したらインライン描画に戻る。閉じるときはオーナーを有効にしてから破棄する。macOS は変更なし (インライン)。QA `docs/qa/modal-window.toml` (MODAL-001..020)。詳細 §3.28、spec Rev.2 | ✅ 2026-10-04 完了 (tag `v0.4.19`) |
| **v0.4.20** 【2026-10-04 新設 (§5.3 から昇格)】 | **macOS のモーダルダイアログの OS ウィンドウ化 (Native Modal Window for macOS)** — v0.4.19 で Windows だけ行ったモーダルの別ウィンドウ化を macOS にも行い、WKWebView などの子ビューを置いてもモーダルが隠れないようにする (Airspace 問題)。v0.4.19 の「`App` が `ModalSurfaceSpec` で宣言し、platform が生成する」形を引き継ぎ、AppKit 側にモーダルのウィンドウ (メインウィンドウに付くシート、`beginSheet:completionHandler:`) の生成・Metal 描画・入力の受け渡し (`MacHost` → `InputRouter`) を足す。描画とヒット領域はインラインと共通、失敗時はインライン描画に戻る。QA MODAL-021..048 / MEV-017..025。詳細 §3.29 | ✅ 2026-10-05 完了 (tag `v0.4.20`) |
| **v0.4.21** 【2026-10-04 新設、同日 v0.4.20 → v0.4.21 へ後倒し】 | **メインウィンドウの重複起動抑止 (Single Instance)** — 誤操作や外部からの多重起動を防止し既存ウィンドウを最前面化。実行ファイルパス（`current_exe`）ハッシュに基づく同期境界（Windows: Named Mutex / macOS: flock ロックファイル）により、ドッグフーディング版（`~/.cargo/bin`）と開発テスト版（`cargo run`）が完全分離・共存。重複時はサイレントに exit 0。詳細 §3.30 | ✅ 2026-10-05 完了 (tag `v0.4.21`) |
| **v0.4.22** 【2026-10-05 新設】 | **囲み文字・機種依存文字の表示 (Enclosed Alphanumerics の 1 セル描画) + Windows のキー入力の修正** — 丸数字などの曖昧幅の囲み文字 (U+2460..U+24FF / U+2776..U+2793、`①` `⑳` `Ⓐ` `❶` `➓` 等) は、シェル・CLI のカーソル位置と合わせるため幅 1 のまま扱い、日本語フォールバックフォントの約 2 セル幅のグリフを `GridPainter` が 1 セルに横圧縮 (0.5 倍、クリップ付き、描画後に変換を復元) して、後続文字との重なりとカーソルによる上書きを解消する。CJK の囲み文字 (`㉑` `㈱` 等) は従来どおり幅 2、罫線は幅 1。グリフの折り返しは全グリフで無効化。あわせて Windows の ConPTY 入力 (非 ASCII の BMP 文字を win32-input-mode のキーイベントで送る、それにより効かなくなった Esc / Alt キーの修正) と、v0.3.6 以来 Windows で Alt キーがシェルに届いていなかった不具合の修正を含む。詳細 §3.31 | ✅ 2026-10-05 完了 (tag `v0.4.22`) |
| **v0.4.23** 【2026-10-02 新設 (§5.5 ② から昇格)、同日 v0.4.19 → v0.4.20 へ後倒し、2026-10-04 v0.4.20 → v0.4.21 → v0.4.22 へ後倒し、2026-10-05 v0.4.22 → v0.4.23 へ後倒し】 | **入力待ちの可視化 (Attention 状態)** — 複数の AI エージェント CLI (Claude Code / Codex CLI / Antigravity CLI など) を並べたとき、どれが止まって入力を待っているかを分かるようにする。デスクトップ通知のシーケンス (OSC 9 / OSC 777 / OSC 99、現状パーサー未対応) + タイトル変化 + BEL を組み合わせて「入力待ち」を検知し、Sidebar / PreviewCard にバッジ表示、「次の入力待ちのターミナルへジャンプ」ショートカットを追加、通知は既存の completion toast / タスクバー点滅 / 未読バッジの経路に乗せる。OS 非依存 (両 OS で動かす)。対象は「許可待ち」と「ひと仕事終わって次の指示待ち」の両方 (2026-10-02 決定)。詳細 §3.32 | ✅ 2026-10-06 完了 (tag `v0.4.23`) |
| **v0.4.24** 【2026-10-06 新設】 | **Windows のメニューバー + About ダイアログの改善** — Windows のメインウィンドウに macOS 版と同じようなメニューを付ける (`app/menu.rs` の OS 共通の定義を使い回す)。About ダイアログに中身をちゃんと出す (Windows は新設、macOS は AppKit 標準パネルの置き換えを検討)。メニューの作り方 (Win32 HMENU はダークにならない) と、v0.4.22 でシェルに送るようにした Alt / F10 との兼ね合いは brainstorming で決める (§3.33) | ✅ 2026-10-06 完了 (tag `v0.4.24`) |
| **v0.4.25 以降 / patch 枠** 【2026-09-25 新設 (macOS 対応期間中の Windows patch 枠); 2026-09-25 (3rd pass) v0.4.10/v0.4.11 → v0.4.11/v0.4.12、(4th pass) v0.4.11/v0.4.12 → v0.4.12/v0.4.13 shift (v0.4.10 shortcut 見直し + v0.4.11 unified shell launch が占有)、2026-09-29 v0.4.13 文字選択の保持が占有して v0.4.14 以降へ shift、2026-09-30 v0.4.14 を VT scroll region 修正が占有して v0.4.15 以降へ shift、2026-09-30 (4th pass) v0.4.15 をマウスでのコピー / ペーストが占有して v0.4.16 以降へ shift、2026-10-01 (5th pass) v0.4.16〜v0.4.18 を QA 自動化 3 フェーズが占有して v0.4.19 以降へ shift、2026-10-02 (3rd pass) v0.4.19 を入力待ちの可視化が占有して v0.4.20 以降へ shift、2026-10-02 (4th pass) v0.4.19 をモーダルウィンドウ化が占有して v0.4.21 以降へ shift、2026-10-04 v0.4.20 を重複起動抑止が占有して v0.4.22 以降へ shift、2026-10-04 (3rd pass) v0.4.20 を macOS のモーダルウィンドウ化が占有して v0.4.23 以降へ shift、2026-10-05 v0.4.22 を囲み文字表示改善が占有して v0.4.24 以降へ shift、2026-10-06 v0.4.24 を Windows のメニューバー + About ダイアログが占有して v0.4.25 以降へ shift】 | **macOS 対応期間中の Windows 側新機能・改善は patch bump として release** — 通常 semver では minor bump 相当の新機能を patch に含める「ゆるい semver」運用 (noriba は binary 配布のため実害なし)。スコープは洋一郎さん判断で随時決定 (bug fix / small UX 改善 / v0.4.9〜v0.4.11 派生要望など)。macOS 全 phase 完了時に v0.5.0 で cross-platform 初回 release と合流 | ⏳ 随時 (v0.4.13 完了後) |
| **v0.5.0-mac.0** 【2026-09-25 完了】 | **macOS Phase 0: 技術検証 PoC (Technology Spike / 意思決定ゲート)** — 7 spike (spike-01 NSWindow + イベントループ / spike-02 CAMetalLayer + 矩形描画 / spike-03 CoreText グリフ描画 [英数/CJK/絵文字] / spike-04 portable-pty unix backend + zsh 対話 / spike-05 NSTextInputClient + IME / spike-06 Metal partial redraw [Q5 検証] / spike-07 `.app` bundle + `codesign` + `notarize` dry-run) 全 pass、PIVOT trigger **0 件**発動、Mini-gate ✅ GO (2026-09-25 approval `ee7dae1`)、Full-gate ✅ GO (2026-09-25 approval `814bc76`)。**🎉 Q5 positive finding**: Metal partial redraw works on macOS (Windows v0.4.7 撤回対称の positive difference、v0.5.0-mac.5 で採用可)。**Critical Foundation finding**: NSTextInputClient conform だけでは何も起きない、`-interpretKeyEvents:` forward 必須 (Apple docs 未記載、winit source から発掘)。Findings: [`docs/superpowers/spikes/2026-09-25-macos-tech-poc-findings.md`](../spikes/2026-09-25-macos-tech-poc-findings.md)、Decision: [`docs/superpowers/decisions/2026-09-25-macos-poc-gate-decision.md`](../decisions/2026-09-25-macos-poc-gate-decision.md)、spike code は archive tag `archive/spike-macos-tech-poc-2026-09-25` に保存 | ✅ **2026-09-25 完了** (`v0.5.0-mac.0` release tag) |
| **v0.5.0-mac.1a** 【2026-09-25 新設、2026-09-26 mac.1a/mac.1b に分割】 | **macOS Phase 1a: 周辺基盤 & クロスチェック Gate** — クロスチェック Gate 新設 (`cargo check-mac` = `clippy --target aarch64-apple-darwin -- -D warnings`)、`noriba-gui` の crate 全体 gate → モジュール単位 gate 化 (non-Windows stub `main`)、`noriba-gallery` の dead code 解消、`noriba-pty` の `NativePty` 共通化 (`conpty.rs` → `native.rs`)、`noriba-config` の `dirs` crate 経由 path 解決 (Windows 側も dirs 移行)、フォント default の platform 分岐 (Windows `Cascadia Mono` / macOS `Menlo`)、macOS login shell 型追加 (`ShellKind::Login` 等) とシェルの platform 可用性判定、`platform/macos/` 骨組み (9 ファイル、`todo!()`)。**Windows 側 baseline 完全非破壊** (`cargo test --workspace` 全 pass / clippy `-D warnings` clean / fmt clean / `cargo check-mac` clean)。設計書 [`2026-09-26-noriba-v0.5.0-mac.1a-foundation-design.md`](2026-09-26-noriba-v0.5.0-mac.1a-foundation-design.md) 相当 | ✅ 2026-09-26 完了 (`feature/mac-1a-foundation`、1386 passed / check-mac clean / 14 項目 manual QA all pass) |
| **v0.5.0-mac.1b** 【2026-09-26 新設 (mac.1 分割の後半)】 | **macOS Phase 1b: 描画・テキスト抽象化** — `RenderBackend` / `TextLayoutEngine` / `FontLoader` trait 定義 + Direct2D 実装 (Metal / CoreText 実装は空、v0.5.0-mac.2 以降で埋める)、`noriba-gui` 側の `D2D1_COLOR_F` / `D2D_RECT_F` / `Matrix3x2` 等の型露出を trait 越しに隠蔽、`noriba-gallery` primitive (`RoundedRect`/`Text`/`Icon`/`IconButton`/`ElevationShadow`/`FocusRing`) の trait 経由描画置換、CoreText binding 選定。mac.1a より高リスクなため分離、詳細設計は mac.1a merge 後に brainstorming | ✅ **2026-09-27 完了** (`feature/mac-1b-render-abstraction`、1450 passed / snapshot gate 0 差分 / check-mac clean / 14 項目 manual QA all pass) |
| **v0.5.0-mac.2** 【2026-09-25 新設、2026-09-27 完了】 | **macOS Phase 2: Initial integration (統合ターミナル 1 画面 + 日本語 IME)** — Apple Silicon Mac 実機上で `noriba-gui` の `NSWindow` + `CAMetalLayer` + `MetalBackend` / `MetalCanvas` + `CoreTextFontLoader` + `portable-pty` Unix backend (`NativePty`) + `GridPainter` を統合。ターミナル 1 画面が起動し、シェル (zsh) とのリアルタイム対話（キー入力、コマンド実行、矢印キー移動、Ctrl+C/D、`NSTextInputClient` 日本語 IME [インライン下線＋変換候補窓追従＋確定]、リサイズ、exit 終了）が動作。3-gate all green (`cargo test --workspace` 100% pass / clippy / fmt / `cargo check-mac` clean / whole-branch review 修正適用 / 10 項目 manual QA all pass [`docs/manual-qa-v0.5.0-mac.2.md`]) | ✅ **2026-09-27 完了** (`feature/mac-2-initial-integration`) |
| **v0.5.0-mac.3** 【2026-09-25 新設、2026-09-28 Rev.2 re-plan・完了】 | **macOS Phase 3: GUI コア統合** — Taffy レイアウトによる Sidebar / PreviewCarousel / MainTerminal / ProjectHeaderBar の macOS 描画 (`noriba-gallery` primitive の Metal 実装)、Modal 基盤 (Scrim / ModalFrame) の Metal 描画、マウス/キーボード基本操作は Windows `Runner` から抽出した **共有 `InputRouter`** (`app/input/router.rs` + `InputHost` trait、VK + MOD_* を共通語彙とする) 経由に変更 (当初案の `NSEvent → noriba-input::Key` 直接変換は Rev.2 re-plan で不採用)、Retina (2x/3x scale) 対応、hollow cursor 描画 (v0.4.7 由来)、multi-monitor 基本対応を配線済み。`cargo check-win` gate 新設 | ✅ 2026-09-28 完了 (`feature/mac-3-gui-core`、詳細 §3.22) |
| **v0.5.0-mac.4** 【2026-09-25 新設、2026-09-27 スコープ調整、2026-09-29 完了】 | **macOS Phase 4: Cocoa UX + IME 発展** — （※基本的な日本語 IME 入力・インライン表示・候補枠追従は v0.5.0-mac.2 で前倒し完了済み）。文節ごとの属性装飾・複雑な preedit 表現のリッチ化、Cmd 主体ショートカット (`Cmd+C/V/T/W/N/R/,/Q/1..9/←→/Delete/Option+←→`) と `shortcut.rs` の cfg 分岐、`NSMenu` グローバルメニューバー (App/File/Edit/View/Window/Help)、`NSDraggingDestination` によるファイル D&D (`format_drop_payload` 共有)、`Cmd+Q` 安全終了 (`applicationShouldTerminate:` → `NSTerminateCancel` + `App::on_close_request` 再問い合わせ → `ExitAppModal`、当初案の `NSTerminateLater` から変更)、`~/Library/Application Support/noriba/` への settings.toml / workspace.toml 保存/復元、ShellPicker 候補 1 件時の UX (即起動 or picker)。詳細 revision history 2026-09-29 行 | ✅ 2026-09-29 完了 (`v0.5.0-mac.4`) |
| **v0.5.0-mac.5a** 【2026-09-25 新設 (旧 mac.5)、2026-09-29 5a/5b に分割、2026-09-30 完了】 | **macOS Phase 5a: Feature parity (OS 境界)** — `platform/macos/event_loop.rs` の behaviour-neutral 分割、v0.4.6 シェル統合 (zsh `.zshenv` shim / bash `--rcfile` login エミュレート / `PtySpec.env` / hook dir 共通化 / WSL `~/.zshenv` 漏れ修正 / OSC 7 percent-encode)、v0.4.7 電源 (IOKit AC/Battery + Low Power Mode)、v0.4.4 ベル (`NSBeep` + Dock 1 回バウンス)、v0.4.8 クラッシュ診断 (signal handler + `TriggerKind::Signal` + 実 SystemEnv + 起動時 toast + panic ダイアログ、minidump 相当は OS の `.ips` に委任)、v0.4.2 DEAD toast の signal 名、画面構成変化への追従 (multi-monitor 完全対応)。詳細 §3.25 | ✅ 2026-09-30 完了 (`v0.5.0-mac.5a`) |
| **v0.5.0-mac.5b** 【2026-09-29 新設 (旧 mac.5 の分割後半)】 | **macOS Phase 5b: 描画系 Polish** — Q5 Metal partial redraw (`begin_partial_frame` の Metal 実装 + `App::render` からの利用、cursor blink の dirty rect)、遮蔽ウィンドウ (`NSWindowOcclusionState`) 時の描画スキップ、`CAMetalDisplayLink` 導入、Elevation shadow の Metal 実装 (`create_shadow` / `draw_shadow`)、SF Mono (システム等幅 UI フォント) 既定化の判断、Apple Silicon 最適化 | ✅ 2026-09-30 完了 (手動 QA pass、省電力の測定は見送り。詳細 §3.27) |
| **v0.5.0-mac.6** 【2026-09-25 新設、2026-09-29 Developer ID 署名・公証を v1.0.0 へ見送り】 | **macOS Phase 6: ローカルでの .app 化** — `cargo xtask bundle [--install] [--sign <identity>]` による `noriba.app` (Info.plist / `.icns` / Hardened Runtime + ad-hoc または自己署名、entitlements なし) と、Finder 起動時の `LANG` 付与。2026-10-06 洋一郎さん指示によりローカルでの `.app` 化に絞り、CI は §5.3 Backlog へ。Developer ID 署名 / 公証は v1.0.0 のまま (2026-09-29) | ✅ **2026-10-06 完了** (§3.34) |
| **v0.5.0** 【2026-09-25 定義変更、2026-10-06 再定義】 | **ファイルビューア (WebView の土台 + Markdown) + 最初の両 OS 同時公開** — §5.5 ① のファイルビューアの最初の版。ターミナルの右隣 (PreviewCarousel の下、MainTerminal と同じ高さ、間にスプリッター) に WebView (Windows: WebView2 のビジュアル方式 / macOS: WKWebView) を置き、Markdown を表示する。詳細な範囲 (`noriba open` / `close` と IPC、ターミナルごとの状態、自動で読み直す、Preview / Raw、Copy on Select などのどこまでを入れるか) は spec で決める。要件と方式は [`2026-10-01-noriba-file-viewer-discussion.md`](2026-10-01-noriba-file-viewer-discussion.md) (2026-10-04 合意)。機能追加として minor を上げる (2026-10-06 洋一郎さん判断)。最初の両 OS 同時公開も兼ね、macOS 版は ad-hoc 署名 (未公証) で配布する (署名・公証は v1.0.0)。`v0.5.0-mac.*` は v0.5.0 の pre-release として名前を変えず、v0.5.0 のタグは mac.6 の merge 後に打つ (mac.6 は 2026-10-06 に merge 済み)。旧定義 (2026-09-25: mac.6 完了時の初回同時リリース) と旧スコープ (コマンドパレット / 履歴検索 / ブロック単位履歴、§5.2 Backlog) は置き換え | ✅ **2026-10-08 完了** (tag `v0.5.0`)。Gate 1: Windows `644b0f0` / macOS `6ecc1ef` で 11/11 ゲート、`qa status v0.5.0` は問題 0 件。Gate 2: ブランチ全体のレビュー "With fixes" → 修正 1 回 → 再レビューで全項目対応済み。spec [`2026-10-06-noriba-v0.5.0-file-viewer-design.md`](2026-10-06-noriba-v0.5.0-file-viewer-design.md) |
| **v0.5.1** 【2026-10-08 新設】 | **サイドバーを折りたたむ** — 作業に集中しているあいだ (特にファイルビューアでメインターミナルが狭くなったとき) の作業領域を広げるため、サイドバーを「文字 1 文字分」程度の幅 (プロジェクト名の頭文字、ターミナルごとの状況の絵文字) までたためるようにする。詳細は §3.35 | ✅ 2026-10-08 完了 |
| **v0.5.2** 【2026-10-08 新設】 | **OS 通知** — 入力待ち (v0.4.23) を OS の通知 (Windows のトースト / macOS の `UNUserNotificationCenter`) で知らせ、エージェントの通知の本文を表示し、クリックでそのターミナルへ移る。詳細は §3.36 | ✅ 2026-10-09 完了 (tag `v0.5.2`、[spec](2026-10-09-noriba-v0.5.2-os-notifications-design.md)) |
| **v0.5.3** 【2026-10-09 新設、2026-10-10 完了】 | **アプリテーマ (App Themes)** — 8 コンセプト × Light / Dark = 16 テーマ。Settings モーダルを 3 タブ (Terminal / Appearance / Notifications) に分割し、Appearance タブから選択。ダークテーマ時はウィンドウタイトルバーもダーク化。詳細は §3.37 | ✅ 2026-10-10 完了 (tag `v0.5.3`、[spec](2026-10-09-noriba-v0.5.3-app-themes-design.md)) |
| **v0.5.7** 【2026-10-14 新設】 | **メッセージの送信者ヘッダ** — 受信した本文の前に `[noriba msg from <role>@<host> <UUID>]` を貼る、`msg join --raw` で外す | ✅ 2026-10-14 完了 (`feature/v0.5.7-msg-sender-header`) |
| **v0.5.8** 【2026-10-14 新設】 | **ファイルビューアの PDF 対応** — pdf.js (modern build 6.4.299) をビューアの殻に同梱、`p.N` 付きの引用、ページ上の注釈のポップアップ、読み直しで同じページに戻る、`pdf_page` / `pdf_zoom` の復元 | ✅ 2026-10-15 完了 (`feature/v0.5.8-pdf-viewer`、Gate 1: Windows `b1fb90ab` / macOS `e7a47421`) |
| **v0.5.9** 【2026-10-16 新設】 | **変換中の文字の色分け + 選択範囲の読みやすさ** — 変換中の文節をスキームの青の背景 + 読める文字色、他の文節を実線の下線、未変換を点線の下線 + キャレットで描き分け、マウスの選択範囲も読める色にする (色はスキームから自動計算) | ✅ 2026-10-16 完了 (`feature/v0.5.9-ime-composition-colors`) |
| **v0.5.10** 【2026-10-17 新設】 | **描画の軽量化** — グリフのビットマップキャッシュ (Direct2D)、プレビューカードの使い回し (最大 100 ms 遅れ)、`render` 内から次のフレームを頼む仕組み、シェルに送っただけのキーは描かない、リピート回数、押下でカーソルの点滅をやり直す、動かなかったホイールは描かない (§3.42) | ✅ 2026-10-17 完了 (`feature/v0.5.10-render-latency`) |
| **v0.5.11+** 【2026-10-06 新設、2026-10-15 PDF は v0.5.8 に決まったので v0.5.9 以降、2026-10-16 v0.5.9 が IME の色分けに決まったので v0.5.10 以降、2026-10-17 v0.5.10 が描画の軽量化に決まったので v0.5.11 以降】 | **ファイルビューアの拡張の残り** → #46, #47, #48 — コードのシンタックスハイライト + 行番号 (highlight.js)、画像 (PNG / JPG / SVG)、PDF の新着注釈マーカー (要件 D)。いずれも 2026-10-04 の合意済み要件 (Quote コピー `[📋 Quote \| Plain]` は v0.5.0 で実装済み) | v0.5.10 の後の候補 |
| **v0.6.0+** | Polish (accessibility / 高負荷 rendering profile / i18n / リガチャ表示 / user-configurable key map / **fine-grained color editor** — ANSI 16 色個別編集 or カスタムテーマ自作 UI) | 実運用フィードバックベースで優先度判定 |
| **v1.0.0** 【2026-09-25 定義補強、2026-09-29 macOS 署名・公証を追加】 | **Cross-platform 統合安定版** (docs 整備 / インストーラ [Windows Store + macOS `.dmg`] / **macOS Developer ID Application 署名 + Apple Notary Service 公証 (`notarytool` + `stapler`) + CI の署名・公証ステップ + 証明書 / App-Specific Password の GitHub Secrets 管理** [2026-09-29 v0.5.0-mac.6 から移動、Apple Developer Program 登録を含む] / `noribasvc` [Windows] + LaunchAgent [macOS] 再評価 / VoiceOver・NSAccessibility 対応判定 / Intel Mac サポート判定) | v0.5.x / v0.6.x が両プラットフォームで実運用に耐えたと判断できてから |

---

## 5. Backlog (件数ベースで復活判定)

### 5.1 Shell backends (元 v0.4.0 主軸 → 全 Backlog)

洋一郎さん自身が使わないため即着手対象外。OSS 公開後、他ユーザー (contributor / issue reporter) から要望件数 3 件以上、または具体的 pain point 提示があった場合に v0.4.x のいずれかへ復活。

| 項目 | 元位置 | 復活判定基準 |
|---|---|---|
| **SSH shell** (接続プロファイル、ブックマーク、SSH key/agent 統合、セキュリティ設計) | 元 v0.4.0 主軸 (design doc §11 / ui-reset spec §9) | GitHub issue 3 件以上 or Windows 上での特殊需要 |
| **fish shell** | ui-reset spec §8 Open Item #1 で v0.4.0 送り | 同上 |
| **nushell** | ui-reset spec §8 Open Item #1 で v0.4.0 送り | 同上 |
| **cmd.exe first-class** | cwd tracking (P5) では対応済みだが `ShellChoice` の first-class メンバーではない | 同上 |

### 5.2 UI 依存機能 (mockup / 実運用フィードバック待ち)

| 項目 | 元位置 | 復活条件 |
|---|---|---|
| **Read Only モード** | design doc §11.2 | v0.3.0 のマルチセッション + status line 設計が固まった (= 現状 v0.3.0 完了で条件クリア済み)、次に洋一郎さんの再 brainstorming 起動待ち |
| **コマンドパレット / 履歴検索 / ブロック単位履歴** 【2026-09-22 §4 中期版から降格】 | 元 v0.5.0 (中期版 §4) → §5.2 Backlog | モックアップ discovery 完了 **かつ** 洋一郎さんの明示 GO (MEMORY [`feedback_mockup_first_ui_discovery`](../../../.claude/projects/C--Users-yoichiro-projects-noriba/memory/feedback_mockup_first_ui_discovery.md))。v0.4.6 (OSC 133) で導入されるプロンプト・コマンド・出力の境界メタデータ (ブロック単位履歴データ構造) は本 Backlog 群への布石として保持済み |
| ~~**dark theme (app theme)**~~ | ~~元 v0.6.0+~~ | **v0.5.3 で App Themes (8 concepts × Light/Dark) として GUI テーマを実装完了。※v0.4.0 はターミナルカラースキーム** |
| **Per-workspace window geometry override** 【2026-09-17 追加】 | v0.3.4 non-goal | v0.3.4 の global 実装がリリースされた後、複数 workspace 利用時に「プロジェクトごとに配置を変えたい」需要が実運用で出た場合 |
| **Fine-grained color editor** (ANSI 16 色個別編集 / カスタムテーマ作成 UI) 【2026-09-17 追加】 | v0.6.0+ 内訳 | v0.4.0 プリセット選択でカバーできない需要が出た場合 (プリセット追加要望とどちらが多いかで判定) |

### 5.3 UX / 品質改善 (実運用トリガー待ち)

| 項目 | 元位置 | 復活条件 |
|---|---|---|
| **`qa status` が HEAD と記録のコードのずれを警告する** → #56 【2026-10-05 v0.4.22 のレビューで提案】 | `xtask/src/merge.rs` (`status` / `results::verdict`) | `qa merge` / `qa status` は 2 つの記録同士が同じコードかどうかだけを見ていて、記録のあとに入ったコードの変更 (記録ファイル以外の差分) は検出しない。手動 QA を外した (2026-10-05) ので自動判定が Gate 1 のすべてになり、v0.4.22 では記録のあとに xtask の変更 (`caf44f1`) が入った。HEAD と記録のコミットの間に記録ファイル以外の差分があれば警告を出す。次に同じことが起きたら着手 |
| **囲み文字の縮小倍率を実際のグリフの幅から決める** → #8 【2026-10-05 v0.4.22 の Gate 2 前のレビューで判明、洋一郎さん判断 (B2) で見送り】 | `crates/noriba-render/src/grid/mod.rs` (`GridPainter::draw_glyph`) | v0.4.22 は 1 セル幅の曖昧幅の囲み文字 (U+2460..U+24FF / U+2776..U+2793) を常に 0.5 倍に横圧縮する。日本語フォールバックフォント (約 2 セル幅のグリフ) では正しいが、もともと 1 セル幅で描くフォント (Iosevka など) を Terminal Settings で選ぶと半分の細さになる。倍率を `min(1, セル幅 / グリフの送り幅)` にするには Canvas / FontLoader にグリフ幅の計測が必要 (D2D と Metal の両方)。そういうフォントを日常で使う報告が出たら着手 |
| **ターミナルのタイトルが変わるたびに `workspace.toml` を書き直す** → #21 【2026-10-03 v0.4.19 の QA (QAT-004 の確認) で判明】 | `crates/noriba-gui/src/app/sync.rs` (`sync_terminal_names`) / `crates/noriba-gui/src/state/persist.rs` (`run_save_loop`) | OSC 0/2 のタイトルが変わると `TerminalSpec.name` を書き換えて `mark_dirty()` を呼ぶため、タイトルを頻繁に変えるアプリ (Claude Code のスピナー付きタイトルなど) を動かしている間は、最後の変更から 500 ms 後の保存が数秒おきに続く (実測: アイドル中の 45 秒の間にも更新)。動作に害はないがディスクへの書き込みが続き、一時的なタイトル (スピナーの記号入り) がそのまま保存・復元される。対策案: 名前だけの変更は保存間隔を長く取る (例: 数十秒にまとめる / 終了時の flush に任せる)、または OSC 由来の名前を保存対象から外し cwd 由来の名前だけを保存する。ノート PC のバッテリーや SSD への書き込みが気になったら |
| ~~**macOS のモーダルを別ウィンドウ (NSPanel / シート) にする**~~ 【2026-10-03 v0.4.19 で Windows だけ実施; **2026-10-04 洋一郎さん指示により v0.4.20 (§3.29) へ昇格**】 | v0.4.19 spec §1.2 / roadmap §3.28 | macOS に WebView (WKWebView) 等の子ビューを置くとき。Windows の `Window::set_modal_surfaces` と同じ「App が宣言、platform が生成」の形で、AppKit 側の生成・入力の受け渡しを足す |
| **ネイティブのモーダルがメインの D3D / D2D デバイスを共有する** → #68 【2026-10-03 v0.4.19】 | v0.4.19 spec §7 | モーダルを開くたびに `GraphicsDevice` を作っている (数十 ms 程度)。開く遅さが気になったら `D2dBackend` がデバイスを共有できるようにする |
| **ネイティブのモーダルを開くときのフェード** → #52 【2026-10-03 v0.4.19】 | v0.4.19 spec §5.2 | ウィンドウが表示された時点で不透明。DWM のアニメーションで足りなければ `WS_EX_LAYERED` 等を検討 |
| **Preview 10+ terminals の performance profile** | ui-reset spec §8 Open Item #7 | 実運用で該当ケース報告 or Windows Terminal AtlasEngine 方式への昇格判断 |
| **Undo/redo** → #53 | P4 spec §640 | v0.4.0+ 目安、GUI 編集操作の複雑化次第 |
| **workspace.toml GUI 編集 UI** | P4 spec §641 | 現状 debug/support 用途で外部エディタ想定、常時 UI は不要 |
| **UUID v7 化** | P4 spec §643 | 差し迫った理由なし、schema バージョン変更時に検討 |
| **ヘルスチェック / heartbeat による pre-crash 検知** → #55 | 本 doc §3.3 | 実運用でクラッシュ頻度が問題化した場合 |
| **XTVERSION 応答を noriba-gui バージョンに揃える** → #7 【2026-09-25 v0.4.9 code review Finding 4】 | `crates/noriba-terminal/src/terminal/vt/csi.rs::write_xtversion` | 現状 `noriba-terminal` の crate version (`0.0.1`) を返す。全リリースで同一文字列になり feature detection が機能しない。`option_env!` or build script or version crate で `noriba-gui` の `env!("CARGO_PKG_VERSION")` を注入する fix が必要。トリガー: 外部ツールから XTVERSION 応答を参照するユースケースが実運用で発生した場合、または OSS 公開後の user demand |
| **CLI mode 出力の CP_UTF8 明示化** 【2026-09-25 v0.4.9 code review Finding 8】 | `crates/noriba-gui/src/main.rs` AttachConsole 直後 | 現状 pipe redirect (`noriba --crash-reports > out.txt`) 時に親コンソールが legacy CP932 なら CJK JSON が garble する可能性。`SetConsoleOutputCP(CP_UTF8)` / `SetConsoleCP(CP_UTF8)` を AttachConsole 成功直後に呼ぶ fix。トリガー: 洋一郎さんまたは OSS ユーザーが日本語入り crash report を pipe redirect して garble を報告した場合 |
| **Minidump の out-of-process 化 (helper process から `MiniDumpWriteDump`)** → #22 【2026-09-26 v0.4.12 調査で判明】 | `crates/noriba-gui/src/crash/minidump.rs` | v0.4.12 で同一プロセス内の同時呼び出しは `DBGHELP_LOCK` で解消したが、in-process self-dump は他スレッドを suspend するため、suspend されたスレッドが loader lock / heap lock を保持していると deadlock しうる (lib unit test ~380 本と並走させた際に実際に再現)。Microsoft 推奨は別プロセスからの dump。実運用で crash 時 hang が報告された場合、または crash diagnostics を強化するタイミングで helper process 方式 (`noriba.exe --dump-helper <pid>` 等) を検討 |
| **DCS/SOS/PM/APC 文字列ペイロード (`ESC P`/`X`/`^`/`_`) が生テキストとして表示される** → #4 【2026-09-28 v0.5.0-mac.3 Task 11e で判明】 | `crates/noriba-terminal` VT parser (ESC intermediate 対応は Task 11e で実装済み、string payload の消費は未対応) | tmux passthrough や XTGETTCAP 等、DCS/APC を使うツールを macOS 生 PTY 経由で使う実運用ニーズが出た場合に対応 |
| **`noriba_render::metal::test_support` を `test-support` cargo feature でゲートする** 【2026-09-28 v0.5.0-mac.3 Task 11 final review で判明】 | `crates/noriba-render/src/metal/test_support.rs` (`#[doc(hidden)] pub mod` として本体 lib に同梱) | 現状は device-check policy + readback harness が本番 lib バイナリに常時同梱される。実害はないが tidy-up として dev-dependencies 経由の feature gate 化が望ましい。次回 macOS 系フェーズ着手時に着手候補 |
| **RIS (`ESC c`)** → #5 【2026-09-28 v0.5.0-mac.3 Task 11e で判明、2026-09-30 v0.4.14 で DECSC / DECRC と charset save / restore は完了し RIS のみ残る】 | `crates/noriba-terminal` (RIS 自体が未実装) | `reset` / `tput reset` 系の完全リセットが必要になる実運用ケースが出た場合に対応 |
| **BCE (Back Color Erase)** → #6 【2026-09-30 v0.4.14 で見送り】 | `crates/noriba-terminal` (EL / ED / ECH / IL / DL / ICH / DCH / SU / SD の空白セル。現状はすべて `Cell::default()`) | vim などの colorscheme 背景で消去部分が既定の背景色のまま残る (縞模様) 報告、または xterm-256color の `bce` 宣言との整合を取るタイミング |
| ~~遮蔽ウィンドウ (occluded window) 時のレンダリングスキップ 【2026-09-28 v0.5.0-mac.3 QA-20 で仕様確認、2026-09-29 mac.5 → mac.5b へ付け替え】~~ | macOS `TerminalView` / `RedrawScheduler` | mac.3 QA-20 では `nextDrawable` ブロッキングが体感遅延を起こさないことを確認済みだが、恒常的な省電力最適化としては未対応。**v0.5.0-mac.5b** の描画系枠 (Q5 partial redraw / `CAMetalDisplayLink`) と合流して対応 (§4 mac.5b 行) ✅ **2026-09-30 v0.5.0-mac.5b で完了** (`WindowState::is_hidden()` による Gate 1 / blink / anim 休止、§3.26) |
| ~~**`platform/macos/event_loop.rs` (~1560 行) の分割 (view / host / app_delegate)**~~ | ~~`crates/noriba-gui/src/platform/macos/event_loop.rs`~~ | **2026-09-30: v0.5.0-mac.5a Task 0 で完了 (`event_loop/{mod,pending,input_host,host,view,app_delegate,run}.rs` + `tests/` 分割、behaviour-neutral) → 本 Backlog から撤去** |
| ~~`app/lifecycle.rs` (1,093 行) / `state/shell_choice.rs` (1,446 行) の分割 【2026-09-30 v0.5.0-mac.5a 完了時点で判明】~~ | `crates/noriba-gui/src/app/lifecycle.rs` (`App::from_parts` / 各 OS constructor / test helper 群)、`crates/noriba-gui/src/state/shell_choice.rs` (`ShellChoice` + `login_shell_pty_spec` + 大量の `#[cfg(test)] mod`) | v0.4.5 の「1 ファイル 1,000 行未満」ガイドラインを mac.5a 後に超過 (7462a6d 時点で既に lifecycle 1,054 / shell_choice 1,064 行、mac.5a の hook_dir 配線・login shell dispatch・テスト追加でさらに増加)。**v0.5.0-mac.5b 着手時に behaviour-neutral 分割を先に行う** (mac.5a Task 0 と同じ方式: 公開パス不変、テスト inventory 同一、単独レビュー)。候補: lifecycle は `lifecycle/{mod,parts,macos,windows,test_support}.rs`、shell_choice はテスト module 群を `shell_choice/tests/` へ。なお `app/modal_ops.rs` (1,107)、`state/modal/mod.rs` (1,001)、`noriba-render` `grid/mod.rs` (1,073) / `metal/canvas.rs` (1,043)、`noriba-terminal` `terminal/mod.rs` (v0.4.14 で 1,015 → 722 行に縮小済みのためガイドライン内)、`tests/state_semantics.rs` (1,326) も mac.5a 以前から超過 (本行のスコープ外、別途判断) ✅ **2026-09-30 v0.5.0-mac.5b Task 1 / 2 で完了** (`state/shell_choice/` と `app/lifecycle/` に behaviour-neutral 分割、公開パス不変、§3.26) |
| **`CAMetalDisplayLink` による tick 駆動** 【2026-09-30 v0.5.0-mac.5b で見送り】 | macOS `RedrawScheduler` / tick スレッド | mac.5b ではベースライン測定で tick スレッドのコストが目立つ場合に復活 (§3.27) |
| **Apple Silicon 固有最適化** 【2026-09-30 v0.5.0-mac.5b で見送り】 | `noriba-render` / `noriba-gui` (macOS) | 測定でホットスポットが見つかった場合に個別起票 (§3.27) |
| **`metal/canvas.rs` (1,107 行) の分割** → #77 【2026-09-30 v0.5.0-mac.5b で判明】 | `crates/noriba-render/src/metal/canvas.rs` | mac.5b の scissor culling / 部分フレーム対応で 1,043 → 1,107 行に増加 (shadow は `metal/shadow.rs` に分離済み)。v0.4.5 の 1,000 行未満ガイドライン超過、behaviour-neutral 分割を次の描画系フェーズ着手時に検討 |
| **リサイズ時の reflow で、全角文字の続きセル上にあるカーソルが 1 列右にずれる** → #9 【2026-09-30 v0.5.0-mac.5b Task 7 で判明、既存不具合】 | `crates/noriba-terminal` (reflowing resize) | mac.5b で導入した変更ではなく従来からの不具合。実運用で目に付いた時点で対応 |
| **signal handler の堅牢化 (mac.5a 最終レビュー由来の Minor 群)** → #24, #25 【2026-09-30 v0.5.0-mac.5a 完了時点】 | `crates/noriba-gui/src/crash/signal_handler.rs` | (1) 別スレッドの致命 signal が claim に負けたとき、勝った側の report 書き込みを待たずに `SIG_DFL` で落ちる → 有限時間の待機を入れる、(2) report の render を `open()` より前に行い、render 失敗時に空ファイルを残さない、(3) `si_code <= 0` (kill 等で送られた signal) では `fault_address` を `None` にする |
| **起動時の spawn 経路 (`restore_from_workspace` / first-run) が `hook_dir_if_complete` を通らない** 【2026-09-30 v0.5.0-mac.5a 完了時点】 | `crates/noriba-gui/src/app/` の起動時 spawn 経路 | `launch_spec` (spawn / Reconnect) は hook ファイルが消えていたら素の `-l` 起動に戻すが、起動直後の復元 / 初回起動の spawn はまだ通らない。両者を同じ経路に揃える |
| **zoom 中に救出された window の `pre_zoom` が古いまま到達不能になる** → #19 【2026-09-30 v0.5.0-mac.5a 完了時点】 | `crates/noriba-gui/src/cocoa_geometry.rs` (`GeometryTracker`) / `rescue_frame` | 画面構成変化でズーム中の window を救出しても、保持している zoom 前フレームが到達不能な座標のままで、ズーム解除時に画面外へ戻る可能性 |
| **`CRASH_ONCE.call_once` 内の同一スレッド panic はデッドロックする (v0.4.8 由来の既存問題)** → #23 【2026-09-30 v0.5.0-mac.5a 最終レビューで判明】 | `crates/noriba-gui/src/crash/panic_hook.rs` | crash report 作成中に同一スレッドで再 panic すると `Once` の再入でデッドロックする。mac.5a の claim 導入前から存在。再入ガード (thread-local) で回避する |
| **構造的な widget の左クリックがマウスアプリに届く (v0.3 由来の既存問題)** → #13 【2026-09-30 v0.4.15 最終レビューで判明】 | `crates/noriba-gui/src/app/input/router.rs` (`on_mouse_down` の hit-test fallback) | action のない widget (`SidebarHeader` / `ProjectHeader` / サイドバーの背景 / `PreviewCarousel`) を左クリックすると、fallback を通ってマウスアプリにボタンの Press が送られ、`pressed_route[Left] = Pty` になって、そのドラッグの motion と Release も送られる。左ボタンだけの話で、v0.4.15 では変わっていない (右ボタンは fallback を通らない)。fallback を「最初のフレームより前の hit-test miss」だけに絞る。spec v0.4.15 §3.3.3 の訂正も参照 |
| **短いウィンドウで Settings の各行がフッターと重なる** → #16 【2026-09-30 v0.4.15 最終レビューで判明; 2026-10-03 v0.4.19 以降はインライン描画 (macOS / Windows のフォールバック) だけの問題。v0.5.3 で Settings が Terminal / Appearance / Notifications にタブ分割され、Windows のネイティブのモーダルは 540×600 DIP に縮小。2026-10-10 更新】 | `crates/noriba-gui/src/state/modal/mod.rs` (`center_in_viewport` と Settings のレイアウト) | v0.5.3 でタブ分割により Terminal タブ・Notifications タブともに 540×600 DIP に収まった。ウィンドウのクライアント高さが 600 DIP を下回る場合のスクロール対応は実運用で困ったら |
| **左ボタンの release を取りこぼすと右クリックが次の左クリックまで効かない** → #14 【2026-09-30 v0.4.15 最終レビューで判明】 | `crates/noriba-gui/src/app/input/router.rs` (`dragging` と右ボタンのゲート) | Windows で UAC / Win+L などにマウスキャプチャを取られて左ボタンの release が届かないと、`dragging` が true のまま残り、次の左クリックまで右クリックを捨てる。mouse move で `dragging` を下ろす直し方は、macOS が遅れて届く `mouseDragged:` のボタン状態を `NSEvent::pressedMouseButtons()` (その時点の値) で読むため、自動コピーを取りこぼすので v0.4.15 では入れなかった。直すなら、右ボタンのゲートの中だけで「左が本当に押されているか」を確かめる。実運用で困ったら |
| **v0.5.0-mac.4 で見送った Minor 群 (tidy-up 候補、実害なし)** → #15, #19 【2026-09-29 v0.5.0-mac.4 ledger、2026-09-29 (2nd pass) fix round 1 で全件展開】 | 各 Task の in-code コメント (詳細は SDD ワークスペース `.superpowers/sdd/2026-09-28-noriba-v0.5.0-mac.4-cocoa-ux/progress.md`、git-ignored) | ledger の `minor (deferred)` 全件を Task 順に列挙 (fix wave で解消済みの Task 2b `assert_ne!`/M5・Task 6 Dock Quit/I1・Task 8c pre-centre frame/I2・Task 11 stale `set_marked_text` doc/M1 は除外)。**Task 1**: `shortcut.rs` の mod tests が新設のモジュールレベル `VK_*` 定数と同名の定数を再宣言 (shadowing)、`platform/windows/input.rs` の `MOD_CTRL`/`ALT`/`SHIFT` に pre-existing の stale `#[allow(dead_code)]` が残存。**Task 2b**: ⌘-Tab で他アプリへフォーカスが移った際 `cycling_project` が pending のまま残留 (Windows 側も同根の pre-existing 課題、`windowDidResignKey:` での確定コミットが対策候補)、boot 完了前に束縛された ⌘ shortcut が失われる (Preflight Ruling 3 で文書化済み)。**Task 3b**: `event_loop.rs` の `meta` 変数が二重束縛/shadowing、`VK_LEFT`/`VK_RIGHT` 定数が `router.rs` と `event_loop.rs` で重複定義 (`route_word_motion` は non-LEFT vk を一律 'f' 扱い、debug_assert か定数共有が望ましい)、Ctrl+Option+char → ESC+ctrl / Ctrl+Option+←→ が word motion をスキップ / `base_char` が `None` の Meta が握り潰される / ⌘⌥N が `NotConsumed` になる、という未テストの挙動変化が複数、`tests.rs` の `use` 文がファイル中程に配置。**Task 3c**: `draw/terminal_settings.rs:824` のローカル変数名 `wsl_rect`/`wsl_label`/`wsl_focused` が Option 系データも保持 (diff 最小化のためブリーフで許容済み)。**Task 4**: `tests/new_terminal_request.rs` の `top_modal_kind` が `input_router.rs` の同名 helper と重複。**Task 5**: Copy 有効化 (選択あり) / Paste 無効化 (Dead) のメニュー状態テスト欠如、AppKit が Edit/Window メニューへ標準項目 (Dictation, Emoji & Symbols, tiling) を注入する挙動 (QA doc M-menu で言及済み)、`menu_item_enabled(Copy)` が検証毎に選択文字列を再構築、keyboard cycle 中の Menu 経由 project cycle が MRU を二重コミット (idempotent なので実害なし)。**Task 6**: `⌘Q` テストの `QUIT_CONFIRMED` assertion がヘッドレス `Window` 下では自明に pass してしまい delegate の match glue が実質未テスト (`terminate_action(confirmed, has_view)` 相当の純粋関数抽出が対策候補)、`headless_post_quit` テストがテストバイナリ内でグローバル `QUIT_CONFIRMED` が一度も arm されない前提に依存、`QUIT_CONFIRMED` が一度立つと二度とリセットされない (実害なし)。**Task 7**: `--shell-ignored` 警告のログ順序 (settings load 後になるため quarantine WARN が先行しうる) と実パス出力 (ログのみの課題)、`BootPlan::apply_crash_settings` が `crash_config` を二重 clone (ブリーフ指定のコード形状)、`apply_crash_settings` がグローバル state のため未テスト (`W-boot-crash-settings` の手動 QA でカバー)。**Task 8a**: Windows の `App::new` が `BootPaths::user_default()` を `main_windows` の `load_boot` パス解決と別々に行っている (プラン指定、drift リスクあり)、`app_macos_smoke` の新規テストが workspace save スレッドを `TempDir` に固定していない。**Task 8b/8c**: `GeometryTracker.pre_zoom` が un-zoom 後もクリアされず zoom→unzoom→resize→drag-to-zoomed の edge case で古い pre-zoom frame が残る、`geometry()` に `windowWillUseStandardFrame:` を実装すると `isZoomed` が re-entrant になる懸念をコメントで文書化のみ、実 `geometry()` パスが実機 `NSWindow` なしでは未テスト (Mac QA `M-geometry-*` でカバー)。**Task 9b**: pasteboard round-trip テストが GUI login session を要するためヘッドレス macOS CI では実行不可、`dragging_point_px` が直接テストされていない (テスト済み helper の再利用のみ、Mac QA `M-dnd-*` でカバー)。**Task 10**: 1x scale でのギャップが非対称 (次の文節の左端からのみ 1px を取る、spec の「両端から均等に」は 2x 以上でのみ成立)、Metal gap テストが 2.0x scale 限定で `!fg` のみを assert (gap の上限 `2*scale` も緩い)、`CLAUSE_GAP_INSET_DIP` が `metal_ime_clause_gap.rs` にリテラルとして重複定義。**Task 11**: 部分的に属性が付いた `NSAttributedString` (文節属性が文字列の一部のみに付与される場合) の walker テストが欠如、thick 判定 `& 0x02` が `(style & 0xFF) == THICK` と書ける余地・callback の downcast 分岐が未テスト。**Task 12**: `read_ime_composition_clauses` が `read_ime_composition_attrs` の `ImmGet*` ブロック (~20 行) と重複 (共有 `read_ime_bytes` helper 化が対策候補)、`clause_bytes_to_offsets` がテストモジュールの後、`normalize_clauses` から離れた位置に配置、`WM_IME_COMPOSITION` 毎に `ImmGetContext` を 4 回ラウンドトリップ (pre-existing のパターン)。**Task 13 (Steps 1–4)**: QA doc の "Steps" 列は元 doc に Item/Expected しかなかったための繋ぎ文言。**final review 再レビュー時の追加事項**: `GeometryChanged` が復元済み frame でも再スナップショットされる (実害なし)、`key_down` の doc コメントの折り返し、scope 外注記として modal 表示中の Option+Backspace が `MOD_ALT` を失う (final review M4 ruling に追随する仕様、意図的)。実運用で問題が顕在化するか、次回大規模リファクタ (v0.4.5 相当) のタイミングで着手判定 |
| **`--shell` の検証をワークスペース / 設定の読み込みより前にする** → #20 【2026-10-01 v0.4.16 Task 14 で判明】 | `crates/noriba-gui/src/app/boot.rs` (`load_boot`: `workspace_io::load` → `resolve_cli_shell` の順) | 無効な `--shell` (Windows の `--shell login` など) でも先に実際の `workspace.toml` を読み、読めない / スキーマ不一致のファイルを `workspace.toml.broken.<ts>` にリネームしてから exit 2 で終わる。`resolve_cli_shell(cli)?` を先に呼べばエラー文言はそのままで、失敗経路がファイルに触れなくなる。v0.4.16 は「製品の振る舞いを変えない」制約のため見送り、本物のバイナリを起動していた START-008 のテストも削除した (exit code 2 の配線は自動テストの対象外)。v0.4.17 のついでに入れる候補 |
| **v0.4.18 で見送った Minor 群 (macOS イベント合成ハーネス・実行器・QA テスト、実害なし)** 【2026-10-02 v0.4.18 SDD ledger、最終修正で解消済みのものは除外】 | `crates/noriba-gui/tests/macos_events/**`、`crates/noriba-gui/src/platform/macos/test_synth.rs`、`xtask/**`、`crates/noriba-render/src/metal/**`、`crates/noriba-gallery/**`、`docs/qa/**` | **gallery の `widgets-t3`**: 中身のない空の padding タイル (`calculate_total_height` が約 3,046 DIP で終わる内容を超えて見積もる。mac.1b から両 OS で同じ)。直すには両 OS のベースラインの再 bless が要る。洋一郎さんの決定で見送り (RENDER-017 の目視は OK)。 **実行器 (`noriba_gui::test_runner`)**: logfile は各テストごとではなく最後に書く、`print!` が改行なしだと `test X ... ok` の行が壊れる、xtask の fixture が成功パスだけ (FAILED / ignored / filtered / 101 がない)、watchdog の締め切りの競合、`run_wrapped` のテストがない。 **ハーネス**: `harness_drop_restores_process_state` が dispatch 記録の解除 / `windowsMenu` / 副作用ログ / tick のコールバックを見ていない、電源のコールバック (`POWER_SOURCE_CALL` / `LOW_POWER_CALL`) が Drop で戻らない、pasteboard テストの `changeCount` はユーザーのコピーで誤失敗しうる、live のウィンドウ一覧を読む回帰テストは他アプリの並び替えで誤失敗しうる、`FakeDraggingInfo::as_info` は全プロトコルを露出する (2 セレクタ以外は abort、doc に書く)、`own_dir_path` が `doc(hidden)` でない。 **テスト**: KEY-009 は `ends_with` (完全一致にできる)、KEY-008 は左 Option+Left の最初のバイトだけ、MEV-008 の x の許容が広い (-1..+8 セル)、`mev009` はドロップ内容を `format_drop_payload` の完全一致でなく部分文字列で確かめる、RENDER-004 に `request_partial` を狙った変異がない、WIN-003 が保存された `show_state == Normal` を見ない、`boot_hidden` が `!isKeyWindow` を見ない、メニューの余計な noriba 項目 (Edit / View / Window) の網羅、CRASH-003 は presenter を `install_panic_hook_early` より前に置く / Windows の全レイアウトを見る、MENU-004 は Window メニューの項目の target がメインウィンドウかを見ない、mev006 の tracking area の `len == 1` が脆い、MENU-005 の Cmd+W は modal の種類を見ない。 **描画**: `render_offscreen` は glyph cache と shadow store を共有する (doc)、「backend に触らない」テストが新しい backend から始まり `partial_frame_count` を見ない、`test_render_offscreen` は panic 時に painter の DPI を戻さない、`snapshot.rs` の module doc と `SCALES` のコメントが古い (v0.4.18 の Metal、macOS で 2.0 の理由)、ベースラインの `env: null` が偽の不一致の注記を出す。 **その他**: Task 4 の fake Reconnect 分岐のテストがない、`FakeSpawn` の push が `terminal_ops.rs` の 2 か所に重複、`fake_session` は `Session::with_defaults` で `output_tail` を持たない (doc)、`seams.rs` のテストは成功時にだけ後始末する。 | 実運用でハーネス / 実行器の誤判定が出たとき、または v0.4.19 以降で `macos_events` / xtask に手を入れるタイミングで着手判定 |
| **v0.4.16 で見送った Minor 群 (QA ランナー `xtask` と QA テスト、実害なし)** 【2026-10-01 v0.4.16 SDD ledger、最終修正で解消済みのものは除外】 | `xtask/src/**`、`crates/noriba-gui/tests/**`、`docs/qa/**` | **ランナー (xtask)**: `testref::parse` が入力を trim しない (末尾空白付きの参照は BROKEN LINK になるので検出はされる)。`manifest::load_dir` がディレクトリ項目の IO エラーを `filter_map(Result::ok)` で黙って捨てる。gate 参照と `ignored = true` の併用エラーが gate 参照の数だけ重複する。`os` に含まれない OS の `tests_<os>` を検出しない。measure の reason 禁止 / recheck 必須 / `automate_in`・`retired` のバージョン検証にテストがない。`select::regression_candidates` の Auto 除外と `introduced != release` 除外、同じリリースで retired の `new_items` がテストで固定されていない。glob の `?` がバイト単位で `*` のバックトラックが理論上指数的、`\` を正規化しない (git の出力は `/`)。unix の `kill(-pgid)` がリーダー回収後と `Drop` で二重に送られる (理論上 pgid 再利用の余地、`killed` フラグで回避可)、Windows の `Drop` が正常経路でも `child.kill()` + `TerminateJobObject` を呼ぶ (冗長、無害)。exec に無関係プロセスの生存 / cwd・env / spawn 失敗 / unix の Abnormal のテストがなく、出力バッファに上限がない。子プロセスの標準出力に `test x ... ok` 形の行があると結果に混入しうる (`--logfile` 化後は件数照合で検出)、最後の `test result:` が勝つ。cargo JSON の `manifest_path` / `target.name` 欠落を空文字で扱う。link 評価のテストに Crashed / TimedOut の注記、run 欠落、非 ignored 項目の `Outcome::Ignored`、gate の Pass / Fail / Timeout、parse エラーが欠け、注記自体を assert していない。`GateStatus` / `ItemStatus` の `as_str()` が serde の kebab 名を手で重複定義。直列化した `RunResults` に絶対パスがないことのテストがない。macOS の doctest ゲートに `NORIBA_REQUIRE_METAL=1` が付かない、cargo の実行時環境 (PATH / DYLD の deps ディレクトリ) を一部しか再現しない。pixel のログ書き込みエラーを捨てる、`baseline.json` のコミットを HEAD と比べない、`run.rs` の pixel 配線と `bless` 自体にテストがない。チェックリスト: 行の下に手で足したメモ・アーカイブ行の詳細行を引き継がない、アーカイブ見出しを編集するとアーカイブ行が未チェックに数えられる、タイトル中の ` NG:` を NG マークと読む、render の冪等性・再選択されたアーカイブ行・重複キー・`compare_commits` / `status` の終了コードのテストがない、分岐したコミットでは `w.commit` を新しい側に選ぶ、`status` がチェックリストの鮮度を見ない、`verdict` が HEAD と記録コミットの差を見ない。`parse_run_with_log` の summary 抽出が `parse_run` と重複、logfile の `remove_file` 失敗を捨てる、空白を含むテスト名は最後のトークンに切り詰める。`libc` が workspace 依存でない。**QA テスト**: `exit_request.rs` の「Confirm 前にワークスペースファイルがない」assert が 500 ms のデバウンスに依存 (保留、`#[doc(hidden)] SaveHandle::spawn_with_debounce` の seam で決定的にできる)。`mouse_clipboard_router.rs` が `input_router.rs` (1,055 行) の `InputHost` fake / fixture を重複、eviction テストが 10,000 行の scrollback を決め打ち、`test_clipboard` / `create_test` の seam が release バイナリに同梱 (既存パターン)。`assert_nothing_reached_the_shell` が session 1 の `FakePty` しか見ない、KEY-001 に Mac の T chord がない (別テストでカバー)、`cursor_focus_render` のサイズ上限とプローブ位置が手調整の定数。SHELL-015 の最後の `133;D;0` が `cd` のプロンプト由来でも通る、OSC 7 の確認が 2 つの独立した `contains`、`shell_integration/mod.rs` のテストのバイト列リテラルに生の改行、`flash_taskbar_call_count` / `shell_integration_flash_count` の名前がベルの点滅も数えるようになって古い、Windows のベルテストが本物の `MessageBeep` を鳴らす (`create_test` ウィンドウでは no-op にできる)。START-002 / 003 は `on_close_request` を直接呼ぶ (✕ / `WM_CLOSE` からの配線は未テスト)。CLIP-002 は「出力中」を CLIP-001 に依存、RENDER-014 の hover のすき間は pixel ゲートだけ、WIN-001 の Windows 復元は判定関数と TOML の往復だけ、CRASH-009 の macOS の警告分岐が未テスト。**ドキュメント**: 移植台帳の「+6」の説明と Post-migration splits 表が QAT-003 / QAT-004 を挙げていない、台帳 233 行目が削除済みの `cli_exit.rs` を計画として残している (履歴)、CLAUDE.md の v0.4.16 段落が長い。**Mac 側 (Task 14M) で見送った Minor** は plan `docs/superpowers/plans/2026-09-30-noriba-v0.4.16-qa-automation.md` の Task 14M 節 "Deferred minors handed to the whole-branch review" を参照 (PERSIST-005 / RENDER-002 / htop の 3 件は最終修正で解消済み)。実運用で QA ランナーの誤判定が出たとき、または v0.4.17 / v0.4.18 で xtask に手を入れるタイミングで着手判定 |
| **Windows のメニューバーのダーク化** → #51 【2026-10-06 v0.4.24 で見送り】 | crates/noriba-gui/src/platform/windows/menu.rs | 非公開の UAH メッセージでの自前描画が必要。ライト色のバーが実運用で気になったら |
| **Cargo.toml の repository が実際の remote と違う** → #26 【2026-10-06 v0.4.24 の調査で判明】 | Cargo.toml (workspace) | github.com/yoichiro/noriba → github.com/tablyrocks/noriba。公開前 (v0.5.0) に直す |
| **WebView2 のブラウザプロセスが落ちたら環境を 1 回作り直す** → #54 【2026-10-07 v0.5.0 ② Windows WebView2 の最終レビュー】 | `crates/noriba-gui/src/platform/windows/viewer/host.rs` (`Internal::BrowserFailed`) | v0.5.0 はブラウザプロセスの終了をすぐ「表示できませんでした」と出す (コントローラーが使えなくなるため再読み込みしない)。`CreateCoreWebView2Environment` からやり直せば復帰できる見込み。実運用でブラウザプロセスの終了が見られたら |
| **シートが出ている間のログアウト / 再起動を AppKit が拒むことがある** → #18 【2026-10-07 v0.5.0 ③ macOS WKWebView Task 9 で判明、v0.4.20 から】 | `crates/noriba-gui/src/platform/macos/event_loop/app_delegate.rs` (`applicationShouldTerminate:`)、`platform/macos/modal.rs` | シート (モーダル) が付いている間に送られた `terminate:` を AppKit は `applicationShouldTerminate:` を呼ばずに無視する (2026-10-07 にテストで観察)。ログアウト / 再起動 / Dock の終了がシートを開いたままの noriba で止まる可能性がある。ExitApp の Quit ボタンからの終了はシートを閉じてから `terminate:` を送るので問題ない。実運用でログアウトが止まったら、`NSWorkspaceWillPowerOffNotification` でシートを閉じるなどを検討 |
| **macOS の FSEvents の監視の登録が同期の RPC で約 1 秒かかる** 【2026-10-07 v0.5.0 ③ Task 1b で判明】 | `crates/noriba-gui/src/viewer/watch.rs` (登録用のスレッド) | notify の `FsEventWatcher::watch` は `fseventsd` への同期の RPC (`FSEventStreamStart` → `f2d_register_rpc`) を待つ。負荷のあるときは 1 回で約 1 秒。Task 1b で登録を読み込みのスレッドの外に出し、最初の読み込みは登録を待たず、登録中の変更も拾うようにした。並列のテストでは `fseventsd` の前に登録が並ぶ (テストは `wait_registered` で待つ)。実運用で開くのが遅いと感じたら |
| **FSEvents のストリームの作り直しで、ほかのフォルダの変更を取りこぼしうる** → #28 【2026-10-07 v0.5.0 ③ Task 1b の review、従来から】 | `crates/noriba-gui/src/viewer/watch.rs` | notify の macOS の監視はフォルダを足す / 外すたびにストリームを止めて作り直す。その間にほかの監視中のフォルダで起きた変更は届かない。登録の直後に読み直すのは新しく足したフォルダだけで、外したときは何も読み直さない。全部の監視先を安く読み直せば防げる。複数のターミナルでビューアを開いた状態で、保存が反映されないことが実運用で見られたら |
| **WebView2 のページが応答しなくなった (`RENDER_PROCESS_UNRESPONSIVE`) ときは何もしない** → #27 【2026-10-08 v0.5.0 Gate 2 の修正で記録】 | `crates/noriba-gui/src/platform/windows/viewer/webview.rs` (`ProcessFailed` の処理) | v0.5.0 はレンダラーとブラウザのプロセスの終了だけを扱い、ページが固まったという通知は無視する。ページは固まったまま、自分で戻るかプロセスが終わるまで変わらない。再読み込み (`viewer::crash` の規則と同じ 1 回まで) か「表示できませんでした」を出す。実運用でビューアが固まったら |
| **ビューアの Phase A でファイルシステムを同期で触る** → #69 【2026-10-08 v0.5.0 Gate 2 レビュー A7】 | `crates/noriba-gui/src/app/viewer.rs` (`handle_ipc_request` の `path.is_file()`、`viewer_follow_link` の `canonicalize` / `is_file`) | `noriba-cli open` の要求とページのリンクは Phase A (UI スレッド) でパスを確かめる。応答しない UNC の共有や、起動中の WSL (`\\wsl.localhost\...`) を指すパスでは、その確認の間フレームが止まる。確認を読み込みのスレッドに移す (結果は次の Phase A で受け取る) のが対策。実運用でビューアを開くときに固まったら |
| **サイドバーのスクロール (展開時もたたんだ列も)** → #17, #49 【2026-10-08 v0.5.1 で見送り】 | crates/noriba-gallery/src/widgets/{sidebar,sidebar_rail}.rs | どちらもスクロールしないので、プロジェクトとターミナルが多いと下が切れる。必要になったら両方まとめて。たたんだ列では、はみ出したマスのクリック判定とホバーも切っていない (展開時と同じ)。はみ出したマスにホバーすると、その重ね塗りがカードの外 (ウィンドウの余白) に描かれる。 |
| **Windows: `Ctrl+Shift+6` がシェルに Ctrl+^ (0x1E) を送る** → #10 【2026-10-08 v0.5.1 の最終レビューで判明】 | crates/noriba-gui/src/app/input/router.rs (`expect_control_char`) | 数字のショートカット (`SelectTerminalByIndex`) の後に `TranslateMessage` が作る `WM_CHAR` を捨てていない (US / JIS 配列とも 6 は 0x1E、US 配列の 2 は 0x00 が漏れる)。v0.5.1 で英字のショートカットだけ直した。vim では Ctrl+^ が直前のファイルへの切り替え、Ctrl+@ (0x00) が挿入モードで直前に入力した文字列の挿入 + 挿入モードの終了になり、readline / emacs では 0x00 がマークの設定になる。直すなら、配列が実際に出す文字 (`ToUnicodeEx`) を見て数字も捨てる |
| **Windows: `Ctrl+Alt+Shift+V` / `C` (AltGr+Shift) がクリップボードの chord として扱われる** → #11 【2026-10-08 v0.5.1 の最終レビューで判明、v0.5.1 より前から】 | crates/noriba-gui/src/shortcut.rs (`clipboard_mods_match`) | Windows の chord 判定が Alt を除外していないので、AltGr+Shift+V / C で貼り付け / コピーが動く。v0.5.1 までは次の `WM_CHAR` を必ず捨てていたが、v0.5.1 からは配列がその chord に文字を割り当てていると、貼り付けの後にその文字も入力される。直すなら Windows の chord にも `!alt` を足す (Mac 側は既に除外している)。AltGr 配列のユーザーが困ったら |
| **`app/input/router.rs` (1,009 → 1,021 行) の分割** → #77 【2026-10-08 v0.5.1 の最終レビューで判明、v0.5.10 で 1,021 行に増加】 | crates/noriba-gui/src/app/input/router.rs | v0.5.1 の `WM_CHAR` の修正 (`expect_control_char` とその説明) で 987 -> 1,009 行になり、1,000 行未満のガイドラインを超えた。次にこのファイルに手を入れるときに、キー処理 (`route_key` / `route_key_from_page` / `on_char` / `on_scalar`) を `router/keys.rs` などに behaviour-neutral で分ける |
| **同じバンドル ID の noriba が 2 つ動いていると、通知のクリックがもう一方に届くことがある** 【2026-10-09 v0.5.2 の macOS の smoke で判明、洋一郎さんの決定: 既知の制約】 | crates/noriba-gui/src/platform/macos/os_notify.rs | `target/bundle/noriba.app` と `/Applications/noriba.app` のように、バンドル ID `rocks.tably.noriba` が同じ noriba を同時に動かすと、macOS が通知のクリックをもう一方のアプリに渡すことがある (smoke で /Applications のアプリが前に出た)。コードは直さない。開発用のバンドル ID を使うか、クリックを持ち主のインスタンスに IPC で転送すれば防げる。 |
| **OSC 99 の同じ id の 2 つ目の `p=title` / `p=body` が追記ではなく上書きになる** → #38 【2026-10-09 v0.5.2 の最終レビュー (T2)】 | crates/noriba-terminal (OSC 99 の組み立て) | spec §9 は追記と書いているが、実装は同じ id の 2 つ目のチャンクで上書きする。本文を分けて送るエージェントは知られていないので、実害が出てから直す。 |
| **macOS: 許可のバナーに答えないと、再起動まで通知が `pending` に溜まる** → #35 【2026-10-09 v0.5.2 の最終レビュー】 | crates/noriba-gui/src/platform/macos/os_notify.rs | 許可のバナーに答えないまま (または System Settings で noriba を許可して) いると、host が `Requesting` のままになり、通知は再起動まで `pending` で待つ。 |
| **Hide Message をオンにしても、すでに出ている本文は次のテキストまで隠れない** → #36 【2026-10-09 v0.5.2 の最終レビュー】 | crates/noriba-gui/src/os_notify/planner.rs | 設定をオンにしても、画面に出ている通知の本文はそのターミナルの次のテキストが届くまで差し替わらない。 |
| **入力待ちが 1 フレームの間に終わって入り直すと、古い通知が残る** → #37 【2026-10-09 v0.5.2 の最終レビュー】 | crates/noriba-gui/src/os_notify/planner.rs | 出した入力待ちが、出す条件を満たさない間に 1 フレームのうちに終わってまた入ると、planner が見分けられず古い通知のまま残る。ほとんど起きない。 |
| ~~**gallery の Terminal Settings のシーンが v0.5.2 の前のまま**~~ 【2026-10-09 v0.5.2 Gate 2 レビュー Minor 6】 | `crates/noriba-gallery/src/viewer/modal_sections/terminal_settings.rs` | **2026-10-10: v0.5.3 Task 6 でタブ化・540×600 DIP に更新完了 ✅ → 本 Backlog から撤去** |
| **Windows: トーストのコマンドを depth 0 で流す経路に自動テストがない** 【2026-10-09 v0.5.2 Gate 2 レビュー (T7)】 | `crates/noriba-gui/src/platform/windows/{os_notify,wnd_proc}.rs` | WinRT の `Show` がメッセージを回して App に再入した問題の修正 (`call_handler` が depth 0 で `os_notify::flush` を呼ぶ) は、手動の OSNOTIFY-009 の手順 5 だけで確かめている。本物のウィンドウの `bring_to_front` が投げるだけであること、`apply_os_notifications` が記録しないウィンドウではキューに積むこと、Host がないときの `flush` の早期 return も同じ。テストのウィンドウは記録用に切り替わるので、記録をやめて偽の Host を使う `#[doc(hidden)]` の入口が要る |
| **Windows: `viewer_exit_windows::exit_with_the_controller_queued_leaves_no_crash_report` がたまに落ちる** 【2026-10-09 v0.5.2 で記録、v0.5.0 から】 | `crates/noriba-gui/tests/viewer_exit_windows.rs` (子プロセスの `exit-with-controller-queued` の役) | 子プロセスの中で WebView2 のコントローラーが期限までに作られず、`the controller never arrived` (`viewer_exit_windows.rs:99`) で落ちる。開発機の Windows で `qa run --record` の 1 回目に起きることがあり、流し直すと通る (v0.5.2 の 2 回目の記録のときも 1 回起きた)。WebView2 の環境の作成が遅い時に期限が短すぎるのか、待ち方に問題があるのかは未調査。記録のたびに流し直しが要るなら、期限を延ばすか、待ち方を調べる |
| **v0.5.2 の小さなテストの穴** 【2026-10-09 v0.5.2 Gate 2 レビュー (T5 / T6)】 | `crates/noriba-gui/tests/modal_terminal_settings.rs`、`crates/noriba-gui/src/platform/windows/os_notify.rs` | OS Notifications がオフのときの Hide Message への Enter / Space とクリックの当たり判定はコードで防いでいるがテストがない。`test_windows_never_reach_the_host` の `HOST.is_none()` は常に成り立つ (スレッドの `QUEUE` が空であることを見れば意味のあるテストになる)。`Setting()` の失敗は「有効」とみなし、`debug!` も出さない |
| **System テーマ (OS の Dark / Light 設定への自動追従)** → #50 【2026-10-10 v0.5.3 で見送り】 | `noriba-config` / `noriba-gui` | 現状は明示的な Light / Dark 選択のみ。OS の外観モード (Windows システムテーマ、macOS System Appearance) 変更イベントを検知して自動で mode を切り替えるオプション。実運用で需要が出たら |
| **Windows のメニューバーがダークテーマ時もライトのまま残る** → #51 【2026-10-06 v0.4.24、2026-10-10 v0.5.3 で再確認】 | `crates/noriba-gui/src/platform/windows/menu.rs` | ダークテーマ適用時も Windows の標準メニューバーは白地のまま残る。非公開 UAH メッセージでのオーナードローが必要。実運用で気になったら |
| **メッセージングの spec §4 契約の残り: `--json`、短縮 ID (`term-1@HOST`) と `msg list` の `AUTO-ENTER / DESCRIPTION` 列、ステルス (`msg status` / `msg list` だけではデーモンを起動しない)** → #57, #58, #59, #60 【2026-10-12 v0.5.4 Gate 2 で先送り】 | `crates/noriba-gui/src/bin/noriba-cli.rs` / `crates/noriba-gui/src/messaging/host.rs` (`format_peer_table`) / `crates/noriba-gui/src/app/messaging.rs` (`ensure_messaging_host`) | v0.5.4 は 36 文字 UUID をそのまま ID にし (8 文字以上の前方一致で指定可)、`--json` は usage エラーで明示的に拒否する。エージェントが ID を手で打つ場面や JSON を読むツールが出てきたら着手 |
| **v0.5.5 Gate 2 の先送りの残り: `messaging_loopback.rs` の `list_rows` が初回 `NetJob::List` の非空を assert する (5 × 500 ms リトライは初回 browse が 500 ms を超える退行を隠す。ただし join 直後の browse は mdns-sd の probe 約 750 ms 中で応答がないので、初回 assert には join 後の待ちが要る)、`deliver_plan` の予算 (CONNECT_TIMEOUT 1.5 s × アドレス数で JOB_BUDGET 4.5 s を食い潰せるため、偽造レコードを並べると role 宛て送信が本物に届く前に予算切れ)** → #41 【2026-10-13 v0.5.5 Gate 2 Minor / Nit、テストコメントの表記は v0.5.6 で修正済み】 【2026-10-15 追記: v0.5.8 の macOS `qa run --record` が同じ時間帯に 2 回続けて `a_message_sent_by_one_host_reaches_the_joined_terminal_of_another_over_mdns_and_tcp` で失敗した (ブランチ起因ではない、3 回目の記録で pass)。修正案: `list_rows` を MSG-019 のように期限 (例: 10 秒) までリトライさせる、assert は変えない】 | `crates/noriba-gui/tests/messaging_loopback.rs` / `crates/noriba-gui/src/messaging/host.rs` (`deliver_plan`) | 次にメッセージングの挙動に触るリリースで一緒に |
| **v0.5.6 で観測して直していないメッセージングの癖: 同ランクの IPv4 (192.168 の Wi-Fi と有線など) は mdns-sd の `HashSet` 順で試すので到達不能な方が先だと 1.5 s 無駄になる、直前 1 秒以内に browse があると応答側のマルチキャストレートリミット (RFC 6762 §6) で +1 s の再クエリ待ちになり送信が約 1.1 s かかる、連続 `msg send` は 1 本の worker に直列化されるので 2 本目が IPC の 5 s を踏んで `noriba is not responding` になりうる、相手は見えたが IPv4 候補がないまま browse が timeout した場合のエラー文が接続失敗と同じ `failed to deliver message to target terminals`、ロール宛て送信は配送候補を持つ最初のロールピアで browse を止めるので、そのレコードが stale (誰も listen していない) だと数 ms 後に応答した別のロールピアに届く前に候補ごとの 1.5 s を使い切る (v0.5.4 からの挙動)、`send_can_stop` の doc コメントと history.md の「or an internal adapter's」(mdns-sd の応答は質問が届いたインターフェース上でそのインターフェースのアドレスだけを載せて送られるので、内部アダプタだけの初回イベントは同一ホスト — loopback が先に試される — でしか起きない。history.md は修正済み、ソース側は Gate 1 再記録を避けて先送り)** → #39, #40, #43, #75, #76 【2026-10-13 v0.5.6 hotfix レビュー M3 ほか、Gate 2 F2 / F3 / F4】 | `crates/noriba-gui/src/messaging/host.rs` (`candidate_addrs` / `NetContext::send` / `send_can_stop` / `MessagingHost::submit`) | 実運用で気になったら。エラー文は `plan.is_empty()` を見て「no reachable IPv4 address」と答える 1 行で切り分けられる。コメントは次にメッセージングの挙動に触るリリースで一緒に |
| **メッセージングの防御の追加: チャネルバインディング (同一 passcode 内の中継)、passcode / master key の `zeroize`、IPv6 リスナー、join 状態の永続化、Rename 後の master key 変更の警告、配送 ACK (パスコードを知らない相手が偽の mDNS レコードで自分の広告をぶつけると、ロール宛て送信は「別ターミナルへ誘導」はされないが「落とされる」ことはある — 2026-10-13 再レビュー A の残り)、frame 上限 10 MB と IPC 上限 64 KB の定数共有、`MessagePayload.v` の受信時検査、偽 `ServerProof` の拒否テスト、sanitizer の Cf (bidi override / zero-width) 除去、`MasterKey::derive` / `ServiceDaemon::new` の UI スレッド外への移動** → #42, #62, #63, #64, #65, #66, #67, #74 【2026-10-12 v0.5.4 Gate 2 Important、2026-10-13 再レビュー Minor】 | `crates/noriba-messaging/src/{net,crypto}.rs` / `crates/noriba-gui/src/messaging/host.rs` | 単一ユーザーの LAN では実害がない。passcode を共有する相手が増える、IPv6 だけの LAN、再起動後も join を保ちたい、のいずれかが出たら着手 |
| **メッセージングの送信者ヘッダの残り: `msg join` がロールの文字を検証しない (空白 / `@` / `]` を含むロールはヘッダ `[noriba msg from <role>@<host> <id>]` を空白で分割しにくくする。ID は常に最後のトークンなので返信はできる)、join していないターミナルからの `msg send` 成功時に「返信は受け取れない」と注意を出す案、`messaging::Sender` の改名 (std の channel `Sender` と名前が並ぶ)** → #44, #61 【2026-10-14 v0.5.7 Gate 2 Minor M5 / optional / M6】 | `crates/noriba-gui/src/app/messaging.rs` (`answer_messaging_request` の join) / `crates/noriba-gui/src/bin/noriba-cli.rs` / `crates/noriba-gui/src/messaging/host.rs` | ヘッダを機械的に分割するツールが出てきたら、または次にメッセージングの挙動に触るリリースで一緒に |
| **PDF ビューア: ズームするとページの外にいる (遠い) ページの text layer が捨てられ、ズーム直後はページをまたぐ選択でそのページの文字が拾えない** → #30 (近づくまで) | `crates/noriba-viewer/assets/pdf-view.js` (zoom の再構築) | ズーム後の選択コピーで欠けたという報告が出たとき |
| **PDF ビューア: `getDocument` の同期 `TypeError` が「古い版」として握りつぶされる / import が失敗した後の `unsupported` が、差し替え・閉じた後でも投稿される** → #32 | `crates/noriba-viewer/assets/pdf-view.js` | PDF が開かない・古いメッセージが出る報告があったとき |
| **PDF ビューア: `pdf-error` の version が None だと「今の版」に適用される (テストなし) / `pdf-info` が 1 ページ目の view を作るので触っていない PDF でも `pdf_page = 1` が保存される (無害) / `pdf-position` のたびに `mark_dirty` + invalidate (ページ側は 150 ms で debounce)** | `crates/noriba-gui/src/app/viewer.rs` / `state/viewer.rs` | 保存の頻度や偽の再描画が問題になったとき、または次に PDF の状態に触るリリース |
| **PDF ビューア: `classify` が `pdf/+12` を受ける (`u64::from_str` の先頭 `+`、版は完全一致なので無害) / `ServedBytes::as_slice` が Markdown で黙って空を返す (到達しない、`debug_assert` 案)** | `crates/noriba-gallery/src/widgets/viewer_container.rs` / `crates/noriba-gui/src/viewer/resource.rs` | 次にヘッダーかリソースに触るリリースで一緒に |
| **PDF 同梱物の掃除: `pdf-layers.css` が同梱していない editor-toolbar / altText の SVG を参照している (読み取り専用なので死んでいる、削る or コメント化) / `.svg` `.js` `.css` が `.gitattributes` で `eol=lf` 固定されていない (`*.mjs` だけ) / `pdfjs_mime` に html / json の分岐がない (同梱なし)** | `crates/noriba-viewer/assets/pdfjs/` / `.gitattributes` | pdf.js を更新するとき |
| **macOS 14.x の実機での PDF 表示の確認** — `LSMinimumSystemVersion` は 14.0 のまま、modern build は Safari 17.4 相当 (macOS 14.4 以降) を要し、それ未満では「WebKit の更新が必要」の案内を出す設計だが、実施機は macOS 26 だったため 14.0〜14.3 での案内文の表示と 14.4 以降での表示は未確認 (VIEW-051 の手順 5) | v0.5.8 spike §6 / spec D5・D6 | 14.x の実機 (または VM) が使えるとき |
| **macOS のファイル監視: notify 8.2.0 の `FsEventWatcher` が stop のたびにデバイス全体の purge RPC を投げる** → #73 【2026-10-15 v0.5.8 の macOS 実行で判明、洋一郎さん判断でテスト側で吸収 + Backlog】 — `FsEventWatcher::stop` (drop / unwatch / 監視ディレクトリの追加) が `FSEventsPurgeEventsForDeviceUpToEventId` を呼び、fseventsd はこれをマシン全体で直列に処理する。`macos_events` の全件実行ではハーネスの後始末ごとに溜まり (registrar 30 本が join 待ち)、後のテストの変更検知が 15 秒以上遅れた (`viewer_pdf::` だけなら 1.7 秒、テスト中は無関係なプロセスの purge も 49 秒)。製品ではビューアのフォルダ切り替え 1 回につき 1 回。テストは変更検知の待ちだけを `CHANGE_WAIT` (60 秒) に延ばして吸収 | `crates/noriba-gui/src/viewer/watch.rs` (`register_loop`) / `crates/noriba-gui/tests/macos_events/viewer.rs` (`CHANGE_WAIT`) | 対応案: (a) notify の upstream に issue を出す / `[patch]` で purge を外す、(b) macOS の監視を自前の FSEvents か kqueue にする、(c) テストで `Loader` をハーネス間で使い回す。製品で保存の反映が数秒以上遅れる報告が出たとき、60 秒でもテストが落ちるとき、または notify を更新するとき |
| **ターミナルの切り替えで始まった PDF の読み込みの途中にファイルが変わると、そのターミナルの PDF が 1 ページ目 / 幅に合わせた倍率で開く** → #31 【2026-10-15 v0.5.8 の最終レビューで判明、退行ではない】 | `crates/noriba-viewer/assets/pdf-view.js` (`open`) / `crates/noriba-gui/src/viewer/page_sync.rs` | 切り替えの読み込みが進行中にファイルの変更で再読み込み (position null) が来ると、置き換える側には表示中のドキュメントがなく保持する位置がないため、そのターミナルの PDF は 1 ページ目 / 幅に合わせた倍率で開き、最初の位置の報告が保存済みの `pdf_page` / `pdf_zoom` を上書きする。v0.5.8 の最終修正の前は別のターミナルの表示が漏れていたので退行ではない。対策案: 進行中の open の位置を、置き換える再読み込みに引き継ぐ。ユーザーから報告があったら着手 |
| **ビューアの宣言が None になると PDF を解放するため、ビューアのないターミナルへの切り替えでも解放され、戻ると PDF 全体を再解析する** → #72 【2026-10-15 v0.5.8 の最終レビューで判明、受け入れたコスト】 | `crates/noriba-gui/src/viewer/page_sync.rs` / `crates/noriba-viewer/assets/pdf-view.js` | ビューアを閉じたときに PDF を解放する (最大 50 MB のワーカーデータ・canvas・テキストレイヤーを保持し続けない) 修正の副作用で、ビューアを持たないターミナルへ切り替えたときも解放され、戻ると PDF を最初から解析し直す。コストはファイルサイズに比例する。大きな PDF で切り替えが遅いという報告があったら着手 |
| **PDF の注釈のポップアップ: キーボード (Enter) で固定したものはクリックするまでポインタを受けない** → #33 【2026-10-15 v0.5.8 のポップアップ修正 `c2a602e8` のレビュー Minor】 | `crates/noriba-viewer/assets/pdf-view.js` (固定の判定はクリックだけを見ている) | ホバー中のポップアップは注釈に重なってちらつかないよう `pointer-events: none` にし、クリックで固定したものだけ `noriba-pinned` で受ける。Enter で固定したポップアップは表示も読み取りもできるが、マウスで文字を選ぶにはもう一度クリックが要る。`keydown` の Enter / Escape でもクラスを切り替えれば直る。キーボードで固定して文字を選びたい場面が出たら |
| **PDF の注釈のポップアップ: メモが画面の上下に半分出ているとき、左右に入らないポップアップの縦位置が見えている範囲から外れうる** → #34 【2026-10-15 v0.5.8 のポップアップ修正 `c2a602e8` のレビュー Minor】 | `crates/noriba-viewer/assets/pdf-view.js` (`placePopup` の上下の置き場所) | 左右どちらにも入らないときはメモの下 (入らなければ上) に置くが、メモ自体が見えている範囲の端から出ていると、残りの高さが小さく (最小 24 px) 上に置いた位置が範囲の上を越えうる。ビューアの高さがメモ + ポップアップより低いときだけ起きる。スクロール時の置き直し (今はしていない) と一緒に、見えている範囲への最終的な縦のクランプを足す。実運用で読めない場面が出たら |
| **v0.5.9 (IME の色分けと選択範囲の読みやすさ) の先送り** 【2026-10-16 v0.5.9 の最終レビュー、いずれも Minor / Nit】 | `crates/noriba-render/src/grid/{mod,contrast,composition}.rs` | (1) 選択範囲の文字色の入れ替えに、書記素クラスタ (`cell.text`) の経路と、範囲外にはみ出して切り詰められた選択のテストがない、(2) `text_on` の同点のテストは、同点のときの順序を区別できない、(3) `grid/mod.rs` が約 970 行で、1,000 行の目安に近い (次に触るとき分割)、(4) 点線の破線が 125% で 4 / 3 px の交互になる (読める、見た目だけの注記)、(5) 変換中は描画のたびに小さな `Vec` を作る (無視できる大きさ)。いずれもユーザーから報告があるか、次にこの領域を触るときに |
| **Markdown の見出しへのリンク (`[概要](#概要)`) が動かない** → #29 【2026-10-16 ファイルビューアの利用者向けマニュアル (`docs/guide/ja/viewer.md`) の事実確認で判明、v0.5.0 から】 | `crates/noriba-viewer/src/markdown.rs` (`options`) | comrak の `extension.header_id_prefix` を設定していないので見出しに `id` が付かず、`#見出し` へのリンクはどこにも移動しない (脚注へのリンクは動く)。v0.5.0 spec は見出しへのスクロールを約束している。直すときは日本語の見出しの id (comrak の anchorizer) のテストを足し、`docs/guide/{ja,en}/viewer.md` §3.3 の「いまのところ動きません」を消す。洋一郎さんの判断で、マニュアルを先に公開して後日対応 |
| ~~`render` の中の `InvalidateRect` が `ValidateRect` で消える~~ 【2026-10-17 v0.5.10 の調査で判明】 | `crates/noriba-gui/src/platform/windows/wnd_proc.rs` / `app/render.rs` | Windows の `wnd_proc` は Paint の後に `ValidateRect` を呼ぶため、`render` の中で出した `invalidate` は消えていた。✅ **v0.5.10 で解決** (`Window::request_frame_after_render` / `request_frame_at` と `WM_NORIBA_DEADLINE`、`windows_frame_requests.rs`、WEV-019) |
| **Windows の Running スピナーは他の描き直しのついでにしか回らない** 【2026-10-17 v0.5.10 で判明 (洋一郎さん決定: 今のまま)】 | `crates/noriba-gui/src/app/render.rs` | v0.5.10 の新しい要求の経路 (`request_frame_after_render` / `request_frame_at`、エコーの期限) にスピナーは乗せていない。部分フレームが入ったときに見直す |
| **v0.5.10 (描画の軽量化) の先送り** → #70 【2026-10-17】 | `crates/noriba-gui/src/app/{frame_deadlines,render}.rs` | (1) Task 13 (カーソルを隠すだけの出力のチャンクで描かない) は計測 #3 (待ち p50 5.5 ms) を受けて実施済み、最終計測でキーの待ち 0 / 300 を確認、(2) フレーム p50 は最終計測で 10.7〜11.1 ms と目標 10 ms にわずかに届かない (spec では完了の条件ではない)。続けるなら Windows の部分フレームが次の候補、(3) リピート回数 2 以上の経路は実キーでの手動確認が残る |
| **1,000 行の目安を超えたファイル** → #77 【2026-10-17 v0.5.10 で判明】 | `app/input/router.rs` (約 1,021 行)、`platform/windows/wnd_proc.rs` (約 1,054 行)、`platform/windows/mod.rs` (約 1,570 行)、`app/render.rs` (約 990 行、目安の内)、`session.rs` (約 979 行、目安の内) | v0.5.10 で手を入れた結果、超えたか近づいた。次にそのファイルに手を入れるときに behaviour-neutral で分割する (公開パス不変)。`platform/windows/mod.rs` は以前から超過 |
| **v0.5.10 の最終レビューで先送りした項目** → #12, #45, #71 【2026-10-17】 | `crates/noriba-render/src/{d2d,two_gen_cache.rs}`、`crates/noriba-gui/src/{app,platform/windows}/` | (1) `glyph_route_tests` の手書きの転送、(2) `TwoGenCache` の二重の lookup と、昇格時の世代交代のテストがない、(3) 焼き込みのクロージャが panic すると bake context が描画の途中のまま残る、(4) WARP を試していない、(5) `clear_glyph_cache` のテストがない、(6) レイヤーの transform の約束・DPI だけの描き直し・落ちたフレームが掃除を飛ばす件のテストがない、(7) ビューア / ベルのフラッシュ中は Present のたびに WAKE を 1 つ出す、(8) HWND ごとの期限の表がプロセス全体で 1 つ、(9) `render_epoch` を上げる箇所の回帰テストがない、(10) 古い `PreviewRefresh` が残ったままの `EchoFallback` はすぐに 1 回描く、(11) 点滅の 400 ms が 3 か所で定義されている、(12) `WM_SYSCHAR` はリピート回数を見ない、(13) syskey / モーダルのリピートと Shift+ホイールのテストがない、(14) プレビューの倍率が変わる (ウィンドウ / スプリッターのリサイズ) とグリフキャッシュが入れ替わる。どれも実害の報告が出たとき、または次にそのファイルに手を入れるときにまとめて見る |

### 5.4 プラットフォーム対応 (クロスプラットフォーム拡張) 【2026-09-17 追加、2026-09-25 macOS 昇格】

| 項目 | 元位置 | 復活判定基準 / 概要 |
|---|---|---|
| ~~**macOS 対応**~~ | ~~新規 Backlog~~ | **2026-09-25: Backlog から §4 中期版 (v0.5.0-mac.1 〜 v0.5.0-mac.6) へ昇格 → 本 Backlog から撤去。設計書 [`2026-09-23-noriba-macos-support-design.md`](2026-09-23-noriba-macos-support-design.md) 参照、直近着手は §3.19 (mac.1a)** |
| **CI (GitHub Actions) と GitHub Releases** 【2026-10-06 v0.5.0-mac.6 から Backlog へ】 | `.github/workflows/` (未作成) | macOS / Windows のビルドとテスト (`cargo xtask qa run` 相当)、`cargo xtask bundle` による `.app` 作成、タグからの GitHub Releases (draft) への zip / dmg 配布。v0.5.0 の公開準備に着手するとき |
| **Intel Mac (`x86_64-apple-darwin`) サポート** | v0.5.0-mac.* Non-goals (設計書 §6) | macOS 対応初回 release (v0.5.0) 後の需要判定。要望件数 3 件以上で Universal binary 化 (`aarch64 + x86_64`) の spike を起動 |
| **Linux 対応** (Wayland / X11 / Vulkan or OpenGL) | 未検討 | OSS 公開後の Linux ユーザー需要待ち。POSIX PTY は v0.5.0-mac.1a で OS 共通化済みの `noriba_pty::NativePty` (portable-pty の openpty) を流用可能だが、描画・IME・ウィンドウ基盤は完全新設 |

### 5.5 AI コーディングエージェント連携 (Claude Code / Codex CLI / Antigravity CLI) 【2026-09-29 追加】

洋一郎さんの実運用 (複数のコード生成 AI エージェント CLI を noriba 内で並行利用) で挙がった 3 つの困りごと。3 項目は独立したサブシステムのため、**それぞれ個別に spec → plan → 実装**のサイクルを回す (1 本の spec にまとめない)。推奨着手順は **① → ② → ③** (根拠は各行)。UI を伴う ① / ② はモックアップ起点で UI discovery を行う (MEMORY [`feedback_mockup_first_ui_discovery`](../../../.claude/projects/C--Users-yoichiro-projects-noriba/memory/feedback_mockup_first_ui_discovery.md))。着手は洋一郎さんの明示 GO 待ち。

| # | 項目 | 困りごと (洋一郎さん談) / 想定スコープ | 推奨順の根拠・依存・注意点 |
|---|---|---|---|
| ① | **ファイルビューア** (ターミナル内でのファイル閲覧) | 「出力されたパスの内容確認や、エージェントが作成・変更したファイルの閲覧を、ターミナルとは別のアプリで行わなければならないのが大きな不便。特にドキュメントを AI に執筆させている時は、内容を見ながら指示を出したい」。想定: 出力中のファイルパス (`path` / `path:line`、OSC 8 ハイパーリンク含む) のクリック等で、ターミナルの隣にファイルを表示。**読み取り専用**、エージェントによる**変更の自動反映** (ファイル監視)、Markdown を主対象としてソースコードも表示。WSL パスは既存 D&D の path translation を逆方向に流用。以上の「想定」は未確認の前提 (spec の brainstorming で確定する)。**2026-10-02 追記**: 表示対象 (Markdown のレンダリング / コードのシンタックスハイライト / PDF)、描画方式 (自前の `Canvas` 描画、WebView 不採用)、PDF エンジン (最初から PDFium)、PDF 注釈のユースケースを決定 → 表の下の「① ファイルビューアの決定事項」参照。**2026-10-06 追記**: 2026-10-04 のブレストで描画方式を WebView (A 案) に変更し ([`2026-10-01-noriba-file-viewer-discussion.md`](2026-10-01-noriba-file-viewer-discussion.md))、**v0.5.0 (土台 + Markdown) として着手** (§4)。**2026-10-08: v0.5.0 として完了** (tag `v0.5.0`)。コードのハイライト / PDF / 画像 / Quote コピーは v0.5.x (§4) | **1 番目**: 困りごとの大きさが最大。触る範囲はレイアウト / 新 widget / ファイル監視で、v0.5.0-mac.5 (shell integration / bell / 省電力 / crash 診断) とほとんど重ならないため並行開発時の衝突リスクが最小。描画は mac.3 以降 OS 中立の `Canvas` 経由のため macOS にもそのまま載る見込み。主要な論点: Markdown 描画方式 (自前 rich text レイアウト vs WebView2 / WKWebView 埋め込み vs 等幅テキスト表示から段階導入)、ビューアの配置 (MainTerminal との split か別ペインか)。規模: 大 |
| ② | **Attention 状態** (入力待ちエージェントの可視化) — **2026-10-02 洋一郎さん指示により ① より先に昇格 (§3.32 / §4 v0.4.23、同日 v0.4.19 モーダルウィンドウ化、2026-10-04 v0.4.20 macOS のモーダルウィンドウ化と v0.4.21 重複起動抑止の先行により後倒し、2026-10-05 v0.4.22 囲み文字表示改善の先行により v0.4.23 へ後倒し)** | 「複数のエージェントを並べていると、どれが止まって入力を待っているのかわからない」。AI エージェント CLI は起動中ずっと 1 つの長いコマンドなので、OSC 133 では Running のままで区別できない。想定: デスクトップ通知シーケンス (OSC 9 / OSC 777 / OSC 99、現状パーサー未対応) + タイトル変化 + BEL を組み合わせて「入力待ち」を検知し、Sidebar / PreviewCard にバッジ表示、「次に入力待ちのターミナルへジャンプ」ショートカットを追加。通知は既存の completion toast / タスクバー点滅 / 未読バッジの経路に乗せる | **2 番目**: 規模は最小 (小〜中) だが、GUI 側 (`app/sync.rs` / バッジ合成) は v0.5.0-mac.5 が触る範囲と重なるため mac.5 merge 後が安全。先行させる場合はパーサー部分 (`noriba-terminal` の OSC 9 / 777 / 99 解析、OS 非依存) のみを先に実装し、GUI は mac.5 merge 後に仕上げる 2 段構え |
| ③ | **エージェント間メッセージング** | 「Claude Code / Antigravity CLI / Codex CLI など複数のエージェントを使っているので、それらの間でのメッセージのやり取りに困っている」。要件は未確定。最初の論点: (a) 人が手で行っている受け渡し (出力を選んで別ターミナルへ送る等) を楽にしたいのか、(b) エージェント同士が自律的にやり取りする (noriba が CLI / IPC / MCP 等で session 一覧・出力の読み取り・入力の送信を提供する) のか。(b) は他 session への入力注入になるため権限設計が必須 | **3 番目**: ② の入力待ち検知 (受信可能タイミングの判定) と session のアドレス指定が土台になるため最後。規模: 中〜大 (設計論点が多い) |

#### ① ファイルビューアの決定事項 (2026-10-02、洋一郎さんとの検討)

> **2026-10-06 注記: この節の描画方式 (自前描画 B 案) と PDF エンジン (PDFium) は古い決定。** 2026-10-03 の spike ([`../spikes/2026-10-03-webview-file-viewer-spike.md`](../spikes/2026-10-03-webview-file-viewer-spike.md)) でモーダル (v0.4.19 で別ウィンドウ化) とトースト (別ビジュアル) が WebView に隠れない見通しが立ち、2026-10-04 のブレストで **WebView (A 案) + pdf.js** に変わった (要件と方式は [`2026-10-01-noriba-file-viewer-discussion.md`](2026-10-01-noriba-file-viewer-discussion.md))。PDFium の配布・プロセス分離・スレッドの論点はそれで消えた。PDF 注釈のユースケースと要件 A〜D、Windows のファイルロックと書き込み途中のファイルの落とし穴は引き続き有効。以下は 2026-10-02 時点の記録として残す。

spec ではなく、brainstorming に持ち込む前提のメモ。着手は引き続き洋一郎さんの明示 GO 待ち。

**決定**

- **表示対象**: Markdown (レンダリング結果)、プログラムコード (シンタックスハイライト)、PDF の 3 種類。ビューアは読み取り専用のまま (ファイルを書き換えるのはエージェント)。
- **描画方式は自前描画 (B 案)**: Markdown / コード / PDF をすべて OS 中立の `Canvas` に描く。WebView (WebView2 / WKWebView) の埋め込み (A 案) は不採用。理由: WebView は別のネイティブウィンドウとして上に重なり、noriba のモーダルやトーストがその下に隠れる (洋一郎さん「どうしても避けたい」)。フォーカス / IME / ショートカットの経路も分かれ、`InputRouter` に一度だけ書く方針と合わない。（※2026-10-02 追記: この Airspace 問題を根本解決するため、v0.4.19 でモーダルダイアログを独立した OS モーダルウィンドウとして表示する改修を先行実施する。これにより将来 WebView を導入する際の大きな障壁が解消される）。
- **PDF エンジンは最初から PDFium**: OS 標準 API (Windows `Windows.Data.Pdf` はテキストを取り出せない / macOS PDFKit) から始める案は取らない。両 OS で同じ描画になり、文字ごとの位置付きのテキスト抽出・検索・注釈の読み出しまで 1 つのエンジンでそろうため。MuPDF は AGPL で noriba の MIT OR Apache-2.0 と両立しないため除外。
  - Rust 側は `pdfium-render` (MIT、2026-10-02 時点 0.9.4)。API バージョンは `pdfium_<build>` feature で選ぶため、PDFium のバイナリとセットで固定する (`windows` crate の `=0.62.2` と同じ扱い)。
  - バイナリは `bblanchon/pdfium-binaries` (毎週ビルド、Windows x64 / arm64・macOS arm64 / universal あり) の **V8 なし版** (PDF 内の JavaScript を実行しない)。配布は動的ライブラリのみで静的版は提供されない (静的リンクするなら PDFium を自前ビルド)。
  - PDFium 本体は BSD-3-Clause 系 (一部 Apache-2.0)。同梱の FreeType / libjpeg-turbo / OpenJPEG / Little CMS / zlib などのライセンス表記を配布物に添える。

**想定ユースケース (PDF 注釈)**

1. 洋一郎さんが noriba のビューアで PDF を読む。
2. 気になる箇所をエージェントに伝える。
3. エージェントが PDF に注釈 (コメント) を書き込んで保存する。
4. noriba がファイルの変更を検知して読み直し、注釈が表示される。

**ここから出る要件**

| # | 要件 | 内容 |
|---|---|---|
| A | 場所の受け渡し (最重要) | テキストを選択し、`<file> p.<page> "<引用文>"` のような参照としてコピーする (エージェントは引用文で PDF 内を検索して位置を特定できる)。最初の版はクリップボードへのコピーだけでよく、エージェントのターミナルへ直接送る機能は ③ エージェント間メッセージングの最初の具体例として後から検討する。PDFium のテキスト選択が必須 |
| B | 注釈の表示 | PDFium は注釈をページと一緒に描けるが、付箋型コメントはアイコンだけで本文は出ない。注釈データを読み出して、サイドパネルまたはホバーで本文を見せる |
| C | 自動反映 | ファイル監視 → 読み直し。ページ・スクロール位置・ズームを保ったまま差し替える |
| D | 新着の強調 | 前回の読み込みから増えた注釈を目立たせる (例: 「新しいコメント 2 件」)。② Attention 状態のバッジと相性がよい |

**落とし穴 (設計で必ず扱う)**

- **Windows のファイルロック**: PDFium にパスを渡して開くと開いている間ファイルを握り続け、エージェントの上書き保存が共有違反で失敗する。ファイルをメモリに読み込んですぐ閉じ、メモリ上のバイト列から開く。
- **書き込み途中のファイル**: 変更通知をまとめて少し待ち (デバウンス)、読み込みに失敗したら前の表示を保ったまま再試行する。一時ファイルに書いてから名前を変える保存にも対応するため、ファイル単体ではなくフォルダを監視する。
- **見た目データ (appearance stream) のない注釈**: 書き込むライブラリによっては PDFium が描かない可能性がある。noriba 側でも注釈データから印を描くか、見た目まで作るライブラリ (PyMuPDF など。エージェントが使う道具なので noriba のライセンスには影響しない) を推奨する。どのライブラリの注釈が表示されるかは spike で確認する。

**未決の論点 (brainstorming で決める)**

- **PDFium をプロセス内で動かすか、別プロセス (補助プロセス) で動かすか**: Chrome では PDFium はサンドボックス内で動くが、noriba のプロセス内で動かすと壊れた / 悪意のある PDF でのクラッシュが全ターミナルセッションを道連れにする。別プロセスならクラッシュとスレッド非安全の両方を解決できる (§5.3 の minidump の out-of-process 化と同じ発想)。Claude の推奨は最初から別プロセス、段階案は「まずプロセス内 + PDFium とのやり取りを trait の後ろに隠し、OSS 公開前に別プロセス化」。
- **配布方法**: `cargo install` では dll / dylib を配れない。Windows は exe の横に `pdfium.dll` (zip 配布か v1.0.0 のインストーラ)、macOS は `.app/Contents/Frameworks/` (v0.5.0-mac.6 の `.app` 作りと時期が重なる)。PDFium が見つからなければ PDF 表示だけ無効にして案内する案もある。
- **スレッド設計 (プロセス内の場合)**: PDFium はスレッドセーフではない (`pdfium-render` の `thread_safe` feature は全呼び出しを mutex で直列化するだけ)。PDFium 専用のワーカースレッドで描画し、ビットマップを channel で返して `WakeFn` で再描画する (PTY リーダースレッドと同じパターン)。

**spike で確認すること** (`spike/<slug>` branch、findings は `docs/superpowers/spikes/`)

1. 両 OS で `pdfium-render` + `pdfium-binaries` (V8 なし) が動くか。
2. 日本語 PDF (特にフォント非埋め込み) が文字化けせずに描けるか。
3. `Canvas` に画像命令 (D2D ビットマップ / Metal テクスチャ) を足す見通し。現在の `Canvas` (`crates/noriba-render/src/canvas.rs`) には画像を描く命令がなく、Markdown 内の画像表示にも同じ命令が要る。見えているページだけを「ズーム × DPI」の解像度で描いて LRU キャッシュし、白背景で描いて不透明にする想定。
4. macOS の Hardened Runtime で、ad-hoc 署名の `libpdfium.dylib` が読み込めるか。
5. 主要な PDF 編集ライブラリ (PyMuPDF / pypdf / pdf-lib など) が書いた注釈を PDFium が表示するか。

---

## 6. 元 doc への supersede notes

本 doc がリリース (main merge) された時点で以下の更新を対応 PR で入れる:

| 対象 file | 該当 section | 更新内容 |
|---|---|---|
| [`docs/superpowers/specs/2026-09-05-noriba-design.md`](2026-09-05-noriba-design.md) §11 | v0.3.1 / v0.3.2 の "未着手" 記述 | "✅ 実装完了 (詳細は本 roadmap-v2 doc §2 参照)" に更新。v0.4.0 以降は本 doc §3-§5 へ pointer |
| [`docs/superpowers/specs/2026-09-11-noriba-ui-reset-design.md`](2026-09-11-noriba-ui-reset-design.md) §7.1 P5 行 Deliverable 欄 | "Project 追加/rename/delete UI、キーボードショートカット" が含まれるが実装されていない | "cwd tracking のみで着地、Project CRUD / shortcuts は v0.3.3 / v0.3.6 へ再スケジュール (roadmap-v2 §3 参照、shortcuts は v0.3.5 D&D 挿入により v0.3.6 へ)" に更新 |
| [`docs/superpowers/specs/2026-09-11-noriba-ui-reset-design.md`](2026-09-11-noriba-ui-reset-design.md) §9 | v0.4.0 SSH 主軸記述 | "SSH は Backlog へ降格 (roadmap-v2 §5.1 参照)" に更新 |
| [`docs/superpowers/specs/2026-09-11-noriba-ui-reset-design.md`](2026-09-11-noriba-ui-reset-design.md) §8 Open Item #2 | "キーボードショートカット inventory — P5 決着" | "v0.3.6 へ再スケジュール (roadmap-v2 §3.4 参照)" に更新 |
| [`CLAUDE.md`](../../../CLAUDE.md) line 13 | "cwd tracking and Project CRUD UI are v0.3.2" | "cwd tracking is v0.3.2; Project CRUD UI is v0.3.3 (see roadmap-v2)" に訂正 |

---

## 7. 参考

### 7.1 継承する MEMORY 判断
- [`project_noriba_oss`](../../../.claude/projects/C--Users-yoichiro-projects-noriba/memory/project_noriba_oss.md) — OSS 公開予定 → shell backends は user demand ベースで判定
- [`feedback_ui_dependent_features_defer`](../../../.claude/projects/C--Users-yoichiro-projects-noriba/memory/feedback_ui_dependent_features_defer.md) — UI 依存 feature は Backlog に退避
- [`feedback_mockup_first_ui_discovery`](../../../.claude/projects/C--Users-yoichiro-projects-noriba/memory/feedback_mockup_first_ui_discovery.md) — v0.5.0 discovery は mockup 起点
- [`feedback_noriba_3gate_completion`](../../../.claude/projects/C--Users-yoichiro-projects-noriba/memory/feedback_noriba_3gate_completion.md) — 各 version 完了は 3-gate (automated + review + QA)
- [`feedback_feature_branch_workflow`](../../../.claude/projects/C--Users-yoichiro-projects-noriba/memory/feedback_feature_branch_workflow.md) — feature branch でローカル merge

### 7.2 上位 design docs
- [design doc](2026-09-05-noriba-design.md) — v0.0.1 以来の設計
- [UI Reset design (2026-09-11)](2026-09-11-noriba-ui-reset-design.md) — P0-P5 の UI reset spec

### 7.3 Phase docs (完了分)
- [P4 spec (2026-09-15)](2026-09-15-noriba-ui-reset-p4-persist-design.md) — Persist
- [P5 plan (2026-09-15)](../plans/2026-09-15-noriba-ui-reset-p5-cwd.md) — cwd tracking
- [Render perf spec (2026-09-16)](2026-09-16-noriba-render-perf-design.md) — grid painter / text engine perf
- [Render perf plan (2026-09-16)](../plans/2026-09-16-noriba-render-perf.md) — 実装計画
- [v0.4.0 spec (2026-09-18)](2026-09-18-noriba-v0.4.0-terminal-settings-design.md) — ターミナル設定 UI
- [v0.4.0 plan (2026-09-18)](../plans/2026-09-18-noriba-v0.4.0-terminal-settings.md) — 実装計画
- [v0.4.1 spec (2026-09-19)](2026-09-19-noriba-v0.4.1-sidebar-auto-expand-design.md) — サイドバー自動展開
- [v0.4.1 plan (2026-09-19)](../plans/2026-09-19-noriba-v0.4.1-sidebar-auto-expand.md) — 実装計画

### 7.4 macOS 対応 (v0.5.0-mac.* シリーズ)
- [macOS support design (2026-09-23)](2026-09-23-noriba-macos-support-design.md) — アプローチA (Metal + CoreText)、Apple Silicon 専用、`platform/macos` レイヤ、4 phase 構成 (本 roadmap では **7 phase** に細分化して §3.16 / §3.17 / §4 に配置)
- **PoC findings** (v0.5.0-mac.0 実施時に作成): `docs/superpowers/spikes/2026-XX-XX-macos-tech-poc-findings.md` — 各 spike (spike-01〜spike-07) のゴール / 実測 / 想定との差 / 次 phase 影響
- **PoC 意思決定 doc** (v0.5.0-mac.0 完了時に作成): `docs/superpowers/decisions/2026-XX-XX-macos-poc-gate-decision.md` — GO / PIVOT / ABANDON 判断とその根拠、および Phase 1 抽象化設計への反映事項


---

## 8. 次アクション (2026-10-08 更新)

旧 §8 (v0.3.3 brainstorming 起動 / §6 supersede PR / CLAUDE.md 更新 / mac.1a〜mac.2 進行管理) は v0.3.3〜v0.5.0-mac.5a の完了をもって消化済み。現時点の次アクション:

1. **v0.5.0-mac.1a (周辺基盤 & クロスチェック Gate)** は ✅ **2026-09-26 完了**。
2. **v0.5.0-mac.1b (描画・テキスト抽象化)** は ✅ **2026-09-27 完了**。
3. **v0.5.0-mac.2 (Initial integration)** は ✅ **2026-09-27 完了**。
4. **v0.5.0-mac.3 (GUI コア統合)** は ✅ **2026-09-28 完了** (3-gate all green、詳細 §3.22)。
5. **v0.4.13 (文字選択の保持、§3.23)** は ✅ **2026-09-29 完了** (3-gate all green)。`feature/v0.4.13-selection-persist` を `main` へ local merge 済み、mac.4 ブランチには merge 時に取り込み。
6. **v0.5.0-mac.4 (Cocoa UX + IME 発展)** は ✅ **2026-09-29 完了** (詳細 §3.24)。`feature/mac-4-cocoa-ux` を `main` に merge し tag `v0.5.0-mac.4` を付与。
7. **v0.5.0-mac.5a (Feature parity — OS 境界)** は ✅ **2026-09-30 完了** (詳細 §3.25)。§5.3 の `event_loop.rs` 分割は Task 0 で消化済み。
8. **v0.4.14 (VT scroll region / line insert-delete)** は ✅ **2026-09-30 完了** (§4、`feature/v0.4.14-vt-scroll-region`)。Windows ホストのテスト・pixel snapshot 0 差分、macOS / Windows の手動 QA ([`docs/manual-qa-v0.4.14.md`](../../manual-qa-v0.4.14.md)) all pass。
9. **v0.5.0-mac.5b (描画系 Polish)** は ✅ **2026-09-30 完了** (詳細 §3.27)。手動 QA all pass (省電力の測定は見送り、`docs/manual-qa-v0.5.0-mac.5b.md`)、`feature/mac-5b-render-polish` を `main` へ local merge。次の macOS フェーズは **v0.5.0-mac.6** (`.app` バンドル / Info.plist / 公式アイコン / ad-hoc 署名)。
10. **v0.4.15 (マウスだけでコピー / ペースト、§3.26)** は ✅ **2026-09-30 完了** (`feature/v0.4.15-mouse-clipboard`)。Windows ホストのテストと Mac 実機の自動ゲート、macOS / Windows の手動 QA ([`docs/manual-qa-v0.4.15.md`](../../manual-qa-v0.4.15.md)) all pass。最終レビューで見つかった既存の問題 3 件は §5.3 に登録した。
11. **v0.4.16 (QA-1: QA 自動化の基盤)** は ✅ **2026-10-01 完了** (§4、tag `v0.4.16`)。手動 QA は `docs/qa/<area>.toml` のマニフェストと `cargo xtask qa` に移行し、3-gate の定義も「両 OS の `qa run --record` が exit 0 / review / `qa status` が exit 0」に変わった。
12. **v0.4.17 (QA-2: Windows OS イベント合成)** は ✅ **2026-10-01 完了** (§4、tag `v0.4.17`)。Windows の os-event 手動行は 5 → 0 (when-touched 4 件を除く)。
13. **v0.4.18 (QA-3: macOS OS イベント合成 + Metal snapshot)** は ✅ **2026-10-02 完了** (§4、tag `v0.4.18`)。macOS の AppKit セレクタの配線を本物の `NSWindow` / `TerminalView` を通るプロセス内テスト (`crates/noriba-gui/tests/macos_events/`) で検証し、macOS の pixel ゲートも有効化。`automate_in = "v0.4.18"` の 21 行をすべて auto に昇格し、macOS の os-event 手動行は 23 → 9 (すべて when-touched)。次の macOS フェーズは **v0.5.0-mac.6** (配布基盤)。
14. macOS 対応期間中の Windows 側 issue は引き続き §4 の v0.4.25 以降の patch 枠で並行処理。
15. **v0.4.19 (モーダルダイアログの OS モーダルウィンドウ化、§3.28)** は ✅ **2026-10-04 完了** (§4、tag `v0.4.19`)。Gate 1 は両 OS の `qa run --record v0.4.19` が 11/11、Gate 3 は `qa status v0.4.19 --allow-mixed` が exit 0 (2 つの記録の差は roadmap の 2 行だけ)。
16. **v0.4.20 (macOS のモーダルダイアログの OS ウィンドウ化、§3.29)** は ✅ **2026-10-05 完了** (tag `v0.4.20`)。Gate 1 は両 OS とも `b79ff63` で 11/11 ゲート、Gate 3 は `qa status v0.4.20` exit 0 (手動 39 行すべて OK、[`docs/qa/results/v0.4.20-manual.md`](../../qa/results/v0.4.20-manual.md))。
17. **v0.4.21 (メインウィンドウの重複起動抑止、§3.30)** は ✅ **2026-10-05 完了** (tag `v0.4.21`)。Gate 1 は両 OS とも `ce8f644` で 11/11 ゲート、Gate 3 は `qa status v0.4.21` exit 0 (手動 32 行すべて OK、[`docs/qa/results/v0.4.21-manual.md`](../../qa/results/v0.4.21-manual.md))。
18. **v0.4.22 (囲み文字・機種依存文字の表示、§3.31)** は ✅ **2026-10-05 完了** (tag `v0.4.22`)。手動 QA を外した新しい基準 (Gate 1 + Gate 2) で初めての完了。囲み文字の 1 セル描画、ConPTY の Unicode 入力で効かなくなった Esc / Alt キーの修正、v0.3.6 以来 Windows で Alt キーがシェルに届いていなかった不具合の修正を含む。
19. **v0.4.23 (入力待ちの可視化、§3.32)** は 2026-10-06 に brainstorming を終え、spec [`2026-10-06-noriba-v0.4.23-attention-design.md`](2026-10-06-noriba-v0.4.23-attention-design.md) を書いた。2026-10-06 に完了 (tag `v0.4.23`)。§5.5 ① ファイルビューアが次の候補。
20. **v0.4.24 (Windows のメニューバー + About ダイアログの改善、§3.33)** は ✅ **2026-10-06 完了** (tag `v0.4.24`)。Gate 1 は Windows `c03ad69` / macOS `8122e12` (差は記録ファイルだけ) で 11/11 ゲート、`qa status v0.4.24` は自動判定の問題 0 件。§5.5 ① ファイルビューアが次の候補。
21. **v0.5.0-mac.6 (ローカルでの .app 化、§3.34)** は ✅ **2026-10-06 完了**。Gate 1 は macOS `9d8dd29` / Windows `b86d7d8` (差は記録ファイルだけ) で 11/11 ゲート、`qa status v0.5.0-mac.6` は自動判定の問題 0 件。Gate 2 はブランチ全体のレビュー "With fixes" (Important 1) → 修正 1 回 → 再レビューで全項目対応済み。`/Applications/noriba.app` へのインストールも確認した。tag `v0.5.0-mac.6` (`52bd4b4`)。次の macOS のマイルストーンは **v0.5.0** (Windows + macOS 同時の初回 release) で、残りの前提 (`Cargo.toml` の repository の修正、CI など) は §5.3 にある。
22. **v0.5.0 (ファイルビューア: WebView の土台 + Markdown、§4 / §5.5 ①)** は 2026-10-06 に brainstorming を始めた (Windows のエージェント)。範囲とバージョンの扱いを決め、macOS の WKWebView spike ([`../spikes/2026-10-06-wkwebview-file-viewer-spike.md`](../spikes/2026-10-06-wkwebview-file-viewer-spike.md)) と Windows の終了処理 / DPI の確認 ([`../spikes/2026-10-06-webview2-exit-dpi-spike.md`](../spikes/2026-10-06-webview2-exit-dpi-spike.md)) の結果を受けて spec [`2026-10-06-noriba-v0.5.0-file-viewer-design.md`](2026-10-06-noriba-v0.5.0-file-viewer-design.md) を書いた。**2026-10-06 時点の進み具合: ① 共通の土台 (`noriba-viewer` クレート、状態・レイアウト・監視・IPC・`noriba-cli`・シェルの環境変数・ショートカット・バッジ・`ViewerSurfaceSpec`、`docs/qa/viewer.toml` VIEW-001..021、plan `2026-10-06-noriba-v0.5.0-file-viewer-foundation.md`) 完了。② Windows の WebView2、③ macOS の WKWebView が次。macOS のホストでは `viewer_watch` (NFD の日本語名を含む)、unix の IPC / フックのテスト (`viewer_ipc`、`shell_integration_unix`)、`cargo xtask qa bless` (viewer / viewer-badge シーンとギャラリーの widgets-t2 / t3) を実施する。v0.5.0 の Gate 1 は ② と ③ のあと。** **2026-10-07: ② Windows の WebView2 と ③ macOS の WKWebView が完了 (macOS の bless も済み)。残りは ③ のブランチの `feature/v0.5.0-file-viewer` への取り込みと、v0.5.0 の Gate 1 / Gate 2。** **2026-10-08: ③ を取り込み (`f5b06f2`)、Gate 2 (ブランチ全体のレビュー、共通 / Windows / macOS の 3 人) は "With fixes" (Important 4: `%20` を含む画像パスの二重エンコード、ページが表示されていないときのビューアへのフォーカス、VIEW-030 の言い過ぎ、トーストのオーバーレイが毎フレーム表示されて mac.5b の部分描画が効かなくなる) → 修正 1 回 (`53288ab` / `8e9882d` / `90aa491` / `ac22818`、修正中に見つかった Windows のフォーカスの競合も修正) → 修正範囲の再レビューで All addressed。バージョンを 0.5.0 に上げた。残りは両 OS の Gate 1 と `qa merge` / `qa status v0.5.0`。** ✅ **2026-10-08 完了** (tag `v0.5.0`)。Gate 1 は Windows `644b0f0` (2,630 passed / 0 failed / 10 ignored) / macOS `6ecc1ef` (2,608 / 0 / 5、差は記録ファイルだけ) で 11/11 ゲート、`qa status v0.5.0` は自動判定の問題 0 件。`feature/v0.5.0-file-viewer` を main へマージ (`141209b`)。
23. **v0.5.0 の次** — 2026-10-08 洋一郎さん指示により **v0.5.1 はサイドバーの折りたたみ** (§3.35) に決定、✅ **2026-10-08 完了** (tag `v0.5.1`、Gate 1 + Gate 2 通過)。次の候補は 3 つ (どれから進めるかは洋一郎さんが決める): (a) **v0.5.x ファイルビューアの拡張** (§4、v0.5.2 以降: コードのハイライト + 行番号、PDF、画像、Quote コピー)、(b) **公開の準備** (§5.3 の `Cargo.toml` の repository のずれ、§5.4 の CI (GitHub Actions) と GitHub Releases)、(c) **§5.5 ③ エージェント間メッセージング** (要件は未確定、まず (a) 人の受け渡しを楽にするか (b) エージェント同士の自律的なやり取りかを決める)。Windows 側の issue は引き続き v0.4.25 以降の patch 枠。
24. **v0.5.2 (OS 通知、§3.36)** — 2026-10-08 洋一郎さん指示により、PDF 表示より先に OS 通知を v0.5.2 とした。brainstorming を始め、目的・出す条件・設定を決めたところで中断 (討議メモ [`2026-10-08-noriba-v0.5.2-os-notifications-discussion.md`](2026-10-08-noriba-v0.5.2-os-notifications-discussion.md))。**再開は討議メモの §6 から**: 実現方法 (案 A を推している) の承認、spike をやるか、設計の各節。PDF 表示 (v0.5.3 以降) はその後で、spike の推奨は同じ討議メモの §7。**2026-10-09: 案 A と「spec の前に spike」に決定。Windows の spike は完了し、案 A が成り立つことを確かめた** ([`../spikes/2026-10-09-os-notifications-windows-spike.md`](../spikes/2026-10-09-os-notifications-windows-spike.md))。**同日、macOS の spike も完了し、案 A が成り立つことを確かめた** ([`../spikes/2026-10-09-os-notifications-macos-spike.md`](../spikes/2026-10-09-os-notifications-macos-spike.md))。**次は設計**: 討議メモ §6 の 3 (仮の前提の確認) と 4 (設計を節ごとに提示して承認)。 **2026-10-09: 設計の各節を承認、spec [2026-10-09-noriba-v0.5.2-os-notifications-design.md](2026-10-09-noriba-v0.5.2-os-notifications-design.md) を書いた (コードとの突き合わせで、✋ の解除を `AppState::attention` と見比べて拾う形に直した)。**2026-10-09: `feature/v0.5.2-os-notifications` に Windows 側 (Task 0-7) と macOS 側 (Task 8) を実装し、Task 9 (QA マニフェスト・docs・0.5.2) も書いた。手動 smoke は両 OS で通過。** ✅ **2026-10-09 完了** (tag `v0.5.2`、Gate 1 + Gate 2。Gate 2 の指摘はコードも直して Gate 1 を取り直した、§3.36)。
25. **v0.5.3 (アプリテーマ、§3.37)** — 2026-10-09 洋一郎さん承認により、8 コンセプト × Light / Dark = 16 テーマの GUI カラーテーマ機能および Settings モーダル分割 (Terminal / Appearance / Notifications) を `v0.5.3` として着手 (spec [`2026-10-09-noriba-v0.5.3-app-themes-design.md`](2026-10-09-noriba-v0.5.3-app-themes-design.md)、plan [`../plans/2026-10-09-noriba-v0.5.3-app-themes.md`](../plans/2026-10-09-noriba-v0.5.3-app-themes.md))。`feature/v0.5.3-app-themes` にて Task 0-11 を実装。✅ **2026-10-10 完了** (tag `v0.5.3`、Gate 1 は Windows `f5acbf1` / macOS `02e2f99` で全11ゲート pass、`qa status v0.5.3` 0 automated problems; Gate 2 はブランチ全体レビュー Ready to merge)。次のフェーズは **v0.5.4+ ファイルビューアの拡張** (PDF 等)。
26. **v0.5.4 (ターミナル間メッセージング、§3.38)** — 2026-10-11 洋一郎さん承認により、PDF 表示より先に LAN 上のターミナル間メッセージングを v0.5.4 とした (討議 [`2026-10-11-noriba-terminal-messaging-discussion.md`](2026-10-11-noriba-terminal-messaging-discussion.md)、spike [`../spikes/2026-10-11-terminal-messaging-spike-findings.md`](../spikes/2026-10-11-terminal-messaging-spike-findings.md)、spec [`2026-10-11-noriba-v0.5.4-terminal-messaging-design.md`](2026-10-11-noriba-v0.5.4-terminal-messaging-design.md))。`feature/v0.5.4-terminal-messaging` で Task 0-8 を実装、2026-10-12 の Gate 2 レビューで Critical 7 件 / Important 多数が出て同日〜13 日に修正 (記録 [`../reviews/2026-10-12-noriba-v0.5.4-terminal-messaging-review.md`](../reviews/2026-10-12-noriba-v0.5.4-terminal-messaging-review.md) §10)。2026-10-13 の Gate 2 再レビュー (3 名、Critical 0 / Important 9) の指摘も同日に修正 (同記録 §11)。✅ **2026-10-13 完了** (Gate 1 は Windows `65df582` / macOS `afa0e65` で全 11 ゲート pass、`qa status v0.5.4` 0 automated problems; Gate 2 は検証レビューで Critical / Important 0)。次のフェーズは v0.5.5 / v0.5.6 hotfix に続く (item 27 / 28)。
27. **v0.5.5 (`msg list` の mDNS 発見 hotfix)** — v0.5.4 リリース当日に両 OS で `noriba-cli msg list` が空になる不具合が判明。mdns-sd 0.21.5 はサブタイプ PTR 質問への応答で基底タイプ PTR を answer に、サブタイプ PTR を additional にしか載せず、browse 側がその応答を自分宛てとみなさないため、サブタイプ browse は相手の announce を偶然拾った時しかピアを見つけられなかった。browse を基底タイプ + TXT `project` フィルタに変更し、announce 後に作った別 daemon から browse するテスト (MSG-019) を追加 (記録 [`../reviews/2026-10-13-noriba-v0.5.5-msg-list-discovery-review.md`](../reviews/2026-10-13-noriba-v0.5.5-msg-list-discovery-review.md))。✅ **2026-10-13 完了** (Gate 1 は Windows `1efc398a` / macOS `921bc5e9` で全 11 ゲート pass、`qa status v0.5.5` 0 automated problems; Gate 2 はレビュアー 2 名で Critical / Important 0)。次のフェーズは v0.5.6 hotfix に続く (item 28)。
28. **v0.5.6 (`msg send` の初回イベント hotfix)** — v0.5.5 リリース当日、有線 Windows ↔ 無線 Mac 間の `noriba-cli msg send` が `failed to deliver message to target terminals` でランダムに失敗。mdns-sd 0.21.5 はインターフェース × IP ファミリーごとに別パケット (各 10〜50 ms のランダム遅延) で応答し、`stop_browse` がキャッシュを空にするため、送信の最初の `ServiceResolved` はそのレースで決まった 1 アドレスしか持たない (Windows 実測: 20 回中 20 回が 1 アドレス、2 回が IPv6 のみ)。送信側は ID 一致で browse を打ち切っていたので、別ホストのピアが IPv6 だけだと `candidate_addrs` が空で配送先なし。`send_can_stop` (選ばれたピアの `candidate_addrs` が空でない時だけ停止) に差し替え、MSG-020 (unit + 別ホスト名ピアへの実 daemon browse 10 回) を追加 (記録 [`../reviews/2026-10-13-noriba-v0.5.6-msg-send-first-event-review.md`](../reviews/2026-10-13-noriba-v0.5.6-msg-send-first-event-review.md)、経緯は `docs/history.md` v0.5.6 節)。✅ **2026-10-13 完了** (Gate 1 は macOS `ffbefc2c` / Windows `09f23117` で全 11 ゲート pass、`qa status v0.5.6` 0 automated problems; Gate 2 はレビュアー 2 名で Critical / Important 0)。次のフェーズは v0.5.7 (item 29)。
29. **v0.5.7 (メッセージの送信者ヘッダ、§3.39)** — 2026-10-14、Windows `DANDY` (ロール `win`) が macOS `penkichi-1054` (ロール `mac`) から受け取ったメッセージが、受信側のエージェントには素の本文として届き、ユーザーの入力と区別できず、誰に返せばよいかも分からないと判明。受信側で `sender_term` が捨てられ、送信者のロールはワイヤに載っていなかった。洋一郎さんが 3 点を決定 (ヘッダ 1 行、受信側の join 時に `--raw` で選ぶ、36 文字の UUID)、spec [`2026-10-14-noriba-v0.5.7-msg-sender-header-design.md`](2026-10-14-noriba-v0.5.7-msg-sender-header-design.md)、plan [`../plans/2026-10-14-noriba-v0.5.7-msg-sender-header.md`](../plans/2026-10-14-noriba-v0.5.7-msg-sender-header.md)。`feature/v0.5.7-msg-sender-header` で Task 0〜7 を subagent-driven で実装 (Task ごとのレビュー 7 回 + ブランチ全体レビュー 1 回: Critical 0 / Important 1 = spec が join していない送信者への返信を約束していた、docs で修正)。✅ **2026-10-14 完了** (Gate 1 は Windows `a5346c4d` / macOS `8044a0e0` で全 11 ゲート pass、`qa status v0.5.7` 0 automated problems — macOS 側の作業依頼と報告は noriba のメッセージングで往復; Gate 2 は記録 [`../reviews/2026-10-14-noriba-v0.5.7-msg-sender-header-review.md`](../reviews/2026-10-14-noriba-v0.5.7-msg-sender-header-review.md))。次のフェーズは **v0.5.8+ ファイルビューアの拡張** (PDF 等)。
30. **v0.5.8 (ファイルビューアの PDF 対応、§3.40)** — 2026-10-14、PDF をビューアで読みたい要件 (表示 + 注釈 + `p.N` 引用 + 読み直し) を、spike (両 OS) の後に spec / plan にして実装 (2026-10-15、洋一郎さんの判断で注釈の一覧パネルとヘッダーのチップは外し、注釈はページ上のポップアップで読む)。pdf.js 6.4.299 の modern build を今の殻に載せ、バイトは `pdf/<version>` で配信、canvas だけ仮想化、上限 50 MB。`feature/v0.5.8-pdf-viewer` で Task 0〜9 を subagent-driven で実装 (Windows 側は Task 7 まで、macOS 側のテストは Task 8)。✅ **2026-10-15 完了** (Gate 1 は WSL から `noriba-cli view open` で開けなかった不具合 (v0.5.4 から、パスの 2 重変換) の修正 `822a860d` のあとに取り直し、Windows `a40c0a4b` (記録 `b1fb90ab`) / macOS `b1fb90ab` (記録 `e7a47421`) で全 11 ゲート pass (注釈のポップアップがビューアの外に出る件の修正 `11cbef07` / `c2a602e8` と、洋一郎さんの判断による注釈一覧パネルの削除 `3cc53488` も含む)、`qa status v0.5.8` 0 automated problems; Gate 2 は記録 [`../reviews/2026-10-15-noriba-v0.5.8-pdf-viewer-review.md`](../reviews/2026-10-15-noriba-v0.5.8-pdf-viewer-review.md)、ブランチ全体レビューの Important 2 件 = ターミナル切り替えを再読み込みと扱う / 「読み込み中…」の欠落を修正)。次のフェーズは **v0.5.9+ ファイルビューアの拡張の残り** (コードのハイライト、画像、PDF の新着注釈)。
31. **v0.5.9 (変換中の文字の色分け、§3.41)** — 2026-10-16、洋一郎さんの「日本語入力中の未変換 / 変換中の文字が色分けされず変換しにくい」を、spec / plan にして実装 (subagent-driven、Task 0〜5 + 最終レビューの修正 1 回)。`feature/v0.5.9-ime-composition-colors`。✅ **2026-10-16 完了** (Gate 1 は Windows `71f68a19` (記録 `dabb880d`) / macOS `dabb880d` (記録 `d0f7bd92`) で全 11 ゲート pass、`qa status v0.5.9` 0 automated problems; Gate 2 は記録 [`../reviews/2026-10-16-noriba-v0.5.9-ime-composition-colors-review.md`](../reviews/2026-10-16-noriba-v0.5.9-ime-composition-colors-review.md))。実機の ATOK での見た目は IME-011 (manual) で確かめる。次の候補は **v0.5.10+ ファイルビューアの拡張の残り** と、入力レイテンシの改善 ([`../spikes/2026-10-16-terminal-input-latency-findings.md`](../spikes/2026-10-16-terminal-input-latency-findings.md))。
32. **v0.5.10 (描画の軽量化、§3.42)** — 2026-10-17、洋一郎さんの「文字入力・ホイールのスクロール・カーソルキーの押しっぱなしがもっさりする」(fmv、プレビュー 2〜3 枚) を、spike (`origin/spike/terminal-latency`) の後に spec / plan にして実装 (subagent-driven、`feature/v0.5.10-render-latency`)。fmv の計測は中身が届いてから Present まで p50 63〜66 → 13〜15 ms、フレーム p50 45 → 11 ms、最終計測で p50 14.9 ms / p95 18.5 ms (`docs/history.md`)。✅ **2026-10-17 完了** (Gate 1 は Windows `b4a24d47` (記録 `06f47e87`) / macOS `06f47e87` (記録 `d232c0db`) で全 11 ゲート pass、`qa status v0.5.10` 0 automated problems; Gate 2 は記録 [`../reviews/2026-10-17-noriba-v0.5.10-render-latency-review.md`](../reviews/2026-10-17-noriba-v0.5.10-render-latency-review.md))。macOS の最初の記録は Mac の `target/` の肥大化 (114 GB) で `macos_events` が遅くなって失敗し、`cargo clean` 後に通過。次の候補は **v0.5.11+ ファイルビューアの拡張の残り**。
