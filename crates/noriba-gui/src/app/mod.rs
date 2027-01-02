//! The application core: owns every live `Session`, the UI-routing
//! `AppState`, and the render/device/painter stack, and wires them
//! together once per frame.
//!
//! `App::render` pumps every session's PTY output, builds a fresh
//! `WidgetTree` from `AppState` plus the current viewport rect
//! (`build_widget_tree`), resizes each session in the active project to
//! that tree's `MainTerminalContainer` body rect
//! (`resize_all_project_sessions_to_layout`), then walks the tree to
//! draw it and rebuild the hit-test map (`walk_and_draw`). Input from
//! `Runner` (`platform/windows/runner.rs`) either calls an `App` method directly (keys,
//! wheel, IME) or queries `hit_test_at` and routes the result through
//! `dispatch` to resolve a `WidgetAction`.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Instant;

pub use noriba_config::BellStyle;
use noriba_config::settings::{CURRENT_SETTINGS_SCHEMA_VERSION, SettingsState};
use noriba_config::workspace::WorkspaceState;
use noriba_gallery::tokens::Palette;
use noriba_gallery::ui_fonts::UiFonts;
use noriba_render::GridPainter;
use noriba_terminal::{CursorStyle, TerminalDefaults};

#[cfg(target_os = "windows")]
pub type PlatformBackend = noriba_render::d2d::D2dBackend;

#[cfg(target_os = "macos")]
pub type PlatformBackend = noriba_render::metal::MetalBackend;

use crate::animation::AnimationState;
use crate::composition::CompositionState;
use crate::hit_test::HitTestMap;
use crate::session::Session;
use crate::shadows::PhaseShadows;
use crate::state::app_state::AppState;
use crate::state::ids::TerminalId;
use crate::state::modal::Modal;
use crate::state::shell_choice::ShellChoice;
use crate::widget_id::WidgetId;
use crate::widget_tree::WidgetTree;

#[cfg(target_os = "macos")]
use crate::platform::macos::timer::set_anim_tick_awake;
#[cfg(target_os = "windows")]
use crate::window::set_anim_tick_awake;

/// Uniform inset applied to the widget-tree viewport on every side —
/// keeps the sidebar / preview strip / main terminal container from
/// sitting flush against the window's client-area edge and gives the
/// whole app a soft margin. The leftover strip is filled by
/// `App::render`'s `Clear` with the canvas background, so no widget
/// has to know it exists.
const WINDOW_PADDING_DIP: f32 = 12.0;

mod types;
use types::dispatch_button_to_gui;
pub use types::{
    AppError, BellDispatchActions, BellFlashAnim, ClickRoute, WheelOutcome, evaluate_bell_dispatch,
    mode_for_click_count,
};
pub(crate) use types::{
    drag_button, drag_should_route_to_pty, pty_pressed_buttons, route_mouse_pure,
};

