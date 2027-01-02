//! #479: using a terminal on its own PC gives it its own size back, before anything reaches the program.

use std::time::{Duration, Instant};

use noriba_messaging::mirror::InputKey;
use noriba_viewer::list::ListRow;
use noriba_viewer::protocol::IpcRequest;

use super::remote_fit::{Fx, HOST_SIZE, LAPTOP, fit, fx, fx_of, input, lay_out, ms, size_of};
use crate::app::delivery_queue::{Delivery, DeliverySource};
use crate::app::{App, DeadlineKind, InputHost, InputRouter};
use crate::attention::{Attention, AttentionSource};
use crate::dispatch::WidgetAction;
use crate::messaging::mirror_test_client::TestMirrorClient;
use crate::messaging::mirror_watch::{InboxEvent, PeerKey};
use crate::shortcut::ShortcutAction;
use crate::state::ids::TerminalId;
use crate::widget_id::WidgetId;
use crate::window::{MB_LEFT, MouseButton};
use noriba_gallery::widgets::WaitKind;

pub(super) struct QuietHost;
impl InputHost for QuietHost {
    fn set_cursor(&mut self, _: crate::app::CursorShape) {}
    fn double_click_interval(&self) -> Duration {
        Duration::from_millis(500)
    }
    fn double_click_slop(&self) -> (i32, i32) {
        (4, 4)
    }
    fn live_modifiers(&self) -> u32 {
        0
    }
    fn arm_sync_watchdog(&mut self) {}
    fn cancel_sync_watchdog(&mut self) {}
}

/// A terminal fitted to `LAPTOP` that the viewer can fit again after the owner took it back.
struct Owned {
    f: Fx,
    viewer: TestMirrorClient,
    /// How far past `t0` the last viewer fit was applied.
    clock: Duration,
}

impl Owned {
    fn new(mut f: Fx) -> Self {
        let viewer = f.fitted();
        Self {
            f,
            viewer,
            clock: Duration::ZERO,
        }
    }

    /// The viewer operates the terminal again: it is `LAPTOP` again.
    fn refit(&mut self) {
        // Later than the owner's resize, which used the real clock.
        self.clock = self.f.t0.elapsed() + self.clock.max(ms(1000));
        fit(&mut self.viewer, self.f.tid, Some(LAPTOP), true);
        self.f.sync(self.clock);
        assert_eq!(self.f.size(), LAPTOP);
    }

    #[track_caller]
    fn restored(&self) {
        assert_eq!(self.f.size(), HOST_SIZE);
        assert_eq!(self.f.app.sized_for(self.f.tid), None);
    }

    fn written(&self) -> Vec<u8> {
        self.f.fake.lock().unwrap().outgoing().to_vec()
    }

    /// The resize back came before anything of `since` was written.
    #[track_caller]
    fn restored_before_writing(&self, since: usize) {
        self.restored();
        let (cols, rows) = HOST_SIZE;
        assert_eq!(self.f.resizes().last(), Some(&(cols, rows, since)));
    }
}

fn owned() -> Owned {
    Owned::new(fx())
}

#[test]
fn a_local_key_restores_the_size_then_reaches_the_pty_once() {
    let mut o = owned();
    assert!(o.f.app.handle_char('a'));
    o.restored_before_writing(0);
    assert_eq!(o.written(), b"a");
}

#[test]
fn ime_commit_paste_drop_and_wheel_restore_the_size() {
    let mut o = owned();
    o.f.app.commit_composition("あ".into());
    o.restored_before_writing(0);

    o.refit();
    let since = o.written().len();
    o.f.app.paste("pasted");
    o.restored_before_writing(since);

    // A drop lands inside the terminal body.
    o.refit();
    o.f.app.test_layout_frame();
    let since = o.written().len();
    let (x, y) = body_centre(&o.f.app);
    o.f.app
        .on_drop_files(vec![std::path::PathBuf::from("dropped.txt")], x, y);
    assert!(o.written().len() > since, "the drop was not accepted");
    o.restored_before_writing(since);

    o.refit();
    o.f.app.handle_wheel(120, x, y, 0);
    o.restored();

    // The two scroll-page chords.
    for vk in [0x21, 0x22] {
        o.refit();
        let mut router = InputRouter::new();
        router.route_key(
            &mut o.f.app,
            &mut QuietHost,
            vk,
            crate::window::MOD_SHIFT,
            false,
            1,
        );
        o.restored();
    }
}

