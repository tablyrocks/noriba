//! mac.1b pixel gate for the composed gui (spec §7), on macOS too since
//! v0.4.18 (Metal `render_offscreen`, spec §3.6). Ignored by default:
//!   write:   $env:NORIBA_SNAPSHOT_DIR="target/pixel-baseline/gui"
//!   compare: $env:NORIBA_SNAPSHOT_BASELINE="target/pixel-baseline/gui"
//! cargo test -p noriba-gui --release --test pixel_snapshots -- --ignored --nocapture
//! Each run also writes the render environment (`{"os", "gpu"}`) as
//! `env.json`: next to the BMPs when writing, and into a sibling `gui-env/`
//! of the baseline when comparing (read by `cargo xtask qa`).
#![cfg(any(target_os = "windows", target_os = "macos"))]

use std::path::PathBuf;
use std::time::{Duration, Instant, SystemTime};

use std::net::Ipv4Addr;

use noriba_config::network::{DEFAULT_LOOKUP_PORT, NetworkSettings};
use noriba_config::{AppTheme, ThemeConcept, ThemeMode};
use noriba_gallery::primitives::Rect;
use noriba_gui::app::App;
use noriba_gui::app::{FoundVia, NamedRowState, NamedRowView, PeerLink, PeerLinkRow};
use noriba_gui::attention::{Attention, AttentionSource};
use noriba_gui::messaging::named::PortState;
use noriba_gui::state::modal::terminal_settings::SettingsTab;
use noriba_gui::state::modal::{AboutInfo, Modal, ModalAnimation};
use noriba_gui::state::project::{ProjectPasscode, TerminalStatus};
use noriba_gui::state::session_status::ExitInfo;
use noriba_render::snapshot::{self, Image};
use noriba_viewer::link::ExternalKind;

const W: u32 = 1280;
const H: u32 = 800;
const SAMPLE: &[u8] = b"\x1b[32m$ cargo test\x1b[0m\r\n\x1b[38;2;120;200;255mok\x1b[0m\r\n\
\xe6\x97\xa5\xe6\x9c\xac\xe8\xaa\x9e \xf0\x9f\x8e\x89\r\n";

type Setup = fn(&mut App);

/// Scales each OS's displays really use (v0.4.18 spec §1.3); the
/// baselines are per OS, so they need not match.
#[cfg(target_os = "windows")]
const SCALES: [f32; 2] = [1.0, 1.5];
#[cfg(target_os = "macos")]
const SCALES: [f32; 2] = [1.0, 2.0];

/// Two installed monospace families for the Terminal Settings font list.
#[cfg(target_os = "windows")]
const SETTINGS_FONTS: [&str; 2] = ["Cascadia Mono", "Consolas"];
#[cfg(target_os = "macos")]
const SETTINGS_FONTS: [&str; 2] = ["Menlo", "Monaco"];

fn settle_modal(app: &mut App) {
    if let Some(top) = app.test_state_mut().modal_stack.last_mut() {
        top.animation = ModalAnimation::Idle;
    }
}

