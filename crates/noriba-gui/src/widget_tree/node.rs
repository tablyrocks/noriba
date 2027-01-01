//! One variant per drawable node in the P3 widget tree (spec §4.1).
//! `widget_tree::build::build_widget_tree` is the sole producer; Task 4's
//! draw walk and Task 6's hit-test rebuild are the consumers.

use std::ops::Range;

use noriba_gallery::primitives::{
    CompositionSnapshot, ModalButtonKind, Rect, TextField, TruncateMode,
};
use noriba_gallery::widgets::{
    HeaderAction, HeaderSecurity, HeaderUrl, PreviewsButton, RemoteInputPanelLayout, StatusLabel,
    StatusTone, WaitKind,
};

use crate::state::ids::{ProjectId, TerminalId};
use crate::state::modal::terminal_settings::{PeerLook, PeerTone, SettingsTab};
use crate::state::tooltip::TooltipTarget;
use crate::widget_id::WidgetId;

/// One project tile of the sidebar rail (v0.5.16), already positioned on
/// `ProjectRail::tile_rect` (scroll applied; may lie outside the rail's list,
/// which the draw walk clips).
#[derive(Clone, Debug)]
pub struct RailTileRow {
    pub pid: ProjectId,
    pub rect: Rect,
    pub name: String,
    pub active: bool,
    /// Terminals of the project in `AppState::attention` (local + remote).
    pub waiting: usize,
    /// #144: an agent works (not waiting) in a terminal of this project; a plain process is
    /// `process`. Filled by `apply_session_badges` (Session state); `false` at build.
    pub running: bool,
    /// #177: an agent is in standby (`OSC 7501; state=idle`) in a terminal of this project.
    /// Filled by `apply_session_badges`; `false` at build.
    pub agent_idle: bool,
    /// #144: a plain process (no agent) runs in a terminal of this project.
    /// Filled by `apply_session_badges`; `false` at build.
    pub process: bool,
    /// Terminals of the project that finished with errors.
    pub errors: usize,
    /// Terminals of the project that finished successfully.
    pub done: usize,
    /// #140: a terminal of this project asks for attention (spec §3.3).
    pub appeal: bool,
    /// #375: one of the project's PCs cannot connect (`App::project_needs_attention`); `false` at build, filled
    /// by `App::mark_peer_attention` from the current peer state.
    pub needs_attention: bool,
}

impl RailTileRow {
    /// The gallery tile this row draws; the draw walk and the #158 frame
    /// scheduler both read the tile's rules (`RailTile::bounces`) through it.
    pub fn rail_tile(&self) -> noriba_gallery::widgets::RailTile {
        noriba_gallery::widgets::RailTile {
            name: self.name.clone(),
            active: self.active,
            waiting: self.waiting,
            running: self.running,
            agent_idle: self.agent_idle,
            process: self.process,
            done: self.done,
            errors: self.errors,
            appeal: self.appeal,
            attention: self.needs_attention,
        }
    }
}

/// #87: what marks a row or card as a remote terminal.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RemoteMark {
    pub os: noriba_messaging::mirror::HostOs,
    /// The connection it came through has gone quiet (🔌).
    pub stale: bool,
}

