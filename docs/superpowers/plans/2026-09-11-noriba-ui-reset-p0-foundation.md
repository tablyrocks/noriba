# noriba UI Reset — Phase 0 (土台整備) Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** UI リセット (v0.3.0〜v0.3.2) の全 Phase が乗る土台を先に整える。**現行 UI の見た目は変えない**まま、後続 Phase (P1 Gallery + Primitives 以降) に必要な内部構造 (WM_PAINT 一本化 / アニメ tick thread / panic hook / DispatchOp 拡張 / taffy 導入) を導入する。

**Architecture:** spec v2 (`2026-09-11-noriba-ui-architecture-decision.md`) §5 の Step 1〜5 に対応。既存の `WakeFn` + `PostMessage` pattern を維持しつつ、直接 `render()` 呼び出しを `InvalidateRect` 経由に置き換え、アニメ tick は blink tick と同じ形の専用スレッド + `WM_NORIBA_ANIM_TICK` で実装。IME routing は `WidgetId::MainTerminal` 固定の間接化層を挟んで P3 以降に備える。

**Tech Stack:** Rust 1.98.1 / edition 2024 / `windows = "=0.62.2"` / Direct2D / DirectWrite / ConPTY / IMM32 / 新規: `taffy = "0.9"` (Flexbox layout engine)。触るのは主に `noriba-gui` の `main.rs` / `window.rs` / `app.rs`。他 crate (`noriba-render` / `noriba-terminal` / `noriba-pty` / `noriba-input`) は変更なし。

**Spec:** [`docs/superpowers/specs/2026-09-11-noriba-ui-reset-design.md`](../specs/2026-09-11-noriba-ui-reset-design.md)

## Global Constraints

- Rust edition 2024、rustc **1.98.1** (`rust-toolchain.toml` で pin、ADR 0002 準拠)
- `windows = "=0.62.2"` に固定 (workspace root、ADR 0002 準拠)
- **現行 UI の外観・挙動を変更しない** — 本 Phase の deliverable は「内部構造の入れ替えのみ」。ユーザーからは何も変わって見えない
- Windows-specific コードは `#[cfg(target_os = "windows")]` gate を維持
- `noriba-terminal` / `noriba-input` は OS 非依存を維持 (`windows` クレート依存を持ち込まない)
- Feature 実装は専用 branch `feature/ui-reset-p0-foundation` で開発 → PR で main へ (memory: `feedback_feature_branch_workflow.md`)
- 各タスク末尾で以下 3 コマンドが緑:
  - `cargo test --workspace`
  - `cargo fmt --all --check`
  - `cargo clippy --workspace -- -D warnings`
- clippy warnings は errors 扱い (`-D warnings`)
- コミットメッセージは英語 1 行、Conventional Commits スタイル (`refactor(gui):`, `feat(gui):`, `chore(deps):`)
- 各タスクは 1 個の logical unit として commit、TDD 可能な箇所は先にテスト
- **完了時に手動 QA 実施** (`docs/manual-qa-v0.3.0-rc.0.md` を新設、Task 6 で執筆)

---

## File Structure

**新規作成:**

- `crates/noriba-gui/src/animation.rs` — `AnimationState` / `HoverAnim` 等のアニメ管理 (Task 2 & 3)
- `crates/noriba-gui/src/widget_id.rs` — `WidgetId` enum の定義 (Task 4)
- `crates/noriba-gui/src/layout.rs` — taffy 統合 scaffold (Task 5)
- `docs/manual-qa-v0.3.0-rc.0.md` — 手動 QA チェックリスト (Task 6)

**変更:**

- `crates/noriba-gui/src/main.rs` — `Runner` の全 handler で `self.render()` → `self.invalidate()` へ (Task 1)、`main()` に panic hook (Task 3)、アニメ tick thread の spawn (Task 2)
- `crates/noriba-gui/src/window.rs` — `WM_NORIBA_ANIM_TICK` 定数追加 (Task 2)、`DispatchOp::WidgetImeComposition` variant 追加 (Task 4)、`WindowHandler` trait に `on_anim_tick` 追加 (Task 2)、既存 IME 経路を `focused_widget` 経由に (Task 4)
- `crates/noriba-gui/src/lib.rs` (or `main.rs` で mod 宣言) — 新モジュール `animation`, `widget_id`, `layout` の追加
- `Cargo.toml` (workspace root) — `taffy = "0.9"` を `[workspace.dependencies]` に追加 (Task 5)
- `crates/noriba-gui/Cargo.toml` — `taffy = { workspace = true }` を追加 (Task 5)

---

## Task 1: `WM_PAINT` 一本化 — 全 handler で `render()` → `invalidate()` へ

### 目的

現状 `Runner`の多くの handler (`on_key_down` / `on_char` / `on_resize` / `on_ime_*` / `on_wheel` / `on_dpi_changed`) が **同期的に `self.render()` を呼んでいる**。これを `self.invalidate()` (= `InvalidateRect` + WM_PAINT 経由) に置き換え、**render の実行経路を `on_paint` だけ** に統一する。

これにより:
- OS モーダルループ (`IFileDialog::Show` / `MessageBoxW` / `TrackPopupMenu`) 開催中でも WM_PAINT は届き続けるので背景が固まらない (spec v2 §3-2)
- 複数のイベントが 1 フレーム内で来た時、WM_PAINT が coalesce され余分な描画を避けられる
- 描画コストの一元管理 (sync watchdog / 将来の profiling) が容易に

**Files:**
- Modify: `crates/noriba-gui/src/main.rs:131-349` (`Runner impl WindowHandler`)
- No new files

**Interfaces:**
- Consumes: 既存 `Runner::invalidate` (`main.rs:354-358`)、既存 `Runner::render` (`main.rs:367-375`)、既存 `WindowHandler` trait (`window.rs:53`)
- Produces: 変更後の `Runner impl WindowHandler` は render を `on_paint` からのみ呼ぶ形に。他 handler は `invalidate` のみ

### Steps

- [ ] **Step 1: 現状の `self.render()` 呼び出し箇所を grep で列挙**

Run:
```powershell
cd C:\Users\yoichiro\projects\noriba
```

Then use Grep:
- Pattern: `self\.render\(\)`
- Path: `crates/noriba-gui/src/main.rs`

Expected: 以下 8 箇所ヒット (approximate lines):
- `on_paint` (line 132) — **これは残す** (WM_PAINT 一本化の目的地)
- `on_key_down` paste path (line 139)
- `on_key_down` normal path (line 171)
- `on_char` (line 190)
- `on_resize` (line 195)
- `on_ime_*` は既に `invalidate()` を使っているので該当なし
- 他 handler で `render()` を呼んでる箇所