/// Two sessions; the last one seeded becomes active, so `SAMPLE` (SGR
/// colours, truecolor, CJK, emoji) fills the main terminal and the plain
/// session shows in the carousel.
fn scene_base(app: &mut App) {
    app.test_seed_fake_session_with_pending_bytes(b"second\r\n");
    app.test_seed_fake_session_with_pending_bytes(SAMPLE);
}
/// v0.5.3: the base scene in a dark theme (Sky Dark).
fn scene_base_sky_dark(app: &mut App) {
    scene_base(app);
    app.apply_theme_for_test(AppTheme {
        concept: ThemeConcept::Sky,
        mode: ThemeMode::Dark,
    });
}
fn scene_modal_confirm(app: &mut App) {
    scene_base(app);
    app.test_state_mut().modal_stack.push(Modal::exit_app(2));
    settle_modal(app);
}
/// A long URL, so the wrapped head + `...` + tail form is covered too.
fn scene_open_external(app: &mut App) {
    scene_base(app);
    let url = format!("https://example.com/{}", "docs/section/".repeat(30));
    app.test_state_mut()
        .modal_stack
        .push(Modal::open_external(ExternalKind::Url, url));
    settle_modal(app);
}
/// Fixed content: the real version / commit would change the pixels on
/// every commit.
fn scene_about(app: &mut App) {
    scene_base(app);
    app.test_state_mut()
        .modal_stack
        .push(Modal::about(AboutInfo {
            version: "0.0.0".into(),
            commit: "0123abc".into(),
            rustc: "rustc 1.98.1 (0123abcde 2026-09-24)".into(),
            os: "Test OS (Build 1)".into(),
            arch: "x86_64".into(),
        }));
    settle_modal(app);
}
fn scene_terminal_settings(app: &mut App) {
    scene_base(app);
    let terminal = app.settings().terminal.clone();
    let fonts = std::sync::Arc::new(SETTINGS_FONTS.map(String::from).to_vec());
    app.test_state_mut()
        .modal_stack
        .push(Modal::terminal_settings(&terminal, false, fonts));
    settle_modal(app);
}
fn scene_settings_tab(app: &mut App, tab: SettingsTab) {
    scene_terminal_settings(app);
    app.test_with_top_settings_state(|s| s.set_tab(tab));
}
fn scene_settings_appearance(app: &mut App) {
    scene_settings_tab(app, SettingsTab::Appearance)
}
fn scene_settings_notifications(app: &mut App) {
    scene_settings_tab(app, SettingsTab::Notifications)
}
fn scene_settings_web_browser(app: &mut App) {
    scene_settings_tab(app, SettingsTab::WebBrowser)
}
/// #375: the Network tab with `n` names (all saved but the last, which is added in the modal and shows "Not saved"),
/// one live state each in the order of the spec's 5.5, the list scrolled `scroll_top` rows, the lookup port listening.
fn scene_settings_network_with(app: &mut App, n: usize, scroll_top: usize) {
    scene_base(app);
    let ip = |d: u8| Ipv4Addr::new(100, 120, 19, d);
    // Every look of the PC layer (spec 5.5, v7) in turn.
    let rows: Vec<NamedRowView> = (0..n.saturating_sub(1))
        .map(|i| {
            let (ips, state) = match i % 7 {
                0 => (vec![], NamedRowState::Resolving),
                1 => (vec![], NamedRowState::NotFound),
                2 => (vec![], NamedRowState::ThisPc),
                3 => (vec![ip(3)], NamedRowState::NoTunnel),
                4 => (vec![ip(4)], NamedRowState::Probing),
                5 => (vec![ip(5), ip(6)], NamedRowState::NoAnswer),
                _ => (vec![ip(7)], NamedRowState::Reachable),
            };
            NamedRowView {
                name: format!("pc-{i}.tail1a2b.ts.net"),
                ips,
                state,
            }
        })
        .collect();
    app.test_override_named_rows(rows);
    app.test_set_named_states(Vec::new(), PortState::Listening);
    let saved: Vec<String> = (0..n.saturating_sub(1))
        .map(|i| format!("pc-{i}.tail1a2b.ts.net"))
        .collect();
    let terminal = app.settings().terminal.clone();
    let fonts = std::sync::Arc::new(SETTINGS_FONTS.map(String::from).to_vec());
    let modal = Modal::terminal_settings(&terminal, false, fonts).with_network(NetworkSettings {
        peers: saved,
        lookup_port: DEFAULT_LOOKUP_PORT,
    });
    app.test_state_mut().modal_stack.push(modal);
    settle_modal(app);
    app.test_with_top_settings_state(|s| {
        s.set_tab(SettingsTab::Network);
        s.network.field.text = "draft-pc.tail1a2b.ts.net".into();
        s.network.add_from_field();
        s.network.scroll_top = scroll_top;
        s.network.selected = Some(scroll_top + 1);
    });
}
fn scene_settings_network(app: &mut App) {
    scene_settings_network_with(app, 8, 0)
}
fn scene_settings_network_scrolled(app: &mut App) {
    scene_settings_network_with(app, 12, 2)
}
fn scene_settings_network_scrolled_dark(app: &mut App) {
    scene_settings_network_scrolled(app);
    app.apply_theme_for_test(AppTheme {
        concept: ThemeConcept::Sky,
        mode: ThemeMode::Dark,
    });
}
/// #375: the Edit project modal (spec 5.9) of the active project with `rows` as its "Other PCs" list.
fn scene_edit_project_with(app: &mut App, rows: Vec<PeerLinkRow>) {
    scene_base(app);
    let pid = app.state().active_project.expect("seeded project");
    let name = app
        .state()
        .projects
        .iter()
        .find(|p| p.id == pid)
        .expect("project")
        .name
        .clone();
    app.test_override_peer_rows(rows);
    app.test_state_mut().modal_stack.push(Modal::rename_project(
        pid,
        &name,
        &ProjectPasscode::None,
    ));
    settle_modal(app);
}
fn peer_row(label: &str, via: FoundVia, state: PeerLink) -> PeerLinkRow {
    PeerLinkRow {
        label: label.into(),
        found_via: via,
        state,
        failures_in_a_row: 0,
    }
}
/// Every project-layer state, five rows: the frame shows four and the scrollbar.
fn scene_edit_project(app: &mut App) {
    scene_edit_project_with(
        app,
        vec![
            peer_row(
                "macbook.tail1a2b.ts.net",
                FoundVia::Name,
                PeerLink::Connected,
            ),
            peer_row(
                "akichi.tail1a2b.ts.net",
                FoundVia::Name,
                PeerLink::PasscodeMismatch,
            ),
            peer_row(
                "penkichi-7190",
                FoundVia::Lan,
                PeerLink::CannotConnect("waiting after too many tries"),
            ),
            peer_row(
                "dandy-old.tail1a2b.ts.net",
                FoundVia::Name,
                PeerLink::NotThere,
            ),
            peer_row(
                "ci-runner.tail1a2b.ts.net",
                FoundVia::Name,
                PeerLink::Connecting,
            ),
        ],
    );
}
fn scene_edit_project_dark(app: &mut App) {
    scene_edit_project(app);
    app.apply_theme_for_test(AppTheme {
        concept: ThemeConcept::Sky,
        mode: ThemeMode::Dark,
    });
}
/// The dimmed PC-layer row beside a merged row.
fn scene_edit_project_pc_layer(app: &mut App) {
    scene_edit_project_with(
        app,
        vec![
            peer_row(
                "macbook.tail1a2b.ts.net",
                FoundVia::Both,
                PeerLink::Connected,
            ),
            peer_row(
                "100.64.7.9",
                FoundVia::Name,
                PeerLink::Pc(NamedRowState::NoAnswer),
            ),
            peer_row("penkichi-7190", FoundVia::Lan, PeerLink::Connecting),
            peer_row(
                "dandy-old.tail1a2b.ts.net",
                FoundVia::Name,
                PeerLink::NotThere,
            ),
        ],
    );
}
/// A passcode the policy refuses: its reason line shares the "Other PCs" heading's row.
fn scene_edit_project_error(app: &mut App) {
    scene_edit_project(app);
    let modal = app.test_state_mut().modal_stack.last_mut().expect("modal");
    modal.focused_ordinal = 1;
    for c in "abc".chars() {
        modal
            .text_field_mut()
            .expect("passcode field")
            .insert_char(c);
    }
}
fn scene_edit_project_error_dark(app: &mut App) {
    scene_edit_project_error(app);
    app.apply_theme_for_test(AppTheme {
        concept: ThemeConcept::Sky,
        mode: ThemeMode::Dark,
    });
}
fn scene_edit_project_empty(app: &mut App) {
    scene_edit_project_with(app, Vec::new());
}
fn scene_badges(app: &mut App) {
    scene_base(app);
    let tid = app.test_state_mut().active_terminal.expect("active");
    app.test_state_mut().unread_bells.insert(tid);
}
/// v0.5.16 (#90): the expanded sidebar. Three project tiles (General active);
/// the current section lists its local rows plus one remote row; ELSEWHERE
/// shows a terminal that has waited two minutes (`2m`) and one whose shell
/// exited non-zero with the exit unseen (the failure marker).
/// v0.5.27 (#140): a non-active terminal of the active project is running,
/// so its row draws the running dot and the tile's dot
/// stays still (#144: an agent, OSC 7501 working; a third terminal runs a plain
/// command and draws the grey Process dot), and the waiting ELSEWHERE row and its tile bounce; the active
/// terminal stays idle so the header shows no elapsed seconds, and the motion
/// clock is pinned so every frame draws phase 0.
fn scene_sidebar_expanded(app: &mut App) {
    let (_, running_fake) = app.test_seed_fake_session();
    {
        let mut fake = running_fake.lock().expect("fake pty lock");
        fake.push_incoming(b"second\r\n");
        fake.push_incoming(b"\x1b]133;C\x1b\\");
    }
    // #144: a third terminal runs a plain command (OSC 133 C only): the grey Process dot.
    let (_, process_fake) = app.test_seed_fake_session();
    {
        let mut fake = process_fake.lock().expect("fake pty lock");
        fake.push_incoming(b"third\r\n");
        fake.push_incoming(b"\x1b]133;C\x1b\\");
    }
    app.test_seed_fake_session_with_pending_bytes(SAMPLE);
    // The status derives from the OSC 133 events the sync step drains after a pump.
    app.test_pump_all_sessions();
    app.sync_shell_integration_events();
    // #144: the second terminal's agent then reports it works (OSC 7501), after its command started.
    running_fake
        .lock()
        .expect("fake pty lock")
        .push_incoming(b"\x1b]7501;state=working\x07");
    app.test_pump_all_sessions();
    app.sync_shell_integration_events();
    let active = app.test_state_mut().active_project.expect("project");
    let (_, waiting_tid, _waiting_fake) = app.test_add_project_with_fake_terminal();
    let (_, failed_tid, _failed_fake) = app.test_add_project_with_fake_terminal();
    let state = app.test_state_mut();
    state.attention.insert(
        waiting_tid,
        Attention::Waiting {
            since: Instant::now() - Duration::from_secs(120),
            source: AttentionSource::Title,
            kind: noriba_gallery::widgets::WaitKind::Permission,
        },
    );
    state.unread_failures.insert(
        failed_tid,
        ExitInfo {
            exit_code: 1,
            command: Some("cargo test".to_string()),
            duration: Duration::from_secs(3),
            finished_at: SystemTime::UNIX_EPOCH + Duration::from_secs(1_800_000_000),
        },
    );
    for project in state.projects.iter_mut() {
        for term in project.terminals.iter_mut() {
            if term.id == failed_tid {
                term.status = TerminalStatus::Dead {
                    exit_code: Some(1),
                    signal: None,
                };
            }
        }
    }
    app.test_seed_remote_terminal(active, 80, 24, b"$ ");
}
/// #298: the four labels of the `sidebar-list` scene; the last one is a
/// plain-text row (it opens nothing).
const SIDEBAR_LIST_LABELS: [&str; 4] = [
    "README.md",
    "crates/noriba-gui/src/app/list_ops.rs",
    "#298 Sidebar: show a per-terminal list in the lower part of the panel, filled from noriba-cli",
    "Mode  Length Name",
];