pub struct App {
    /// Every live shell session, keyed by its `TerminalId`. Exactly one
    /// entry exists in P3 Task 2 (the auto-created startup terminal);
    /// later tasks populate this as the user opens more terminals.
    sessions: HashMap<TerminalId, Session>,
    /// UI + session-routing state (spec §5.1): which project/terminal is
    /// active, sidebar/carousel bookkeeping, focus/hover. Carries no
    /// PTY/Session handles itself — those live in `sessions` above.
    state: AppState,
    /// Render backend (Direct2D on Windows, Metal on macOS) and the grid
    /// painter.
    backend: PlatformBackend,
    /// The terminal whose viewer surface the last frame declared visible:
    /// viewer focus is accepted only for it (`App::viewer_focusable`).
    viewer_declared: Option<TerminalId>,
    /// #169: the same for the browser's surface (`App::browser_focusable`).
    browser_declared: Option<TerminalId>,
    pub painter: GridPainter,
    /// Wake callback to trigger repaint on PTY activity (used across platforms).
    pub wake_fn: Option<noriba_pty::WakeFn>,
    /// Viewer watch + load thread, spawned on the first watched document.
    viewer_loader: Option<crate::viewer::watch::Loader>,
    /// Viewer documents already handed to the watch thread, as (terminal,
    /// generation). A viewer restored from workspace.toml is absent until its
    /// terminal first becomes active (`sync_viewer_activation`).
    viewer_watched: std::collections::HashSet<(TerminalId, u64)>,
    /// Test-only: when set, viewers are recorded as watched but never handed
    /// to the watch thread, so unit tests spawn no loader or file watcher.
    viewer_watch_disabled: bool,
    /// #3: clicked paths waiting for their probe thread.
    link_probes: Vec<links::LinkProbeJob>,
    /// #3: the WSL distribution of each WSL terminal, for path resolution.
    wsl_distros: links::WslDistros,
    /// #3: the hovered link and the tracking-mode existence cache.
    link_hover_state: input::links::LinkHoverState,
    /// The active terminal at the last `sync_viewer_activation`.
    viewer_last_active: Option<TerminalId>,
    /// `noriba-cli` request queue (spec §6.3), drained in Phase A.
    viewer_ipc: Option<crate::viewer::ipc::IpcServer>,
    /// v0.5.14: `noriba-cli` requests waiting for the viewer page (a PDF
    /// find / outline), answered by its message or at their deadline.
    viewer_page_requests: Vec<(messaging::ParkedTicket, crate::viewer::ipc::PendingRequest)>,
    /// How long such a request waits (`PAGE_REPLY_SECS`; tests shorten it).
    page_reply_wait: std::time::Duration,
    /// v0.5.4: one LAN messaging host per project that has a passcode, created
    /// on the first `noriba-cli msg` request from one of its terminals and
    /// reconciled with the project list in Phase A (`sync_messaging_hosts_in`).
    messaging:
        std::collections::HashMap<crate::state::ids::ProjectId, crate::messaging::MessagingHost>,
    /// #357: the state of each project's messaging that outlives a host rebuild (guard, admission, directory),
    /// created when the project's first host starts and removed with the project (spec 5.7).
    messaging_nets:
        std::collections::HashMap<crate::state::ids::ProjectId, crate::messaging::ProjectNet>,
    /// #375: the process-wide state of named peers, handed to every project's `ProjectNet`.
    named_hub: Arc<crate::messaging::named::NamedHub>,
    /// #375: the resolve and lookup threads for `settings.network` (dropped with the app; never joined).
    named_peers: crate::messaging::named::NamedPeers,
    /// #375: the hub's `states_version` the Network tab was last repainted for.
    named_states_seen: u64,
    /// Test-only: rows the Network tab shows instead of the hub's (set by `test_override_named_rows`).
    named_rows_override: Option<Vec<NamedRowView>>,
    /// Test-only: the lookup port state the Network tab shows instead of the hub's (`test_override_named_port`).
    named_port_override: Option<crate::messaging::named::PortState>,
    /// Test-only: the "Other PCs" list every project shows instead of the built one (`test_override_peer_rows`).
    peer_rows_override: Option<Vec<PeerLinkRow>>,
    /// #357: the credential of each project's live messaging epoch (spec 5.7), and the order-probe test seam.
    messaging_epochs: messaging_epoch::MessagingEpochs,
    /// #357: the (project, reason) pairs whose "messaging is off" policy notification (`NotifyKey::PasscodePolicy`)
    /// was already taken this run, so each reason is told about once per project and app run (spec 5.8).
    policy_notified: std::collections::HashSet<(
        crate::state::ids::ProjectId,
        passcode_policy_notice::PolicyNotice,
    )>,
    /// Whether new hosts announce on mDNS; test apps keep it off so nothing
    /// leaves the machine.
    messaging_mdns: bool,
    /// Test seam (`test_fail_messaging_host`): when set, creating a host fails
    /// with this reason, as a daemon or listener that cannot start would.
    /// Inert unless a test sets it.
    messaging_test_failure: Option<String>,
    /// #332: the thread that runs every OS credential store call.
    passcode_store: crate::passcode_store::StoreWorker,
    /// #359: the thread that probes which shells this PC has.
    shell_probe: crate::shell_probe::ProbeWorker,
    /// #332 D4: the newest store job number per project; an outcome with an
    /// older number is ignored.
    passcode_seq: std::collections::HashMap<crate::state::ids::ProjectId, u64>,
    /// #74: hosts being built off the UI thread, taken in Phase A.
    messaging_starting:
        std::collections::HashMap<crate::state::ids::ProjectId, crate::messaging::HostBuilder>,
    /// Why the last build for a project failed, kept until its credential epoch ends (the name or passcode
    /// changes, spec 5.7): no retry every frame. Only the reason is kept, never a copy of the passcode.
    messaging_failed: std::collections::HashMap<crate::state::ids::ProjectId, String>,
    /// Test seam: build hosts synchronously (existing tests expect it).
    #[doc(hidden)]
    messaging_sync_start: bool,
    /// Bumped when the page should copy its selection (Task 18 mirrors it
    /// into `ViewerSurfaceSpec`).
    viewer_copy_request: u64,
    /// v0.5.0: what every shell's environment is built from (None without
    /// an IPC server).
    pub(crate) viewer_env: Option<crate::viewer::session_env::SessionEnvBase>,
    /// DPI scale relative to 96 DPI. Moves on WM_DPICHANGED. Exposed via
    /// `present_scale` at every DIP → physical boundary.
    dpi_scale: f32,
    // Cursor blink phase, toggled by `toggle_blink` on the window's blink
    // timer and restarted by `restart_blink` when a key goes to the shell.
    // Steady (non-blinking) cursor styles ignore it because `render`
    // always shows them.
    blink: blink::BlinkPhase,
    /// Active IME composition, if any. `Some` between
    /// `on_ime_start` and (`on_ime_result` OR `on_ime_end`); `None`
    /// otherwise. `render` overlays this at the cursor cell during
    /// `App::render` when present.
    composition: Option<CompositionState>,
    /// What the OS was last told about the IME (#354: `true` = turned off), so the window is called only on a change.
    ime_off_applied: bool,
    /// Running sum of raw `WM_MOUSEWHEEL` deltas that have not yet
    /// crossed a `WHEEL_DELTA` (120) threshold. Feeds
    /// `wheel::accumulate_wheel` so Precision Touchpad's small,
    /// high-frequency deltas accumulate into whole notches instead of
    /// being truncated to zero. Reset to the incoming delta on a
    /// direction reversal; see `wheel::accumulate_wheel` doc.
    wheel_accumulator: i32,
    /// Cached "how many lines per wheel notch" — mirrors the user's
    /// `SPI_GETWHEELSCROLLLINES` setting. Seeded by the Runner at
    /// startup and refreshed when Windows broadcasts `WM_SETTINGCHANGE`
    /// for the mouse setting (Task 5). Default 3 (Windows Terminal /
    /// iTerm default) if the seed hasn't happened yet. `u32` because
    /// the OS SPI returns unsigned; cast to `i32` at multiplication
    /// with `notches`.
    cached_scroll_lines: u32,
    /// Widget-level animation state (hover fade, gradient bars, etc.).
    /// Phase 0 scaffold — empty struct that always reports inactive.
    animations: AnimationState,
    /// Pre-baked elevation shadows for the P3 widget tree (spec §6.4).
    /// Baked once here and re-baked by `rebake_shadows` on a DPI or theme
    /// change.
    shadows: PhaseShadows,
    /// `rebake_shadows` calls since construction (test seam).
    shadow_bakes: u32,
    /// Design tokens palette (spec §6.1).
    palette: Palette,
    /// Whether OS applications currently use dark mode (spec §2.3).
    os_apps_use_dark: bool,
    /// UI font set backing every P3 widget's text (spec §6.2), built
    /// once on the backend's `FontLoader`.
    fonts: UiFonts,
    /// The widget tree drawn on the most recent successful frame. `None`
    /// until the first `render` call. Read by `main_terminal_body_rect`
    /// to translate a `MainTerminal` hit into body-local coordinates.
    last_tree: Option<WidgetTree>,
    /// #239: a press on a rail tile that may become a reorder drag. Kept out
    /// of `AnimationState` so a drag does not keep the animation tick running.
    rail_drag: Option<crate::app::input::rail_drag::RailDrag>,
    /// Every hit-testable widget rect from the most recent successful
    /// `render` call, rebuilt from scratch each frame during the same
    /// paint walk that draws the widget tree (`widget_tree::draw::walk_and_draw`).
    /// `hit_test_at` queries this between frames — mouse events don't
    /// re-run layout or drawing just to answer "what's under the cursor".
    hits: HitTestMap,
    /// The OS window handle. Stored as a field (rather than reconstructed
    /// on every `window()` call, as an earlier `Window::from_raw` pattern
    /// did) because macOS's `Window` wraps a `RedrawScheduler` `Arc` and
    /// view handle that cannot be rebuilt from a raw pointer — only
    /// Windows' `Window` (a bare `HWND`) ever could be. `Window` is
    /// `Clone` on every platform (and `Copy` too on Windows) so
    /// `window()` hands out an owned copy per call.
    ///
    /// Note: the design spec's `hwnd_raw: isize` sidecar field was
    /// dropped here rather than kept "alongside" — once `window()` reads
    /// this field instead of reconstructing via
    /// `Window::from_raw(self.hwnd_raw)`, `hwnd_raw` had no remaining
    /// reader on either platform, which is a hard `-D warnings` dead-code
    /// failure, not a style nit. Reintroduce it only alongside a real
    /// consumer.
    window: crate::platform::Window,
    /// `TerminalDefaults` derived from `config.toml` at startup (cursor
    /// style/blink, scrollback length). Every terminal — the startup one
    /// and any `spawn_terminal` creates later — is built with the same
    /// defaults.
    pub terminal_defaults: TerminalDefaults,
    /// Active cursor style for terminals.
    pub cursor_style: CursorStyle,
    /// Active cursor blinking state for terminals.
    pub cursor_blinking: bool,
    /// Set by `App::new` (Task 5). Taken by `WM_CLOSE` (Task 6). `None`
    /// means either pre-Task-5 landing state or post-shutdown —
    /// `mark_dirty` is a no-op in both cases.
    pub save: Option<crate::state::persist::SaveHandle<WorkspaceState>>,
    /// Background save handle for `settings.toml` (window geometry).
    /// Spawned alongside `save` in `App::new`; flushed on both close
    /// paths (`on_close_request`, the `ExitApp` modal confirm) right
    /// after the workspace flush.
    pub settings_save: Option<crate::state::persist::SaveHandle<SettingsState>>,
    /// Live snapshot of user-global settings (v0.3.4 window geometry +
    /// v0.3.5 drag_drop). Loaded at startup by `main.rs` and passed to
    /// `App::new`. Read-only from within `App` in v0.3.5; v0.4.0's
    /// Settings modal will add a setter that mutates this snapshot
    /// before calling `mark_settings_dirty`, which already persists
    /// both window geometry AND `self.settings.drag_drop`.
    pub settings: SettingsState,
    /// Cached system font families enumerated via DirectWrite (v0.4.0 Task 5).
    pub cached_system_fonts: Option<Arc<Vec<String>>>,
    /// Active visual bell flash animation state, if currently flashing (v0.4.4+).
    pub bell_flash: Option<BellFlashAnim>,
    /// Test-only override for the shell-integration notification
    /// pipeline's foreground check (`window_active_for_notify`), bypassing
    /// `GetForegroundWindow`. Always `None` outside tests.
    shell_integration_window_override: std::cell::Cell<Option<bool>>,
    /// Test-only count of `flash_taskbar` calls made by the
    /// shell-integration and bell notification pipelines.
    shell_integration_flash_count: std::cell::Cell<u32>,
    /// Test-only count of `play_bell_sound` calls made by the bell
    /// pipeline (`sync_bell_events`).
    bell_sound_count: std::cell::Cell<u32>,
    /// v0.5.0-mac.5b: per-kind frame counters for the render debug log.
    frame_stats: frame_stats::FrameStats,
    /// v0.5.0-mac.5b final review: state `render` changes without a
    /// matching redraw request forces full frames (see `frame_policy`).
    frame_policy: frame_policy::FramePolicy,
    /// v0.5.10: frames wanted at a time (echo fallback, preview refresh).
    frame_deadlines: FrameDeadlines,
    /// #397: the delay of the last armed device-recovery retry (`None` once a
    /// frame was presented); doubles per lost frame.
    device_retry: Option<std::time::Duration>,
    /// #397: the backend's `device_generation` the App last reset its layer
    /// bookkeeping for.
    seen_device_generation: u64,
    /// #288: deliveries waiting to be pasted, and Enters waiting to be written, per terminal.
    deliveries:
        std::collections::HashMap<crate::state::ids::TerminalId, delivery_queue::TerminalQueue>,
    /// #438: the held counts as of the last `sync_deliveries`; a change asks for a frame.
    held_counts: std::collections::HashMap<crate::state::ids::TerminalId, usize>,
    /// #87: what the mirror publisher last sent (see `mirror_publish`).
    mirror_last_state: std::collections::HashMap<
        crate::state::ids::TerminalId,
        noriba_messaging::mirror::TerminalState,
    >,
    mirror_last_screen:
        std::collections::HashMap<crate::state::ids::TerminalId, (u64, std::time::Instant)>,
    /// The epoch of the wait a terminal is in; the text is not kept here, it
    /// is read from `last_wait_text` each time the state is built.
    mirror_wait_epochs: std::collections::HashMap<crate::state::ids::TerminalId, u64>,
    /// The wait kind each terminal last published (only OSC 7501 waits have one).
    mirror_last_kinds: std::collections::HashMap<
        crate::state::ids::TerminalId,
        noriba_messaging::mirror::WireWaitKind,
    >,
    /// Source of the wait epochs; only grows.
    mirror_epoch_seq: u64,
    /// The last notification text of each terminal, for a wait's text.
    last_wait_text: std::collections::HashMap<crate::state::ids::TerminalId, String>,
    /// v0.5.10: bumped when the theme, terminal font / colour scheme or DPI
    /// changes; part of every preview card's image version.
    render_epoch: u64,
    /// v0.5.10: when each preview card last refreshed its grid image.
    preview_cache: preview_cache::PreviewCardCache,
    /// v0.5.10: this frame's layer request per preview card (read by the
    /// card draw through `GridDrawContext`).
    preview_layers: HashMap<TerminalId, noriba_render::LayerRequest>,
    /// v0.5.0-mac.5b QA: when each not-alive session with no exit status
    /// yet was first seen, so the reap waits for the child waiter instead
    /// of reporting a crash (see `exit_reap`).
    exit_pending_since: HashMap<TerminalId, Instant>,
    /// The terminal the user was looking at (window focused and active) as
    /// of the last notification sync: a terminal becoming looked at
    /// acknowledges its wait (2026-10-07).
    attention_seen: Option<TerminalId>,
    /// v0.5.2: decides which OS notifications to post / replace / remove.
    os_notify: crate::os_notify::OsNotifyPlanner,
    /// #87: wait texts of remote terminals for the next notification sync.
    remote_texts: Vec<(TerminalId, crate::os_notify::NotificationText)>,
    /// #213: terminals that started a command since the last notification
    /// sync; their completion notification is stale.
    pending_command_starts: Vec<TerminalId>,
    /// #213: a previous-session crash report awaits its OS notification;
    /// cleared once the planner has posted it.
    pending_startup_crash: bool,
    /// #213: long commands finished in a terminal the user is not looking at,
    /// queued by `apply_shell_event` for the next notification sync.
    pending_completions: Vec<(TerminalId, crate::os_notify::CommandCompletion)>,
    /// #87: the `Wants` last handed to each peer's host (non-empty lists only).
    remote_last_wants: HashMap<
        crate::messaging::mirror_watch::PeerKey,
        (
            crate::state::ids::ProjectId,
            Vec<noriba_messaging::mirror::TerminalUuid>,
        ),
    >,
    /// Test seam (v0.5.17): when set, remote-input sends are recorded here
    /// instead of reaching a host. Inert (`None`) in production.
    remote_input_recorder: Option<remote_input_panel::SendRecorder>,
    /// Test seam (#155): when set, `Seen` sends are recorded here instead of
    /// reaching a host. Inert (`None`) in production.
    remote_seen_recorder: Option<Vec<remote_seen::SeenSent>>,
    /// #479: which terminals are sized for a viewing PC.
    remote_fits: remote_fit::RemoteFits,
    /// #479: what the host PC of the shown remote terminal is told of its size.
    viewer_fit: remote_fit_viewer::ViewerFit,
    /// v0.4.6: parsed CLI flags, kept for the lifetime of the app so
    /// per-terminal spawn paths (`spawn_terminal`, `reconnect_terminal`)
    /// can re-derive `integration_enabled` via `compose_integration_enabled`
    /// without re-parsing `std::env::args()`.
    cli: crate::cli::Cli,
    /// v0.5.0-mac.5a: shell-integration hook directory whose files were
    /// written at startup (`shell_integration::install_hook_files`), or
    /// `None` when integration is off, the write failed, or in headless
    /// tests. Every spawn path passes it to `ShellChoice::to_pty_spec`;
    /// `None` makes zsh / bash / WSL fall back to the plain launch.
    hook_dir: Option<PathBuf>,
    /// v0.5.16: `noriba_dirs::home_dir()`, read once at construction; the sidebar
    /// abbreviates cwd paths under it to `~` every frame.
    home_dir: Option<PathBuf>,
    /// v0.5.0-mac.6: `LANG` for login shells, computed once at startup by
    /// `platform::macos::locale::boot_lang` (spec §2), or `None` (Windows,
    /// tests, or a launch that already had a locale). Every spawn path
    /// passes it to `ShellChoice::to_pty_spec`.
    lang: Option<String>,
    /// v0.4.8: keeps the registered `AppSharedState` alive for the `App`'s
    /// lifetime — `crash::state_hook`'s registry only holds a `Weak`, so
    /// dropping this would make crash snapshots silently stop working.
    /// `None` when crash diagnostics state snapshots are not opted into.
    state_hook_keeper: Option<Arc<lifecycle::AppSharedState>>,
    /// v0.4.8: ring buffer of recent user actions, consumed by
    /// `AppSharedState::snapshot` when `include_action_history` is set.
    /// Always constructed; `set_enabled` gates whether `push` actually
    /// records anything (default disabled).
    action_history: Arc<crate::crash::action_history::ActionHistoryRing>,
    /// Test-only (v0.4.18 C2b): when `Some`, `spawn_terminal` / Reconnect
    /// build FakePty sessions and record each launch here instead of
    /// spawning a process. Never set by the product.
    pub(crate) fake_spawns: Option<Vec<FakeSpawn>>,
    /// #359: Notices waiting for the modal stack to empty.
    pending_notices: Vec<crate::state::modal::Modal>,
    /// Test-only (#359): the error the next fake spawn returns instead of a
    /// session. Never set by the product.
    fail_next_spawn: Option<String>,
    /// v0.4.19 (Windows), v0.4.20 (macOS): one id per `modal_stack` entry
    /// pushed by `push_modal`, naming its native modal window (`ModalSurfaceSpec::id`).
    modal_surface_ids: Vec<u64>,
    next_modal_surface_id: u64,
    /// Hit map of the top native modal window, in its client DIPs, from
    /// its last paint (`render_modal_surface`).
    modal_hits: HitTestMap,
    /// Test-only: draw modals inline even where native surfaces exist
    /// (`test_force_inline_modals`).
    force_inline_modals: bool,
    /// #144: the tray view last pushed to the window (`None` before the first frame).
    status_item_last: Option<crate::status_item::StatusItemView>,
    /// #144: the terminal of each popup row, in row order, as of the last Phase A.
    status_item_tids: Vec<TerminalId>,
    /// #144: the open tray popup's hover / selection / scroll; `None` while closed.
    status_popup: Option<noriba_gallery::widgets::status_popup::PopupInteraction>,
    /// #144: the popup's viewport (DIPs) as last drawn, for hit tests and scrolling.
    status_popup_size: Option<(f32, f32)>,
}

