//! #169 fix wave: the guards of a page's dialogs (answer guard, prompt focus,
//! on-screen check, document sequence, title), split from `browser_modals.rs`.

use std::time::Instant;

use super::browser_modals::{
    age_dialog, answer_of, answers, burst, dialog, download_opened_at, generation, settle,
    two_terminals, type_text,
};
use crate::app::App;
use crate::browser::event::{BrowserCommand, BrowserEvent, DialogAnswer, DialogKind};
use crate::dispatch::WidgetAction;
use crate::state::modal::{ModalForm, SAVE_GUARD};

#[test]
fn keys_right_after_a_prompt_appears_do_not_answer_it_and_it_starts_on_cancel() {
    let _guard = super::viewer_test_guard();
    let (mut app, a, _) = two_terminals();
    let g = generation(&app, a);
    // The page did not hold the keyboard: the user is typing in a terminal.
    assert!(!app.test_browser_focused());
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

#[test]
fn an_unfocused_prompts_field_stays_out_of_the_tab_order_until_it_is_clicked() {
    let _guard = super::viewer_test_guard();
    let (mut app, a, _) = two_terminals();
    let g = generation(&app, a);
    assert!(!app.test_browser_focused());
    app.on_browser_event(a, g, dialog(1, DialogKind::Prompt));
    // Shift+Tab (and Tab, Tab) from Cancel never reach the field.
    for _ in 0..3 {
        app.test_state_mut()
            .modal_stack
            .last_mut()
            .unwrap()
            .focus_prev();
        assert_ne!(app.modal_stack().last().unwrap().focused_ordinal, 0);
    }
    for _ in 0..4 {
        app.test_state_mut()
            .modal_stack
            .last_mut()
            .unwrap()
            .focus_next();
        assert_ne!(app.modal_stack().last().unwrap().focused_ordinal, 0);
    }
    // What the user typed for the terminal goes nowhere, and Enter answers
    // with the safe answer, never with the typed text.
    app.test_state_mut()
        .modal_stack
        .last_mut()
        .unwrap()
        .focused_ordinal = 1;
    type_text(&mut app, "secret");
    age_dialog(&mut app);
    app.confirm_top_modal();
    settle(&mut app);
    assert_eq!(answer_of(&app), Some(DialogAnswer::Cancel));
    // A click on the field is the user's own choice: it joins the order.
    app.on_browser_event(a, g, dialog(2, DialogKind::Prompt));
    // ... but not a click aimed at the terminal that lands on it as the
    // dialog appears: the answer guard covers it, so typing stays out of it.
    let before = app.modal_stack().last().unwrap().focused_ordinal;
    app.dispatch(WidgetAction::ModalFocusTextField);
    assert_eq!(
        app.modal_stack().last().unwrap().focused_ordinal,
        before,
        "an early click on the field is ignored"
    );
    age_dialog(&mut app);
    app.dispatch(WidgetAction::ModalFocusTextField);
    app.test_state_mut()
        .modal_stack
        .last_mut()
        .unwrap()
        .focused_ordinal = 1;
    app.test_state_mut()
        .modal_stack
        .last_mut()
        .unwrap()
        .focus_prev();
    assert_eq!(app.modal_stack().last().unwrap().focused_ordinal, 0);
}

#[test]
fn stop_mutes_the_document_the_dialog_was_raised_by_not_the_current_one() {
    let _guard = super::viewer_test_guard();
    let (mut app, a, _) = two_terminals();
    burst(&mut app, a, DialogKind::Alert);
    assert!(matches!(
        &app.modal_stack().last().unwrap().form,
        ModalForm::BrowserDialog {
            offer_mute: true,
            ..
        }
    ));
    // The page moved on while the dialog was open (no commit event answered it).
    app.test_state_mut()
        .browser
        .get_mut(a)
        .unwrap()
        .document_seq += 1;
    age_dialog(&mut app);
    app.dispatch(WidgetAction::ModalStop);
    app.dispatch(WidgetAction::ModalPrimary);
    settle(&mut app);
    // The mute belongs to the old document: the current one still asks.
    let g = generation(&app, a);
    app.on_browser_event(a, g, dialog(50, DialogKind::Alert));
    assert_eq!(app.modal_stack().len(), 1, "the current document was muted");
}

#[test]
fn a_page_dialog_that_comes_to_the_top_again_restarts_its_answer_guard() {
    let _guard = super::viewer_test_guard();
    let (mut app, a, _) = two_terminals();
    let g = generation(&app, a);
    app.on_browser_event(a, g, dialog(1, DialogKind::Alert));
    let backdated = Instant::now() - SAVE_GUARD * 4;
    if let ModalForm::BrowserDialog { opened_at, .. } =
        &mut app.test_state_mut().modal_stack.last_mut().unwrap().form
    {
        *opened_at = backdated;
    }
    app.on_browser_event(a, g, dialog(2, DialogKind::Alert));
    assert_eq!(app.modal_stack().len(), 2);
    let _ = app.pop_modal();
    let ModalForm::BrowserDialog { opened_at, .. } = &app.modal_stack().last().unwrap().form else {
        panic!("a dialog");
    };
    assert!(*opened_at > backdated, "the guard restarted");
    assert!(app.confirm_top_browser_modal());
    assert_eq!(app.modal_stack().len(), 1, "an early click is ignored");
    assert!(answers(&app).is_empty());
}