fn body_centre(app: &App) -> (i32, i32) {
    let body = app.main_terminal_body_rect().expect("a terminal body");
    let scale = app.test_backend_dpi_scale();
    (
        ((body.x + body.width * 0.5) * scale) as i32,
        ((body.y + body.height * 0.5) * scale) as i32,
    )
}

/// The middle of the terminal as drawn: where the hit map has it.
pub(super) fn drawn_centre(app: &App) -> (i32, i32) {
    let (l, t, r, b) = app
        .test_widget_rect_px(&WidgetId::MainTerminal)
        .expect("the terminal was drawn");
    ((l + r) / 2, (t + b) / 2)
}

/// A fitted terminal whose window has been drawn once, so presses can be hit-tested.
fn owned_and_drawn() -> Owned {
    let mut f = fx();
    f.app.render().unwrap();
    lay_out(&mut f.app, HOST_SIZE);
    f.app.test_layout_frame();
    f.fake
        .lock()
        .unwrap()
        .push_incoming("word ".repeat(2000).as_bytes());
    f.app.test_pump_all_sessions();
    Owned::new(f)
}

#[test]
fn the_first_press_only_restores_the_size() {
    for button in [MouseButton::Left, MouseButton::Right] {
        // `true`: the program tracks the mouse, so a press that reached it would write bytes.
        for tracking in [false, true] {
            let mut o = owned_and_drawn();
            o.f.app
                .set_clipboard_settings(noriba_config::settings::ClipboardSettings {
                    copy_on_select: false,
                    right_click_paste: true,
                });
            assert!(o.f.app.window().write_clipboard_text("from the clipboard"));
            if tracking {
                o.f.fake
                    .lock()
                    .unwrap()
                    .push_incoming(b"\x1b[?1000h\x1b[?1006h");
                o.f.app.test_pump_all_sessions();
            }
            let (x, y) = drawn_centre(&o.f.app);
            let mut router = InputRouter::new();
            let mut drag = |app: &mut App| {
                router.on_mouse_down(app, &mut QuietHost, button, x, y, 0);
                let held = if button == MouseButton::Left {
                    MB_LEFT
                } else {
                    0
                };
                router.on_mouse_move(app, &mut QuietHost, x + 60, y, held, 0);
                router.on_mouse_up(app, &mut QuietHost, button, x + 60, y);
            };

            drag(&mut o.f.app);
            o.restored();
            assert_eq!(o.written(), b"", "{button:?} tracking {tracking}");
            assert_eq!(o.f.app.selected_text(), None);

            // The second press acts as usual.
            drag(&mut o.f.app);
            match (button, tracking) {
                (MouseButton::Left, false) => assert!(o.f.app.selected_text().is_some()),
                _ => assert!(!o.written().is_empty(), "{button:?} tracking {tracking}"),
            }
        }
    }
}

/// Repeats `step` until `tid` is active: at most once for every terminal of the project.
fn step_to(app: &mut App, tid: TerminalId, step: ShortcutAction, name: &str) {
    let pid = app.state().active_project.expect("a project");
    for _ in 0..app.state().terminal_rows(pid).len() {
        if app.state().active_terminal == Some(tid) {
            return;
        }
        app.dispatch_shortcut(step);
    }
    assert_eq!(app.state().active_terminal, Some(tid), "{name}");
}