/// One launch the fake spawn seam intercepted (v0.4.18 C2b).
#[doc(hidden)]
pub struct FakeSpawn {
    pub exe: PathBuf,
    pub args: Vec<std::ffi::OsString>,
    pub cwd: Option<PathBuf>,
    pub env: Vec<(String, String)>,
    pub pty: Arc<std::sync::Mutex<noriba_pty::FakePty>>,
}

pub mod boot;
pub(crate) mod lifecycle;
pub use lifecycle::Persistence;
#[cfg(target_os = "macos")]
#[doc(hidden)]
pub use lifecycle::TestBoot;
use lifecycle::spawn_session;

mod attention;
mod os_notify;
mod sync;

mod input;
/// The viewer page's key decision lives in the platform layer (Windows
/// accelerator keys, macOS `ContainerView` key equivalents).
#[cfg(any(target_os = "windows", target_os = "macos"))]
pub(crate) use input::router::key_mods_from_bits;
pub use input::router::{CursorShape, InputHost, InputRouter, KeyRouted};
pub use input::{KeySent, MAX_KEY_REPEAT};

mod about;
pub use about::current_about_info;
mod appearance;
mod menu;
pub use menu::{
    MENU_COMMANDS, MenuCommand, MenuEntry, MenuSection, WINDOWS_MENU, appkit_key_equivalent,
    menu_key_equivalent, one_step_index, windows_accelerator_text,
};

