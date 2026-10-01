#![cfg(target_os = "windows")]
//! v0.4.17 layer (b): OS messages through the real `wnd_proc` into the real
//! `Runner` -> `InputRouter` -> `App`, with a FakePty session, the test
//! window's in-memory clipboard and the recorded Explorer opens.

use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use noriba_config::settings::{ClipboardSettings, SettingsState};
use noriba_gui::app::App;
use noriba_gui::crash::PreviousCrash;
use noriba_gui::state::app_state::ToastItem;
use noriba_gui::state::ids::TerminalId;
use noriba_gui::state::session_status::SessionStatus;
use noriba_gui::widget_id::WidgetId;
use noriba_gui::window::test_synth::{HandlerHarness, install_handler_for_test};
use noriba_gui::window::{Runner, WM_NORIBA_WAKE, Window};
use noriba_pty::FakePty;
use noriba_terminal::ShellIntegrationEvent;
use windows::Win32::System::SystemServices::{MK_LBUTTON, MK_RBUTTON};
use windows::Win32::UI::Input::KeyboardAndMouse::GetCapture;
use windows::Win32::UI::WindowsAndMessaging::{
    IsIconic, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_PAINT, WM_RBUTTONDOWN, WM_RBUTTONUP,
};

const LBTN: u32 = MK_LBUTTON.0;
const RBTN: u32 = MK_RBUTTON.0;

struct E2e {
    h: HandlerHarness<Runner>,
    fake: Arc<Mutex<FakePty>>,
    tid: TerminalId,
}

fn settings(copy_on_select: bool, right_click_paste: bool) -> SettingsState {
    SettingsState {
        clipboard: ClipboardSettings {
            copy_on_select,
            right_click_paste,
        },
        ..SettingsState::default()
    }
}

fn e2e_with(settings: SettingsState, previous_crashes: Vec<PreviousCrash>) -> E2e {
    let window = Window::create_test_with_real_proc().expect("real-proc test window");
    let mut app = App::new_test_app_on(window, settings, previous_crashes).expect("test app");
    let (tid, fake) = app.test_seed_fake_session();
    let h = install_handler_for_test(window, Runner::new(app));
    E2e { h, fake, tid }
}

fn e2e() -> E2e {
    e2e_with(settings(false, false), Vec::new())
}

impl E2e {
    fn app(&self) -> &App {
        self.h.handler().app()
    }
    fn app_mut(&mut self) -> &mut App {
        self.h.handler_mut().app_mut()
    }
    fn paint(&mut self) {
        self.h.send(WM_PAINT, 0, 0);
    }
    /// Lay out a frame (WM_PAINT -> Runner::on_paint) and return the
    /// physical pixel at the centre of grid cell `(col, row)`.
    fn cell(&mut self, col: u16, row: u16) -> (i32, i32) {
        self.paint();
        self.app()
            .test_cell_center_px(col, row)
            .expect("main terminal laid out")
    }
    fn feed(&mut self, bytes: &[u8]) {
        self.fake.lock().unwrap().push_incoming(bytes);
        self.app_mut().test_pump_all_sessions();
    }
    fn outgoing(&self) -> Vec<u8> {
        self.fake.lock().unwrap().outgoing().to_vec()
    }
    fn click(&mut self, (x, y): (i32, i32)) {
        self.h.mouse(WM_LBUTTONDOWN, x, y, LBTN);
        self.h.mouse(WM_LBUTTONUP, x, y, 0);
    }
}

// ---- CLIP-029 (b) -------------------------------------------------------------

#[test]
fn after_both_buttons_are_released_a_left_click_reaches_the_mouse_app() {
    for right_first in [true, false] {
        let mut e = e2e();
        e.feed(b"\x1b[?1002h\x1b[?1006h");
        let (x, y) = e.cell(2, 1);
        e.h.mouse(WM_LBUTTONDOWN, x, y, LBTN);
        e.h.mouse(WM_RBUTTONDOWN, x, y, LBTN | RBTN);
        if right_first {
            e.h.mouse(WM_RBUTTONUP, x, y, LBTN);
            e.h.mouse(WM_LBUTTONUP, x, y, 0);
        } else {
            e.h.mouse(WM_LBUTTONUP, x, y, RBTN);
            e.h.mouse(WM_RBUTTONUP, x, y, 0);
        }
        assert!(
            unsafe { GetCapture() }.0.is_null(),
            "capture released (right_first = {right_first})"
        );
        let before = e.outgoing().len();
        e.click((x, y));
        let later = e.outgoing()[before..].to_vec();
        assert!(
            later.starts_with(b"\x1b[<0;"),
            "SGR left press reaches the app: {later:?}"
        );
        assert!(later.ends_with(b"m"), "and its release: {later:?}");
    }
}

// ---- NOTIF-007 (b) ------------------------------------------------------------

#[test]
fn minimized_window_flashes_and_keeps_the_toast_when_a_command_finishes() {
    let mut e = e2e();
    let tid = e.tid;
    e.paint();
    e.h.minimize_no_activate(); // the OS sends WM_SIZE(SIZE_MINIMIZED) -> Runner::on_minimize
    assert!(unsafe { IsIconic(e.h.hwnd()) }.as_bool());
    e.app_mut().set_session_status_for_test(
        tid,
        SessionStatus::Running {
            command: Some("Start-Sleep 6; echo done".into()),
            start: Instant::now() - Duration::from_secs(6),
        },
    );
    e.app_mut().push_shell_event_for_test(
        tid,
        ShellIntegrationEvent::CommandFinish { exit_code: Some(0) },
    );
    let before = e.app().flash_taskbar_call_count();
    e.h.send(WM_NORIBA_WAKE, 0, 0); // iconic: wnd_proc paints directly
    assert_eq!(
        e.app().flash_taskbar_call_count(),
        before + 1,
        "the taskbar flashes"
    );
    assert!(
        e.app()
            .state()
            .completion_toasts
            .iter()
            .any(|t| t.tid == tid),
        "the completion toast is left for after the restore"
    );
}

// ---- CRASH-012 ----------------------------------------------------------------

#[test]
fn startup_crash_toast_open_folder_click_opens_the_reports_dir_and_closes_the_toast() {
    let report = "crash-2026-10-01T00-00-00.000Z.json".to_string();
    let mut e = e2e_with(
        settings(false, false),
        vec![PreviousCrash {
            report_filename: report.clone(),
            summary: "panic: test".into(),
            timestamp: "2026-10-01T00:00:00Z".into(),
        }],
    );
    assert!(
        e.app()
            .state()
            .toasts
            .iter()
            .any(|t| matches!(t, ToastItem::StartupCrash { .. }))
    );
    e.paint();
    let (l, t, r, b) = e
        .app()
        .test_widget_rect_px(&WidgetId::StartupCrashToastFolderButton {
            report_filename: report.clone(),
        })
        .expect("the toast's Open reports folder button is laid out");
    e.click(((l + r) / 2, (t + b) / 2));
    assert_eq!(
        e.app().window().test_opened_folders(),
        vec![noriba_gui::crash::default_reports_dir()],
        "the toast opens the default reports dir (recorded, not opened)"
    );
    assert!(
        !e.app()
            .state()
            .toasts
            .iter()
            .any(|t| matches!(t, ToastItem::StartupCrash { .. })),
        "the toast closes"
    );
}