各行番号を控えておく。

- [ ] **Step 2: `on_key_down` paste path を変更**

`main.rs:139` の

```rust
        if is_paste_shortcut(vk, mods) {
            self.swallow_next_char = true;
            if let Some(text) = clipboard::read_text(self.hwnd) {
                self.app.paste(&text);
                self.render();          // ← ここ
            }
            return;
        }
```

を以下に変更:

```rust
        if is_paste_shortcut(vk, mods) {
            self.swallow_next_char = true;
            if let Some(text) = clipboard::read_text(self.hwnd) {
                self.app.paste(&text);
                self.invalidate();      // ← 変更後: WM_PAINT 経由で render を呼ぶ
            }
            return;
        }
```

- [ ] **Step 3: `on_key_down` normal path (VK dispatch) を変更**

`main.rs:169-172` の

```rust
        if let Some(ev) = vk_to_key_event(vk, mods) {
            self.app.handle_key(ev);
            self.render();              // ← ここ
        }
```

を以下に変更:

```rust
        if let Some(ev) = vk_to_key_event(vk, mods) {
            self.app.handle_key(ev);
            self.invalidate();
        }
```

- [ ] **Step 4: `on_char` を変更**

`main.rs:188-191` の

```rust
        if let Some(ev) = char_to_key_event(scalar, 0) {
            self.app.handle_key(ev);
            self.render();              // ← ここ
        }
```

を以下に変更:

```rust
        if let Some(ev) = char_to_key_event(scalar, 0) {
            self.app.handle_key(ev);
            self.invalidate();
        }
```

- [ ] **Step 5: `on_resize` を変更**

`main.rs:193-196` の

```rust
    fn on_resize(&mut self, w: u32, h: u32) {
        self.app.resize(w, h);
        self.render();                  // ← ここ
    }
```

を以下に変更:

```rust
    fn on_resize(&mut self, w: u32, h: u32) {
        self.app.resize(w, h);
        self.invalidate();
    }
```

- [ ] **Step 6: 他に残っている `self.render()` を grep で最終確認**

Run:
- Pattern: `self\.render\(\)`
- Path: `crates/noriba-gui/src/main.rs`

Expected: **`on_paint` の 1 箇所だけ**が残る。`Runner::render` メソッド自体は残す (呼び出し元は `on_paint` のみ)。他にヒットする箇所があれば同様に `invalidate()` に置き換える。

- [ ] **Step 7: ビルド確認**

Run: `cargo build --workspace`
Expected: エラーなし

- [ ] **Step 8: 既存 test suite を実行**

Run:
```powershell
cargo test --workspace
cargo fmt --all --check
cargo clippy --workspace -- -D warnings
```

Expected: 全部緑

- [ ] **Step 9: 手動 QA — `cargo run -p noriba-gui` で起動して現行 UI が動作することを確認**

チェック項目:
- [ ] noriba を起動して PowerShell プロンプトが表示される
- [ ] 文字入力してエコーが表示される
- [ ] Enter でコマンド実行、出力が描画される
- [ ] ウィンドウリサイズしてリフローする
- [ ] Ctrl+Shift+V でペーストできる
- [ ] Ctrl+Shift+C でコピーできる
- [ ] IME (日本語) で `よういちろう` → `洋一郎` の変換が動く

一つでも regression があれば Step 2-6 の変更を見直し、修正してから再テスト。

- [ ] **Step 10: コミット**

```powershell
git checkout -b feature/ui-reset-p0-foundation
git add crates/noriba-gui/src/main.rs
git commit -m "refactor(gui): route Runner handlers through invalidate() to unify paint via WM_PAINT"
```

---

## Task 2: アニメ tick thread + `WM_NORIBA_ANIM_TICK`

### 目的

将来 (P2 以降) の hover fade / gradient bar 出現アニメ / splitter drag 中の連続再描画のためのインフラを、blink tick と同じ pattern (専用スレッド + `PostMessage`) で先に導入する。**現時点でアニメーションは 1 個もない**が、`AnimationState::is_active()` が常に false を返すだけの scaffold を用意し、P2 以降で個別のアニメを差し込む形にする。

**Files:**
- Create: `crates/noriba-gui/src/animation.rs` (~120 LOC)
- Modify: `crates/noriba-gui/src/window.rs:152-172` (WM_NORIBA_* 定数の追加、WindowHandler trait 拡張、event loop に anim tick スレッド起動)
- Modify: `crates/noriba-gui/src/main.rs:1-10` (mod animation; 追加)、`main.rs:131` (`Runner` に `on_anim_tick` 実装追加)

**Interfaces:**
- Consumes: 既存 `PostMessageW(hwnd, WM_NORIBA_BLINK, ...)` pattern (`window.rs:349-380` あたり)
- Produces:
  - `pub const WM_NORIBA_ANIM_TICK: u32 = WM_APP + 3;` (window.rs)
  - `pub struct AnimationState { ... }` with `pub fn is_active(&self) -> bool` (animation.rs) — P0 では常に `false`
  - `pub fn tick(&mut self, now: Instant)` (animation.rs) — P0 では no-op
  - `WindowHandler::on_anim_tick(&mut self)` メソッド追加 (window.rs, Runner が実装)

### Steps

- [ ] **Step 1: `animation.rs` に AnimationState scaffold を作成 + unit test**

Create `crates/noriba-gui/src/animation.rs`:

```rust
//! Animation state machine for widget-level continuous updates
//! (hover fade, gradient bar fade-in, splitter drag) driven by a
//! dedicated tick thread that posts WM_NORIBA_ANIM_TICK.
//!
//! Phase 0 scaffold — no animations exist yet, so `is_active` always
//! returns false and `tick` is a no-op. Later Phases will populate
//! `hovers`, `gradient_bars`, etc.

use std::time::Instant;

#[derive(Debug, Default)]
pub struct AnimationState {
    // Placeholder: Phase 2+ will add e.g.:
    //   hovers: HashMap<WidgetId, HoverAnim>,
    //   gradient_bars: HashMap<TerminalId, GradientBarAnim>,
    // For P0 the struct is intentionally empty — the API surface
    // exists so the tick thread + wnd_proc + Runner path is fully
    // wired end-to-end.
}

impl AnimationState {
    pub fn new() -> Self {
        Self::default()
    }

    /// True while any animation needs periodic ticks. The tick thread
    /// sleeps on a condvar when this returns false to save battery.
    pub fn is_active(&self) -> bool {
        false
    }

    /// Advance all active animations by the elapsed time since last tick.
    /// No-op for Phase 0.
    pub fn tick(&mut self, _now: Instant) {}
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn new_animation_state_is_inactive() {
        let s = AnimationState::new();
        assert!(!s.is_active());
    }

    #[test]
    fn tick_on_inactive_state_is_noop() {
        let mut s = AnimationState::new();
        s.tick(Instant::now());
        assert!(!s.is_active());
    }
}
```