mod browser;
mod modal_ops;
mod native_modal;
mod notices;
mod widget_dispatch;

mod links;
mod list_ipc;
mod list_ops;
mod messaging;
mod messaging_epoch;
mod messaging_notice;
mod name_collision;
mod named_status;
mod peer_links;
pub use named_status::{NamedRowState, NamedRowView};
pub use peer_links::{FoundVia, PeerLink, PeerLinkRow};
/// The project layer's builder and the sidebar mark's rule, for the named-peers end-to-end tests (#375).
#[cfg(feature = "test-support")]
pub use peer_links::{gather_peer_links, needs_attention};
mod passcode_policy_notice;
mod passcodes;
mod shell_probe;
mod terminal_ipc;
mod terminal_ops;
mod terminal_peek;
mod viewer;
#[doc(hidden)]
pub use browser::BrowserPageView;
pub use viewer::ClipboardChord;
mod viewer_nav;

mod ambient;
mod blink;
pub use blink::BLINK_INTERVAL;
mod blink_rect;
mod deliveries;
mod delivery_queue;
mod device_recovery;
mod exit_reap;
mod frame_deadlines;
mod mirror_publish;
mod remote_input_apply;
mod remote_input_panel;
mod remote_seen;
pub use frame_deadlines::{DeadlineKind, ECHO_FALLBACK, FrameDeadlines};
pub use mirror_publish::{MIRROR_MIN_INTERVAL, snapshot_of};
mod badges;
mod frame_policy;
mod frame_stats;
mod preview_cache;
mod previews;
mod project_order;
mod remote;
mod remote_fit;
mod remote_fit_viewer;
mod remote_lists;
mod render;
mod sidebar;
mod status_item;
mod status_label_tick;