#[test]
fn selecting_it_by_click_shortcut_or_notification_restores_the_size() {
    let mut f = fx();
    let (other, _fake) = f.app.test_seed_fake_session();
    f.app.set_active_terminal(f.tid);
    let mut o = Owned::new(f);
    let (tid, pid) = (o.f.tid, o.f.pid);
    let index = o.f.app.state().terminal_rows(pid).len();
    assert!(index >= 2);
    let position = |app: &App, id: TerminalId| {
        let project = app.state().projects.iter().find(|p| p.id == pid).unwrap();
        1 + project.terminals.iter().position(|t| t.id == id).unwrap() as u8
    };

    type Select = Box<dyn Fn(&mut App)>;
    let by_index = position(&o.f.app, tid);
    let ways: Vec<(&str, Select)> = vec![
        (
            "sidebar or preview card",
            Box::new(move |app| {
                app.dispatch(WidgetAction::SelectTerminal(tid));
            }),
        ),
        (
            "shortcut by index",
            Box::new(move |app| {
                app.dispatch_shortcut(ShortcutAction::SelectTerminalByIndex(by_index));
            }),
        ),
        (
            "previous terminal shortcut",
            Box::new(move |app| {
                step_to(
                    app,
                    tid,
                    ShortcutAction::FocusPrevTerminal,
                    "previous terminal shortcut",
                );
            }),
        ),
        (
            "next terminal shortcut",
            Box::new(move |app| {
                step_to(
                    app,
                    tid,
                    ShortcutAction::FocusNextTerminal,
                    "next terminal shortcut",
                );
            }),
        ),
        (
            "jump to the waiting terminal",
            Box::new(move |app| {
                app.test_state_mut().attention.insert(
                    tid,
                    Attention::Waiting {
                        since: Instant::now(),
                        source: AttentionSource::Osc7501,
                        kind: WaitKind::Question,
                    },
                );
                assert!(app.jump_to_next_waiting());
            }),
        ),
        (
            "notification",
            Box::new(move |app| app.on_os_notification_clicked(tid)),
        ),
    ];
    for (name, select) in ways {
        o.f.app.set_active_terminal(other);
        o.refit();
        select(&mut o.f.app);
        assert_eq!(o.f.app.state().active_terminal, Some(tid), "{name}");
        assert_eq!(o.f.size(), HOST_SIZE, "{name}");
    }

    // The project cycle, from the keys and the menu alike.
    let (other_pid, _other_tid, _fake) = o.f.app.test_add_project_with_fake_terminal();
    o.f.app.cycle_step(other_pid);
    o.refit();
    o.f.app.cycle_step(pid);
    assert_eq!(o.f.app.state().active_terminal, Some(tid));
    assert_eq!(o.f.size(), HOST_SIZE, "project cycle");

    // The other project is shown, then this one is clicked in the sidebar.
    o.f.app.cycle_step(other_pid);
    o.refit();
    o.f.app.dispatch(WidgetAction::SelectProject(pid));
    assert_eq!(o.f.app.state().active_terminal, Some(tid));
    assert_eq!(o.f.size(), HOST_SIZE, "project in the sidebar");
}

#[test]
fn window_focus_coming_back_restores_the_active_terminal() {
    let mut o = owned();
    o.f.app.set_window_focus(false);
    o.f.sync(ms(1000));
    assert_eq!(o.f.size(), LAPTOP);
    o.f.app.set_window_focus(true);
    o.restored();
}

#[test]
fn cli_open_and_close_that_activate_it_do_not_restore_it() {
    let mut app = App::new_test_app().unwrap();
    app.enable_fake_spawn_for_test();
    let mut o = Owned::new(fx_of(app));
    let caller = o.f.tid.into_uuid().to_string();
    let resp = o.f.app.handle_ipc_request(IpcRequest::TerminalOpen {
        terminal: caller.clone(),
        shell: None,
        cwd: None,
        command: Vec::new(),
        close_on_exit: false,
        role: None,
        desc: None,
        auto_enter: true,
        raw: false,
        share_screen: true,
        background: false,
    });
    assert!(resp.ok, "{resp:?}");
    let opened: TerminalId = resp.data.unwrap().parse().unwrap();
    assert_eq!(o.f.app.state().active_terminal, Some(opened));
    assert_eq!(size_of(&o.f.app, o.f.tid), LAPTOP);
    let resp = o.f.app.handle_ipc_request(IpcRequest::TerminalClose {
        terminal: caller,
        target_id: opened.into_uuid().to_string(),
    });
    assert!(resp.ok, "{resp:?}");
    assert_eq!(o.f.app.state().active_terminal, Some(o.f.tid));
    o.f.sync(ms(1000));
    assert_eq!(o.f.size(), LAPTOP);
}