/// The scene is only worth blessing if its labels wrap to 1, 2 and 3 (elided)
/// lines at the list pane's width (288 - rail - divider); the plain-text row
/// takes one line.
#[test]
fn sidebar_list_scene_labels_wrap_to_one_two_and_three_lines() {
    use noriba_gallery::widgets::sidebar_list_pane::wrap_label;
    use noriba_gallery::widgets::{ProjectRail, Sidebar, SidebarListPane};

    let pane_width = Sidebar::DEFAULT_WIDTH_PX - ProjectRail::WIDTH_PX - Sidebar::DIVIDER_PX;
    let cells = SidebarListPane::cells_for_width(pane_width);
    let [short, two, long, plain] = SIDEBAR_LIST_LABELS.map(|l| wrap_label(l, cells));
    assert_eq!(short.len(), 1, "{short:?} at {cells} cells");
    assert_eq!(two.len(), 2, "{two:?} at {cells} cells");
    assert_eq!(long.len(), 3, "{long:?} at {cells} cells");
    assert_eq!(plain.len(), 1, "{plain:?} at {cells} cells");
    assert_eq!(long.concat().matches('\u{2026}').count(), 1, "{long:?}");
}

/// #298: the expanded sidebar with the active terminal's list in the lower
/// part of the panel, under `OPEN ISSUES · 4`: a short label, a path that
/// wraps to two lines, a title long enough to be elided in the middle, and a
/// plain-text row.
fn scene_sidebar_list(app: &mut App) {
    use noriba_viewer::list::{ListOpen, ListRow};
    scene_base(app);
    let tid = app.test_state_mut().active_terminal.expect("active");
    // Never opened, so the path only has to be absolute on this OS.
    let file = |label: &str, path: &str| ListRow {
        label: label.to_string(),
        insert: path.to_string(),
        open: Some(ListOpen::File {
            path: PathBuf::from(path),
            line: None,
        }),
    };
    let (readme, list_ops) = if cfg!(windows) {
        (
            r"C:\w\README.md",
            r"C:\w\crates\noriba-gui\src\app\list_ops.rs",
        )
    } else {
        ("/w/README.md", "/w/crates/noriba-gui/src/app/list_ops.rs")
    };
    let rows = vec![
        file(SIDEBAR_LIST_LABELS[0], readme),
        file(SIDEBAR_LIST_LABELS[1], list_ops),
        ListRow {
            label: SIDEBAR_LIST_LABELS[2].to_string(),
            insert: "https://example.com/issues/298".to_string(),
            open: Some(ListOpen::Url {
                url: "https://example.com/issues/298".to_string(),
            }),
        },
        ListRow {
            label: SIDEBAR_LIST_LABELS[3].to_string(),
            insert: SIDEBAR_LIST_LABELS[3].to_string(),
            open: None,
        },
    ];
    app.test_state_mut()
        .lists
        .set(tid, Some("Open issues".into()), rows);
}
/// #375: a PC whose passcode does not match: the active project's rail tile and its panel heading carry the
/// warning mark (spec 5.9, "The sidebar mark").
fn scene_sidebar_attention(app: &mut App) {
    scene_base(app);
    app.test_override_peer_rows(vec![peer_row(
        "macbook.tail1a2b.ts.net",
        FoundVia::Name,
        PeerLink::PasscodeMismatch,
    )]);
}
fn scene_sidebar_attention_dark(app: &mut App) {
    scene_base_sky_dark(app);
    app.test_override_peer_rows(vec![peer_row(
        "macbook.tail1a2b.ts.net",
        FoundVia::Name,
        PeerLink::PasscodeMismatch,
    )]);
}
/// v0.5.1: the collapsed rail with a viewer open — the situation the
/// feature exists for; the right side takes the freed width.
fn scene_sidebar_collapsed(app: &mut App) {
    scene_viewer(app);
    app.test_state_mut().sidebar_collapsed = true;
}
fn scene_viewer(app: &mut App) {
    scene_base(app);
    let tid = app.test_state_mut().active_terminal.expect("active");
    app.test_state_mut()
        .viewer
        .open(tid, std::path::PathBuf::from("/w/README.md"), true);
}
/// v0.5.8: a PDF card with the page indicator.
fn scene_viewer_pdf(app: &mut App) {
    scene_base(app);
    let tid = app.test_state_mut().active_terminal.expect("active");
    app.test_state_mut()
        .viewer
        .open(tid, std::path::PathBuf::from("/w/report.pdf"), true);
    let s = app.test_state_mut().viewer.get_mut(tid).unwrap();
    s.pdf_view = Some(noriba_gui::viewer::state::PdfView {
        page: 3,
        pages: 12,
        y_ratio: 0.0,
        zoom: None,
    });
}
/// A viewer opened in the inactive terminal: its row and card show 📄.
fn scene_viewer_badge(app: &mut App) {
    scene_base(app);
    let active = app.test_state_mut().active_terminal.expect("active");
    let other = app
        .test_state_mut()
        .projects
        .iter()
        .flat_map(|p| p.terminals.iter())
        .map(|t| t.id)
        .find(|t| *t != active)
        .expect("a second terminal");
    app.test_state_mut()
        .viewer
        .open(other, std::path::PathBuf::from("/w/README.md"), false);
}
fn scene_unfocused(app: &mut App) {
    scene_base(app);
    app.test_state_mut().window_state.focused = false;
}