impl App {
    /// Push the current `AppState` snapshot to the background save thread,
    /// if one has been spawned (`save` is `None` before Task 5 wires
    /// `App::new` to spawn it, and after `WM_CLOSE` takes it for shutdown
    /// flush — both cases make this a no-op).
    fn mark_dirty(&self) {
        if let Some(save) = self.save.as_ref() {
            save.mark_dirty(crate::state::persist::snapshot(&self.state));
        }
    }

    /// Snapshot the window's current placement via `GetWindowPlacement`
    /// plus the rest of `AppState`'s settings-facing fields (`drag_drop`,
    /// `last_spawned_shell`), and push the combined `SettingsState` to the
    /// background settings-save thread, if one has been spawned. Called
    /// from every code path that responds to `WM_SIZE` / `WM_MOVE`
    /// (`App::resize`, `Runner::on_window_move` in `platform/windows/runner.rs`) and, since
    /// Task 18, from `spawn_terminal` after recording `last_spawned_shell`.
    /// `pub` because `Runner` — the `WindowHandler` impl in
    /// `platform/windows/runner.rs` — is a separate module from this one and
    /// cannot reach a private method here.
    ///
    /// A `GetWindowPlacement` failure is logged and swallowed rather than
    /// propagated — losing one geometry snapshot is harmless, and this is
    /// called from hot paths (every resize/move) that must never panic.
    pub fn mark_settings_dirty(&self) {
        let Some(save) = self.settings_save.as_ref() else {
            return;
        };
        let window = self
            .window()
            .geometry()
            .or_else(|| self.settings.window.clone());
        save.mark_dirty(SettingsState {
            schema_version: CURRENT_SETTINGS_SCHEMA_VERSION,
            window,
            drag_drop: self.settings.drag_drop,
            last_spawned_shell: self
                .state
                .last_spawned_shell
                .map(crate::state::persist::new_terminal_shell_to_persisted),
            terminal: self.settings.terminal.clone(),
            shell_integration: self.settings.shell_integration.clone(),
            notification: self.settings.notification.clone(),
            power: self.settings.power.clone(),
            crash_diagnostics: self.settings.crash_diagnostics.clone(),
            keyboard: self.settings.keyboard,
            clipboard: self.settings.clipboard,
            viewer: self.settings.viewer,
            appearance: self.settings.appearance,
            sidebar: self.settings.sidebar,
            browser: self.settings.browser,
            network: self.settings.network.clone(),
        });
    }

