//! #169: a page's alert / confirm / prompt / beforeunload and the download
//! confirmation (spec §4 [dialogs], §5.8).

use std::time::{Duration, Instant};

use noriba_viewer::web::WebUrl;

use crate::app::App;
use crate::browser::event::{BrowserCommand, BrowserEvent, DialogAnswer, DialogKind};
use crate::dispatch::WidgetAction;
use crate::state::ids::TerminalId;
use crate::state::modal::{ModalForm, SAVE_GUARD};
use crate::state::shell_choice::available_picker_shells;
use noriba_gallery::primitives::KeyMods;

fn two_terminals() -> (App, TerminalId, TerminalId) {
    let mut app = App::new_test_app().unwrap();
    app.test_disable_viewer_watch();
    app.enable_fake_spawn_for_test();
    let a = app.test_seed_active_terminal();
    let b = app
        .spawn_terminal(available_picker_shells()[0].shell)
        .expect("second terminal");
    app.dispatch(WidgetAction::SelectTerminal(a));
    for t in [a, b] {
        app.test_state_mut()
            .open_web(t, WebUrl::parse("https://docs.google.com/d/1").unwrap());
    }
    app.resize(1600, 900);
    app.render().expect("render");
    (app, a, b)
}

fn generation(app: &App, t: TerminalId) -> u64 {
    app.state().browser.get(t).unwrap().generation
}

fn dialog(request: u64, kind: DialogKind) -> BrowserEvent {
    BrowserEvent::Dialog {
        request,
        kind,
        domain: "docs.google.com".into(),
        message: "Leave?".into(),
        default_text: "default".into(),
    }
}

fn answers(app: &App) -> Vec<(TerminalId, BrowserCommand)> {
    app.window().test_browser_commands()
}

fn download_opened_at(app: &App) -> Instant {
    match &app.modal_stack().last().expect("a modal").form {
        ModalForm::BrowserDownload { opened_at, .. } => *opened_at,
        _ => panic!("a download confirmation"),
    }
}

/// Lets the dialog on top pass its answer guard (as time passing would).
fn age_dialog(app: &mut App) {
    if let ModalForm::BrowserDialog { opened_at, .. } =
        &mut app.test_state_mut().modal_stack.last_mut().unwrap().form
    {
        *opened_at = Instant::now() - SAVE_GUARD * 4;
    }
}

fn type_text(app: &mut App, text: &str) {
    for c in text.chars() {
        app.dispatch_key_maybe_modal_outcome(0, KeyMods::default(), Some(c));
    }
}

fn answer_of(app: &App) -> Option<DialogAnswer> {
    answers(app).into_iter().rev().find_map(|(_, c)| match c {
        BrowserCommand::AnswerDialog { answer, .. } => Some(answer),
        _ => None,
    })
}