/// One terminal row of the sidebar panel (spec §4.1's `TerminalListItem`),
/// already positioned on `SidebarPanel::item_rect` (scroll applied).
pub struct TerminalRow {
    pub tid: TerminalId,
    pub rect: Rect,
    pub name: String,
    /// v0.5.16: the faint text after the name (cwd path, `host · role`, or the
    /// project name in ELSEWHERE) and how it elides.
    pub secondary: Option<String>,
    pub secondary_truncate: TruncateMode,
    /// v0.5.16: the wait age at the right end of an ELSEWHERE row.
    pub trailing: Option<String>,
    pub active: bool,
    pub has_unread_bell: bool,
    /// v0.4.6: mirrors `AppState.unread_failures.contains_key(tid)`.
    pub has_unread_failure: bool,
    /// v0.4.6: mirrors `PreviewCardLayout::is_dead` (`TerminalStatus::Dead`).
    pub is_dead: bool,
    /// v0.4.6: `SessionStatus::Running`; #144: agent work only (`Running { by: Agent }` or a
    /// remote `AgentWorking`), a plain process is `is_process`. `Session` state lives outside
    /// `AppState`, so `build_widget_tree` leaves this `false` and
    /// `App::render` fills it in from `self.sessions` right after the
    /// tree is built (see `apply_session_badges`). Drives the running
    /// dot in the sidebar row.
    pub is_running: bool,
    /// #177: an agent is in standby (`OSC 7501; state=idle`) in this terminal.
    /// Draws the still blue `StatusDot::AgentIdle`.
    pub is_agent_idle: bool,
    /// #144: a plain process (`Running { by: Process }` or a remote `Running`, not an agent)
    /// runs; draws the still grey `StatusDot::Process`.
    pub is_process: bool,
    /// v0.4.23: mirrors `AppState::attention` (the terminal waits for the user).
    pub is_waiting: bool,
    /// OSC 7501 wait kind (if waiting).
    pub attention: Option<WaitKind>,
    /// v0.5.0: a viewer opened in this terminal in the background and not yet seen.
    pub has_unseen_viewer: bool,
    /// v0.5.4: LAN messaging status badge; `MsgHeld` while deliveries are held (#438).
    pub messaging_badge: Option<noriba_gallery::widgets::BadgeKind>,
    /// #87: `Some` for a terminal of another noriba process.
    pub remote: Option<RemoteMark>,
    /// #140: this row's wait asks for attention (spec §3.3).
    pub appeal: bool,
}

/// #476: a reorder drag in the carousel. The card is kept apart from `cards`:
/// its own place may be scrolled out of view. Its `rect` is set with the node.
pub struct PreviewDragNode {
    pub view: noriba_gallery::widgets::PreviewDragView,
    pub card: PreviewCardLayout,
}

/// One card in the `PreviewCarousel` (spec §4.1's `PreviewCard`). Card
/// iteration itself lands in Task 12 — `build_widget_tree` emits an empty
/// `cards` list for now.
pub struct PreviewCardLayout {
    pub tid: TerminalId,
    pub rect: Rect,
    pub name: String,
    pub active: bool,
    pub is_dead: bool,
    pub has_unread_bell: bool,
    /// v0.4.6: mirrors `AppState.unread_failures.contains_key(tid)`.
    pub has_unread_failure: bool,
    /// v0.4.6: `SessionStatus::Running`; #144: agent work only, a plain process is
    /// `is_process`. `Session` state lives outside
    /// `AppState`, so `build_widget_tree` leaves this `false` and
    /// `App::render` fills it in from `self.sessions` right after the
    /// tree is built (see `apply_session_badges`). Drives the running
    /// dot in the preview card header — the original v0.4.6
    /// body-strip status overlay was dropped so the strip never occludes
    /// the miniature terminal's contents.
    pub is_running: bool,
    /// #177: an agent is in standby (`OSC 7501; state=idle`) in this terminal.
    /// Draws the still blue `StatusDot::AgentIdle`.
    pub is_agent_idle: bool,
    /// #144: a plain process (not an agent) runs; draws the still grey `StatusDot::Process`.
    pub is_process: bool,
    /// v0.4.23: mirrors `AppState::attention` (the terminal waits for the user).
    pub is_waiting: bool,
    /// OSC 7501 wait kind (if waiting).
    pub attention: Option<WaitKind>,
    /// v0.5.0: a viewer opened in this terminal in the background and not yet seen.
    pub has_unseen_viewer: bool,
    /// v0.5.4: LAN messaging status badge; `MsgHeld` while deliveries are held (#438).
    pub messaging_badge: Option<noriba_gallery::widgets::BadgeKind>,
    /// #87: `Some` for a terminal of another noriba process.
    pub remote: Option<RemoteMark>,
    /// #158: the card's wait appeals (the dot bounces); filled by `apply_session_badges`.
    pub appeal: bool,
}