#[test]
fn a_delivered_message_and_a_mouse_move_do_not_restore_it() {
    let mut o = owned_and_drawn();
    let tid = o.f.tid;
    o.f.app.enqueue_delivery(
        tid,
        Delivery {
            text: "delivered".into(),
            enter: false,
            allow_newlines: true,
            source: DeliverySource::Message,
        },
    );
    o.f.app.sync_deliveries(Instant::now());
    assert!(
        String::from_utf8_lossy(&o.written()).contains("delivered"),
        "the message was not delivered"
    );
    let (x, y) = drawn_centre(&o.f.app);
    InputRouter::new().on_mouse_move(&mut o.f.app, &mut QuietHost, x, y, 0, 0);
    o.f.sync(ms(1000));
    assert_eq!(o.f.size(), LAPTOP);
}

#[test]
fn a_viewers_input_soon_after_the_owner_took_the_size_back_waits_for_the_interval() {
    let mut o = owned();
    let before = Instant::now();
    assert!(o.f.app.handle_char('a'));
    // Typing on gives nothing up, so it keeps the time of the size change.
    assert!(o.f.app.handle_char('b'));
    let after = Instant::now();
    o.restored();
    input(&mut o.viewer, o.f.tid, InputKey::Enter);
    o.f.app.sync_remote_input();
    // The key is applied, the size waits for the end of the interval.
    o.restored();
    assert!(o.written().ends_with(b"\r"));
    let due =
        o.f.app
            .frame_deadlines
            .deadline_of(DeadlineKind::RemoteFit)
            .expect("the held resize is armed");
    let interval = crate::app::remote_fit::FIT_RESIZE_INTERVAL;
    assert!(due >= before + interval && due <= after + interval);
    o.f.app.sync_remote_fit(due);
    assert_eq!(o.f.size(), LAPTOP);
}

#[test]
fn a_fallback_activation_does_not_restore_it() {
    let mut o = owned();
    let (tid, pid) = (o.f.tid, o.f.pid);
    o.f.app.test_seed_remote_terminal(pid, 80, 24, b"$ ");
    let inbox = o.f.app.test_remote_inbox(pid);
    inbox.lock().unwrap().events.push(InboxEvent::Gone {
        peer: PeerKey { instance: [7; 16] },
        terminal: [9; 16],
    });
    o.f.app.sync_remote_terminals(Instant::now());
    assert_eq!(o.f.app.state().active_terminal, Some(tid));
    assert_eq!(o.f.size(), LAPTOP);
}

#[test]
fn a_program_exit_that_activates_it_does_not_restore_it() {
    let mut f = fx();
    let (other, _fake) = f.app.test_seed_fake_session();
    f.app.set_active_terminal(f.tid);
    let mut o = Owned::new(f);
    o.f.app.set_active_terminal(other);
    o.f.app.simulate_session_exit(other, Some(0), true);
    assert_eq!(o.f.app.state().active_terminal, Some(o.f.tid));
    assert_eq!(o.f.size(), LAPTOP);
}

#[test]
fn inserting_a_list_row_restores_the_size_then_types() {
    let mut o = owned();
    let tid = o.f.tid;
    let resp = o.f.app.handle_ipc_request(IpcRequest::ListSet {
        terminal: tid.into_uuid().to_string(),
        title: None,
        rows: vec![ListRow {
            label: "main.rs".into(),
            open: None,
            insert: "src/main.rs".into(),
        }],
        display_only: false,
    });
    assert!(resp.ok, "{resp:?}");
    let rev = o.f.app.state().lists.get(tid).expect("a list").rev;
    o.f.app
        .dispatch(WidgetAction::ListInsertRow { rev, index: 0 });
    o.restored_before_writing(0);
    assert_eq!(o.written(), b"src/main.rs");
}

#[test]
fn the_press_that_restores_the_size_does_not_count_toward_a_double_click() {
    let mut o = owned_and_drawn();
    let (x, y) = drawn_centre(&o.f.app);
    let mut router = InputRouter::new();
    for _ in 0..2 {
        router.on_mouse_down(&mut o.f.app, &mut QuietHost, MouseButton::Left, x, y, 0);
        router.on_mouse_up(&mut o.f.app, &mut QuietHost, MouseButton::Left, x, y);
    }
    o.restored();
    assert_eq!(router.test_click_count(), 1);
}