- [ ] **Step 2: `animation.rs` のテストが通ることを確認**

Run: `cargo test -p noriba-gui animation`
Expected: 2 tests PASS

- [ ] **Step 3: `main.rs` に `mod animation;` を追加**

`main.rs:2-10` の mod 宣言ブロックに追加 (アルファベット順):

```rust
mod animation;
mod app;
mod cli;
mod clipboard;
mod composition;
mod input;
mod session;
mod wheel;
mod window;
```

- [ ] **Step 4: `window.rs` に `WM_NORIBA_ANIM_TICK` 定数を追加**

`window.rs:152-172` あたり (`WM_NORIBA_BLINK` の直後) に追加:

```rust
/// Animation tick, posted from a dedicated background thread while
/// `AnimationState::is_active()` returns true. Same PostMessage
/// pattern as WM_NORIBA_BLINK for the same reason (SetTimer has
/// been observed to silently drop callbacks on Win11). See
/// `crates/noriba-gui/src/animation.rs` for the state machine.
pub const WM_NORIBA_ANIM_TICK: u32 = WM_APP + 3;
```

- [ ] **Step 5: `WindowHandler` trait に `on_anim_tick` メソッドを追加**

`window.rs:53` の `pub trait WindowHandler` に (適切な位置に) 以下を追加:

```rust
    /// Called from the wnd_proc's WM_NORIBA_ANIM_TICK arm. The
    /// implementer should advance its `AnimationState`, then request a
    /// repaint (typically via `InvalidateRect`). Called at most every
    /// 16ms while any animation is active.
    fn on_anim_tick(&mut self);
```

- [ ] **Step 6: `DispatchOp` enum に `AnimTick` variant を追加**

`window.rs:391` の `enum DispatchOp` に追加:

```rust
    AnimTick,
```

`window.rs:446` の `set_dispatcher::dispatch` の match に対応する arm を追加 (BlinkTick の直後、同じ形):

```rust
            DispatchOp::AnimTick => {
                h.on_anim_tick();
                None
            }
```

- [ ] **Step 7: `wnd_proc` の WM_NORIBA_ANIM_TICK arm を追加**

`window.rs:694-700` あたり (`m == WM_NORIBA_BLINK` の arm の直後) に追加:

```rust
            m if m == WM_NORIBA_ANIM_TICK => {
                // Same pattern as WM_NORIBA_BLINK — the background tick
                // thread posted this because an animation is active.
                // Bounce to the handler; it will invalidate to schedule
                // the next paint.
                call_handler(DispatchOp::AnimTick);
                LRESULT(0)
            }
```

- [ ] **Step 8: `run_event_loop` にアニメ tick thread の spawn を追加**

`window.rs:349-380` の `run_event_loop` 内、既存の blink thread spawn の直後に anim tick thread の spawn を追加。以下は既存 blink thread の pattern を踏襲した実装:

まず必要な import を `window.rs` の先頭 use 群に追加:

```rust
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::sync::Condvar;
use std::sync::Mutex;
```

(既に一部あればスキップ)

次に、tick thread と共有する wake state 用の型を導入。**注意:** アニメ tick は AnimationState と直接同期する必要があるが、`AnimationState` は Runner 内にある。P0 では簡略化のため「**常に 16ms tick を回さず、Runner から明示的に wake する API** を用意しておく」形にする。以下のグローバル state を `window.rs` に持たせる:

```rust
// window.rs, module-level (near WM_NORIBA_ANIM_TICK definition)

/// Wake state for the animation tick thread. The thread spawned by
/// `run_event_loop` sleeps on the condvar until `awake` becomes true;
/// while awake it posts WM_NORIBA_ANIM_TICK every 16ms.
/// Runners set this via `set_anim_tick_awake` when their
/// `AnimationState::is_active()` transitions.
static ANIM_TICK_WAKE: (Mutex<bool>, Condvar) = (Mutex::new(false), Condvar::new());

pub fn set_anim_tick_awake(awake: bool) {
    let (lock, cvar) = &ANIM_TICK_WAKE;
    let mut state = lock.lock().unwrap();
    *state = awake;
    if awake {
        cvar.notify_all();
    }
}

fn anim_tick_thread_body(hwnd_isize: isize) {
    let (lock, cvar) = &ANIM_TICK_WAKE;
    loop {
        // Sleep until awake
        {
            let state = lock.lock().unwrap();
            let _guard = cvar.wait_while(state, |awake| !*awake).unwrap();
        }
        // While awake: post WM_NORIBA_ANIM_TICK every 16ms.
        loop {
            std::thread::sleep(std::time::Duration::from_millis(16));
            let state = lock.lock().unwrap();
            if !*state {
                break; // back to outer sleep
            }
            drop(state);
            unsafe {
                let hwnd = HWND(hwnd_isize as *mut _);
                let _ = PostMessageW(
                    Some(hwnd),
                    WM_NORIBA_ANIM_TICK,
                    WPARAM(0),
                    LPARAM(0),
                );
            }
        }
    }
}
```

**注意 (Windows-rs 0.62.2 の HWND):** `HWND` は `*mut c_void` の newtype。`isize` 経由の cross-thread 送信は現行 `WakeFn` pattern (`app.rs`) が既に採用しているので同じ形。

`run_event_loop` の body 冒頭 (blink thread spawn の直後) に anim thread の spawn:

```rust
    // Anim tick thread: mirrors blink thread but wakes on demand via
    // set_anim_tick_awake(true). Sleeps on a condvar otherwise.
    let hwnd_isize_for_anim = hwnd.0 as isize;
    let _anim_handle = std::thread::spawn(move || {
        anim_tick_thread_body(hwnd_isize_for_anim);
    });
```

- [ ] **Step 9: `Runner` に `on_anim_tick` の実装を追加**

`main.rs:131-349` の `impl WindowHandler for Runner` の中、既存の `on_blink_tick` の直後に追加:

```rust
    fn on_anim_tick(&mut self) {
        // Advance any active animations, then invalidate so the next
        // WM_PAINT re-renders their new state. Phase 0 scaffold — this
        // is currently a no-op since `AnimationState::is_active()`
        // always returns false, but the plumbing is in place so P2+
        // can start adding real animations by only touching
        // `animation.rs`.
        self.app.animations_mut().tick(std::time::Instant::now());
        self.invalidate();
    }
```