    /// The session driving the currently active terminal, if any.
    pub fn active_session(&self) -> Option<&Session> {
        let tid = self.state.active_terminal?;
        self.sessions.get(&tid)
    }

    /// Mutable access to the session driving the currently active
    /// terminal, if any.
    pub fn active_session_mut(&mut self) -> Option<&mut Session> {
        let tid = self.state.active_terminal?;
        self.sessions.get_mut(&tid)
    }

    /// The `ShellChoice` bound to the currently active terminal, if any.
    /// `None` when no active project / terminal is set. Used by the
    /// v0.3.5 file-drop gate to decide whether WSL path translation
    /// applies (see `crate::drop`).
    fn active_terminal_shell(&self) -> Option<&ShellChoice> {
        let tid = self.state.active_terminal?;
        let pid = self.state.active_project?;
        let project = self.state.projects.iter().find(|p| p.id == pid)?;
        project
            .terminals
            .iter()
            .find(|t| t.id == tid)
            .map(|t| &t.shell)
    }

    pub fn animations_mut(&mut self) -> &mut AnimationState {
        &mut self.animations
    }

    #[allow(dead_code)] // TODO(P3): call this from wnd_proc once focus can move off MainTerminal
    pub fn focused_widget(&self) -> WidgetId {
        self.state.focused_widget.clone()
    }