fn settle(app: &mut App) {
    for _ in 0..200 {
        app.drive_modal_animation();
        if app.state().modal_stack.is_empty() {
            return;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    panic!("the modal never closed");
}

#[test]
fn a_dialog_is_shown_only_for_the_visible_front_page_and_hidden_ones_are_answered_at_once() {
    let _guard = super::viewer_test_guard();
    let (mut app, a, b) = two_terminals();
    let (ga, gb) = (generation(&app, a), generation(&app, b));

    // The active terminal's front page: shown, with the page's domain.
    app.on_browser_event(a, ga, dialog(1, DialogKind::Confirm));
    assert_eq!(app.modal_stack().len(), 1);
    assert!(matches!(
        &app.modal_stack()[0].form,
        ModalForm::BrowserDialog { domain, request: 1, .. } if domain == "docs.google.com"
    ));
    assert!(answers(&app).is_empty());

    // A background terminal's dialog is answered with the harmless answer.
    app.on_browser_event(b, gb, dialog(2, DialogKind::Confirm));
    assert_eq!(app.modal_stack().len(), 1, "no second modal");
    assert_eq!(
        answers(&app),
        vec![(
            b,
            BrowserCommand::AnswerDialog {
                request: 2,
                answer: DialogAnswer::Cancel
            }
        )]
    );
    // Each kind has its own do-nothing answer.
    app.on_browser_event(b, gb, dialog(3, DialogKind::Alert));
    app.on_browser_event(b, gb, dialog(4, DialogKind::BeforeUnload));
    let last_two: Vec<_> = answers(&app).into_iter().rev().take(2).rev().collect();
    assert_eq!(
        last_two,
        vec![
            (
                b,
                BrowserCommand::AnswerDialog {
                    request: 3,
                    answer: DialogAnswer::Ok
                }
            ),
            (
                b,
                BrowserCommand::AnswerDialog {
                    request: 4,
                    answer: DialogAnswer::Leave
                }
            ),
        ]
    );
}

#[test]
fn a_dialog_while_the_window_is_minimized_is_answered_at_once() {
    let _guard = super::viewer_test_guard();
    let (mut app, a, _) = two_terminals();
    let g = generation(&app, a);
    app.test_state_mut().window_state.minimized = true;
    app.on_browser_event(a, g, dialog(7, DialogKind::Confirm));
    assert!(app.modal_stack().is_empty());
    assert_eq!(answers(&app).len(), 1);
}

#[test]
fn confirming_answers_ok_and_cancelling_answers_the_harmless_answer() {
    let _guard = super::viewer_test_guard();
    let (mut app, a, _) = two_terminals();
    let g = generation(&app, a);
    app.on_browser_event(a, g, dialog(1, DialogKind::Prompt));
    age_dialog(&mut app);
    app.dispatch(WidgetAction::ModalDestructive);
    settle(&mut app);
    app.on_browser_event(a, g, dialog(2, DialogKind::Confirm));
    app.close_top_modal_cancel();
    settle(&mut app);
    app.on_browser_event(a, g, dialog(3, DialogKind::BeforeUnload));
    app.close_top_modal_cancel();
    settle(&mut app);
    let got: Vec<DialogAnswer> = answers(&app)
        .into_iter()
        .filter_map(|(_, c)| match c {
            BrowserCommand::AnswerDialog { answer, .. } => Some(answer),
            _ => None,
        })
        .collect();
    assert_eq!(
        got,
        vec![
            DialogAnswer::Text("default".into()),
            DialogAnswer::Cancel,
            DialogAnswer::Stay,
        ]
    );
}

#[test]
fn the_third_dialog_within_ten_seconds_offers_mute_and_mute_dismisses_until_navigation() {
    let _guard = super::viewer_test_guard();
    let (mut app, a, _) = two_terminals();
    let g = generation(&app, a);
    let t0 = Instant::now();
    let mut offered = Vec::new();
    for i in 0..3u64 {
        app.test_on_browser_event_at(a, g, dialog(i, DialogKind::Alert), t0);
        offered.push(matches!(
            &app.modal_stack().last().unwrap().form,
            ModalForm::BrowserDialog {
                offer_mute: true,
                ..
            }
        ));
        // Alert: dismissing answers Ok (the page waits for it).
        app.close_top_modal_cancel();
        settle(&mut app);
    }
    assert_eq!(offered, vec![false, false, true]);

    // The fourth: check the "Stop dialogs from this page" box, then answer
    // (Cancel): the harmless answer, and the document is muted.
    app.test_on_browser_event_at(a, g, dialog(10, DialogKind::Confirm), t0);
    app.dispatch(WidgetAction::ModalStop);
    app.dispatch(WidgetAction::ModalCancel);
    settle(&mut app);
    app.test_on_browser_event_at(a, g, dialog(11, DialogKind::Confirm), t0);
    assert!(
        app.modal_stack().is_empty(),
        "muted: answered automatically"
    );
    assert!(matches!(
        answers(&app).last(),
        Some((
            _,
            BrowserCommand::AnswerDialog {
                request: 11,
                answer: DialogAnswer::Cancel
            }
        ))
    ));

    // A navigation starts a new document: dialogs show again.
    app.test_on_browser_event_at(a, g, BrowserEvent::NavigationStarting, t0);
    app.test_on_browser_event_at(a, g, dialog(12, DialogKind::Confirm), t0);
    assert_eq!(app.modal_stack().len(), 1);
}

#[test]
fn closing_a_terminal_drops_its_browser_modals() {
    let _guard = super::viewer_test_guard();
    let (mut app, a, _) = two_terminals();
    let g = generation(&app, a);
    app.on_browser_event(a, g, dialog(1, DialogKind::Confirm));
    assert_eq!(app.modal_stack().len(), 1);
    // A second modal (a download) for the same terminal, stacked on top.
    app.on_browser_event(
        a,
        g,
        BrowserEvent::DownloadConfirm {
            request: 5,
            file_name: "setup.exe".into(),
        },
    );
    assert_eq!(app.modal_stack().len(), 2);
    app.close_terminal(a);
    assert!(app.modal_stack().is_empty());
    let cmds = answers(&app);
    assert!(cmds.contains(&(
        a,
        BrowserCommand::AnswerDialog {
            request: 1,
            answer: DialogAnswer::Cancel
        }
    )));
    assert!(cmds.contains(&(
        a,
        BrowserCommand::ResolveDownload {
            request: 5,
            keep: false
        }
    )));
    // The answers go out before the view is closed.
    let close_at = cmds
        .iter()
        .position(|c| *c == (a, BrowserCommand::Close))
        .expect("a Close");
    assert!(close_at > 1);
}

#[test]
fn an_executable_download_asks_save_or_discard() {
    let _guard = super::viewer_test_guard();
    let (mut app, a, _) = two_terminals();
    let g = generation(&app, a);
    let confirm = |request| BrowserEvent::DownloadConfirm {
        request,
        file_name: "setup\u{202E}.exe".into(),
    };
    app.on_browser_event(a, g, confirm(1));
    assert!(matches!(
        &app.modal_stack()[0].form,
        ModalForm::BrowserDownload { file_name, request: 1, .. } if file_name == "setup.exe"
    ));
    // Discard (Cancel, Esc) resolves keep: false.
    app.close_top_modal_cancel();
    settle(&mut app);
    assert_eq!(
        answers(&app).last(),
        Some(&(
            a,
            BrowserCommand::ResolveDownload {
                request: 1,
                keep: false
            }
        ))
    );
    // Save resolves keep: true (once the guard after opening has passed).
    app.on_browser_event(a, g, confirm(2));
    let opened = download_opened_at(&app);
    app.confirm_top_browser_modal_at(opened + SAVE_GUARD);
    settle(&mut app);
    assert_eq!(
        answers(&app).last(),
        Some(&(
            a,
            BrowserCommand::ResolveDownload {
                request: 2,
                keep: true
            }
        ))
    );
}

#[test]
fn a_download_nobody_can_see_is_discarded_at_once() {
    let _guard = super::viewer_test_guard();
    let (mut app, _, b) = two_terminals();
    let g = generation(&app, b);
    app.on_browser_event(
        b,
        g,
        BrowserEvent::DownloadConfirm {
            request: 9,
            file_name: "a.exe".into(),
        },
    );
    assert!(app.modal_stack().is_empty());
    assert_eq!(
        answers(&app),
        vec![(
            b,
            BrowserCommand::ResolveDownload {
                request: 9,
                keep: false
            }
        )]
    );
}

#[test]
fn the_link_confirmation_and_clear_data_confirmation_act_only_on_confirm() {
    let _guard = super::viewer_test_guard();
    let (mut app, a, b) = two_terminals();
    app.push_modal(crate::state::modal::Modal::open_in_browser(
        b,
        "https://example.org/x".into(),
    ));
    app.close_top_modal_cancel();
    settle(&mut app);
    assert_eq!(
        app.state().browser.get(b).unwrap().url.as_str(),
        "https://docs.google.com/d/1"
    );
    app.push_modal(crate::state::modal::Modal::open_in_browser(
        b,
        "https://example.org/x".into(),
    ));
    app.dispatch(WidgetAction::ModalDestructive);
    settle(&mut app);
    assert_eq!(
        app.state()
            .browser
            .get(b)
            .unwrap()
            .navigation_url()
            .as_str(),
        "https://example.org/x"
    );
    // Opening in a background terminal moves nothing.
    assert_eq!(app.state().active_terminal, Some(a));

    app.push_modal(crate::state::modal::Modal::clear_browser_data());
    app.close_top_modal_cancel();
    settle(&mut app);
    assert_eq!(app.window().test_browser_clear_data_requests(), 0);
    app.push_modal(crate::state::modal::Modal::clear_browser_data());
    app.dispatch(WidgetAction::ModalDestructive);
    settle(&mut app);
    assert_eq!(app.window().test_browser_clear_data_requests(), 1);
}

#[test]
fn clearing_browser_data_works_with_no_terminal_and_no_web_view() {
    let _guard = super::viewer_test_guard();
    let mut app = App::new_test_app().unwrap();
    assert_eq!(app.state().active_terminal, None);
    app.push_modal(crate::state::modal::Modal::clear_browser_data());
    app.close_top_modal_cancel();
    settle(&mut app);
    assert_eq!(app.window().test_browser_clear_data_requests(), 0);
    app.push_modal(crate::state::modal::Modal::clear_browser_data());
    app.dispatch(WidgetAction::ModalDestructive);
    settle(&mut app);
    assert_eq!(app.window().test_browser_clear_data_requests(), 1);
    assert!(app.window().test_browser_commands().is_empty());
}

fn burst(app: &mut App, a: TerminalId, kind: DialogKind) {
    let g = generation(app, a);
    let t0 = Instant::now();
    for i in 0..3u64 {
        app.test_on_browser_event_at(a, g, dialog(i, kind), t0);
        if i < 2 {
            app.close_top_modal_cancel();
            settle(app);
        }
    }
}

#[test]
fn an_alert_burst_can_be_muted_and_stop_is_a_control_of_its_own() {
    let _guard = super::viewer_test_guard();
    let (mut app, a, _) = two_terminals();
    burst(&mut app, a, DialogKind::Alert);
    let top = app.modal_stack().last().unwrap();
    assert_eq!(
        top.browser_slot(),
        Some(crate::state::modal::BrowserSlot::Action)
    );
    // OK is the first control; the box is after it and only takes effect
    // together with the answer.
    app.dispatch(WidgetAction::ModalStop);
    assert_eq!(
        app.modal_stack().len(),
        1,
        "checking the box answers nothing"
    );
    age_dialog(&mut app);
    app.dispatch(WidgetAction::ModalPrimary);
    settle(&mut app);
    assert_eq!(answer_of(&app), Some(DialogAnswer::Ok));
    let g = generation(&app, a);
    app.on_browser_event(a, g, dialog(50, DialogKind::Alert));
    assert!(app.modal_stack().is_empty(), "muted: answered at once");
}

#[test]
fn a_burst_beforeunload_still_offers_stay_and_stay_answers_stay() {
    let _guard = super::viewer_test_guard();
    let (mut app, a, _) = two_terminals();
    burst(&mut app, a, DialogKind::BeforeUnload);
    assert!(matches!(
        &app.modal_stack().last().unwrap().form,
        ModalForm::BrowserDialog {
            offer_mute: true,
            kind: DialogKind::BeforeUnload,
            ..
        }
    ));
    app.dispatch(WidgetAction::ModalCancel);
    settle(&mut app);
    assert_eq!(answer_of(&app), Some(DialogAnswer::Stay));

    // With the box checked, Stay answers Stay and the page is muted.
    let (mut app, a, _) = two_terminals();
    burst(&mut app, a, DialogKind::BeforeUnload);
    app.dispatch(WidgetAction::ModalStop);
    app.dispatch(WidgetAction::ModalCancel);
    settle(&mut app);
    assert_eq!(answer_of(&app), Some(DialogAnswer::Stay));
    let g = generation(&app, a);
    app.on_browser_event(a, g, dialog(60, DialogKind::BeforeUnload));
    assert!(app.modal_stack().is_empty(), "muted: answered at once");
}

#[test]
fn a_prompt_answers_the_text_typed_into_its_field() {
    let _guard = super::viewer_test_guard();
    let (mut app, a, _) = two_terminals();
    let g = generation(&app, a);
    // The page holds the keyboard: the prompt starts in its field.
    app.set_browser_focused(true);
    app.on_browser_event(a, g, dialog(1, DialogKind::Prompt));
    assert_eq!(
        app.state().focused_widget,
        crate::widget_id::WidgetId::ModalTextField
    );
    type_text(&mut app, "!");
    // Enter in the field is OK, with the typed text.
    age_dialog(&mut app);
    app.confirm_top_modal();
    settle(&mut app);
    assert_eq!(answer_of(&app), Some(DialogAnswer::Text("default!".into())));

    // Cancel answers Cancel, whatever was typed.
    app.on_browser_event(a, g, dialog(2, DialogKind::Prompt));
    type_text(&mut app, "x");
    app.close_top_modal_cancel();
    settle(&mut app);
    assert_eq!(answer_of(&app), Some(DialogAnswer::Cancel));
}

#[test]
fn an_occluded_but_not_minimized_window_still_shows_the_dialog() {
    let _guard = super::viewer_test_guard();
    let (mut app, a, _) = two_terminals();
    let g = generation(&app, a);
    app.set_window_occluded(true);
    app.on_browser_event(a, g, dialog(1, DialogKind::Confirm));
    assert_eq!(app.modal_stack().len(), 1);
    assert!(answers(&app).is_empty());
}

#[test]
fn save_ignores_the_user_for_a_moment_after_the_download_modal_opens() {
    let _guard = super::viewer_test_guard();
    let (mut app, a, _) = two_terminals();
    let g = generation(&app, a);
    app.on_browser_event(
        a,
        g,
        BrowserEvent::DownloadConfirm {
            request: 1,
            file_name: "setup.exe".into(),
        },
    );
    let opened = download_opened_at(&app);
    app.confirm_top_browser_modal_at(opened + SAVE_GUARD / 5);
    assert_eq!(app.modal_stack().len(), 1, "an early click does nothing");
    assert!(answers(&app).is_empty());
    app.confirm_top_browser_modal_at(opened + SAVE_GUARD);
    settle(&mut app);
    assert_eq!(
        answers(&app).last(),
        Some(&(
            a,
            BrowserCommand::ResolveDownload {
                request: 1,
                keep: true
            }
        ))
    );
}

#[test]
fn a_document_gets_a_few_download_confirmations_and_the_rest_are_discarded() {
    let _guard = super::viewer_test_guard();
    let (mut app, a, _) = two_terminals();
    let g = generation(&app, a);
    let ask = |app: &mut App, request| {
        app.on_browser_event(
            a,
            g,
            BrowserEvent::DownloadConfirm {
                request,
                file_name: "a.exe".into(),
            },
        );
    };
    for r in 0..3 {
        ask(&mut app, r);
        app.close_top_modal_cancel();
        settle(&mut app);
    }
    let before = answers(&app).len();
    ask(&mut app, 9);
    assert!(app.modal_stack().is_empty(), "no fourth question");
    assert_eq!(
        answers(&app).get(before),
        Some(&(
            a,
            BrowserCommand::ResolveDownload {
                request: 9,
                keep: false
            }
        ))
    );
    // A new document starts over.
    app.test_on_browser_event_at(a, g, BrowserEvent::NavigationStarting, Instant::now());
    ask(&mut app, 10);
    assert_eq!(app.modal_stack().len(), 1);
}

#[test]
fn a_covered_window_keeps_the_download_modal() {
    let _guard = super::viewer_test_guard();
    let (mut app, a, _) = two_terminals();
    let g = generation(&app, a);
    app.set_window_occluded(true);
    app.on_browser_event(
        a,
        g,
        BrowserEvent::DownloadConfirm {
            request: 4,
            file_name: "a.exe".into(),
        },
    );
    assert_eq!(app.modal_stack().len(), 1, "asked, not dropped");
    // Shown again, it can be answered once its guard has passed.
    app.set_window_occluded(false);
    let opened = download_opened_at(&app);
    app.confirm_top_browser_modal_at(opened + SAVE_GUARD);
    settle(&mut app);
    assert_eq!(
        answers(&app).last(),
        Some(&(
            a,
            BrowserCommand::ResolveDownload {
                request: 4,
                keep: true
            }
        ))
    );
}

#[test]
fn a_minimized_window_still_discards_the_download() {
    let _guard = super::viewer_test_guard();
    let (mut app, a, _) = two_terminals();
    let g = generation(&app, a);
    app.test_state_mut().window_state.minimized = true;
    app.on_browser_event(
        a,
        g,
        BrowserEvent::DownloadConfirm {
            request: 5,
            file_name: "a.exe".into(),
        },
    );
    assert!(app.modal_stack().is_empty());
}

#[test]
fn the_stop_box_is_a_row_under_the_message_that_enter_and_space_toggle() {
    use crate::widget_tree::node::ModalFormView;
    let _guard = super::viewer_test_guard();
    let (mut app, a, _) = two_terminals();
    burst(&mut app, a, DialogKind::Prompt);
    let top = app.test_state_mut().modal_stack.last_mut().unwrap();
    let view = top.build_form_view(
        &[],
        noriba_gallery::primitives::Rect::new(0.0, 0.0, 1600.0, 900.0),
    );
    let ModalFormView::Confirm {
        buttons,
        field,
        stop,
        ..
    } = view
    else {
        panic!("a confirm view");
    };
    assert_eq!(buttons.len(), 2, "exactly the two footer buttons");
    let stop = stop.expect("the box");
    assert_eq!(stop.label, "Stop dialogs from this page");
    assert!(!stop.checked);
    assert!(stop.rect.y >= field.expect("a prompt field").rect.bottom());
    assert!(buttons.iter().all(|b| b.rect.y >= stop.rect.bottom()));

    // Focus the box: Enter and Space toggle it and answer nothing.
    let last = app.state().modal_stack.last().unwrap().focusable_count() - 1;
    app.test_state_mut()
        .modal_stack
        .last_mut()
        .unwrap()
        .focused_ordinal = last;
    app.dispatch_key_maybe_modal_outcome(0x0D, KeyMods::default(), None);
    assert_eq!(app.modal_stack().len(), 1);
    app.dispatch_key_maybe_modal_outcome(0x20, KeyMods::default(), None);
    assert_eq!(app.modal_stack().len(), 1);
    assert!(matches!(
        &app.modal_stack()[0].form,
        ModalForm::BrowserDialog {
            stop_checked: false,
            ..
        }
    ));
    app.dispatch_key_maybe_modal_outcome(0x20, KeyMods::default(), None);
    assert!(matches!(
        &app.modal_stack()[0].form,
        ModalForm::BrowserDialog {
            stop_checked: true,
            ..
        }
    ));
}

/// Opens a download modal, backdates its guard, runs `transition`, and checks
/// the guard started over: opened_at moved on and an early Save is ignored.
fn guard_restarts_on(transition: impl FnOnce(&mut App)) {
    let _guard = super::viewer_test_guard();
    let (mut app, a, _) = two_terminals();
    let g = generation(&app, a);
    app.on_browser_event(
        a,
        g,
        BrowserEvent::DownloadConfirm {
            request: 1,
            file_name: "a.exe".into(),
        },
    );
    let backdated = Instant::now() - SAVE_GUARD * 4;
    if let ModalForm::BrowserDownload { opened_at, .. } =
        &mut app.test_state_mut().modal_stack.last_mut().unwrap().form
    {
        *opened_at = backdated;
    }
    transition(&mut app);
    assert!(download_opened_at(&app) > backdated, "the guard restarted");
    app.confirm_top_browser_modal_at(backdated + SAVE_GUARD * 2);
    assert_eq!(app.modal_stack().len(), 1, "an early Save is ignored");
    assert!(answers(&app).is_empty());
}

/// The native surface of the modal (a window, a macOS sheet) appears after
/// the modal was pushed, and a sheet may be shown later still: the guard
/// counts from then, not from the push.
#[test]
fn the_save_guard_restarts_when_the_modal_surface_appears() {
    guard_restarts_on(|app| app.on_modal_surfaces_changed());
}

#[test]
fn the_save_guard_restarts_when_the_window_is_uncovered() {
    guard_restarts_on(|app| {
        app.set_window_occluded(true);
        app.set_window_occluded(false);
    });
}

#[test]
fn the_save_guard_restarts_when_the_window_is_restored() {
    guard_restarts_on(|app| {
        app.set_window_minimized(true);
        app.set_window_minimized(false);
    });
}

#[test]
fn the_save_guard_restarts_when_the_window_is_activated() {
    guard_restarts_on(|app| {
        app.set_window_focus(false);
        app.set_window_focus(true);
    });
}

#[test]
fn removing_a_browser_modal_beneath_another_keeps_the_per_modal_bookkeeping_in_step() {
    let _guard = super::viewer_test_guard();
    let (mut app, a, _) = two_terminals();
    let g = generation(&app, a);
    let focus_before_the_dialog = app.state().focused_widget.clone();
    app.on_browser_event(a, g, dialog(1, DialogKind::Confirm));
    app.push_modal(crate::state::modal::Modal::clear_browser_data());
    assert_eq!(app.modal_stack().len(), 2);
    assert_eq!(app.modal_surface_ids.len(), 2);
    let ids_before = app.modal_surface_ids.clone();
    assert_eq!(app.state().focus_before_modal.len(), 2);

    // The dialog is not on top: it is removed from beneath the other modal.
    app.drop_browser_modals(a);
    assert_eq!(app.modal_stack().len(), 1);
    assert!(matches!(
        app.modal_stack()[0].form,
        ModalForm::ClearBrowserData
    ));
    assert_eq!(
        app.modal_surface_ids,
        vec![ids_before[1]],
        "the remaining modal keeps its own native window"
    );
    assert_eq!(
        app.state().focus_before_modal,
        vec![focus_before_the_dialog.clone()],
        "the remaining modal restores what was focused before the removed one"
    );
    assert!(answers(&app).contains(&(
        a,
        BrowserCommand::AnswerDialog {
            request: 1,
            answer: DialogAnswer::Cancel
        }
    )));
    app.close_top_modal_cancel();
    settle(&mut app);
    assert_eq!(app.state().focused_widget, focus_before_the_dialog);
}

#[test]
fn deleting_a_project_answers_and_closes_its_pages() {
    let _guard = super::viewer_test_guard();
    let (mut app, a, _) = two_terminals();
    let g = generation(&app, a);
    app.on_browser_event(a, g, dialog(1, DialogKind::Confirm));
    let pid = app
        .state()
        .projects
        .iter()
        .find(|p| p.terminals.iter().any(|t| t.id == a))
        .map(|p| p.id)
        .expect("a's project");
    app.push_modal(crate::state::modal::Modal::delete_project(
        pid,
        "p".into(),
        2,
    ));
    app.dispatch(WidgetAction::ModalDestructive);
    settle(&mut app);
    assert!(app.modal_stack().is_empty());
    let cmds = answers(&app);
    let answered = cmds
        .iter()
        .position(|c| {
            *c == (
                a,
                BrowserCommand::AnswerDialog {
                    request: 1,
                    answer: DialogAnswer::Cancel,
                },
            )
        })
        .expect("the dialog was answered");
    let closed = cmds
        .iter()
        .position(|c| *c == (a, BrowserCommand::Close))
        .expect("the page was closed");
    assert!(answered < closed, "answers go out before the view closes");
}

#[test]
fn replacing_a_page_answers_its_modals_with_the_harmless_answers() {
    let _guard = super::viewer_test_guard();
    let (mut app, a, _) = two_terminals();
    let g = generation(&app, a);
    app.on_browser_event(
        a,
        g,
        BrowserEvent::DownloadConfirm {
            request: 7,
            file_name: "a.exe".into(),
        },
    );
    assert_eq!(app.modal_stack().len(), 1);
    app.open_url_in_browser(a, WebUrl::parse("https://other.example/").unwrap());
    assert!(app.modal_stack().is_empty());
    assert_eq!(
        answers(&app),
        vec![(
            a,
            BrowserCommand::ResolveDownload {
                request: 7,
                keep: false
            }
        )],
        "the download is discarded and the new page is not closed"
    );
}

#[test]
fn a_pending_link_confirmation_goes_with_its_terminal() {
    let _guard = super::viewer_test_guard();
    let (mut app, a, b) = two_terminals();
    app.test_state_mut().close_web(b);
    app.push_modal(crate::state::modal::Modal::open_in_browser(
        b,
        "https://example.org/x".into(),
    ));
    assert_eq!(app.modal_stack().len(), 1);
    app.close_terminal(b);
    assert!(app.modal_stack().is_empty());
    let _ = a;
}

#[test]
fn keys_right_after_a_prompt_appears_do_not_answer_it_and_it_starts_on_cancel() {
    let _guard = super::viewer_test_guard();
    let (mut app, a, _) = two_terminals();
    let g = generation(&app, a);
    // The page did not hold the keyboard: the user is typing in a terminal.
    assert!(!app.browser_focused());
    app.on_browser_event(a, g, dialog(1, DialogKind::Prompt));
    assert_eq!(
        app.state().focused_widget,
        crate::widget_id::WidgetId::ModalSecondaryButton,
        "Cancel, field unfocused"
    );
    type_text(&mut app, "hunter2");
    let ModalForm::BrowserDialog { input, .. } = &app.modal_stack().last().unwrap().form else {
        panic!("a dialog");
    };
    assert_eq!(input.text, "default", "typed text never reaches the field");
    // Enter right after arrival does not submit it.
    assert!(app.confirm_top_browser_modal());
    assert_eq!(app.modal_stack().len(), 1);
    assert!(answers(&app).is_empty());
    // After the guard the answer goes through, and it is the typed-for-nobody
    // default, not the keystrokes.
    age_dialog(&mut app);
    app.confirm_top_browser_modal();
    settle(&mut app);
    assert_eq!(answer_of(&app), Some(DialogAnswer::Text("default".into())));
}

#[test]
fn a_dialog_of_a_page_that_is_not_laid_out_is_answered_at_once() {
    let _guard = super::viewer_test_guard();
    let (mut app, a, _) = two_terminals();
    let g = generation(&app, a);
    app.note_browser_declared_for_test(None);
    app.on_browser_event(a, g, dialog(1, DialogKind::Confirm));
    assert!(app.modal_stack().is_empty());
    assert_eq!(answers(&app).len(), 1);
    app.on_browser_event(
        a,
        g,
        BrowserEvent::DownloadConfirm {
            request: 2,
            file_name: "a.exe".into(),
        },
    );
    assert!(app.modal_stack().is_empty());
    assert_eq!(
        answers(&app).last().map(|(_, c)| c.clone()),
        Some(BrowserCommand::ResolveDownload {
            request: 2,
            keep: false
        })
    );
}

#[test]
fn the_dialog_title_names_the_registrable_domain_and_never_says_nothing() {
    let _guard = super::viewer_test_guard();
    let (mut app, a, _) = two_terminals();
    let g = generation(&app, a);
    let title_of = |app: &App| app.modal_stack().last().unwrap().title().to_string();
    let ev = |domain: &str| BrowserEvent::Dialog {
        request: 1,
        kind: DialogKind::Prompt,
        domain: domain.into(),
        message: "m".into(),
        default_text: String::new(),
    };
    // A long spoof host: the registrable domain is what the title names.
    let spoof = format!("accounts.google.com.{}.evil.example", "a".repeat(150));
    app.on_browser_event(a, g, ev(&spoof));
    assert_eq!(title_of(&app), "evil.example says");
    app.close_top_modal_cancel();
    settle(&mut app);
    // A data: / srcdoc frame has no host: say it is embedded, on which page.
    app.on_browser_event(a, g, ev(""));
    // (The full sentence does not fit the title: it says so in the body.)
    assert_eq!(title_of(&app), "An embedded page says");
    let crate::widget_tree::node::ModalFormView::Confirm { body_lines, .. } = app
        .test_state_mut()
        .modal_stack
        .last_mut()
        .unwrap()
        .build_form_view(
            &[],
            noriba_gallery::primitives::Rect::new(0.0, 0.0, 1000.0, 800.0),
        )
    else {
        panic!("a confirm view");
    };
    assert_eq!(
        body_lines.first().map(String::as_str),
        Some("on google.com")
    );
}

#[test]
fn a_dialog_of_an_older_document_is_answered_when_a_new_one_commits_and_stop_mutes_its_own() {
    let _guard = super::viewer_test_guard();
    let (mut app, a, _) = two_terminals();
    let g = generation(&app, a);
    app.on_browser_event(a, g, BrowserEvent::NavigationStarting);
    let seq1 = app.state().browser.get(a).unwrap().document_seq;
    app.on_browser_event(a, g, dialog(1, DialogKind::Confirm));
    assert_eq!(app.modal_stack().len(), 1);
    // A new document commits: the old one's question is answered for the user.
    app.on_browser_event(a, g, BrowserEvent::NavigationStarting);
    assert!(app.modal_stack().is_empty());
    assert_eq!(
        answers(&app).last().map(|(_, c)| c.clone()),
        Some(BrowserCommand::AnswerDialog {
            request: 1,
            answer: DialogAnswer::Cancel
        })
    );
    let seq2 = app.state().browser.get(a).unwrap().document_seq;
    assert!(seq2 > seq1);
    // The recorded document is what "Stop dialogs" mutes.
    let t0 = Instant::now();
    app.test_on_browser_event_at(a, g, dialog(2, DialogKind::Confirm), t0);
    if let ModalForm::BrowserDialog { document_seq, .. } =
        &mut app.test_state_mut().modal_stack.last_mut().unwrap().form
    {
        assert_eq!(*document_seq, seq2);
        *document_seq = seq1;
    }
    app.dispatch(WidgetAction::ModalCancel);
    settle(&mut app);
    // (Stop was not checked, so nothing is muted yet.)
    app.test_on_browser_event_at(a, g, dialog(3, DialogKind::Confirm), t0);
    assert_eq!(app.modal_stack().len(), 1);
}

#[test]
fn a_modal_that_comes_to_the_top_again_restarts_the_answer_guards() {
    let _guard = super::viewer_test_guard();
    let (mut app, a, _) = two_terminals();
    let g = generation(&app, a);
    app.on_browser_event(
        a,
        g,
        BrowserEvent::DownloadConfirm {
            request: 1,
            file_name: "a.exe".into(),
        },
    );
    let backdated = Instant::now() - SAVE_GUARD * 4;
    if let ModalForm::BrowserDownload { opened_at, .. } =
        &mut app.test_state_mut().modal_stack.last_mut().unwrap().form
    {
        *opened_at = backdated;
    }
    // An alert opens over it and is closed: the download is on top again.
    app.on_browser_event(a, g, dialog(2, DialogKind::Alert));
    let _ = app.pop_modal();
    assert!(download_opened_at(&app) > backdated, "the guard restarted");
    app.confirm_top_browser_modal_at(backdated + SAVE_GUARD * 2);
    assert_eq!(app.modal_stack().len(), 1, "an early Save is ignored");
}
