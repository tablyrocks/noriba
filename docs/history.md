# noriba release history

Per-release notes moved out of `CLAUDE.md` on 2026-10-08 (verbatim, unedited) so the
always-loaded project context stays small. This file is NOT loaded automatically:
read the relevant section when you need the background of a decision. The rules that
still apply are kept in `CLAUDE.md`; when this file and `CLAUDE.md` disagree,
`CLAUDE.md` (and the code) wins.

## Releases up to v0.5.0 (former `CLAUDE.md` "Project" section)

**noriba** — a Windows-native & macOS terminal focused on high-quality session and tab
management. Rust + `windows-rs` / `objc2`. Currently at **v0.5.0** (file viewer, the first release on both OSes; Gate 2 passed 2026-10-08, Gate 1 = the `docs/qa/results/v0.5.0-*.json` records; previous: v0.4.24 / v0.5.0-mac.6, completed 2026-10-06): multi-terminal,
multi-project composition — Sidebar + PreviewCarousel + MainTerminalContainer
laid out by a taffy widget tree, N ConPTY sessions running in parallel, 3-way
active sync (sidebar row / preview card / main terminal), splitter drag, hover
+ gradient animations. Persistence (workspace TOML) landed in v0.3.1; cwd
tracking (OSC 7) in v0.3.2; Modal foundation + Project CRUD (New / Rename /
Delete cascade) + delete-confirm modals (CloseTerminal / ExitApp) + panic
hook in v0.3.3. Rename/Delete affordances live on `ProjectHeaderBar` only —
Sidebar row icons were removed in the 2026-09-17 spec revision. v0.3.4 (2026-09-17):
user-global `%APPDATA%\noriba\settings.toml` new file; window x/y/size/maximized
persist via WINDOWPLACEMENT; `SaveHandle<T: Persistable>` generalized to serve
both workspace and settings; off-screen restore falls back to primary monitor
center at default 1280×800. v0.3.5 (2026-09-17): external file drag-and-drop
from Explorer to MainTerminal — `WM_DROPFILES` → `App::on_drop_files` → gate
(modal / active session / body_rect) → `format_drop_payload` (whitespace-quote
+ optional WSL translation) → `send_as_paste` (shared with clipboard paste
via a refactor); `settings.toml` gained `[drag_drop] wsl_translate_paths`
(default false, opt-in for standard WSL2 users); no Enter auto-send.
v0.3.6 (2026-09-18): keyboard shortcuts — Alt+1..9 / Alt+←→ for terminal
navigation, Ctrl+Shift+←→ Alt+Tab-style MRU project cycle, Ctrl+Shift+T
opens a new ShellPickerModal (PS5/PS7/WSL), Ctrl+Shift+W/N/R/Delete for
CRUD. Adds `crates/noriba-gui/src/shortcut.rs` (pure Rust key→action
table), `Runner::route_key` refactor with cycling_project state,
`WM_SYSKEYDOWN`/`WM_KEYUP` wnd_proc arms, and `SC_KEYMENU` beep
suppression. `last_spawned_shell` persists via settings.toml.
v0.3.7 (2026-09-18): caret display improvements (multibyte character width
follow) — `Row::cursor_span_at` in `noriba-terminal` (pure Rust, handles
2-cell CJK / wide emoji, continuation cell defensive snap to leader cell,
boundary clamping) and `GridPainter::draw_cursor` in `noriba-render` (scales
Block and Underscore width to `span * cw`, inverts/re-stamps glyph with wide
glyph coverage, Bar maintains left edge).
v0.3.8 (P4 backlog) was skipped on 2026-09-18 per roadmap criteria as no
operational issues were reported.
v0.4.0 (2026-09-19): Terminal Settings modal — live configuration for font
family (incremental search filter, mouse wheel, scrollbar drag), font size
(stepper with clamps), cursor style (Block / Underscore / Bar), cursor blink,
11 color schemes (Campbell, Campbell PowerShell, One Half Dark/Light, Nord,
Dracula, Solarized Dark/Light, Monokai, noriba-dark/light) in a scrollable list
with 16-color ANSI palette and mini-terminal preview, and WSL drag-and-drop path
translation. Live appearance updates across all sessions without flickering,
persisted to `%APPDATA%\noriba\settings.toml`. Accessible via `Ctrl+,` shortcut
or sidebar header ⚙ gear button.
v0.4.1 (2026-09-19): Sidebar auto-expand active project on switch —
activating a project (via Sidebar click or `Ctrl+Shift+←/→` cycling) moves it
to the top of the tree and automatically expands its terminal list. Preserves
manual collapse on the active project and keeps other expanded projects open.
Separated hit target for SidebarProject (select & expand) vs SidebarProjectChevron
(toggle expansion without activating).
v0.4.2 (2026-09-19): Session crash recovery / notification UX —
PTY abnormal exit detection (exit code != 0 or unexpected disconnect) retains
terminal buffer and scrollback history intact. Adds red "DEAD" badge to PreviewCard
in the carousel (resolves UI Reset §8 Open Item #6). Displays persistent
bottom-right ToastNotification card overlay with [Reconnect], [Delete], and [✕]
CTAs. Reconnect spawns a fresh shell with original PtySpec (cwd/shell), appends
a `--- [Session Reconnected] ---` separator banner, and preserves history.
Delete immediately removes dead session without confirmation modal; Dismiss
hides toast while keeping dead state intact. Background crash alerts and up to
3 stacked toasts. Dead terminal keyboard input protection ignores keystrokes
to dead shells while preserving shortcut navigation.
v0.4.3 (2026-09-20): Terminal naming rules & cwd-to-name sync — event-driven
Last-Change-Wins arbitration between OSC 0/2 title and OSC 7 cwd. `display_dir_name`
in `noriba-gui/cwd_sync` extracts folder basename with Windows drive-root (`C:\`),
POSIX root (`/`), UNC share (`\\server\share` → `"share"`) and multibyte edge
cases handled. `sync_terminal_cwds` writes `spec.name = display_dir_name(&cwd)`
on cwd change. Event-driven consuming title notification `Terminal::take_title_update`
in `noriba-terminal` consumes OSC 0/2 titles once on arrival so identical titles can
be cleanly re-applied after directory changes. `is_fixed_prompt_title` gates
`App::sync_terminal_names` so shell fixed names do not clobber cwd-derived names.
Shell prompt hooks (`powershell_args` and `WSL_OSC7_INSTALLER`) synchronize window
title to the folder leaf on cwd change, keeping ConPTY's internal cache (`_lastTitle`)
aligned so subsequent custom titles are never dropped by ConPTY. `TerminalSpec::plant`
centralizes spawn-time cwd/name planting via `PtySpec.cwd → spec.cwd`;
`shell_display_name(&ShellChoice)` provides `PowerShell 5/7` / `WSL (Ubuntu)` etc.
as the exhaustive-match non-empty fallback. CloseTerminal modal fallback switched
from generic `"shell"` to shell-kind spelling. `TerminalSpec::display_name`
helper centralizes the "name > cwd basename > shell name" resolution rule across
all UI surfaces (Sidebar, PreviewCard, name_pill, ToastNotification).
`is_pathlike_title` heuristic (UTF-8 safe) suppresses shell-emitted `.exe` / `\` / `/`
titles at startup, and repairs legacy path-like persisted names on restore.
Full automated + review + 16-item manual QA all passed (`docs/archive/manual-qa/manual-qa-v0.4.3.md`).
v0.4.5 (2026-09-21): Codebase refactoring (long-file module splits) — six sequential
module splits with zero behavioral change and 100% public API compatibility:
`crates/noriba-terminal/src/terminal.rs` (4,377 lines) → `terminal/{mod,types,width,
ops,vt/{csi,osc},tests/*}`; `crates/noriba-gui/src/widget_tree/draw.rs` (2,039
lines) → `draw/{mod,helpers,sidebar,preview,main_terminal,project_header,toast,
modal,terminal_settings,tests}`; `crates/noriba-gui/src/state/modal.rs` (1,252
lines) → `modal/{mod,project_crud,confirm,shell_picker,tests}`;
`crates/noriba-gallery/src/viewer/modal_sections.rs` (1,171 lines) →
`modal_sections/{mod,project_crud,terminal_settings,confirm,shell_picker,tests}`;
`crates/noriba-gui/src/window.rs` (1,524 lines) → new `platform/` OS abstraction
layer (`platform/windows/{mod,wnd_proc,input,timer,geometry,tests}`) with
`window.rs` reduced to a ~30-line compatibility shim (`pub use platform::*`);
`crates/noriba-gui/src/app.rs` (3,678 lines) → `app/{mod,types,lifecycle,sync,
input/{keyboard,mouse,dnd},modal_ops,terminal_ops,render,tests/*}`. Every Win32
API call previously scattered across `app/**` is now encapsulated behind
`Window::{invalidate,post_wake_message,get_client_rect,cancel_ime_composition,
notify_ime_position,read_clipboard,write_clipboard,get_window_placement,
post_quit_message}` methods so `grep windows::Win32 crates/noriba-gui/src/app/`
returns zero hits. Final state (at v0.4.5): 0 files ≥ 1,000 lines — no longer true after the
macOS phases; see roadmap §5.3 for the files over the guideline and the split
planned at the start of v0.5.0-mac.5b —, all `pub use` paths
resolve unchanged, `cargo test --workspace` 1,124 passed / 0 failed (baseline
preserved), clippy `-D warnings` clean, fmt clean, and 8-item manual QA
(`docs/archive/manual-qa/manual-qa-v0.4.5.md`) all pass.
v0.4.4 (2026-09-21): Bell notification (Visual & Audio bell) — configurable `BellStyle`
(All / Audible / Visual / Off) persisted in `%APPDATA%\noriba\settings.toml`. Win32
`MessageBeep(MB_OK)` plays audible system alert; `MainTerminalContainer` renders 120ms
semi-transparent white overlay fade for visual bell in focused active terminal;
`FlashWindowEx(FLASHW_ALL | FLASHW_TIMERNOFG)` flashes the Windows taskbar button
when the window is unfocused or minimized, auto-clearing upon window activation.
Background bells register unread status in `AppState::unread_bells`, displaying an
amber `#F59E0B` bell icon (`IconName::Bell`, Material Symbols `\u{e7f4}`) on the Sidebar
row (with 20px middle-elision text margin reduction to prevent collision) and in the
PreviewCard header (coexisting cleanly with DEAD badge). Activating an inactive terminal
via mouse click, preview card, or `Alt+1..9`/`Alt+←/→` shortcuts, or closing it,
immediately clears the unread bell state. Terminal Settings modal integrates a 2-column
bottom layout (540×520 DIP size preserved) with Drag & Drop on the left and Bell
Notification selector on the right, supporting cyclic mouse clicks and keyboard arrow /
numeric `1..4` navigation. Full automated + 9-item manual QA (`docs/archive/manual-qa/manual-qa-v0.4.4.md`).
v0.4.6 (2026-09-22, WSL rcfile revision 2026-09-23): Shell integration
(OSC 133 FinalTerm shell integration / FTCS) — subtypes A/B/C/D/E parsed by
`noriba-terminal` emit `SessionStatus::{Unknown, Idle, Running, Finished}`
events. Shell hook scripts externalized to
`crates/noriba-gui/src/shell_integration/{powershell.ps1, bash-rcfile.sh,
zdotdir/.zshrc}` (since v0.5.0-mac.5a: `zdotdir/.zshenv` shim +
`noriba-integration.zsh`) and embedded via `include_str!`. PowerShell installs a
`prompt` override via `-Command`; WSL is launched as `wsl.exe --exec sh -c
'<wrapper>'` where the wrapper probes `$SHELL` / `getent passwd $USER` and
execs `bash --rcfile <hook>` or `zsh` with `ZDOTDIR=<hook>`, with a
one-line stderr warning + login-shell fallback for fish / nushell / dash.
The rcfile / zdotdir scripts are materialised under
`%LOCALAPPDATA%\noriba\wsl-hook\` on App startup by `write_wsl_hook_files`
(since v0.5.0-mac.5a: `<data_local_dir>/noriba/shell-integration/` on both
OSes, written by `shell_integration::install_hook_files` / `write_hook_files`)
(idempotent, bytes-equal skip; CRLF normalised to LF on write); their
Windows path is translated to `/mnt/<drive>/...` via `wsl_path_from_win`.
This replaces the initial post-spawn `SendBytes` installer flow so the
hook never enters the interactive prompt — no zsh / bash HISTFILE entry
and no readline echo. `ShellInit::SendBytes` is retained for future
non-WSL shells (SSH, cmd.exe). Each session keeps a `command_history:
VecDeque<CommandRecord>` capped at 100 entries (in-memory only, not
persisted); `CommandLine` text arrives via a side-channel OSC 133;E and is
consumed by the next `C` transition.
Notification pipeline adds `AppState::{unread_failures, completion_toasts}`
(up to 3 stacked, coexisting with the v0.4.2 crash toasts), firing when a
command's `duration >= 5s` AND the terminal is inactive or the window is
backgrounded; taskbar flash (`FlashWindowEx`) only fires when backgrounded.
UI additions: `Spinner` primitive, `IconName::Failed` (Material Symbols
`\u{eb84}`), and `TerminalBadges` compositing Sidebar badges right-to-left
(DEAD → Failed → Bell → Spinner); PreviewCard gets header badges plus a
Running/Finished body overlay strip; MainTerminal header gets a status label.
A 1s tick invalidates the view to keep the Running elapsed-second counter
live. Settings: `SettingsState.shell_integration.enabled` (default true) and
`SettingsState.notification.long_command_threshold_secs` (default 5); CLI
`--no-shell-integration` AND-composes with the settings value. Full
automated + review + 28-item manual QA (12 functional + 3 performance vs.
v0.4.5 baseline + 12 WSL rcfile flow + 1 toast dismiss UX,
`docs/archive/manual-qa/manual-qa-v0.4.6.md`) plus 3 performance threshold tests (parser
<5ms/1000 events after 2026-09-23 threshold loosening, sync <5ms/100
sessions, ring buffer bounded). `cargo test --workspace` 1239 passed / 0
failed in both debug and release, clippy `-D warnings` clean, fmt clean.
LF line endings for embedded shell scripts are enforced by
`.gitattributes` so a `core.autocrlf=true` checkout cannot corrupt them.
Toast card body click dispatches `WidgetAction::ToastCardClick { tid,
kind }` which both activates the referenced terminal and removes only
that toast from its stack; other activation paths (sidebar row, preview
card, `Alt+N`) still leave toasts in place so crash cards' Reconnect /
Delete affordances remain reachable after peeking (2026-09-23 UX
revision).
v0.4.7 (2026-09-23): Power & battery optimization — `AppState.window_state
{ focused, minimized, power_source }` cached from Win32 events (`WM_ACTIVATE`
/ `WM_SIZE` SIZE_MINIMIZED/RESTORED / `WM_POWERBROADCAST`
PBT_APMPOWERSTATUSCHANGE). Cursor blink thread is now parked via a
`BLINK_TICK_WAKE` condvar (mirror of the existing `ANIM_TICK_WAKE`
pattern), driven by a 5-condition composite predicate `cursor_blinking &&
focused && !minimized && modal_stack.is_empty() &&
active_terminal.is_some()` — refreshed at push_modal / pop_modal /
spawn_terminal / close_terminal / commit_terminal_settings sites. `App::render`
split into Phase A (state updates — pump / reap / sync_terminal_names /
sync_terminal_cwds / sync_shell_integration_events / sync_bell_events —
always runs, so OSC 133 completion toasts / crash toasts / taskbar flashes /
dead session reaping survive minimize) and Phase B (widget tree + GPU),
separated by Gate 1 which returns `Ok(())` when `window_state.minimized` is
true — GPU Present is fully skipped while iconified. `Window::invalidate_body_rect(rect_dip,
dpi)` + `Window::get_update_rect(dpi)` + D2D
`PushAxisAlignedClip`/`PopAxisAlignedClip` bracket around `walk_and_draw`
scope cursor-blink invalidations to the MainTerminal `body_rect`; the pop
is unconditional even on `walk_and_draw` error paths to avoid a leaked
Push corrupting the next `BeginDraw`. `App::spinner_tick_interval_ms()`
throttles the v0.4.6 spinner tick from 66ms to 500ms only when
`!focused && power_source == Battery &&
settings.power.battery_defer_background_ticks` (default true) — `PowerSource::Unknown`
falls through to 66ms as the safe default so RDP / Server SKUs stay at
v0.4.6 baseline. `CursorStyle::Block` renders as a 1-DIP hollow rectangle
via `hollow_cursor_inset_rect` when the window is unfocused (Windows
Terminal / iTerm2 idiom); `Underscore` and `Bar` styles are unchanged.
`crates/noriba-gui/Cargo.toml` gained one `"Win32_System_Power"` feature
flag (windows-rs 0.62.2 feature-gates the Power module); `windows =
"=0.62.2"` pin, `noriba-config`, and `noriba-terminal` are all
untouched. `RenderSurface::present_count` `AtomicU64` counter added for
test observation (increments only after successful DXGI Present). New
tests: 8 AppState-level predicate/idempotency/spinner-matrix in
`tests/window_state.rs`, 5 DIP→physical geometry in
`tests/invalidate_rect_math.rs`, 4 render Phase A/B integration in
`tests/render_gate.rs`, 3 hollow-cursor inset geometry in
`grid_painter.rs`, 3 transition tests appended for
Empty/spawn/close/modal, 1 Runner-smoke, 1 blink-park thread smoke, 1
power-source-variant smoke, 5 PowerSettings serde tests. opus final
whole-branch review = Ready to merge (Critical 0 / Important 0 / 6
Minor "leave or tidy at will"); 15-item manual QA (12 functional + 3
measurement) in `docs/archive/manual-qa/manual-qa-v0.4.7.md`.
2026-09-24 post-QA hotfix: QA-6 exposed a gap in Phase A's "always runs
even while minimized" promise — `wnd_proc`'s `WM_NORIBA_WAKE` arm was
calling `InvalidateRect(hwnd, NULL, FALSE)`, but a minimized window's
client area is 0×0, so the resulting update region is empty and Windows
never dispatches `WM_PAINT`. That silently stranded OSC 133 completion
toasts / taskbar flashes / crash reaps until the user restored the
window. The `WM_NORIBA_WAKE` arm now branches on `IsIconic(hwnd)`: iconic
dispatches `DispatchOp::Paint` directly (Gate 1 still skips Phase B, so
GPU work is unchanged), non-iconic keeps the existing `InvalidateRect →
WM_PAINT` path. A new integration test
(`tests/render_gate.rs::render_minimized_processes_completion_event_and_fires_taskbar_flash`)
verifies the wake→flash path under minimize. QA-6's test command was
also corrected from `sleep 3; exit 1` (below the 5s threshold, and
`exit 1` kills the shell so no OSC 133 D fires — only the v0.4.2 crash
toast surfaces, which by design does not flash) to
`Start-Sleep 6; echo done` / `sleep 6 && echo done` (shell alive,
duration crosses threshold). Design addendum in
`docs/superpowers/specs/2026-09-23-noriba-v0.4.7-power-optimization-design.md`
§9.2.
v0.4.8 (2026-09-24): Crash diagnostics — panic hook / SEH filter 共通の
`CrashWriter` が `%APPDATA%\noriba\crash-reports\` に構造化 JSON レポート
(`crash-{ISO8601}.json`) + Windows minidump (`crash-{ISO8601}.dmp`) を
自動保存 (in-process best-effort, `MiniDumpWithDataSegs |
MiniDumpWithHandleData | MiniDumpWithThreadInfo`)。`std::sync::Once`
(CRASH_ONCE) を panic hook と SEH filter で共有し 1 crash → 1 report を
保証、`SetUnhandledExceptionFilter` は `EXCEPTION_EXECUTE_HANDLER` を
返して WER にフォールバックさせない。two-phase config swap:
`crash::install_panic_hook_early()` を tracing init 直後に打って
`CrashConfig::early_default()` (privacy-safe defaults) で早期 panic も
拾い、settings.toml load 完了後に `crash::apply_settings()` が
`std::sync::LazyLock<RwLock<CrashConfig>>` を差し替える。SEH filter は
`apply_settings` 後にインストール、`--panic-test` / `--seh-test` は
`App::new` 完了後に発火して state_hook と真の CrashConfig 両方が effect。
`ActionEvent`/`ActionKind` 100 件リングバッファ + `Session.output_tail`
50 行 VecDeque は **opt-in デフォルト無効** (`[crash_diagnostics]
include_action_history = false` / `include_pty_output = false`、OSS
公開想定の privacy first)、有効時のみ `AppSharedState` (impl
`StateSnapshotSource`) が `Arc<Weak<dyn ...>>` 経由で crash writer から
参照される (App の Send 制約は汚さない)。`ActionKind::KeyDown { vk }`
は仮想キーコードのみ (Unicode scalar は絶対に含めない)、5 wire points
(dispatch / route_key / mouse_click / push_pop_modal /
set_active_terminal・project) は AtomicBool fast-path で opt-in 無効時
Mutex ロックせず 1 atomic load で返る。`ToastItem` は struct → enum
化 (`SessionCrash` + `StartupCrash` variants、v0.4.2 wire-up 完全継承)、
起動時に `%APPDATA%\noriba\last_launch.txt` timestamp diff で前回起動
以降のクラッシュを検出して v0.4.2 toast パイプライン (最大 3 件枠共有)
に `StartupCrash` variant として push、CTA `[Open reports folder]` は
`ShellExecuteW` で Explorer 起動 + toast retain-based dismiss。CLI 拡張
`noriba --crash-reports` で最新 20 件リスト、`--crash-reports --detail
<name>` で JSON pretty print (GUI 未起動、`--help`/`--version` と同じ
stdout パターン)。retention 20 件 (JSON + dmp ペア単位で pure fn
`compute_rotation` が newest-first split)。RtlGetVersion / GlobalMemoryStatusEx
/ K32GetProcessMemoryInfo / DXGI adapter / EnumDisplayMonitors + LPARAM-based
callback / GetDpiForSystem による `SystemEnv` 収集 (無条件、privacy 懸念
少ない OS/GPU/Memory/DPI 情報のみ)、`build.rs` で `RUSTC_VERSION` を
`option_env!` 埋め込み。windows-rs 0.62.2 API 対応: `HANDLE(*mut c_void)`,
`Option<*const T>` on MiniDumpWriteDump, `LPTOP_LEVEL_EXCEPTION_FILTER`
takes `*const EXCEPTION_POINTERS`, `EXCEPTION_EXECUTE_HANDLER: i32 = 1`
(no cast)、追加 features `Win32_System_Diagnostics_Debug` /
`Win32_System_ProcessStatus` / `Win32_System_Kernel` /
`Win32_Storage_FileSystem` / `Win32_UI_Shell` / `Win32_System_SystemInformation`
/ `Win32_Graphics_Dxgi` / `Wdk_System_SystemServices`。`WidgetId` /
`WidgetAction` から `#[derive(Copy)]` 除去 (String/PathBuf 追加のため)、
`WidgetHitReport` / `HitEntry` も cascade、15+ 箇所 `.clone()` 挿入。
新規 crate 依存追加なし (`chrono` / `dirs` 禁止 — Howard Hinnant
`civil_from_days` で自前 ISO8601 formatter 実装、`noriba_config::paths::config_dir()`
再利用)。`cargo test --workspace` 1349 passed / 0 failed / 4 ignored
(baseline 1239 + 110 新規)、clippy `-D warnings` clean、fmt clean、
final code review (opus whole-branch) all findings addressed
(I1: `--panic-test`/`--seh-test` を `App::new` 後に移動 / I2:
`AppSharedState::snapshot` poison-tolerant lock / M1: doc/code
disagreement / M2: 失敗時空 .dmp 削除)、10 項目 manual QA all pass
(`docs/archive/manual-qa/manual-qa-v0.4.8.md`)。2026-09-24 post-QA hotfix: QA-2
(`--seh-test`) NG を検出、root cause は `*(std::ptr::null_mut::<u32>()) = 42;`
が Rust release build で UB として LLVM optimizer に eliminate されて
いたこと。fix: `std::ptr::write_volatile(std::ptr::null_mut::<u32>(),
42u32)` に置換 (compiler intrinsic → optimizer が絶対削除不可 → 確実に
AV 発火 → SEH filter catch)。
v0.4.9 (2026-09-25): Windows GUI subsystem 化 (別コンソールウィンドウ抑止)
— `crate install` した `noriba.exe` を Explorer / PowerShell から起動した際に
別コンソールがおまけで開く問題を解消。`crates/noriba-gui/src/main.rs` 先頭に
`#![windows_subsystem = "windows"]` を追加し Rust バイナリの PE Subsystem を
`IMAGE_SUBSYSTEM_WINDOWS_GUI` (2) に切替、`main()` 冒頭 (tracing init 直後) で
`AttachConsole(ATTACH_PARENT_PROCESS)` を呼び出して PowerShell / CMD 起動時の
CLI 3 モード (`--help` / `--version` / `--crash-reports [--detail]`) の
stdout / stderr を親コンソールに担保 (Pattern B; `AllocConsole` フォールバック
は意図的に非採用)。`Cargo.toml` に `Win32_System_Console` feature 追加、
`windows =0.62.2` pin 維持。Code review Critical fix: CLI branch の
`print!`/`println!`/`eprintln!` を `write!`/`writeln!(std::io::stdout()/stderr(),
...).ok()` パターン (main.rs 3 + crash/cli.rs 6 = 9 sites) に置換 —
Explorer 経由 shortcut (`noriba.exe --help`) や `noriba.exe` への file
drag-drop で AttachConsole 失敗 → NULL stdio → Rust std `_print` panic の
regression を回避。`AttachConsole` の Err は `tracing::debug!` 経由で
`RUST_LOG=debug` / `NORIBA_TRACE_LOG` から診断可能。`NORIBA_TRACE_LOG`
file fallback は subsystem 非依存で継続動作。Roadmap §5.3 に follow-up 2 件
追加 (Finding 4: XTVERSION 応答が noriba-terminal の crate version 0.0.1
のまま / Finding 8: `SetConsoleOutputCP(CP_UTF8)` 未設定で pipe redirect
時 CJK garble、いずれも pre-existing で v0.4.9 スコープ外)。実装本体 15 行
+ Cargo.toml 2 行の極小 diff、`cargo test --workspace` 1349 passed / 0
failed / 4 ignored (v0.4.8 baseline 完全維持)、clippy `-D warnings` clean、
fmt clean、release build clean、opus final review all findings addressed、
16 項目 manual QA (14 機能 + 2 regression coverage QA-10b Windows shortcut
`--help` panic 抑止 / QA-10c Explorer drag-drop-file panic 抑止) all pass
(`docs/archive/manual-qa/manual-qa-v0.4.9.md`)。2026-09-25 洋一郎さん指示により既存 v0.4.9
(ターミナル追加ボタン統合) は v0.4.10 へ後倒し。
v0.4.10 (2026-09-25): キーボードショートカット体系の再設計 (mnemonic 統一)
— v0.3.6 で確立した shortcut inventory (Alt 群 5 + Ctrl+Shift 群 7 + Ctrl
単独群 1) の修飾キー使い分けが機能カテゴリと弱くしか対応していなかった問題を
解消。**全 shortcut を `Ctrl+Shift+X` 修飾に集約** する統一原則を確立、2 大例外
(`Ctrl+,` = Settings [VS Code 慣習尊重] / `Shift+PgUp/PgDn` = Scroll [terminal
universal 慣習尊重]) は doc 明記で維持。空間 mnemonic (横 `←→` = terminal
前後 / 縦 `↑↓` = project MRU cycle) で 4 方向を意味のある軸に対応、Delete key
正規化 (`Ctrl+Shift+Delete` → `Ctrl+Shift+D`) で project 群 letter 三位一体
N/R/D の対称性向上。実装は `crates/noriba-gui/src/shortcut.rs::key_to_shortcut()`
の pattern match 書換のみで Alt-only case block 完全削除 + Ctrl+Shift case を
数字 `1..9` / arrow `↑↓` / letter `D` で拡張、`main.rs` inline handling
(`Ctrl+Shift+V/C` / `Shift+PgUp/PgDn`) は不変、`ShortcutAction` enum shape も
不変で他クレート波及なし。**副次効果として Alt 修飾を PTY に完全開放**、bash /
zsh / PSReadLine の readline / Emacs バインド (`Alt+B` backward-word / `Alt+F`
forward-word / `Alt+D` kill-word / `Alt+.` yank-last-arg / `Alt+Backspace`
backward-kill-word / `Alt+U`/`L` case 変換 / `Alt+T` transpose-words 等) が
使えるようになる (v0.3.6 では noriba 側で吸収されていた)。macOS 対応
(v0.5.0-mac.4) 時の Cmd 主体 shortcut mirror hook として Ctrl+Shift+X →
Cmd+X の 1:1 対応が明確化 (shortcut.rs は元々 pure Rust で cfg-independent)。
`cargo test --workspace` 1357 passed / 0 failed / 4 ignored (v0.4.9 baseline
1349 + 8 net = shortcut.rs 新規/更新テスト 6 新規 + Task 2 -4削除+5regression +
Task 3 +2 + Task 7 -1stale test)、clippy `-D warnings` clean、fmt clean、
release build clean、opus final whole-branch review all findings addressed
(Critical 0 / Important 0 / Minor 3 all fixed in commit `23fa65d`: module doc
v0.3.6→v0.4.10 note + enum banner "Alt-modified"→"Ctrl+Shift-modified" + 冗長
test `ctrl_shift_arrows_no_longer_cycle_project` 削除)、Task 3 の fix round 1
は plan defect (integration tests `crates/noriba-gui/tests/shortcut_integration.rs`
が旧 Alt bindings を hardcode) の controller-side ruling による修復、20 項目
manual QA (8 categories: 新 mapping / 既存 Ctrl+Shift non-regression / 2 大例外
non-regression / bash+zsh+PS7 Alt PTY passthrough / 旧 shortcut 廃止確認 / Modal
focus trap non-regression / IME 変換中干渉なし / doc 反映確認) all pass
(`docs/archive/manual-qa/manual-qa-v0.4.10.md`)。SDD (subagent-driven-development) skill 経由で
3 tasks + 1 fix round + 1 final-review fix wave、洋一郎さんの ruling 3 件
(Task 3 plan defect / Task 6 cargo install skip / Task 7 fix-pre-merge) を
progress ledger に記録して 3-Gate all green で merge 済み。
v0.4.11 (2026-09-26): ターミナル追加ボタンの統合 (3 pill → 単一 "+" ボタン + ShellPickerModal 起動)
— ProjectHeaderBar 右端に並んでいた個別シェル起動 pill ボタン（PS 5 / PS 7 / WSL）を撤去し、
単一の `+` ボタン（36×36 `IconButtonVariant::Filled` スタイル: soft teal チップ背景に teal の
Material Symbols `add` アイコン、`label: "New Terminal (Ctrl+Shift+T)"` 付与）に集約。
クリックまたはキーボードショートカット `Ctrl+Shift+T` のどちらからでも共通の `ShellPickerModal` を
起動してシェルを選択・起動する統一シェル起動 UX を導入。右端の専有幅が大幅に削減（約 176px ➔ 52px）
され、長いプロジェクト名の可読領域が拡大。内部的にはプラットフォーム別シェル一覧抽象化 Provider
(`available_picker_shells`) を導入し、将来の macOS 対応 (`v0.5.0-mac.1` / `mac.4`) 時の shell
リスト分岐 hook を準備。`ModalFormView::ShellPicker` のボタン生成を動的 `Vec<ButtonView>` に
リファクタし、non-Windows 環境での fallback を担保。手動 QA 中に洋一郎さんの「目立たせたい」という
フィードバックを反映して `Ghost` から `Filled` スタイルへ昇格し、サイドバーの「+ New Project」ボタンと
呼応するプライマリアフォーダンスを確立。`cargo test --workspace` 1357 passed / 0 failed / 4 ignored、
clippy `-D warnings` clean、fmt clean、release build clean、全 11 項目 manual QA all pass
(`docs/archive/manual-qa/manual-qa-v0.4.11.md`)。
v0.4.12 (2026-09-26): crash writer self-dump deadlock fix — the
`crates/noriba-gui/tests/crash_writer.rs` binary hung intermittently (v0.4.8
origin; 3/8 isolated runs on main). Root cause: DbgHelp is single-threaded
(MSDN requires callers to synchronize), but parallel test threads called
`MiniDumpWriteDump` concurrently (parallel 4/12 hung vs `--test-threads=1`
0/12; serializing only the dump call → 0/20). Fix: process-wide
`static DBGHELP_LOCK: Mutex<()>` (poison-tolerant) in `crash/minidump.rs`.
Regression test `tests/minidump_concurrency.rs` (8 threads × 5 dumps, 60s
deadline) lives in its own test binary on purpose: an in-process self-dump
suspends every other thread, and next to the ~380 lib unit tests it can
deadlock on locks those threads hold (loader / heap lock). That residual
risk is inherent to in-process dumping; out-of-process dumping is in
roadmap Backlog §5.3. `cargo test --workspace` 1387 passed / 0 failed / 4
ignored.
v0.4.13 (2026-09-29): mouse selection survives shell output — reported
from daily use: while a command was printing, a selection vanished almost
at once and could not be copied. Root cause: `Terminal::feed` set
`selection = None` on every non-empty PTY chunk (so a mid-drag chunk also
killed the drag, since `update_selection` no-ops without a selection).
Fix (OS-neutral, noriba-terminal): `feed` no longer clears;
`extend_buffer_by_one` decrements the selection rows with each front
eviction (`shift_selection_up`) and drops the selection once an endpoint
row is evicted; leaving the alternate screen (`?1049l`) now clears
explicitly (it had relied on feed's clear), as does ED 2/3 when the
selection touches the live screen (scrollback-only selections survive).
Because output used to dismiss the selection as a side effect, noriba-gui
now dismisses it on user input instead: `Session::prepare_for_typing`
(scroll_to_live + clear_selection) in `handle_key` / `commit_composition`,
`clear_selection` in `send_as_paste` (paste + D&D) and when a mouse
press / wheel is forwarded to a mouse-tracking app. Copy
(`Ctrl+Shift+C`), `Shift+PgUp/PgDn` and modifier-only keys keep it.
Invariant to preserve: any code that restructures a screen buffer (row
insert / remove / replace) must shift or clear `Terminal::selection`,
since it stores absolute buffer rows. Partial-overwrite invalidation
(alacritty-style) is out of scope (roadmap §3.23). `cargo test
--workspace` 1505 passed / 0 failed / 5 ignored, clippy / fmt /
check-mac clean, 17-item manual QA all pass (`docs/archive/manual-qa/manual-qa-v0.4.13.md`).
v0.4.14 (2026-09-30): VT scroll regions. Trigger: mac.5a QA showed vim / less /
htop / tmux do not scroll over macOS's raw PTY (Windows hid it because ConPTY
re-renders the screen). `noriba-terminal` now implements DECSTBM (a `bottom`
past the screen is clamped), IND / NEL / RI, VT / FF as LF, SU / SD,
margin-aware CUU / CUD / CNL / CPL, DECOM (`?6`), IL / DL, ICH / DCH (wide-glyph
split repair), REP, DECAWM (`?7`) and DECSC / DECRC (`ESC 7/8`, `CSI s/u`).
Model: a whole-screen region goes through `extend_buffer_by_one` / scrollback
as before; a partial region rotates rows inside the live screen and never
touches scrollback. The just-wrote-the-last-column state is now the explicit
`Screen::pending_wrap`, which fixed an EL 1 / ED 1 index panic at the last
column; it survives a reflowing resize (cursor mapped as `cursor_col +
pending_wrap`). DECSC stores its row live-viewport-relative per screen (plus
charset / DECOM / pending wrap), whereas `?1049` keeps its absolute row and
restores only row / col / SGR. New modules `terminal/{print,scroll,edit,decsc}.rs`
(`print.rs` holds a ground-state ASCII fast path in `feed`; benchmark
`tests/print_throughput.rs`, `#[ignore]`, 195 -> 187 ms, budget +15%);
`terminal/mod.rs` shrank to 722 lines. A deterministic random invariant test
(`terminal/tests/invariants.rs`, 24 seeds x 2,000 steps) also found and fixed
3 older bugs (`Screen::clear` on an alt screen after a viewport shrink, a stale
`?1049l` cursor after a resize, a CUF u16 overflow). The macOS login shell now
sets `TERM=xterm-256color` (children used to inherit the launcher's TERM).
Golden replay tests: `crates/noriba-terminal/tests/vt_golden.rs` with
`tests/fixtures/vt/{vim_scroll,vim_scroll_back,vim_split,less_scroll,tmux_split}`
recorded by `cargo run -p noriba-pty --example vt_record` (unix); expectations
are hand-derived from the input file and cross-checked against tmux 3.7c, and 4
of 5 fail on pre-fix main. Invariants to preserve: `cursor_col < cols` always
holds (the last-column state is `Screen::pending_wrap`), and every row move
inside the live screen goes through `scroll_up` / `scroll_down` /
`insert_lines` / `delete_lines`, which keep `rotate_selection`, the `wrapped`
chain (including the row just below the bottom margin) and `last_leader`
consistent. Blank cells from the new operations are `Cell::default()`: BCE is
deferred to roadmap Backlog §5.3 (colorscheme backgrounds show stripes after
erases), as is RIS (the DECSC part of the old DECSC/DECRC/RIS item is done).
`NORIBA_REQUIRE_METAL=1 cargo test --workspace` on macOS 1773 passed / 0 failed
/ 1 ignored (baseline 1655), fmt / clippy / check-win / check-mac clean;
whole-branch review "With fixes" (Critical 0 / Important 3 / Minor 6) -> one
fix wave -> re-review all addressed. The Windows host `cargo test --workspace`
and clippy `-D warnings` pass and the pixel snapshot is 0-diff; 26-item manual QA
(macOS M-1..M-18, Windows W-1..W-8) all pass (`docs/archive/manual-qa/manual-qa-v0.4.14.md`).
v0.4.15 (2026-09-30): mouse-only copy / paste, OS-neutral. New `[clipboard]`
settings section (`noriba_config::settings::ClipboardSettings { copy_on_select,
right_click_paste }`, both default true, `#[serde(default)]`, no schema bump;
`App::clipboard_settings` / `set_clipboard_settings`, carried through
`mark_settings_dirty`). Copy on select: releasing the left button after a
local drag / double-click (word) / triple-click (line) selection calls
`App::copy_selection_to_clipboard` (`mouse_clipboard::should_copy_on_release`,
hooked in `InputRouter::on_mouse_up` after the `Pty` early return, keyed on the
router's `dragging`); a bare click has no effective selection and leaves the
clipboard alone; a failed write is logged at debug. Right-click paste: a right
press on `MainTerminalBody` pastes via `App::paste_clipboard`, is forwarded to a
mouse-tracking app as SGR button 2 (press / motion / release), and Shift+right
pastes locally even in a mouse app (`mouse_clipboard::right_press_action`,
`App::handle_right_press`). Platform wiring only translates: Windows
`WM_RBUTTONDOWN/UP` (left and right share one mouse capture, released by
`should_release_capture` only when no button is still held; no
`WM_CONTEXTMENU`), macOS `rightMouseDown:` / `rightMouseDragged:` /
`rightMouseUp:` (no context menu) through `PendingInput::MouseDown/MouseUp {
button, .. }`. Terminal Settings modal grew to 540×580 DIP with a Clipboard row
(heading `rect.y + 446`, toggles `Copy on Select` / `Right-Click Paste` at
`rect.y + 466`, tab order Bell → CopyOnSelect → RightClickPaste → Cancel;
`Modal::with_clipboard` seeds it from the stored values, `confirm_terminal_settings`
reads `clipboard_to_commit()` before the modal closes; toggles drawn by
`draw_setting_button`). Invariants to preserve: a non-left button is handled
only on `MainTerminalBody` and only while no left gesture (selection /
splitter / scrollbar drag) is active — otherwise it is dropped and its
`pressed_route` slot reset — and a non-left release is routed before the
splitter / scrollbar end-drag code so it never ends a left drag; motion is
reported to the PTY only for buttons whose `pressed_route` is `Pty`
(`pty_pressed_buttons`); `App::new_test_app()` has both clipboard features OFF
and Windows tests never touch the real clipboard (clipboard-content tests are
`cfg(target_os = "macos")`, whose `Window::headless` keeps an in-memory
clipboard). Mouse button state is not equally reliable across OSes: Windows
gives event-time button bits in the message `wParam`, whereas macOS
`dispatch_mouse_move` reads the live `NSEvent::pressedMouseButtons()`, so a late
`mouseDragged:` can report the left button already up — never clear drag state
on a mouse move (a self-heal that did so was dropped in the final fix wave
because it skipped copy on select). Known gaps in roadmap §5.3: a left click on
an action-less structural widget still reaches a mouse app via the router
fallback (v0.3), the Clipboard row overlaps the footer in windows shorter than
~562 DIP, and a lost left release blocks right clicks until the next left
press. Windows host `cargo test --workspace` 1,886 passed / 0 failed / 6
ignored, fmt / clippy / check-mac clean, Mac automated gate pass; task reviews
all approved, whole-branch review "With fixes" (Critical 0 / Important 0 /
Minor 9) -> one fix wave -> re-review; 35-item manual QA (macOS M-1..M-17,
Windows W-1..W-18) all pass (`docs/archive/manual-qa/manual-qa-v0.4.15.md`).
v0.4.16 (2026-10-01): QA automation foundation - the hand-written
`docs/archive/manual-qa/manual-qa-*.md` checklists are replaced by per-area manifests
(`docs/qa/<area>.toml`: `[[item]]` with `id`, `introduced`, `os`, `kind` =
`auto` / `manual` / `measure`; an `auto` item links to tests by reference such
as `noriba-gui[test:drop_accept]::name` or `xtask[lib]::mod::tests::name`,
with `tests_windows` / `tests_macos` overrides and `gate:<name>` references; a
`manual` item needs a `reason`, a `recheck` policy of `always` (at most 5 per
OS) / `when-touched` (shown only when the diff matches its `paths`) / `never`,
and optionally `automate_in = "v0.4.17"` / `"v0.4.18"`), and by the dev-only
`xtask` crate (`cargo xtask qa ...`, alias in `.cargo/config.toml` with its
own `--target-dir target/xtask` so `cargo test --workspace` can rebuild
target/debug while the runner is alive). `qa lint` validates the manifests
(unknown fields, duplicate ids, `always` cap). `qa run` executes the gates
(lint, build, test, doctest, link, clippy, fmt, check-cross, pixel-gui,
pixel-gallery) on the host OS: test binaries are run directly and a whole
child process tree is killed on timeout (Windows job object / unix process
group, so a leftover grandchild cannot hang the run), per-test results are
collected from libtest's `--logfile` (`ok` / `failed` / `ignored` per test
name, Task 11b) so interleaved output cannot lose a result, and the link gate
fails on a BROKEN LINK (a referenced test that does not exist) or an IGNORED
MISMATCH. It writes `target/qa/<run>/{report.md,results.json}`; `--record <ver>`
refuses to start on a dirty tree (exit 2, before any gate) and stores
`docs/qa/results/<ver>-<os>.json` with the commit and dirty flag snapshotted at
the START of the run (a HEAD change or an edit during the run sets `dirty: true`
with a report note; a git failure at the end keeps the start snapshot).
`qa merge <ver>` combines the two OS records (results-only commits between
them count as the same code) into `docs/qa/results/<ver>-manual.md`, a
checklist that keeps ticks and NG memos across re-merges, and `qa status <ver>`
exits 0 only when every selected manual line is ticked. Pixel baselines live
OUT of the repo at `<data_local_dir>/noriba-qa/baselines/<os>/{gui,gallery}/`
(`qa bless` rewrites them and records the commit in `baseline.json`; a missing
baseline is `NOT BLESSED`, a warning). The 3-gate definition changes: Gate 1
(automated) = `qa run --record` exits 0 on both OSes, Gate 2 = review as
before, Gate 3 (QA) = `qa status <ver>` exits 0. The migration (Tasks 10-14M)
classified all 242 manual items of v0.4.13 - mac.5b in
`docs/qa/migration-ledger.md` and turned them into 178 manifest items: 123
`auto`, 54 `manual`, 1 `measure`; manual item count Before 242 -> After 55
(22.7 %, target <= 50 %); checklist lines per OS After: Windows 21, macOS 42
(5 / 21 of them scheduled for v0.4.17 / v0.4.18). Product-code changes are
limited to `#[doc(hidden)]` test seams: the Windows test window
(`Window::create_test`) now has an in-memory clipboard and records its
invalidations (`test_invalidation_counts`, `test_quit_requests`),
`anim_tick_is_awake`, and un-gated OS-neutral tests (`window_state.rs`,
`bell_flash_render.rs`) now run on both OSes. Task 14M added the macOS side
(new macOS tests, recorded VT golden fixtures for vim page / vsplit and htop,
a Metal cursor geometry twin, `RENDER-015` / `PERSIST-005` / `SESS-007` and the
manual `SHELL-020` / `NOTIF-008` / `CRASH-013` splits). Hermetic-test rule (a
v0.4.16 incident polluted the user's real PowerShell history): any test that
starts a real shell must use PowerShell `-NoProfile` with `Set-PSReadLineOption
-HistorySaveStyle SaveNothing`, a temp `HOME` / `ZDOTDIR` for zsh / bash, and
never read or write the real `%APPDATA%` / `%LOCALAPPDATA%` / `~/Library`
paths (QAT-004 checks the mtimes, including the Windows PSReadLine history, by
hand). Whole-branch review "With fixes" (Critical 0 / Important 4: over-claimed
VT-006 / RENDER-002 / PERSIST-005 narrowed with new manual rows VT-013 /
RENDER-016; `qa run` now snapshots HEAD + dirty at start and refuses a dirty
`--record`; QAT-004 covers Windows and test files; the PowerShell guard asserts
the `-Command` payload) → one fix wave → re-review clean. Final records at
`1e26ce2` / `7d0fd9d` (results-only diff): Windows 11/11 gates, `cargo test
--workspace` 2,075 passed / 0 failed / 6 ignored (v0.4.15 baseline 1,886, equal
to the runner's totals, QAT-009); macOS 2,052 / 0 / 1 (pixel gates skipped by
design until v0.4.18); `qa status v0.4.16` exit 0 with every manual line (11
Windows, the macOS set) ticked OK.
v0.4.17 (2026-10-01): Windows OS event synthesis (QA-2) - the Windows
`os-event` manual QA is turned into in-process tests that drive the REAL
`wnd_proc` with `SendMessageW` / `PostMessageW`. `Window::create_test_with_real_proc`
(hidden) and `create_test_with_real_proc_shown` (shown without activation, used
where an update region is needed; every real-proc test window is a no-activate
tool window, so a minimized one never gets a taskbar button) register the production window class and
proc; `test_synth::install_handler_for_test` returns a `HandlerHarness`
(drop order: unregister the handler, drop it, then `DestroyWindow`; the handler
slot is thread-local so one harness per thread is asserted), with
`RecordingHandler` / `RecordedOp` to observe what `wnd_proc` dispatches,
`KeyState` to fake `GetKeyState`, `make_lparam`, `pump()` for messages
DefWindowProc posts, and `FakeImeReader`. IMM32 is now read through the
`ImeReader` trait (`override_ime_reader_for_test`), the only edit inside the
`wnd_proc` arms. `Runner` and the restore geometry (`resolve_restore` /
`restore_placement` / `apply_restore_placement`) moved from `main_windows.rs`
into the lib so tests drive the real Runner; further seams, all `#[doc(hidden)]`
and inert unless a test turns them on: `Window::test_opened_folders` (Explorer
opens are recorded, not executed), `crash::panic_hook::set_panic_dialog_presenter_for_test`
(the panic dialog is pinned in a child process that is the test binary itself),
`App::new_test_app_on`, `App::test_widget_rect_px` (plus the plain `pub`,
not hidden, read-only helper `HitTestMap::rect_of`).
Spike results (spec §9): `SetCapture` works on hidden windows;
`SW_SHOWMINNOACTIVE` / `SW_SHOWNOACTIVATE` / `SetWindowPlacement` keep the
foreground; hidden windows also kept an update region, but update-region tests
use the shown no-activate window. A synthesized `WM_SYSKEYDOWN(VK_F4)` never
reaches `WM_CLOSE` in-process, so the automated close tests send
`WM_SYSCOMMAND(SC_CLOSE)` (the title-bar X / system menu path) and the real
Alt+F4 keystroke stays manual (WEV-012). QA manifests: CLIP-029 / NOTIF-007 /
WIN-010 / CRASH-002 / CRASH-012 promoted to `auto`; new manual CRASH-014 (real
Explorer) and CRASH-015 (real MessageBox); new `docs/qa/windows-events.toml`
with WEV-001..011 `auto` and WEV-012 `manual`; WIN-011 `manual` (real relaunch restore); Windows os-event manual rows 5 ->
0 (plus 4 `when-touched`: CRASH-014 / CRASH-015 / WEV-012 / WIN-011). Product behaviour is unchanged and the Windows pixel
snapshot stays 0-diff. `cargo test --workspace` on Windows 2,142 passed / 0
failed / 6 ignored (v0.4.16 baseline 2,075), fmt / clippy / check-mac clean.
Whole-branch review "With fixes" (Critical 0 / Important 4: three over-claiming
QA titles narrowed - WEV-002 / WIN-010 (+ manual WIN-011) / CRASH-012 - and the
real-proc test windows made tool windows so minimize tests never put a button on
the real taskbar) -> one fix wave -> re-review clean. Final records: Windows
`87f69c7` 11/11 gates, 2,142 / 0 / 6; macOS `156c01c` (results-only diff) 9/9
gates with pixel skipped by design, 2,052 / 0 / 1; `qa status v0.4.17` exit 0
with all 17 manual lines (11 Windows, 6 macOS) OK.

v0.4.18 (2026-10-02): macOS OS event synthesis (QA-3) - the macOS `os-event`
manual QA is turned into in-process tests that drive the REAL `NSApplication` /
`NSWindow` / `TerminalView` selectors. The tests are one `harness = false` binary,
`crates/noriba-gui/tests/macos_events/` (main thread, one `MacHarness` at a time,
tests registered in `main.rs`'s table), run by the OS-neutral hidden
`noriba_gui::test_runner` (libtest-style CLI incl. `--list` / `--skip` /
`--include-ignored`, 10 s default per-test timeout, lazy AppKit warm-up before
the first run test because the cold `NSApplication::sharedApplication` takes
~4 s). `MacHarness` (hidden `platform/macos/test_synth`) builds the production
window through `build_main_window` with `WindowOpts::test()`: a never-key
`OffscreenWindow` (NSWindow subclass with a pass-through
`constrainFrameRect:toScreen:`, injected via `WindowClass::Offscreen`; product =
plain `NSWindow`) shown with `ShowMode::OffscreenBack` (`orderBack:` at x =
-20000, behind every other app's window). `AppBoot::Test` / `App::new_test_app_on`
boot a real `App` without touching the real Application Support. Two seams carry
the invariants: live OS reads go through `platform/macos/os_state` (key window,
occlusion, power, Low Power Mode, ... overridable per test; the harness always
sets `occlusion_visible = Some(true)`) and OS side effects go through
`platform/macos/side_effects` (record mode: `Terminate`, bring-forward, bell,
Dock bounce, Finder open are logged, not executed). `Drop` order: drain the main
queue while record mode is still on, then restore overrides and
`QUIT_CONFIRMED`, and join the save threads (no leaked temp dirs).
Spike findings (spec §9.1) that shaped the design: no window is ever key
without activating the app (focus-dependent rows go through the `os_state`
override); `NSApp.sendEvent:` sends key equivalents straight to the main menu,
so chords go `window.performKeyEquivalent` then `mainMenu.performKeyEquivalent`
(MENU-005 / KEY-004 titles say so); never-ordered windows get no mouse or scroll
(scroll uses the CG location `(wx, primaryH - wy)` + `window.sendEvent:`);
synthesized keys bypass the input method, so dead-key composition stays manual
(KEY-013); the AppKit-performed chords Cmd+H / Cmd+M / Cmd+Q / Ctrl+Cmd+F are
never sent as events. Window-class injection (OffscreenWindow) was 洋一郎さん's
decision after the spike. Two harness flakes were fixed: Mission Control closed
without a pick made the Dock front the owner of the topmost window, so the test
process became the active app (`OffscreenFront` -> `OffscreenBack`, plus
`smoke::harness_window_is_behind_every_other_app_window` and a per-test
`assert_still_in_background`); and the 4 s AppKit cold start tripped the 10 s
watchdog under load (lazy warm-up). Metal snapshots:
`MetalBackend::render_offscreen` (`open_canvas` / `draw_into_texture` shared
with `open_frame` and `test_support::Offscreen`), `App::test_render_offscreen`
on macOS, gallery snapshots on Metal, and `pixel_snapshots.rs` now runs on
both OSes (scales Windows 1.0/1.5, macOS 1.0/2.0, `env.json` with
`SystemEnv` OS + GPU); `qa run`'s `pixel-gui` / `pixel-gallery` gates are real
on macOS (first `qa bless`: `macOS 26.3.1 (25D2128)` / `Apple M1 Pro`;
baselines stay out of the repo). Known gallery leftover: the `widgets-t3` tile
is an empty padding tile on both OSes (roadmap §5.3, needs a re-bless on both).
QA manifests: the 21 `automate_in = "v0.4.18"` rows are `auto`, new
`docs/qa/macos-events.toml` MEV-001..016, QAT-011 (runner) / QAT-012 (hermetic
harness), 7 `when-touched` manual splits, macOS manual rows 41 -> 27,
`os-event` manual rows 23 -> 9. Product behaviour is unchanged. Whole-branch
review "With fixes" (Critical 0 / Important 3 / Minor 8: harness temp-dir leak,
runner `--skip`, three over-claiming titles) -> one fix wave -> re-review clean.
Final records: Windows `e472a5a` 11/11 gates, `cargo test --workspace` 2,157
passed / 0 failed / 6 ignored, pixel 0-diff; macOS `472b7e5` (results-only diff)
11/11 gates incl. both pixel gates, 148 items pass, 2,141 / 0 / 2 (v0.4.17
baseline 2,052 / 0 / 1). `qa status v0.4.18` exit 0 with all 31 manual lines (Windows 10, macOS 21, incl. RENDER-017) ticked OK (`docs/qa/results/v0.4.18-manual.md`).

v0.4.19 (2026-10-04 completed, tag `v0.4.19`): native modal windows
(Windows) - every modal (New / Rename / Delete Project, CloseTerminal, ExitApp,
ShellPicker, Terminal Settings) is shown in its own window owned by the main window
(`WS_OVERLAPPED | WS_CAPTION | WS_SYSMENU`, class `noriba_modal`, title `noriba
v{version}`, no extended style, dark title bar copied from the owner, client size =
`Modal::desired_size` at the owner's DPI, centred on the owner and kept inside its
monitor's work area) instead of being drawn over a scrim, so a future WebView2 child
cannot cover it (Airspace). macOS is unchanged (inline modal + scrim). Split: `App`
keeps all modal state and declares the windows it wants (`app/native_modal.rs`:
one `ModalSurfaceSpec { id, width_dip, height_dip }` per `modal_stack` entry pushed by
`push_modal`, sent through `Window::set_modal_surfaces`); `platform/windows/modal.rs`
owns the HWNDs, their `D2dBackend`s (one DirectComposition swap chain + device per
modal, sharing the main `DWriteFontLoader`) and `modal_wnd_proc`. Windows are created
/ destroyed by `modal::flush_all`, which `wnd_proc::call_handler` runs after the
OUTERMOST handler call returns (`dispatch_depth() == 0`; immediately when no message
is being dispatched, e.g. tests), because `CreateWindowExW` / `ShowWindow` /
`DestroyWindow` send messages synchronously and would otherwise re-enter the handler
while `&mut App` is live. `modal_wnd_proc` passes keyboard / char / IME / mouse /
`WM_SYSCOMMAND` messages to the main `wnd_proc` with the modal's own HWND, so they
take the main window's `call_handler` -> `Runner` -> `InputRouter` path (focus trap,
`CharDecoder`, IMM32, capture, click counting); it handles `WM_PAINT`
(`DispatchOp::ModalPaint(index)` -> `App::render_modal_surface`), `WM_CLOSE`
(`ModalClose(index)` -> cancel, the ✕ / Alt+F4 / system menu), `WM_ACTIVATE`,
`WM_SIZE` and `WM_DPICHANGED` itself. `GWLP_USERDATA` holds the stack index + 1 (0
while creating / destroying). While a native modal is up (`App::modal_is_native`),
`AppState::modal_presentation` is `NativeWindow` and `build_widget_tree` adds no scrim
/ modal node (building the form there would overwrite the modal's own geometry),
`App::hit_test_at` reads the modal window's hit map (a miss answers `ModalFrame`, and the router's terminal fallback never runs under a modal, so a click can never fall through to the terminal), `App::input_scale` is the modal
window's DPI, and the IME calls target the modal HWND (`Window::ime_hwnd`,
`App::ime_anchor_px`). Inline and native drawing share `draw_modal_contents` and
`push_modal_hits` (`widget_tree/draw/modal.rs`); `draw_modal_window` fills the client
area with no shadow. Closing re-enables the owner BEFORE `DestroyWindow` and calls
`SetActiveWindow(owner)` only if the modal was active (`close_sequence`); the closing
fade is skipped for native modals. A stacked modal is owned by (and disables) the one
below. A failed creation (window or render target) switches the stack to inline until
it empties. `impl Drop for App` (Windows) destroys the App's modal windows at once. Activation moving between noriba's own windows is not a focus change
(`modal::is_own_window` walks `GW_OWNER`; `GetAncestor(GA_ROOTOWNER)` does not follow
the owner of a `WS_OVERLAPPED` window). Main-window-only repaints in `App::render`
(spinner, PTY backlog, bell flash) use `window().invalidate()`; `App::invalidate`
also repaints the modal windows. Test seams (`#[doc(hidden)]`):
`App::test_force_inline_modals` / `test_render_modal_surfaces` /
`test_modal_widget_center_px` / `test_render_modal_window_offscreen`,
`Window::test_fail_next_modal_surface`, `HandlerHarness::{send_to, mouse_to,
wheel_to}`; a modal owned by a `Window::create_test*` window is a no-activate tool window
that is never activated (shown with `SW_SHOWNOACTIVATE` only when its owner is visible). New pixel scenes `modal-window-confirm` /
`modal-window-terminal-settings` (Windows) need a `qa bless`; the main-window scenes
push modals directly and stay inline. QA: `docs/qa/modal-window.toml` MODAL-001..020.
The first implementation (2026-10-02) was reworked after a whole-branch review
(spec Rev.2 §8: close order, input bypassing the router, IME, re-entrancy, fallback,
DPI, macOS scrim, foreground-taking tests). `cargo test --workspace` on Windows 2,191
passed / 0 failed / 6 ignored, clippy / fmt / check-mac clean. Final records: Windows
`a35ddea` 11/11 gates; macOS `8f93cc8` 11/11 gates, 149 items pass, 2,146 / 0 / 2. The
two commits differ only in a 2-line roadmap edit, so `qa merge` / `qa status` ran with
`--allow-mixed` (洋一郎さん's decision); `qa status v0.4.19 --allow-mixed` exit 0 with all
21 manual lines (Windows 16, macOS 5) ticked OK (`docs/qa/results/v0.4.19-manual.md`).

v0.4.20 (2026-10-05 completed, tag `v0.4.20`): native modal windows on
macOS - every macOS modal (New / Rename / Delete Project, CloseTerminal, ExitApp,
Terminal Settings; macOS has no ShellPicker) is an AppKit sheet attached to the main
window (`beginSheet:completionHandler:` with no handler, a `NSWindowStyleMaskTitled`
window so it can become key, ended with `endSheet:`; a stacked modal is a sheet on the
sheet below) instead of an inline modal over a scrim. The OS-neutral half of v0.4.19
moved to `crates/noriba-gui/src/modal_surface.rs` (`ModalSurfaceSpec`, `SurfaceStep`,
`next_surface_step`; Windows re-exports it and is behaviour-unchanged); `App` declares
its sheets exactly as on Windows (`app/native_modal.rs`, `Window::set_modal_surfaces`
carries the main backend's `Rc<CoreTextFontLoader>` on macOS, as it carries the
`DWriteFontLoader` on Windows). `platform/macos/modal.rs`
owns the `SheetHost` (declared specs, live `Sheet`s, fallback flag) and `Sheet::open`
(sheet window + `ModalView` content view and delegate + `MetalBackend::new_with_fonts`
sharing the main loader, so `App.fonts` handles resolve to the same fonts);
`platform/macos/event_loop/modal_view.rs` is `ModalView` (`NoribaModalView`: own
`CAMetalLayer`, own `RedrawScheduler` whose callback renders through the main
`TerminalView` -> `App::render_modal_surface(index)` and then refreshes `ImeSnapshot`).
Invariants to preserve: sheets are created and ended only by `Window::apply_sheets`, on
its own main-queue turn queued by `set_modal_surfaces`, never while `App` is borrowed
and with no sheet-host borrow across an AppKit call (`beginSheet:` calls delegates
synchronously) - the one exception is `end_all_sheets`, run at once when `App` is
dropped (empty declaration with no font loader); `ModalView` interprets no input - keys,
key equivalents, the `NSTextInputClient` callbacks, mouse / wheel / hover and
`flagsChanged:` go to the main `TerminalView`'s paths (`key_down_for`,
`route_key_equivalent`, `dispatch(PendingInput)`) and only `interpretKeyEvents:` runs on
the sheet's view (the input context is the first responder's); the main window's
`performKeyEquivalent:` (the `TerminalView`'s until v0.5.0, the `ContainerView`'s since plan 3)
skips the router while its window has a sheet attached (read
through `os_state::has_attached_sheet`), so a chord reaches the router once; sheets share
the main `CoreTextFontLoader` (never give a sheet its own loader); key moving between
the main window and its sheets is not a focus change (the pure
`platform/macos/modal::focus_report`: the main window resigning with a sheet attached or
declared reports nothing, a sheet becoming key is focus, a sheet resigning is decided a
turn later by whether the key window is noriba's); sheet frames are skipped while the
main window is hidden (minimized / occluded) on macOS only, and the sheets are
repainted when it is shown again (Windows keeps painting a minimized owner's modal).
While a sheet is declared (`App::modal_is_native`), `build_widget_tree` adds no scrim /
modal node, `App::hit_test_at` reads the top sheet's hit map (`ModalFrame` before its
first paint), `App::input_scale` is the sheet's backing scale, and
`viewDidChangeBackingProperties` on `ModalView` re-applies the scale and dispatches
`PendingInput::ModalSurfacesChanged`. A failed sheet (window or Metal backend) ends all
sheets and draws inline until the stack empties. Keys typed between the declaration and
the attach reach the modal through the main view and the router; a composition the
main view started then is dropped (not committed) when `ModalView` becomes first
responder. A sheet whose modal is no longer declared is retired at declaration time
(`set_sheets` marks every live sheet outside the matching prefix; `ModalView::retired`)
and drops all input (keys, key equivalents, IME mutations, mouse, wheel) until
`endSheet:` runs on a later main-queue turn - otherwise the router would apply it to
the shell or to the modal below. Each sheet's window and `CAMetalLayer` are filled with
the palette's card colour (`ModalSurfaceSpec::background_rgb`, ignored on Windows), so
a blank slide-in shows the card, not the default window background (R16 mitigation). The
harness keeps sheets off screen: `beginSheet:` pulls the off-screen root
`OffscreenWindow` onto a screen and AppKit ignores `setFrameOrigin:` on a sheet, so
`Sheet::open` (test windows only) restores the root window's origin right after
`beginSheet:`, taking the sheet along (spec §10 Q1, ruling R4 / R8). Test seams
(`#[doc(hidden)]`): `App::test_headless_native_modals` (headless windows stay inline by
default), `Window::{test_fail_next_modal_surface, test_modal_present_count,
test_set_modal_surface_scale, test_take_last_sheet_open_time, test_end_all_sheets}`,
`MacHarness::{sheet, wait_for_sheets}`, `os_state` overrides `attached_sheet` /
`key_window`, and the record-only `SideEffect::SheetAttached { id }` noted right after
`beginSheet:` (the attach itself always happens). Known limits: in the harness a sheet
takes about 310 ms from the declaration to its first frame (M1 Pro release, medians
New Project 309.4 / Terminal Settings 314.0 ms), almost all inside the blocking
`beginSheet:` (the sheet's `MetalBackend` costs about 1.4 ms), so sharing the Metal
device was not promoted (ruling R14); since the first frame is drawn after `beginSheet:`
returns, a sheet may slide in blank (ruling R16, manual MODAL-046); an app switch in the
one-turn gap between declaring a sheet and it becoming key leaves `focused` true until
the next key change; `keyUp:` is not forwarded (the main view has none either). New
pixel scenes `modal-window-confirm` / `modal-window-terminal-settings` render on macOS
too (blessed). QA: `docs/qa/modal-window.toml` MODAL-021..050 (MODAL-016 now covers an
inline-drawn modal on both OSes) and `docs/qa/macos-events.toml` MEV-017..025.
`NORIBA_REQUIRE_METAL=1 cargo test --workspace` on macOS 2,190 passed / 0 failed / 3 ignored (v0.4.19 baseline
2,146 / 0 / 2), fmt / clippy / `cargo check-win` clean; the Windows runtime is proven
only by the Windows-host Gate 1. Final records, both at the tag commit `b79ff63`
(no `--allow-mixed` needed): macOS 11/11 gates, 2,193 passed / 0 failed; Windows 11/11
gates, 2,196 passed / 0 failed / 6 ignored, pixel 0-diff. `qa status v0.4.20` exit 0
with all 39 manual lines (Windows 14, macOS 25 incl. the MODAL-048 / RENDER-010
measurements) ticked OK (`docs/qa/results/v0.4.20-manual.md`).

v0.4.21 (2026-10-05 completed, tag `v0.4.21`): single instance - one main window per
executable path.
`platform/single_instance.rs` keys the lock on the canonicalized `current_exe()`
(Windows: lowercased, `/` -> `\`, `\\?\` / `\\?\UNC\` stripped) hashed with a fixed
64-bit FNV-1a (`instance_key_for_exe`, never `DefaultHasher`, whose output changes
between toolchains). Windows holds a `Local\noriba-instance-<key>` named mutex and
writes its PID to `%TEMP%\noriba-instance-<key>.pid`; macOS `flock`s
`noriba-instance-<key>.lock` in launchd's per-user temp dir
(`confstr(_CS_DARWIN_USER_TEMP_DIR)`, not `$TMPDIR`, so a shell that sets its own
`TMPDIR` and a Finder launch lock the same file; Gate 2 re-review M3). Both entry points acquire it after the CLI-only
modes (`--help` / `--version` / `--crash-reports`) and before config, settings or the
workspace are loaded, so a second launch never touches them; the crash-test flags and
`NORIBA_NO_SINGLE_INSTANCE=1` skip it, a failure to lock falls back to a normal launch
(`warn!`), and the "already running" exit is logged at `debug!` (the Windows console
is attached by then). The second process only asks; the primary brings itself forward,
because a launch from a terminal tab or a script has no foreground rights: Windows
posts the registered message `noriba-single-instance-activate` (after
`AllowSetForegroundWindow`) to the primary's `noribaWindowClass` window, whose
`wnd_proc` restores it and calls `SetForegroundWindow` on `GetLastActivePopup` (the
native modal when one is open); macOS posts the distributed notification
`noriba.single-instance.activate.<key>`, observed by the primary's view
(`app_delegate::install_activation_observer`, registered only when
`platform::activation_key()` is set) and handled by `bring_app_forward` through
`side_effects`. Other arguments of the second launch are dropped. Invariants to
preserve: the lock fd stays `O_CLOEXEC` (std's default) so shells never inherit it,
the macOS lock file is never unlinked (a fresh inode would let two primaries win), and
single-instance tests never launch the `noriba` binary: `tests/single_instance.rs`
re-executes the test binary itself with a unique key (the first implementation booted
the real noriba against the user's data; Gate 2 C1). Windows test windows record
activation requests (`Window::test_activation_requests`) instead of taking the
foreground. QA: START-010 (auto), START-011 (manual, real second launch), MEV-026.
Spec Rev.2 §0 lists the review fixes. Final records, both at `ce8f644` (no `--allow-mixed`
needed): Windows 11/11 gates, 2,209 passed / 0 failed / 6 ignored; macOS 11/11 gates,
2,206 passed / 0 failed. `qa status v0.4.21` exit 0 with all 32 manual lines (Windows 17,
macOS 15, incl. START-011 on both OSes) ticked OK (`docs/qa/results/v0.4.21-manual.md`).

v0.5.0 (redefined 2026-10-06, design paused): the file viewer (roadmap §5.5 ①) -
a WebView (Windows: WebView2 visual hosting / macOS: WKWebView) to the right of the
main terminal, showing Markdown only (code highlighting / PDF / images / Quote copy
are v0.5.x). Requirements and approach: `docs/superpowers/specs/2026-10-01-noriba-file-viewer-discussion.md`
(2026-10-04 consensus; supersedes roadmap §5.5 ①'s own-Canvas + PDFium notes). It is
also the first public release on both OSes; the `v0.5.0-mac.*` names stay as its
pre-releases and the v0.5.0 tag goes after mac.6 (merged 2026-10-06). The design waits for the
macOS WKWebView spike (`docs/superpowers/spikes/2026-10-06-wkwebview-file-viewer-spike-plan.md`).
Windows findings (`docs/superpowers/spikes/2026-10-06-webview2-exit-dpi-spike.md`): DPI
changes need only the physical rect re-sent; WebView2 COM objects must be closed and
released before `main` returns, or every exit leaves a crash report; COM (STA) is
initialised lazily by the viewer host on the first WebView creation and balanced in
`shutdown_viewers()` (nothing else in noriba initialises it); the environment-created callback can run synchronously (re-entrancy).
The former v0.5.0 scope (command palette / history search / block-by-block history)
stays in Backlog §5.2.

v0.5.0 foundation (plan 1 of 3, completed 2026-10-06 on `feature/v0.5.0-file-viewer`; the
WebView hosts are plans 2 (Windows WebView2) and 3 (macOS WKWebView), and Gate 1 for v0.5.0
waits for them). The OS-neutral part is in: the `noriba-viewer` crate (Markdown to HTML, quote
formats, path resolution, IPC protocol, shell page), `noriba_gui::viewer`, the `noriba-cli`
console bin and `docs/qa/viewer.toml` (VIEW-001..021). Invariants to preserve:
- Viewer state lives in `AppState.viewer` (`ViewerHub`), one entry per terminal, never in
  `TerminalSpec`; `forget_terminal_notifications` drops it when the terminal closes.
- Background threads (watch / load, IPC) talk to the UI through `sync_channel` / `channel` plus
  `WakeFn`; the UI applies results in Phase A in the order `sync_viewer_requests` ->
  `sync_viewer_activation` -> `sync_viewer_documents`. Load results carry a generation number
  and a stale one is dropped.
- All four shell launch paths (spawn, restore, first run, reconnect) go through
  `apply_session_env` (`NORIBA_TERMINAL_ID`, `NORIBA_IPC`, exe dir at the end of `PATH`,
  and for WSL `NORIBA_CLI` = the `noriba-cli.exe` path plus `WSLENV` entries
  `NORIBA_TERMINAL_ID:NORIBA_IPC:NORIBA_CLI/p`). Decide what to add from the environment the
  child actually starts from (`noriba_pty::child_base_env`), never from noriba's own: on Windows
  portable-pty rebuilds a child's environment from the registry, so a folder only on noriba's
  PATH (`cargo run` adds `target\debug`) is not on the child's. In WSL, `noriba-cli` is a real
  command, never a shell function: agents (Claude Code, Codex, ...) run commands in
  non-interactive shells that read no hooks. The WSL launch wrapper (`wsl_sh_c_wrapper`) appends
  `<hook>/bin` to the end of PATH, holding the `bin/noriba-cli` sh script, which runs
  `$NORIBA_CLI` before `noriba-cli.exe` on PATH because `appendWindowsPath=false` (a common
  `/etc/wsl.conf` setting) hides the Windows PATH from WSL.
- `noriba-cli` is a separate console bin (`open` / `close`); the GUI `noriba` has no `open` /
  `close`. It must not panic on a closed stdout.
- The IPC endpoint is restricted to the current user: the Windows pipe DACL grants only the
  user's SID and SYSTEM (not `OW`), `PIPE_REJECT_REMOTE_CLIENTS` is set, the unix socket is
  0600 in the per-user temp dir; one round trip per connection, requests up to 64 KB, the
  client waits up to 5 s for the answer (`REPLY_TIMEOUT`). A stalled client never pins a
  connection thread: unix sockets get 5 s read / write timeouts, and on Windows an `IoWatchdog`
  cancels the connection's blocking pipe I/O (`CancelSynchronousIo`) after 16 s; it is joined
  before the connection thread ends, so a cancel never reaches later work. On macOS AppKit
  `exit()`s after `applicationWillTerminate:` without dropping the App, so that callback calls
  `viewer::ipc::remove_sockets_at_exit` (servers register their socket in `LIVE_SOCKETS`; drop
  unregisters it).
- `Window::open_url` validates http / https at the sink (`viewer::url::validate_web_url`), so
  a page message can never open another scheme; relative links are percent-decoded and `..`
  escapes are refused.
- While the page has focus the terminal cursor is drawn hollow and no `ESC[O` is sent; a
  platform may set viewer focus only for the already-active terminal's viewer (switching or
  closing a terminal clears it).
- Viewer focus is given (shortcut / menu toggle, body click, the platform's focus report) only
  while `App::viewer_focusable()`: no `platform_error`, and the last presented frame declared the
  active terminal's surface visible (`App::viewer_declared`, set by `note_viewer_declared` right
  where `render` declares the surface). Before drawing, `render` drops the focus when the frame
  about to be drawn cannot show the page (no viewer card in the tree, an inline modal, a
  platform error: `drop_viewer_focus_if_hidden`), so that frame already declares `focus: false`.
  The menu item is enabled while focus can move either way. `set_viewer_focused` itself is the
  ungated setter (tests, platform hand-backs).
- Page scroll messages carry the document version the page shows: `setDocument` passes
  `doc_version` (`None` for the empty page shown while a document loads), `viewer.js` echoes it,
  and `PageMessage::Scroll` is applied only when it equals the active viewer's `version` (a
  missing / null / other version is dropped), so a scroll posted before a switch or a reload
  never lands on another document. `PageSync` resends a declared status after any
  `setDocument` push (the page hides its status line there).
- Markdown image destinations: a query / fragment is dropped for local files, an already
  percent-encoded path is decoded before encoding (an invalid escape is literal), and the
  spaced-path `<...>` rewrite skips code blocks (found by a first comrak parse, only when some
  line needs the rewrite) and backtick code spans on the line.

v0.5.0 Windows WebView2 (plan 2 of 3, completed 2026-10-07 on `feature/v0.5.0-file-viewer`).
Invariants to preserve:
- The Windows viewer WebView2 (visual hosting) lives in `platform/windows/viewer/`, one
  `ViewerHost` per window in a thread-local. It is created, moved and closed only outside any
  `App` borrow (after the outermost `call_handler`, in `viewer::flush_all`, and in the
  `WM_NORIBA_VIEWER` arm); WebView2 callbacks only queue and post `WM_NORIBA_VIEWER`, never
  touch `App`, and the host is taken out of the thread-local before any COM call (completions
  can run synchronously).
- `noriba_gui::window::shutdown_viewers()` runs after `run_event_loop` returns and before the
  `Runner` (App) is dropped: WebView2 objects alive when `main` returns leave a crash report
  (`tests/viewer_exit_windows.rs`, `harness = false`, re-executes itself and returns from a real
  `main` after driving the script / resource / mouse / key paths; its two `leak-*` roles are
  ignored self-checks that must leave a report: `cargo test -p noriba-gui --test
  viewer_exit_windows -- --include-ignored`).
- What to push to the page is decided by the OS-neutral `viewer::page_sync::PageSync` (plan 3
  reuses it); page resources by `viewer::resource` (shell files and images under the document
  folder only).
- Pointer input reaches the page only through `InputRouter`
  (`InputHost::forward_viewer_mouse`); keys go to the page directly and only noriba's chords are
  taken back in `AcceleratorKeyPressed` (`viewer::keys::accelerator_goes_to_noriba`), entering the
  router through `route_key_from_page` (which clears the WM_CHAR swallow flag). A Leave during a
  page press is held until the release; middle / X buttons and the horizontal wheel are not
  forwarded (R2); switching apps and back returns focus to the terminal (R3).
- Toasts move to a DComp overlay (`D2dBackend::new_overlay`, topmost child of the root visual)
  once the WebView exists; until then they stay in the main pass. The WebView visual is the
  bottom child.
- The overlay (both OSes, `App::draw_frame`) is drawn and presented only when its toast views
  differ from the ones it last presented (`app/overlay.rs` `OverlayDrawn`); otherwise its last
  frame stays up and the cached toast hit entries are appended to the frame's hit map (left out
  under a modal, as in the main pass). A resize, a DPI change, a new or dropped overlay
  (`App::set_overlay`) and a failed overlay frame clear the cache. The toast layer must stay a
  pure function of the toast views (no hover, no animation); a time- or hover-driven toast needs
  its state in `ToastNodeView` (or a cache key) or it will not repaint. Overlay hit rects are set
  every rendered frame from the toast pass.
- A WebView2 browser-process exit is reported at once (no reload); a render-process failure
  reloads the page once, and another one within `CRASH_STABLE` (30 s) of that reload is reported
  (`viewer::crash::crash_gives_up`, shared with macOS since plan 3). Never re-arm the reload on the shell's `ready`: it is posted before
  the document is pushed again, so a document that crashes the page would reload forever.
  `Phase::Failed` is final for that window. Giving up on a focused page hands keyboard focus
  back to the window (`SetFocus`) before the WebView goes, and `set_viewer_platform_error(Some)`
  clears the viewer focus.
- The resource handler never reads the host (`with_host`): it may run while the host is taken
  out. The environment is captured by the handler's closure and the document folder lives in
  `resources::DOC_DIRS`, kept current by `declare`.
- WebView2 tests use `Window::create_test_with_real_proc_shown`, a per-test temp data folder, one
  WebView at a time (`WEBVIEW_LOCK`), `HandlerHarness::pump_all`, and check the page through its
  DOM (`test_viewer_eval_*`). The page's background colour and rounded clip have no observable
  test (manual VIEW-033). QA: `docs/qa/viewer.toml` VIEW-022..035 (VIEW-034 memory measure is
  to be taken by hand).

v0.5.0 macOS WKWebView (plan 3 of 3, completed 2026-10-07 on `feature/v0.5.0-viewer-macos`,
merged into `feature/v0.5.0-file-viewer` at `f5b06f2`; macOS Gate 1 record `df8d6d3`; the
v0.5.0 Gate 2 review and its fix wave are in progress). Invariants to preserve:
- The macOS window's content view is the `ContainerView` (`NoribaContainerView`, flipped, draws
  nothing) holding, bottom to top, `TerminalView`, the viewer `NoribaPageView` (WKWebView) and
  the toast `OverlayView` (a transparent, non-opaque `CAMetalLayer`; its `hitTest:` takes only
  the toast cards, so the page body still hits the page). Only `ContainerView::performKeyEquivalent:`
  asks the router (skipped while a sheet is attached; the sheet's `ModalView` asks);
  `TerminalView`'s only forwards to super. While the page has focus its edit chords
  (`viewer::keys::page_owns_key`, Cmd+C / V / A / X / Z) are left to it; WebKit re-sends unused
  keys, so that check stays side-effect free. Edit > Select All is a nil-target `selectAll:`
  item: `TerminalView` and `ModalView` answer it with a no-op so Cmd+A outside the page
  neither beeps nor does anything (MEV-039).
- The WKWebView is created on the first visible declaration, then hidden and reused (never
  destroyed: its memory does not come back, spike M8; `WKWebsiteDataStore.nonPersistentDataStore()`,
  nothing written under `~/Library/WebKit`); it is created, placed and fed only on `apply_viewer`'s
  own main-queue turn (queued by `Window::set_viewer_surface`, like `apply_sheets`), never while
  the App is borrowed. WebKit delegates reach the App only through `TerminalView::dispatch(PendingInput::..)`.
  Page pushes use the OS-neutral `PageSync`; the shell is served from `noriba-viewer://app/` by
  `NoribaSchemeHandler` (a stopped scheme task is never answered: answering raises an exception);
  only that origin is navigable (an in-page anchor is a same-document navigation; a committed
  full navigation marks the page not ready until the shell posts `ready` again).
  `allowsLinkPreview` is off: a Force click / three-finger tap preview would load a link in a
  separate WebKit view, outside the navigation delegate and the shell CSP (spec §7.1 / §7.3).
- Mouse input goes to the WKWebView directly (AppKit hit-testing); `TerminalView::mouseMoved:`
  reports one `MouseLeave` over the page and stays quiet. Page focus follows the real first
  responder (`NoribaPageView` `becomeFirstResponder` / `resignFirstResponder`), and a declared
  focus moves the first responder; hiding a focused page (closing the viewer, giving up on it)
  hands focus to the terminal first, not to AppKit's next key view. While the page has focus `flagsChanged:` reaches only
  the WKWebView, so a local `flagsChanged` monitor (installed with the page, acting only while
  the page has focus in the main window, so the terminal's own `flagsChanged:` never runs twice)
  hands it to the terminal view (the Cmd release commits a project cycle).
- A WebContent termination reloads the page once (or loads the shell again when nothing had
  committed); another one within `CRASH_STABLE` of that reload gives up - the same
  `viewer::crash` rule as Windows. `windowDidMiniaturize:` hides the page itself (the App renders
  nothing while minimized).
- The `ViewerHost` `RefCell` is never held across an AppKit / WebKit call; the page's
  responder callbacks (`becomeFirstResponder` / `resignFirstResponder`, reached from inside other
  AppKit calls) use `try_borrow_mut` and drop the report with a debug line when it is busy.
- Scheme handler reads: a background read is registered in the main-thread-only `WAITING` table
  and answered on the main queue only if still there; `webView:stopURLSchemeTask:` and
  `forget_waiting` (page release) remove the entries, and a late read result is dropped.
- The toast overlay never takes keys; its `hitTest:` rects (`set_overlay_hit_rects`) are set
  every rendered frame from the toast pass, and none are taken under a modal.
- `applicationWillTerminate:` releases the page (script message handler removed, navigation
  delegate cleared, page and overlay out of the view tree) and removes the `noriba-cli` socket
  (`viewer::ipc::remove_sockets_at_exit`) before AppKit exits
  (`tests/viewer_exit_macos.rs`, `harness = false`, re-executes itself and quits a child for
  real, also from the ExitApp sheet over a focused page). A `terminate:` sent while a sheet is
  attached is ignored by AppKit without asking `applicationShouldTerminate:` (pre-existing since
  v0.4.20), so the test quits through the sheet's Quit button.
- Test harness: `WindowClass::Offscreen` windows use `NSWindowAnimationBehavior::None`: an
  animated off-screen window leaked `NSAnimation` GCD workers (blocked in
  `-[NSAnimation _runBlocking]`), and after ~64 harnesses the exhausted GCD pool stalled WebKit
  page loads in a full `macos_events` run. The harness page is hidden (off-screen window), so
  WebKit runs no animation frames there (`document.visibilityState` is `hidden`); a test that
  needs one belongs on a real display (manual row).
- `cargo xtask bundle` ships `noriba-cli` as `Contents/MacOS/noriba-cli` (spec 6.1): signed on
  its own first (`--identifier rocks.tably.noriba-cli`, hardened runtime, no `--deep`), then the
  app; `verify` checks both executables for the runtime flag and no entitlements, and
  `build_bundle` runs `noriba-cli --version` from the signed bundle before replacing the old one.
  The shells' `PATH` gets the app's `Contents/MacOS` (plan 1 `apply_session_env`).
- File watching: `fseventsd` registration is a synchronous RPC (about 1 s under load), so watches
  are registered off the loader thread and the first load never waits for it; tests that change
  a file wait for the registration (`wait_registered`).
- QA: `docs/qa/viewer.toml` VIEW-022..028 / 032 / 035 now cover macOS too, VIEW-036..042
  (macOS keys / mouse / focus auto, VIEW-039 / 041 / 042 manual, VIEW-040 memory measure),
  `docs/qa/macos-events.toml` MEV-027..039, `docs/qa/app-bundle.toml` BUNDLE-015 / 016.

v0.5.0-mac.0 (2026-09-25 completed, release tag `v0.5.0-mac.0`): macOS Technology
PoC — 7-spike technology validation for macOS Apple Silicon port. All 7 spikes
Pass (5 ✅ Pass + 2 ⚠️ Pass with concerns, PIVOT trigger 0 件), Mini-gate ✅ GO
(`ee7dae1`) + Full-gate ✅ GO (`814bc76`). objc2 0.6.4 (`define_class!` ivars
separate struct pattern established), CAMetalLayer + Metal (setLayer:
pre-install approach for `+layerClass` override quirk in objc2), CoreText
(attribute-based color via `kCTForegroundColorAttributeName`, Q2 metrics
captured for SF Mono/Menlo/Monaco 16pt), NSTextInputClient IME (11 protocol
methods, critical undocumented finding: `keyDown:` override + `-interpretKeyEvents:`
forward required — Apple docs 未記載, from winit source), portable-pty unix
(zsh + UTF-8 + Ctrl+C via `\x03` byte), 🎉 **Q5 positive finding: Metal partial
redraw feasible on macOS** (`framebufferOnly=false` + explicit blit of previous
drawable's texture, contrasting Windows v0.4.7 DXGI abandonment — v0.5.0-mac.5
power optimization booster), `.app` bundle + ad-hoc codesign pipeline
(`build_app.sh` reusable for v0.5.0-mac.6's ad-hoc-signed `.app`; Developer
ID signing + notarization were deferred to v1.0.0 on 2026-09-29). Runtime fix history: `f5a11d2` (layerClass → setLayer),
`02c4e54` (kCTForegroundColorAttributeName), `2f113b1` (IME callback panic →
graceful eprintln+empty). Findings:
`docs/superpowers/spikes/2026-09-25-macos-tech-poc-findings.md`, Decision:
`docs/superpowers/spikes/2026-09-25-macos-poc-gate-decision.md`, per-spike
notes: `docs/superpowers/spikes/mac-poc-notes/spike-*.md`, evidence:
`docs/superpowers/spikes/assets/mac-poc-spike-*.png` (7 files), spike code
archived at `archive/spike-macos-tech-poc-2026-09-25` tag (spike branch
deleted after cherry-pick, restore via `git checkout archive/spike-macos-tech-poc-2026-09-25`).
v0.5.0-mac.1 was split on 2026-09-26 into mac.1a (peripheral foundation, below)
and mac.1b (RenderBackend / TextLayoutEngine / FontLoader abstraction — the
68 `ctx: &ID2D1DeviceContext` call sites), because code measurement showed the
render abstraction dwarfs everything else.
v0.5.0-mac.1a (2026-09-26): macOS Foundation (peripheral groundwork + cross-check
gate), implemented entirely on Windows. **New gate `cargo check-mac`**
(`.cargo/config.toml` alias = `clippy --workspace --all-targets --target
aarch64-apple-darwin -- -D warnings`; `aarch64-apple-darwin` added to
`rust-toolchain.toml` targets) type-checks the whole workspace for Apple Silicon
from a Windows host — check/clippy never link, so no macOS SDK is needed, and
cfg(unix)/cfg(macos) tests compile but do NOT run. `noriba-gui`'s crate-wide
`#![cfg(windows)]` became per-module gates (`app`, `window`, `clipboard`,
`shadows`, `wheel`, `widget_tree::draw`, Win32 parts of `crash` etc.; full list
in the spec §3.2) and the bin was split into a tiny cfg dispatcher `main.rs`
(`cfg_attr(windows, windows_subsystem = "windows")`, non-Windows stub exits 1)
+ `main_windows.rs` (the former main body); `windows` dep is target-gated.
`noriba-pty`'s backend is OS-neutral: `conpty.rs` → `native.rs`, `WindowsPty`
→ **`NativePty`** (no alias; portable-pty owns openpty / TIOCSWINSZ / waitpid),
`PtySpec` / `WakeFn` exported on all targets, `tests/native_smoke_unix.rs`
compile-only until mac.2. Config paths go through `dirs = "6"` via pure
resolvers `config_dir_from(Option<PathBuf>)` / `wsl_hook_dir_from(..)` (renamed
`shell_integration::hook_dir_from` in v0.5.0-mac.5a)
(Windows paths identical to v0.4.11, pinned by `dirs == %APPDATA%` /
`%LOCALAPPDATA%` equality tests). `default_font_family()`: Windows
`Cascadia Mono`, macOS `Menlo`. **macOS launches exactly one shell — the user's
login shell** (like WSL; no bash/zsh choice): `ShellKind::Login` (`"login"`),
`PersistedShellChoice::LoginShell` (`kind = "login_shell"`),
`ShellChoice::LoginShell` / `NewTerminalShell::LoginShell`, resolved by
`state::login_shell::resolve_login_shell` (`getpwuid_r` → `$SHELL` →
`/bin/zsh`, launched with `-l`). Enum variants are never cfg-gated;
`ShellChoice::is_available()` is the single per-platform oracle, with
`platform_default()` (= `ShellKind::platform_default()` = `ShellConfig`
default: PS5 on Windows, LoginShell elsewhere) and `or_platform_default()`
fallback applied to config.toml and workspace-restored shells;
`restore_last_spawned_shell` drops unavailable ones; `--shell login` on Windows
errors (`noriba: --shell login is not available on this platform`, exit 2).
ShellPicker dispatch indexes `available_picker_shells()` (macOS: one "Shell"
entry). `platform/macos/{mod,event_loop,input,timer,geometry,ime,menu,dnd,tests}.rs`
skeleton (`todo!()` bodies + PoC contracts in module docs, incl. the mandatory
`keyDown:` → `-interpretKeyEvents:` forward) with objc2 0.6.4 family deps
(macOS-only, default features). Phase-unit branch policy
(`feature/mac-1a-foundation`, not a long-lived `feature/macos-support`).
`cargo test --workspace` 1386 passed / 0 failed / 4 ignored, clippy / fmt /
check-mac clean, opus whole-branch review "With fixes" → one fix wave applied,
14-item manual QA all pass (`docs/archive/manual-qa/manual-qa-v0.5.0-mac.1a.md`). Known
pre-existing flake (not from mac.1a, reproduced on main): the
`crates/noriba-gui/tests/crash_writer.rs` test binary intermittently hangs.
v0.5.0-mac.1b (2026-09-27 completed, tag `v0.5.0-mac.1b`): macOS Render Abstraction — migrated all Direct2D and DirectWrite drawing behind OS-neutral `Canvas`, `FontLoader`, and `RenderBackend` traits across `noriba-render`, `noriba-gallery`, and `noriba-gui`. All 68 call sites migrated to Canvas, and all temporary escape hatches (`Canvas::d2d_context`, `legacy_device`, `UiFonts::legacy`, etc.) were completely removed. Added macOS Metal and CoreText backend stubs (`noriba_render::metal`, `coretext`) with `objc2` 0.6.4 / 0.3.2 dependencies. DirectWrite Q2 font metrics captured and recorded. 0 differing pixels on Windows across all 34 scenes at scale 1.0 and 1.5. Performance overhead target (≤ +10%) fully met. 3-gate all green (`cargo test --workspace` 1450 passed / 0 failed / 5 ignored, clippy `-D warnings` clean, `cargo check-mac` clean, senior whole-branch review + fix wave `5bc257e` applied, 14-item manual QA all pass [`docs/archive/manual-qa/manual-qa-v0.5.0-mac.1b.md`]). Next: v0.5.0-mac.2 (Initial integration on real Mac). Snapshot gate commands added to Common commands. `widget_tree::draw` remains Windows-gated until mac.3.
v0.5.0-mac.2 (2026-09-27 completed, tag `v0.5.0-mac.2`): macOS Initial Integration — integrated `noriba-gui` on Apple Silicon Mac (`arm64`, Darwin 25.3.0) with AppKit `NSApplication`, `NSWindow` (1024×640 DIP, title "noriba"), `TerminalView` (layer-hosted `CAMetalLayer`, `isFlipped` top-left coordinate origin), `MetalBackend`, `MetalFrame`, `MetalCanvas` (top-down upright glyph rendering), `CoreTextFontLoader`, and `portable-pty` Unix backend (`NativePty`). Features an end-to-end interactive terminal screen with PTY background reader waking AppKit main thread via GCD (`dispatch2`) with wake coalescing (`AtomicBool`), prompt DSR/CPR response write-back loop (preventing hang after command completion), redraw loop (`drawRect:` / `render` via `GridPainter`), keyboard input (hybrid `keyDown:` / `interpretKeyEvents:` handling Enter, Backspace, Tab, Esc, arrows, Ctrl+C/D, UTF-8), full `NSTextInputClient` Japanese IME integration (11 protocol methods, inline marked text composition overlay with `GridPainter`, screen-space candidate window positioning under cursor, commit to PTY), window resize (`handle_resize` / DPI update), hollow cursor stroke rendering (`stroke_rect`), translucent alpha blending (`solid_pipeline`), and clean exit on shell termination (`NSApp terminate:`). 3-gate all green (`cargo test --workspace` 100% pass [227+ tests], `cargo check-mac` clean, clippy clean, fmt clean, whole-branch code reviews Approved, 10-item manual QA all pass [`docs/archive/manual-qa/manual-qa-v0.5.0-mac.2.md`]). Next: v0.5.0-mac.3 (GUI core integration).
v0.5.0-mac.3 (2026-09-28 completed, branch `feature/mac-3-gui-core`): macOS GUI
Core Integration — the full multi-terminal, multi-project GUI core (`App`,
Taffy `WidgetTree`, `HitTestMap`, `noriba-gallery` draw pipeline) now runs on
Apple Silicon. A mid-phase design review found the original Tasks 5-8's Cocoa
<-> `App` seam unexecutable (non-existent APIs, input re-implemented in the
view, silent no-op stubs), so the phase re-planned as Rev.2 (commit `3401f6d`,
rulings D7-D21) and resumed from Task 5. Key deliverable: a shared
`InputRouter` (`app/input/router.rs` + `InputHost` trait) extracted from the
Windows bin's `Runner`, used by both platforms — Windows behavior-neutral,
verified on a Windows host (merge condition). Also lands: DSR/CPR write-back
for every session (not just the active one, Task 6b); real macOS `Window`
services with a coalesced `RedrawScheduler`, condvar tick threads posting to
GCD, `NSPasteboard` clipboard, and `Window::headless` for tests (Task 7);
`TerminalView` hosting `App` with boot sequence, resize/DPI, focus/minimize/
close, and D8 exit semantics matching Windows (Task 8); mouse/hover/wheel and
keyboard/`NSTextInputClient` routed through the shared router and single `App`
composition model, with `unmarkText` committing preedit per Apple's contract
(Tasks 9-10); Metal quality fixes (LRU glyph cache, `VAlign::Top`, font
weight, empty-clip handling, `MetalBackend::new` returning `Err` on no device,
`NORIBA_REQUIRE_METAL` test policy, Task 11). New gate alias `cargo
check-win` (clippy for `x86_64-pc-windows-msvc` from a Mac host). A Windows
console-attached `cargo test --workspace` hang was root-caused to an
in-process self-dump test living in the ~380-test lib binary (v0.4.12
isolation gap) and fixed by moving it into `tests/minidump_concurrency.rs`
(Task 11b). Gate 3 real-device macOS QA surfaced four bugs, all fixed within
mac.3: `ClipShape::BottomRounded` was a rectangular-scissor approximation
(now an SDF discard in the Metal fragment shaders, Task 11c, `611e774`); the
PTY reader queue was unbounded with O(n) drain, causing `yes`/`ls -R` to slow
down and Ctrl+C to feel unresponsive (now a 256 KiB backpressure-bounded
queue with O(1) consumption plus a Windows `ClosePseudoConsole` drain fix,
Task 11d, `bf93441`+`4824aab`; worst-case pump 78 ms -> 0.79 ms, post-Ctrl+C
backlog 68 MiB -> 0); the VT parser dropped `ESC ( B` (SCS) and printed a
stray "B" (now ESC-intermediate parsing + DEC Special Graphics G0/G1, Task
11e, `f4d9960`); and `CoreTextFontLoader::system_families` was a 3-name
mac.1b stub (now enumerates via `CTFontManagerCopyAvailableFontFamilyNames`,
248 families, Task 11f, `8d24c23`). Final Gate 1 on macOS at `8d24c23`:
`NORIBA_REQUIRE_METAL=1 cargo test --workspace` 1309 passed / 0 failed / 0
ignored, clippy / `cargo check-win` / fmt clean; Windows host: tests +
clippy pass, W-1..W-4 all pass; macOS QA-0..21 + S-1..8 all pass
(`docs/archive/manual-qa/manual-qa-v0.5.0-mac.3.md`).
v0.5.0-mac.4 (2026-09-29 completed, branch `feature/mac-4-cocoa-ux`): macOS
Cocoa UX — noriba on macOS gained the full ⌘-based interaction model. The
shared `InputRouter`'s `MOD_*` lingua franca gained `MOD_CMD`; `shortcut.rs`
grew an OS-selected `ShortcutScheme` (Windows `Ctrl+Shift+X` <-> Mac `Cmd+X`,
1:1) so ⌘1..9, ⌘←/→/↑/↓, ⌘T/W/N/R/D, ⌘, and ⌘C/⌘V dispatch through the same
router path Windows uses (`platform/macos/event_loop/host.rs`'s `MacHost::key_down`
/ `route_translated_key`), and `performKeyEquivalent:` asks the router first —
bound ⌘ chords are consumed there (no double-fire through the menu), unbound
ones (⌘H/⌘M/⌘Q outside their own handlers) fall through to AppKit via a
non-queuing `route_key_equivalent` path. Left-Option-as-Meta (`option_as_meta`
setting: Left / Both / Off, a Terminal Settings modal selector) encodes
Option+letter as an ESC-prefixed byte for shell readline bindings
(`Alt+B/F/D/./⌫` etc.); with the default `left`, right-Option composed
characters (é, ™) keep working, Option+←/→ always sends word motion, and the
JIS ¥ key is never Meta; the Meta decision is
skipped while a modal is open (`modal_stack().is_empty()` gate, final-review
finding M4) so AppKit composes dead keys into modal text fields instead of
noriba eating them. `NSMenu` (`MenuTarget` / `install_main_menu` in `platform/macos/menu.rs`,
model in `app/menu.rs`) builds the noriba/Shell/Edit/View/Window menu bar with key equivalents rendered
from `shortcut::key_equivalent_for` (the same table `performKeyEquivalent:`
consults) and dispatches clicks through `App::dispatch_menu`, reusing the same
`App::copy_selection_to_clipboard` / `App::paste_clipboard` helpers as the
router (no duplicated clipboard code). Quit is now safe end-to-end: every path
(⌘Q, Dock ▸ Quit, the noriba menu, logout/restart) funnels into
`applicationShouldTerminate:`, which answers `NSTerminateCancel` (unless
`QUIT_CONFIRMED` is set) and re-asks `App::on_close_request` on the main
queue -> the existing ExitApp modal when terminals are live, or an immediate
quit when none are (`post_quit` sets `QUIT_CONFIRMED` before `terminate:`); a
final-review fix (`close_request_brings_app_forward` in
`platform/macos/window.rs`, commit `06ab504`) brings the app forward (unhide /
activate / deminiaturize) when Dock ▸ Quit or logout arrives while noriba is
backgrounded or minimized, so the ExitApp modal is actually visible instead of
silently blocking shutdown. Settings and workspace now persist under
`~/Library/Application Support/noriba/` through the same `SaveHandle` / TOML
schema as Windows, wired through a shared `app::boot` module; window geometry
persistence is macOS-native via `crates/noriba-gui/src/cocoa_geometry.rs`
(`CocoaFrame`, `frame_to_geometry` / `geometry_to_frame`, `is_frame_reachable`,
`plan_window_restore`, `GeometryTracker` tracking zoom/full-screen pre-frames)
with an off-screen fallback to a centered default frame, and a final-review fix
(`675718b`) re-dispatches `GeometryChanged` once the launch frame is actually
on screen so a first-launch / off-screen-fallback quit no longer persists the
pre-centre frame. Finder drag-and-drop reuses the Windows `format_drop_payload`
POSIX quoting path (`DropQuoting` in `drop.rs`) via `App::drop_would_accept` /
`drop_decision_at`, answering Copy optimistically while the host is busy
(re-gated on the actual drop so a refused drop can't be injected) and forbidden
everywhere outside the main terminal body. macOS has exactly one shell (the
login shell), so `available_picker_shells()` returns a single entry and both ⌘T
and the "+" button spawn it immediately with no picker modal
(`App::request_new_terminal` / `request_new_terminal_from` in `modal_ops.rs`).
IME composition gained clause segmentation shared by both OSes: a normalized
clause table (thin underline per clause, ~1 DIP gaps at boundaries, a
highlighted focused clause) feeds `GridPainter` via `CompositionView` on both OSes — read on Windows
from IMM32 `GCS_COMPATTR` + `GCS_COMPCLAUSE`, and on macOS from the marked
`NSAttributedString`'s `NSMarkedClauseSegment` runs + thick `NSUnderlineStyle`
(falling back to the `selectedRange` estimate when no run is thick) — entry point
`App::on_widget_ime_composition_with_clauses`; a 0-DIP-gap single continuous
underline is preserved for pre-conversion typing and every existing single-run
IME path (including modal `TextField`s) is unchanged on both OSes. `cargo test
--workspace` under `NORIBA_REQUIRE_METAL=1` on macOS: 1509 passed / 0 failed /
0 ignored (mac.3 baseline 1309 + 198 across Tasks 1-13 + 2 from the
final-review fix wave), clippy / `cargo check-win` / `cargo check-mac` / fmt
all clean, no `#[allow(dead_code)]` added. Whole-branch review: "With fixes"
(Critical 0 / Important 2 / Minor 7) -> one fix wave (`06ab504`, `675718b`,
`40b0819`, `c653b8a`, `b8cd634`, `9051738`, `2276b11`) -> re-review all 7
addressed. 50-item macOS manual QA (M-1..M-50, plus M-12a added by the fix
wave) and Windows manual QA (a mid checkpoint after Task 7 at `7082b37`
covering shortcuts / settings / ShellPicker / boot non-regression, then
W-2..W-20 at the branch head covering drag-and-drop non-regression, IME with
ATOK / MS-IME / Google 日本語入力 including ATOK's inline hint, and a
0-differing-pixels snapshot compare) all pass
(`docs/archive/manual-qa/manual-qa-v0.5.0-mac.4.md`). Next: v0.5.0-mac.5.
v0.5.0-mac.5a (2026-09-30 completed, branch `feature/mac-5a-feature-parity`): macOS
feature parity at the OS boundary — the shared pipelines (OSC 133 / OSC 7,
`SessionStatus`, completion toasts, DEAD badge, blink park, minimize gate)
already ran on macOS since mac.3; mac.5a wires the missing macOS edges. The
rendering half of the old mac.5 (Metal partial redraw, occluded-window skip,
`CAMetalDisplayLink`, Metal elevation shadows, SF Mono default) is split out to
v0.5.0-mac.5b. Task 0 split `platform/macos/event_loop.rs` (1,604 lines) into
`platform/macos/event_loop/{mod,pending,input_host,host,view,app_delegate,run}.rs`
and `platform/macos/tests.rs` into `platform/macos/tests/`, behaviour-neutral
with public paths unchanged (new `PendingInput` variants go in
`event_loop/pending.rs` and are applied in `MacHost::apply` in
`event_loop/host.rs`; `define_class!` selectors stay thin delegates in
`event_loop/view.rs`, and Task 6 put its helper bodies in the sibling
`event_loop/view_callbacks.rs` to keep `view.rs` under 1,000 lines). **Shell integration on macOS**: `noriba_pty::PtySpec`
gained `env: Vec<(String, String)>` (empty = unchanged behaviour). Reconnect
rebuilds its launch through the same `App::launch_spec` as `spawn_terminal`
(`App::reconnect_launch_spec`), so a reconnected LoginShell gets exactly its
first spawn's argv + env (pinned by
`app_macos_smoke::reconnect_of_a_dead_login_shell_relaunches_with_the_spawn_env`). Hook files moved to one OS-common
directory `<data_local_dir>/noriba/shell-integration/`
(`shell_integration::hook_dir` / `hook_dir_from` / `write_hook_files{,_to}`,
renamed from `wsl_hook_*` / `write_wsl_hook_files*`; macOS
`~/Library/Application Support/noriba/shell-integration/`, Windows
`%LOCALAPPDATA%\noriba\shell-integration\`; the stale `zdotdir/.zshrc` is
deleted, the old `wsl-hook/` is left alone) holding `bash-rcfile.sh`,
`noriba-integration.zsh` and `zdotdir/.zshenv` (consts `BASH_RCFILE` /
`ZSH_INTEGRATION` / `ZDOTDIR_ZSHENV`). zsh uses a kitty/Ghostty-style
`.zshenv` shim: `ZDOTDIR=<hook>/zdotdir` (+ `NORIBA_USER_ZDOTDIR` when the
user had one) → the shim restores the user's `ZDOTDIR`, sources their
`.zshenv`, and (interactive only) sources `noriba-integration.zsh`, so
`.zprofile` / `.zshrc` / `.zlogin` load in the user's normal order. PS1
marking is p10k / oh-my-zsh robust: `_noriba_precmd` is registered first
(133;D, OSC 7, OSC 0) and moves `_noriba_precmd_mark` back to the **end** of
`precmd_functions` whenever something was added after it, so the idempotent
133;A/B wrap runs after a theme rebuilt PS1 (zsh runs precmd hooks from a
copy of the array, so the reorder takes effect from the next prompt), and a
`zle line-init` fallback (`_noriba_line_init` via `add-zle-hook-widget`,
registered on the first prompt so a plugin's own widget is chained) prints
133;A + 133;B for a prompt that was drawn unmarked. bash starts non-login with
`--rcfile <hook>/bash-rcfile.sh -i` and `NORIBA_BASH_LOGIN=1`, and the rcfile
emulates login startup (`/etc/profile` + the first of `~/.bash_profile` /
`~/.bash_login` / `~/.profile`); scripts are bash 3.2
compatible. The v0.4.6 bash hook's DEBUG trap also fired for the
`PROMPT_COMMAND` entries and emitted a spurious 133;E/C/D on every prompt
(even an empty Enter); a new last `PROMPT_COMMAND` entry
`_noriba_bash_prompt_ready` now re-marks PS1 and arms `_noriba_at_prompt`, so
only the first command after a prompt counts (fixed for WSL too; entries are
newline-joined so a user `PROMPT_COMMAND` ending in `;` stays valid; the
DEBUG-trap status and a user `PROMPT_COMMAND`'s `$?` are preserved via
`extdebug`, review fix `da96d9f`). **Documented limitations** (as in kitty /
Ghostty / VS Code): an `/etc/zshenv` that sets `ZDOTDIR` overrides and defeats
the shim; `exec zsh` inside a session drops the hooks (ZDOTDIR is already
restored); a user DEBUG trap (bash-preexec, atuin) is replaced; with a bash
>= 5.1 array `PROMPT_COMMAND` only element 0 is wrapped; the bash 133;E
`cmd=` holds only the first simple command of `a; b` / `a | b`; bash `bind -x`
widgets (fzf Ctrl-R, atuin) start a fake command; macOS bash login emulation
is non-login (`logout` fails, `~/.bash_logout` is not run, `shopt login_shell`
is off, `$0` is `bash`). `ShellChoice::to_pty_spec` takes a trailing
`hook_dir: Option<&Path>` (`None` = integration off or the hook write
failed; never resolved inside `to_pty_spec`) and dispatches on the login
shell's file name through the pure `login_shell_pty_spec` /
`login_shell_family` (zsh / bash hooked, anything else plain `-l`); the
directory is written once at startup by
`shell_integration::install_hook_files(integration_enabled)` (Windows
`App::new`; macOS `main_macos` → `BootArgs.hook_dir` →
`App::new_macos(.., hook_dir)`; tests pass `None` so nothing touches the real
Application Support) and kept as `App.hook_dir` (`App::hook_dir()`) for every
spawn / Reconnect path. `App::launch_spec` additionally passes the directory
through `shell_integration::hook_dir_if_complete`, so if the hook files were
deleted after startup the spawn / Reconnect falls back to the plain `-l`
login launch instead of pointing `ZDOTDIR` / `--rcfile` at a missing
directory (the startup spawn paths `restore_from_workspace` / first-run do
not go through it yet; roadmap §5.3). Every macOS launch sets
`TERM_PROGRAM=noriba` / `TERM_PROGRAM_VERSION`. The WSL wrapper now exports
`ZDOTDIR` (preserving a user `ZDOTDIR` via `NORIBA_USER_ZDOTDIR`) so WSL zsh
finally reads `~/.zshenv` (behaviour change: WSL zsh now runs with `ZDOTDIR`
unset, i.e. the native default). OSC 7 paths are percent-encoded byte-wise
(`_noriba_urlencode`, `[A-Za-z0-9/._~-]` kept) in both hooks. **Power**:
`platform/macos/power.rs` probes AC/Battery through IOKit
(`IOPSCopyPowerSourcesInfo` / `IOPSGetProvidingPowerSourceType`, pure
`power_source_from_type`; unknown → `PowerSource::Unknown`, 66 ms) at boot
and on `IOPSNotificationCreateRunLoopSource` changes (fed through the
existing `App::set_power_source`, the same setter Windows' `WM_POWERBROADCAST`
uses), and
`WindowState.low_power_mode` (macOS Low Power Mode via
`NSProcessInfo.isLowPowerModeEnabled` + its notification; always false on
Windows) joins the spinner predicate: 500 ms when `!focused && (Battery ||
low_power_mode) && battery_defer_background_ticks` (key name unchanged, now
means "power-saving state"; the decision is the pure
`WindowState::spinner_tick_interval_ms`), wired through
`PendingInput::{PowerSource, LowPowerMode}` and
`App::set_window_low_power_mode`. **Bell / Dock / Finder**: `play_bell_sound` →
`NSBeep`, `flash_taskbar` → `requestUserAttention` informational (one
bounce), `open_reports_folder` → `NSWorkspace` open in Finder (all three
no-ops on `Window::headless()`). **Screens**: `windowDidChangeScreen:` queues
`PendingInput::ScreenChanged` (geometry re-snapshot; a stale layer scale is
re-applied through the existing `BackingChanged` path as a safety net), and
`NSApplicationDidChangeScreenParametersNotification` (received as
`AppDelegate::applicationDidChangeScreenParameters:`) moves a window no screen
can reach (the launch restore's `is_frame_reachable` rule) to the centre of the
primary screen's visible frame at its current size via the pure
`cocoa_geometry::rescue_frame` (native full screen is left to AppKit), then
queues `PendingInput::ScreenParametersChanged`.
**Crash diagnostics**: `TriggerKind::Signal { signal, signal_name,
fault_address, instruction_pointer, backtrace }` (backtrace always empty; the
symbolicated stack lives in the OS `.ips`); a `cfg(unix)` async-signal-safe
handler (`crash/signal_handler.rs`, SIGSEGV/BUS/ILL/FPE/ABRT/TRAP,
`sigaltstack` + `SA_ONSTACK`, chains to the previous handler, then `SIG_DFL` +
re-raise so ReportCrash still writes its `.ips`) hand-builds the JSON into a
fixed buffer from a pre-serialized `PreparedCrashContext`
(`crash/prepared.rs`, swapped through an `AtomicPtr` by
`crash::refresh_prepared_context`, which `crash::apply_settings` and the
`ScreenParametersChanged` apply arm call; replaced contexts are leaked on
purpose); `render_signal_report` output is pinned to parse as a
`CrashReport` by unit tests. libc has no Apple `ucontext_t`, so the handler
reads the arm64 pc through a minimal `#[repr(C)]` mirror
(`DarwinUcontext` / `DarwinMcontext64Head`, layout pinned by a unit test
against the SDK offsets); it creates a missing reports dir with an
allocation-free `mkdir_all`, and on a file-name collision bumps the timestamp
by 1 ms (a suffix would hide the file from `list_pairs`). A subprocess test
(`tests/crash_signal_unix.rs`) re-executes the test binary to crash for real.
`CRASH_IN_PROGRESS: AtomicBool` keeps 1 crash → 1 report across panic → abort:
the panic hook takes it with `crash::claim_crash_in_progress` and enters
`CRASH_ONCE` only when the claim is won (a lost claim never consumes
`CRASH_ONCE`; post-QA fix `83acd69` for a concurrent panic that produced zero
reports), the SEH filter and `mark_crash_in_progress` only store, and the
signal handler swaps it and writes nothing when already set; signal reports
never include action history / PTY output. Because the handler cannot rotate
files (async-signal-safety), `crash::rotate_reports_on_startup` prunes signal
reports at macOS startup. Signal reports also carry no state snapshot and the
process RSS from the last context refresh (may be stale), and a stack overflow
on a thread without an alternate signal stack (GCD / AppKit threads) produces
no JSON (the OS `.ips` still does). Real macOS `SystemEnv`
(`crash/system_env_macos.rs`: sysctl OS version / Darwin major, Metal device
name, `hw.memsize`, Mach resident size, `NSScreen` monitors, DPI =
`backingScaleFactor × 96`). macOS now writes `last_launch.txt` and shows the
startup-crash toast, and a panic shows `CFUserNotificationDisplayAlert`
(thread-independent, no AppKit) with the Windows MessageBox text. New CLI
`--native-crash-test` (both OSes: null `write_volatile` → SEH on Windows,
SIGSEGV on macOS); `--seh-test` stays as the Windows alias (on macOS it only
warns and points at `--native-crash-test`). `--crash-reports` keeps listing an
unparsable report as `<unreadable>` (spec §3-2 proposed skipping; kept
deliberately because the list is a diagnostic CLI — the startup toast path
already skips them) and labels signal reports `Signal`. **DEAD toast**:
`ProcessExitStatus.signal` (recovered from portable-pty 0.8.1's
`"Terminated by {sig}"` Display text by the pure `signal_from_display` in
`noriba-pty/src/native.rs`, since the crate exposes no accessor) flows into `TerminalStatus::Dead { exit_code, signal }` and
`ToastItem::SessionCrash`, and the pure
`noriba_gallery::widgets::crash_toast_subtitle` shows
`Terminated by signal: Segmentation fault: 11`; with no signal the text is
byte-identical (Windows pixel snapshots 0-diff). `ProcessExitStatus` and
`TerminalStatus` are no longer `Copy`. **Known pre-existing issue found in QA
(not a mac.5a regression)**: macOS full-screen apps (vim / less / htop / tmux)
do not scroll because `noriba-terminal` lacks DECSTBM (`CSI r`), IL/DL
(`CSI L/M`), SU/SD (`CSI S/T`), RI/IND (`ESC M/D`) and ICH/DCH (`CSI @/P`);
Windows masks it because ConPTY re-renders the screen (Windows vim verified
OK). Decision: fix on a separate branch as a v0.4.14-equivalent VT fix, before
mac.5b (roadmap §4 / §8). File size: the v0.4.5 "no file ≥ 1,000
lines" state no longer holds — after mac.5a `app/lifecycle.rs` (1,093
lines) and `state/shell_choice.rs` (1,446 lines) exceed the
guideline (several other files already did before mac.5a); a behaviour-neutral
split of those two opens v0.5.0-mac.5b (roadmap §5.3). `NORIBA_REQUIRE_METAL=1 cargo test
--workspace` on macOS: 1655 passed / 0 failed / 0 ignored (mac.4
baseline 1509 + 146), clippy / `cargo check-win` / `cargo check-mac` / fmt
all clean, no `#[allow(dead_code)]` added. Whole-branch review: "With fixes"
(Critical 0 / Important 1 / Minor 6) → one fix wave (`98e15e3`, `e567e31`,
`0d65e43`, `3d0e8d2`, `884b3c0`) → re-review all addressed; per-task fix rounds:
Task 2 (`da96d9f`: bash extdebug DEBUG-trap status + user `PROMPT_COMMAND` `$?`),
Task 3 (`86c3dff`: e2e drain race, `TERM_PROGRAM` assert, English comments),
Task 4 (`8e71561`: honest FFI smoke tests, post-install re-probe,
`kCFRunLoopCommonModes`), Task 8 (`ece6294`: raw errno in handler,
stack-overflow chaining test); post-QA fix `83acd69` (concurrent panic
zero-report) re-reviewed clean. 47-item macOS manual QA (M-1..M-47: 38 pass +
9 N/A — external display M-21..M-24 and M-43, fish M-7, oh-my-zsh / p10k M-4
and M-45, AC↔battery M-12) and 17-item Windows manual QA (W-1..W-17, incl. WSL
zsh `~/.zshenv`, OSC 7 percent-encoding and pixel-snapshot 0-diff) all pass
(`docs/archive/manual-qa/manual-qa-v0.5.0-mac.5a.md`). Next: v0.4.14-equivalent VT scroll-region
fix (separate branch), then v0.5.0-mac.5b.

v0.5.0-mac.5b (2026-09-30 completed, branch `feature/mac-5b-render-polish`; manual QA
passed, power measurements deferred):
macOS render polish and power saving. Task 1 / 2 split `state/shell_choice.rs` and
`app/lifecycle.rs` into `state/shell_choice/` and `app/lifecycle/` (behaviour-neutral,
public paths unchanged; `337ef63` is the "before" build for the measurements). **Frame
stats**: `app/frame_stats.rs` logs `full / partial / skipped_hidden` every 10 s at INFO
(target `noriba_gui::render`) only when `NORIBA_FRAME_STATS=1` (not `RUST_LOG`: the
noriba-gui tracing-subscriber has no env-filter feature and enabling it would add
transitive crates; no line in a 10 s window means 0 frames). **Metal partial frames**:
`MetalBackend::begin_partial_frame` / `open_frame` keep the last presented texture
(`RetainedFrame`), blit it into the new drawable and draw with `LoadAction::Load`, so
only the dirty rect is redrawn; `metal/partial.rs::dirty_to_px` converts the DIP rect to
physical px, `MetalCanvas::push_root_clip` installs an unpoppable root scissor so no
draw escapes the dirty rect, and `MetalCanvas::visible` culls draws outside the scissor;
when there is no retained texture or the size / scale changed the frame falls back to a
full frame (`partial_frame_count` observes the partial ones). **Dirty regions**:
`crates/noriba-gui/src/dirty_region.rs` defines `DirtyRegion {Clean, Partial, Full}`;
`RedrawScheduler::{request_partial, take_dirty}` accumulate it and the macOS
`Window::get_update_rect` takes the dirt (Clean / Full → `None` = full frame, so "Clean"
means full and any unknown redraw trigger is safe by default);
`Window::supports_partial_redraw` is true on macOS and false on Windows (Windows keeps
the v0.4.7 `invalidate_body_rect` path untouched). **Blink**: `app/blink_rect.rs`
(`cursor_cell_rect`, `BLINK_DIRTY_MARGIN_DIP = 2.0`, `App::blink_dirty_rect`) limits a
cursor-blink frame to the cursor cell (2 cells for a wide glyph). **Occlusion**:
`WindowState::{occluded, is_hidden}` (hidden = minimized or occluded),
`App::set_window_occluded`, fed by `windowDidChangeOcclusionState:` →
`PendingInput::Occluded`; Gate 1 (skip Phase B / GPU), the blink park predicate and the
anim tick predicate all use `is_hidden()`, while Phase A keeps running so completion
toasts / Dock bounce / crash reaps survive being hidden. Intended Windows change: the
anim-tick thread now parks while minimized and resumes on restore (QA W-5). **Metal
shadows**: `metal/shadow.rs` (`ShadowStore`, `shadow_quads`, analytic erf shader
`shadow_fragment`) implements `create_shadow` / `draw_shadow`, with
`backend.rs::shadow_spec_key` shared with the D2D backend. **Decisions**: SF Mono stays
off (Menlo kept: SF Mono is not in the `NSFontManager` family list, only the hidden
`.AppleSystemUIFontMonospaced`); `CAMetalDisplayLink` and Apple Silicon specific tuning
went to roadmap §5.3. Invariant to preserve: any new redraw trigger on macOS goes
through `RedrawScheduler::request` (full) unless it is provably limited to a rect —
never call `request_partial` for content that PTY output can change. Files over the
1,000-line guideline: `metal/canvas.rs` (1,107 lines) is now tracked in roadmap §5.3.
Newly found pre-existing bug (roadmap §5.3): after a reflowing resize a cursor on the
continuation cell of a wide glyph shifts one column right. **Final-review fix wave
(force-full rule)**: `app/frame_policy.rs` (`FramePolicy`) is the one decision point for
state `App::render` changes without a matching request. Invariant to preserve: a frame is
partial only if nothing but the blink requested it AND the frame fed no PTY bytes, reaped
no session, is not following a frame that drew a time-driven visual (bell overlay, a
MainTerminal status label incl. the 3 s residual one, hover / gradient / modal
animation), and no earlier frame failed after taking dirt (sticky, cleared by the next
successful full present; a hidden / `SyncPending` render keeps it). `get_update_rect` is
still called exactly once per render; a forced frame counts as Full in frame stats; the
rule is applied only when `Window::supports_partial_redraw()` (Windows' update-region
clip is unchanged). `Session::pump` returns `PumpOutcome { bytes_fed, hit_budget }`;
when a session used its whole 64 KiB budget `render` re-requests a frame so a backlog
keeps draining. On Windows that re-request is a no-op: `wnd_proc` calls `ValidateRect`
after `DispatchOp::Paint`, which also clears an `InvalidateRect` made inside `render`
(as it already did for the spinner / bell self-invalidates), so Windows behaviour is
unchanged and a > 64 KiB backlog there still drains only on the next wake
(pre-existing). `reap_exited_sessions` and the paste path (`send_as_paste` pumps) feed the
policy too. Any new code that pumps a session or changes on-screen state by time alone
must feed `FramePolicy`. M1: `RetainedFrame::size_px` is the drawn texture's own size
and `open_frame` skips the blit (full frame) when the retained and new drawable
textures differ in size (Metal aborts on a mismatched `copyFromTexture`).
QA fix (pre-existing since v0.4.2, surfaced on macOS): `NativePty`'s reader thread
flips `alive = false` on EOF, usually before the child waiter has stored the exit
status, so a clean `exit` was reaped as a crash (Reconnect / Delete toast) and closed
on the next frame with the toast left behind. `reap_exited_sessions` now waits for the
status through the pure `app/exit_reap.rs::exit_decision` (`EXIT_STATUS_GRACE` = 2 s,
then Dead with an unknown code; the start instant lives in `App.exit_pending_since`,
cleared on Reconnect), and `AppState::forget_terminal_notifications` drops a
terminal's SessionCrash toasts, completion toasts and unread badges whenever it is
closed or its project is deleted (StartupCrash toasts stay). Invariant to preserve:
never classify an exit from `is_alive()` alone — wait for `exit_status()`.
`NORIBA_REQUIRE_METAL=1 cargo
test --workspace` on macOS 1833 passed / 0 failed / 1 ignored (baseline 1773), fmt /
clippy / `cargo check-win` / `cargo check-mac` clean at every task; new test files
`crates/noriba-gui/tests/partial_redraw_macos.rs` and `tests/session_exit_race.rs`.
Manual QA by 洋一郎さん (2026-09-30): macOS M-1..M-14 / M-16..M-19 and Windows
W-1..W-5 all pass (the QA found the exit-toast bug above, re-checked as M-19); M-15 and
the power measurements (S1..S5) were deferred (`docs/archive/manual-qa/manual-qa-v0.5.0-mac.5b.md`).

## Authoritative documents (full list at the time of the move)

Authoritative roadmap: `docs/superpowers/specs/2026-09-16-noriba-roadmap-v2.md`
(2026-09-25 revision).

Authoritative documents (read these before touching architecture):
- Design: `docs/superpowers/specs/2026-09-05-noriba-design.md`
- UI Reset (P0–P5) design: `docs/superpowers/specs/2026-09-11-noriba-ui-reset-design.md`
- P3 composition plan (current pipeline): `docs/superpowers/plans/2026-09-14-noriba-ui-reset-p3-composition.md`
- v0.3.3 design (Modal foundation + Project CRUD): `docs/superpowers/specs/2026-09-16-noriba-v0.3.3-project-crud-design.md`
- v0.3.4 design (window geometry): `docs/superpowers/specs/2026-09-17-noriba-v0.3.4-window-geometry-design.md`
- v0.3.5 design (external file drag-and-drop): `docs/superpowers/specs/2026-09-17-noriba-v0.3.5-drag-drop-design.md`
- v0.3.6 design (keyboard shortcuts + ShellPickerModal): `docs/superpowers/specs/2026-09-18-noriba-v0.3.6-shortcuts-design.md`
- v0.3.7 design (caret display improvements): `docs/superpowers/specs/2026-09-18-noriba-v0.3.7-caret-display-design.md`
- v0.4.0 design (terminal settings modal): `docs/superpowers/specs/2026-09-18-noriba-v0.4.0-terminal-settings-design.md`
- v0.4.1 design (sidebar auto-expand): `docs/superpowers/specs/2026-09-19-noriba-v0.4.1-sidebar-auto-expand-design.md`
- v0.4.2 design (session crash recovery): `docs/superpowers/specs/2026-09-19-noriba-v0.4.2-session-crash-recovery-design.md`
- v0.4.3 design (terminal naming rules & cwd sync): `docs/superpowers/specs/2026-09-19-noriba-v0.4.3-terminal-naming-design.md`
- v0.4.4 design (bell notification): `docs/superpowers/specs/2026-09-20-noriba-v0.4.4-bell-notification-design.md`
- v0.4.5 design (codebase refactoring): `docs/superpowers/specs/2026-09-21-noriba-v0.4.5-refactoring-design.md`
- v0.4.6 design (shell integration OSC 133): `docs/superpowers/specs/2026-09-22-noriba-v0.4.6-shell-integration-design.md`
- v0.4.6 补正設計 (WSL rcfile / ZDOTDIR): `docs/superpowers/specs/2026-09-23-noriba-v0.4.6-wsl-rcfile-design.md`
- v0.4.7 design (power & battery optimization): `docs/superpowers/specs/2026-09-23-noriba-v0.4.7-power-optimization-design.md`
- v0.4.8 design (crash diagnostics): `docs/superpowers/specs/2026-09-24-noriba-v0.4.8-crash-diagnostics-design.md`
- v0.4.9 design (Windows GUI subsystem): `docs/superpowers/specs/2026-09-25-noriba-v0.4.9-gui-subsystem-design.md`
- v0.4.10 design (keyboard shortcut mnemonic redesign): `docs/superpowers/specs/2026-09-25-noriba-v0.4.10-shortcut-mnemonic-design.md`
- v0.5.0-mac.0 spec (macOS tech PoC): `docs/superpowers/specs/2026-09-25-noriba-v0.5.0-mac.0-poc-design.md`
- v0.5.0-mac.0 plan: `docs/superpowers/plans/2026-09-25-noriba-v0.5.0-mac.0-poc.md`
- v0.5.0-mac.0 findings: `docs/superpowers/spikes/2026-09-25-macos-tech-poc-findings.md`
- v0.5.0-mac.0 decision: `docs/superpowers/spikes/2026-09-25-macos-poc-gate-decision.md`
- v0.5.0-mac.0 per-spike notes: `docs/superpowers/spikes/mac-poc-notes/spike-{01..07}.md`
- macOS overall design (2026-09-23): `docs/superpowers/specs/2026-09-23-noriba-macos-support-design.md`
- v0.5.0-mac.1a design (macOS foundation + cross-check gate): `docs/superpowers/specs/2026-09-26-noriba-v0.5.0-mac.1a-foundation-design.md`
- v0.5.0-mac.1a plan: `docs/superpowers/plans/2026-09-26-noriba-v0.5.0-mac.1a-foundation.md`
- v0.5.0-mac.1b design (render abstraction): `docs/superpowers/specs/2026-09-26-noriba-v0.5.0-mac.1b-render-abstraction-design.md`
- v0.5.0-mac.1b plan: `docs/superpowers/plans/2026-09-26-noriba-v0.5.0-mac.1b-render-abstraction.md`
- v0.5.0-mac.2 design (macOS initial integration): `docs/superpowers/specs/2026-09-27-noriba-v0.5.0-mac.2-initial-integration-design.md`
- v0.5.0-mac.2 plan: `docs/superpowers/plans/2026-09-27-noriba-v0.5.0-mac.2-initial-integration.md`
- v0.5.0-mac.2 IME design: `docs/superpowers/specs/2026-09-27-noriba-v0.5.0-mac.2-ime-design.md`
- v0.5.0-mac.2 IME plan: `docs/superpowers/plans/2026-09-27-noriba-v0.5.0-mac.2-ime.md`
- v0.5.0-mac.3 design (GUI core integration, Rev.2): `docs/superpowers/specs/2026-09-28-noriba-v0.5.0-mac.3-gui-core-design.md`
- v0.5.0-mac.3 plan: `docs/superpowers/plans/2026-09-28-noriba-v0.5.0-mac.3-gui-core.md`
- v0.5.0-mac.4 design (Cocoa UX + IME clause segmentation): `docs/superpowers/specs/2026-09-28-noriba-v0.5.0-mac.4-cocoa-ux-design.md`
- v0.5.0-mac.4 plan: `docs/superpowers/plans/2026-09-28-noriba-v0.5.0-mac.4-cocoa-ux.md`
- v0.5.0-mac.5a design (feature parity at the OS boundary): `docs/superpowers/specs/2026-09-29-noriba-v0.5.0-mac.5a-feature-parity-design.md`
- v0.5.0-mac.5a plan: `docs/superpowers/plans/2026-09-29-noriba-v0.5.0-mac.5a-feature-parity.md`
- v0.5.0-mac.5b design (render polish): `docs/superpowers/specs/2026-09-30-noriba-v0.5.0-mac.5b-render-polish-design.md`
- v0.5.0-mac.5b plan: `docs/superpowers/plans/2026-09-30-noriba-v0.5.0-mac.5b-render-polish.md`
- v0.4.14 design (VT scroll region): `docs/superpowers/specs/2026-09-30-noriba-v0.4.14-vt-scroll-region-design.md`
- v0.4.14 plan: `docs/superpowers/plans/2026-09-30-noriba-v0.4.14-vt-scroll-region.md`
- v0.4.15 design (mouse-only copy / paste): `docs/superpowers/specs/2026-09-30-noriba-v0.4.15-mouse-clipboard-design.md`
- v0.4.15 plan: `docs/superpowers/plans/2026-09-30-noriba-v0.4.15-mouse-clipboard.md`
- v0.4.16 design (QA automation: manifests + `cargo xtask qa`): `docs/superpowers/specs/2026-09-30-noriba-v0.4.16-qa-automation-design.md`
- v0.4.16 plan: `docs/superpowers/plans/2026-09-30-noriba-v0.4.16-qa-automation.md`
- v0.4.17 design (Windows OS event synthesis): `docs/superpowers/specs/2026-10-01-noriba-v0.4.17-windows-event-synthesis-design.md`
- v0.4.17 plan: `docs/superpowers/plans/2026-10-01-noriba-v0.4.17-windows-event-synthesis.md`
- v0.4.18 design (macOS OS event synthesis + Metal snapshot): `docs/superpowers/specs/2026-10-01-noriba-v0.4.18-macos-event-synthesis-design.md`
- v0.4.18 plan: `docs/superpowers/plans/2026-10-01-noriba-v0.4.18-macos-event-synthesis.md`
- v0.4.19 design (native modal windows, Rev.2): `docs/superpowers/specs/2026-10-02-noriba-v0.4.19-native-modal-window-design.md`
- v0.4.19 plan: `docs/superpowers/plans/2026-10-02-noriba-v0.4.19-native-modal-window.md`
- v0.4.20 design (macOS modal sheets): `docs/superpowers/specs/2026-10-05-noriba-v0.4.20-macos-native-modal-window-design.md`
- v0.4.20 plan: `docs/superpowers/plans/2026-10-05-noriba-v0.4.20-macos-native-modal-window.md`
- v0.4.21 design (single instance, Rev.2): `docs/superpowers/specs/2026-10-05-noriba-v0.4.21-single-instance-design.md`
- v0.4.21 plan: `docs/superpowers/plans/2026-10-05-noriba-v0.4.21-single-instance.md`
- v0.5.0-mac.6 design (local app bundle): `docs/superpowers/specs/2026-10-06-noriba-v0.5.0-mac.6-app-bundle-design.md`
- v0.5.0-mac.6 plan: `docs/superpowers/plans/2026-10-06-noriba-v0.5.0-mac.6-app-bundle.md`
- QA migration ledger: `docs/qa/migration-ledger.md`
- Manual QA: `docs/archive/manual-qa/manual-qa-v0.3.0.md`, `docs/archive/manual-qa/manual-qa-v0.3.3.md`, `docs/archive/manual-qa/manual-qa-v0.3.4.md`, `docs/archive/manual-qa/manual-qa-v0.3.5.md`, `docs/archive/manual-qa/manual-qa-v0.3.6.md`, `docs/archive/manual-qa/manual-qa-v0.3.7.md`, `docs/archive/manual-qa/manual-qa-v0.4.0.md`, `docs/archive/manual-qa/manual-qa-v0.4.1.md`, `docs/archive/manual-qa/manual-qa-v0.4.2.md`, `docs/archive/manual-qa/manual-qa-v0.4.3.md`, `docs/archive/manual-qa/manual-qa-v0.4.4.md`, `docs/archive/manual-qa/manual-qa-v0.4.5.md`, `docs/archive/manual-qa/manual-qa-v0.4.6.md`, `docs/archive/manual-qa/manual-qa-v0.4.7.md`, `docs/archive/manual-qa/manual-qa-v0.4.8.md`, `docs/archive/manual-qa/manual-qa-v0.4.9.md`, `docs/archive/manual-qa/manual-qa-v0.4.10.md`, `docs/archive/manual-qa/manual-qa-v0.4.11.md`, `docs/archive/manual-qa/manual-qa-v0.4.13.md`, `docs/archive/manual-qa/manual-qa-v0.4.14.md`, `docs/archive/manual-qa/manual-qa-v0.4.15.md`, `docs/archive/manual-qa/manual-qa-v0.5.0-mac.1a.md`, `docs/archive/manual-qa/manual-qa-v0.5.0-mac.1b.md`, `docs/archive/manual-qa/manual-qa-v0.5.0-mac.2.md`, `docs/archive/manual-qa/manual-qa-v0.5.0-mac.3.md`, `docs/archive/manual-qa/manual-qa-v0.5.0-mac.4.md`, `docs/archive/manual-qa/manual-qa-v0.5.0-mac.5a.md`, `docs/archive/manual-qa/manual-qa-v0.5.0-mac.5b.md`

## v0.4.22 enclosed-character rendering (2026-10-05 completed, tag `v0.4.22`)

The first release completed under the Gate 1 + Gate 2 rule (no manual QA). Gate 1:
macOS `577a7b9` and Windows `906441f` (results-only diff) 11/11 gates each, Windows
2,235 passed / 0 failed / 7 ignored; `qa merge` / `qa status v0.4.22` exit 0. Gate 2:
whole-branch review "With fixes" -> fixed; a follow-up review of the Metal test
(`577a7b9`) and the manual-QA policy change found no code defect. The policy change
(`caf44f1`, xtask + docs) and a doc fix (`1c03678`) landed after the records, by
洋一郎さん's choice to avoid a second macOS run; their tests passed in the Windows
`qa run --gates lint,build,test,link` (2,237 / 0 / 7), and a HEAD-vs-records warning
for `qa status` is in roadmap §5.3.

Ambiguous enclosed alphanumerics (U+2460..U+24FF, U+2776..U+2793) retain
one terminal cell so shell/CLI cursor positions stay aligned. The shared
GridPainter horizontally compresses their fallback glyphs into that cell,
disables glyph wrapping, and restores the incoming canvas transform after
each draw. CJK enclosed symbols retain their existing two-cell width;
box drawing and emoji width rules are unchanged. Known limitation: the 0.5 scale is
fixed, so a font whose own enclosed glyphs are one cell wide (e.g. Iosevka) draws them
at half width (measuring the glyph advance is roadmap §5.3). QA items: VT-014,
RENDER-018/019 (automated), RENDER-020 (real-shell/font visual checks).
Windows NativePty also sends non-ASCII BMP input as explicit Win32 Unicode
character events: legacy ConPTY UTF-8 reverse mapping can turn enclosed
characters into virtual Alt keys that agy ignores. An ESC immediately before
such a character is itself encoded so Alt text keeps its prefix. Supplementary
scalars retain UTF-8; unix PTYs remain byte-transparent. VT-015 checks real
console keys and VT byte roundtrips. Invariant to preserve: once ConPTY has
parsed one win32-input-mode sequence it no longer flushes an unfinished VT
introducer at the end of the input (a lone ESC is dropped; Alt+`]` / `P` even
open a string state that swallows later typing), so `NativePty` keeps a
per-session `win32_input_sent` flag and, while it is set, sends a trailing ESC
run as `ESC[27;1;27;1;0;1_` Escape key events, a trailing ESC + one of
`[ ] O P X ^ _` as an Alt character event and a trailing ESC DEL as Alt+VK_BACK
(`split_pending_tail`); sessions that
never sent BMP text are byte-unchanged (VT-016). The optional WSL check is:
`cargo test -p noriba-pty --test conpty_unicode_input unicode_paste_and_meta_text_round_trip_through_wsl -- --ignored --exact`.
Windows pixel regression tests cover 100/150/200% DPI; shared command
assertions cover preview transforms and cursor restamping, and RENDER-021
(`noriba-render/tests/metal_enclosed_char_render.rs`, macOS) proves on real Metal
pixels that the glyphs are drawn whole inside one cell at scales 1 and 2. Real-shell
line editing is left to dogfooding (RENDER-020, manual, optional).

Windows Alt keys now reach the shell (pre-existing since v0.3.6: v0.4.10's
"Alt passthrough" only removed the Alt shortcuts, while `route_key` dropped
every non-shortcut `WM_SYSKEYDOWN` and `WM_SYSCHAR` was left to
`DefWindowProc`). `wnd_proc` (and `modal_wnd_proc`) forward `WM_SYSCHAR` to
`InputRouter::on_sys_char`, which sends a printable character through the
shared `on_meta_scalar` (`ESC` + char); keys without a character (Alt+Backspace
/ Enter / arrows / Home, F10) are encoded from the syskey with their
modifiers, and their control-character `WM_SYSCHAR` is dropped so nothing is
sent twice. Alt+F4 is never sent, and no Alt key reaches the shell while a
modal is open. Alt+Space now sends `ESC SP` (it used to be swallowed as
`SC_KEYMENU`). `wnd_proc` drops an Alt-held navigation syskey without the
extended-key bit (NumLock-off numpad digits of an Alt+0233 code) before the
router, so Alt-code entry sends only its composed WM_CHAR; NumLock-on
`VK_NUMPAD0..9` produce no WM_SYSCHAR. The same drop also discards Alt+arrows from a
sender that leaves the extended-key bit off (some RDP / VNC clients, AutoHotkey
`SendInput` without `KEYEVENTF_EXTENDEDKEY`): accepted trade-off. KEY-014 (auto, incl. a
posted keydown through the real `TranslateMessage`) / KEY-015 (manual, real keyboard).
Known limitation of the ConPTY input path: every win32-input-mode event noriba writes
is key-down only (no key-up); `ReadKey` / readline / VT readers are fine, but a console
app that tracks key-up through `ReadConsoleInput` sees keys that never come up.

## v0.4.23 attention state (2026-10-06 completed, tag `v0.4.23`)

Completed under the Gate 1 + Gate 2 rule. Gate 1: Windows `da67131` 11/11 gates
(2,320 passed / 0 failed / 7 ignored) and macOS `a253d01` (results-only diff); `qa merge` /
`qa status v0.4.23` report 0 automated problems. Gate 2: whole-branch review "With fixes"
(a title-sourced wait that never cleared without OSC 133 D; the amber bar overhanging the row
corner) -> one fix wave -> scoped re-review, all addressed. Spec risk R2 (does a native Windows
Codex get focus reports through ConPTY) was confirmed on a real machine (✋ and its BEL).

A terminal that is waiting for the user (an AI agent at a permission prompt or
done with its turn) is marked "waiting": an amber ✋ badge, an amber fill + bar
on an inactive Sidebar row, an amber border on an inactive PreviewCard, and
`✋ Waiting for input — Nm` in the MainTerminal header (before Running).
`noriba-terminal` parses OSC 9 (not its numeric `9;N` subcommands), OSC
777;notify and OSC 99 (one notification per kitty id) into
`Terminal::take_notifications` (a BEL that terminates an OSC is not counted as a
bell, as before; a test pins it), and DECSET 1004 (focus reporting) is tracked (`ESC[I` / `ESC[O`). `noriba_gui::attention`
holds the pure `classify` (Claude Code / Codex / Gemini CLI window titles ->
working / waiting / unknown), the `tracker` (enter on a waiting title, a
working-to-unknown title, a notification or an agent's BEL; keep the start time;
exit on a working title, OSC 133 D, or user input - input ends a wait of any
source unless the current title still classifies as waiting, so an agent that
exits without OSC 133 D does not leave ✋ behind once the shell retitles; a shell
that never retitles keeps the agent's waiting title, so ✋ stays until a working
title or OSC 133 D arrives; 2026-10-07: a terminal becoming looked at - it turns active while
the window is focused, or the window comes back with it active - acknowledges its wait of any
source (`AttentionTracker::acknowledge`, run by `App::acknowledge_newly_seen_wait` before the
frame's cues, so a cue arriving as the user looks stays; the unchanged title never re-enters,
a new notification or BEL does; a wait that starts on the terminal already in front of the user
stays until input or the agent moves on) and `jump`. `AppState::attention` holds the waiting terminals.
Antigravity CLI sets no title by default and sends `OSC 9` only with
`notifications: true` in `~/.gemini/antigravity-cli/settings.json` (known
limitation: otherwise it is not detected; its approval prompt sends nothing).
Badges are colour emoji, right to left 👻 (DEAD, 16px slot in the gallery) 🔺 ✋
🔊 ⏳; a waiting terminal hides ⏳ and 🔊 at display time
(`TerminalBadges::stack`). `Ctrl+Shift+J` / `⌘J` activates the next waiting
terminal oldest-first across projects (expanding its project, wrapping; the terminal jumped to
is acknowledged like any activation, so repeated jumps walk the remaining waits; ignored under a
modal). Entering a wait in the background
requests one taskbar flash / Dock bounce. Sessions that enable DECSET 1004
receive focus reports on window focus and active-terminal changes; on Windows
every session gets them, because ConPTY itself sends `?1004h` at startup (spec
R5 / §2.3).
Invariants to preserve:
- Titles are read live through `Terminal::title()`, never `take_title_update`
  (that one is consumed by the naming code).
- BELs are drained exactly once per frame by `take_session_bells`; the bell
  still sounds for a waiting terminal, but it gets no unread bell badge.
- `run_notification_syncs` is the single Phase A entry for the attention /
  notification / focus-report pipeline; OSC 133 D is applied last, so a finish
  in the same observation wins over a title entry.
- Dead sessions are skipped (the Dead transition clears an existing wait, queued
  cues never re-enter), and Reconnect reseeds the tracker and resets 1004.
- Each focus report is one `send` (ESC[I / ESC[O); ConPTY passes them through
  after Unicode input.
- QA: `docs/qa/attention.toml` ATTN-001..011 (ATTN-010 / 011 manual, optional).

## v0.4.24 menu bar + About (2026-10-06 completed, tag `v0.4.24`)

Completed under the Gate 1 + Gate 2 rule. Gate 1: Windows `c03ad69` 11/11 gates
(2,346 passed / 0 failed / 7 ignored) and macOS `8122e12` 11/11 gates (2,317 / 0 / 3; the
commits differ only in the results file); `qa merge` / `qa status v0.4.24` report 0 automated
problems. Gate 2: whole-branch review "With fixes" (the About commit went stale after
`git gc` packed the branch ref, because nothing build.rs watched changed) -> one fix wave
-> scoped re-review, all addressed.

- The Windows menu bar is `WINDOWS_MENU` (File / Edit / View / Help) translated by
  `platform/windows/menu.rs`; every item id is `MenuCommand::tag()`. Mouse only.
- `WM_COMMAND` (HIWORD 0, lparam 0) -> `DispatchOp::MenuCommand` -> `Runner` ->
  `App::dispatch_menu`; `WM_INITMENUPOPUP` (not the system menu) greys items through
  `App::menu_item_enabled`.
- Invariants: no accelerator table; `SC_KEYMENU` stays swallowed (the keyboard never opens
  the menu, Alt / F10 go to the shell); test windows get a menu only through
  `Window::test_install_menu`; `adjust_client_to_outer` takes `has_menu`. A placement saved
  by v0.4.23 restores a client area one menu-bar height shorter once (the outer rect is kept).
- About is `ModalForm::About { info: AboutInfo }`, drawn as a one-button `Confirm` view (own
  modal window on Windows, sheet on macOS). `NORIBA_GIT_COMMIT` comes from `build.rs` (short
  hash, no dirty marker; build.rs watches `HEAD`, `packed-refs`, the branch ref and `logs/HEAD`,
  each only if it exists, so a commit after `git gc` still reruns it); pixel scenes (`modal-about`, `modal-window-about`) use a fixed
  `AboutInfo` (blessed on both OSes). The pixel harness panics at the first scene missing from
  the baseline, so before a `qa bless` compare against a copy of the baseline plus the new
  scenes to be sure every existing scene is still 0-diff.
- QA: `docs/qa/windows-events.toml` WEV-013..017, `docs/qa/modal-window.toml`
  MODAL-051..052, MENU-004 / MENU-014 retitled. WEV-016 proves only that `SC_KEYMENU` / F10
  sends return without opening anything; that a real window never enters the menu loop is the
  manual WEV-017.

## v0.5.0-mac.6 local app bundle (2026-10-06 completed)

Completed under the Gate 1 + Gate 2 rule; the tag `v0.5.0-mac.6` is not created yet. Gate 1:
macOS `9d8dd29` 11/11 gates (205 items pass, 2,350 passed / 0 failed / 3 ignored) and Windows
`b86d7d8` 11/11 gates (2,371 / 0 / 7); the commits differ only in the results file, and
`qa merge` / `qa status v0.5.0-mac.6` report 0 automated problems (no `--allow-mixed`). Gate 2:
whole-branch review "With fixes" (Important 1: the no-entitlements test could never fail because
codesign prints `[Key]`, not XML - now `--xml` plus a negative self-check test, and `verify`
rejects entitlements; Minor: the running check failed open, README `xattr -dr`, roadmap status,
a test comment) -> one fix wave -> re-review clean. A real install was done on 2026-10-06
(`/Applications/noriba.app`, ad-hoc, `flags=0x10002(adhoc,runtime)`, version 0.4.24).

- `cargo xtask bundle [--install] [--sign <identity>]` (`xtask/src/bundle/{mod,plist,icon,sign,install}.rs`)
  builds `target/bundle/noriba.app`: release build assembled in `.noriba.app.tmp`, then renamed;
  Info.plist (`rocks.tably.noriba`, `LSMinimumSystemVersion` 14.0, version = noriba-gui's Cargo
  version without a pre-release suffix); `.icns` from `crates/noriba-gui/assets/noriba-1024.png`
  via `sips` + `iconutil`; `codesign --force --sign <id> --options runtime`, no `--deep`, NO
  entitlements; `verify` = `codesign --verify --strict` + hardened-runtime flag + no entitlements
  (`codesign -d --entitlements - --xml`). Identity: `--sign` -> `NORIBA_CODESIGN_IDENTITY` ->
  ad-hoc (blank = unset). A rebuild refuses while noriba runs from `target/bundle`.
- `--install`: recovers leftovers (`.noriba.app.new` removed; a stranded `.noriba.app.old` restored
  when `noriba.app` is missing); refuses when `/Applications/noriba.app/Contents/MacOS/noriba` is
  running (exact canonical path via `proc_listallpids` + `proc_pidpath`; failing to tell = refusal)
  or when the existing bundle id is not `rocks.tably.noriba` or unreadable; `ditto` to
  `.noriba.app.new`, old renamed to `.noriba.app.old`, new renamed in, rollback on failure, `.old`
  deleted; `lsregister -f`; never launches, never sudo. Exit codes 0 / 1 (failure) / 2 (usage,
  non-macOS).
- LANG: a Finder / Dock launch gets no `LANG` from launchd. `noriba_gui::locale::default_lang` (pure)
  + `platform::macos::locale::{apple_locale, locale_exists, boot_lang}`: when LANG / LC_ALL /
  LC_CTYPE are all unset or empty, login shells get `LANG=<AppleLocale before @>.UTF-8` if
  `/usr/share/locale/<that>` exists, else `en_US.UTF-8`; `AppleLocale` is read with
  `CFPreferencesCopyAppValue` (not `NSLocale.currentLocale`). Computed once in `main_macos` ->
  `BootArgs.lang` -> `App.lang` (`App::lang()`) -> `ShellChoice::to_pty_spec(.., hook_dir, lang)` ->
  `login_shell_pty_spec(.., lang)`; every spawn path (restore, first run, new terminal, Reconnect
  via `launch_spec`) gets it; tests and Windows pass `None`.
- Invariants to preserve: never attach entitlements to the bundle (spec 1.4; `verify` rejects
  them); `--install` must never delete or replace an app it cannot identify as noriba or that is
  running; a new spawn path passes `App.lang`.
- QA: `docs/qa/app-bundle.toml` BUNDLE-001..010 auto, BUNDLE-011..014 manual (Finder LANG /
  Japanese, self-signed TCC persistence, icon + version, hardened-runtime behaviour), optional.
- Known limits: ad-hoc signing loses TCC privacy permissions on every reinstall (the README shows
  how to make a self-signed code-signing certificate); not notarized (Gatekeeper on other Macs,
  `xattr -dr com.apple.quarantine`); AppleLocale values with a script part (e.g. `zh-Hans_CN`) fall
  back to `en_US.UTF-8`; CI (GitHub Actions) and GitHub Releases moved to roadmap Backlog 5.3.

## v0.5.1 sidebar collapse (2026-10-08 completed)

Spec `docs/superpowers/specs/2026-10-08-noriba-v0.5.1-sidebar-collapse-design.md`, plan
`docs/superpowers/plans/2026-10-08-noriba-v0.5.1-sidebar-collapse.md`, branch
`feature/v0.5.1-sidebar-collapse`. Implemented in 9 tasks. Completed 2026-10-08 under the Gate 1 + Gate 2 rule: Gate 1 =
`docs/qa/results/v0.5.1-*.json` (Windows `46c0554`, macOS `31f5faa`, only the records differ),
`qa status v0.5.1` 0 problems; `noriba-gui` / `noriba-viewer` bumped to 0.5.1; tag `v0.5.1`.

- The rail: `SidebarRail` (`noriba-gallery/src/widgets/sidebar_rail.rs`), 48 DIP wide. One
  rounded-square cell per project (the first visible grapheme of the name), terminal circles
  under expanded projects carrying the most urgent badge of the stack (or a dot), a separator
  between projects but not after the last. The cells reuse the expanded rows' `WidgetId`s
  (`SidebarProject` / `TerminalListItem`), so activation goes through the same dispatch.
- Toggles: `Ctrl+Shift+B` (Windows scheme) / `Cmd+B` (Mac scheme) through the shortcut table and
  the router (also from the focused viewer page), the `«` button in the expanded header and `»`
  in the rail header, and View > Toggle Sidebar on both OSes (Windows menu tag 13, last in View).
- Persistence: `workspace.toml` `sidebar_collapsed` (default false); collapsing never changes
  `sidebar_width`, so expanding restores the previous width and grid.
- `Sidebar::MIN_WIDTH_PX` 200 -> 216 so "PROJECTS" fits beside the three header buttons; a
  restored `sidebar_width` is clamped to 216..=500 (non-finite -> 288) and the splitter shares
  the limits.
- No splitter while collapsed (no hit, no cursor, no drag); a toggle during a drag ends it.
- QA: `docs/qa/sidebar.toml` SIDEBAR-001..011 auto, SIDEBAR-012 manual (hover tints with a real
  mouse), and MEV-040 in `docs/qa/macos-events.toml` (Cmd+B toggles exactly once through
  AppKit). Pixel baselines: Windows re-blessed at `e85d27e`; macOS: compared and re-blessed on
  the Mac host before its Gate 1 record.
- Deferred: sidebar scrolling (expanded and rail) is a roadmap section 5.3 item.
- Fix (whole-branch review): Windows letter shortcuts no longer leak their `WM_CHAR` to the shell
  (Ctrl+Shift+B sent 0x02; this also fixes the v0.5.0 Ctrl+Shift+E leak of 0x05). The router's
  one-shot `swallow_next_char` became `swallow_char: Option<u16>`: a handled Ctrl+Shift+letter
  (Windows scheme) expects `vk - 0x40`, only that unit is dropped, and the expectation is cleared
  by the next `on_char` or routed keydown, so a layout without a `WM_CHAR` never loses a key.
  Digit shortcuts are not covered: Ctrl+Shift+6 still sends 0x1E (Ctrl+^) to the shell, which
  predates v0.5.1 and is a roadmap section 5.3 item.
- Gate 2 (opus whole-branch review, 2026-10-08): "With fixes" (Critical 0 / Important 2 /
  Minor 6, no code defect). Fixed: three `auto` rows over-claimed (SIDEBAR-007's circle-corner
  miss is now proven in the app by `rail_terminal_circle_corners_are_not_hits_in_the_app`, since
  `draw_sidebar_rail` registers its own hits; SIDEBAR-006 no longer claims the dot and SIDEBAR-001
  no longer claims the modal's `WM_CHAR` path), the WM_CHAR expectation is armed before a
  shortcut acts (as the clipboard chords already were), and the seam is renamed
  `test_char_expectation_pending`. Tracked in roadmap section 5.3: the digit shortcuts leak 0x00
  (US Ctrl+Shift+2) as well as 0x1E, the rail's overflowing hover paints outside the card,
  Windows clipboard chords accept AltGr (pre-existing), and `router.rs` is 1,009 lines.

## v0.5.2 OS notifications (2026-10-09 completed)

Spec `docs/superpowers/specs/2026-10-09-noriba-v0.5.2-os-notifications-design.md`, plan
`docs/superpowers/plans/2026-10-09-noriba-v0.5.2-os-notifications.md`, branch
`feature/v0.5.2-os-notifications`. Windows (Tasks 0-7, 9) and macOS (Task 8) passed a manual
smoke on 2026-10-09. Completed 2026-10-09 under the Gate 1 + Gate 2 rule: Gate 2 = the
whole-branch review below; Gate 1 = `docs/qa/results/v0.5.2-*.json` (Windows `3c6032f`, 11/11
gates, 2,726 passed / 0 failed / 10 ignored; macOS `b9ae0a4`, 11/11 gates, 2,710 passed / 0
failed / 5 ignored; only the records differ), `qa merge` / `qa status v0.5.2` 0 problems. The
first Windows run of the second record hit the known `viewer_exit_windows` WebView2 flake
(roadmap §5.3) and was discarded and re-run. `noriba-gui` / `noriba-viewer` bumped to 0.5.2;
tag `v0.5.2`.

- What it does: when a terminal starts waiting for input (the v0.4.23 attention state) and it is
  in the background, or noriba itself is, an OS notification shows `<project> / <terminal>` and
  the agent's message (`Waiting for input` when there is none). A later body replaces it, a click
  jumps to the terminal and brings noriba forward, and it is removed when the wait ends, the
  terminal closes or noriba quits.
- Text: OSC 9 / 777 / 99 now keep their title and body (4 KB cap, base64 `e=1` dropped); the
  notification text is sanitized and capped at 200 grapheme clusters; Hide Message always shows
  the fallback.
- Planner: `os_notify::OsNotifyPlanner` decides everything from `AppState::attention` diffs, run
  last in `run_notification_syncs`; removal on every exit path falls out of the diff. Platforms
  only show / remove / report clicks (`Window::apply_os_notifications` /
  `on_os_notification_clicked`).
- Settings: `[notification] os_notifications = true` and `os_notifications_hide_body = false`
  (`#[serde(default)]`, schema version unchanged), two buttons in Terminal Settings plus a hint
  line when the platform is unavailable.
- Windows: toasts through WinRT `ToastNotifier` under the AUMID `rocks.tably.noriba`, written to
  HKCU on every boot (the icon PNG goes to `<data_local_dir>/noriba/notification-icon.png`); Tag =
  terminal id, Group = `noriba-<instance key>`; no process AUMID and no COM initialisation for
  notifications. Test windows only record commands.
- Task 0 probe facts: a registry AUMID alone gives a toast with the app name and icon; the
  `Activated` callback arrives on a WinRT worker thread with the `launch` string, from the banner
  and from the notification center; `ToastNotifier::Setting()` cannot tell whether the AUMID is
  registered (so write the key on every boot); a deleted registration silently shows nothing;
  removal is `ToastNotificationHistory::RemoveGroupedTagWithId` / `RemoveGroupWithId`; bringing
  noriba forward needs `SW_RESTORE` + `SetForegroundWindow`. macOS (spike): an ad-hoc signed
  `.app` gets `UNUserNotificationCenter` authorization (a banner on macOS 26; a denial is final),
  clicks reach the main-thread delegate with `userInfo`, and outside a bundle
  `currentNotificationCenter()` aborts, so the bundle id is checked first.
- Manual-smoke findings (2026-10-09): (1) an OSC 9 from a command that then exits is followed by
  OSC 133 D, which ends the wait 48 ms later and removes the notification; that is correct
  v0.4.23 behaviour, so a smoke command must keep running. (2) WinRT `ToastNotifier::Show` pumps
  messages on the UI thread, which ran a nested `App` frame from inside the handler (availability
  read `RegistrationFailed` because the host was taken out). Fix: real-window toast commands are
  queued and flushed at dispatch depth 0, and availability is cached.
- Invariants: see CLAUDE.md "OS notifications (v0.5.2)".
- macOS: `UNUserNotificationCenter` from `noriba.app` only (`os_state::bundle_identifier()`;
  without a bundle id the host is `NotBundled` and never touches the center). The host
  (`platform/macos/os_notify.rs`) keeps `NotDetermined -> Requesting -> Authorized | Denied`, asks
  on the first post, holds posts made while asking (latest per terminal), and re-reads the status
  at launch and on `applicationDidBecomeActive:` (a read never overwrites `Requesting`, and an
  epoch drops a read that a request or answer overtook). Identifier = `<instance key>:<tid>`,
  `userInfo` = `{terminal, instance}`, `threadIdentifier` = project id. Commands are applied on
  their own main-queue turn; completions hop back to the main queue. The delegate is installed
  before `NSApp.run()`, answers `willPresent` with Banner | List | Sound, and turns a click into
  `PendingInput::OsNotificationClicked`. Launch removes an earlier run's leftovers of this
  instance; `applicationWillTerminate:` removes this run's.
- QA: `docs/qa/os-notify.toml` OSNOTIFY-001..008 auto, OSNOTIFY-009 / 010 / 011 manual; MEV-041 /
  MEV-042 (`macos_events`).
- Gate 2 (2026-10-09, whole-branch review after a first pair of Gate 1 records): no Critical /
  Important finding; "With fixes". By 洋一郎さん's choice the small code findings were fixed too
  (so Gate 1 was recorded again on both OSes): `sanitize` maps U+FFFE / U+FFFF (not allowed in
  XML; the toast failed `LoadXml` and was dropped) to a space; an open Terminal Settings hint
  follows the availability (`App::sync_os_notify_hint` in Phase A; Windows `flush` posts
  `WM_NORIBA_WAKE` when its availability re-read changes it, macOS already dispatched
  `OsNotifyStatusChanged`); the bad-id half of the toast-click test now proves noriba is not
  brought forward. Docs: a click on a notification left by a crash activates the restored
  terminal (terminal ids and the instance key persist across runs), so spec §6 / OSNOTIFY-010 no
  longer say "switches nothing"; the short-window overlap row (roadmap §5.3) has the 660 DIP
  numbers; the UN delegate selectors have no MEV rows (same reason as `side_effects`). Tracked in §5.3: the stale gallery scene, no automated test for the depth-0 toast flush, small test gaps.

## v0.5.3 app themes

Spec `docs/superpowers/specs/2026-10-09-noriba-v0.5.3-app-themes-design.md`, plan
`docs/superpowers/plans/2026-10-09-noriba-v0.5.3-app-themes.md`, branch
`feature/v0.5.3-app-themes`.

- What it does: GUI color theme selection across 8 concepts (Sky, Ocean, Mountain, Meadow,
  Cute, Cool, Pro, Pop) × Light / Dark = 16 themes (default: Sky Light). Settings modal is
  split into three tabs: Terminal, Appearance, and Notifications (modal size 540 × 600 DIP;
  internal type names unchanged). Dark themes automatically apply dark window chrome:
  immersive dark mode via DWM on Windows and DarkAqua appearance via AppKit on macOS.
- Palette & colors: Every UI color and the shadow tint now come strictly from `Palette`
  (expanded to 33 role-named fields; `Rgb::new` literals eliminated outside tokens/themes and
  tests). Elevation shadows dynamically derive their primary/secondary tints from the active
  palette. The legacy v0.2 `mint_and_sky_studio_light` constructor is retired; `Palette::for_theme`
  builds palettes from per-concept `ThemeCore` definitions. Contrast rules enforced by tests.
- Lenient serde: `[appearance]` section with `theme` and `mode` keys uses lenient deserialization:
  an unknown or mistyped string value falls back to the default with a `tracing::warn!`, ensuring
  `settings.toml` is never quarantined or corrupted by hand edits.
- Apply pipeline: Settings modal changes apply on Save only; Cancel / Esc discards all edits.
  `App::apply_theme` orchestrates palette swap, shadow rebake, window chrome update, and redraw.
  Save without a theme change skips rebaking.
- Platform window chrome:
  - Windows: queued `DwmSetWindowAttribute` (`DWMWA_USE_IMMERSIVE_DARK_MODE`) applied by
    `appearance::flush` at dispatch depth 0 (before `modal::flush_all`) or before the message loop starts.
  - macOS: `setAppearance` dispatched asynchronously on the main queue through `side_effects`
    (`SideEffect::Appearance`), avoiding mutation while `App` is borrowed. Window appearance is
    also set at boot before ordering front to eliminate light flash on dark themes.
- QA: `docs/qa/appearance.toml` (APPEAR-001..007 auto, APPEAR-008..010 manual); MEV-043 (`macos_events`).
- Gate 1: Windows `f5acbf1` (2,762 passed / 0 failed / 10 ignored) and macOS `02e2f99` (with 11/11 gates passing on both OSes); `cargo xtask qa status v0.5.3` reported 0 automated problems.
- Gate 2 (whole-branch review): Ready to merge (Critical 0 / Important 0 / Minor 0). All review focus invariants (lenient serde, Ctrl+Tab priority, Cancel discard, unchanged Save skip, reopen state) and platform-specific window chrome rules verified.

## Release gates (2026-10-05 decision, moved here from CLAUDE.md on 2026-10-13)

A release is complete when Gate 1 (`qa run --record <ver>` exits 0 on both OSes and
`qa merge <ver>` / `qa status <ver>` exit 0: both records present, clean, at the same code,
every gate passing) and Gate 2 (the whole-branch review) pass. Manual QA stopped being a gate:
with a single user, daily dogfooding finds most problems (the v0.4.22 Esc / Alt regressions
were found that way, while v0.4.10's manual QA had recorded the broken Alt keys as PASS).
`manual` manifest rows stay as the list of what automation does not cover and are checked only
when wanted (`qa merge --with-manual`, `qa status --with-manual`); the manual checklist is no
longer written or committed by default. Paths that daily use rarely reaches (crash dialogs,
minimized / hidden states, other monitors, other IMEs) should get automated tests instead.
Revisit once noriba has other users.

## v0.5.4 terminal messaging (2026-10-13)

Spec `docs/superpowers/specs/2026-10-11-noriba-v0.5.4-terminal-messaging-design.md`, plan
`docs/superpowers/plans/2026-10-11-noriba-v0.5.4-terminal-messaging.md`, spike
`docs/superpowers/spikes/2026-10-11-terminal-messaging-spike-findings.md`, Gate 2 review and
fix log `docs/superpowers/reviews/2026-10-12-noriba-v0.5.4-terminal-messaging-review.md`,
branch `feature/v0.5.4-terminal-messaging`.

- What it does: terminals of one project can message each other across machines on a LAN
  without any server. A project gets an optional passcode (project modal, drawn as bullets,
  persisted in `workspace.toml`); `noriba-cli msg join --role <role> [--auto-enter]` registers
  the terminal on mDNS (`_noriba._tcp.local.` plus the project's subtype), `msg list` shows the
  project's terminals, `msg send --role <role> | <id> | --all <text>` (or piped stdin) pastes
  the text into the destination terminal, and the receiver decides whether Enter is pressed
  (`--auto-enter` at join; the sender's `--no-enter` always wins). `msg leave` / closing the
  terminal says Goodbye. Sidebar rows, preview cards and the main header show ⚡ / ⏸️ badges.
- Crate: `noriba-messaging` (pure Rust): `MasterKey` = Argon2id over the passcode with the
  project name as salt, a one-way `project_hash()` for the TXT record and the subtype, HMAC
  mutual challenge-response handshake, HKDF session key, ChaCha20-Poly1305 frames; mDNS through
  `mdns-sd` with acknowledged unregister (Goodbye on the wire) and daemon shutdown on drop.
- GUI: one `MessagingHost` per project (`App.messaging`, picked by the requesting terminal's
  project), a listener thread that serves each peer on a bounded short-lived thread under an
  absolute deadline, a worker thread for discovery / delivery that answers the CLI through a
  deferred IPC reply, Phase A reconciliation (`sync_messaging_hosts`) and injection
  (`sync_messaging_incoming`, bracketed paste with sanitised text). `app/messaging.rs` holds
  the `App` side; the IPC server stays in `app/viewer.rs`.
- Delivery addresses: `candidate_addrs` tries loopback for a same-host peer, then private IPv4
  (192.168 / 10 / 172.16), other IPv4, link-local last, and falls through on a refused candidate;
  IPv6 is skipped because the listener binds IPv4 only.
- Gate 2 (2026-10-12): 7 Critical findings (key leak via TXT, UI-thread blocking, missing wake,
  host bound to the active project, double / mis-delivery, auto-enter bypass, CLI unusable from
  agents) and the Important ones were fixed in the order the review record lists, each TDD.
- QA: `docs/qa/messaging.toml` MSG-001..018 (MSG-008 manual: the physical two-machine run).
- Deferred to roadmap §5.3: `--json`, short terminal ids and `msg list` columns per spec §4,
  stealth (no daemon for `msg status` / `msg list`), channel binding, zeroize of the passcode
  string, an IPv6 listener, a persisted join state.
- Gate 2 re-review (2026-10-13, three read-only reviewers over the whole branch): Critical 0,
  Important 9, all fixed TDD before merge (record §11): a role-addressed payload now carries the
  requested role and the receiver checks it against the joined role (a forged mDNS record can no
  longer steer a send into another terminal), the sender's connect + handshake + frame share one
  absolute deadline, browsed TXT values are stripped of control characters before `msg list`
  prints them (ID column = full UUID), the Windows busy-pipe retry is bounded again, `MsgLeave` /
  `MsgList` round-trip tests, `MessagingHost::drop` never joins the worker (a browse in flight is
  cut at shutdown and still answers; the daemon shutdown wait moved off the UI thread), the
  auto-enter byte is CR on both OSes (LF is "insert newline" to a raw-mode TUI such as Claude
  Code), the name-conflict error is laid out below the passcode field, and a host that cannot
  start is reported to the CLI as such instead of "no passcode configured".
- Gate 1 (after the re-review fixes): Windows `65df582` (2,858 passed / 0 failed / 10 ignored) and
  macOS `afa0e65` (2,841 passed / 0 failed), 11/11 gates and MSG-001..018 passing on both OSes;
  `cargo xtask qa merge v0.5.4` / `qa status v0.5.4` reported 0 automated problems. Release
  complete under the Gate 1 + Gate 2 rule on 2026-10-13.

## v0.5.5 messaging discovery hotfix (2026-10-13)

Branch `fix/v0.5.5-msg-list-discovery`, commit `54a9fabc`. No spec / plan: a one-line
behaviour change found by `superpowers:systematic-debugging` the day v0.5.4 shipped.

- Symptom: on both OSes `noriba-cli msg join` succeeded (`msg status` said joined, no error)
  but `msg list` printed an empty table and `msg send` found nobody, even for a peer on the
  same host.
- Root cause (mdns-sd 0.21.5, read in `service_daemon.rs` / `dns_parser.rs` / `dns_cache.rs`):
  a responder answers a subtype PTR question through `add_answer_with_additionals`, which puts
  the PTR named by the *base* type in the answer section and the subtype PTR only among the
  additionals. The browsing daemon's `handle_response` marks a reply "not for us" when none of
  the answer-section PTRs is one of its own queries, and `DnsCache::add_or_update` then caches
  nothing, so a browse of `_<hash>._sub._noriba._tcp.local.` never produced a `ServiceFound`.
  Only an unsolicited announcement (sent twice within ~2 s of registering) carries the subtype
  PTR in its answers, so a browse that started right after the peer joined could pass by luck.
  The same-daemon round trip in `tests/discovery.rs` passed all along because mdns-sd resolves
  its own registrations locally, which is why Gate 1 never saw it.
- Fix: `DiscoveryService::browse_peers_until` queries the base `SERVICE_TYPE` and keeps the
  existing TXT `project` exact match as the project filter; registration still carries the
  subtype (spec §3.1 updated). New test `a_terminal_registered_by_another_daemon_is_browsed`
  registers on one daemon, waits 4 s past the announcements, then browses from a second daemon
  (fails with `found []` before the fix). MSG-016 lists it, and the new MSG-019 pairs it with
  `a_terminal_that_joined_long_ago_is_listed_and_reached_by_a_host_started_later`
  (`tests/messaging_loopback.rs`: a second `MessagingHost` created 4 s after the join lists the
  peer and delivers by role; the v0.5.4 loopback test listed right after the join and so passed
  on the peer's announcements alone); `CLAUDE.md` "Discovery" and the testing conventions updated.
- Observed, not fixed: the macOS peer seen during the probe was registered as
  `<id>_<port> (2)`, i.e. mdns-sd renamed it after a probe conflict. Harmless (peers are matched
  by TXT `id`), but why the Mac's earlier record was still live on the LAN is open.
- Gate 2: `docs/superpowers/reviews/2026-10-13-noriba-v0.5.5-msg-list-discovery-review.md`.
- Gate 1: Windows `1efc398a` (2,860 passed / 0 failed / 10 ignored) and macOS `921bc5e9`
  (2,843 passed / 0 failed / 5 ignored; the two commits differ only by the Windows record), 11/11
  gates and every auto MSG row (MSG-001..019, one manual) passing on both OSes;
  `cargo xtask qa merge v0.5.5` / `qa status v0.5.5` reported 0 automated problems. Release
  complete under the Gate 1 + Gate 2 rule on 2026-10-13.

## v0.5.6 messaging first-event delivery hotfix (2026-10-13)

Branch `fix/v0.5.6-msg-send-first-event-addrs`, commit `4eed8d6`. No spec / plan: a one-function
behaviour change found by `superpowers:systematic-debugging` the day v0.5.5 shipped.

- Symptom: between a wired Windows host and a Wi-Fi Mac, `noriba-cli msg send <id>` succeeded or
  failed at random with `failed to deliver message to target terminals`, while `msg list` always
  showed the peer. 50 sends between two hosts in one process on the Windows machine all succeeded.
- Root cause (mdns-sd 0.21.5, `handle_query` / `add_answer_with_additionals` /
  `exec_command_stop_browse`): a responder answers a PTR query once per interface and IP family,
  each reply carrying only that interface's addresses and deferred by its own random 10-50 ms
  (RFC 6762 §6 shared-response delay), and `stop_browse` removes the type's records (and the host
  address records nothing else references) from the cache, so every send starts from an empty
  cache and its first `ServiceResolved` holds exactly one address decided by that race (measured on
  one host between two processes, where the query reaches every local interface: 20 of 20 first
  events held one address — 127.0.0.1, the WSL vEthernet 172.28.x, the LAN 192.168.x, `::1` or
  `fe80::` —, 2 of 20 only an IPv6 one). A reply is sent only on the interface the query arrived on
  and carries only that interface's addresses, so a peer on another machine receives at most the
  IPv4 and the IPv6 reply of the NIC on its own segment. `NetContext::send` stopped the browse at
  the first record naming the target id; `candidate_addrs` skips IPv6 and adds loopback only for a
  same-host peer, so a peer on another machine whose IPv6 reply came first was left with no
  candidate and `deliver_plan` delivered to nobody. The in-process loopback tests never saw it
  because both hosts advertise the same `COMPUTERNAME`, so 127.0.0.1 is always tried first.
- Fix: `send_can_stop` (`messaging/host.rs`) ends the browse of a send without `--all` only once
  a peer `select_targets` picks has a non-empty `candidate_addrs`; the later per-interface replies
  arrive within tens of milliseconds, so the wait is not noticeable. MSG-020 pairs the unit test
  `send_can_stop_only_once_a_matching_peer_has_a_deliverable_address` with
  `a_send_to_a_peer_on_another_host_never_stops_browsing_before_it_has_an_ipv4_address`
  (`tests/messaging_loopback.rs`: a peer registered under another host name, browsed ten times with
  the send predicate from a second daemon, always returns with an IPv4 candidate); `CLAUDE.md`
  "Delivery", the v0.5.4 spec §6, `docs/architecture.md` and roadmap §5.3 / item 28 updated. The
  test-comment fixes deferred by the v0.5.5 Gate 2 (`messaging_loopback.rs` module doc,
  `tests/discovery.rs` wording) ride along; `list_rows` keeps its retry because a browse right after
  a join falls inside mdns-sd's probe.
- Observed, not fixed (roadmap §5.3): addresses of one rank keep mdns-sd's `HashSet` order, so two
  reachable 192.168.x adapters are tried in random order; the responder's one-second multicast
  rate limit makes a send inside a second of the previous browse wait for the +1 s re-query
  (about 1.1 s instead of 0.1 s); a burst of sends queues behind one 4.5 s job and the second can
  hit the 5 s IPC reply timeout (`noriba is not responding`).
- Gate 2: `docs/superpowers/reviews/2026-10-13-noriba-v0.5.6-msg-send-first-event-review.md`
  (two read-only reviewers, Critical / Important 0; the docs reviewer's "internal adapter" point
  was settled against the mdns-sd source: a reply goes out only on the interface the query arrived
  on, so it cannot happen across hosts).
- Gate 1: macOS `ffbefc2c` (2,845 passed / 0 failed / 5 ignored) and Windows `09f23117`
  (2,862 passed / 0 failed / 10 ignored; the two commits differ only by the macOS record), 11/11
  gates and every auto MSG row (MSG-001..020, one manual) passing on both OSes;
  `cargo xtask qa merge v0.5.6` / `qa status v0.5.6` reported 0 automated problems. Release
  complete under the Gate 1 + Gate 2 rule on 2026-10-13.

## v0.5.7 message sender header (2026-10-14)

Branch `feature/v0.5.7-msg-sender-header`. Spec
`docs/superpowers/specs/2026-10-14-noriba-v0.5.7-msg-sender-header-design.md`, plan
`docs/superpowers/plans/2026-10-14-noriba-v0.5.7-msg-sender-header.md`.

- Symptom (2026-10-14, Windows `DANDY` role `win` <- macOS `penkichi-1054` role `mac`): a
  delivered message reached the receiving agent (Claude Code) as the bare text, indistinguishable
  from something the user typed, with no way to tell which terminal to answer. The wire already
  carried `sender_host` and `sender_term`; the receiver dropped `sender_term` in `serve_peer` and
  pasted `content` alone, and nothing carried the sender's role.
- Decisions (洋一郎さん): one header line before the text; the receiver decides at join time
  (`msg join --raw` turns it off, default on, no sender flag); the full 36-char UUID.
- Wire: `MessagePayload.sender_role` (`#[serde(default)]`, `WIRE_VERSION` stays 1: a v0.5.6
  payload reads as `None`, a v0.5.6 receiver ignores the field). The role is resolved on the UI
  thread in `App::dispatch_ipc_request` from the host's join table and carried by
  `NetJob::Send` / `Sender` into `plan_deliveries`.
- Receiver: `IncomingMessage` keeps `sender_term` / `sender_role`; `sync_messaging_incoming`
  pastes `format_sender_header` (`[noriba msg from <role|->@<host> <id|->]`, each value through
  `txt_value`) + LF + text as one bracketed paste unless `TerminalMessagingInfo.raw`. Without
  bracketed paste the existing no-execute flattening makes it one line. `msg status` gained
  `Sender-Header: ON | OFF`; `--raw` survives a rename's host rebuild. UI unchanged.
- Compatibility: a plain shell that received commands with `--auto-enter` must now join with
  `--raw`, or it runs the header line (intended; the usage text says so).
- Tests: MSG-021 (18 rows across protocol, `sender_header`, `messaging_inject`,
  `messaging_hosts`, `messaging_host`, `messaging_loopback`); MSG-004 / 005 / 011 widened.
- Replies: only a joined terminal can be replied to. A `-` role means the sender did not join (or
  runs a pre-v0.5.7 noriba), and its id is not a reply address: an unjoined terminal has no mDNS
  record and receives nothing.
- Gate 2: `docs/superpowers/reviews/2026-10-14-noriba-v0.5.7-msg-sender-header-review.md`
  (subagent-driven: seven task reviews, one whole-branch review on the most capable model with
  Critical 0 / Important 1 — the spec promised a reply to an unjoined sender, fixed in `acad3d49`
  with the minors M1-M4 / M7 —, scoped re-review all addressed).
- Gate 1: Windows `a5346c4d` (2,877 passed / 0 failed / 10 ignored, 208 items) and macOS
  `8044a0e0` (2,860 passed / 0 failed / 5 ignored, 301 items), 11/11 gates and every auto MSG row
  (MSG-001..021) passing on both OSes; `cargo xtask qa merge v0.5.7` / `qa status v0.5.7` reported
  0 automated problems. The macOS run was requested and reported back over noriba messaging
  itself (`msg send --role mac` / `--role win`). Release complete under the Gate 1 + Gate 2 rule
  on 2026-10-14.

## v0.5.8 PDF viewer (2026-10-14 to 2026-10-15)

Branch `feature/v0.5.8-pdf-viewer`. Spec `docs/superpowers/specs/2026-10-14-noriba-v0.5.8-pdf-viewer-design.md`,
plan `docs/superpowers/plans/2026-10-14-noriba-v0.5.8-pdf-viewer.md`, spike
`docs/superpowers/spikes/2026-10-14-pdfjs-wkwebview-spike.md` (macOS + Windows, run before the spec).

- What shipped: `noriba-cli view open x.pdf` shows a PDF in the WebView file viewer on both OSes with
  pdf.js 6.4.299 (modern build, bundled under `crates/noriba-viewer/assets/pdfjs/`, about 7 MB). A
  `DocumentKind` (`Markdown` / `Pdf`, from the extension, case-insensitive) replaces every `is_markdown`
  decision; `DocContent::Pdf` carries the bytes plus an FNV-1a digest. The page fetches `pdf/<version>`
  (served from the loader snapshot the surface declares, never from disk) and calls `getDocument({data})`.
  Canvases are virtualized (visible pages +- 1 viewport); text and annotation layers are built when a page
  first becomes visible and kept (cross-page selection). Fit-width is the default zoom; Ctrl / Cmd + wheel
  and Ctrl / Cmd + `+` `-` `0` zoom around the page being read. A selection copies as
  `<path> p.N "..."` / `p.N-M` (`PageMessage::Copy.unit`). The header shows `p.N / M` instead of
  Preview | Raw; annotations are read on the page through pdf.js's own icons and popups (the annotation
  list panel and its header chip were removed before release, see below). `PersistedViewer.pdf_page` / `pdf_zoom` restore the place. A saved change
  reloads the document at the same page; a reload pdf.js rejects keeps the old pages and sets the
  error status.
- Decisions (洋一郎さん, 2026-10-14; D1-D15 in the spec): D1 requirements A (page-numbered quote) + B (annotation
  bodies: list panel + pdf.js popups) + C (a saved change reloads keeping page, position and zoom), D
  (new-annotation highlight) next; D2 list panel + pdf.js popups (amended 2026-10-15: popups only, see below); D3 reuse
  the existing shell (`index.html` / `viewer.js`) and branch on kind, no second shell and no iframe of
  pdf.js's own viewer (one page, one WebView, one focus path); D4 spike first (done); D5
  `LSMinimumSystemVersion` stays 14.0; D6 modern build only, an older WebKit (no
  `Promise.withResolvers`, before Safari 17.4) gets an "update WebKit" text instead of the PDF; D7 bytes through
  the loader snapshot as `pdf/<version>` + `getDocument({data})`; D8 50 MB for a PDF, Markdown stays
  10 MB (the host holds the snapshot, WebContent reached 2 GB at 100 MB without virtualization); D9
  position = `{page, y_ratio, zoom}`; D10 fit-width default; D11 canvas-only virtualization; D12 a generated
  `include_bytes!` table from `build.rs` over `assets/pdfjs/` (a new file is a new file in the folder, never
  a hand edit); D13 quote format `p.3` / `p.3-4` (2026-10-01 agreement); D14 only the spike's two doc commits
  went to main, its hack code was dropped; D15 `modal_ops.rs` is not split (the new action sits beside the
  four existing viewer arms; the 1,212-line fix stays in roadmap 5.3).
- Spike findings that drove the design: (1) pdf.js 6.4.299's `openjpeg.wasm` uses relaxed SIMD, which
  JavaScriptCore refuses even in WebKit 26; pdf.js falls back to `openjpeg_nowasm_fallback.js` on its own
  (JPEG 2000 is slower on macOS, still correct), so `'wasm-unsafe-eval'` stays for `jbig2` / `qcms` and no
  `useWasm` switch exists. (2) `getDocument({url})` and `{data}` are equally fast on macOS (the scheme handler
  answers a whole file at once, no Range requests), so `{data}` over `pdf/<version>`. (3) Memory: all-page
  canvases cost 0.8 GB at 30 MB and 2.0 GB at 100 MB (Retina) and replacing the document 20 times
  saw-tooths up to 1.2 GB until GC, so virtualization and a 50 MB cap are mandatory. (4) A real Worker starts
  from the shell origin on both OSes (no `blob:` wrapper), so the CSP has no `blob:` anywhere. (5) The spike
  read `scrollY` after replacing the DOM; the shipped page reads the position first, then replaces. (6) On
  Windows the same version is pushed twice right after `open`; the page and `PageSync` drop the duplicate.
  (7) Hidden macOS harness windows run no animation frames, so the `macos_events` PDF tests install the
  `testPolyfillRaf` seam (inert in production).
- Compatibility: `pdf_page` / `pdf_zoom` are optional in `workspace.toml` (an old file loads unchanged);
  no wire change (IPC, messaging). The binary grows by about 7 MB.
- Tests: QA rows VIEW-044..051 in `docs/qa/viewer.toml` (VIEW-051 is manual: real drag-selection, hover
  popups, zoom, splitter and the old-WebKit message), VIEW-022 / 023 gained the PDF exit and
  keep-the-WebView variants on Windows only (their macOS counterparts are deferred). Windows WebView2 tests are in `tests/viewer_pdf_windows.rs`, macOS WKWebView tests
  in the `viewer_pdf` module of `macos_events`. One honest gap: the double-push test proves "the document is
  not rebuilt", not "fetched once".
- Final review fixes (2026-10-15): a terminal switch is no longer treated as a reload of the shown PDF.
  `PageSync` always sends a position on a switch / restore (page 1, fit-width when the terminal has no saved
  view; a reload in the same terminal still sends `null`), and `pdf-view.js` drops the shown document at once
  for a non-null position and takes that position's zoom, so another terminal's pages, page and zoom never
  leak (before, they stayed up under the new header for the whole load, for good when the new PDF failed,
  and a copy from them was quoted as the new terminal's file); a PDF `copy` now names its version and the
  host drops one for another version. While no PDF is shown the body says 「読み込み中…」 (spec §4.2, missing
  until then). Minors: closing the viewer (nothing declared) pushes the empty document so the hidden page
  releases the PDF (`PageSync::release`), the header shows `p.N` while the page count is unknown, `build.rs`
  also watches every folder under `assets/pdfjs/`, the page posts no undecoded `log` messages, and the
  unsupported-WebKit warning is logged once.
- WSL fix (2026-10-15, 洋一郎さん's report): `noriba-cli view open` from a WSL shell never opened anything
  since v0.5.4. Adding the `msg` subcommands (`ae61e77e`) replaced the CLI's call to the tested
  `noriba_viewer::resolve::absolutize` with its own `resolve_path`, which joined the WSL argument with the
  Windows form of the shell's cwd (`\\wsl.localhost\<distro>\…` / `C:\…`) first and then translated that
  Windows path again, so noriba got `\\wsl$\<distro>\\\wsl.localhost\<distro>\home\…` (or
  `\\wsl$\<distro>\C:\…`) for absolute, relative and `/mnt/<d>/` arguments alike. VIEW-004 tested only
  `absolutize`, which stayed correct, so nothing covered the CLI's own path. `resolve_path` delegates to
  `absolutize` again, and `noriba-cli`'s `wsl_arguments_are_translated_once` /
  `windows_arguments_are_only_made_absolute` (VIEW-004, Windows) pin the cases observed from Ubuntu 24.04.
- Popup fix (2026-10-15, 洋一郎さん's report): a PDF annotation's hover popup could open outside the viewer and
  a long line made it wider than the viewer. pdf.js places a popup once, right of the annotation at its top, as
  % of the page, never checking what is visible; our `.pdfViewer .page { overflow: hidden }` clipped it at the
  page edge; and pdf.js' `max-width: 45%` (of the page) exceeded the viewer when zoomed in. `pdf-view.js` now
  places a popup inside the visible viewer area when pdf.js clears its `hidden` attribute (hover / click) and,
  for a popup the PDF marks `/Open true` (shown before its layer is in the document, so no attribute change is
  observed), right after its layer renders: left of the annotation when the right has no room, below / above it
  (never over it) when neither side has room, moved up at the bottom, clamped with an 8 px margin, with `max-width: min(360px, visible width - 16px)` and `max-height` = the visible
  height - 16 px (the note scrolls). The page no longer clips, `.popup` wraps anywhere, a hover popup takes no
  pointer events (one under the pointer would flicker; pinned ones keep them) and the layer showing a popup
  stacks above the next page's. VIEW-044 gained five tests per OS (`edge_annotations` /
  `open_popup_on_last_page` fixtures); the second batch came from the Gate 2-style review of the first fix.
- Annotation panel removed (2026-10-15, 洋一郎さん's decision): the annotation list panel (`#pdf-annots`: page,
  type, author and body per annotation, a click scrolled to the page and flashed the annotation) and the
  header's comment-count chip that toggled it were taken out of v0.5.8 before release, as not needed:
  annotations stay readable on the page through pdf.js's icons and the hover / click popups (with the popup
  placement fix above unchanged). Gone with them: `setPanel` / `setAnnotationsPanel`, the `annotations` field
  of `pdf-info` (it now carries only the page count), `PageSync`'s panel flag, `ViewerHub.annotations_panel`,
  `ViewerState.annotation_count`, `WidgetId::ViewerAnnotationsToggle` / `WidgetAction::ViewerToggleAnnotations`
  and the chip in `ViewerContainer` (a PDF card's `✨ Updated` sits left of the copy segments again). The
  panel-only tests went; the annotations test now checks that the annotation layer draws the three
  annotations and that a popup shows its author and text, the popup test that needed the open panel for a
  narrow viewer runs in the widened viewer and also asserts the popup went below / above its note, and the
  "left of the open panel" popup test was dropped (the fit-width right-edge test already covers that case).
- Windows flakes `clicks_and_the_wheel_reach_the_page` / `a_drag_in_the_page_selects_text_without_a_leave`
  (VIEW-029): not caused by v0.5.8 but there since v0.5.0 (pointer input sent before the page's first frame is
  dropped by WebView2); fixed by `6dabc5be` (the tests wait for the first frame).
- Open (roadmap 5.3): macOS 14.x real-machine check of the PDF path, and the Task-level minors listed there.
- Gate 2: `docs/superpowers/reviews/2026-10-15-noriba-v0.5.8-pdf-viewer-review.md`
  (subagent-driven: per-task reviews on every task, then one whole-branch review on Opus — a first attempt on
  Fable stopped on a rate limit — with verdict "With fixes", Critical 0 / Important 2: a terminal switch between
  PDFs was treated as a reload, and the 「読み込み中…」 placeholder was missing; fixed in `71eca2bb` / `3fa79dda` /
  `85dffb03` with the minors, re-review all addressed, no new Critical / Important).
- Gate 1 (re-recorded after the WSL fix `822a860d`, the popup fixes `11cbef07` / `c2a602e8` and the removal of
  the annotation list panel `3cc53488` / `a40c0a4b`): Windows `a40c0a4b` (record `b1fb90ab`; 2,937 passed /
  0 failed / 10 ignored, 215 items) and macOS `b1fb90ab` (record `e7a47421`, same code; 2,916 passed / 0 failed /
  5 ignored, 308 items), 11/11 gates on both OSes, pixel baselines re-blessed on both (only `viewer-pdf` and the
  gallery's PDF header tile changed); the earlier records at `c6a78cb2`, `822a860d` / `f163d994` and `ed8baacf` /
  `ecfc6d3d` had passed too; `cargo xtask qa merge v0.5.8` / `qa status v0.5.8` reported 0 automated problems (exit 0). The macOS
  record failed twice first (2026-10-15, about 11:20-12:15 JST) on `messaging_loopback::a_message_sent_by_one_host_reaches_the_joined_terminal_of_another_over_mdns_and_tcp`
  (mDNS browse found nothing within about 1.7 s); bisected on the Mac, not caused by v0.5.8 (v0.5.7 and v0.5.8
  alternated 6/6 pass afterwards), a time-window Wi-Fi multicast / full-run-load flake, and the third record
  passed. Release complete under the Gate 1 + Gate 2 rule on 2026-10-15.

## v0.5.9 IME composition colours (2026-10-16)

Branch `feature/v0.5.9-ime-composition-colors`. Spec `docs/superpowers/specs/2026-10-16-noriba-v0.5.9-ime-composition-colors-design.md`,
plan `docs/superpowers/plans/2026-10-16-noriba-v0.5.9-ime-composition-colors.md`.

- Background (洋一郎さん, 2026-10-16): typing Japanese in noriba showed the preedit in almost one colour, so
  unconverted text, the clause being converted and the other converted clauses could not be told apart. Campbell's
  `selection_bg` is an opaque white (255, 255, 255) against a `default_fg` of (204, 204, 204), 1.6 : 1, so the clause
  being converted (and any mouse selection) was nearly unreadable. ATOK sends attrs 0 / 1 / 3 only on Windows and
  sends already-converted clauses as 0, so the attr byte alone cannot tell "unconverted" from "converted".
- Decisions (spec section 0): (1) the look is a common IME look in noriba's colours (no ATOK colours, no colour
  setting); (2) the clause being converted = the scheme's ANSI blue background + a readable text colour; (3) the
  mouse selection is made readable in the same release; (4) a caret while editing the unconverted text, same
  release; (5) colours are computed from the scheme (no per-scheme overrides or config); (6) the version is v0.5.9
  (the viewer extensions move to v0.5.10+).
- What changed: `grid/contrast.rs` (new, pure) has the WCAG helpers: the target fill is `palette[4]` (the bright
  `palette[12]` when the blue is under 2 : 1 against the background), the text is the best of `default_fg` /
  `default_bg` / white / black (at least 4.5 : 1), computed once in `GridPainter::new` / `update_appearance`.
  `grid/composition.rs` lays the preedit out by mode (any attr-1 unit = converting): typing = one dotted underline
  (one dash phase across glyphs, pixel-snapped ends) plus a 2-physical-pixel caret at `cursor_wchar`; converting =
  the target clause filled in the scheme's blue with no underline, every other non-hint glyph solid-underlined with
  gaps at clause boundaries and style changes, no caret; the ATOK hint stays dimmed and bare. The overlay painter
  moved out of `grid/mod.rs` into `grid/composition.rs`, so `grid/mod.rs` shrank from 1,101 to under 1,000 lines.
  Selected text is recoloured only when its colour is under 4.5 : 1 on `selection_bg` (Campbell / Campbell
  PowerShell, Solarized Dark / Light among the built-ins); readable colours are kept. The IME inputs (attrs,
  clauses, `cursor_wchar`) and the modal text field's single underline are unchanged.
- Tests and QA: IME-005 (reworded for the dotted preedit), IME-008 (converting), IME-009 (caret), IME-010 (scheme
  colours) auto, IME-011 (real ATOK on both OSes) manual, and RENDER-022 (selected text) in `docs/qa/ime.toml` /
  `render.toml`; IME-001 / 002 / 004 reworded. Gallery pixel scenes `grid-ime-input` and `grid-campbell` were added
  (the Windows baselines were re-blessed; the macOS ones are re-blessed on the Mac at release); a Metal test
  `metal_ime_clause_gap` covers the gap on macOS.
- Open: what real ATOK sends on macOS for a converted clause is checked by IME-011 (manual).
- Gate 2: `docs/superpowers/reviews/2026-10-16-noriba-v0.5.9-ime-composition-colors-review.md`
  (per-task reviews on Tasks 1-5, then one whole-branch review on the most capable model with Critical 0 /
  Important 1 — the plan's per-cell contrast for the selected-text recolour, fixed in `09a45074` with the minors
  2-6 —, scoped re-review all addressed; minors 7-8 and the deferred items are in roadmap §5.3).
- Gate 1: Windows `71f68a19` (record `dabb880d`; 2,958 passed / 0 failed / 10 ignored, 219 items) and macOS
  `dabb880d` (record `d0f7bd92`; 2,937 passed / 0 failed / 5 ignored, 312 items), 11/11 gates on both OSes;
  `metal_ime_clause_gap` passed under `NORIBA_REQUIRE_METAL=1`; pixel baselines re-blessed on both (only the
  gallery's `grid` / `grid-unfocused` changed — the target clause fill, and selected prompt text below 4.5 : 1 now
  recoloured — plus the new `grid-ime-input` / `grid-campbell`; gui 36 scenes unchanged);
  `cargo xtask qa merge v0.5.9` / `qa status v0.5.9` reported 0 automated problems (exit 0). The first macOS record
  failed on `messaging_loopback::a_message_sent_by_one_host_reaches_the_joined_terminal_of_another_over_mdns_and_tcp`
  (the same LAN mDNS flake as v0.5.8; the branch only bumps that crate's version, 3/3 passes alone), and the
  re-record passed. Release complete under the Gate 1 + Gate 2 rule on 2026-10-16.

## v0.5.10 render latency (2026-10-17)

Branch `feature/v0.5.10-render-latency`. Spec `docs/superpowers/specs/2026-10-17-noriba-v0.5.10-render-latency-design.md`,
plan `docs/superpowers/plans/2026-10-17-noriba-v0.5.10-render-latency.md`, input spike
`docs/superpowers/spikes/2026-10-17-terminal-latency.md` (`origin/spike/terminal-latency`).

- Background (洋一郎さん, 2026-10-17): on the fmv machine (AKICHI) with 2-3 preview cards, typing, mouse-wheel
  scrolling and a held arrow key felt sluggish while Claude Code (emoji-heavy replies) ran in the main terminal.
  The spike showed a frame is almost entirely CPU-side command issue (`draw`), proportional to the number of
  `DrawText` calls; `EndDraw` / `Present` take 0.3-2 ms.
- Decisions: (1) direction = fewer empty frames and cheaper frames (no child-process priority boost); (2) the
  viewer extensions move to v0.5.11+; (3) preview cards may lag the main terminal; (4) every grid glyph (ASCII,
  kana, kanji, emoji) is cached as a bitmap; (5) the targets are not a completion condition; (6) the Running
  spinner is unchanged and stays off every new request path (it animates only on other repaints, roadmap §5.3).
- What changed: `Canvas::draw_grid_glyph` is the one entry for grid glyphs (Metal keeps its own cache; the
  Direct2D one bakes into a bitmap and pastes it, `D2dGlyphCache`, a two-generation `TwoGenCache`, 2,048
  entries / 16 M pixels). Findings: Windows text is grayscale, not ClearType (the DComp swap chain is premultiplied
  alpha); ClearType into a transparent bake bitmap writes no alpha, so a glyph is drawn over opaque black and white
  and recombined (exact up to 8-bit rounding). There are two bake contexts on the same device, `glyph_bake` and
  `layer_bake` (`BakeContext`), so a bake in the middle of an open frame does not disturb it. `Canvas::draw_cached_layer`
  / `LayerRequest` keep a preview card's grid as an image: `PreviewCardCache` re-draws a card only when its content
  generation (`Session` generation, bumped by fed bytes / resize / a real scroll or typing change) or size changed and
  at most every `PREVIEW_REFRESH_MIN` = 100 ms (a size change refreshes at once). `App::render` can ask for a follow-up
  frame with `Window::request_frame_after_render` / `request_frame_at` (Windows: the request survives `ValidateRect`;
  a deadline waker posts `WM_NORIBA_DEADLINE`; `FrameDeadlines` / `DeadlineKind` keep the earliest per kind; macOS has
  the equivalent `deadline.rs`), and a key that only went to the shell (`KeySent`, `schedule_frame_after_key`) paints
  no frame: the echo's wake or `ECHO_FALLBACK` = 32 ms does. `WM_KEYDOWN` / `WM_CHAR` repeat counts are sent on the
  PTY path only (`send_key_repeated`, clamped to `MAX_KEY_REPEAT` = 64; a shortcut runs once). A key that went to the
  shell restarts the blink (`restart_blink`, hold = one `BLINK_INTERVAL`). A wheel notch that moves nothing returns
  `WheelOutcome::NoOp` and asks for no repaint.
- Tests and QA: RENDER-023..032 (RENDER-031 is manual, the fmv numbers), WEV-018..021, KEY-017, CLIP-037. Windows-only
  rows (`windows_frame_requests`, `preview_cache_windows`, the D2D caches) are `os = ["windows"]`.
- Measurements (fmv, AKICHI: i7-1355U, Iris Xe, battery, power mode best power efficiency, 130x35, DPI 1.25, Bizin
  Gothic 18pt, 3 preview cards, emoji in the prompt, 12 terminals, auto-typing 150 keys into a fresh PowerShell 7 with the
  screen filled; main -> `ca71f15a` -> `c109aedd`, two rounds interleaved, "round 1 / round 2"):

  | Metric | main (`051bbfee`) | glyph cache (`ca71f15a`) | + preview cache (`c109aedd`) | Target |
  |---|---|---|---|---|
  | content chunk -> Present p50 | 65.5 / 63.0 ms | 19.1 / 18.9 ms | 14.8 / 12.9 ms | <= 16 ms (met) |
  | content chunk -> Present p95 | 87.0 / 81.5 ms | 31.6 / 32.3 ms | 26.8 / 25.0 ms | <= 33 ms (met) |
  | content chunk -> Present max | 102.1 / 91.7 ms | 42.0 / 36.6 ms | 34.3 / 34.2 ms | - |
  | frame p50 | 44.6 / 44.7 ms | 15.9 / 15.8 ms | 11.0 / 11.0 ms | <= 10 ms (1 ms short) |
  | frame p95 (max of 5 s windows) | 58-75 ms | 48-58 ms | 54-70 ms | - |
  | main_grid draw p50 | 15.0 / 14.8 ms (1,275 DrawText) | 4.7 / 4.7 ms (1,275 blits) | 6.7 / 6.7 ms | - |
  | preview_grid draw p50 | 23.0 / 22.9 ms | 7.0 / 6.9 ms | 0.0 / 0.0 ms (layer baked on ~23% of frames, 5.1 ms then) | - |

  The spec's "238 ms today" was the spike's CPU state; today's main measured 63-66 ms, so compare against today's main.
  At `c109aedd` the main remaining wait is the frame woken by the cursor-hide-only chunk (70-80 of 150 keys, wait p50
  5-6 ms, p95 14-17 ms).
- Measurement #3 (Tasks 10-12 at `7601915e`, battery, same conditions, main and `7601915e` interleaved; `c109aedd`
  from #2):

  | Metric | main | `c109aedd` | `7601915e` |
  |---|---|---|---|
  | content chunk -> Present p50 / p95 / max | 67.4/84.9/99.7, 64.1/83.9/91.5 ms | 14.8/26.8/34.3, 12.9/25.0/34.2 ms | 12.4/23.2/34.8, 14.2/26.4/34.4 ms (combined 13.1/25.8/34.8) |
  | frame p50 | 45.6 / 44.6 ms | 11.0 / 11.0 ms | 11.1 / 11.1 ms (p95 max 60 / 76 ms) |
  | main_grid draw p50 | 15.6 / 15.3 ms | 6.7 ms | 6.7 ms (4.6-4.7 ms on AC: CPU clock, estimated) |
  | empty key frame before the echo | 125 / 120 keys | 8-9 keys | 0 / 0 keys |
  | wait behind a cursor-hide-only chunk frame | - | n=150, p50 5.9, p95 17.0 ms | n=142 (48% of keys), p50 5.5, p95 16.2, max 24.2 ms |

  Held arrow keys (100 x -> and 100 x <- twice, 30 ms apart, `WM_KEYDOWN` via `PostMessage`): 100/100 cursor moves
  reached the shell every time, key -> Present p50 11.9-12.3 ms, p95 23 ms, max 31 ms; a repeat count >= 2 never occurred
  (`PostMessage` cannot reproduce OS auto-repeat coalescing), so the repeat > 1 path needs a manual check with a physical
  key. Wheel (3,000-line scrollback, 150 ms apart): wheel -> Present p50 8.2, p95 11.3, max 13.4 ms, one frame per moving
  notch, 0 frames for 30 notches at the end. AC reference: content -> Present p50 ~11 ms, frame p50 7.6 ms, cursor-hide
  wait p50 4.5 ms.
- Task 13 (done, because measurement #3 on battery still showed the cursor-hide wait at p50 5.5 ms > 5 ms): while an
  `EchoFallback` deadline is armed, a frame whose Phase A took in output that changed nothing but the cursor visibility
  (DECTCEM `?25l` / `?25h`, also after an SGR such as PSReadLine's `ESC[m ESC[?25l` ~2 ms after the key) skips Phase B
  and keeps the deadline; the echo's wake or the 32 ms deadline paints. The signal is exact, not byte matching:
  `Terminal::take_fed_change` (`FedChange::{Nothing, CursorVisibility, Content}`, classified per parsed event: only
  `CSI ? 25 h/l` with that single parameter and a plain SGR are below `Content`), carried by `PumpOutcome::change` and
  decided by `FrameDeadlines::may_skip_frame` (never when nothing was fed, a session was reaped, or any deadline is
  due). Other repaints coalesced into a skipped frame (hover, blink) are drawn by that next frame, at most ~32 ms
  after the key.
- Final measurement (`5a02f424`, Task 13 included, battery, same conditions; main interleaved):

  | Metric | main | `5a02f424` | Target |
  |---|---|---|---|
  | content chunk -> Present p50 / p95 / max | 67.8/87.0/97.2, 65.3/82.1/95.6 ms | 15.3/18.5/27.7, 14.7/18.2/26.1 ms (combined n=300: 14.9/18.5/27.7) | p50 <= 16 ms (met), p95 <= 33 ms (met) |
  | frame p50 | 45.4 / 44.9 ms | 11.1 / 10.7 ms (p95 max 40 / 70 ms) | 10 ms (not met; not a completion condition per the spec) |
  | main_grid / preview_grid draw p50 | 15.3 / 23.0 ms | 6.7 / 0.0 ms | - |
  | keys waiting behind a cursor-hide-only frame | - | 0 of 300 (`skipped_echo_wait` 144 / 150) | - |

  Correction (fmv): the earlier input runs handed keys to `App` at the start of `render`, which always painted one frame
  right after the key (`req=wake f1`) and ended the echo wait, so Task 13's effect could not show ("0 empty key frames at
  `7601915e`" only reflected `req=key`). Input was re-measured through `PostMessage` (`WM_KEYDOWN` / `WM_KEYUP`, with
  `TranslateMessage` making `WM_CHAR`). What remains after Task 13 is the content frame itself (p50 ~14.7 ms, p95 17 ms).
  Held arrows: 100/100 moves in all 4 runs, key -> Present p50 12.5 ms, p95 21-23 ms (no regression). A repeat count >= 2
  cannot be reproduced with `PostMessage`, so that path still needs a manual check with a physical key. Wheel: p50 7.9,
  p95 12.2, max 20.3 ms, one frame per moving notch, one frame for 30 notches at the end. Resize (3 cards, height -6 px
  x50 then back, 40 ms apart): the first pass (new scales) frame p50 8.3 / p95 76.1 / max 97.4 ms, because the glyphs are
  re-baked at a new preview scale (713 glyph bakes, 204 layer bakes); the repeat pass (same scales) p50 7.8 / p95 11.0 /
  max 16.9 ms (8 glyph bakes). The splitter was not measured (the sidebar splitter changes the width only).
- Gate 2: `docs/superpowers/reviews/2026-10-17-noriba-v0.5.10-render-latency-review.md` (per-task reviews on Tasks 1-14,
  one whole-branch review on the most capable model with 3 must-fix + 9 recommended items, all fixed in one wave of 13
  commits `c0924ab2..1ecc601d`, scoped re-review all addressed; the rest is in roadmap §5.3).
- Gate 1: Windows `b4a24d47` (record `06f47e87`; 3,050 passed / 0 failed / 10 ignored, 234 items) and macOS `06f47e87`
  (record `d232c0db`; 2,999 passed / 0 failed / 5 ignored, 319 items, `NORIBA_REQUIRE_METAL=1`), 11/11 gates on both
  OSes; `cargo xtask qa merge v0.5.10` / `qa status v0.5.10` reported 0 automated problems. The first Windows record
  failed on an extra frame from OS-synthesized mouse moves over the (0,0) test window and a stale RENDER-028 link
  (fixed in `408dd860` / `b4a24d47`). On macOS the new `grid_repeat_frame_stable` scene first had no baseline (blessed;
  the existing scenes were unchanged), then `macos_events` ran ~3x slower and VIEW-044 failed: a bisect showed no
  code regression — the Mac's `target/` had grown to 114 GB (~750k files in `target/debug/deps`), which slows AppKit
  start-up and file-watch / WebKit reloads for an unbundled test binary; `cargo clean` fixed it (153 passed in 87.5 s).
  Release complete under the Gate 1 + Gate 2 rule on 2026-10-17.

## v0.5.11 macOS sheet IME repaint (2026-10-19)

Branch `fix/issue-2-macos-modal-ime` (issue #2, worked on from the Mac terminal and reviewed from the Windows one over
`noriba-cli msg`). No spec / plan: a one-cause bug fix.

- Symptom: on macOS, typing Japanese with Kotoeri into a sheet's text field (New Project's name) showed only the first
  key's preedit (`te`) until another event (Tab) forced a repaint, after which the right text (`てすと`) appeared.
- Cause: the IME reached the sheet's `TextField` correctly; only the sheet's repaint was missing. `MacHost`'s IME
  callbacks (`set_marked_text_decorated`, `insert_text` while composing, `cancel_marked_text`, `commit_marked_text`)
  called `window().invalidate()`, which repaints the main window only. While composing `key_down_for` skips the router,
  so `App::invalidate` (which also calls `invalidate_modal_surfaces`) never ran, and the blink is parked under a modal,
  so nothing else repainted the sheet. The first key still went through the router (no marked text yet). Windows is
  not affected: every IME key arrives as a `WM_KEYDOWN` through the router.
- Fix: the four callbacks call `App::invalidate` (now `pub(crate)`). Everything that changes a sheet's text input goes
  through these four; the remaining main-only invalidates (`CloseRequest`, `OsNotifyStatusChanged`, blink, spinner)
  never change a sheet. `invalidate_modal_surfaces` clones the views under a `try_borrow` and only posts a redraw, as
  the router paths already do under the same borrow.
- Tests and QA: `macos_events::modal::ime_callbacks_repaint_the_sheet` waits for a sheet frame after a preedit, an
  update, an `insertText:` commit, a cancel (emptied `setMarkedText:`) and an `unmarkText` commit, with no key event;
  reverting any one of the four sites times it out. Linked from MEV-020 and MODAL-030. MODAL-040 (manual, real
  Kotoeri) gains the New Project `tesuto` steps and a Cancel click during a composition, and its Tab expectation now
  says the composition ends (Kotoeri commits it): with marked text the key goes to the IME, not to
  `Window::cancel_ime_composition`.
- Gate 2: the whole-branch review (Windows side, read-only, plus an adversarial subagent) found no blocker; one
  should-fix (the `unmarkText` site was untested while MODAL-030 claimed it) and two nits (MEV-020 title scope,
  MODAL-040 Cancel step) were fixed in `8bd72011`. Record:
  `docs/superpowers/reviews/2026-10-19-noriba-v0.5.11-macos-sheet-ime-repaint-review.md`.
- Gate 1: Windows `8c039b6e` (record `ad1069ee`; 3,050 passed / 0 failed / 10 ignored, 234 items) and macOS `8c039b6e`
  (record `fa4a1b62`; 3,000 passed / 0 failed / 5 ignored, 319 items, `NORIBA_REQUIRE_METAL=1`, `target/` 11 GB), 11/11
  gates on both OSes, both records on the same code; `cargo xtask qa merge v0.5.11` / `qa status v0.5.11` reported 0
  automated problems. MODAL-040 was checked by hand with real Kotoeri before the fix was committed. Release complete
  under the Gate 1 + Gate 2 rule on 2026-10-19.

## v0.5.12 BCE (2026-10-19)

Branch `feature/v0.5.12-bce` (issue #6), spec `docs/superpowers/specs/2026-10-19-noriba-v0.5.12-bce-design.md`, plan
`docs/superpowers/plans/2026-10-19-noriba-v0.5.12-bce.md`.

- Background: on Windows, Claude Code's diff rows (red / green background) showed black bands. noriba-terminal filled
  every erased or shifted cell with `Cell::default()` (the default background), i.e. it had no BCE (Back Color Erase).
- Cause (measured on Windows, real ConPTY at 130x35): for output that contains no erase sequence at all (coloured
  spaces only), ConPTY rewrote trailing coloured spaces of a row into `ESC[K` with the background SGR still active, on
  the assumption that the receiver does BCE. 10 rows got such an `ESC[K`; fed to `Terminal`, they left 1,133 cells with
  the default background (0 expected). macOS (openpty) does not rewrite bytes; there only apps that erase with a
  colour (e.g. vim colorschemes) show the gap, and Claude Code's diff showed no band.
- Fix: an erased cell is now a BCE cell: a space with the current background, default foreground, no attributes, no
  text (`Terminal::erase_cell()` / `erase_row()` in `crates/noriba-terminal/src/terminal/bce.rs`). It applies to EL /
  ED / ECH (57a69d55) and ICH / DCH / IL / DL / SU / SD, lines scrolled in by LF at the bottom margin and RI at the
  top (c4316c97). With the default background it equals `Cell::default()`, so nothing changes without a colour.
- Boundaries: a BCE cell carries only the current background (no foreground or attributes); with SGR 7 active the
  un-swapped `current_bg` is used. Cells that stay `Cell::default()`: fresh grids, resize padding and the reflow
  remainder, the `?1049h` alternate screen, and wide-glyph repair (`repair_split_before`, the `insert_chars` right
  edge). Reflow treats coloured blanks as content and keeps them. Narrowing the terminal re-wraps a full-width coloured row (e.g. a Claude Code diff row that ConPTY ended with
  `ESC[K`) into its text plus a solid-colour wrapped row, because reflow keeps coloured blanks; widening joins them
  again; a "line fill" reflow (trim a trailing run of uniform-background blanks and re-pad the last chunk at the new
  width) is left for a follow-up.
- Tests and QA: `crates/noriba-terminal/src/terminal/tests/bce.rs` covers each sequence; the Windows real-ConPTY test
  `crates/noriba-pty/tests/conpty_bce.rs` proves BCE keeps ConPTY's rewritten coloured rows (754c68a8). QA rows
  VT-017 (BCE per sequence) and VT-018 (ConPTY-rewritten rows) in `docs/qa/terminal-vt.toml`; CLAUDE.md's Terminal / VT
  invariant now says erased cells are BCE cells.
- Gate 2: `docs/superpowers/reviews/2026-10-19-noriba-v0.5.12-bce-review.md` (subagent-driven: per-task reviews on Tasks 1-4,
  one fix round on Task 4; one whole-branch review on the most capable model with 1 Important + 4 Minor items, the
  Minor ones fixed in `812b1db1`; the Important one, narrowing reflow, recorded above and tracked as issue #79).
- Gate 1: Windows `ff27af31` (record `4efe7f76`; 3,071 passed / 0 failed / 10 ignored, 236 items) and macOS `ff27af31`
  (record `a79fb674`; 3,020 passed / 0 failed / 5 ignored, 320 items, `NORIBA_REQUIRE_METAL=1`, no pixel baseline
  changed), 11/11 gates on both OSes, both records on the same code; `cargo xtask qa merge v0.5.12` / `qa status v0.5.12`
  reported 0 automated problems. Release complete under the Gate 1 + Gate 2 rule on 2026-10-19.

## v0.5.13 source code view (2026-10-19)

Branch `feature/v0.5.13-code-viewer` (issue #46), spec `docs/superpowers/specs/2026-10-19-noriba-v0.5.13-code-viewer-design.md`,
plan `docs/superpowers/plans/2026-10-19-noriba-v0.5.13-code-viewer.md`.

- Background: the viewer showed only Markdown and PDF, but the point of keeping it beside the conversation is to read the
  file an agent just changed (`src/foo.rs`, `Cargo.toml`, `.gitignore`, a workflow YAML). Source code is the third
  document kind, shown with line numbers and highlight.js colours (the copy bundled since v0.5.0).
- Kinds: `DocumentKind::Code` in `crates/noriba-viewer/src/resolve.rs`. Markdown and PDF are decided as before, an image
  extension gives `None` (refused; Issue #47 will add images), and every other file or file name is `Code`.
  `crates/noriba-viewer/src/code.rs` holds the language table (`Language`, `language_for`: extension or file name to a
  highlight.js id and a display name; TOML uses the `ini` grammar, an unknown file is `plaintext` shown as "Text"),
  `MAX_HIGHLIGHT_BYTES` (512 KiB, `highlight_allowed`) and `looks_binary` (a NUL in the first 8 KiB).
- Host: `DocContent::Code { text, language, highlight }` and `DocStatus::Binary` (status text
  `テキストファイルではありません`) in `crates/noriba-gui/src/viewer/{state,surface}.rs`. The loader in
  `viewer/watch.rs` reads a source file as normalized text (BOM dropped, CRLF to LF, same 10 MB limit as Markdown), sniffs
  binary data (`LoadEvent::Binary`, the last content is kept) and skips an unchanged re-read. An image over IPC answers
  `not a viewable file (images are not supported yet): <path>` (`app/viewer.rs`); a Markdown link to a source file inside the
  document folder now opens it as code. `page_script::set_code_document` and the Code arm of `PageSync::plan` push it with
  the scroll rules of Markdown.
- Page: `crates/noriba-viewer/assets/code-view.js` (new) builds numbered lines, highlights the whole text once, splits the result into lines and
  re-opens the enclosing `span`s on each line (block comments keep their colour) and wraps long lines under a hanging indent; `viewer.js`
  routes `setDocument({kind:"code"})`, ignores `setMode` while `#code` exists and maps a selection to source lines for the
  `<path>:<line> "<text>"` quote; `viewer.css` / `index.html` / `shell.rs` serve it.
- Header: `ViewerContainer::with_language` (`crates/noriba-gallery`) shows the language name where the PDF page indicator
  sits (`indicator_text` / `indicator_rect` replace the page-specific helpers), with the copy segments and no
  `Preview | Raw`; `ViewerHeaderView.kind` / `language` carry it from the widget tree. A gallery scene shows it.
- Boundaries and known limits: UTF-16 / Shift_JIS files are refused by the NUL sniff or show garbled text (no encoding
  detection); PowerShell (`.ps1`) is not in the common highlight.js bundle, so it is plain text; the `ini` grammar
  colours TOML only partly (array tables, multi-line strings); highlight.js auto-detection is never used, so an unknown
  extension has no colours; `setMode` is ignored in code (as for PDF), so the host's `ViewMode::Raw` can differ from the
  page while a code document is shown. Jumping to a line is Issue #82; reflow (#79 / #81) moved to v0.5.14.
- Tests and QA: unit tests in `noriba-viewer` (`code.rs`, `resolve.rs`), `viewer/{watch,surface,page_script,page_sync}.rs`,
  `app/tests/{viewer_documents,viewer_requests,viewer_header}.rs` and the gallery widget; real WebView tests in
  `crates/noriba-gui/tests/viewer_webview_windows.rs` and the new `viewer_code_windows.rs` (Windows) and
  `tests/macos_events/viewer_code.rs` (macOS, `view052_*`). QA rows VIEW-052 to VIEW-056 (auto) and VIEW-057 (manual:
  drag selection skips the gutter, wrapped lines are indented) in `docs/qa/viewer.toml`.
- Skill: `skills/noriba-viewer/SKILL.md` now covers source files (bare names such as `main.rs`, the images error, the
  `<path>:<line>` quote row) and was copied to `~/.dotfiles/claude/skills/`.
- Gate 2: `docs/superpowers/reviews/2026-10-19-noriba-v0.5.13-code-viewer-review.md` (subagent-driven: per-task reviews on
  Tasks 1-8, one fix round each on Task 4 (a DOM wait the old render satisfied) and Task 7 (macOS test timeouts); one
  whole-branch review on the most capable model with 0 Critical / 0 Important / 10 Minor, 8 of them fixed in `ad2fe7b7`;
  M8 (CLAUDE.md over the ~40k guideline, pre-existing) and M9 (its premise was wrong: `ViewerHub::open` resets the mode to
  Preview on every open) recorded only). The first Windows QA run found VIEW-053 pointing at `surface::tests` instead of
  `surface::status_tests` (fixed in `31b7fb09`).
- Gate 1: Windows `31b7fb09` (record `db8fb189`; 3,097 passed / 0 failed / 10 ignored, 241 items) and macOS `31b7fb09`
  (record `a4eddad3`; 3,043 passed / 0 failed / 5 ignored, 325 items, `NORIBA_REQUIRE_METAL=1`, the six `view052_*` tests
  passed on their first real run, gallery baseline re-blessed for the new code-header scene, gui 38 scenes unchanged),
  11/11 gates on both OSes, both records on the same code; `cargo xtask qa merge v0.5.13` / `qa status v0.5.13` reported
  0 automated problems. Release complete under the Gate 1 + Gate 2 rule on 2026-10-20 (implemented and reviewed on Windows,
  macOS QA run from the Mac terminal through `noriba-cli msg`).

## v0.5.14 viewer jumps and search (2026-10-20)

Branch `feature/v0.5.14-viewer-goto-find` (issues #82 and #29), spec `docs/superpowers/specs/2026-10-20-noriba-v0.5.14-viewer-goto-find-design.md`,
plan `docs/superpowers/plans/2026-10-20-noriba-v0.5.14-viewer-goto-find.md`.

- Background: an agent could open a file in the viewer but not point at a place in it, and a Markdown link to a heading
  (`[x](#overview)`) scrolled nowhere. `noriba-cli view` gains `goto`, `find`, `outline` and `status`, `view open` takes a
  location (`file:12`, `file p.3`, or a whole quote as one argument), and `#` links jump to their heading.
- Locations: `crates/noriba-viewer/src/location.rs` (new, pure Rust) parses and formats `<line>[-<line>]` / `p.<n>[-<m>]`
  in the quote form and splits a quote into path and location. `crates/noriba-viewer/src/find.rs` (new) folds case and
  whitespace, reports lines and bounded excerpts and caps the match count. `protocol.rs` carries the new requests (`Goto`,
  `Find`, `FindStep`, `Outline`, `ViewStatus`, `Open.at`) and page messages (`find-result`, `outline-result`, scroll reports with
  `first_line` / `last_line`); `IpcRequest::reply_secs` is 5 s, or 30 s for the requests that round-trip through the page.
- Host: `crates/noriba-gui/src/app/viewer_nav.rs` (new) answers the requests. `goto` validates against host-side text (lines,
  page count, kind) and answers at once, never waiting for the page; Markdown / code `find`, `outline` and `status` also run
  in Rust over the source text, only a PDF's find / outline go to the page. `ViewerState.jump` and `ViewerState.page_request`
  carry a pending jump or page request with an increasing `seq`; `PageSync` pushes each once per `seq` after the document
  (not again on a reload or a switch back, re-pushed after `reset`). A PDF find / outline IPC request is parked until the
  page's `find-result` / `outline-result` with the same `req` + `version`, or its 30 s deadline
  (`DeadlineKind::PageRequest`, `app/frame_deadlines.rs`), and is refused when the PDF is not on screen. The IPC answer wait
  is `reply_secs() + 2 s` (`viewer/ipc.rs`), the CLI waits `reply_secs() + 5 s`.
- Page: `crates/noriba-viewer/assets/nav.js` (new) resolves lines to DOM ranges (Preview by `data-sourcepos`, Raw / code by
  `span.l[data-line]`), selects the target, centres it and reports the lines on screen; `viewer.js` adds `jumpTo`,
  `findInPdf`, `requestOutline` and the heading-link click handling; `pdf-view.js` jumps to a page or a `pdf-match`, builds
  a per-version text index for `find` from `streamTextContent` read with a reader (`getTextContent` needs
  `ReadableStream` async iteration, which WebKit lacks) and reads the bookmarks for `outline`; a resize that keeps the fit
  no longer restores the position (it cannot represent the top margin and snapped a centred match to the page top). The page never focuses
  and never sets `location.hash`. `markdown.rs` gives headings `h-` prefixed ids (so a slug cannot collide with a shell id) with an
  empty `a.anchor` hidden by `viewer.css`, and `markdown::outline` lists headings with their lines.
- CLI: `crates/noriba-gui/src/bin/noriba-cli.rs` parses `view goto / find / outline / status` and `view open <file>[:<line>]` /
  `<file> p.<n>` (`parse_view`, `parse_view_open`). An old noriba that rejects a new op is named (`this noriba does not
  support `view <sub>` (update noriba)`), and a located `open` answered without data warns that the location was ignored
  (exit 0).
- Boundaries and known limits: `view status` on a PDF names the page at the viewport's top edge (the v0.5.8 contract), so after
  a centred match near a page's top it can name the previous page while the CLI reply names the match page; vertical text,
  ruby and split glyphs can keep a PDF phrase from matching; a PDF page with more than 100,000 text spans cannot select
  matches beyond that limit (applied per match); a PDF zoom change rebuilds the text layer and drops the selection; Copy on
  Select does not run for a jump. `noriba-cli.rs` is now 1,142 lines (over the ~1,000 guideline; issue #77).
- Tests and QA: unit tests in `noriba-viewer` (`location.rs`, `find.rs`, `markdown.rs`, `protocol.rs`, `test_pdf.rs`),
  `viewer/{page_sync,page_script,state,ipc}.rs`, `app/viewer_nav.rs`, `app/tests/{viewer_nav,viewer_messages}.rs`, the
  `noriba-cli` bin tests; `tests/{noriba_cli,viewer_ipc}.rs`; real WebView tests in `tests/viewer_nav_windows.rs` and
  `tests/viewer_nav_pdf_windows.rs` (Windows) and `tests/macos_events/viewer_nav.rs` (macOS, `view062_*` / `view063_*`, plus
  the rewritten `view024_an_anchor_link_keeps_the_page_fed`). QA rows VIEW-058 to VIEW-063 (auto) and VIEW-064 (manual:
  the selection is visible without focus) / VIEW-065 (manual: a real book PDF) in `docs/qa/viewer.toml`.
- VIEW-043's controller-queued exit role is deterministic: a fast browser process completes `CreateCoreWebView2Controller`
  inside the call, so the same `flush` applied the result and the role spun to its 60 s deadline. The role now arms the
  `#[doc(hidden)]` `Window::test_viewer_hold_controller` seam (`flush` stops before a held `ControllerCreated`;
  `shutdown_viewers` clears every hold first, so the held controller is settled and closed as before), and
  `tests/viewer_hold_windows.rs` proves the hold holds and that its release reaches a ready WebView.
- Skill: `skills/noriba-viewer/SKILL.md` covers `goto` / `find` / `outline` / `status`, the `## Jumping to a place`
  procedure, the new errors and passing a quote to `view open`, and was copied to `~/.dotfiles/claude/skills/`.
- Dogfooding on the Windows debug build and the first Mac run found four problems after the whole-branch review, each
  fixed with a failing test first and a scoped re-review: (1) `a475a337` an inline code span that crosses a source line
  renders its line ending as a space (CommonMark), so `nav.js` counted one `\n` too few per crossing and a Markdown
  `goto` / `find --next` landed lines late in long blocks (`docs/history.md`'s first list item has 19 crossings) — the
  census now adds the line endings a crossing `<code data-sourcepos>` swallowed (spec R14); (2) `b58c37f6` pdf.js
  `getTextContent()` is `for await` over a ReadableStream, which this WebKit cannot iterate, so every PDF `find` on
  macOS answered `no matches` — the index reads `streamTextContent().getReader()` like the text layer (R15; the Windows
  test deletes the async iterator to mimic WebKit); (3) `d7425ee2` the PDF `ResizeObserver` callback restored
  `currentPosition()` even when the fit was unchanged and snapped a match centred in the top margin to the page top
  (R16); (4) `6e50011f` the VIEW-043 hold seam above.
- Gate 2: `docs/superpowers/reviews/2026-10-20-noriba-v0.5.14-viewer-goto-find-review.md` (whole-branch review on
  Fable, 3 Important fixed in `999ded25` — a hidden window parked PDF requests, page text reached stdout unsanitised,
  the skill lacked the no-bookmarks fallback — then the four dogfooding fixes above, each re-reviewed).
- Gate 1: Windows `d7425ee2` (record `7f127eee`; 3,158 passed / 0 failed / 10 ignored, 247 items) and macOS `d7425ee2`
  (record `55da3040`; 3,097 passed / 0 failed / 5 ignored, 331 items, `NORIBA_REQUIRE_METAL=1`, the 11 new
  `macos_events` tests on their first green run, no pixel re-bless needed); 11/11 gates on both OSes, both records on
  the same code; `cargo xtask qa merge v0.5.14` / `qa status v0.5.14`: 0 automated problems. Release complete under the
  Gate 1 + Gate 2 rule on 2026-10-20 (implemented on Windows, the macOS tests and QA run from the Mac terminal through
  `noriba-cli msg`; the manual rows VIEW-064 / VIEW-065 are the R1 on-device check, performed by 洋一郎さん).

## v0.5.15 remote terminal view (issue #87) (2026-10-20)

Branch `feature/remote-terminal-view` (issue #87; #74 is solved on the same branch), spec
`docs/superpowers/specs/2026-10-20-noriba-remote-terminal-view-design.md`, plan
`docs/superpowers/plans/2026-10-20-noriba-remote-terminal-view.md`, ADR `docs/adr/0003-gui-shows-remote-terminals.md`.

- Background: Windows could hand work to the Mac's Claude Code with `msg send`, but whether it had stopped or was waiting for
  input could only be learned by walking to the Mac and reading its screen. Terminals another machine's noriba joined to
  the same project (same passcode) now show read-only in the local sidebar, PreviewCarousel and main area, in the same list
  as local ones, and their waits raise badges and a local OS notification carrying the peer's notification text. This widens
  the messaging discussion's §6.1 "the GUI only shows a small read-only status" to "the GUI shows remote terminals" (D19,
  ADR 0003); the controls (join / leave / role / `--no-screen`) stay CLI-only.
- Discovery (D17): each host keeps one continuous browse feeding a `PeerTable` (`noriba-messaging/src/peers.rs`, new).
  `msg list` answers from the table at once; `msg send` waits for the table to fill only within `--wait`. mdns-sd keeps one
  listener per service type and `stop_browse` drops it and the cache, so the continuous browse never calls `stop_browse`.
  Hosts of projects with a passcode are built at boot off the UI thread (`messaging/startup.rs`; a request meanwhile is
  answered "starting" and the CLI retries; closes #74).
- Mirror connection (D13 / D14 / D15): a long-lived connection of its own kind on the same TCP port. Handshake labels
  `MIRROR-CLIENT` / `MIRROR-SERVER` (an old noriba rejects them at the proof check), per-direction keys from the session
  key (HKDF `noriba-mirror-c2s` / `-s2c`) with counter nonces (a replayed, swapped or reflected frame fails to decrypt, a
  failed stream refuses further frames), a 4 MB frame cap, its own cap `MAX_MIRROR_PEERS` (8), heartbeat 5 s / stale 15 s /
  backoff 5 -> 10 -> 20 -> 60 s. Frames are postcard `MirrorFrame`s (`noriba-messaging/src/mirror/{frame,wire,rows}.rs`, new);
  a screen goes first as all rows, then as changed rows only, at most every 100 ms per terminal (latest wins);
  `apply_screen` refuses grids over 1000 x 1000. The one-shot `msg send` path (`PEER_DEADLINE`, `MAX_INFLIGHT_PEERS`),
  `WIRE_VERSION` and `PROTOCOL_VERSION` are unchanged.
- Publisher: `messaging/mirror_publish.rs` (a thread per subscriber, a `latest` cache, no screens for a `--no-screen`
  terminal) and `app/mirror_publish.rs` (`sync_mirror_publish`: `publish_*` only from the UI thread in Phase A, one wait
  epoch per entry into waiting, `Wait.text` fixed at the wait's start, D22). Joining publishes the screen (D7); the opt-out is
  `msg join --no-screen`. `msg status` gains `Screen: shared | off` and `Viewers: N` (D23).
- Viewer: `messaging/mirror_watch.rs` (connects to table peers and fills an inbox; two records of one process make one
  connection; never its own instance) -> `app/remote.rs` (`sync_remote_terminals`, before `run_notification_syncs`) ->
  `AppState.remote` (`RemoteHub` in `state/remote.rs`, no `Session`). Ids are minted locally per (peer instance, remote
  UUID) (D21). A remote wait is injected into `AppState::attention`; the local attention tracker is never touched (D10).
  `Wants` names only the carousel's terminals and the active one (D16). A lost peer keeps its last screen with 🔌 (D11) and
  is forgotten after 150 s. Nothing remote is written to `workspace.toml` (a remote active terminal saves as `None`, and the
  restore then picks the project's first local terminal).
- Display and input: remote rows / cards follow the local ones (expanded rows, rail, carousel) with the host OS icon
  🍎 / 🪟 / 🐧, ✋ / ⏳ / 👻 and 🔌, and no close button. The main area paints the remote screen read-only
  (`widget_tree/draw/remote.rs`: hollow cursor, scaled down to fit a larger grid, never up) under the header
  `{icon} {host} · {name} · 読み取り専用 · 最終更新 {N} 秒前` (`messaging/header.rs::remote_status_label`). While a remote
  terminal is active, keys, IME, paste, right-click paste, drops and mouse go nowhere and ask no frame (`active_is_remote`,
  including the drag-over Copy cursor and the paste chord). A remote wait's OS notification title reads `🍎 host · name` and
  its click selects the remote terminal.
- Boundaries and known limits: no scrollback, no direct key input, no join persistence (#65), no IPv6 (#64), no channel
  binding (#62). Sitting at both machines, a wait notifies on both (D9). `messaging/host.rs` is 927 lines and
  `app/render.rs` 920 (new paths went to new files). `CLAUDE.md` is over the ~40k character guideline (it was ~42k before
  this branch).
- Tests and QA: unit tests in `noriba-messaging` (`peers`, `net`, `mirror::{frame,wire,rows}`, `discovery`),
  `noriba-terminal` (`live_rows`), `noriba-gui` `app/tests/{mirror_publish,remote_sync,remote_select,remote_tree,remote_input}.rs`;
  `tests/{messaging_mirror,messaging_watch}.rs`; the one-process end to end `tests/remote_view_e2e.rs` (a publisher host with
  a `FakePty` session -> a test App: row and card within 5 s, the screen shown and following, one OS notification, leave
  removes the row); the pixel scene `remote-terminal`. QA rows MSG-024 to MSG-030 (auto), MSG-031 / MSG-032 (manual: the
  toast click on two real machines, Wi-Fi off -> 🔌 -> gone in about 2 minutes), SIDEBAR-013, RENDER-033, OSNOTIFY-012.
  `cargo test --workspace` on Windows at Task 17: 3,270 passed / 0 failed / 10 ignored (171 test binaries).
- Gate 1: Windows `c4e4707f` (record `30e25d79`; 11/11 gates, 259 items, 3,284 passed / 0 failed / 10 ignored) and macOS
  (record `7f4cfa7f`, run from the Mac terminal asked through `noriba-cli msg`; 11/11 gates, 343 items, 3,222 passed / 0 failed /
  5 ignored); the `remote-terminal` pixel scene blessed on both OSes after a 0-diff compare against a copy of the baseline;
  `qa merge v0.5.15` / `qa status v0.5.15`: 0 automated problems. Gate 2: the whole-branch review (0 Critical / 4 Important,
  fixed in one wave and re-reviewed clean) after 17 task-scoped reviews. Completed 2026-10-20.

## v0.5.16 sidebar rail (issue #90) (2026-10-21)

Branch `feature/v0.5.16-sidebar-rail` (issue #90; also closes #49 and #17), spec
`docs/superpowers/specs/2026-10-21-noriba-v0.5.16-sidebar-rail-design.md`, plan
`docs/superpowers/plans/2026-10-21-noriba-v0.5.16-sidebar-rail.md`. Replaces the v0.5.1 collapse design's rail / tree
(`2026-10-08-noriba-v0.5.1-sidebar-collapse-design.md` §1 / §2) and the v0.4.1 auto-expand design, both kept as history.

- Background: with 9 projects and 20 terminals the tree sidebar no longer fit the window height, while only 3-5 terminals
  are watched at a time and the rest is background. The sidebar is mostly used to switch to a project's terminal, sometimes
  to find the ✋ terminals; per-terminal information (remote, role, host, viewer, messaging) kept growing. The remote OS badge
  🪟 did not read as Windows.
- 洋一郎's decisions (2026-10-21 brainstorm, four browser mockups): (1) the sidebar is a project rail (one tile per project)
  plus one project's terminals, no tree; (2) collapsed = the rail alone, a tile click switches to that project's terminal, no
  flyout (the PreviewCarousel already lists a project's terminals); (3) expanded, the panel shows the current project's
  terminals and below them ELSEWHERE, the other projects' terminals that deserve attention; (4) "deserve attention" = ✋ / 🔺 /
  👻 / 🔊 / 🔌 (not ⏳, not 📄); (5) OS badges are drawn by noriba, not emoji; (6) a tile activates the terminal last seen in
  that project (not persisted; first terminal after a restart); (7) the initial display order is the saved order (the last
  MRU order), with no one-time normalisation.
- My calls (D1-D10): D1 tile label = the first two graphemes (one letter collided: tsukune / tably-site); D2 the rail and the
  panel scroll on their own (closes #49); D3 the PROJECTS header band is gone, `+` / ⚙ / « » sit at the bottom of the rail;
  D4 the display order is fixed (activation does not move a project, so tiles stay where they are remembered) and
  Ctrl+Shift+Up/Down keeps cycling an internal MRU (`AppState::project_mru`); D5 `expanded_projects`, the chevron and
  `WidgetAction::ToggleProject` are removed (old `workspace.toml` files still load: serde ignores the key); D6 minimum width
  216 -> 256 (rail 48 + panel 208), default 288 and maximum 500 unchanged; D7 the faint row text is the cwd path (`~` for the
  home, elided from the start), `host · role` for a remote row, the project name on an ELSEWHERE row; D8 only an ELSEWHERE
  ✋ row shows its wait age (`<1m` / `Nm` / `Nh` / `Nd`); D9 OS badges close to the real logos (see Gate A); D10 labels are
  upper-case English (`ELSEWHERE`).
- Gate A (2026-10-21): 洋一郎 checked the gallery preview, found it "almost OK" and asked for Windows / Apple badges close to
  the real logos. `Canvas` has no path fill and the Metal backend draws shapes with per-shape shaders, so a path fill would be
  a renderer project; instead a two-glyph subset of Font Awesome Free 6.7.2 Brands (`apple` U+F179, `windows` U+F17A; font
  SIL OFL 1.1, icons CC BY 4.0) is bundled (renamed at Gate 2, see below: `crates/noriba-gallery/assets/NoribaBrandGlyphs.ttf`,
  attribution and trademark note in `assets/NOTICES.md`, licence texts in `assets/licenses/`) and drawn as text through `status_badges::draw_badge`: Windows in Windows 11 blue
  `#0078D4` (`BRAND_WINDOWS`, every theme), Apple in `on_surface`; 🐧 / 🖥️ stay emoji. 洋一郎 then approved ("lgtm").
- Rulings during the build (from the SDD ledger): Task 7 updates the persist tests' 216 to 256 so Task 10 only adds
  `an_old_width_of_216_is_raised_to_256`; manifests stay stale between Task 7 and Task 12 (no `qa run` in between); the brief's
  `start_truncate(.., 60.0, ..)` arithmetic was wrong (7 graphemes x 10 = 70) and the test uses 70; a long name leaves room for
  the trailing text + 6px so the wait age stays visible; the current-section heading shows only when the active project has at
  least one row; `App::toggle_sidebar` re-arms the reveal so expanding shows the active row; the active tile text stays
  `on_primary_soft` (the v0.5.1 cell colour approved at Gate A; spec §1.2 corrected); the CLAUDE.md sidebar invariants were
  rewritten in Task 12.
- Implementation: gallery `ProjectRail` (`widgets/project_rail.rs`), `SidebarPanel` (`widgets/sidebar_panel.rs`), the
  rebuilt `Sidebar` card (rail + 1px divider + panel), `TerminalListItem` secondary / trailing text
  (`TruncateMode::Start`), `status_badges::draw_badge`; `SidebarRail`, `SidebarHeader`, `ProjectNode`,
  `WidgetId::{SidebarHeader, SidebarProjectChevron}` and `WidgetAction::ToggleProject` are deleted. App side:
  `AppState::{project_mru, last_active_terminal, sidebar_reveal_pending, rail_scroll_y, panel_scroll_y}` (none persisted),
  `widget_tree/elsewhere.rs` (`notable_kind` classifies ✋ -> 🔺 -> 👻 -> 🔊 -> 🔌, which is not the `stack()` order; oldest wait
  first), the wheel over the rail / panel scrolls three tiles / rows per notch (before the remote-terminal `NoOp`), and
  `DeadlineKind::SidebarAge` re-renders the ages once a minute only while ELSEWHERE shows one (that frame is full).
- Known limits: the main-area remote header still prints the emoji OS icon; two projects with the same two letters share a
  label (told apart by position and the ✋ count); no drag-and-drop reordering, tooltips or project colours.
- CLAUDE.md was brought back under the ~40k character guideline (43,674 -> 39,955) in Task 12: the per-release feature list and
  version tags were dropped (the Project section's feature paragraph was removed, not moved; the release notes in this file
  are the feature list), and these reasons were dropped from CLAUDE.md (the rules stay there): `windows` 0.58 -> 0.62 moved
  `Result` / `HSTRING` / `PCWSTR` and handle params, and IMM32 signatures drift (ADR 0002); a window size computed from the grid
  collapsed the window under the old fixed-grid contract; PowerShell without UTF-8 console encoding falls back to CP932; the
  `WindowHandler` shim exists because `SetWindowLongPtrW` stores a thin pointer; there is no `WM_NORIBA_TERMINAL_EXITED`; the
  naming code consumes `take_title_update`; agents run non-interactive shells with no TTY (why `noriba-cli` is a real command
  and reads stdin only without a message argument); an iconic window's wake has an empty update region, so no `WM_PAINT`
  arrives; the macOS host compares the PDF declaration every frame (why
  `DocContent::Pdf` compares digest + length); `build.rs` watches each pdf.js file; WinRT `Show` pumps messages (why toast
  commands wait for dispatch depth 0); a DNS label is 63 bytes
  (why `subtype_domain` keeps 32 hex); on Windows `dirs` reads / renames the real `workspace.toml`; `fseventsd` registration
  happens off the loader thread (why viewer tests wait for `wait_registered`); a modal's hit map comes from the modal window's
  paint. The trim had also dropped four rule fragments; Gate 2 restored them ("never the Running spinner" for follow-up
  frames, "the `msg send` path is untouched" by `MAX_MIRROR_PEERS`, shown test windows "must not take the foreground",
  in-memory test clipboards "so clipboard-content tests run on both OSes").
- Gate 2 fixes: (1) OFL condition 3 forbids a Modified Version from using the Reserved Font Name "Font Awesome", so the
  subset's name records were renamed to "Noriba Brand Glyphs" (PostScript `NoribaBrandGlyphs-Regular`; copyright kept,
  OFL licence / URL records added, outlines unchanged) and the OFL 1.1 / Apache 2.0 texts and a CC BY 4.0 notice ship in
  `assets/licenses/`; (2) closing the active terminal records its replacement as the project's last-seen terminal;
  (3) deleting the active project activates the MRU front (display order only when the MRU is empty) through
  `set_active_project`, as v0.5.15 effectively did when the display order was the MRU; (4) SIDEBAR-020 gained OS-neutral
  tests and lists macOS.
- Gate 1: the first macOS run on `8bab91e7` failed 10/11: the macOS-only `macos_events` tests MEV-002 / MEV-031 still
  expected Cmd release to move the project to `projects[0]` (Task 5 moved the MRU to `project_mru`; those tests never run on
  Windows). The Mac fixed them test-only (`0602f9d7`: assert `App::project_mru()[0]` and that the display order is unchanged).
  On `0602f9d7`: macOS (record `89082a21`, asked through `noriba-cli msg`; 11/11 gates, 350 items, 3,244 passed / 0 failed /
  5 ignored; baselines re-blessed after a compare against a copy, every diff inside the sidebar card plus the carousel's Apple
  glyph; CoreText resolves "Noriba Brand Glyphs" and Metal draws both glyphs) and Windows (record `61724dad`; 11/11 gates,
  266 items, 3,304 passed / 0 failed / 10 ignored; baselines re-blessed the same way). `qa merge v0.5.16` / `qa status
  v0.5.16`: 0 automated problems. Gate 2: the whole-branch review (0 Critical / 4 Important, fixed in one wave and re-reviewed
  clean) after 14 task-scoped reviews. Gate A: 洋一郎's gallery review ("lgtm" after the logo revision). Completed 2026-10-21.
- 洋一郎's manual check (2026-10-22): with projects A-D, Ctrl+Shift+Down twice to C, then (after the Ctrl release) Down went
  to A, B, D instead of D, A, B, C. D4 had kept the keyboard cycle on `project_mru`, so after the release committed C to the
  MRU front the cycle no longer matched the fixed rail. Ruling: with a fixed display order the cycle follows it.
  Ctrl+Shift+Up/Down and Previous / Next Project now step through `App::project_cycle_order` (= `AppState::projects`,
  wrapping); `project_mru` stays for what deleting the active project activates and is still committed on the Ctrl release.
  Tests: `input_router::project_cycle_follows_the_display_order_after_a_commit`,
  `menu_commands::menu_project_cycle_follows_the_display_order` (SIDEBAR-018). Gate 1 was redone on the fix (`fce22dc9`):
  Windows (record `7a143758`; 11/11 gates, 266 items, 3,306 passed / 0 failed / 10 ignored) and macOS (record `9ff906ba` on
  `7a143758`, asked through `noriba-cli msg`; 11/11 gates, 350 items, 3,246 passed / 0 failed / 5 ignored; pixels passed
  without a re-bless). `qa merge v0.5.16` / `qa status v0.5.16`: 0 automated problems. 洋一郎 confirmed the fix ("LGTM").
- Follow-ups (not in this release): the remote header still shows the emoji OS icon; WSL cwd paths are not shown with `~`;
  no app-level test lights the running dot; the hover tint stays on a row that a wheel scroll moved until the mouse moves;
  no GUI pixel scene shows the Windows brand glyph (only the gallery does).

## v0.5.17 remote input (issue #98) (2026-10-22)

Branch `feature/v0.5.17-remote-input`, spec `docs/superpowers/specs/2026-10-22-noriba-v0.5.17-remote-input-design.md`, plan
`docs/superpowers/plans/2026-10-22-noriba-v0.5.17-remote-input.md`, ADR `docs/adr/0004-gui-sends-replies-to-remote-terminals.md`.
Takes over v0.5.15's D3 "read-only; direct key input is the next step".

- Background: a remote terminal could be watched but not answered. When a Claude Code on another machine stops at "give the
  push instruction yourself" or at a choice list, a person had to walk to that machine and type. What is wanted is a short
  reply to a waiting terminal, not SSH-style remote control (洋一郎, 2026-10-22).
- 洋一郎's decisions: the main header of a remote terminal gets a "⌨ 返事" button that opens a small floating panel (not a
  modal, nothing dimmed) with a one-line text field and eight key buttons (↑ ↓ ← → Enter Esc Tab Ctrl+C); a reply is
  accepted by every joined terminal of the project (no per-terminal opt-in); it is sent from the GUI only (D5 / D6, ADR 0004).
- My calls: `--no-screen` terminals take no replies (D8); no sender header on a reply (D9); an older peer or a Stale one
  disables the send buttons with a reason (D10); the result is shown inside the panel, no toast (D11); the wire carries
  logical keys and the publisher encodes them from the terminal's own modes (D14); the text is flattened to one line on the
  publisher too and capped by `MAX_INPUT_TEXT` = 4096 bytes (D15); ⏸️ joins take the reply with CR (D17); a delivered reply
  acknowledges the wait (D19: a Claude Code star title keeps a wait alive through typing); `Input` is accepted only for a
  terminal in that subscriber's `Wants` (D20).
- Wire: two new `MirrorFrame` variants at the end (`Input { seq, .. }` viewer -> publisher, `InputResult { seq, outcome }`
  back); `MIRROR_VERSION` stays 1 and `Hello` keeps its shape. The viewer sends `Input` only when the peer's Hello
  `app_version` passes `supports_input` (>= 0.5.17), so a v0.5.16 peer sees no new frame and keeps its connection (D16: the
  workspace version was bumped on the branch's first commit so two dev machines see each other as 0.5.17).
- Publisher: `messaging/remote_input.rs` (`clean_reply_text`, `key_event_for`, `InputRateLimit` 20 per second per connection,
  `MAX_PENDING_INPUTS` 64); `mirror_publish.rs` queues `IncomingInput` for the UI and `app/remote_input_apply.rs`
  (`sync_remote_input`, Phase A) checks, injects into the PTY and answers exactly one `InputResult` per input. Logs carry the
  length of a reply, never its text.
- Viewer: a per-peer outbox in `mirror_watch.rs` (dropped on disconnect, so a reply never arrives after a reconnect);
  `app/remote_input_panel.rs` tracks pending seqs and times a reply out after `REPLY_TIMEOUT` (5 s: "unknown");
  `ReplyFailure::TooLong` is the viewer-side oversize refusal. The field takes keys, characters, paste and IME only while it
  has focus (`remote_input_has_focus`); the old "input to a remote terminal goes nowhere" rule holds otherwise. IME
  composition works on Windows and macOS.
- Rulings recorded during the build: the caret blinks with the terminal cursor's tick (a blinking caret shows focus in a
  non-modal panel; the modal field's caret is steady because its tick is parked), and the blink park is refreshed every frame
  in Phase A; Task 3 and Task 5 implementers drafted code before tests (the final review looked at those tests).
- macOS key path: `key_down_for` returns before `interpretKeyEvents:` when the router consumed Enter / Esc / arrows for the
  field, so they are not handled twice; Cmd chords reach the field through `performKeyEquivalent:`. MEV-044
  (`tests/macos_events/remote_input.rs`) and `partial_redraw_macos::a_remote_input_field_change_is_never_a_partial_frame` were
  written on Windows and first ran on the Mac in Gate 1 (both passed).
- Gate 2: 13 task-scoped reviews, then the whole-branch review (0 Critical / 1 Important: a reply that did not arrive lost
  its text; now the text is put back into an empty field on a failure, a drop or the 5 s timeout), fixed in one wave with 7
  minors and re-reviewed clean. 洋一郎 reviewed the panel in the gallery (new v0.5.17 section on the Widgets page; "LGTM").
- Gate 1: Windows (record `17ea43fd`; 11/11 gates, 270 items, 3,388 passed / 0 failed / 10 ignored; the first run failed at
  build because `target/debug` had grown to 505.8 GiB and filled C:, the second at link because RENDER-033 still named a test
  renamed in Task 6, fixed in `2e60c0f4`) and macOS (record `79c792f9` on `17ea43fd`, asked through `noriba-cli msg`; 11/11
  gates, 355 items, 3,328 passed / 0 failed / 5 ignored; the Mac had moved from macOS 26.3.1 to 27.0.1, so every scene was
  re-blessed after a compare of the old commit redrawn on 27.0.1 showed diffs only in widgets-t0..t3 / remote-terminal /
  sidebar-expanded). Windows baselines were re-blessed after a compare against a copy plus the new widgets-t4.
  `qa merge v0.5.17` / `qa status v0.5.17`: 0 automated problems. Completed 2026-10-22.
- Follow-ups (not in this release): a restored long reply does not scroll its caret into view; no macOS test for
  Option-as-Meta being off while the field has focus; a peer whose first mirror frame is not `Hello` gets that frame logged
  with its derived `Debug` (an `Input` would show its text); Windows AltGr+A/C/V/X act as editing chords in the field (as in
  the modal field); menu Copy still copies the terminal selection while the field has focus; a card shorter than about
  170 DIP lets the panel cover its own button.

## v0.5.18 English UI text (issue #101) (2026-10-23)

Branch `feature/english-ui-text`. No spec or plan: a text-only change decided in conversation.

- Background: the UI is meant to be English throughout, but v0.5.17's remote input panel shipped Japanese labels, and an
  audit of every Japanese string literal in product code found more in the v0.5.15 remote header and the viewer (status
  text, WebView start-up failures, the PDF WebKit notice and the page's loading text). The English guide even said "the
  viewer's own messages are in Japanese for now" (洋一郎, 2026-10-23).
- 洋一郎's decisions: "返事 (Reply)" also names the feature wrongly (the button types text and keys into the remote
  terminal; it is not answering a message), so the header button becomes `⌨ Type`; the scope is every Japanese UI string
  (remote terminal, viewer status / start-up failures, the PDF WebKit notice), not only v0.5.17's.
- The strings: `⌨ Type` / `Send`; the remote header `· read-only · updated Ns ago`; the panel status `Delivered`,
  `Delivery not confirmed`, `Not delivered (<reason>)`, `Can't send: ...`; the viewer `Not found`, `Deleted`,
  `Too large (max 10 MB)` / `Too large (PDFs max 50 MB)`, `Not a text file`, `Could not display[: ...]`, `Loading…`,
  `WebView2 Runtime is required`, `Viewer unavailable (could not create WebView2 / the WebView)` and
  `Showing PDFs needs a newer WebKit (Safari 17.4 or later)`.
- My calls: internal identifiers (`ReplyStatus`, `REPLY_LABEL`, `reply_*`) keep their names (about 460 uses, none shown to
  the user); the fixed button widths (84 / 72 px) stay; `viewer::surface::status_text` now recognises the PDF WebKit notice
  by equality with `PDF_UNSUPPORTED_TEXT` instead of a Japanese prefix match, so a wording change cannot silently add the
  "Could not display" prefix; Japanese sample terminal content in the gallery (a Claude Code prompt, IME input) stays.
- Docs: the en / ja viewer guides quote the English strings (and list `WebView2 Runtime is required`, missing before), the
  messaging guides and READMEs describe the feature as typing text and keys, the QA manifests' manual steps and
  `skills/noriba-viewer/SKILL.md` follow.
- Tests were rewritten to the English strings first and seen failing (5 lib tests) before the product strings changed.
- 洋一郎's rulings after review: the mixed `Can't send` / `Could not display` styles stay; an OS error passed through
  `Could not display: <error>` stays in the OS's language (the user chose it), so it is not an untranslated string.
- Gate 2: the whole-branch review (0 Critical / 2 Important: three QA `auto` titles still quoted the Japanese viewer
  strings, fixed in `6d8c3f35`; the pixel baselines needed a re-bless) measured the longest panel status at about 298 px
  against the panel's 336 px minimum line, so nothing is clipped; the missing `Not a text file` row was added to the guides.
- Gate 1: Windows (record `24667e45`; 11/11 gates, 270 items, 3,388 passed / 0 failed / 10 ignored; a compare before the
  bless showed diffs only in the remote header line of remote-terminal / sidebar-expanded and the text of the gallery's
  widgets-t0 / t1) and macOS (record `f6733012` on `24667e45`, asked through `noriba-cli msg`; 11/11 gates, 355 items,
  3,328 passed / 0 failed / 5 ignored; the same scenes differed, plus a slight vertical shift of the header's icon and name
  once no Japanese glyph sets the line metrics). `qa merge v0.5.18` / `qa status v0.5.18`: 0 automated problems.
  Completed 2026-10-23.
- After Gate 1, `main` had gained #100 (READMEs and guides refreshed for v0.5.13-v0.5.17, quoting the Japanese strings and
  a new "8.2" section on the panel); it was merged into the branch and its text moved to the English strings (headings
  "Typing into a remote terminal", READMEs' Status at v0.5.18). Docs only, so the Gate 1 records stand.

## v0.5.19 clickable paths and URLs (issue #3) (2026-10-23)

Branch `feature/issue3-clickable-links`. Spec `docs/superpowers/specs/2026-10-23-noriba-issue3-clickable-links-design.md`;
plan `docs/superpowers/plans/2026-10-23-noriba-issue3-clickable-links.md`. QA rows `docs/qa/links.toml` (LINK-001..011).

- What shipped: Ctrl+click (Cmd+click on macOS) on a file path (`Update(src/a.rs)`, `path:12`, Windows drive paths, WSL
  paths) or an http / https URL in the terminal. Links come from OSC 8 (`Cell.link`, http / https / file URIs only, kept
  across SGR reset, dropped by erase) and from text detection under the cell (`Terminal::link_at`, across soft wraps,
  never across a hard newline, OSC 8 first). A path is probed off the UI thread and classified: missing -> notice toast;
  Markdown / PDF / text -> the viewer at the line; folder, image, allowlisted binary and URL -> the `OpenExternal`
  confirmation modal -> `Window::open_path(path, is_dir)` / `open_url`; `.exe` / `.app` bundles -> notice, never launched.
- Hover: while the modifier is held the link under the pointer gets a hand cursor and an underline on every row it
  covers (in the glyph's own colour, also when selected). Pressing the modifier without moving updates it
  (`InputRouter::on_modifiers_changed`; macOS `PendingInput::ModifiersChanged`, MEV-045). In a mouse-tracking app only
  paths a probe confirmed exist count (3 s stale cache), so a click on anything else still reaches the app.
- Rulings: link detection treats CJK / fullwidth punctuation as delimiters, cuts Japanese text right after an ASCII
  extension (`src/main.rsを修正`) and keeps Japanese file names whole; `resolve_link_path` rejects control characters and
  UNC / device paths (`\\host\..`, `//host/..`, `\\?\`, `\\.\`) except `\\wsl.localhost\` / `\\wsl$\` so that a printed
  path cannot make noriba touch SMB (NTLM leak) before any confirmation; `open_path` takes `is_dir` so macOS never stats
  on the UI thread, and the macOS bundle check uses `NSURLIsPackageKey`; the confirmation target is drawn in the mono
  `CodeBody` style, 44 cells per line, 6 lines at most (head 3 + `…` + tail 2), with the strings and wrapping shared from
  `noriba_gallery::target_wrap` (the plan's 56 proportional cells overflowed the 360 DIP body).
- Windows hover details: `TME_LEAVE` is armed on main-window moves; the hover clears on leave, focus loss and a Ctrl
  `WM_SYSKEYUP`. Known asymmetry: Ctrl pressed while the viewer's WebView2 has focus shows no hover (LINK-010).
- Gallery: a notice toast, `OpenExternal` samples (URL, long URL, folder) and a hovered-link underline in the sample
  terminal and the `grid` scenes; pixel scenes `modal-open-external` and `link-hover`.
- Not done on purpose: OSC 8 does not go into `WireCell` (remote terminals have no links); no `noriba-cli` change, so
  `skills/` is untouched.
- Final-review hardening: the probe thread canonicalizes (`canonical_link_path`, symlinks / junctions resolved, Windows
  verbatim prefixes stripped and re-checked) and classification, the confirmation, the viewer and `open_path` all use
  that path, so `demo.mp4 -> payload` or `docs -> Evil.app` is judged by its target; a path resolving to a UNC share is
  refused (mapped network drives included). `resolve_link_path` also refuses NT `\??\` prefixes, bidi / format
  characters and macOS `/net` / `/Network`, and on Windows accepts only drive-rooted or WSL results (a drive-less OSC 7
  cwd counts as unknown). Clicked URLs go through `validate_link_url` (no userinfo, no bidi / format characters,
  `scheme://host` inside the never-elided head). Unresolvable paths and refused URLs are no link (no hover, not taken
  from a mouse-tracking app). A double click opens one confirmation. Hiragana ends a URL; OSC 8 `file://` accepts only an
  empty host or `localhost`; RIS ends an open OSC 8 link; `.svg` is shown as text; a notice at the toast cap drops the
  oldest notice before any other toast.
- Gate 1: Windows first recorded `4feb9875`; the first macOS run on `4feb9875` failed two `noriba-viewer::link::tests`
  cases (`wsl_paths_need_a_distro`, `wsl_unc_paths_are_still_resolved`) because Unix `Path::is_absolute` and `Path::join`
  treat `\\wsl.localhost\...` as relative and join with `/`, fixed in `8706decc`. On `8706decc`: macOS (record `b0df893f`,
  asked through `noriba-cli msg`; 11/11 gates, 365 items, 3,440 passed / 0 failed / 5 ignored) and Windows (record
  `891ed86e`; 11/11 gates, 279 items, 3,511 passed / 0 failed / 10 ignored). `qa merge v0.5.19` / `qa status v0.5.19`:
  0 automated problems. Completed 2026-10-24.
- Follow-ups (not in this release): check symlink chains and normalize paths before probing (#103); keep the canonical
  path exact and refuse hidden characters in it (#104); a click is ignored while the previous confirmation is closing
  (#105); refused and unreadable paths say "File not found" (#106); expand `~/` in clicked paths (#107); split
  `router.rs`, `wnd_proc.rs` and `macos_events/modal.rs` under 1,000 lines (#108).

## v0.5.20 theme palettes, visual guide and 1980s retro themes (issue #110) (2026-10-24)

Branch `feature/issue110-themes-and-retro`. Spec `docs/superpowers/specs/2026-10-24-noriba-issue110-themes-guide-and-retro-palettes-design.md`;
plan `docs/superpowers/plans/2026-10-24-noriba-issue110-themes-guide-and-retro-palettes.md`. QA rows `docs/qa/appearance.toml` (APPEAR-001..010).

- What shipped:
  - Visual theme reference guides (`docs/guide/ja/themes.md`, `docs/guide/en/themes.md`) with 40 SVG visual preview cards
    (`docs/guide/{ja,en}/themes/*.svg`) rendering actual UI wireframes, color swatches, and sample terminal output for every
    GUI theme and terminal color scheme.
  - Active sidebar state visibility across all themes: strengthened `surface_secondary_subtle`, `secondary_soft`, and
    `surface_subtle` separation from `surface` across all existing Light and Dark palettes (without touching layout,
    border widths, or geometry) and extended `every_theme_meets_the_contrast_rules` with 4 active-state WCAG checks (22 pairs total).
  - Expressive Light `surface` / `canvas` colors across all 8 existing Light themes (`sky-light`, `ocean-light`,
    `mountain-light`, `meadow-light`, `cute-light`, `cool-light`, `pro-light`, `pop-light`), replacing plain `#FFFFFF`
    with theme-characteristic pastel surfaces while keeping cards crisp and all WCAG ratios passing.
  - 4 new 1980s retro theme concepts added to both GUI themes (`ThemeConcept::ALL` = 12 concepts × Light / Dark = 24 GUI
    themes, 4×3 grid in Settings > Appearance) and terminal color schemes (`BUILTIN_SCHEMES` = 15 presets):
    **8-Bit** (`eightbit` / `retro-8bit`), **Green CRT** (`green-crt`, P1 phosphor 525 nm), **Amber CRT** (`amber-crt`,
    P3 phosphor 590 nm), and **Mono CRT** (`mono-crt`, P4 white phosphor / paper-white).
  - Strict 3-bit Digital RGB constraint for **8-Bit** (`eightbit-light`, `eightbit-dark`, and `retro-8bit`): every channel of
    all 24 core tokens and `on_danger` is strictly `0x00` or `0xFF` (`#000000`, `#0000FF`, `#FF0000`, `#FF00FF`, `#00FF00`,
    `#00FFFF`, `#FFFF00`, `#FFFFFF`), enforced by `eightbit_themes_use_only_pure_digital_8_colors`. `ThemeCore::finish` sets
    `on_danger = #000000` when `danger == #FF0000` (5.25:1 >= 4.5).
- Gate 2: whole-branch review (`docs/superpowers/reviews/2026-10-24-noriba-v0.5.20-themes-and-retro-review.md`; 1 Critical
  QA manifest test-name mismatch in `APPEAR-001` and Minor doc-comment/spec table items fixed before `28380412`, plus added
  `retro_8bit_scheme_uses_only_pure_digital_8_colors`).
- Gate 1: recorded on `28380412` after `qa bless` for the updated theme palettes and 4×3 Settings tiles / 15-scheme scrollbar:
  macOS (record `c89fea94`, asked through `noriba-cli msg`; 11/11 gates, 365 items, 3,442 passed / 0 failed / 5 ignored) and
  Windows (record `ce1a92be`; 11/11 gates, 279 items, 3,513 passed / 0 failed / 10 ignored). `qa merge v0.5.20` /
  `qa status v0.5.20`: 0 automated problems. Completed 2026-10-24.

## v0.5.21 OSC 7501 Program Status Protocol support (issue #112) (2026-10-25)

- Zero-config real-time detection of AI coding agent state (Antigravity CLI `agy`, Claude Code `claude`, etc.) using the OSC 7501 Program Status Protocol (`docs/superpowers/specs/2026-10-24-noriba-issue112-osc7501-program-status-design.md`, plan `docs/superpowers/plans/2026-10-25-noriba-issue112-osc7501-program-status.md`).
  - Terminal capability probe: noriba auto-replies to `ESC ] 7501 ; ? BEL/ST` with `\x1b]7501;?\x07` (`noriba-terminal`).
  - Robust parser: parses `state`, `kind`, `title`, `msg`, and `progress` key-value pairs with Base64 decode, 2048-byte length cap, and control-character sanitization (`noriba-terminal`).
  - AttentionTracker & SessionStatus integration: maps states to `WaitKind::{Permission, Question, Auth, Done, Error}`. OSC 7501 acts as the single source of truth when active, suppressing legacy title matching, exit toast (`OSC 133;D`), and unread failure badges (`🔺`).
  - Selective acknowledgment: viewing/activating a terminal clears `Done` and `Error`; `Permission`, `Question`, and `Auth` strictly require user keyboard input. `Ctrl+Shift+J` navigates between waiting terminals in priority order.
  - Full-color UI cues across `noriba-gallery` and `noriba-gui`: soft fills and left accent bars on `TerminalListItem`, 2px border rings on `PreviewCard`, tone badges and status labels on `MainTerminalContainer`, and priority indicators on `ProjectRail`.
  - OS notifications: background waiting terminals trigger native OS notifications with detailed agent message text (`msg=`), masked to `Waiting for input` when `os_notifications_hide_body` is enabled.
- Gate 2: whole-branch review (`39a108ec-0ff1-4cc5-8141-c451b058a708`); zero blocking issues.
- Gate 1: recorded on `ce980f0d`: macOS (record `dbc46be3`, asked through `noriba-cli msg`; 11/11 gates, 365 items, 3,490 passed / 0 failed / 5 ignored) and Windows (record `e006448c`; 11/11 gates, 279 items, 3,561 passed / 0 failed / 10 ignored). `qa merge v0.5.21` / `qa status v0.5.21`: 0 automated problems. Completed 2026-10-25.

## v0.5.22 AI agent profiles and auto-detection (issue #119) (2026-10-26)

- Zero-config "Agent (Shell)" launch profiles (`docs/superpowers/specs/2026-10-26-ai-agent-profiles-design.md`, plan `docs/superpowers/plans/2026-10-26-ai-agent-profiles.md`, branch `feat/agent-profiles`).
  - `noriba-config::Profile` (id, name, shell, optional `command` = one command line) in `SettingsState.profiles`; `PersistedTerminalSpec.profile_id` / `command`.
  - `noriba-gui::detect`: probe-seamed detection (`DetectionProbe` + `MockDetectionProbe`) of PowerShell 7 / 5 and each WSL distro on Windows, the login shell on macOS, and `claude` / `agy` / `codex` on the host and inside each distro. Agent profiles first (Claude Code, Antigravity CLI, Codex CLI × PS 7, WSL, PS 5, login shell), plain shells last; merge keeps user-edited profiles. Runs on a worker thread started by the production constructors only, wakes the UI through `WakeFn`, drained in the render frame.
  - Profile-driven picker: `1`..`9` / Enter / click launch a row, `R` re-detects, "Detecting available shells & agents..." while a scan runs; the open picker promotes to the list when the scan completes and re-declares its native window at the new size. With profiles the picker opens on every OS (one profile spawns at once); profiles whose shell this OS cannot run are not offered.
  - Launch: a plain-shell profile is the legacy `launch_spec` (UTF-8 console, `-NoExit`, shell integration hook, WSL distro); an agent profile is `agent_pty_spec` (PS: UTF-8 setup then the command without `-NoExit`; `wsl [--cd] [-d] -- cmd`; `$SHELL -l -c cmd`), so `exit_reap` closes the tab on exit 0 and keeps a dead tab otherwise. A restored agent terminal relaunches its command. `last_spawned_shell` is recorded for every profile launch.
  - Gallery: two "Profile Picker" showcase rows (list and Detecting state); pixel baselines re-blessed on both OSes.
  - Dogfooding fixes before review: picker clicks resolved against the legacy shell list; profile launches bypassed `launch_spec`; a picker opened during a scan never updated.
- Gate 2: whole-branch review (`docs/superpowers/reviews/2026-10-26-noriba-v0.5.22-agent-profiles-review.md`); zero blocking issues; six should-fix items fixed before `6268298f`; the first macOS Gate 1 then caught eight profile tests written for Windows shells (`d55cc33a`) and a pre-existing unix UNC regression from `87fde7c4` (#103) that `link_path_shape_ok` now refuses as written and before normalization (`5c071c79`, `55639caf`) (test apps ran the real `wsl.exe` probe, macOS never opened the picker, a Homebrew `pwsh` became a PowerShell profile, unused `Profile.args` dropped, probe timeout never killed the child, agent terminals restored as plain shells); nits deferred to a follow-up issue.
- Gate 1: recorded after `qa bless` for the new gallery rows: Windows (record `66f8684f` on `55639caf`; 11/11 gates, 291 items, 3,615 passed / 0 failed / 10 ignored) and macOS (record `dd7bd004` on `55639caf`, asked through `noriba-cli msg`; 11/11 gates, 376 items, 3,538 passed / 0 failed / 5 ignored; a first run on the same commit failed only MSG-018 / MSG-021 (`messaging_loopback` found no mDNS peer), which the Mac's Wi-Fi multicast makes flaky and this branch does not touch). `qa merge v0.5.22` / `qa status v0.5.22`: 0 automated problems. Completed 2026-10-26.

## v0.5.23 bundled ConPTY console host (issue #124) (2026-10-26)

Branch `feat/bundled-conpty`, spec `docs/superpowers/specs/2026-10-26-noriba-issue124-bundled-conpty-design.md`, plan
`docs/superpowers/plans/2026-10-26-noriba-issue124-bundled-conpty.md`.

- Background: on Windows, Claude Code never emitted OSC 7501 inside noriba (`programStatus=no`, `probe: no reply to
  OSC 7501 ; ?` in its debug log), so the v0.5.21 badges and `msg=` text never appeared and noriba fell back to the
  v0.4.23 title detection (✋ only). noriba's probe reply (`vt/osc.rs`) was correct.
- Cause (measured 2026-10-26 with a `noriba-pty` spike on Node, PowerShell `ENABLE_VIRTUAL_TERMINAL_INPUT` and WSL
  clients): the inbox console host (`conhost.exe` behind kernel32's `CreatePseudoConsole`) drops every
  terminal-to-client OSC in its input state machine (`InputStateMachineEngine::ActionOscDispatch` returns `false`,
  still so on microsoft/terminal main); DCS and CSI pass, DA1 is answered by conhost itself. Claude Code has no way
  to skip the probe (anthropics/claude-code#103022). macOS (openpty) was never affected.
- Design: `crates/noriba-pty/conpty/` vendors Windows Terminal's `conpty.dll` + `OpenConsole.exe` (NuGet
  `Microsoft.Windows.Console.ConPTY` 1.25.260930003, MIT, hashes in `conpty/README.md`; x64 measured, arm64 vendored
  untested since no arm64 Windows target is installed). `noriba_pty::conpty` embeds them with `include_bytes!`,
  `write_files` writes them once (equal bytes are left alone, a damaged file is replaced, concurrent writers agree),
  `load` pre-loads `conpty.dll` by full path once per process (a later `load` reports `AlreadyLoaded`), so
  `portable-pty`'s `LoadLibraryW("conpty.dll")` resolves to the bundled host without any change to portable-pty;
  `conpty.dll` starts the `OpenConsole.exe` next to itself. Windows `App::new` installs into
  `%LOCALAPPDATA%\noriba\conpty\<version>\` before the first session and logs `ConPTY: bundled console host` (or a
  warning and the inbox host on failure). Tests and examples install into `%TEMP%\noriba-conpty-tests\<version>\`
  through the `#[doc(hidden)]` seam `ensure_for_tests`, so every real-ConPTY test (`conpty_*`,
  `shell_integration_windows`) runs on the product's host; `conpty_sideload` proves the OSC 7501 round trip and fails
  on the inbox host or with `OpenConsole.exe` missing (both measured).
- Behaviour differences of the bundled host, all measured: it sends `CSI c` (DA1), `CSI ? 1004 h`, `CSI ? 9001 h` at
  startup (noriba now answers DA1 with `CSI ? 62 ; 22 c`, VT-021); it passes client output through (no initial
  clear, no injected `OSC 0;<exe>` title, no rewrite of trailing coloured spaces into EL, so VT-018 now proves
  pass-through plus BCE); after win32-input-mode Unicode input it keeps raw ESC tails intact, but turns an Alt key
  event with VK 0 / VK_PACKET into bare text (TerminalInput's synthesized path), so the Alt+introducer events of
  `split_pending_tail` now carry VK 0xFF, which both hosts render as `ESC <char>` (VT-016 stays green).
- QA: VT-019 / VT-020 / VT-021 / VT-022 / START-012 (auto), ATTN-012 (manual: Claude Code shows the OSC 7501
  badges on Windows), VT-018 and SHELL-015 retitled. README (en / ja) names the embedded host, its MIT license and
  the `NORIBA_INBOX_CONPTY=1` escape hatch.
- Gate 2: whole-branch review (`docs/superpowers/reviews/2026-10-26-noriba-v0.5.23-bundled-conpty-review.md`); zero
  critical, three important items fixed in one pass: `load` refuses a directory without `OpenConsole.exe` and
  `active_host()` reports `HostMissing` instead of claiming `Bundled` (the DLL silently starts conhost without the
  exe; VT-022), `NORIBA_INBOX_CONPTY=1` skips the bundled host for machines that refuse to run `OpenConsole.exe`
  (START-012, spec G3 / non-goal amended, the restore spawn-failure log names the console host), and the invariant +
  test seam are recorded in `.agents/rules/`. Seven minors deferred (ledger).
- Gate 1: Windows (record `fdfa8e44` on `3bab4744`; 11/11 gates, 296 items, 3,624 passed / 0 failed / 10 ignored; a
  first record `ef86e930` predates the Gate 2 fixes, and a run on `d48b26b4` had one broken link, START-012 naming
  `cli::tests` instead of `cli::v0_4_6_tests`, fixed in `3bab4744`) and macOS (record `21977efb` on `fdfa8e44`, asked
  through `noriba-cli msg`; 11/11 gates, 378 items, 3,541 passed / 0 failed / 5 ignored). `qa merge v0.5.23` /
  `qa status v0.5.23`: 0 automated problems. Completed 2026-10-26.

## v0.5.24 remove the AI agent profiles (issue #127) (2026-10-27)

Branch `feat/remove-agent-profiles`, spec `docs/superpowers/specs/2026-10-27-noriba-issue127-remove-agent-profiles-design.md`,
plan `docs/superpowers/plans/2026-10-27-noriba-issue127-remove-agent-profiles.md`.

- Why: dogfooding the v0.5.22 profile picker (#119, PR #120) showed that an agent profile starts in noriba's own cwd,
  usually the home directory (#126); coding agents draw their trust boundary at the current directory, so `.ssh`,
  `.aws` and every other checkout landed inside it. Fixing that properly needs a directory step on every launch,
  because the directory is a property of each launch, not of a project or a profile: one noriba project (e.g.
  Remap) spans several components in different directories, each with its own Claude Code, so a project root does
  not fit and a cwd on the profile would multiply profiles. At that point "open a plain shell, `cd`, type `claude`"
  is simpler than the picker, so the feature was removed rather than fixed.
- How: `git revert -m 1 8b8d0f2f` (the PR #120 merge) as one commit, with the six conflicts (CLAUDE.md, Cargo.lock,
  the three crate Cargo.toml, history.md) resolved to the v0.5.23 side, and these files restored from v0.5.23 because
  they are not profile work: `crates/noriba-viewer/src/link.rs` (the #103 UNC fixes `5c071c79` / `55639caf` only
  existed on the PR #120 branch), `docs/qa/results/v0.5.22-*.json`, and the v0.5.22 spec / plan / review, which
  stay as history with a withdrawal note at the top.
- Kept: the OSC 7501 status badges (v0.5.21, #112), the bundled ConPTY console host (v0.5.23, #124), and cwd
  tracking / restore from v0.5.21: a tab that was in `frontend/` restores as a plain shell in `frontend/`, which
  is the behaviour the user asked for. On macOS `+` / `⌘T` (Ctrl+Shift+T on Windows) spawns the login shell
  directly again (opening the picker on every OS was a v0.5.22 change).
- Compatibility: `settings.toml` and `workspace.toml` written by v0.5.22 / v0.5.23 still load; `profiles`,
  `profile_id` and `command` are unknown keys and are ignored (no `deny_unknown_fields` anywhere), pinned by
  `workspace::tests::v0_5_22_profile_terminal_loads_as_a_plain_shell_keeping_name_and_cwd` and
  `settings::tests::v0_5_22_profiles_table_is_ignored`. No migration. A terminal that was an agent-profile tab
  restores as a plain shell keeping its name; it has no recorded cwd (`agent_pty_spec` installed no OSC 7 hook), so
  that one tab opens in noriba's cwd once.
- QA: `docs/qa/agent-profiles.toml` deleted rather than retired (`retired = "<release>"` has never been used, and
  retiring would leave ~20 `tests` refs pointing at deleted test files); the AGP ids remain in the v0.5.22 result
  records. The gallery loses its two Profile Picker showcase rows, so the pixel baselines are re-blessed
  (`cargo xtask qa bless`) on each OS before its Gate 1 record.
- Issues: #121, #122, #123 and #126 closed as not planned; #119 stays done (it shipped). The image viewer (#47)
  moves from v0.5.24 to v0.5.25.
- Gate 2: whole-branch review (`docs/superpowers/reviews/2026-10-27-noriba-v0.5.24-remove-agent-profiles-review.md`),
  run after the Windows Gate 1 and before the macOS one so a code fix would not have invalidated both records; zero
  critical, zero important, three minors (two history wordings fixed in the review commit, one test-fixture nit
  deferred: `v0_5_22_profiles_table_is_ignored` pins unknown-key tolerance, not that neighbouring values survive).
- Gate 1: Windows (record `6e76622f` on `0141b587`, re-recorded on the final commit after the Gate 2 docs commit so
  the two records differ only inside `docs/qa/results/`; 11/11 gates, 284 items, 3,574 passed / 0 failed / 10
  ignored) and macOS (record `1dd2d750` on `6e76622f`, asked through `noriba-cli msg`; baselines re-blessed for the
  four modals scenes that lost the Profile Picker; 11/11 gates, 367 items, 3,497 passed / 0 failed / 5 ignored).
  `qa merge v0.5.24` / `qa status v0.5.24`: 0 automated problems. Completed 2026-10-27.

## v0.5.25 remote wait kinds and OSC 7501 msg= notifications (issue #129) (2026-10-27)

Branch `feat/remote-wait-kind`, spec `docs/superpowers/specs/2026-10-27-noriba-issue129-remote-wait-kind-design.md`,
plan `docs/superpowers/plans/2026-10-27-noriba-issue129-remote-wait-kind.md`.

- Background: a remote terminal that waited showed one plain hand on the viewer whatever the agent was waiting
  for, although the publisher already knew the OSC 7501 kind (question, sign-in, done, error). Separately, the
  `msg=` text of an OSC 7501 status never reached the OS notification: v0.5.21 parsed it but left it unwired
  (spec v0.5.21 D7), so the notification said `Waiting for input` unless the agent also sent OSC 9 / 777 / 99. The
  v0.5.21 section is not rewritten; that wiring is implemented here.
- Wire: new `MirrorFrame::TerminalsV2 { all, kinds }` as the last variant (tag 8) carries the wait kinds of the
  listed waits (`--no-screen` terminals included, legacy waits absent). The publisher stores the subscriber's
  capability from `Hello.app_version` (`supports_wait_kind`, >= 0.5.25, sharing one version comparison with
  `supports_input`) and writes `TerminalsV2` only to such a subscriber and plain `Terminals` to every other, in the
  live path and in the replay to a new subscriber, so an old viewer never receives an unknown variant. The bytes of
  `Terminals` and `Wait` are unchanged (MSG-038 pins this); `MIRROR_VERSION` stays 1.
- Publisher: `wire_wait_kind` answers only for an OSC 7501 wait. `Wait.text` is the latest `last_wait_text`
  (share_screen terminals only), not a snapshot. A kind or text change inside one wait epoch republishes with the
  same epoch, so the viewer updates in place.
- Viewer: `apply_terminals` keys a remote wait by its epoch. A new epoch sets since, kind and text. The same epoch
  with a changed kind or text replaces the kind in place (since is kept) and pushes a changed text once. The same
  everything does nothing, and `None` clears. An old publisher's wait stays a plain hand. A remote done / error
  badge is not acknowledged locally.
- Notifications: the planner keys a wait by `(since, kind)`, so a kind change inside one wait posts again. The body
  falls back to the kind's words (`Waiting for input`, `Question`, `Sign-in required`, `Turn complete`, `Error`) and
  Hide Message shows only that fallback. `observe_attention` turns the frame's last OSC 7501 event, when it is
  Blocked / Done / Error with `message`, into the session's notification text (title from `title=`, body from
  `msg=`), over an OSC 9 / 777 / 99 text of the same frame; an earlier event's message is never used (Gate 2 fix). A kind change inside one wait flashes the taskbar and, with no new text that frame,
  drops the previous text.
- QA: MSG-025 / 026 / 027 / 030 updated, MSG-038 added (wire), OSNOTIFY-002 / 003 updated and OSNOTIFY-013 added,
  ATTN-012 and MSG-031 (manual) extended; an end-to-end test proves a remote Done reaches the viewer's badge,
  header and a second notification carrying the agent's text (`crates/noriba-gui/tests/remote_view_e2e.rs`).
- Gate 2: whole-branch review (`docs/superpowers/reviews/2026-10-27-noriba-v0.5.25-remote-wait-kind-review.md`);
  zero critical; one important (the D11 text drop had no wire-side test) and one minor (several OSC 7501 events in
  one frame kept an earlier event's `msg=`) fixed in `2900c5a2` with two comment fixes and two new tests
  (`a_kind_change_without_a_new_text_publishes_no_text`, `osc_7501_only_the_last_event_of_a_frame_names_the_text`);
  the remaining minors are deferred (ledger).
- Gate 1: recorded on `7649781d` (the Gate 2 docs commit): Windows (record `32db30bd`; 11/11 gates, 286 items,
  3,604 passed / 0 failed / 10 ignored) and macOS (record `542e580e`, asked through `noriba-cli msg`; 11/11 gates,
  369 items, 3,527 passed / 0 failed / 5 ignored; no bless needed). `qa merge v0.5.25` / `qa status v0.5.25`:
  0 automated problems. Completed 2026-10-27.

## v0.5.26 image files in the viewer (issue #47) (2026-10-27)

Branch `feat/image-viewer`, spec `docs/superpowers/specs/2026-10-26-noriba-issue47-image-viewer-design.md`,
plan `docs/superpowers/plans/2026-10-26-noriba-issue47-image-viewer.md`.

- Background: the viewer opened Markdown, PDF and source files but refused an image
  (`not a viewable file (images are not supported yet)`), and a clicked image path asked to open an external
  app. Claude's diagrams (PNG / SVG) are now read next to the conversation. The branch was rebased onto v0.5.25
  and numbered v0.5.26.
- Kind: `DocumentKind::Image` for the six extensions that already served as Markdown images (`png jpg jpeg gif webp
  svg`, any letter case); it has no lines or pages and a label (`PNG`, `SVG`, ...). `DocContent::Image` keeps the
  bytes with their MIME and a digest, so equality is by digest and the same bytes are never pushed twice. The Rust
  side never decodes an image (no image crate): the page reports `naturalWidth` / `naturalHeight`.
- Page: new classic script `image-view.js` shows `<img src="image/<version>">` on white paper (like a PDF page, so
  a transparent PNG reads in a dark theme). Fit is the whole image in the pane; a raster is never upscaled past 1,
  an SVG's fit is capped at the maximum zoom. Zoom is 0.25x to 5x, shared with the PDF (Ctrl / Cmd + wheel around
  the pointer, `+` / `-` / `0`, pinch on macOS); a left drag pans. The bytes are served by version
  (`image/<version>`, like a PDF), not through the document-asset path. `PageSync` pushes an image with a start view
  on a switch and `null` on a reload, and `release()` empties a hidden image page once (D17).
- Two fixes found while the page was reviewed: `flex:none` and `margin:0 auto` replace flex shrink and centring (a
  zoomed image was clipped, and the left of an over-wide image could not be scrolled to), and the decode notice in
  the body hides the duplicate in `#status`.
- IPC / CLI: `view open x.png:12`, `goto` and `find` answer `an image has no lines or pages to address`; `outline`
  answers `no outline (image)`; `view status` prints `<path> (PNG 1200×800, 75%)`, `(PNG 1200×800, fit)`,
  `(PNG; not shown yet)` or `(PNG; cannot be decoded)`. The header shows the label and the zoom in place of the mode
  segments.
- Links: a clicked image path opens in the viewer without asking (a line is dropped), and a Markdown link to an
  image opens the image. A folder and a `.docx` still ask. `.svg` is an image now, not text.
- Not saved: the zoom and position are not written to `workspace.toml` (D16); an image opens fitted after a restart,
  and a terminal switch restores them from memory.
- Docs: `skills/noriba-viewer/SKILL.md` (synced to `~/.dotfiles/claude/skills/`), the English and Japanese viewer
  guides, spec §3.1 / §3.2 rewritten to the shipped behaviour.
- QA: VIEW-066 (pure and OS-common tests), VIEW-067 (WebView2 `viewer_image_windows` 8 tests, WKWebView
  `macos_events::viewer_image` 8 tests) and VIEW-068 (manual: pinch, drag-pan, pointer-anchored wheel zoom,
  transparent PNG in a dark theme, fit after a restart) added; VIEW-052 / 053, LINK-003 / 007 / 012 updated. The
  gallery row is covered by the existing pixel gates (VIEW-019), not a per-item scene. Pixel baselines live under
  the OS app-data dir (`%LOCALAPPDATA%\noriba-qa\baselines\windows`,
  `~/Library/Application Support/noriba-qa/baselines/macos`) and `qa bless` runs after the commit.
- Gate 2: whole-branch review (`docs/superpowers/reviews/2026-10-27-noriba-v0.5.26-image-viewer-review.md`);
  Ready to merge; zero critical, zero important, seven minors (one fixed in the guides, three proposed as
  follow-up issues, three accepted as spec-documented limitations).
- Gate 1: recorded on `ef6c6eff`: Windows (record `c7f2ac8d`; 11/11 gates, 288 items pass / 0 fail / 0 broken /
  0 skipped, 3,628 passed / 0 failed / 10 ignored) and macOS (record `d5a5e9b2`; 11/11 gates, 371 items pass /
  0 fail / 0 broken / 0 skipped, 3,551 passed / 0 failed / 5 ignored). One earlier macOS run (record `2de646d5`)
  failed only on the pre-existing flaky `messaging_loopback` mDNS discovery test, which also fails on main and
  gets a follow-up issue. `qa merge v0.5.26` / `qa status v0.5.26`: 0 automated problems. Completed 2026-10-27.

## v0.5.27 sidebar motion (issue #140) (2026-10-28)

Branch `feat/sidebar-motion`, spec `docs/superpowers/specs/2026-10-28-noriba-issue140-sidebar-motion-design.md`,
plan `docs/superpowers/plans/2026-10-28-noriba-issue140-sidebar-motion.md`.

- Background: the sidebar was too quiet. A running terminal showed a still hourglass, and a question or a finished
  task showed one static badge, so the row that needs a look did not draw the eye. The badges and tiles now move
  while an agent works and until the wait is seen.
- D3 / D4 (the look): a running row draws a thin teal ring (the v0.4.6 `Spinner` primitive, back) that turns once a
  second in place of the hourglass, and the tile's running dot breathes (1.35x, 1.4 s). A waiting row rings its
  attention badge with a ripple (7 px at rest, fading as it grows), and the project tile rings its indicator with a
  rounded ripple that grows 3 px at most so it stays inside the rail.
- D6 (when a wait appeals): a wait ripples until it is seen. A wait on the active terminal is quiet only while noriba
  holds the focus (`WindowState::focused`, which already covers noriba's own modals); with another app in front the
  active terminal ripples too. ELSEWHERE and remote rows always ripple. The ring and the breathe ignore focus.
- D8 / D9 (the driver): `DeadlineKind::SidebarMotion` asks for a full frame every 100 ms while a row or tile moves
  and is disarmed the frame nothing moves; in the background on battery it runs at 250 ms (the spinner tick's own
  rule). The phase is a pure function of `AnimationState::motion_origin`, never a thread or an `invalidate` in
  `render`. While the deadline is armed the v0.4.6 spinner invalidate is skipped.
- D10 (the switch): `[sidebar] motion = true` in `settings.toml`; `false` restores the v0.5.26 sidebar exactly. No
  settings modal control.
- Changes: `noriba-config` the `[sidebar]` section; `noriba-gallery` new `status_motion` (phase, geometry, spin and
  ripple drawing), `ProjectRail` / `TerminalListItem` take an optional motion; `noriba-gui` the motion clock in
  `AnimationState`, `appeal` flags from `app/badges.rs`, the deadline in `app/sidebar.rs` and
  `app/frame_deadlines.rs`, `WindowState::motion_frame_interval_ms`, and the sidebar draw path.
- Builder-check corrections: the macOS 66 ms spinner invalidate is gated while the motion deadline is armed (it
  doubled the frames); the tile ripple grows 3 px instead of 7 so it stays inside the rail; `WindowState::focused`
  is already the app-level focus, so no new predicate was added.
- Task-review fixes: `RIPPLE_PERIOD` 1.6 s to 1.4 s to match the spec; `SettingsState` literals in two tests gained
  the new field; a displaced doc comment went back to its function. The pixel render then showed that a full-turn
  `stroke_arc` (start == end) draws nothing on Direct2D, so the ripple circle strokes a full-radius rounded rect.
  During Gate 1 the macOS pixel check showed the tiles never breathed or rippled in the app: `Sidebar::with_rail`
  rebuilt the rail without its `motion` (the gallery tests drew `ProjectRail` directly). It now carries it, pinned
  by `with_rail_keeps_the_motion_so_the_tiles_animate`, and `sidebar-expanded` shows the waiting tile's ripple.
- QA: SIDEBAR-021 to SIDEBAR-025 (auto) and SIDEBAR-026 (manual, real Claude Code); SIDEBAR-011 now names the running
  row and the ripples in `sidebar-expanded`, which is rendered with the motion clock pinned at phase 0.
- Known limitation (Gate 2 review): "running" is the shell's OSC 133 C to D span, so a long non-agent command such as `vim`, `ssh`, a REPL, `npm run dev` or `tail -f` keeps the ring spinning and, on Windows, repaints the whole window at 10 fps for as long as it runs (about 4 % of a core, 4.17 ms per frame). The trigger stays equal to the old hourglass (D7) and `[sidebar] motion = false` switches it off; a follow-up Issue will pick between spinning only for OSC 7501 Working, stopping after N minutes, or using the deferred interval whenever unfocused.
- Gate 2: whole-branch review (`docs/superpowers/reviews/2026-10-28-noriba-v0.5.27-sidebar-motion-review.md`);
  Ready to merge after one fix wave; zero critical, one important (the long-running command cost, documented as a
  known limitation with a follow-up issue), six minors (five fixed in `4a25be22` / `4eedca9b`, one kept).
- Gate 1: recorded on `a236acc2`: Windows (record `d1d74225`; 11/11 gates, 293 items pass / 0 fail / 0 broken /
  0 skipped, 3,663 passed / 0 failed / 10 ignored) and macOS (record `fb5fb023`, asked through `noriba-cli msg`;
  11/11 gates, 376 items pass / 0 fail / 0 broken / 0 skipped, 3,586 passed / 0 failed / 5 ignored; macOS
  baselines blessed on `a236acc2`, only `sidebar-expanded` changed, the tile ripple visible in Metal). An earlier
  Windows run was stopped because the macOS pixel check found the `with_rail` defect first. `qa merge v0.5.27` /
  `qa status v0.5.27`: 0 automated problems. Completed 2026-10-28.

## v0.5.28 tray / menu bar status and agent vs process (issue #144) (2026-10-28)

Branch `feat/tray-status`, spec `docs/superpowers/specs/2026-10-28-noriba-issue144-tray-status-design.md`,
plan `docs/superpowers/plans/2026-10-28-noriba-issue144-tray-status.md`, spike
`docs/superpowers/spikes/2026-10-28-tray-status-spike.md`.

- Background: with noriba on another virtual desktop or Space, nothing told you that an agent was waiting for you,
  and v0.5.27 made every long-running command (a dev server, `vim`, `ssh`) look like agent work in the sidebar.
- Agent vs process: `SessionStatus::Running` now carries `RunBy` (`Agent` from OSC 7501, `Process` from a plain
  OSC 133 command; an agent's Idle report wins over a shell command), and `WireStatus::AgentWorking` is appended as
  the last wire variant (`MIRROR_VERSION` stays 1). Only an agent spins the ring, breathes the tile dot and arms the
  motion deadline; a process is a static gear badge and a grey tile dot. Every other reader of `Running` keeps its
  meaning. This settles the known limitation recorded under v0.5.27.
- Tray / menu bar: an always-on notification-area icon (Windows) and menu bar item (macOS) show calm, working or needs-you
  with a tooltip: the Windows icon shows a big blue (working) / red-orange (needs you) dot without a number (the
  count is in the tooltip and popup), the macOS item shows the `●` / `● n` title. A click opens a popup drawn with the gallery
  `StatusPopup` widget: Needs you (every wait of every project and remote, oldest first), Agent working, Other
  (failed, dead, bell, stale, then processes), `All quiet` when empty. Up / Down / Enter, Esc, click outside and a
  second icon click work; a row activates its terminal through `App::activate_from_outside`.
- Design points: the item is built and pushed in Phase A so it stays current while the main window is hidden, and
  only when the view changes; the popup is unowned and never counts as noriba focus; the Windows tray GUID is
  derived from the exe path (one icon per path, stale registration cleared on a failed add, GUID-less fallback);
  test windows never touch the shell. macOS draws the panel through a second Metal surface sharing App's fonts.
- Changes: `noriba-gui` new `status_item` (summary, icon, menu_bar), `app/status_item.rs`, `state/run_kind.rs`,
  `platform/windows/{status_item,status_popup,status_icon}.rs`, `platform/macos/{status_item,status_popup,
  status_popup_view}.rs`; `noriba-gallery` `widgets/status_popup.rs`, `BadgeKind::Process`, the grey rail dot;
  `noriba-messaging` `WireStatus::AgentWorking`.
- QA: STATUS-001 to STATUS-019 (new `docs/qa/status-item.toml`; 013 and the macOS rows run through
  `macos_events`; 014 to 018 manual), SIDEBAR-027 to SIDEBAR-029, MSG-039; SIDEBAR-013 now names the renamed remote
  running test.
- Follow-up candidates: (a) an OSC 7501 and an OSC 133 report arriving in the same batch can classify an agent as a
  Process for one turn (pre-existing ordering, accepted in Ruling 5); (b) on an iconic (minimized) Windows window the
  Phase A gap that the tray age deadline now covers also applies to the `PageRequest` / Mirror deadlines (pre-existing).
- Gate 2: per-task spec + quality reviews (subagent-driven), then a whole-branch review (no Critical; 2 Important —
  a CoreText font leak from the popup's bold title and a stale remote agent keeping the tray "working" — plus docs and
  minors, all fixed in one wave and re-reviewed clean). Hand checks by the maintainer passed on both OSes: macOS
  through `noriba-cli msg` (menu bar states, panel open / close, Enter across Spaces, a plain process stays calm, quit
  removes it) and Windows on this machine. The first Windows hand check found the tray's small dots and 3×5 digits
  unnoticeable and unreadable; after comparing four real-size mockups the tray icon became a big dot without a number
  (spec D20), and the second Windows hand check passed.
- Gate 1 (re-recorded after the dot-only tray icon): Windows (record `193cd31b`; 11/11 gates, 308 items, 3,755 passed /
  0 failed / 10 ignored; the gallery `widgets-t1..t6` pages that the popup showcase shifted were blessed before the
  first record `951daf2f`) and macOS (record `39e9b007`, asked through `noriba-cli msg`; 11/11 gates, 389 items, 3,664
  passed / 0 failed / 5 ignored; a first run on the same commit failed only MSG-018 / MSG-021 / QAT-003 through the
  known `messaging_loopback` mDNS flake, #132). `qa merge v0.5.28` / `qa status v0.5.28`: 0 automated problems.
  Completed 2026-10-28.

## v0.5.29 ambient tick (issue #148) (2026-10-29)

Branch `feat/ambient-tick`, spec `docs/superpowers/specs/2026-10-29-noriba-issue148-ambient-tick-design.md`,
plan `docs/superpowers/plans/2026-10-29-noriba-issue148-ambient-tick.md`, measurements
`docs/superpowers/spikes/2026-10-29-windows-power-frames.md` ("#148 のあと").

- Background: with several agents working, every background output chunk, attention change and bell badge woke the
  window and drew a full frame (7 to 15 ms each), so in the bench the process sat at 32 to 42 % of a core even when
  the active terminal was idle.
- Ambient tick: a frame asked for only by a wake, with nothing fed to the active terminal and no deadline due, is
  deferred (`FrameKind::SkippedAmbient`, counted in the `NORIBA_FRAME_STATS=1` log) and always arms
  `DeadlineKind::AmbientOutput`. `PreviewRefresh`, `SidebarMotion` and `AmbientOutput` share one grid
  (`FrameDeadlines::snap_ambient`, `AMBIENT_SNAP_SLACK` 20 ms), so they land in one frame. Active output, an echo, a
  newly active terminal, an active attention change or bell, every explicit request and any due deadline still draw at
  once. Background backlog, background attention changes and background unread-bell badges wait for the tick.
- Frame cause: `FrameCause { wake, explicit }` (`platform/frame_cause.rs`) via `Window::take_frame_cause` /
  `end_render`. Windows keeps the flags in an HWND-keyed registry (`platform/windows/frame_flags.rs`, removed on `WM_NCDESTROY`); `request_frame_after_render` posts
  `WM_NORIBA_WAKE` with WPARAM(1), which re-marks explicit; Windows `end_render` clears explicit because
  `ValidateRect` wipes an invalidate made inside render; macOS marks `resize_to_view` frames with
  `note_explicit_frame`. The decision logic lives in `app/ambient.rs` (`FedSummary`, `may_defer_frame`,
  `defer_ambient_frame`); `sync_remote_terminals` reports active vs background output.
- Final review fixes: a background backlog asks for a wake-only frame (`Window::request_wake_frame`, WPARAM
  `WAKE_WPARAM_DEFERRED_WAKE`, the wake marked on dispatch) instead of only arming the tick, so it keeps draining after
  a presented frame and while minimized; `AmbientOutput` armed at now snaps strictly after now
  (`snap_ambient_after`), so a deferred frame is no longer drawn at once when the wake lands just after a grid
  point; the macOS frame-cause methods moved to `platform/macos/frame_cause_window.rs`.
- Measurement (Windows, release, controlled A/B, A B A B, 120 s each): 5 PowerShell terminals in a bench-only
  config dir, 4 background fake agents and an active terminal full of text. CPU 37.1 % to 19.1 % (-49 %), render busy
  32.1 % to 15.7 % (-51 %), fps 24.3 to 10.8. Success criteria 1 (halve the cost) and 2 (ambient updates at about
  10 fps or less) are met. A first A/B was invalid: `dirs::config_dir()` ignores the `APPDATA` env var, so it ran on
  the user's real workspace and left bench commands in the PowerShell history (removed from a backup); the bench now
  uses a measurement-only config override and non-interactive shells.
- The real Claude Code run (S0 to S3: render busy 17 to 28 % against 31 to 43 %, process CPU not comparable) was
  inconclusive; the figures above come from the controlled A/B only.
- Known limits: the remote mirror's own deadlines are unchanged (#149: publish the shared screen without repainting
  the window); what remains is a full repaint at 10 fps (14 to 15 ms each in the bench), reducible only by cheaper frames (#70,
  partial frames).
- QA: RENDER-034 (both OSes) and RENDER-035 (Windows frame-cause bookkeeping).
- Gate 1: Windows `qa run --record v0.5.29` (gates 11/11, items 310 pass / 0 fail, tests 3794 passed / 0 failed /
  10 ignored, `94d31889`) and macOS (gates 11/11, items 390 pass / 0 fail, tests 3698 passed / 0 failed / 5 ignored,
  `9460c897`, run on the Mac through `msg`); `qa merge` / `qa status v0.5.29`: 0 automated problems.
- Gate 2: per-task reviews (spec + quality) on every task, then a whole-branch review that found a background backlog
  stall (Windows), an ambient deadline armed in the past and `macos/window.rs` over 1,000 lines; all fixed and
  re-reviewed clean.

## v0.5.30 hide the preview carousel (issue #139) (2026-10-30)

Branch `feat/hide-previews`, spec `docs/superpowers/specs/2026-10-29-noriba-issue139-hide-previews-design.md`.

- Why: the preview carousel always takes 140 px of the main area; with one agent in front the previews are noise and
  the terminal and the viewer could use the height.
- Per project: `Project.previews_hidden: Option<HiddenRows>` keeps the set of terminal rows (local, then remote) at the
  time of the hide. The carousel shows when the project has two or more rows and the hide does not match the current
  set; a project with one row never shows it and has no button. Any change in the set (a terminal added, closed or
  swapped, a remote row appearing or going away) drops the hide, checked once before each widget tree build
  (`App::sync_previews_hidden`). A switch of the active terminal, a rename, a status change, a peer blip with the same
  terminals and the carousel scroll do not.
- Layout: `LayoutEngine::compute` injects the carousel height (140 or 0) every frame like the sidebar width, so the main
  terminal and the viewer card take the 140 px and the PTY is resized by the existing path; a hidden carousel has no
  widget node, so no card is drawn or hit.
- UI: a double-arrow button (up while shown, down while hidden) left of the close slot or the Type button in the main
  terminal header (`PreviewsButton` in `MainTerminalContainer`, `WidgetAction::TogglePreviews`),
  `Ctrl+Shift+P` / `Cmd+P` (`ShortcutAction::TogglePreviews`) and View > Toggle Previews (tag 14, enabled with two or
  more rows).
- Saved: `previews_hidden` per project in the workspace file (before the terminals table, absent means shown, schema
  version unchanged). On restore it is rebuilt over the local terminals, so a project with remote peers shows the
  carousel again once their rows arrive (accepted, spec section 7).
- Remote: while the carousel is hidden no remote screens are wanted from the project's peers (each peer keeps an empty
  Wants entry, the active remote terminal is still wanted), and toggling pushes the wants at once.
- Fix found in dogfooding: showing the carousel again shrank the terminal and hid a prompt on the top row (only the
  cursor stayed), because a viewport shrink always hid top rows while a grow had padded blank rows below. A shrink now
  first drops blank rows below the cursor, as conhost keeps the top (`Terminal::resize`, VT-023). This predates #139
  (a window grown and shrunk back did the same) but the toggle made it one click away.
- QA: KEY-018, MENU-015, PERSIST-006, VT-023, WIN-013 to WIN-016 (WIN-016 manual, `tput lines` and Claude Code), MSG-040 and
  MSG-041 (manual, a real Wi-Fi blip, `reason = "os-event"`). New pixel scene
  `main-previews-hidden`; every other scene gains only the up-arrow button (a 10 x 10 px change, checked against a copy
  of the v0.5.29 baseline before blessing on Windows).
- Known limits: background output still draws ambient frames while the carousel is hidden, and a hide is not kept
  across a restart for a project with remote peers (their rows arriving count as a change; see Saved).
- Gate 1: first recorded before the dogfooding fix (Windows `e586349e`, macOS `9d0c0429`; a first Windows run failed
  the link gate because SIDEBAR-003 still cited the renamed View menu test, fixed in `07cae3ca`; two macOS runs hit the
  known mDNS loopback flake #132, also seen on `main` 5/12, and were not recorded), then re-run on both OSes at
  `895acd3e` after it: Windows (gates 11/11, items 318 pass / 0 fail, tests 3845 passed / 0 failed / 10 ignored,
  `22a96762`) and macOS (gates 11/11, items 398 pass / 0 fail, tests 3748 passed / 0 failed / 5 ignored, `689126d3`,
  through `msg`); `qa merge` / `qa status v0.5.30`: 0 automated problems. Pixel baselines re-blessed on both OSes
  after checking that existing scenes only gained the header button; the fix changed no pixel scene.
- Gate 2: per-task reviews (spec + quality) on every task, then a whole-branch review that asked for a peer-blip test
  that builds frames during the blip, `window().invalidate()` in `toggle_previews`, a corrected limit in this entry,
  MSG-041 `os-event` and a viewer chord test; all fixed and re-reviewed clean.

## v0.5.31 latest remote screens and Seen (issues #154, #155) (2026-10-30)

Branch `feat/remote-fresh-and-seen`, spec `docs/superpowers/specs/2026-10-30-noriba-issue154-155-remote-fresh-and-seen-design.md`,
spike `docs/superpowers/spikes/2026-10-30-remote-preview-stale.md` (branch `spike/remote-preview-stale`).

- Why (#154): a remote preview sometimes kept an old screen. When a viewer started wanting a terminal again (another
  project and back, the previews hidden and shown, a reconnect), the publisher replayed the screen cached when that
  terminal was last wanted, and nothing woke its UI thread to publish a newer one; an idle terminal in an unfocused
  publisher window could stay stale for minutes. On Windows a minimized publisher also never ran the 100 ms throttle's
  held-back publish (`on_deadline` only invalidated, and a minimized window gets no `WM_PAINT`).
- Fix (#154): the mirror reader wakes the UI thread after a subscriber registers and after a `Wants` that adds a
  terminal; a due `Mirror` deadline on a hidden window runs Phase A through the wake path
  (`wake_hidden_for_phase_a_deadlines`, which also keeps the #144 tray age) and is disarmed until Phase A re-arms it.
  Drawing-only deadlines are left alone so #148's savings stay.
- Why (#155): activating a remote terminal left its Done ring in place; the only way to clear it was sending an Enter
  through the Type panel.
- Seen (#155): a remote terminal that becomes looked at sends `MirrorFrame::Seen { terminal, epoch }` (last variant,
  `supports_seen` >= 0.5.31, GUI only). The publisher takes it for a wanted terminal and applies it in Phase A
  (`sync_remote_seen`) through `acknowledge_wait` only while the epoch is current, so the local rules decide: Done /
  Error clear, Permission / Question / Auth stay. The viewer clears its own ring at once only for Done / Error and puts a
  cleared ring back if the same wait turns into a kind looking does not clear. A wait that starts while the remote
  terminal is in front stays, as locally.
- Housekeeping: `messaging/host.rs` and `messaging/mirror_watch.rs` were near 1,000 lines; the mirror-facing host
  methods moved to `host_mirror.rs` and the watcher tests to `mirror_watch_tests.rs`.
- QA: MSG-042 to MSG-045 (auto, MSG-043 Windows only), MSG-046 (manual, two machines, `reason = "os-event"`).
- Follow-ups (spike C and D): an old cached replay can overtake a newer screen, and a screen dropped on a full
  subscriber queue stays missing until the next output.
- Gate 2: a whole-branch review after the inline implementation found a `Seen` written before the `Wants` that makes it
  valid (the publisher dropped it whenever the activated terminal was not wanted yet, e.g. with the previews hidden),
  a minimized viewer waking every second because the remote header age shares the `Mirror` deadline, and a pending
  publish deadline never asked for behind a stale deadline of another kind while minimized; all fixed test-first.
  Deferred minors: a ring brought back inside one epoch is not announced again, one flooding subscriber can fill the
  shared `Seen` queue for a frame, `render.rs` (998 lines) and `messaging/mirror_publish.rs` (915) need a split next.
- Gate 1: Windows at `29a4e5e9` (gates 11/11, items 322 pass / 0 fail, tests 3872 passed / 0 failed / 10 ignored,
  `254729e2`) and macOS at `254729e2` through `msg` (gates 11/11, items 401 pass / 0 fail, tests 3772 passed / 0 failed /
  5 ignored, `f1ce7878`); a first macOS run at `29a4e5e9` failed one viewer surface test that is flaky under parallel lib
  tests on `main` too (#156) and was not recorded. `qa merge` / `qa status v0.5.31`: 0 automated problems.

## v0.5.32 unified status marks (issues #158, #92) (2026-10-30)

Branch `feat/unified-status-marks`, PR #159, spec `docs/superpowers/specs/2026-10-30-noriba-issue158-status-marks-design.md`,
plan `docs/superpowers/plans/2026-10-30-noriba-issue158-status-marks.md`.

- Why: the marks next to a terminal did not read as one design. Status was an OS color emoji no theme could recolor,
  "waiting" was drawn four ways (row bar + tint, card border, rail count disc, rail dot), motion differed per surface
  (spin, breathe, ripple, none) and was barely visible at 10 fps, the card's wait border hid which card was active, and
  the tray / menu bar counted Done and Error as "needs you" in hard-coded colors while the rail showed green / red dots.
- Vocabulary: status is one 8 px dot (`StatusDot`: Waiting amber, Done green, Error / Failed red, Running blue, Process
  grey) drawn through `draw_status_dot` on the row, card, header label, toast and popup (the rail draws its discs with
  the same colors and `bounced_dot_bounds`); every other mark is a monochrome glyph (`draw_mark`: Material Symbols plus
  the brand subset, now with the Linux logo). The emoji badge path, the spinner ring, breathe and ripple are gone, and
  the remote header shows the OS glyph (#92).
- Colors: `status_running` / `status_success` / `status_failed` are per theme, each >= 3 : 1 against `surface`,
  `surface_subtle`, `surface_secondary_subtle` and its own tint; colors drawn on the always-dark `terminal_header` use
  `*_on_header` (overrides where a theme needs them: Pro Light, `attention` on several Light themes, EightBit Light).
  `docs/guide/{en,ja}/themes` swatches list them, guarded by a drift test against `Palette::for_theme`.
- Motion: only an appealing Waiting / Done / Error mark bounces (2.4 s cycle, 650 ms hop, 7 px; 3.5 px on the rail so the
  first tile's count disc stays in the list clip). `DeadlineKind::Bounce` draws every 33 ms during the hop and nothing at
  rest; deferred background on battery keeps the 250 ms ambient grid; a running agent alone arms no motion.
- Header label: the dot leads the words ("Action Required — 12s"), a plain process uses the neutral tone, and the label
  advances on one ambient `DeadlineKind::StatusLabel` at its next visible change (second, then minute / hour / day),
  disarmed while hidden. This replaced the v0.4.6 66 ms in-render invalidate, which doubled macOS frames while an agent
  worked once Running stopped arming motion.
- Tray / menu bar: `TrayState` follows the rail (Waiting > Error > Done > Running), popup sections Waiting / Error /
  Done / Agent working / Other, colors from Sky Light / Sky Dark by OS appearance (Windows `SystemUsesLightTheme` and
  `ImmersiveColorSet`, macOS effective appearance and `AppleInterfaceThemeChangedNotification`).
- QA: `docs/qa/status-marks.toml` (MARKS-001 to MARKS-008) and a no-emoji guard over every status path; rows reworded
  across attention, sidebar, messaging, status-item, render and window.
- Gate 2: subagent-driven, a spec + quality review per task and a whole-branch review that found macOS frame doubling
  while an agent works (fixed with the whole-second label deadline) plus nine minors; a re-review then found the wait
  label's seconds freezing in an unfocused window and a stale label deadline across a minimize, both fixed. Accepted:
  a Done wait plus an unread failure shows green on the row and Error in the tray. Follow-up candidate: the "exit N in
  Ns" residual has no fade deadline (pre-existing).
- Gate 1: Windows at `1f70ada4` (gates 11/11, items 332 pass / 0 fail, tests 3926 passed / 0 failed / 10 ignored,
  `a23946a7`) and macOS at `a23946a7` through `msg` (gates 11/11, items 410 pass / 0 fail, tests 3822 passed / 0 failed /
  5 ignored, `6d04dd55`; macOS pixel baselines re-blessed at `3d0e49ad`). `qa merge` / `qa status v0.5.32`: 0 automated
  problems. Manual (owner): CPU while an agent works, the menu bar dot recoloring on a light / dark switch, the bounce,
  and the 24 themes' status colors in the gallery and the theme guide.


## v0.5.33 carousel clip keeps the leftmost card's border (issue #161) (2026-10-31)

Branch `fix/carousel-preview-clip`, PR #162 (merge `b99ea10e`, tagged `v0.5.33`). Recorded after the fact: the tag
was pushed without a version bump (the crates still read 0.5.32) or a history entry.

- Why: strokes are centered on the path, so the leftmost preview card (at `viewport_rect.x`) lost the outer half of its
  border (1 px of an active card's 2 px) and its left Level 1 shadow to the carousel clip.
- Fix: the carousel clip widens horizontally by `NAV_GAP_PX` (8 px) on both sides in the gallery widget and in
  `widget_tree/draw/preview.rs`, matching the vertical headroom; the 8 px gap keeps it off the chevrons.
- Tests: `carousel_draw_clip_expands_horizontally_by_nav_gap` (gallery) and
  `draw_preview_carousel_clip_expands_horizontally_by_nav_gap` (gui). No `qa run --record` was made for this tag.


## v0.5.34 Mermaid diagram rendering (issue #138) (2026-11-02)

Branch `feat/viewer-mermaid-138`, PR #166 (merge `e7f14d46`), spec
`docs/superpowers/specs/2026-11-02-noriba-mermaid-viewer-design.md`,
plan `docs/superpowers/plans/2026-11-02-noriba-mermaid-viewer.md`. Built and gated as v0.5.33, then renumbered to
v0.5.34 because the `v0.5.33` tag was already on #162 (crate versions, `introduced`, QA result files and this entry).

- Why: Markdown documents frequently contain architectural flowcharts, sequence diagrams, and class diagrams
  expressed in Mermaid (```mermaid) code blocks. Previously, noriba displayed them as raw code. Additionally,
  standalone diagram files (.mmd, .mermaid) lacked native preview capabilities.
- Inline Markdown rendering: fenced code blocks with language mermaid are rendered as responsive inline SVG
  elements that automatically scale down to fit container width.
- Standalone .mmd & .mermaid files: recognized as DocumentKind::Mermaid and rendered as vector graphics
  hosted within image-view.js. Supports full zoom (25% to 500%), pan dragging, and window fit, fully integrating
  with noriba's native image viewer capabilities.
- Graceful error handling: syntax errors do not blank out the document; an error banner is displayed alongside
  the original diagram source for easy debugging.
- Offline & Secure: bundles standalone mermaid.min.js (MIT license) within the embedded asset table. Strictly offline
  with zero external network requests, adhering to the sandbox CSP.
- Lazy-loaded performance: mermaid.min.js is dynamically injected only when a Mermaid block or .mmd file is
  encountered, preserving fast initial render times for regular Markdown and code documents.
- QA: docs/qa/viewer.toml gained item VIEW-069 covering file extension detection, embedded asset serving, and
  viewer document loading.
- Gate 1: Windows and macOS at `09c07553` (Windows tests 3932 passed / 0 failed / 10 ignored, macOS 3828 passed /
  0 failed / 5 ignored), recorded as `docs/qa/results/v0.5.34-{windows,macos}.json` (renamed from v0.5.33).


## v0.5.35 remote scrollback, join persistence and agy osc7501 (issues #174, #65, #114) (2026-11-05)

Merged via PR #170 (issue #114, merge `fc38d7d0`), PR #171 (issue #65, merge `8eaf90ab`), and PR #175 (issue #174, merge `9a48fb8e`). Specs and plans under `docs/superpowers/specs/` and `docs/superpowers/plans/`:
- Issue #174: `2026-11-05-noriba-remote-scrollback-design.md`, `2026-11-05-noriba-remote-scrollback.md`.
- Issue #65: `2026-11-04-noriba-issue65-persist-messaging-joins-design.md`, `2026-11-04-noriba-issue65-persist-messaging-joins.md`.
- Issue #114: `2026-11-04-noriba-issue114-agy-osc7501-env-design.md`, `2026-11-04-noriba-issue114-agy-osc7501-env.md`.

- Why (#174): Running AI coding agents in a remote terminal streams extensive command outputs, diffs, and tool logs that scroll past the viewport into history. Viewing machines had no way to inspect past terminal history because `InputKey` lacked scroll keys and the publisher only broadcast `live_rows()`.
- Remote scrollback (#174):
  - `InputKey` gained `PageUp`, `PageDown`, `ScrollUp`, and `ScrollDown` (12 wire variants total, capability-negotiated via `supports_scroll_input` >= 0.5.35).
  - Standalone `PageUp` / `PageDown` on an active remote session send PTY escape sequences (`\x1b[5~` / `\x1b[6~` for TUI agents like Claude Code).
  - `Shift+PageUp` / `Shift+PageDown` and mouse wheel scroll the publisher's session scrollback buffer (`session.scroll_by(...)`) without PTY injection (for streaming stdout agents like Antigravity CLI and standard shells).
  - Neither Page nor Scroll keys clear waiting marks (✋).
  - Mirror snapshot publisher transmits `visible_row(...)` with cursor hidden while scrolled back, smoothly returning to `live_rows()` and cursor when at the live tail.
  - Remote Input popover (`⌨ Type`) layout updated to two ergonomic rows: 8 base keys on row 1, `PgUp`, `PgDn`, `Scroll ▲`, `Scroll ▼` on row 2.
- Why (#65): LAN terminal messaging joins were held only in in-memory `MessagingHost`. Restarting noriba lost all joins, requiring manual `msg join` on every terminal after each launch.
- Persist messaging joins (#65):
  - `PersistedTerminalSpec` in `workspace.toml` gained optional `messaging: Option<PersistedMessagingJoin>` (`role`, `desc`, `auto_enter`, `raw`, `share_screen`).
  - Terminal spec state tracks joins on `IpcRequest::MsgJoin` and clears on `IpcRequest::MsgLeave`.
  - When noriba starts or restores a project, `install_messaging_host` automatically restores and rejoins all saved terminals.
- Why (#114): ConPTY bidirectional capability queries (`ESC ] 7501 ; ? BEL`) can experience timing races on Windows before terminal status handlers initialize. Antigravity CLI supports `AGY_CLI_OSC7501=on` for deterministic status reporting without probe timing dependencies.
- Antigravity CLI OSC 7501 environment (#114):
  - `apply_session_env` automatically injects `("AGY_CLI_OSC7501", "on")` into `PtySpec.env` across spawned, restored, first-run, and reconnect scenarios while preserving user overrides.
  - Forwards `AGY_CLI_OSC7501` to WSL sessions via `WSLENV`.
- QA:
  - `docs/qa/messaging.toml`: added `MSG-047` (remote scrollback, snapshots, popover keys, keyboard shortcuts, mouse wheel, and E2E), updated `MSG-003` and `MSG-010` (join persistence serde & host re-join).
  - `docs/qa/viewer.toml`: updated `VIEW-013` (AGY_CLI_OSC7501 default injection, preservation, and WSLENV forwarding).
- Gate 2: Whole-branch review documented under `docs/superpowers/reviews/2026-11-05-v0.5.35-review.md`. Zero blocking defects.
- Gate 1: Windows at `37e89488` (gates 11/11, items 334 pass / 0 fail, tests 3948 passed / 0 failed / 10 ignored) and macOS at `7ec0fc00` through `msg` (gates 11/11, items 412 pass / 0 fail, tests 3844 passed / 0 failed / 5 ignored; pixel baselines blessed), recorded as `docs/qa/results/v0.5.35-{windows,macos}.json`; `qa merge` / `qa status v0.5.35`: 0 automated problems.


## v0.5.36 CLI terminal open/close (issue #178) and Agent Standby Motion (issue #177) (2026-11-06)

Merged via PR #179 (issue #177) and PR #181 (issue #178).
Specs: `docs/superpowers/specs/2026-11-06-noriba-issue177-agent-standby-motion-design.md`, `docs/superpowers/specs/2026-11-06-noriba-issue178-terminal-open-close-design.md`.
Plans: `docs/superpowers/plans/2026-11-06-noriba-issue177-agent-standby-motion.md`, `docs/superpowers/plans/2026-11-06-noriba-issue178-terminal-open-close.md`.

- Agent Standby Motion (#177):
  - Added `AgentIdle` status mark dot and animation support for AI coding agent sessions awaiting user turn or on standby.
  - Always-bouncing motion for active/working states across project rail, preview cards, and sidebar list rows.
  - Extended wire mirroring protocol (`WireStatus::AgentIdle`) for LAN remote terminal monitoring.
- Terminal Lifecycle via CLI (#178):
  - `noriba-cli terminal open` (alias `term open`): creates a new terminal session in the caller's project, returning its 36-character UUID on stdout (`<UUID>\n`). Supports `--shell`, `--cwd`, `--close-on-exit`, and arbitrary commands via `-- <cmd>...`.
  - Command quoting preservation: safely passes commands and parameters across shell backends (PowerShell, WSL, macOS login shells) without loss of quotes or whitespace.
  - Synchronous messaging bus join: `--role <role>` registers the new session on the local messaging bus before the CLI command returns, preventing delivery race conditions.
  - `noriba-cli terminal close <id>` (alias `term close`): terminates the specified session (by full UUID or 8+ char prefix) and removes it from AppState. Local intra-machine boundary strictly enforced.
- Agent Skills:
  - Added `skills/noriba-terminal/SKILL.md` for AI coding agents to manage terminal tabs and auxiliary agents visibly.
  - Updated `skills/noriba-messaging/SKILL.md` to reference `terminal open --role` for missing helper roles.
- QA:
  - `docs/qa/session-lifecycle.toml`: added `SESS-008` (CLI terminal open and ID output), `SESS-009` (CLI terminal open with synchronous messaging role), and `SESS-010` (CLI terminal close and session termination).
- Gate 2: Whole-branch review documented under `docs/superpowers/reviews/2026-11-06-v0.5.36-review.md`. Zero blocking defects.
- Gate 1: Windows at `c3155f3a` (gates 11/11, items 337 pass / 0 fail, tests 3991 passed / 0 failed / 10 ignored) and macOS at `c3155f3a` through msg (gates 11/11, items 415 pass / 0 fail, tests 3887 passed / 0 failed / 5 ignored; pixel baselines blessed), recorded as `docs/qa/results/v0.5.36-{windows,macos}.json`; `qa merge` / `qa status v0.5.36`: 0 automated problems.


## v0.5.37 OS Light/Dark Appearance Auto-Following (issue #50) (2026-11-10)

Specs: `docs/superpowers/specs/2026-11-10-issue50-system-theme-mode-design.md`.
Plans: `docs/superpowers/plans/2026-11-10-issue50-system-theme-mode.md`.

- OS Light/Dark Appearance Auto-Following (System Theme Mode, #50):
  - `ThemeMode::System` added as the default theme mode in `noriba-config`. Resolves dynamically into `ConcreteThemeMode` (`Light` or `Dark`).
  - Fully event-driven OS appearance change detection: handles Windows `WM_SETTINGCHANGE` ("ImmersiveColorSet") and macOS `AppleInterfaceThemeChangedNotification` with zero background polling.
  - Terminal Settings modal (Appearance tab) updated with 3-way mode switch: `[☀ Light]`, `[☾ Dark]`, and `[💻 System]`. Arrow keys, Space, and Enter cycle through modes.
  - Real-time preview: `ThemeTiles` preview colors dynamically reflect the current resolved OS mode when `System` is selected.
  - Hermetic testing isolation: thread-local overrides and dedicated test-window defaults ensure tests pass deterministically without touching host user registries or AppKit state.
  - Pre-show chrome resolution: prevents title bar flashing by resolving concrete theme mode before window presentation on both Windows and macOS.
- Also shipped in v0.5.37 (recorded under Unreleased until v0.5.38):
  - SDD Model Selection & Privacy Boundary (#191):
    - Updated `noriba-subagent-driven-development` skill to enforce mandatory model selection, eliminating silent fallbacks to unconstrained heavyweight models (e.g. Claude Opus 5.5).
    - Added upfront Phase 0 privacy assessment to separate work-related confidential development from non-work/OSS development, prohibiting consumer tiers that train on user prompts (such as Google AI Pro with Antigravity CLI) on work tasks.
    - Documented role-based reasoning tierings (Worker: Sonnet/Flash/Sol with low effort; Reviewers: Opus/Argon/Astra with high effort) across Claude Code, Antigravity CLI, and OpenAI Codex CLI.
  - Links: expand `~/` in clicked paths (#107):
    - `resolve_link_path` in `noriba-viewer` now accepts `home: Option<&str>` and automatically expands leading `~/` and `~\` (and `~` alone) to the user's home directory.
    - Native sessions on Windows and macOS expand `~` using the app's cached home directory (`dirs::home_dir()`).
    - WSL sessions safely ignore `~` (`unknown → not a link`) when the Linux home directory is unknown, preventing erroneous resolution against the host Windows home.
    - Preserves all security invariants: lexical normalization, UNC shape restrictions, bidi and control character exclusion, and symlink validation.
  - Viewer: highlight Markdown syntax in the raw view (#173):
    - In `noriba-viewer`, Markdown source lines in the Raw view are now syntax-highlighted using `highlight.js`'s `markdown` grammar via `noribaCode.render`.
    - Unified `#raw` and `#code` CSS styles for consistent gutter alignment, line numbering (`span.l[data-line]`), padding, and token coloring across themes.
    - Preserves line selection, citation copying, goto/find navigation, and Preview/Raw scroll position.
  - Render: clip terminal grid to grid bounds to prevent glyph bleed (#180):
    - In `noriba-render`, `GridPainter::paint` now wraps all terminal grid painting operations inside an axis-aligned clip pinned to `grid_rect` (`ClipShape::Rect { bounds: grid_rect, antialiased: true }`).
    - Prevents full-width box-drawing characters (such as `─`, `│` in Japanese/CJK monospace fonts) and glyph advance overhangs at grid edges from bleeding into the container's 10px body padding or adjacent UI elements.
    - Retains natural intra-grid overhangs across adjacent cells for font kerning, ClearType, and italic styles.
    - Added Direct2D pixel readback regression test and registered `RENDER-038` in QA manifest.
  - SDD Pure Messaging Dispatch (#196):
    - Refactored `noriba-subagent-driven-development` skill so all subagent invocations follow a decoupled two-step procedure: `noriba-cli terminal open` launches the bare AI agent process (with model selection and permission flags only), and `noriba-cli msg send` delivers initial bootstrap prompts and review directives.
    - Eliminates CLI argument syntax discrepancies across AI CLI engines (e.g. `agy` rejecting positional prompts), command-line length boundaries, and shell quotation/escaping hazards.
    - Ensures 100% of inter-agent interactions flow through noriba's native P2P encrypted messaging bus under `--auto-enter`.
  - SDD Completion Contract & Human Integration Gate (#198):
    - Aligned `noriba-subagent-driven-development` with superpowers's canonical completion contract, establishing a structured three-phase lifecycle: Phase 1 (Per-Task Loops) -> Phase 2 (Final Whole-Branch Review) -> Phase 3 (Finish & Human Integration Gate).
    - Enforced strict Stopping Conditions and the Zero Autonomous Merge Invariant: controller agents are explicitly prohibited from running `gh pr merge` or autonomously merging pull requests into `main` without direct conversational human instruction.
    - Implemented environment-adaptive finish handling: delegates to `superpowers:finishing-a-development-branch` when available, and executes an embedded Native Finish Protocol presenting the 3 canonical choices (Merge locally / Push & PR / Keep branch) when superpowers is absent.
    - Added progress ledger protocol (`progress.md`) to record task completions and controller rulings, preventing costly re-execution loops after context compaction.
    - Added self-contained `prompts/whole-branch-reviewer-prompt.md` to conduct holistic branch diff reviews (`MERGE_BASE..HEAD`) with capable reasoning models.
- Gate 1: Windows at `84681520` (gates 11/11, items 340 pass / 0 fail, tests 4044 passed / 0 failed / 10 ignored; pixel baselines blessed) and macOS at `9343a99e` through msg (gates 11/11, items 417 pass / 0 fail, tests 3937 passed / 0 failed / 5 ignored; pixel baselines blessed), recorded as `docs/qa/results/v0.5.37-{windows,macos}.json`; `qa merge` / `qa status v0.5.37`: 0 automated problems.


## v0.5.38 in-app toasts replaced by OS notifications (issue #213), color schemes, reflow and CLI fixes (issues #207, #79, #81, #93, #210, #156, #201, #204) (2026-11-13)

Specs: `docs/superpowers/specs/2026-11-12-noriba-issue213-replace-toasts-design.md`, `docs/superpowers/specs/2026-11-11-noriba-issue207-terminal-color-schemes-design.md`, `docs/superpowers/specs/2026-11-10-noriba-reflow-coloured-row-split-design.md`, `docs/superpowers/specs/2026-11-11-noriba-reflow-erase-wrap-link-design.md`, `docs/superpowers/specs/2026-11-11-noriba-issue93-wsl-cwd-tilde-design.md`, `docs/superpowers/specs/2026-11-11-noriba-issue210-terminal-open-background-design.md`, `docs/superpowers/specs/2026-11-11-noriba-issue-156-macos-viewer-surface-flaky-tests-design.md`, `docs/superpowers/specs/2026-11-10-noriba-dev-lifecycle-skills-design.md`, `docs/superpowers/specs/2026-11-10-noriba-sdd-lifecycle-teardown-watchdog-design.md`.
Plans: the matching files under `docs/superpowers/plans/` (same dates and slugs).

- UI: replace in-app toasts with OS notifications and inline terminal state (#213):
  - Completely decommissioned the legacy in-app floating toast subsystem, toast widgets, and overlay layers across `noriba-gui`, `noriba-gallery`, and `noriba-render`.
  - Replaced long-running command completion toasts with native OS notifications (`os_notify`), posted when a completed terminal is in the background or switched away.
  - Replaced startup crash report toast with a native OS notification (`CRASH_REPORT_TID`), allowing users to click the notification to open the crash reports directory.
  - Replaced dead session crash toasts with inline `[ Reconnect ]` and `[ Close ]` header pill buttons in `MainTerminalContainer`, replacing the close slot to prevent duplicate controls.
  - Replaced link refusal notice toasts with a 4-second temporary red/Failed status notice in the main terminal header, clearing automatically via ambient timer tick.
  - Removed dead platform overlay primitives (macOS `OverlayView` / CAMetalLayer, Windows D2D/DirectComposition child visual machinery, and render backend transparent-clear APIs).
  - The dead header label (error dot + exit reason) now survives the session badge pass, and a shell that dies mid-command no longer stays `Running`: the reap settles its session (`Session::settle_dead`) and later OSC 133 / 7501 reports are dropped, so dead terminals show no running or agent-idle dot in the sidebar, cards, tiles or tray popup and arm no header label tick.
- Terminal: expanded color schemes and repaired contrast defects (#207):
  - Repaired contrast defects across all 15 existing built-in color schemes (`crates/noriba-config/src/color_scheme.rs`), ensuring every ANSI slot (0..15) maintains a contrast ratio of >= 2.0:1 against each scheme's default background and eliminating text disappearance and unreadable output.
  - Added 6 distinct conceptual worldview color schemes: `sweet-sakura` (Sweet Sakura, extreme berry pink), `clear-sky` (Clear Sky, extreme cyan & sky blue), `deep-ocean` (Deep Ocean, deep sea emerald & bioluminescent coral), `deep-forest` (Deep Forest, evergreen forest & sunlight green), `cosmic-nebula` (Cosmic Nebula, deep space nebula & cyber neon), and `uji-matcha` (Uji Matcha, Uji matcha green & wasanbon ivory).
  - Added 6 modern standard popular color schemes: `catppuccin-mocha` (Catppuccin Mocha), `catppuccin-latte` (Catppuccin Latte), `rose-pine` (Rosé Pine), `tokyo-night` (Tokyo Night), `kanagawa-wave` (Kanagawa Wave), and `synthwave-84` (Synthwave '84).
  - Expanded `BUILTIN_SCHEMES` array size from 15 to 27 presets with seamless downstream integration across `noriba-render`, `noriba-gui` (dynamic scroll clamping up to 23), and `noriba-viewer` page backgrounds.
  - Updated theme guides (`docs/guide/en/themes.md`, `docs/guide/ja/themes.md`) with the full 27-preset catalog.
  - The 12 new schemes also keep every ANSI slot at >= 2.0:1 (found while regenerating the guide swatches during the release): Black, and BrBlack where needed, are mixed toward each scheme's default foreground (and White / BrWhite in Catppuccin Latte), so the scheme's tint is kept and the bright twin stays a visible step further from the background. `crates/noriba-config/tests/color_scheme_contrast.rs` checks all 27 schemes (APPEAR-012).
- Terminal: narrowing no longer splits full-width coloured rows into a text row and a solid-colour row (#79): trailing blanks with a uniform background that reach the right edge are treated as a line fill and re-padded at the new width (VT-024).
- Terminal: erase sequences break soft-wrap links (#81): EL, ED, ECH and DCH that erase a row's edge cells clear its wrap link, so widening reflow no longer joins rows that Ink-based CLIs (Claude Code, Antigravity CLI) redrew separately, and line selection stays bounded.
- Sidebar: WSL terminals' cwd is abbreviated with `~` (#93): the shell integration reports the Linux home with OSC 133 P, the session mirrors it into `TerminalSpec`, and the row formats the cwd with that per-terminal home.
- CLI: `noriba-cli terminal open --background` (`-b`, `--bg`) creates a terminal without taking focus (#210); `IpcRequest::TerminalOpen` gains `background` (`#[serde(default)]`, backward compatible), and the `noriba-terminal` / `noriba-subagent-driven-development` skills use it for helper tabs (SESS-011).
- macOS tests: viewer surface, mouse and PDF lib tests are no longer flaky under parallel `cargo test -p noriba-gui --lib` (#156): deterministic `MetalBackend` size tracking, hermetic watcher suppression and a headless surface test lock (20/20 clean stress runs).
- Tooling: the development and release lifecycle is codified as skills (#201): `noriba-dev-lifecycle`, `noriba-backlog`, `noriba-spike`, `noriba-spec`, `noriba-plan`, `noriba-qa-manifest`, `noriba-doc-sync` and `noriba-release-gate`, linked for Claude Code, Antigravity CLI and Codex CLI by `cargo xtask sync-skills`.
- Tooling: SDD terminal lifecycle teardown, terminal-ID message delivery and active watchdogs (#204): the controller closes reviewer and worker tabs on their verdicts, messages subagents by terminal ID, and watches handoff files instead of waiting passively.
- Gate 1: Windows and macOS (through msg) at `1cf17edb`, after the palette repair of the 12 new schemes: Windows gates 11/11, items 344 pass / 0 fail, tests 4074 passed / 0 failed / 10 ignored; macOS gates 11/11, items 420 pass / 0 fail, tests 3976 passed / 0 failed / 5 ignored; no pixel difference from the baselines blessed in the earlier runs (Windows `e7e796ef`, macOS `72729c38`). Recorded as `docs/qa/results/v0.5.38-{windows,macos}.json`; `qa merge` / `qa status v0.5.38`: 0 automated problems.
- Gate 2: `docs/superpowers/reviews/2026-11-13-v0.5.38-review.md` (two Important release-hygiene findings fixed: a QA reference to a renamed test and stale README text; PASS after resolution). Minor m3 was also fixed in this release: the theme guide's terminal swatches are regenerated from `BUILTIN_SCHEMES` for all 27 schemes, and the 12 new schemes' palettes are repaired to the 2.0:1 floor the swatches showed they missed.


## v0.6.0 in-app web browser (issue #169) and per-command noriba-cli help (issue #221) (2026-11-14)

Specs: `docs/superpowers/specs/2026-11-13-noriba-issue169-in-app-web-browser-design.md`, `docs/superpowers/specs/2026-11-14-noriba-issue221-cli-help-design.md`.
Plans: the matching files under `docs/superpowers/plans/` (same dates and slugs). Range: `5e0d9b27..` the release merge (PR #218, PR #222, release branch `chore/release-v0.6.0`).

- Viewer: in-app web browser (#169):
  - `noriba-cli view open <URL>` (and Ctrl / Cmd + click on a terminal URL, Markdown and PDF `http(s)` links) shows a web page in a second slot of the viewer pane, next to the file viewer; a pane holding both shows the 📄 / 🌐 switch. One WebView2 (Windows) / WKWebView (macOS) per terminal, parked while hidden and released on close.
  - The header has back / forward / reload / open-in-OS-browser / close and always shows the real host (punycode and look-alike hosts are spelled out); links whose text and target differ, `xn--` hosts and PDF links ask first.
  - Page guards: no channel from the page to noriba, no external app launches, no permissions, downloads go through a save dialog with a flood guard, pop-ups open in the same page, a crashed page reloads once (a hung page is never reloaded by itself), certificate errors cannot be clicked through.
  - Login data lives in noriba's own browser profile (separate for release and debug builds, never touched by tests). Settings gain a fourth tab, Web Browser, with "Open links in" (noriba's browser / System browser) and "Clear browser data".
  - `view status --web` / `--file` and `view close --web` / `--file` pick the slot; without a flag they act on the one in front. Invariants §18; QA in `docs/qa/browser.toml` (BROWSER-001..059) plus LINK / VIEW / PERSIST items.
- CLI: per-command help (#221):
  - Every child command of `view`, `msg` and `terminal` (`term`) answers `--help` / `-h` with its usage, arguments, flags, notes, examples and exit codes; `noriba-cli <group> --help` lists the commands; a bare group prints that list on stderr with exit 2. Help is answered before env / stdin, so it works outside noriba and from WSL.
  - One command table (`src/bin/noriba-cli/usage/`) drives the child, group and top-level help and the parser itself: a flag exists only through its row (`table_and_parser_agree`). Child help never repeats its ARGUMENTS / FLAGS rows in NOTES (`usage_notes` are top-level only). `--` passthrough is unchanged.
  - The `close` shortcut takes `--web` / `--file` like `view close`. The skills (viewer, messaging, terminal) allow the `--help` / `-h` forms. QA MSG-049 / MSG-050, VIEW-071 / VIEW-072; invariants §7.
- Gate 1: Windows and macOS (through msg) at `733f3e99`: Windows gates 11/11, items 395 pass / 0 fail / 0 broken / 0 skipped, tests 4454 passed / 0 failed / 10 ignored; macOS gates 11/11, items 470 pass / 0 fail / 0 broken / 0 skipped, tests 4348 passed / 0 failed / 5 ignored; no pixel difference from the baselines blessed for #169 at `57d1aea7`. Recorded as `docs/qa/results/v0.6.0-{windows,macos}.json`; `qa merge` / `qa status v0.6.0`: 0 automated problems.
- Gate 2: `docs/superpowers/reviews/2026-11-14-v0.6.0-review.md` (three Important findings fixed: a Windows QA override that dropped the shared proofs, three browser QA titles narrowed to what their tests prove, and the README / CLAUDE.md version lines; PASS after resolution). Follow-ups: #223 (terminal-close WebView test), #224 (gallery update-notice text), #225 (test-only helpers), #77 (oversized files).

## v0.7.0 rail / icon button tooltips (issue #238) and Windows horizontal wheel (issue #230) (2026-11-19)

Spec: `docs/superpowers/specs/2026-11-18-noriba-issue238-rail-tooltip-design.md`.
Plan: `docs/superpowers/plans/2026-11-18-noriba-issue238-rail-tooltip.md`. Range: `21437489..` the release merge (PR #227, PR #228, PR #229, PR #233, PR #240, release branch `chore/release-v0.7.0`).

- Versioning: from this release the version is `vA.B.C` with C for fixes with no functional change, B for functional changes and A for large releases (`.agents/rules/process.md` "Version Numbers"). This release is a B bump, so the provisional v0.6.1 notes were retargeted to v0.7.0.
- Sidebar / UI: tooltips (#238):
  - Resting the pointer on a rail tile for 500 ms shows the project's full name (wrapped to at most three lines, then `…`); the icon-only buttons (New Project, Settings, Expand / Collapse Sidebar, New Terminal, Show / Hide previews) show their names. Moving to the next target switches at once (warm hand-off).
  - A click, key, wheel, focus loss, minimize, modal, resize or leaving the window hides it; it never appears over an unfocused window, a modal or a WebView card. The tooltip is the last widget node, takes no clicks, uses its own `DeadlineKind::Tooltip` off the ambient grid, and every hide of a visible tooltip repaints the full frame.
  - The New Terminal tooltip names the platform's shortcut (`⌘T` on macOS, `Ctrl+Shift+T` on Windows; #241, found in Gate 2). Invariants §10; QA SIDEBAR-030..032, WIN-017. Gallery: Tooltip section.
- Viewer: horizontal scrolling with a Windows touchpad (#230): `WM_MOUSEHWHEEL` goes through `InputRouter::on_hwheel` (`router_wheel.rs`) to the page as a WebView2 horizontal wheel, so a zoomed PDF or wide page scrolls sideways. QA VIEW-073 / VIEW-074 (manual), WEV-022.
- Tests and tooling: closing a terminal is proven to release its live WebView on both OSes (#223, BROWSER-011 / BROWSER-012); the gallery shares the WebView2 update text with the app (#224); browser test helpers are test-only (#225).
- Gate 1: Windows and macOS (through msg) at `b1151372`: Windows gates 11/11, items 402 pass / 0 fail / 0 broken / 0 skipped, tests 4521 passed / 0 failed / 10 ignored; macOS gates 11/11, items 474 pass / 0 fail / 0 broken / 0 skipped, tests 4412 passed / 0 failed / 5 ignored. The macOS gallery Widgets baseline was re-blessed for the tooltip section (no other drift). Recorded as `docs/qa/results/v0.7.0-{windows,macos}.json`; `qa merge` / `qa status v0.7.0`: 0 automated problems.
- Gate 2: `docs/superpowers/reviews/2026-11-19-v0.7.0-review.md` (two blocking findings fixed: the macOS New Terminal tooltip shortcut, #241, and the README / CLAUDE.md version lines; PASS after resolution). Follow-ups: #242 (stale tooltip anchor), #243 (shared app test support), #244 (router.rs split), #245 (SDD skill auto permission mode), #77 (oversized files).


## v0.7.1 mDNS name keeping and re-query (issue #237), remote peer kept across an endpoint change (issue #249) and SDD skill fixes (issues #245, #231) (2026-11-19)

Spec: `docs/superpowers/specs/2026-11-19-noriba-issue237-mdns-keep-name-design.md`.
Plan: `docs/superpowers/plans/2026-11-19-noriba-issue237-mdns-keep-name.md`. Range: `29dd3e16..` the release merge (PR #247, PR #248, release branch `chore/release-v0.7.1` with the #249 fix).

- Versioning: a C bump (fixes, no functional change).
- Messaging: a joined terminal no longer vanishes from other PCs (#237):
  - Root cause (reproduced by toggling a Mac's Wi-Fi): mdns-sd 0.21.5 re-probed after a network change, heard its own echoed announcement as a conflict and renamed the service (`<id>_<port> (2)`, host `-6931`); browsers dropped the old name when its SRV expired (120 s), and the new name was only announced twice while the browse re-query had backed off to 3600 s.
  - Terminals now register without probing under a per-daemon SRV host `noriba-<hex8>.local.` (TXT `host` stays the display name), and the browse thread re-issues its browse every 5 minutes and right after a wake (a wall-clock jump of 30 s or more). The retired browse receiver is drained until `SearchStarted` arrives on the new one, so no `ServiceRemoved` is lost; only `Error::DaemonShutdown` ends the thread. Invariants §13; QA MSG-051..053.
- Remote terminal view: a peer whose endpoint changes stays live (#249). When the same peer process was re-reached at a new endpoint (its TXT host changed, same instance and port), the old session's end sent `PeerLost` / `PeerGone` / `PeerStale` for the live peer, so its terminals disappeared or showed as disconnected and were forgotten after 150 s. A replaced `Outbox` connection now ends without touching the peer, an endpoint leaving the table reports `PeerGone` only when no connection holds the peer, both decided under the `Outbox` registry lock, and a shut connection's writer no longer spins. Invariants §13; QA MSG-054.
- SDD skill (#245, #231): Claude Code subagents launch with `--permission-mode auto`; the controller keeps a terminal registry (`.superpowers/sdd/<plan>/terminals.txt`) instead of the nonexistent `noriba-cli terminal list`.
- Gate 1: Windows and macOS (through msg) at `9a7d3fa9`: Windows gates 11/11, items 405 pass / 0 fail / 0 broken / 0 skipped, tests 4532 passed / 0 failed / 10 ignored (a first run had one focus-dependent WebView test, BROWSER-030, fail while the desktop was in use; it passed alone three times and in the recorded run); macOS gates 11/11, items 477 pass / 0 fail / 0 broken / 0 skipped, tests 4423 passed / 0 failed / 5 ignored. Recorded as `docs/qa/results/v0.7.1-{windows,macos}.json`; `qa merge` / `qa status v0.7.1`: 0 automated problems.
- Gate 2: `docs/superpowers/reviews/2026-11-19-v0.7.1-review.md` (no blocking finding for #237 / #245 / #231; the #249 fix passed an independent review after one round of changes). Follow-ups: macOS renaming its own hostname (`penkichi-6930` -> `-7033`) is suspected to come from noriba < 0.7.1 announcing A records under the OS hostname; check after both machines run v0.7.1 (#249 item 3).


## v0.8.0 reorder projects in the sidebar rail (issue #239) (2026-11-19)

Spec: `docs/superpowers/specs/2026-11-19-noriba-issue239-rail-reorder-design.md`.
Plan: `docs/superpowers/plans/2026-11-19-noriba-issue239-rail-reorder.md`. Range: `c0c67a37..` the release merge (PR #251, release branch `chore/release-v0.8.0`).

- Versioning: a B bump (a new function).
- Sidebar: the projects in the rail can be reordered (#239):
  - **Drag a rail tile.** The source tile is dimmed by a veil that also covers its overhanging badges. A floating copy follows the pointer and stays inside the list, and an insertion line marks the drop slot. A press still activates the project at once. A single left press becomes a drag only after the pointer moves 4 DIP; a double click never does.
  - **The drop.** Nothing saved changes until the drop. Only the gallery `ProjectRail` computes the drop slot, through `gallery_sidebar_from_node`, the same rail the draw walk uses. The pointer is clamped to the list inset by 21 px, so the insertion line stays visible at every scroll offset.
  - **Cancels.** The drag is cancelled by Esc (a started drag only), by focus loss, by opening a modal, by toggling the sidebar and, for a lost release, by the next left press. A mouse move never cancels it (§4). While a drag exists, no press or move reaches a page, and no tooltip target is recorded.
  - **Auto-scroll.** A started drag held in a 24 DIP edge band scrolls the rail at up to 480 DIP/s; the bands split at the middle of a list shorter than two bands. The steps are woken by `DeadlineKind::RailAutoScroll` 16 ms ahead (not ambient) and run in render Phase A, which notes `FramePolicy`.
  - **Menu.** View ▸ Move Project Up / Move Project Down (tags 15 / 16) move the active project one place. They have no shortcut, because Alt / Option belongs to the shell.
  - **Order and MRU.** The new order is saved (`AppState::move_project` is the only writer) and is followed by Previous / Next Project. A reorder never touches the MRU; a keyboard cycle in progress restarts from the new order (`display_order_rev`).
  - Invariants §4 / §10. QA: SIDEBAR-033..037, MENU-016, PERSIST-008.
- Development: SDD with per-task spec and quality reviews. Reviewers ran mutation probes, which caught several tests that could never fail, and two seam bugs were found and fixed before merge:
  - In a rail shorter than two bands, the bands overlapped, so a tile held at the bottom scrolled the rail up.
  - On an overflowing rail, a drop outside the list landed in a slot whose line was off screen.
- Gate 1: Windows and macOS (through msg), both at `1e385c8b` / `590f902f`.
  - Windows: gates 11/11; items 412 pass / 0 fail / 0 broken / 0 skipped; tests 4625 passed / 0 failed / 10 ignored.
  - macOS: gates 11/11; items 484 pass / 0 fail / 0 broken / 0 skipped; tests 4516 passed / 0 failed / 5 ignored. This includes `macos_events menu::` 4/4, which runs the updated MENU-001 test with Move Project Up / Down.
  - On both OSes the first run failed only the pixel-gallery scene `widgets-t0`. It now shows the new rail drag sample. The diff was checked, the baselines were blessed, and the recorded runs are clean.
  - Recorded as `docs/qa/results/v0.8.0-{windows,macos}.json`. `qa merge` / `qa status v0.8.0`: 0 automated problems.
- Gate 2: `docs/superpowers/reviews/2026-11-19-v0.8.0-review.md`, PASS with no Blocking or Important finding.
  - One QA title, SIDEBAR-035, was narrowed to what its test proves.
  - `router.rs` is at 988 lines, so the next change to it should split it first (#77).
  - Follow-up: #252 (list StatusLabel among the ambient deadlines and pin every `DeadlineKind` in the `is_ambient` test).


## v0.9.0 Christmas theme (issue #254), DCS / SOS / PM / APC strings consumed (issue #4), guided tour skill (issue #259) and project-agnostic SDD skill (issue #257) (2026-11-22)

Specs: `docs/superpowers/specs/2026-11-20-noriba-christmas-theme-design.md`, `docs/superpowers/specs/2026-11-20-noriba-issue4-vt-string-payloads-design.md`, `docs/superpowers/specs/2026-11-22-noriba-issue259-guided-tour-skill-design.md`.
Plans: the matching files under `docs/superpowers/plans/`. Range: `82e311ed..` the release merge (PRs #255, #256, #258, #260, release branch `chore/release-v0.9.0`).

- Versioning: a B bump (a new theme, a parser behaviour change and a new skill). It was first planned as v0.8.1 for #4 alone.
- Appearance: a Christmas concept (#254, PR #255):
  - `christmas-light` / `christmas-dark` GUI themes (holly red, pine green, candle gold), so there are now 13 concepts × Light / Dark = 26 GUI themes. The Appearance tab grid stays 4 columns; the 13th tile sits alone on a fourth row, and arrow keys never leave the tiles (Right / Down stop at the partial row).
  - `christmas-dark` / `christmas-light` terminal colour schemes, now 29 built-in schemes. Both keep every ANSI slot at 2.0:1 or more against the background.
  - Both new palettes pass the existing contrast, distinctness and status-color tests, which iterate every theme. Invariants §12. QA: APPEAR-002, APPEAR-005.
  - The theme guide (`docs/guide/{en,ja}/themes.md`) has the two GUI cards, the two scheme cards and the new rows of the comparison board, generated from the palettes with the contrast ratios computed from the real values.
- Terminal: DCS / SOS / PM / APC strings are consumed up to ST instead of printed (#4, PR #256). Claude Code's Kitty graphics query at start-up no longer shows up as text. Nothing is buffered, logged or emitted; CAN / SUB and any other ESC end a string, BEL does not, and a read boundary anywhere inside is invisible. Invariants §1. QA: VT-026.
- Skills:
  - New `noriba-guided-tour` (#259, PR #260): shows material in the viewer one small stop at a time (about 20 lines, one PDF page, an image or a web page), explains it, and waits for go on / dig deeper / end.
  - `noriba-subagent-driven-development` no longer hard-codes noriba (#257, PR #258). It builds a Project Profile from the target project's own rules; noriba's verify commands, PR title form and security focus moved to `.agents/rules/process.md`.
- Gate 1: Windows and macOS (through msg), both at `672341a5`.
  - Windows: gates 11/11; items 413 pass / 0 fail / 0 broken / 0 skipped; tests 4640 passed / 0 failed / 10 ignored.
  - macOS: gates 11/11; items 485 pass / 0 fail / 0 broken / 0 skipped; tests 4531 passed / 0 failed / 5 ignored.
  - PR #255 had not re-blessed the pixel baselines, so on both OSes `modals-t4` (gallery) and `settings-appearance` (gui) differed by exactly the new 115×75 Christmas tile. The diff was checked and the baselines were blessed on both OSes.
  - The first Windows run also hit `browser_windows::a_marked_got_focus_is_reported_and_uses_up_its_mark` (timed out waiting for focus, as other windows had the desktop). It passed when rerun alone, and the recorded run is clean.
  - Recorded as `docs/qa/results/v0.9.0-{windows,macos}.json`. `qa merge` / `qa status v0.9.0`: 0 automated problems.
- Gate 2: `docs/superpowers/reviews/2026-11-22-v0.9.0-review.md`, PASS with no Blocking or Important finding.
  - The README / README.ja theme counts, the theme guide and four QA titles (APPEAR-005, APPEAR-010, MARKS-001) still said 24 themes / 27 schemes / 4x3 and were corrected in the release branch.
  - `crates/noriba-config/src/color_scheme.rs` is at 1171 lines, almost all scheme data; the next scheme addition should first split `BUILTIN_SCHEMES` into a data module (#77).
  - Known by design: an unterminated `ESC P` / `ESC _` hides output until the next ESC, as in VT500 / xterm.


## v0.9.1 a clicked in-app browser page keeps the keyboard on Windows (issue #264) (2026-11-23)

No spec or plan: a bug fix found through systematic debugging. Range: `d7ff37ab..` the release merge (release branch `chore/release-v0.9.1`, which carries the fix of PR #265).

- Versioning: a C bump (a fix, no functional change).
- Browser (Windows): clicking into a page of the in-app browser and typing no longer sends the keys to the terminal (#264).
  - Root cause, measured in the real app with temporary logs: the click's `GotFocus` reached the host before the App drew the frame that declares `focus: true`. After the report was delivered, `BrowserHost::apply` re-applied the old `focus: false` declaration. Its guard (`app_saw_focus`, "the report was delivered") let it `SetFocus` the main window. The click only worked when the App's frame came first, so the bug looked flaky.
  - The host now hands a reported focus back only after a declaration the App made after seeing the report (`focus_settled`, as the Windows viewer and the macOS browser already do). Unmarked `GotFocus` is still handed back at once. Invariants (In-app browser, Focus Mark). QA: BROWSER-061.
  - The existing test `a_marked_got_focus_is_reported_and_uses_up_its_mark` only checked that the App saw focus at some point, so it missed the hand-back. The new test `a_marked_got_focus_keeps_the_keyboard_until_the_app_declares_again` was red before the fix.
- Gate 1: Windows and macOS (through msg), both at `b8723534`.
  - Windows: gates 11/11; items 414 pass / 0 fail / 0 broken / 0 skipped; tests 4641 passed / 0 failed / 10 ignored.
  - macOS: gates 11/11; items 485 pass / 0 fail / 0 broken / 0 skipped; tests 4531 passed / 0 failed / 5 ignored.
  - Recorded as `docs/qa/results/v0.9.1-{windows,macos}.json`. `qa merge` / `qa status v0.9.1`: 0 automated problems.
- Gate 2: `docs/superpowers/reviews/2026-11-23-v0.9.1-review.md`, PASS with no Blocking or Important finding.
  - The invariant note was corrected: on Windows, a change from a declared `focus: true` hands back at once.
  - Left for a follow-up: `SETTLED` entries are not removed at window shutdown (harmless), and a dropped stale-generation focus report waits for the next frame before the hand-back.


## v0.10.0 working-agent spinner (issue #272) and the in-app browser white page base (issue #270) (2026-11-26)

Spec `docs/superpowers/specs/2026-11-25-noriba-issue272-working-spinner-design.md`, plan `docs/superpowers/plans/2026-11-25-noriba-issue272-working-spinner.md`. Range: `33b0ce02..` the release merge (release branch `chore/release-v0.10.0`, which carries PR #271 and PR #273).

- Versioning: a B bump (a working agent's status mark moves differently).
- Status marks: a working agent's dot is now a spinner, a faint ring with a 90° arc that turns once every 0.9 s, instead of a bouncing dot (#272).
  - Why: the blue dot of a ready agent (AgentIdle) and the bouncing blue dot of a working one (Running) looked the same at a glance, because the hop rests about 73 % of the cycle.
  - It spins on rows, preview cards, the main header and rail tiles (on the halo, with no hop). The tray popup draws a still spinner. Motion off draws the spinner still at 12 o'clock.
  - A new frame deadline `DeadlineKind::Spin` draws it at 15 fps. It is not ambient. Bounce now arms only for a mark that bounces (a wait), so a tree with only working agents arms no Bounce.
  - This deliberately revisits #158's "bounce is the only motion": a wait bounces, a working agent spins, and nothing else moves.
  - Load: computed, not measured. About 15 frames/s while an agent works, against about 8.3 before. 洋一郎さん accepted the computed figure in place of the live measurement of spec §6 / §7.
  - QA: SIDEBAR-038..042, MARKS-010, STATUS-022. Pixel baselines were blessed on both OSes after checking that only the working dots, the rail tile and the gallery status-marks section differed.
- Browser (Windows): a page with no background of its own shows on white, as in Chrome, Edge and Safari, instead of on the theme's terminal background (#270). WebView2 `DefaultBackgroundColor` is set to white once at view creation, and the per-frame theme sync is gone. The viewer keeps the theme colour. QA: BROWSER-062 / BROWSER-063.
- Gate 1: Windows and macOS (through msg), both at `1e1fa09c`.
  - Windows: gates 11/11; items 421 pass / 0 fail / 0 broken / 0 skipped; tests 4664 passed / 0 failed / 10 ignored.
  - macOS: gates 11/11; items 491 pass / 0 fail / 0 broken / 0 skipped; tests 4553 passed / 0 failed / 5 ignored.
  - Recorded as `docs/qa/results/v0.10.0-{windows,macos}.json`. `qa merge` / `qa status v0.10.0`: 0 automated problems.
  - Manual checks left on a Mac: the Metal 9 px spinner (SIDEBAR-042 / MARKS-007) and the white page base (BROWSER-063).
- Gate 2: `docs/superpowers/reviews/2026-11-26-v0.10.0-review.md`, PASS with no Blocking or Important code finding.
  - Left for a follow-up: a working row scrolled out of view still keeps `Spin` armed, and the deadline classification test walks a hand-written list next to its exhaustive match.


## v0.11.0 sidebar list (issue #298), RIS and XTVERSION (issues #5, #7), the reflow cursor (issue #9) and message delivery to agent terminals (issues #288, #294) (2026-12-01)

Specs and plans: the `2026-11-27` (#5, #7, #9), `2026-11-28` (#288) and `2026-11-30` (#294, #298) files under `docs/superpowers/specs/` and `docs/superpowers/plans/`. Range: `a9229739..` the release merge (release branch `chore/release-v0.11.0`; the feature PRs #280, #281, #287, #289, #296, #297 and #299 were merged to `main` before it).

- Versioning: a B bump (the sidebar list, the `noriba-cli list` commands, RIS and the XTVERSION reply are functional changes).
- Sidebar list (#298): each terminal can hold one list, shown in the lower part of the sidebar panel while that terminal is selected.
  - `noriba-cli list set [--title <TEXT>]` reads rows from stdin (`<label><TAB><target>`, or a plain line in which the CLI finds a URL or an existing file) and `noriba-cli list clear` removes the list. At most 200 rows, 200 characters per label, 60 per title.
  - A click on a row opens its target in that terminal's viewer: a file at its line, a URL in the in-app browser. A URL row whose label is not the URL itself asks first. The row's button types the target at the prompt without Enter.
  - noriba checks every row again and does not trust the CLI. URLs pass the same gate as clickable links, now shared in `noriba-viewer` (`web/link_gate.rs`). The list is never saved and goes with its terminal.
  - The pane takes at most half the panel; labels wrap to three lines and a longer one keeps its start and end around `…`.
  - New skill `noriba-list`. QA: SLIST-001..017.
- RIS (#5): `ESC c` (`reset`, `tput reset`) returns the display state to its power-on defaults: both screens, scrollback, selection, pen, charsets, modes, mouse tracking, scroll regions and the saved-cursor slots. It used to end only an open OSC 8 link.
  - Kept: the size, title / cwd / home, everything queued for the GUI (bell count, OSC 133 / 7501 / notification events) and replies queued for the PTY.
  - `Terminal::reset_to_initial_state` destructures `Self` with no `..`, so a new field does not compile until it is listed as reset or kept.
  - QA: VT-027..029.
- XTVERSION (#7): the reply to `ESC [ > 0 q` is `noriba <release version>`. It was `noriba 0.0.1` in every release, because the version was read in `noriba-terminal`, a crate that is never bumped. `noriba-gui` now passes its own version through `TerminalDefaults::app_version`. QA: VT-030..032.
- Reflow (#9): a cursor on the second cell of a wide character stays on that character when the grid is resized; it used to land one column to the right. The reflow code moved from `terminal/ops.rs` to `terminal/reflow.rs` unchanged. QA: VT-033.
- Message delivery (#288): a message delivered with auto-enter is submitted in Codex and Antigravity terminals too.
  - Every delivery (a message or a remote reply) goes through one queue per terminal: the paste is one write and its Enter a separate write 300 ms later. Codex takes an Enter that comes with the paste as a newline.
  - A terminal opened by `terminal open` with a command holds its deliveries until its program reads input (bracketed paste on and 1 s without output), 30 s at most. `agy` loses a paste that arrives earlier.
  - A new frame deadline `DeadlineKind::Delivery`, not ambient, runs the next step, also while the window is hidden.
  - Ruling S2: once the text is pasted, its Enter is always pressed; only a dead terminal cancels it.
  - The SDD skill launches Codex and agy with flags that Claude Code's auto mode accepts.
  - QA: MSG-055..064, MSG-069.
- `msg send` stdin (#294): without a message argument, `noriba-cli msg send` gives up after 5 s when stdin delivers neither data nor EOF (exit 2, nothing sent), and names the target as parsed so a forgotten target is easy to see. `-` as the message reads stdin to its end with no limit. Behaviour change: a lone `-` now means stdin, also after `--`. QA: MSG-065..068.
- Tooling (#295): the SDD skill takes model names from `references/model-catalog.md` only and launches workers, reviewers and leads through launch lines copied from it. No product code.
- Gate 2: `docs/superpowers/reviews/2026-12-01-v0.11.0-review.md`, PASS. Three independent read-only reviews, one per area.
  - One Important finding, fixed in `1175a6f2`: on a hidden macOS window a waiting delivery asked for the earliest armed deadline, a past one of another kind, so Phase A could spin for up to 30 s. `sync_deliveries` now asks for the delivery's own time. Found by reading; not reproduced on a Mac.
  - The `noriba-list` skill said `list set` prints nothing on success; it prints the row count. The skill was corrected (`07209022`).
  - Left for follow-ups: a leading BOM fails `list set`; the 64 KB request cap is reached inside the documented list limits; the stdin branches of `list set` have no end-to-end test; reflow counts characters in `u16`; XTVERSION answers any `Ps`; a full delivery queue drops a message without telling the sender; the `Mirror` deadline arms like the one fixed here.
- Gate 1: Windows and macOS (through msg), both at `9df49034`.
  - Windows: gates 11/11; items 453 pass / 0 fail / 0 broken / 0 skipped; tests 4920 passed / 0 failed / 10 ignored.
  - macOS: gates 11/11; items 523 pass / 0 fail / 0 broken / 0 skipped; tests 4801 passed / 0 failed / 5 ignored.
  - Recorded as `docs/qa/results/v0.11.0-{windows,macos}.json`. `qa merge` / `qa status v0.11.0`: 0 automated problems.
  - Runs before the recorded ones, none committed:
    - The first runs (`a0fb11e0`) were stopped for the Gate 2 fix.
    - At `07209022` both OSes failed the two pixel gates, because PR #299 had left the baselines for the release. They were blessed on both OSes after checking that only `widgets-t0`..`t8` and the new GUI scene `sidebar-list` differ.
    - At `07209022` macOS also failed one `list_input` test that used a WSL UNC path as the working directory (`c08aa4d7`: that half is Windows only) and the `link` gate for SLIST-009..012, which cited Windows-only tests for both OSes (`9df49034`: moved to `tests_windows`). #298 had not been through Gate 1 on macOS before.
    - At `9df49034` one Windows run failed on `viewer_webview_windows::clicks_and_the_wheel_reach_the_page` (VIEW-029). The test passed three times alone and in the next full run, which is the recorded one. Treated as a flake; the cause was not looked for.
  - The 14 messaging items that still said `introduced = "v0.10.1"` now say `v0.11.0`.
  - Manual checks left on a Mac: a Codex / agy round trip (MSG-061..063), the list by hand (SLIST-016), and CPU while a delivery waits behind a hidden window (the Gate 2 fix).


## v0.12.0 display-only sidebar list (issue #318), message delivery and link fixes (issues #40, #42, #105, #310), OSC 99 chunks (issue #38), the exit label (issue #160), crash and render guards (issues #23, #45) and the bug-fix autopilot (issues #302, #304, #309) (2026-12-03)

Specs and plans: the `2026-12-01` and `2026-12-02` files under `docs/superpowers/specs/` and `docs/superpowers/plans/`. Range: `0e163c0d..` the release merge (release branch `chore/release-v0.12.0`; the PRs #303, #305, #307, #308, #311, #312, #313, #314, #315, #316, #317 and #319 were merged to `main` before it).

- Versioning: a B bump (`list set --display-only` is a functional change; everything else is a fix or tooling).
- Display-only list (#318): `noriba-cli list set --display-only` shows rows with no insert button, so a progress or status list cannot type anything at the prompt. A row with a target still opens it; the label takes the button's width. The flag is written only when true, so an older noriba ignores it and an older CLI is read as `false`. A display-only list keeps its scroll when it is replaced by another display-only list. `insert_list_row` refuses a display-only list a second time. QA: SLIST-018..022.
- Message delivery:
  - #310: the Enter of a delivery waits 300 ms plus 2 ms for each character of the paste, 30 s at most. Codex takes a paste in at about 0.8 ms per character, so a long message lost its Enter to a newline. QA: MSG-070.
  - #42: delivered text loses bidi controls and zero-width / invisible format characters, through the shared hidden-character list of `noriba-viewer`. QA: MSG-071.
  - #40: a role send (without `--all`) whose first peer of the role does not listen looks at the peer table again and reaches a live peer of that role, within one discovery deadline. QA: MSG-072.
- Links (#105): clicking a link again while its dismissed confirmation is still fading opens a new confirmation instead of doing nothing. QA: LINK-017.
- OSC 99 (#38): title / body chunks of one id are appended in order instead of the last one winning, up to 4 KB on a char boundary. QA: OSNOTIFY-015.
- Exit label (#160): the main header's `exit N in Ns` label is dropped at 3 s also in an unfocused window with no other activity, through a `StatusLabel` deadline. QA: MARKS-011.
- Windows crash reports (#23): an SEH exception on a thread already inside `CRASH_ONCE` no longer deadlocks on its own `Once`; it skips the report and ends with the exception code (`IN_CRASH_ONCE` thread-local, cleared on unwind). QA: CRASH-018.
- Windows glyph bake (#45): a panic in a bake's draw closure ends the draw and puts the bake context back at 96 DPI with no target, so the next bake is correct. QA: RENDER-039.
- Tooling, no product code: the `noriba-bugfix-autopilot` skill fixes one Bug Issue end to end and stops at a ready pull request (#302); it asks the `mac` role to reproduce and verify on macOS (#304); it can be started from Codex CLI and Antigravity CLI (#309).
- Gate 2: `docs/superpowers/reviews/2026-12-03-v0.12.0-review.md`, PASS. Three independent read-only reviews, one per area.
  - Two Important findings, fixed in `829624e4`: three documents still said the Enter comes a fixed 300 ms after the paste; the autopilot skill pre-approved every `gh api graphql` call, now only its candidate query.
  - Left for follow-ups: the 30 s Enter cap is short for Codex above about 37,000 characters; #40 marks peers with no usable address yet as tried; the in-app browser's link confirmation still ignores a click while it closes; `tests/messaging_host.rs` is 1,019 lines; hover and tooltip reset at each display-only list update.
- Gate 1: Windows and macOS (through msg), both at `829624e4`.
  - Windows: gates 11/11; items 466 pass / 0 fail / 0 broken / 0 skipped; tests 4957 passed / 0 failed / 10 ignored.
  - macOS: gates 11/11; items 534 pass / 0 fail / 0 broken / 0 skipped; tests 4835 passed / 0 failed / 5 ignored.
  - Recorded as `docs/qa/results/v0.12.0-{windows,macos}.json`. `qa merge` / `qa status v0.12.0`: 0 automated problems.
  - Runs before the recorded ones, none committed:
    - At `9a4a3e8e` both OSes failed `pixel-gallery`, because PR #319 had left the baselines for the release. They were blessed on both OSes after checking that only `widgets-t0` / `widgets-t1` (both scales) differ.
    - At `9a4a3e8e` Windows also failed `cached_glyph_matches_direct_draw_text` (RENDER-024) and `pixel-gui` after an NVIDIA driver update without a reboot; the test failed on `v0.11.0` too and passed after a reboot. WEV-008 failed once in the same run and passed alone and in the recorded run.
  - The 8 items that still said `introduced = "v0.11.1"` and two OSC 99 doc comments now say `v0.12.0`.


## v0.13.0 passcode credential store (issue #332) and input fixes (issues #11, #12, #13) (2026-12-05)

Specs and plans: the `2026-12-03` (#11, #12, #13) and `2026-12-04` (#332) files under `docs/superpowers/specs/` and `docs/superpowers/plans/`, and the spike `docs/superpowers/spikes/2026-12-04-keychain-prompt-spike.md`. Range: `777a104f..` the release merge (release branch `chore/release-v0.13.0`; the PRs #329, #330, #331 and #336 were merged to `main` before it).

- Versioning: a B bump (the passcode store changes where a project passcode lives and adds two `noriba-cli` replies; the rest are fixes).
- Passcode credential store (#332):
  - A project passcode lives in the OS credential store through `PasscodeStore`: on Windows one Credential Manager entry per project, `noriba/passcode/<uuid>`, `CRED_PERSIST_LOCAL_MACHINE`; on macOS one login-keychain item (`noriba` / `project-passcodes`) holding a versioned JSON table, never the data protection keychain. `workspace.toml` keeps only `passcode_in_store = true`; plain text stays only for a project whose migration has not succeeded yet.
  - Store calls run on the `noriba-passcode-store` worker thread; outcomes come back through `WakeFn` and are applied in Phase A by `sync_passcode_store` before `sync_messaging_hosts`, a `Saved` / `Removed` only when its seq is the project's latest. A project is `Loading` until its passcode arrives and `Unreadable` when the read failed or was denied.
  - At boot noriba loads the marked projects and moves plain-text passcodes into the store. No boot cleanup (a decision of this release): the store loses an entry only on a clear or a project delete. One Deny during a macOS boot migration stops it with no further store call. A failed save keeps the passcode for the session and shows an OS notification; entering the same text again retries it.
  - `noriba-cli msg` and `terminal open --role` answer `waiting for the passcode from the OS credential store (answer the keychain dialog), retry` and `the passcode could not be read from the OS credential store; enter it again in the project settings`; noriba-cli does not retry on either. The `noriba-messaging` / `noriba-terminal` skills list them.
  - macOS keychain prompts (spike): an ad-hoc or self-signed build asks after every rebuild; an Apple Development signed build keeps "Always Allow" across rebuilds (team ID). The README recommends an Apple Development certificate.
  - Reviews in the SDD run: per-task spec and quality reviews, a security review (spec §4 criteria 1-7, PASS) and two whole-branch reviews. QA: MSG-073..MSG-090 (MSG-084..MSG-088 manual).
- Input fixes:
  - #11: on the Windows shortcut scheme AltGr+Shift+C / V (Ctrl+Alt+Shift+C / V) are no longer the copy / paste chords; the AltGr character arrives through `WM_CHAR`. QA: CLIP-039.
  - #12: a `WM_SYSCHAR` is sent as many times as its lParam repeat count, at most 64; a modal or the remote reply field still takes it once. QA: WEV-023.
  - #13: with mouse tracking on, a press on a widget with no action of its own (the sidebar background, `ProjectHeader`, `PreviewCarousel`) sends nothing to the PTY instead of falling back to the terminal. QA: CLIP-038.
- Gate 2: `docs/superpowers/reviews/2026-12-05-v0.13.0-review.md`, PASS. Two independent read-only reviews, one per area. No Blocking or Important finding.
  - Fixed in `05b465fe`: a stale comment in `dispatch.rs`, the guide line on clearing an unreadable passcode, the #332 spec's hint text. The release documents were updated with these notes.
  - Follow-ups: #340 (one unreadable Windows entry fails the whole boot load), #341 (split `platform/windows/mod.rs`); from #332: #337 (panic payloads in crash reports), #338 (Developer ID and notarization), #339 (macOS test constructors with a fake store).
- Gate 1: Windows and macOS (through msg), both at `ffa41f2e`; `05b465fe` after it changes one code comment and docs only, so it was not re-recorded.
  - Windows: gates 11/11; items 482 pass / 0 fail / 0 broken / 0 skipped; tests 5049 passed / 0 failed / 10 ignored.
  - macOS: gates 11/11; items 548 pass / 0 fail / 0 broken / 0 skipped; tests 4921 passed / 0 failed / 5 ignored.
  - Recorded as `docs/qa/results/v0.13.0-{windows,macos}.json`. `qa merge` / `qa status v0.13.0`: 0 automated problems. No pixel baseline changed.
  - The 3 items that still said `introduced = "v0.12.1"` now say `v0.13.0`.

## v0.14.0 CPace handshake (issue #357), named peers over Tailscale (issue #375), terminal peek (issue #383), SDD helpers (issues #370, #382), shell availability (issue #359) and fixes (issues #15, #352, #354, #373) (2026-12-16)

Specs and plans: the `2026-12-07` (#15, #352, #354), `2026-12-08` (#359), `2026-12-09` (#357), `2026-12-11` (#370), `2026-12-13` (#375), `2026-12-15` (#382, #383) and `2026-12-16` (#382 stage 4) files under `docs/superpowers/specs/` and `docs/superpowers/plans/`, and the spike `docs/superpowers/spikes/2026-12-09-relay-cpace-spike.md`. Range: `2c0f68a4..` the release merge (release branch `chore/release-v0.14.0`; the PRs #350, #351, #353, #355, #360, #369, #371, #374, #378, #384, #386, #387, #388 and #390 were merged to `main` before it).

- Versioning: a B bump (new handshake and wire NRB2, named peers, new `noriba-cli` commands, shell availability; the rest are fixes).
- **Upgrade every PC together**: the NRB2 handshake does not talk to v0.13.0 or older, so messaging and the remote terminal view between a v0.14.0 PC and an older one stop until both are updated.
- CPace handshake foundation (#357, ADR 0038 / 0039; part of #357, the relay itself is the next spec):
  - Messaging proves the passcode with CPace plus key confirmation instead of the HMAC challenge, so a recorded handshake is no offline oracle; tickets resume a proved peer, and per-project send / receive guess budgets bound online guessing (about 150 tries a day per project).
  - Passcode policy: 10+ characters after trimming and NFC, not a common password (blocklist) and not the project name; Edit Project has a Generate button (20 characters in hyphenated groups of 5). A stored passcode that fails the policy keeps messaging off for its project, with one OS notification per run.
  - Other PCs' terminals come only from authenticated mirror connections; mDNS / TXT only say where to connect, and destinations in the same noriba are delivered in-process. `msg list` shows only PCs that proved the passcode.
  - Admission caps per IP and globally on connections that have not sent msg1; `NORIBA_DEV_PROFILE=<absolute dir>` runs a debug build beside an installed noriba with its own config, local data and passcode names.
- Named peers (#375, ADR 0040): Settings > Network names other PCs (a MagicDNS name or a 100.x address, up to 32); each PC answers a fixed-size UDP lookup (NRBL v1, default port 41100, because WSL mirrored networking reserves 44620-48715) only for addresses its own list resolves to. A named 100.64/10 IP is reached only through the tunnel. The Network tab shows the PC layer (Reachable / No answer / ...); Edit Project's "Other PCs" list and a sidebar ⚠ show the project layer. Guide §9 "Using noriba over Tailscale". QA: MSG-150..177, PERSIST-009.
- macOS local network (#373): Info.plist declares `NSLocalNetworkUsageDescription` and `NSBonjourServices` (`_noriba._tcp`).
- `noriba-cli terminal peek <ID> [--lines N]` (#383, ADR 0041; ADR 0003 "Later changes"): prints a local same-project terminal's live screen, bottom blank rows dropped, a dead terminal's last screen; refuses remote and `--no-screen` terminals. `terminal open --no-screen` without `--role` is now a usage error on the GUI side too, so a v0.13.0 `noriba-cli` that sent it gets an error. QA: SESS-020..024.
- SDD (#370, #382, ADR 0037 / 0042): `noriba-cli demo sdd` rehearses a subagent-driven run; `noriba-cli sdd` open / send / wait / close / plan / progress / hosts drive one, and only `sdd wait` wakes the controller. The `noriba-subagent-driven-development` skill gained review weights, fix rounds, peer host selection (`references/peer-hosts.md`) and the small rules 13-18.
- Shell availability on Windows (#359, ADR 0036; ADR 0028 narrowed): PowerShell 5 / 7 and WSL are probed on a worker thread at boot and at every picker open; a missing shell is greyed out with a reason line, and a terminal that cannot start shows a Notice (a restore drops the tab with one Notice). The probe reads the registry PATH as portable-pty does.
- Fixes:
  - #354 (ADR 0035): the passcode field turns the input method off (`ImmAssociateContextEx` on Windows, Roman-only input sources on macOS).
  - #15 / #352: a project cycle in progress is committed when the main window loses the focus (macOS Cmd-Tab) or is deactivated (Windows Alt-Tab). QA: MEV-046, MEV-047, WEV-024.
  - #349: ADRs 0005-0034 backfilled from the specs and the history, with the index `docs/adr/README.md` and `candidates.md`; every ADR is in English.
- Gate 2: `docs/superpowers/reviews/2026-12-16-v0.14.0-review.md`, PASS. Three independent read-only reviews, one per area. No Blocking or Important finding.
  - Fixed in `dd93d51a`: ADR 0017's CLI growth list, the HMAC wording in `AGENTS.md` and `process.md`, the CLI groups in `CLAUDE.md`. The release documents were updated with these notes, and the `CLAUDE.md` overview now ends at v0.9.0 and points here for older releases.
  - Follow-ups (f1-f4 of the review: a removed name during a slow resolve, peer state copied per paint, the interface table read every 500 ms, `NamedHub.proved` growth) and #341 (`platform/windows/mod.rs`, now 1,646 lines).
- Gate 1: Windows and macOS (through msg), both at `85500354`; the commits after it are the QA records and docs only.
  - Windows: gates 11/11; items 582 pass / 0 fail / 0 broken / 0 skipped; tests 6972 passed / 0 failed / 10 ignored.
  - macOS: gates 11/11; items 645 pass / 0 fail / 0 broken / 0 skipped; tests 6815 passed / 0 failed / 5 ignored.
  - Recorded as `docs/qa/results/v0.14.0-{windows,macos}.json`. `qa merge` / `qa status v0.14.0`: 0 automated problems.
  - The first macOS run failed three ways, none a product defect: `messaging_cpace_relay::a_responder_with_several_ips_passes_when_dialled_on_the_one_the_initiator_used` (the Mac's ESET firewall kills LAN connections accepted by ad-hoc signed test binaries; the run was repeated with the firewall off), MSG-025 (`a_backed_up_subscriber_gets_only_the_newest_screens_after_it_resumes` stopped collecting after a one-second gap under load; `33b706f1` waits for the newest screen with a 10 s overall deadline) and the #375 pixel scenes.
  - Pixel: macOS was blessed for the first time since #357 / #375 (the settings tab row with Network, the Network tab, the Edit Project scenes, the sidebar ⚠ and the gallery modal mockups), each image checked against its backup. The Network scenes raced the app's own lookup thread, which writes `PortState::Off` to the hub on every idle turn, so the port label was `Off` or `Listening` by chance; `85500354` pins it with `test_override_named_port`, and the scenes that had been captured as `Off` were re-blessed (Windows 2, macOS 3, only the label changed by hash and by eye).
  - The 5 items that said `introduced = "v0.13.1"` now say `v0.14.0`.
- Skills: `noriba-messaging`, `noriba-terminal` and `noriba-subagent-driven-development` synced to the dotfiles copy (the sync waited for the release because `~/.claude/skills/` links there).

## v1.0.0 the first open-source release: Apache-2.0 and third-party notices (issues #362, #363), the security policy and the secret scan gate (issues #366, #364), GPU device loss (issue #397), the Windows MSIX package (issue #399), panic messages kept out of crash reports (issue #337) and fixes (issues #97, #282, #389) (2026-12-24)

Specs and plans: the `2026-12-16` (#97), `2026-12-17` (#397), `2026-12-18` (#399), `2026-12-19` (#401, dropped), `2026-12-22` (#363, #366, #405) and `2026-12-23` (#337, #364) files under `docs/superpowers/specs/` and `docs/superpowers/plans/`. Range: `d397f3f5..` the release merge (release branch `chore/release-v1.0.0`; the PRs #396, #398, #400, #403, #404, #406, #407, #409, #416, #417, #418, #419, #421, #422, #425, #427, #429 and #435 were merged to `main` before it).

- Versioning: an A bump. v1.0.0 is the version the repository is opened at; it ships what is listed here and no installer, Developer ID signing or notarization (those stay in #338; `docs/vision.md` and ADR 0015 were corrected). Both READMEs gained a "Versioning" section (#428) and say that issues are welcome and pull requests are not accepted at present (#424, the repository allows pull requests from collaborators only).
- Licence and notices (#362, #363, ADR 0045 / 0046 / 0047): noriba is under Apache-2.0 alone, copyright Tably Inc. Dependency licences are checked against an allow list (cargo-deny, the `licenses` gate) and `THIRD-PARTY-NOTICES.md` is generated (`cargo xtask notices`, cargo-about 0.9.3). The `dirs` crate is replaced by the new `noriba-dirs` crate. The tags up to v0.14.0 still contain the GPL Liberation fonts of pdf.js and both READMEs say so (#415); the cytoscape distance functions are recorded as MIT snippets (#413).
- Security (#366, #364, ADR 0048 / 0049): `SECURITY.md` (reports only through GitHub private vulnerability reporting) and `docs/security/threat-model.md`; the `secrets` gate scans the history of every local ref with gitleaks and an exact-match allow list. The full QA run now has 13 gates.
- Crash reports (#337, ADR 0050; ADR 0014 narrowed): the panic hook records a panic message only when it is a compile-time text. **Crash reports written by v0.14.0 and older can still hold a full panic message**; delete old reports before sharing the folder.
- GPU device loss on Windows (#397, ADR 0043): the DirectComposition device no longer depends on the D3D device and `D2dBackend` rebuilds a lost device itself (the WebView tree is kept, WARP is the fallback), paced by `DeadlineKind::DeviceRecovery`. QA: RENDER-040..044.
- Windows MSIX (#399, ADR 0044): `cargo xtask bundle` builds a full-trust MSIX signed with a self-signed development certificate; toasts are activated through a COM activator. QA: BUNDLE-017..027, OSNOTIFY-018, OSNOTIFY-019.
- Fixes:
  - #97: creating or deleting a project while a project cycle is in progress restarts the cycle. QA: SIDEBAR-043.
  - #282 (found by chasing a "flaky" test; PR #435 and `6c20d8d9`): on Windows, "Clear browser data" could leave a page blank or bring an old page back. With no page open the clear runs through a throwaway controller, and a page opened meanwhile starts a clear of its own; when the page's clear finished first the older one reloaded the page in the middle of its first navigation. A held first page is now released only when no clear is in flight, and the reload after a clear navigates again to a page that has not committed (`reload_after_clear`). When that navigation commits no document (a download, a 204) the document shown is reloaded then (`reload_owed`), so no document that ran with the old session stays. QA: BROWSER-064.
  - #389: the message pumps of the Windows test harness dispatched until the queue was empty; a queue that never ran dry kept a test from its 30 s deadline (a binary once ran for 8 hours). They stop after 250 ms per call. QA: BROWSER-065. The entry is gone from "Known Test Problems" in `CONTRIBUTING.md` (the list itself came with #420).
- Documents and tooling: the manual QA checklists are archived and `docs/` has a map (#402); the README screenshot can be staged again with `cargo xtask screenshot` (#405); the General project stays local-only and its passcode spec is marked as dropped (#401).
- Gate 2: `docs/superpowers/reviews/2026-12-24-v1.0.0-review.md`, PASS. Three independent read-only reviews, one per area. No Blocking finding; the document findings are fixed or accepted (d1-d7), the code findings are the follow-ups #430-#434.
- Gate 1: Windows at `6c20d8d9`, macOS (through msg) at `0e50ce4e`, which differs from it only by the Windows record; the commits after them are the QA records and docs only.
  - Windows: gates 13/13; items 611 pass / 0 fail / 0 broken / 0 skipped; tests 7215 passed / 0 failed / 8 ignored.
  - macOS: gates 13/13; items 668 pass / 0 fail / 0 broken / 0 skipped; tests 6989 passed / 0 failed / 5 ignored.
  - Recorded as `docs/qa/results/v1.0.0-{windows,macos}.json`. `qa merge` / `qa status v1.0.0`: 0 automated problems.
  - Both OSes had passed once before (Windows at `ef77ac1e`, macOS at `fd28c0f7`). Three later Windows runs then each failed one `browser_windows` `downloads::*` test, a different one each time; that was #282, and the release waited for its cause. A first guess (GPU load) was wrong: the run failed again with the GPU idle.
  - One run of both OSes at the same time (`8330fe2e`) failed `messaging_loopback::a_host_with_another_passcode_is_never_delivered_to` on both, and `messaging_mirror_slots::a_watcher_reconnects_with_its_ticket_through_a_full_normal_tier` on Windows; run one after the other, both passed. The likely cause, not confirmed, is that the messaging tests of two hosts on one LAN see each other. Run Gate 1 on one OS at a time.
  - Builds ran with `CARGO_BUILD_JOBS=4` while other programs held most of the memory; with about 3 GB free a background run was stopped by the harness.
  - The items that said `introduced = "v0.14.1"` or `"v0.15.0"` now say `v1.0.0` (39 items carry it).

## v1.1.0 messages wait while a person types (issue #438), edit keys in the remote reply panel (issue #452), the noriba-cli sandbox hint and guide (issues #444, #445, #450) and fixes (issues #442, #31, #32, #33) (2026-12-31)

Specs and plans: the `2026-12-28` (#444), `2026-12-29` (#31, #32, #33, #452) and `2026-12-30` (#438) files under `docs/superpowers/specs/` and `docs/superpowers/plans/`; spike `docs/superpowers/spikes/2026-12-30-issue-438-typing-hold-spike.md`. Range: `ac75adef..` the release merge (release branch `chore/release-v1.1.0`; the PRs #443, #448, #449, #451, #453, #457, #458, #459, #463, #465 and #466 were merged to `main` before it).

- Versioning: a B bump (functional changes). The three versioned crates (`noriba-gui`, `noriba-messaging`, `noriba-viewer`) go from 1.0.0 to 1.1.0.
- Messages wait while a person types (#438, ADR 0051; notes added to ADR 0004, 0023 and 0027): in a terminal whose program reports OSC 7501, a message delivered through `noriba-cli msg` is held while the terminal has unfinished input, so it is no longer pasted into a half-typed prompt. `Session` keeps an input ledger: any write other than a bare Enter is unfinished input, and an Enter counts as a submit only when OSC 7501 reports working within 1 s (or the program is already working). A hold ends at the confirmed submit, 3 minutes after the last input, at the eighth queued delivery or 128 KiB of queued text, or at a click on `Deliver`. A message still held when its program ends stays parked until `Deliver` or until OSC 7501 starts again. The main header shows an hourglass and a `Deliver` pill, the sidebar row and the preview card show the hourglass mark. A viewer's own keys do not hold that viewer's text reply. A terminal without OSC 7501 behaves as before. QA: MSG-193..200, MARKS-012.
  - Known limits (spec section 5.8): an Enter that submits an exit command while the agent is working releases the hold, and the message is then pasted into the quitting agent and lost (seen in the macOS look; kept as a limit); the pile-up rule is not checked again when a parked queue with eight or more deliveries is released by OSC 7501 starting again; a key sent from another PC's reply panel puts text on the line like local input does.
  - Look with real agents (MSG-199, manual): done with Claude Code 2.1.358 on Windows and macOS. Not run: Codex, agy (with its `state=clear` row), and the row for a reply from another PC's panel after Esc. Not confirmed: the row for quitting the agent with a message held on Windows, and the row for a permission dialog answered with one key on macOS.
- Edit keys in the remote reply panel (#452): Backspace, Delete, Home and End join the panel's keys (sixteen in all, in two rows from a 520 px panel and three below it). They are sent only to a peer at 1.1.0 or later (`app_version` of the handshake); for an older peer the four are greyed and the status line says why. QA: MSG-189..192.
- noriba-cli inside an agent's sandbox (#444, #445, #450): when a permission error keeps noriba-cli from reaching noriba before its request was written, it adds one line saying that a sandbox may be the reason, with the address of the new guide `docs/guide/{en,ja}/sandbox.md`; the WSL script prints the same line when no Windows program can start. The guide covers Claude Code, Codex CLI (with the saved-rule method) and Antigravity CLI. QA: VIEW-082..085.
- Fixes:
  - #442: in WSL, noriba-cli started with a terminal as stdin (as Antigravity CLI does) never returned; the script now gives the exe `/dev/null` and sets `NORIBA_CLI_STDIN_TTY=1`. QA: VIEW-079..081.
  - #31: a PDF reload that reaches the page while an open with a position is still loading keeps that page and zoom. QA: VIEW-086.
  - #32: a `TypeError` thrown by pdf.js's `getDocument` call itself is reported as a PDF open error (it was taken for a stale version and shown as nothing). QA: VIEW-087.
  - #33: a PDF annotation popup pinned with Enter takes pointer events. QA: VIEW-088.
- Documents and tooling: both READMEs say how `Shift` gives the mouse back to noriba inside mouse-tracking apps (drag selects, right click pastes, the wheel scrolls; #439, text only) and describe the input hold; the SDD model catalog was refreshed (#463); `CLAUDE.md` and the Gate 1 rule no longer carry per-release test counts.
- Gate 2: `docs/superpowers/reviews/2026-12-31-v1.1.0-review.md`, PASS. Three independent read-only reviews, one per area. One Blocking document finding (d1: MSG-198 linked a Windows-only test for both OSes; the test moved to the new Windows-only MSG-200) and one Important (d2: the READMEs did not mention the input hold) were fixed in `23137ce6`; no code changed at release time. The code findings (m1, m3, v1-v4 and three test files over 1,000 lines) are follow-up candidates listed in the review.
- Gate 1: macOS (through msg) at `ce94e656`, Windows at `29ed169b`, which differs from it only by the macOS record; the commits after them are the QA records and docs only.
  - Windows: gates 13/13; items 631 pass / 0 fail / 0 broken / 0 skipped; tests 7368 passed / 0 failed / 8 ignored.
  - macOS: gates 13/13; items 684 pass / 0 fail / 0 broken / 0 skipped; tests 7142 passed / 0 failed / 5 ignored.
  - Recorded as `docs/qa/results/v1.1.0-{windows,macos}.json`. `qa merge` / `qa status v1.1.0`: 0 automated problems.
  - Windows was recorded twice. The first record (`14fbda7f`, the same counts) was followed by a docs commit (`ce94e656`, `CLAUDE.md` and `.agents/rules/process.md`) before macOS ran, and `qa merge` refused the pair: "windows and macos results come from different code". Windows was run again at `29ed169b`. After the first record of a release, commit nothing but QA records until both OSes are recorded.
  - Pixel baselines were blessed on both OSes after looking at the images: `widgets-t1`..`t8` changed (the reply panel samples of #452 and the held-message samples of #438 made the widgets page longer) and `widgets-t9` is new; every other gallery image and all 72 `pixel-gui` scenes were identical to the baselines of 2026-12-16.
  - An unrecorded Windows run before the first record (7366 passed / 2 failed) had two failures. `app::about::tests::embedded_commit_is_a_prefix_of_git_head` failed because a commit was made during the run (an operating mistake: do not commit during a run). `messaging::mirror_watch::session_tests::a_cutover_ends_the_session_and_no_handshake_follows` timed out once ("timed out waiting for the watcher closing"); its code is unchanged since v1.0.0, it passed 12 times alone, 3 times with the whole messaging lib, and in both recorded Windows runs. The cause is not confirmed.
  - The ten items that said `introduced = "v1.0.1"` now say `v1.1.0` (23 items carry it).

## Unreleased / Next Release