    /// The widget the pointer was over as of the most recent
    /// `on_hover_change` call. `Runner::on_mouse_move` reads this each
    /// move to decide whether `hit_test_at`'s fresh result actually
    /// changed anything before paying for a fade-start + invalidate.
    pub fn hover_widget(&self) -> Option<WidgetId> {
        self.state.hover_widget.clone()
    }

    /// Update which widget is hovered: fade out `prev`'s wash (if any),
    /// fade in `next`'s (if any), and record `next` on `AppState` so the
    /// next `build_widget_tree` / hit-test pass agrees with what's being
    /// drawn. Called from `Runner::on_mouse_move` whenever
    /// `hit_test_at`'s result differs from the previous frame's.
    /// `prev` and `next` are taken as given rather than re-read from
    /// `self.state.hover_widget` so a caller that already has both in
    /// hand (as `Runner` does) doesn't pay for a redundant lookup.
    pub fn on_hover_change(&mut self, prev: Option<WidgetId>, next: Option<WidgetId>) {
        if prev == next {
            return;
        }
        let now = Instant::now();
        if let Some(p) = prev {
            self.animations.start_hover_out(p, now);
        }
        if let Some(n) = next.clone() {
            self.animations.start_hover_in(n, now);
        }
        self.sync_tooltip_hover(&next, now);
        self.state.hover_widget = next;
        self.refresh_anim_tick_awake();
    }

    /// Start the `PreviewCard` accent-bar hand-off: fade out `prev`'s
    /// bar (if it had one) and fade in `next`'s (if any is now active).
    /// Called from every path that can change `AppState::active_terminal`
    /// (`dispatch(SelectTerminal)`, `spawn_terminal`, `close_terminal`)
    /// so the bar visibly transfers instead of jump-cutting.
    fn start_gradient_transition(&mut self, prev: Option<TerminalId>, next: Option<TerminalId>) {
        if prev == next {
            return;
        }
        let now = Instant::now();
        if let Some(p) = prev {
            self.animations.start_gradient_out(p, now);
        }
        if let Some(n) = next {
            self.animations.start_gradient_in(n, now);
        }
        self.refresh_anim_tick_awake();
    }

    /// The single DIP → physical-client-pixel conversion factor.
    ///
    /// Currently just `dpi_scale` (the context's DPI). Kept as a
    /// dedicated method rather than exposing the field directly so a
    /// future factor (accessibility scale, per-view zoom, …) can be
    /// composed in one place without touching every DIP-vs-physical
    /// boundary site.
    pub fn present_scale(&self) -> f32 {
        self.dpi_scale
    }