- [ ] **Step 10: `App` に `animations` フィールドと `animations_mut` accessor を追加**

`app.rs` の `pub struct App` に (適切な場所に、後方) フィールド追加:

```rust
    /// Widget-level animation state (hover fade, gradient bars, etc.).
    /// Phase 0 scaffold — empty struct that always reports inactive.
    animations: crate::animation::AnimationState,
```

`App::new` 内で初期化:

```rust
        // In App::new (near where other fields are initialized):
        animations: crate::animation::AnimationState::new(),
```

`impl App` に accessor を追加:

```rust
    pub fn animations_mut(&mut self) -> &mut crate::animation::AnimationState {
        &mut self.animations
    }
```

- [ ] **Step 11: ビルド + テスト**

Run:
```powershell
cargo build --workspace
cargo test --workspace
cargo fmt --all --check
cargo clippy --workspace -- -D warnings
```

Expected: 全部緑

- [ ] **Step 12: 手動 QA — アニメ tick thread は今は sleep したまま。regression なし**

チェック項目:
- [ ] `cargo run -p noriba-gui` で起動、現行 UI が動く
- [ ] CPU 使用率が背景で上がらない (`set_anim_tick_awake(true)` を誰も呼んでないので tick thread は wait 状態)
- [ ] Task Manager でプロセスを見て extra thread が 1 個増えていることを確認 (blink + anim tick + PTY reader)

- [ ] **Step 13: コミット**

```powershell
git add crates/noriba-gui/src/animation.rs \
        crates/noriba-gui/src/main.rs \
        crates/noriba-gui/src/window.rs \
        crates/noriba-gui/src/app.rs
git commit -m "feat(gui): add animation tick thread and WM_NORIBA_ANIM_TICK scaffold"
```

---

## Task 3: panic hook + `MessageBoxW`

### 目的

現状 `noriba` に panic hook 無し。panic が発生した時 (assertion failure / index out of bounds / windows API 予期しない返り値) は tracing::error 経由で stderr にログが出るが、GUI アプリなので**ユーザーには何も見えず、ウィンドウが黙って消える**。

spec v2 §3-6 の「panic 時のクラッシュ通知」を実装: `std::panic::set_hook` で hook をセット、panic 時に:
1. tracing::error でスタックトレース記録
2. `MessageBoxW` でユーザー向け通知
3. `std::process::exit(1)`

**Files:**
- Modify: `crates/noriba-gui/src/main.rs:378-411` (`main()` の先頭に panic hook を追加)

**Interfaces:**
- Consumes: `windows::Win32::UI::WindowsAndMessaging::{MessageBoxW, MB_ICONERROR, MB_TASKMODAL, MB_OK}` (windows crate)、`std::panic::set_hook`
- Produces: なし (副作用のみ)

### Steps

- [ ] **Step 1: `main.rs` に panic hook 関数を追加**

`main.rs:378` の `fn main()` の直前に helper 関数を追加:

```rust
/// Install a panic hook that logs the panic to tracing and shows a
/// MessageBoxW to the user before exiting. Without this, a GUI-only
/// panic silently kills the window with no user-facing indication.
///
/// `MB_TASKMODAL` (rather than `MB_APPLMODAL`) is chosen so the
/// dialog is modal against the panicking thread only — passing no
/// parent HWND is safe even if the window is gone. `MB_ICONERROR`
/// gives the standard error styling.
fn install_panic_hook() {
    use windows::core::PCWSTR;
    use windows::Win32::UI::WindowsAndMessaging::{
        MessageBoxW, MB_ICONERROR, MB_OK, MB_TASKMODAL,
    };

    let default_hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        // 1. Log via tracing (same as the default hook plus stderr).
        tracing::error!(panic = %info, "noriba panicked");

        // 2. Build a user-facing message. Location + payload if
        //    they're strings; otherwise a generic message.
        let payload = info
            .payload()
            .downcast_ref::<&str>()
            .copied()
            .or_else(|| {
                info.payload().downcast_ref::<String>().map(String::as_str)
            })
            .unwrap_or("<non-string panic payload>");
        let location = info
            .location()
            .map(|l| format!("{}:{}:{}", l.file(), l.line(), l.column()))
            .unwrap_or_else(|| "<unknown location>".to_string());
        let full_msg = format!(
            "noriba encountered a fatal error and must exit.\n\n\
             Location: {}\n\n\
             Details: {}",
            location, payload
        );

        // 3. UTF-16 encode for MessageBoxW.
        let msg_utf16: Vec<u16> =
            full_msg.encode_utf16().chain(std::iter::once(0)).collect();
        let title_utf16: Vec<u16> =
            "noriba - fatal error".encode_utf16().chain(std::iter::once(0)).collect();

        // 4. Show the dialog. Pass no parent HWND (None) — the
        //    window may already be in an inconsistent state.
        unsafe {
            MessageBoxW(
                None,
                PCWSTR(msg_utf16.as_ptr()),
                PCWSTR(title_utf16.as_ptr()),
                MB_OK | MB_ICONERROR | MB_TASKMODAL,
            );
        }

        // 5. Also call the default hook so tests / non-GUI runs
        //    still get the standard stderr dump.
        default_hook(info);

        // 6. Force exit. Normal panic unwinding would return control
        //    to the message loop with the window in a broken state.
        std::process::exit(1);
    }));
}
```

- [ ] **Step 2: `main()` の先頭で `install_panic_hook()` を呼ぶ**

`main.rs:378-395` の `fn main()` を開いて、tracing 初期化の**直後**に呼ぶ (tracing::error を hook 内で呼ぶので tracing 初期化が先):

```rust
fn main() -> anyhow::Result<()> {
    if let Ok(path) = std::env::var("NORIBA_TRACE_LOG") {
        // ... 既存の tracing setup ...
    } else {
        tracing_subscriber::fmt().init();
    }

    // Install panic hook now that tracing is initialized. Any panic
    // from here on gets both the tracing dump and a user-facing
    // MessageBoxW before the process exits.
    install_panic_hook();

    // ... 既存の続き (PMv2 DPI awareness etc.) ...
```

- [ ] **Step 3: ビルド + fmt/clippy**

Run:
```powershell
cargo build --workspace
cargo fmt --all --check
cargo clippy --workspace -- -D warnings
```

Expected: 全部緑

- [ ] **Step 4: panic hook の動作を手動で確認**