/// Header data of the viewer card, shaped from `ViewerHub` by
/// `build_widget_tree` (`updated_alpha` is evaluated at build time).
#[derive(Debug, Clone, PartialEq)]
pub struct ViewerHeaderView {
    pub file_name: String,
    pub mode: crate::viewer::state::ViewMode,
    pub copy_format: noriba_viewer::quote::CopyFormat,
    pub updated_alpha: f32,
    pub status_text: Option<String>,
    pub kind: Option<noriba_viewer::resolve::DocumentKind>,
    /// Language name of a code document (from its path, so it shows while loading).
    pub language: Option<String>,
    pub pdf_page: Option<(u32, u32)>,
    /// #169: the `[file | web]` switch, with the front pane; `None` unless
    /// the terminal has both a file and a page.
    pub pane_switch: Option<crate::browser::pane::PaneFront>,
}

/// #169: the notice strip under the browser header.
#[derive(Debug, Clone, PartialEq)]
pub struct BrowserNoticeView {
    pub text: String,
    pub tone: StatusTone,
    /// The action's label (`Show in folder`).
    pub action: Option<String>,
}

/// #169: header data of the browser card, shaped from `BrowserHub` by
/// `build_widget_tree`. It is the only widget-tree value that carries a
/// page's URL; the page title never reaches the tree (spec §5.12).
#[derive(Debug, Clone, PartialEq)]
pub struct BrowserHeaderView {
    pub url: HeaderUrl,
    pub security: HeaderSecurity,
    pub can_back: bool,
    pub can_forward: bool,
    pub loading: bool,
    pub pane_switch: Option<crate::browser::pane::PaneFront>,
    pub notice: Option<BrowserNoticeView>,
    /// `Copied`: the URL field is highlighted for a moment.
    pub url_highlight: bool,
    /// Centred in the body (`Page crashed`, a missing runtime).
    pub body_text: Option<String>,
    /// The button under the body text (`Reload`).
    pub body_action: Option<String>,
}

/// One line of the link confirmation's host headline: the subdomain part in
/// the dim style, the registrable domain (and port) emphasized.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HostLineView {
    pub dim: String,
    pub strong: String,
}

impl ModalFormView {
    /// A plain confirmation: body lines (monospace from `mono_from`) and
    /// footer buttons; no field, no Stop row, no host headline.
    pub fn confirm(
        title: String,
        body_lines: Vec<String>,
        mono_from: Option<usize>,
        buttons: Vec<ButtonView>,
    ) -> Self {
        Self::Confirm {
            title,
            body_lines,
            mono_from,
            buttons,
            field: None,
            stop: None,
            host: Vec::new(),
        }
    }
}

/// #298: the active terminal's list as the pane shows it.
#[derive(Debug, Clone, PartialEq)]
pub struct SidebarListNode {
    pub tid: TerminalId,
    pub rev: u64,
    pub heading: String,
    pub rows: Vec<String>,
    /// Per row: `false` for a row that opens nothing (plain text). Same length as `rows`.
    pub openable: Vec<bool>,
    /// Clamped against this frame's pane.
    pub scroll_y: f32,
    pub insert_enabled: bool,
    /// #318: no insert button, every row in the normal color.
    pub display_only: bool,
    /// `false` for a remote terminal's list, which has no close button (#474).
    pub closable: bool,
}