    /// Whether the open modal is shown in its own native window (v0.4.19
    /// Windows window, v0.4.20 macOS sheet) rather than over the main
    /// window. While it is, mouse and IME coordinates are relative to that
    /// window (`input_scale`, `hit_test_at`). True from the declaration
    /// on, before the surface exists (spec v0.4.20 §3.2).
    pub fn modal_is_native(&self) -> bool {
        !self.force_inline_modals
            && !self.state.modal_stack.is_empty()
            && self.window().modal_surface_is_native()
    }

    /// Scale converting the physical coordinates input arrives in to DIPs:
    /// the native modal window's own DPI while one is up (it can sit on
    /// another monitor than the main window), else `present_scale`.
    pub fn input_scale(&self) -> f32 {
        if self.modal_is_native() {
            return self
                .window()
                .modal_surface_scale()
                .unwrap_or(self.dpi_scale);
        }
        self.dpi_scale
    }

    /// Mirror `modal_is_native` into `AppState::modal_presentation`, which
    /// `build_widget_tree` reads.
    pub(crate) fn refresh_modal_presentation(&mut self) {
        self.state.modal_presentation = if self.modal_is_native() {
            crate::state::modal::ModalPresentation::NativeWindow
        } else {
            crate::state::modal::ModalPresentation::Inline
        };
    }

    /// Terminal cell metrics `(width, height)` in DIPs.
    pub fn cell_size_dip(&self) -> (f32, f32) {
        self.painter.cell_size()
    }

    /// Lines scrolled per wheel notch (`set_scroll_lines`, default 3).
    pub fn scroll_lines(&self) -> u32 {
        self.cached_scroll_lines
    }

    /// Read-only view of `AppState::modal_stack`.
    pub fn modal_stack(&self) -> &[Modal] {
        &self.state.modal_stack
    }

    /// Mutable view of `AppState::modal_stack`.
    pub fn modal_stack_mut(&mut self) -> &mut [Modal] {
        &mut self.state.modal_stack
    }

    /// Recompute whether the anim-tick thread should stay awake: any
    /// hover/gradient fade (`AnimationState::is_active`) or modal
    /// open/close animation (`is_modal_animating`) keeps it running.
    /// Every site that can start or stop one of those animations calls
    /// this so the awake bit never goes stale — in particular, without
    /// this a modal `Opening` fade that started between two unrelated
    /// hover events could get put back to sleep by
    /// `on_hover_change`/`start_gradient_transition`'s own (hover-only)
    /// recompute.
    fn refresh_anim_tick_awake(&self) {
        set_anim_tick_awake(self.wants_anim_tick());
    }

    /// The predicate `refresh_anim_tick_awake` publishes to the process-wide
    /// anim-tick flag. Tests assert this per-App value, since the global
    /// flag is written by every App in the test binary.
    fn wants_anim_tick(&self) -> bool {
        !self.state.window_state.is_hidden()
            && (self.animations.is_active()
                || self.is_modal_animating()
                || self.bell_flash.is_some()
                || self
                    .state
                    .viewer
                    .flash_active(Instant::now(), std::time::Duration::ZERO))
    }

    /// Mark the client area dirty so Windows schedules a repaint.
    /// Mirrors `Runner::invalidate` in `platform/windows/runner.rs`; kept as a private
    /// helper here too so modal lifecycle methods (`push_modal`,
    /// `drive_modal_animation`) can request one without routing back
    /// through the Runner. The macOS IME callbacks (`MacHost`) use it as
    /// well: while composing no key reaches the router, so they are the
    /// only thing that repaints a sheet's text field (issue #2).
    pub(crate) fn invalidate(&self) {
        self.window().invalidate();
        // v0.4.19: input and animation that call this while a native
        // modal is up change what the modal window shows.
        self.window().invalidate_modal_surfaces();
    }

    /// Read-only access to the UI/session-routing state. Task 16 uses
    /// this from the Runner to read `active_project` when anchoring a
    /// project cycle.
    pub fn state(&self) -> &AppState {
        &self.state
    }

    /// v0.5.0-mac.5a: see the `hook_dir` field.
    pub fn hook_dir(&self) -> Option<&Path> {
        self.hook_dir.as_deref()
    }

    /// v0.5.0-mac.6: see the `lang` field.
    pub fn lang(&self) -> Option<&str> {
        self.lang.as_deref()
    }

    /// Mutable access to the UI/session-routing state.
    pub fn state_mut(&mut self) -> &mut AppState {
        &mut self.state
    }

    /// The topmost modal dialog, if any.
    pub fn modal(&self) -> Option<&Modal> {
        self.state.modal_stack.last()
    }
}

#[cfg(test)]
mod tests;