一時的に panic を発生させて動作確認する。`main.rs` の `main()` の末尾直前 (`run_event_loop` の呼び出し直前) に:

```rust
    // TEMPORARY: verify panic hook fires — remove before commit.
    // panic!("intentional panic for QA");
```

コメントアウト状態で置き、以下を実行:
1. `panic!(...)` 行をアンコメント
2. `cargo run -p noriba-gui`
3. **期待**: MessageBoxW ダイアログが表示され「noriba - fatal error / intentional panic for QA」が見える
4. OK ボタンでダイアログを閉じるとプロセスが exit(1) で終了
5. `panic!` 行を再度コメントアウト or 削除

- [ ] **Step 5: 通常起動での regression 確認**

Run: `cargo run -p noriba-gui`
Expected: 起動して通常動作 (panic hook は set されるだけで動作は変わらない)

- [ ] **Step 6: test 実行**

Run: `cargo test --workspace`
Expected: 全 test 緑

Note: panic hook を set しても panic hook を trigger する test は無い (通常 test 内では panic hook を独自に管理するため干渉なし)

- [ ] **Step 7: コミット**

```powershell
git add crates/noriba-gui/src/main.rs
git commit -m "feat(gui): install panic hook with MessageBoxW user notification"
```

---

## Task 4: `WidgetId` + `App::focused_widget` + `DispatchOp::WidgetImeComposition` routing

### 目的

spec v2 §3-5 の間接化を導入。**P0 時点では `WidgetId::MainTerminal` 固定** で、既存 IME 経路を widget_id 付き dispatch に切り替える。P3 で複数 widget が並ぶ時に、この間接化がそのまま活きる。

具体的には:
- `WidgetId::MainTerminal` variant のみを持つ enum を先に定義 (P3 で拡張)
- `App::focused_widget: WidgetId` フィールド、初期値 `WidgetId::MainTerminal`
- `DispatchOp::WidgetImeComposition { widget_id, text, attrs, cursor_wchar }` 追加
- `wnd_proc` の `WM_IME_COMPOSITION` 処理を widget_id 付き dispatch へ (widget_id は `App::focused_widget()` から取る)
- `Runner::on_ime_composition` は `widget_id == WidgetId::MainTerminal` なら既存 `App::update_composition` に forward、それ以外は panic (P0 で MainTerminal 以外は存在しないから) or noop + warning

**Files:**
- Create: `crates/noriba-gui/src/widget_id.rs` (~30 LOC)
- Modify: `crates/noriba-gui/src/main.rs:1-10` (`mod widget_id;`)、`main.rs:208-211` (`on_ime_composition` 内容)
- Modify: `crates/noriba-gui/src/window.rs:391-433` (`DispatchOp::WidgetImeComposition` variant 追加)、`window.rs:53-...` (`WindowHandler::on_ime_composition` の signature 拡張 or 新規メソッド追加)
- Modify: `crates/noriba-gui/src/app.rs` (`App::focused_widget` フィールド + accessor)

### Steps

- [ ] **Step 1: `widget_id.rs` を作成 + unit test**

Create `crates/noriba-gui/src/widget_id.rs`:

```rust
//! Identifiers for widgets that participate in IME / focus / hit-test
//! routing. Phase 0 only defines `MainTerminal` since the current UI
//! has a single interactive surface — later Phases will add variants
//! for the sidebar's edit fields, project rename inline input, etc.

/// A widget within noriba's UI that can receive input events and
/// keyboard focus. Values are stable across the app's lifetime so
/// event streams can be tagged (`DispatchOp::WidgetImeComposition`
/// carries one). Compared for equality only — no ordering meaning.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum WidgetId {
    /// The main terminal canvas — currently the only IME-consuming
    /// widget. Every keystroke and every IME composition flows here
    /// while it's focused.
    MainTerminal,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn main_terminal_equals_itself() {
        assert_eq!(WidgetId::MainTerminal, WidgetId::MainTerminal);
    }

    #[test]
    fn widget_id_is_copy() {
        // Compile-time check via mem::swap on a Copy value — this
        // regression-guards against accidentally making WidgetId non-Copy.
        let a = WidgetId::MainTerminal;
        let _b = a;
        let _c = a; // Still usable after being copied
    }
}
```

- [ ] **Step 2: test 実行**

Run: `cargo test -p noriba-gui widget_id`
Expected: 2 tests PASS

- [ ] **Step 3: `main.rs` に `mod widget_id;` を追加**

`main.rs:2-10` の mod 宣言に追加 (alphabetical 順):

```rust
mod animation;
mod app;
mod cli;
mod clipboard;
mod composition;
mod input;
mod session;
mod wheel;
mod widget_id;
mod window;
```

- [ ] **Step 4: `App` に `focused_widget` フィールドと accessor を追加**

`app.rs` の `pub struct App` に:

```rust
    /// Which widget currently receives keyboard events (and IME
    /// compositions). Phase 0 always == WidgetId::MainTerminal since
    /// no other IME-consuming widgets exist yet.
    focused_widget: crate::widget_id::WidgetId,
```

`App::new` 内で初期化:

```rust
        focused_widget: crate::widget_id::WidgetId::MainTerminal,
```

`impl App` に accessor:

```rust
    pub fn focused_widget(&self) -> crate::widget_id::WidgetId {
        self.focused_widget
    }
```

- [ ] **Step 5: `window.rs` に `WidgetId` を re-export**

`window.rs` の use 群の後で:

```rust
pub use crate::widget_id::WidgetId;
```

- [ ] **Step 6: `DispatchOp` に `WidgetImeComposition` variant を追加**

`window.rs:391-433` の `enum DispatchOp` に:

```rust
    /// IME composition update targeted at a specific widget. In Phase 0
    /// the widget_id is always `WidgetId::MainTerminal`, but the
    /// variant carries the id explicitly so P3+ can route to sidebar
    /// inline edit fields etc. Payload is identical to the legacy
    /// `ImeComposition` variant.
    WidgetImeComposition {
        widget_id: WidgetId,
        text: String,
        attrs: Vec<u8>,
        cursor_wchar: usize,
    },
```

**注意:** 既存の `ImeComposition { text, attrs, cursor_wchar }` variant はそのまま残す (レガシー経路として使う場合があるので削除しない、P3 で削除検討)。

- [ ] **Step 7: `WindowHandler` trait に `on_widget_ime_composition` を追加**

`window.rs:53-...` の `pub trait WindowHandler` に:

```rust
    /// Widget-scoped IME composition update. Called instead of
    /// `on_ime_composition` when the wnd_proc has a valid focused
    /// widget id available. The handler routes based on `widget_id`;
    /// in Phase 0 the only value is `WidgetId::MainTerminal` and
    /// implementations forward to their existing composition path.
    fn on_widget_ime_composition(
        &mut self,
        widget_id: WidgetId,
        text: String,
        attrs: Vec<u8>,
        cursor_wchar: usize,
    );
```

- [ ] **Step 8: `set_dispatcher::dispatch` の match に arm を追加**

`window.rs:446` の `dispatch<H>` の match で、既存の `DispatchOp::ImeComposition { ... }` arm の直後に:

```rust
            DispatchOp::WidgetImeComposition {
                widget_id,
                text,
                attrs,
                cursor_wchar,
            } => {
                h.on_widget_ime_composition(widget_id, text, attrs, cursor_wchar);
                None
            }
```

- [ ] **Step 9: `wnd_proc` の `WM_IME_COMPOSITION` 処理を widget_id 付き dispatch に切り替え**

`window.rs:846` あたりの `WM_IME_COMPOSITION` 処理を、既存 `DispatchOp::ImeComposition` の発行から `DispatchOp::WidgetImeComposition` に置き換える。widget_id を取るために、`Runner` から現在の focused widget を問い合わせる新しい `DispatchOp::QueryFocusedWidget` を導入するか、または wnd_proc が直接 `WidgetId::MainTerminal` を hardcode する。

**P0 では hardcode で十分** (App の focused_widget は常に MainTerminal のため)。将来 focused_widget が変わる時に `QueryFocusedWidget` 経路に切り替える (P3 以降で必要になったら)。

`window.rs:846-857` の該当箇所を以下に変更:

```rust
                if flags & GCS_COMPSTR.0 != 0 {
                    // ... (既存のパース処理そのまま: text, attrs, cursor_wchar 取得) ...

                    // Phase 0: focused widget is always MainTerminal.
                    // P3+ will query App::focused_widget() via a
                    // separate DispatchOp instead of hardcoding here.
                    call_handler(DispatchOp::WidgetImeComposition {
                        widget_id: WidgetId::MainTerminal,
                        text,
                        attrs,
                        cursor_wchar,
                    });
                }
```

**注意:** 既存の `DispatchOp::ImeComposition` 発行行は削除する (置き換えなので)。ただし `DispatchOp::ImeComposition` variant 自体は enum に残す (P3 で削除検討)。

- [ ] **Step 10: `Runner::on_widget_ime_composition` を実装**

`main.rs:208-211` の `on_ime_composition` の直後に:

```rust
    fn on_widget_ime_composition(
        &mut self,
        widget_id: window::WidgetId,
        text: String,
        attrs: Vec<u8>,
        cursor_wchar: usize,
    ) {
        // Phase 0: the only IME-consuming widget is the main terminal.
        // P3+ will route to sidebar inline edit fields etc. via this
        // match.
        match widget_id {
            window::WidgetId::MainTerminal => {
                self.app.update_composition(text, attrs, cursor_wchar);
                self.invalidate();
            }
        }
    }
```

**Note:** `on_ime_composition` (レガシー) の実装は残す。P3 で全経路が widget_id 付きに移行したら削除する。

- [ ] **Step 11: ビルド + テスト**

Run:
```powershell
cargo build --workspace
cargo test --workspace
cargo fmt --all --check
cargo clippy --workspace -- -D warnings
```

Expected: 全部緑

- [ ] **Step 12: 手動 QA — IME regression 確認**

これが P0 で **最も重要** な regression check。以下 3 IME で確認:

**IME テスト matrix:**

- [ ] **ATOK** で以下を確認:
  - `よういちろう` → 変換 → `洋一郎` → 確定
  - 変換中に `《...》` hint 表示 (`ATTR_TARGET_NOTCONVERTED`)
  - 候補ウィンドウが cursor 位置に追従
  - 推測変換 (`IMR_DOCUMENTFEED`) が動く
- [ ] **Microsoft IME** で同じ 4 項目を確認
- [ ] **Google 日本語入力** (もし利用可能なら) で同じ 4 項目を確認

**期待値:** すべて v0.2.1 リリース時と同じ挙動 (regression なし)

もし regression があれば Step 6-10 を見直す (widget_id routing で一部イベントが落ちてないか、レガシー `ImeComposition` variant 経路がまだ動いてるかどうかを確認)。

- [ ] **Step 13: コミット**

```powershell
git add crates/noriba-gui/src/widget_id.rs \
        crates/noriba-gui/src/main.rs \
        crates/noriba-gui/src/window.rs \
        crates/noriba-gui/src/app.rs
git commit -m "feat(gui): route IME composition via WidgetId::MainTerminal for future widget layer"
```

---

## Task 5: taffy 依存の追加 + layout scaffold module

### 目的

P3 で使う taffy (Flexbox layout engine) を workspace dependency として登録し、`layout.rs` に最小限の scaffold を配置する。**P0 では実際の layout tree 構築は行わない** — 依存が resolve できて、`TaffyTree` の基本 API が呼べることを確認するだけ。

**Files:**
- Modify: `Cargo.toml` (workspace root) — `[workspace.dependencies]` に `taffy = "0.9"` 追加
- Modify: `crates/noriba-gui/Cargo.toml` — `[dependencies]` に `taffy = { workspace = true }` 追加
- Create: `crates/noriba-gui/src/layout.rs` (~50 LOC)
- Modify: `crates/noriba-gui/src/main.rs:1-10` (`mod layout;`)

**Interfaces:**
- Consumes: `taffy::{TaffyTree, Style, Size, AvailableSpace, Dimension}` (external crate)
- Produces:
  - `pub struct LayoutEngine { tree: TaffyTree<()>, ... }` (layout.rs)
  - `pub fn new() -> Self`
  - `pub fn compute_placeholder(&mut self, viewport: (f32, f32))` — P0 では empty tree の compute_layout を呼ぶだけの smoke test

### Steps

- [ ] **Step 1: taffy を workspace deps に追加**

`Cargo.toml` (workspace root) の `[workspace.dependencies]` セクションに追加 (アルファベット順):

```toml
taffy = "0.9"
```

- [ ] **Step 2: noriba-gui の `Cargo.toml` に taffy を追加**

`crates/noriba-gui/Cargo.toml` の `[dependencies]` に (アルファベット順):

```toml
taffy = { workspace = true }
```

- [ ] **Step 3: taffy が resolve されるか確認**

Run: `cargo build -p noriba-gui`
Expected: `Compiling taffy v0.9.x` が出て build 成功

