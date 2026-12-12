//! v0.5.2: attention -> OS notification commands, end to end through App
//! with a recording test window (spec §3, §6). Runs on both OSes.

use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use noriba_gui::app::App;
use noriba_gui::os_notify::{
    NotifyKey, OsNotifyAvailability, OsNotifyCommand as C, UnavailableReason, hint_for,
};
use noriba_gui::state::ids::TerminalId;
use noriba_gui::state::modal::ModalForm;
use noriba_pty::FakePty;

struct Fx {
    app: App,
    active: (TerminalId, Arc<Mutex<FakePty>>),
    bg: (TerminalId, Arc<Mutex<FakePty>>),
}

fn fx() -> Fx {
    let mut app = App::new_test_app().expect("test app");
    app.set_window_active_for_test(true);
    let active = app.test_seed_fake_session();
    let bg = app.test_seed_fake_session_inactive();
    let _ = app.window().test_os_notify_commands(); // drain anything from seeding
    Fx { app, active, bg }
}

impl Fx {
    fn feed(&mut self, which: TerminalId, bytes: &[u8]) {
        let pty = if which == self.active.0 {
            &self.active.1
        } else {
            &self.bg.1
        };
        pty.lock().unwrap().push_incoming(bytes);
        self.app.test_pump_all_sessions();
        self.app.test_run_notification_syncs();
    }
    fn frame(&mut self) {
        self.app.test_pump_all_sessions();
        self.app.test_run_notification_syncs();
    }
    fn cmds(&self) -> Vec<C> {
        self.app.window().test_os_notify_commands()
    }
}

const WAITING_TITLE: &[u8] = b"\x1b]0;\xe2\x9c\xb3 Claude Code\x07"; // "✳ Claude Code"
const WORKING_TITLE: &[u8] = b"\x1b]0;\xe2\x97\x90 Fix\x07"; // "◐ Fix"

fn posted_body(cmds: &[C]) -> Option<String> {
    cmds.iter().find_map(|c| match c {
        C::Post { body, .. } => Some(body.clone()),
        _ => None,
    })
}

#[test]
fn a_background_terminal_waiting_posts_with_project_and_terminal_title() {
    let mut f = fx();
    let bg = f.bg.0;
    f.feed(bg, WORKING_TITLE);
    f.feed(bg, WAITING_TITLE);
    let cmds = f.cmds();
    assert_eq!(cmds.len(), 1, "{cmds:?}");
    let state = f.app.state();
    let pid = state.find_project_of(bg).expect("project of bg");
    let project = state.projects.iter().find(|p| p.id == pid).unwrap();
    let terminal = project.terminals.iter().find(|t| t.id == bg).unwrap();
    let expected = format!("{} / {}", project.name, terminal.display_name());
    match &cmds[0] {
        C::Post {
            key, title, body, ..
        } => {
            assert_eq!(*key, NotifyKey::Terminal(bg));
            assert_eq!(*title, expected);
            assert_eq!(body, "Waiting for input");
        }
        other => panic!("{other:?}"),
    }
}

#[test]
fn a_body_arriving_later_replaces_the_notification() {
    let mut f = fx();
    let bg = f.bg.0;
    f.feed(bg, WORKING_TITLE);
    f.feed(bg, WAITING_TITLE);
    let _ = f.cmds();
    f.feed(bg, b"\x1b]9;Claude needs your permission to use Bash\x07");
    assert_eq!(
        posted_body(&f.cmds()).as_deref(),
        Some("Claude needs your permission to use Bash")
    );
}

#[test]
fn the_active_terminal_in_a_focused_window_gets_no_os_notification() {
    let mut f = fx();
    let active = f.active.0;
    f.feed(active, b"\x1b]9;done\x07");
    assert!(f.cmds().is_empty());
}

#[test]
fn os_notification_is_removed_on_every_exit_path() {
    // input (outside Phase A), working title, OSC 133 D, close, Reconnect,
    // reap (the shell died), delete project
    for exit in [
        "input",
        "title",
        "osc133",
        "close",
        "reconnect",
        "reap",
        "delete_project",
    ] {
        let mut f = fx();
        let mut bg = f.bg.0;
        if exit == "delete_project" {
            // A background terminal in its own (non-default) project.
            let (_pid, tid, fake) = f.app.test_add_project_with_fake_terminal();
            fake.lock().unwrap().push_incoming(b"\x1b]9;waiting\x07");
            f.app.test_pump_all_sessions();
            f.app.test_run_notification_syncs();
            bg = tid;
        } else {
            f.feed(bg, b"\x1b]9;waiting\x07");
        }
        assert_eq!(f.cmds().len(), 1, "{exit}: posted");
        match exit {
            "input" => {
                f.app.test_send_user_input(bg, b"y");
                f.frame();
            }
            "title" => f.feed(bg, WORKING_TITLE),
            "osc133" => f.feed(bg, b"\x1b]133;C\x07\x1b]133;D;0\x07"),
            "close" => {
                f.app.close_terminal(bg);
                f.frame();
            }
            "reconnect" => {
                f.app
                    .reconnect_terminal_with_pty(bg, Box::new(FakePty::new()));
                f.frame();
            }
            "reap" => {
                f.app.simulate_session_exit(bg, Some(1), false);
                f.frame();
            }
            "delete_project" => {
                use noriba_gui::state::modal::Modal;
                let pid = f.app.state().find_project_of(bg).expect("project of bg");
                f.app
                    .push_modal(Modal::delete_project(pid, "other".into(), 1));
                f.app.modal_stack_mut()[0].focused_ordinal = 1;
                f.app.confirm_top_modal();
                let deadline = Instant::now() + Duration::from_secs(3);
                while !f.app.modal_stack().is_empty() && Instant::now() < deadline {
                    f.app.drive_modal_animation();
                    std::thread::sleep(Duration::from_millis(10));
                }
                assert!(f.app.modal_stack().is_empty(), "the modal closed in time");
                assert!(!f.app.has_terminal(bg), "the project's terminal is gone");
                f.frame();
            }
            _ => unreachable!(),
        }
        assert_eq!(f.cmds(), vec![C::Remove { tid: bg }], "{exit}");
    }
}