/// #87: a remote terminal (macOS peer, 80x24) is the active one: its screen
/// read-only with a hollow cursor, the host / freshness header, the OS icon
/// on its row and card.
fn scene_remote_terminal(app: &mut App) {
    scene_base(app);
    let pid = app.test_state_mut().active_project.expect("project");
    app.test_seed_remote_terminal(
        pid,
        80,
        24,
        b"\x1b[32m$ claude\x1b[0m\r\n\
          \x1b[38;2;120;200;255mReading src/main.rs\x1b[0m\r\n\
          \x1b[1;33mEdit\x1b[0m done\r\n\
          $ ",
    );
}

/// #3: a path under Ctrl/Cmd hover is underlined in its own text colour.
fn scene_link_hover(app: &mut App) {
    // A background session keeps the carousel populated like the other scenes.
    app.test_seed_fake_session_with_pending_bytes(b"second\r\n");
    app.test_seed_fake_session_with_pending_bytes(
        b"\x1b[32m$ cargo test\x1b[0m\r\n\x1b[38;2;120;200;255msrc/main.rs:12\x1b[0m\r\nplain\r\n",
    );
    app.test_set_link_hover(vec![(1, 0, 13)]);
}

/// #139: the carousel hidden, its 140 px given to the main terminal.
fn scene_main_previews_hidden(app: &mut App) {
    scene_base(app);
    app.toggle_previews();
}