もし失敗した場合、taffy の MSRV (1.71 per spec v2 §1-5) は Rust 1.98.1 と互換なので、他の compile error を確認。

- [ ] **Step 4: `layout.rs` を作成 + smoke test**

Create `crates/noriba-gui/src/layout.rs`:

```rust
//! Taffy-based layout engine wrapper for noriba's widget tree.
//! Phase 0 scaffold — establishes the TaffyTree host and verifies
//! the dependency resolves and the basic API compiles. Real layout
//! tree construction for the sidebar / project header / preview
//! carousel / main terminal will land in P3 (App composition).
//!
//! See docs/superpowers/specs/2026-09-11-noriba-ui-reset-design.md
//! §4.1 for the target layout tree.

use taffy::prelude::*;

/// Owns the retained taffy tree that computes layouts for noriba's
/// widget hierarchy. Phase 0 exposes only `new` and a smoke-test
/// `compute_placeholder` — P3 will grow this to build the actual
/// 3-zone tree (Sidebar / Splitter / RightSide).
pub struct LayoutEngine {
    tree: TaffyTree<()>,
    root: NodeId,
}

impl LayoutEngine {
    /// Create a new layout engine with an empty root node (default
    /// style, no children). P3 will replace this with the actual
    /// noriba UI tree construction.
    pub fn new() -> Self {
        let mut tree = TaffyTree::new();
        let root = tree.new_leaf(Style::default()).expect("new_leaf");
        Self { tree, root }
    }

    /// Compute the layout given a viewport size. Phase 0 smoke test —
    /// just verifies compute_layout runs without panicking. P3 will
    /// use the actual result for widget rect assignment.
    pub fn compute_placeholder(&mut self, viewport_w: f32, viewport_h: f32) {
        let available = Size {
            width: AvailableSpace::Definite(viewport_w),
            height: AvailableSpace::Definite(viewport_h),
        };
        self.tree
            .compute_layout(self.root, available)
            .expect("compute_layout");
    }
}

impl Default for LayoutEngine {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn new_layout_engine_has_empty_root() {
        let engine = LayoutEngine::new();
        // The tree has exactly the root node.
        assert_eq!(engine.tree.total_node_count(), 1);
        assert_eq!(engine.tree.child_count(engine.root), 0);
    }

    #[test]
    fn compute_placeholder_does_not_panic() {
        let mut engine = LayoutEngine::new();
        engine.compute_placeholder(1280.0, 720.0);
        // If we reach here, compute_layout succeeded.
    }

    #[test]
    fn compute_placeholder_accepts_various_viewports() {
        let mut engine = LayoutEngine::new();
        engine.compute_placeholder(400.0, 300.0);
        engine.compute_placeholder(1920.0, 1080.0);
        engine.compute_placeholder(0.1, 0.1); // degenerate but valid
    }
}
```

- [ ] **Step 5: `main.rs` に `mod layout;` を追加**

`main.rs:2-10` の mod 宣言に (alphabetical 順):

```rust
mod animation;
mod app;
mod cli;
mod clipboard;
mod composition;
mod input;
mod layout;
mod session;
mod wheel;
mod widget_id;
mod window;
```

- [ ] **Step 6: test 実行**

Run: `cargo test -p noriba-gui layout`
Expected: 3 tests PASS

- [ ] **Step 7: workspace 全 test**

Run:
```powershell
cargo test --workspace
cargo fmt --all --check
cargo clippy --workspace -- -D warnings
```

Expected: 全部緑

- [ ] **Step 8: 手動 QA — 起動テスト**

Run: `cargo run -p noriba-gui`
Expected: 現行 UI が変わらず動く (LayoutEngine はまだどこからも使われていないので影響なし)

- [ ] **Step 9: コミット**

```powershell
git add Cargo.toml \
        crates/noriba-gui/Cargo.toml \
        crates/noriba-gui/src/layout.rs \
        crates/noriba-gui/src/main.rs
git commit -m "feat(gui): add taffy 0.9 dependency and LayoutEngine scaffold"
```

---

## Task 6: P0 完了検証 + 手動 QA ドキュメント作成

### 目的

Phase 0 全体の deliverable が spec §7.1 の acceptance を満たしていることを確認、次 Phase (P1) に安心して進める状態にする。

**Files:**
- Create: `docs/manual-qa-v0.3.0-rc.0.md`

**Interfaces:**
- Consumes: なし
- Produces: `docs/manual-qa-v0.3.0-rc.0.md` (以降の Phase QA 記録の雛形)

### Steps

- [ ] **Step 1: `docs/manual-qa-v0.3.0-rc.0.md` を新規作成**

Create `docs/manual-qa-v0.3.0-rc.0.md`:

```markdown
# noriba v0.3.0-rc.0 (Phase 0: 土台整備) 手動 QA

Phase 0 完了時点の manual QA チェックリスト。

**Phase 0 の deliverable (spec §7.1 P0):**
- WM_PAINT 一本化 (`self.render()` → `self.invalidate()` 化)
- アニメ tick thread + `WM_NORIBA_ANIM_TICK` scaffold
- panic hook + `MessageBoxW`
- `WidgetId` + `App::focused_widget` + `DispatchOp::WidgetImeComposition` routing
- taffy 依存追加 + `LayoutEngine` scaffold

**Acceptance (spec §7.1):**
- 現行 UI が引き続き動作
- IME regression なし (ATOK / MS-IME / Google 日本語入力)
- 全 test 緑 (`cargo test --workspace`)

---

## QA-P0.1: 起動 & 基本操作 regression

**手順:**
1. `cargo run -p noriba-gui`
2. PowerShell プロンプトが表示される
3. 何か文字を打ってエコーが出る
4. Enter でコマンド実行
5. `dir` (or `ls`) の出力が描画される
6. ウィンドウを D&D でリサイズ、レイアウトが追随
7. ✕ でアプリ終了

**期待:** すべて v0.2.1 と同じ動作 (regression なし)

**結果:** (実施日 / 結果を記入)

---

## QA-P0.2: WSL 起動 regression

**手順:**
1. `cargo run -p noriba-gui -- --shell wsl`
2. bash / zsh のプロンプトが表示される
3. `ls -la` を実行して描画
4. `htop` (or `top`) で Alt Screen TUI 動作確認
5. `q` で htop 終了、Alt Screen から primary へ復帰確認
6. `exit` で shell 終了、ウィンドウが閉じる

**期待:** すべて v0.2.1 と同じ動作

**結果:** (実施日 / 結果を記入)

---

## QA-P0.3: IME regression (P0 で最も重要)

### QA-P0.3.a: ATOK

**手順:**
1. `cargo run -p noriba-gui`
2. IME を ATOK に切替
3. `よういちろう` と入力
4. 変換中に `《...》` の hint 表示があるか確認
5. Space で変換候補を出す
6. `洋一郎` を選択 → Enter で確定
7. 確定した `洋一郎` がプロンプトに入力される

**期待:** 変換中 hint 表示 + 確定 OK

**結果:** (実施日 / 結果を記入)

### QA-P0.3.b: ATOK 推測変換 (`IMR_DOCUMENTFEED`)

**手順:**
1. `cargo run -p noriba-gui`
2. IME を ATOK、推測変換を ON
3. プロンプトに `私は` と入力・確定
4. 続けて `よ` と打つ
5. ATOK が「洋一郎」等の推測を出すか確認

**期待:** 過去に確定した文脈を ATOK が受け取って推測候補を出す

**結果:** (実施日 / 結果を記入)

### QA-P0.3.c: ATOK 候補ウィンドウ位置 (`IMR_QUERYCHARPOSITION`)

**手順:**
1. `cargo run -p noriba-gui`
2. プロンプトの先頭にカーソルを置く
3. `あいうえおかきくけこ` くらい打って変換候補を出す
4. 候補ウィンドウが cursor 位置に張り付いているか確認
5. 十分行を送ってから同じ操作、下部 cursor でも同じことを確認

**期待:** 候補ウィンドウが cursor に追従

**結果:** (実施日 / 結果を記入)

### QA-P0.3.d: Microsoft IME

**手順:** QA-P0.3.a と同じ手順、IME だけ MS-IME に

**期待:** 変換・確定は OK (推測変換や hint 表示は ATOK 固有機能なのでスキップ)

**結果:** (実施日 / 結果を記入)

### QA-P0.3.e: Google 日本語入力 (available なら)

**手順:** QA-P0.3.a と同じ手順、IME だけ Google 日本語入力に

**期待:** 変換・確定は OK

**結果:** (実施日 / 結果を記入)

---

## QA-P0.4: panic hook

**手順:**
1. Task 3 Step 4 で使った一時 panic 行を再度アンコメント
2. `cargo run -p noriba-gui`
3. `MessageBoxW` ダイアログが表示される
4. ダイアログのタイトルが "noriba - fatal error"
5. 本文に "Location: ..." と "Details: intentional panic for QA" が含まれる
6. OK ボタンを押すとプロセスが exit(1) で終了
7. panic 行を削除してコミット (実装コードには含めない)

**期待:** panic 時に MessageBoxW でユーザー通知

**結果:** (実施日 / 結果を記入)

---

## QA-P0.5: アニメ tick thread が休眠中

**手順:**
1. `cargo run -p noriba-gui`
2. Windows Task Manager でこのプロセスを開く
3. "Details" タブで CPU 使用率を観察 (30 秒くらい)
4. アイドル状態で CPU 使用率が 1% 未満

**期待:** anim tick thread は condvar で sleep しており、無駄 CPU 消費なし

**結果:** (実施日 / 結果を記入)

---

## QA-P0.6: WM_PAINT 一本化 (視覚的 smoke test)

**手順:**
1. `cargo run -p noriba-gui`
2. 何かコマンドを実行して 20 行くらい出力
3. Ctrl+Shift+PgUp でスクロールバック
4. Ctrl+Shift+PgDn で live へ復帰
5. Shift+drag で選択を作る
6. Ctrl+Shift+C でコピー
7. Ctrl+Shift+V でペースト

**期待:** すべて v0.2.1 と同じ挙動 (WM_PAINT 経由でも視覚的な遅延なし)

**結果:** (実施日 / 結果を記入)

---

## 完了判定

- [ ] QA-P0.1 〜 P0.6 すべて緑
- [ ] `cargo test --workspace` 緑
- [ ] `cargo fmt --all --check` 緑
- [ ] `cargo clippy --workspace -- -D warnings` 緑

すべて緑なら Phase 0 完了 → Phase 1 (Gallery + Primitives) に着手可。
```

- [ ] **Step 2: コミット (QA doc の雛形)**

```powershell
git add docs/manual-qa-v0.3.0-rc.0.md
git commit -m "docs: add manual QA doc for v0.3.0-rc.0 (Phase 0 foundation)"
```

- [ ] **Step 3 (実機で実施): 上記 QA-P0.1 〜 P0.6 を全部実施、結果欄を埋める**

各項目を実施し、結果欄に `2026-XX-XX / 緑 (all clear)` のように記入。regression があれば `2026-XX-XX / regression: <詳細>` と記録、修正 commit を追加してから再テスト。

- [ ] **Step 4: QA 結果コミット**

```powershell
git add docs/manual-qa-v0.3.0-rc.0.md
git commit -m "docs: record Phase 0 manual QA green (WM_PAINT unified, IME regression-free)"
```

- [ ] **Step 5: design doc §11 の v0.3.0 行を更新して P0 完了マーク**

`docs/superpowers/specs/2026-09-05-noriba-design.md` の §11 ロードマップ表の v0.3.0 行に「Phase 0 完了 (v0.3.0-rc.0)」を追記。

- [ ] **Step 6: design doc 更新コミット**

```powershell
git add docs/superpowers/specs/2026-09-05-noriba-design.md
git commit -m "docs: mark v0.3.0 Phase 0 (foundation) complete"
```

- [ ] **Step 7: PR 用に branch を push、PR body を執筆**

```powershell
git push -u origin feature/ui-reset-p0-foundation
```

その後 `gh pr create` で PR を作成。Body に P0 の scope + acceptance + QA 結果を summary で書く。

---

## 完了ラインの再確認

Phase 0 完了 = 以下すべて緑:

- ✅ Task 1: WM_PAINT 一本化 (直接 `render()` を呼ぶ handler ゼロ、`on_paint` のみが呼び出し元)
- ✅ Task 2: アニメ tick thread + `WM_NORIBA_ANIM_TICK` + `AnimationState` scaffold (P0 では sleep したまま)
- ✅ Task 3: panic hook が set され `MessageBoxW` でユーザー通知される
- ✅ Task 4: `WidgetId::MainTerminal` + `App::focused_widget` + IME が `DispatchOp::WidgetImeComposition` 経由
- ✅ Task 5: taffy 0.9 が resolve され `LayoutEngine::new()` + `compute_placeholder()` が動く
- ✅ Task 6: 手動 QA (6 セクション) 全緑、design doc 更新済

Phase 0 完了 → main に PR merge → Phase 1 (Gallery + Primitives) plan の執筆へ (writing-plans skill 再 invoke)。