/// A single drawable node of the P3 widget tree. `widget_tree::WidgetTree`
/// holds these flat, in draw order (Z-order back-to-front).
pub enum WidgetNode {
    /// v0.5.16: the project rail and, while expanded, the panel's two
    /// sections (the active project's terminals, then ELSEWHERE).
    Sidebar {
        rect: Rect,
        collapsed: bool,
        tiles: Vec<RailTileRow>,
        /// Clamped against this frame's rail.
        rail_scroll_y: f32,
        /// Empty while collapsed.
        current: Vec<TerminalRow>,
        /// Empty while collapsed.
        elsewhere: Vec<TerminalRow>,
        /// Clamped against this frame's panel.
        panel_scroll_y: f32,
        /// `None` while collapsed or when the active project shows no rows.
        current_heading: Option<String>,
        /// #375: the project of `current_heading` while it needs attention (a warning mark follows the
        /// heading and opens its Edit project modal); `None` otherwise. Filled by `App::mark_peer_attention`.
        current_attention: Option<ProjectId>,
        /// `None` while collapsed or when ELSEWHERE is empty.
        elsewhere_heading: Option<String>,
        /// #239: the reorder drag to draw, set by `App` after the build;
        /// `None` otherwise.
        drag: Option<noriba_gallery::widgets::RailDragView>,
        /// #298: `None` while collapsed, without an active terminal, or
        /// when that terminal has no list.
        list: Option<SidebarListNode>,
    },
    Splitter {
        rect: Rect,
    },
    /// v0.5.0: splitter between the main terminal and the viewer.
    ViewerSplitter {
        rect: Rect,
    },
    /// v0.5.0: the viewer's page area (drawn by the platform WebView).
    ViewerContainer {
        rect: Rect,
        tid: TerminalId,
        view: ViewerHeaderView,
    },
    /// #169: the browser card (header, notice strip, page area); the
    /// platform web view covers the body.
    BrowserContainer {
        rect: Rect,
        tid: TerminalId,
        view: BrowserHeaderView,
    },
    ProjectHeaderBar {
        rect: Rect,
        /// `None` only when there is no active project — mirrors
        /// `project_name`'s optionality even though in practice this
        /// variant is only emitted from the branch where an active
        /// project is known to exist (see `build_widget_tree`).
        pid: Option<ProjectId>,
        project_name: Option<String>,
        is_default: bool,
    },
    PreviewCarousel {
        rect: Rect,
        viewport_rect: Rect,
        prev_rect: Rect,
        next_rect: Rect,
        /// The visible cards, `row.leftmost` first.
        cards: Vec<PreviewCardLayout>,
        /// #476: the geometry `cards` were laid out with.
        row: noriba_gallery::widgets::PreviewRow,
        /// #476: the reorder drag to draw, set by `App` after the build;
        /// `None` otherwise.
        drag: Option<PreviewDragNode>,
        prev_enabled: bool,
        next_enabled: bool,
    },
    MainTerminalContainer {
        rect: Rect,
        active_terminal: Option<TerminalId>,
        session_name: Option<String>,
        /// v0.4.6: derived header status label. `Session` state lives
        /// outside `AppState`, so `build_widget_tree` leaves this `None`
        /// and `App::render` fills it in from `self.sessions` right
        /// after the tree is built (see `apply_session_badges`).
        status_label: Option<StatusLabel>,
        /// #87 / v0.5.17: the close button (local), the reply button (a
        /// remote terminal sharing its screen) or nothing (any other remote).
        header_action: HeaderAction,
        /// v0.5.17: the reply panel is open (the reply button looks pressed).
        reply_open: bool,
        /// #139: the previews button (Hide / Show arrow), `None` below two terminals.
        previews_button: Option<PreviewsButton>,
        /// #438: how many deliveries wait for the person's input; filled
        /// after the build (see `App::mark_held_deliveries`).
        held: Option<usize>,
    },
    /// Shown in place of the entire RightSide when the active project has
    /// no terminals (spec §4.1).
    Empty {
        rect: Rect,
    },
    /// Full-viewport dim behind an open modal (v0.3.3). Emitted just
    /// beneath the topmost `Modal` node whenever `AppState::modal_stack`
    /// (Task 6) is non-empty.
    Scrim {
        rect: Rect,
        opacity: f32,
        close_on_click: bool,
    },
    /// The topmost modal dialog (v0.3.3). `form_view` is a render-time
    /// snapshot — never mutated by the draw walk — so `TextField`'s IME
    /// state stays owned by `AppState::modal_stack` between frames. Boxed
    /// because `ModalFormView` is far larger than every other
    /// `WidgetNode` variant (clippy::large_enum_variant).
    Modal {
        rect: Rect,
        form_view: Box<ModalFormView>,
        animation_alpha: f32,
        animation_scale: f32,
    },
    /// v0.5.17: the reply panel floating under the reply button. Always the
    /// last node but the tooltip, so it is drawn and hit-tested above
    /// everything else.
    RemoteInputPanel {
        view: Box<RemoteInputPanelView>,
    },
    /// #238: the rail / icon button tooltip. Always the last node, so it is
    /// drawn above everything; it pushes no hit, so the widget under it keeps
    /// its hover and clicks.
    Tooltip {
        target: TooltipTarget,
        avoid: Vec<Rect>,
    },
}