const SCENES: &[(&str, Setup, Option<Rect>)] = &[
    ("base", scene_base, None),
    ("main-previews-hidden", scene_main_previews_hidden, None),
    ("base-sky-dark", scene_base_sky_dark, None),
    ("modal-confirm", scene_modal_confirm, None),
    ("terminal-settings", scene_terminal_settings, None),
    ("settings-appearance", scene_settings_appearance, None),
    ("settings-notifications", scene_settings_notifications, None),
    ("settings-web-browser", scene_settings_web_browser, None),
    ("settings-network", scene_settings_network, None),
    (
        "settings-network-scrolled",
        scene_settings_network_scrolled,
        None,
    ),
    (
        "settings-network-scrolled-dark",
        scene_settings_network_scrolled_dark,
        None,
    ),
    ("edit-project", scene_edit_project, None),
    ("edit-project-dark", scene_edit_project_dark, None),
    ("edit-project-pc-layer", scene_edit_project_pc_layer, None),
    ("edit-project-empty", scene_edit_project_empty, None),
    ("edit-project-error", scene_edit_project_error, None),
    (
        "edit-project-error-dark",
        scene_edit_project_error_dark,
        None,
    ),
    ("modal-about", scene_about, None),
    ("modal-open-external", scene_open_external, None),
    ("badges", scene_badges, None),
    ("unfocused", scene_unfocused, None),
    ("link-hover", scene_link_hover, None),
    ("remote-terminal", scene_remote_terminal, None),
    ("viewer", scene_viewer, None),
    ("viewer-badge", scene_viewer_badge, None),
    ("viewer-pdf", scene_viewer_pdf, None),
    ("sidebar-expanded", scene_sidebar_expanded, None),
    ("sidebar-list", scene_sidebar_list, None),
    ("sidebar-collapsed", scene_sidebar_collapsed, None),
    ("sidebar-attention", scene_sidebar_attention, None),
    ("sidebar-attention-dark", scene_sidebar_attention_dark, None),
    (
        "partial-clip",
        scene_base,
        Some(Rect::new(300.0, 200.0, 400.0, 250.0)),
    ),
];