#[test]
fn turning_the_setting_off_removes_all() {
    let mut f = fx();
    let bg = f.bg.0;
    f.feed(bg, b"\x1b]9;waiting\x07");
    let _ = f.cmds();
    f.app.settings.notification.os_notifications = false;
    f.app.os_notify_disable();
    assert_eq!(f.cmds(), vec![C::RemoveAll]);
}

#[test]
fn unavailable_platform_posts_nothing_and_still_flashes() {
    let mut f = fx();
    f.app
        .window()
        .test_set_os_notify_availability(OsNotifyAvailability::Unavailable(
            UnavailableReason::NotBundled,
        ));
    f.app.set_window_active_for_test(false);
    let bg = f.bg.0;
    f.feed(bg, b"\x1b]9;waiting\x07");
    assert!(f.cmds().is_empty());
    assert!(
        f.app.flash_taskbar_call_count() >= 1,
        "the taskbar / Dock fallback stays"
    );
}

#[test]
fn click_activates_the_terminal_and_brings_noriba_forward() {
    let mut f = fx();
    let bg = f.bg.0;
    f.feed(bg, b"\x1b]9;waiting\x07");
    let _ = f.cmds();
    f.app.on_os_notification_clicked(bg);
    assert_eq!(f.app.state().active_terminal, Some(bg));
    assert_eq!(f.app.window().test_bring_to_front_requests(), 1);
    f.frame(); // window active + newly seen -> acknowledged -> removed
    assert_eq!(f.cmds(), vec![C::Remove { tid: bg }]);
}

#[test]
fn click_under_a_modal_brings_forward_without_switching() {
    let mut f = fx();
    let (active, bg) = (f.active.0, f.bg.0);
    f.feed(bg, b"\x1b]9;waiting\x07");
    f.app.open_terminal_settings_modal();
    f.app.on_os_notification_clicked(bg);
    assert_eq!(f.app.state().active_terminal, Some(active));
    assert_eq!(f.app.window().test_bring_to_front_requests(), 1);
    assert!(!f.app.state().modal_stack.is_empty());
}

#[test]
fn click_for_an_unknown_terminal_is_ignored() {
    let mut f = fx();
    f.app.on_os_notification_clicked(TerminalId::new());
    assert_eq!(f.app.window().test_bring_to_front_requests(), 0);
}

#[test]
fn saving_terminal_settings_with_os_notifications_off_removes_all() {
    use noriba_gui::state::modal::ModalForm;
    use noriba_gui::widget_id::WidgetId;

    let mut f = fx();
    let bg = f.bg.0;
    f.feed(bg, b"\x1b]9;waiting\x07");
    let _ = f.cmds();
    f.app.open_terminal_settings_modal();
    let settings = {
        let modal = f.app.test_state_mut().modal_stack.last_mut().unwrap();
        let ModalForm::TerminalSettings(state) = &mut modal.form else {
            panic!("Terminal Settings modal expected");
        };
        assert!(
            state.os_notifications,
            "the modal starts from the stored value"
        );
        state.handle_click(WidgetId::TerminalSettingsOsNotifications);
        state.to_settings()
    };
    f.app.confirm_terminal_settings(settings.0, settings.1);
    assert!(!f.app.settings.notification.os_notifications);
    assert_eq!(f.cmds(), vec![C::RemoveAll]);
}

fn settings_hint(app: &App) -> Option<&'static str> {
    app.state().modal_stack.iter().find_map(|m| match &m.form {
        ModalForm::TerminalSettings(s) => Some(s.os_notify_hint),
        _ => None,
    })?
}

#[test]
fn terminal_settings_hint_follows_availability_while_open() {
    let mut f = fx();
    f.app.open_terminal_settings_modal();
    assert_eq!(settings_hint(&f.app), None);
    let denied = OsNotifyAvailability::Unavailable(UnavailableReason::DeniedBySystem);
    f.app.window().test_set_os_notify_availability(denied);
    f.frame();
    assert_eq!(settings_hint(&f.app), hint_for(denied));
    assert!(settings_hint(&f.app).is_some());
    f.app
        .window()
        .test_set_os_notify_availability(OsNotifyAvailability::Available);
    f.frame();
    assert_eq!(
        settings_hint(&f.app),
        None,
        "the hint clears when allowed again"
    );
}