/// v0.5.17: one frame of the reply panel.
#[derive(Debug, Clone)]
pub struct RemoteInputPanelView {
    pub tid: TerminalId,
    pub layout: RemoteInputPanelLayout,
    /// A copy of the panel's field, its rect already the layout's.
    pub field: TextField,
    pub keys_enabled: bool,
    /// Backspace, Delete, Home and End: off too for a peer that cannot take them.
    pub edit_keys_enabled: bool,
    pub send_enabled: bool,
    /// Why nothing can be sent, or how the last reply went.
    pub status: Option<StatusLabel>,
}

/// Snapshot of a modal's text field, handed to the draw walker so it
/// never mutates the live `TextField` mid-render (spec §9.2).
pub struct TextFieldView {
    pub rect: Rect,
    pub text: String,
    pub cursor_pos: usize,
    pub selection: Option<Range<usize>>,
    pub focused: bool,
    pub placeholder: String,
    pub ime: Option<CompositionSnapshot>,
    pub widget_id: WidgetId,
    /// Drawn as bullets (`TextField::masked`, v0.5.4 passcode field).
    pub masked: bool,
    /// Snapshot of `TextField::scroll_offset_dip` (Manual QA finding
    /// B8 follow-up) so the draw walker paints with the same scroll
    /// the state layer computed via `ensure_caret_visible`.
    pub scroll_offset_dip: f32,
}

/// A view is rebuilt every frame and may hold a passcode, so its text is wiped
/// when it is dropped rather than left in freed memory (#357 spec §4 item 12).
impl Drop for TextFieldView {
    fn drop(&mut self) {
        zeroize::Zeroize::zeroize(&mut self.text);
    }
}

/// #169: the checkbox row of a page dialog burst (spec §4 [dialogs]).
pub struct StopRowView {
    /// The whole row: the box and its label are one hit target.
    pub rect: Rect,
    pub label: &'static str,
    pub checked: bool,
    pub focused: bool,
    pub widget_id: WidgetId,
}

/// Snapshot of one modal action button (spec §9.2 `ModalButton`).
pub struct ButtonView {
    pub rect: Rect,
    pub label: String,
    pub kind: ModalButtonKind,
    pub enabled: bool,
    pub focused: bool,
    pub widget_id: WidgetId,
}

/// The two modal forms noriba's UI needs (spec §9.2): a name-entry
/// prompt (new/rename project) and a yes/no confirmation (delete
/// project, close terminal, exit app).
pub enum ModalFormView {
    NameEntry {
        title: String,
        /// Boxed so the one-button Confirm variant does not leave this
        /// variant far larger than the rest (clippy::large_enum_variant).
        text_field_view: Box<TextFieldView>,
        /// v0.5.4: LAN messaging passcode field (optional).
        passcode_field_view: Box<TextFieldView>,
        buttons: [ButtonView; 2],
        /// #357: the "Generate" button beside the passcode field.
        generate_button: Box<ButtonView>,
        /// Inline validation message shown below the text field, e.g.
        /// when the entered name conflicts with an existing project
        /// (spec change, Manual QA finding B7), or the reason the passcode
        /// is refused by the passcode policy (#357). `None` when the current
        /// text has neither.
        error_text: Option<String>,
        /// Where `error_text` is drawn: below the passcode field, above the
        /// footer (v0.5.4 Gate 2 re-review H — drawing it under the name
        /// field overprinted the passcode field). Laid out here so the draw
        /// walker never re-derives it.
        error_rect: Rect,
        /// #375: Edit project's "Other PCs" list; `None` for New project.
        peers: Option<Box<PeerListView>>,
    },
    Confirm {
        title: String,
        body_lines: Vec<String>,
        /// Index of the first body line drawn in the monospace code style
        /// (OpenExternal's target lines); `None` = all prose.
        mono_from: Option<usize>,
        /// Footer buttons, left to right (About has one, v0.4.24).
        buttons: Vec<ButtonView>,
        /// #169: the page prompt answer field, drawn under the body lines.
        field: Option<Box<TextFieldView>>,
        /// #169: the page dialog "Stop dialogs from this page" checkbox row.
        stop: Option<Box<StopRowView>>,
        /// #169: the link confirmation's destination host, drawn as a headline
        /// between body line 0 (the intro) and the rest; empty for other forms.
        host: Vec<HostLineView>,
    },
    /// Task 12 (v0.3.6): shell selection UI — 3 shell buttons in a row
    /// plus a Cancel button below.
    ShellPicker {
        title: String,
        prompt: String,
        shell_buttons: Vec<ButtonView>,
        cancel_button: ButtonView,
        /// #359: one line per shell this PC cannot start, between the button
        /// row and Cancel; empty when every shell is available.
        notes: Vec<String>,
        notes_rect: Rect,
    },
    /// Task 4 (v0.4.0): Terminal Settings modal dialog (spec §3.3).
    TerminalSettings(Box<TerminalSettingsView>),
}