/// Native modal windows (v0.4.19 Windows, v0.4.20 macOS sheets): the modal
/// alone, at its own client size.
const MODAL_WINDOW_SCENES: &[(&str, Setup)] = &[
    ("modal-window-confirm", scene_modal_confirm),
    ("modal-window-terminal-settings", scene_terminal_settings),
    ("modal-window-about", scene_about),
];

/// Resolve a snapshot directory from the environment. Relative paths are
/// taken from the workspace root, not from this crate's directory (cargo
/// runs integration tests with the package root as cwd), so the gui
/// snapshots land next to the gallery's under the workspace `target/`.
fn snapshot_dir(var: &str) -> Option<PathBuf> {
    let path = PathBuf::from(std::env::var_os(var)?);
    if path.is_absolute() {
        return Some(path);
    }
    let workspace_root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
    Some(workspace_root.join(path))
}

#[test]
#[ignore = "machine-specific pixel gate; run manually (see module docs)"]
fn gui_pixel_snapshots() {
    let write_dir = snapshot_dir("NORIBA_SNAPSHOT_DIR");
    let baseline = snapshot_dir("NORIBA_SNAPSHOT_BASELINE");
    assert!(
        write_dir.is_some() || baseline.is_some(),
        "set NORIBA_SNAPSHOT_DIR or NORIBA_SNAPSHOT_BASELINE"
    );
    let mut timings = String::new();
    let mut differing = 0;
    let mut total = 0;
    let mut renders: Vec<(String, Image, Duration)> = Vec::new();
    for scale in SCALES {
        for (name, setup, clip) in SCENES {
            let mut app = App::new_test_app().expect("test app");
            setup(&mut app);
            app.test_pump_all_sessions();
            let (w, h) = ((W as f32 * scale) as u32, (H as f32 * scale) as u32);
            let now = Instant::now();
            app.test_set_motion_origin(now);
            let (bgra, median) = app
                .test_render_offscreen(w, h, scale, now, *clip)
                .expect("render");
            let image = Image {
                width: w,
                height: h,
                bgra,
            };
            renders.push((format!("{name}@{scale:.1}.bmp"), image, median));
        }
        // v0.5.10: the same backend draws the grid scene twice. Both frames
        // are drawn from the warm glyph cache (`render_offscreen` itself
        // draws repeatedly), so this proves repeated cached frames are
        // byte-identical (no drift between frames). Cold-vs-cached equality
        // is covered by `cached_glyph_matches_direct_draw_text` in
        // noriba-render.
        {
            let mut app = App::new_test_app().expect("test app");
            scene_base(&mut app);
            app.test_pump_all_sessions();
            let (w, h) = ((W as f32 * scale) as u32, (H as f32 * scale) as u32);
            let now = Instant::now();
            app.test_set_motion_origin(now);
            let (first, _) = app
                .test_render_offscreen(w, h, scale, now, None)
                .expect("render first frame");
            let (second, median) = app
                .test_render_offscreen(w, h, scale, now, None)
                .expect("render second frame");
            assert!(
                first == second,
                "repeated grid frame differs from the previous one at scale {scale}"
            );
            let image = Image {
                width: w,
                height: h,
                bgra: second,
            };
            renders.push((
                format!("grid_repeat_frame_stable@{scale:.1}.bmp"),
                image,
                median,
            ));
        }
        // A modal is drawn in its own window (Windows) or sheet (macOS);
        // render that surface's client area on its own (the main-window
        // scenes above push the modal directly, so they keep drawing it
        // inline).
        for (name, setup) in MODAL_WINDOW_SCENES {
            let mut app = App::new_test_app().expect("test app");
            setup(&mut app);
            let (bgra, (w, h), median) = app
                .test_render_modal_window_offscreen(scale)
                .expect("render modal window");
            let image = Image {
                width: w,
                height: h,
                bgra,
            };
            renders.push((format!("{name}@{scale:.1}.bmp"), image, median));
        }
    }
    for (file, image, median) in renders {
        total += 1;
        timings.push_str(&format!("{file} {}\n", median.as_micros()));
        if let Some(dir) = &write_dir {
            snapshot::write_bmp(&dir.join(&file), &image).expect("write");
        }
        if let Some(dir) = &baseline {
            let expected = snapshot::read_bmp(&dir.join(&file)).expect("baseline");
            let report = snapshot::compare(&expected, &image).expect("compare");
            println!(
                "{file:<28} differing={} bbox={:?} time={}us",
                report.differing_pixels,
                report.bbox,
                median.as_micros()
            );
            if report.differing_pixels > 0 {
                differing += 1;
                snapshot::write_diff_bmp(
                    &dir.with_file_name("gui-diff").join(&file),
                    &expected,
                    &image,
                )
                .expect("diff");
            }
        }
    }
    if let Some(dir) = &write_dir {
        std::fs::write(dir.join("timings.txt"), timings).expect("timings");
    }
    let env_dir = write_dir.clone().or_else(|| {
        baseline
            .as_ref()
            .and_then(|b| b.parent().map(|p| p.join("gui-env")))
    });
    if let Some(dir) = env_dir {
        let env = noriba_gui::crash::collect_system_env_for_snapshot();
        let json = serde_json::json!({ "os": env.os_version, "gpu": env.gpu_adapter });
        std::fs::create_dir_all(&dir).expect("env dir");
        std::fs::write(dir.join("env.json"), json.to_string()).expect("env.json");
    }
    println!("snapshot compare: {total} scenes, {differing} differing");
    assert_eq!(differing, 0);
}