pub type ColorSchemeRowView = (
    Rect,
    &'static str,
    [noriba_gallery::tokens::Rgb; 3],
    bool,
    WidgetId,
);

/// One theme tile of the Appearance tab (v0.5.3): a 4-color strip
/// (canvas, primary, secondary, terminal background) and the concept name.
pub struct ThemeTileView {
    pub rect: Rect,
    pub name: &'static str,
    pub strip: [noriba_gallery::tokens::Rgb; 4],
    pub selected: bool,
    pub focused: bool,
    pub widget_id: WidgetId,
}

/// One visible row of the Edit project modal's "Other PCs" list (#375, spec 5.9).
pub struct PeerRowView {
    /// The row's band (the selection highlight), inside the list frame.
    pub rect: Rect,
    pub name: String,
    /// The small second line: how the PC was found.
    pub found_via: &'static str,
    /// The project-layer state text, glyph included.
    pub state: String,
    pub tone: PeerTone,
    /// The small dim line under the state, if any.
    pub reason: Option<String>,
    /// The name is dimmed with a PC-layer state.
    pub dim: bool,
    pub selected: bool,
    /// `ModalProjectPeerRow` of the row's absolute index (the scroll offset included).
    pub widget_id: WidgetId,
}

/// Snapshot of the Edit project modal's "Other PCs" list (#375, spec 5.9).
pub struct PeerListView {
    pub heading_rect: Rect,
    pub list_rect: Rect,
    pub focused: bool,
    /// The rows inside the frame: at most 4, from the scroll offset.
    pub rows: Vec<PeerRowView>,
    /// The text of an empty list, one entry per drawn line; empty when there are rows.
    pub empty_lines: &'static [&'static str],
    /// Whether the list has more rows than the frame shows: the scrollbar is drawn then and the rows make room.
    pub scrollable: bool,
    pub scroll_track_rect: Rect,
    pub scroll_thumb_rect: Rect,
}

/// One visible row of the Network tab's peer list (#375).
pub struct NetworkRowView {
    /// The row's band (the selection highlight), inside the list frame.
    pub rect: Rect,
    pub name: String,
    pub look: PeerLook,
    pub selected: bool,
    pub remove_rect: Rect,
    pub remove_focused: bool,
    /// `ModalNetworkPeerRemove` of the row's absolute index (the scroll offset included).
    pub remove_id: WidgetId,
}

/// Snapshot of the Settings modal's Network tab (#375, spec 5.6).
pub struct NetworkTabView {
    pub heading_rect: Rect,
    pub list_rect: Rect,
    pub list_focused: bool,
    /// The rows inside the frame: at most `VISIBLE_ROWS`, from the scroll offset.
    pub rows: Vec<NetworkRowView>,
    /// Whether the list has more rows than the frame shows: the scrollbar is drawn then and the rows make room.
    pub scrollable: bool,
    pub scroll_track_rect: Rect,
    pub scroll_thumb_rect: Rect,
    pub field: TextFieldView,
    pub add_button: ButtonView,
    /// Where the validation error goes, and its text when the last Add was refused.
    pub error_rect: Rect,
    pub error: Option<String>,
    pub port_label_rect: Rect,
    pub port_field: TextFieldView,
    /// The lookup port's state line: its rect, text and tone.
    pub port_state_rect: Rect,
    pub port_state: (&'static str, PeerTone),
    pub hint_rect: Rect,
}

/// Snapshot of the Terminal Settings modal dialog (v0.4.0, spec §3.3).
pub struct TerminalSettingsView {
    pub title: String,
    /// v0.5.3: the tab shown; only its controls are drawn and hit-tested.
    pub tab: SettingsTab,
    /// v0.5.3: the tab strip, one heading per `SettingsTab::ALL`:
    /// (rect, label, selected, focused, id).
    pub tabs: Vec<(Rect, &'static str, bool, bool, WidgetId)>,
    /// v0.5.3 Appearance tab: the Light / Dark buttons (rect, label,
    /// selected, focused, id).
    pub theme_modes: Vec<(Rect, &'static str, bool, bool, WidgetId)>,
    /// v0.5.3 Appearance tab: one tile per `ThemeConcept::ALL`.
    pub theme_tiles: Vec<ThemeTileView>,
    pub selected_font: String,
    pub font_badge_rect: Rect,
    pub font_filter: TextFieldView,
    pub font_size: TextFieldView,
    pub size_minus_rect: Rect,
    pub size_minus_focused: bool,
    pub size_plus_rect: Rect,
    pub size_plus_focused: bool,
    pub candidate_list_rect: Rect,
    pub candidate_rows: Vec<(Rect, String, bool, WidgetId)>,
    pub scroll_track_rect: Rect,
    pub scroll_thumb_rect: Rect,
    pub cursor_styles: Vec<(Rect, &'static str, bool, bool, WidgetId)>,
    pub cursor_blink: (Rect, String, bool, bool, WidgetId),
    pub scheme_list_rect: Rect,
    pub scheme_rows: Vec<ColorSchemeRowView>,
    pub scheme_scroll_track_rect: Rect,
    pub scheme_scroll_thumb_rect: Rect,
    pub scheme_list_focused: bool,
    pub scheme_preview_box_rect: Rect,
    pub scheme_preview_palette: [noriba_gallery::tokens::Rgb; 16],
    pub scheme_preview_bg: noriba_gallery::tokens::Rgb,
    pub scheme_preview_fg: noriba_gallery::tokens::Rgb,
    /// Heading drawn above the bottom-left control ("Drag & Drop" /
    /// "Keyboard", v0.5.0-mac.4).
    pub bottom_left_heading: &'static str,
    /// Bottom-left control: WSL translation toggle (Windows) or
    /// Option-as-Meta selector (macOS).
    pub bottom_left: (Rect, String, bool, bool, WidgetId),
    pub bell_mode: (Rect, String, bool, bool, WidgetId),
    /// v0.4.15: Clipboard row, left: copy on select toggle.
    pub copy_on_select: (Rect, String, bool, bool, WidgetId),
    /// v0.4.15: Clipboard row, right: right-click paste toggle.
    pub right_click_paste: (Rect, String, bool, bool, WidgetId),
    /// #169: Web Browser tab, "Open links in": noriba's browser, then the system browser.
    pub open_links_in: [(Rect, String, bool, bool, WidgetId); 2],
    /// #169: Web Browser tab: the "Clear browser data" button. An action: never active.
    pub clear_browser_data: (Rect, String, bool, bool, WidgetId),
    /// v0.5.2: Notifications row, left: OS notifications toggle.
    pub os_notifications: (Rect, String, bool, bool, WidgetId),
    /// v0.5.2: Notifications row, right: hide message toggle.
    pub hide_message: (Rect, String, bool, bool, WidgetId),
    /// v0.5.2: Hide Message follows the OS Notifications master toggle.
    pub hide_message_enabled: bool,
    /// v0.5.2: one-line reason OS notifications cannot be shown.
    pub os_notify_hint: Option<(Rect, String)>,
    /// #375: the Network tab.
    pub network: NetworkTabView,
    pub cancel_button: ButtonView,
    pub save_button: ButtonView,
}
