use super::*;
use noriba_gallery::primitives::CompositionSnapshot;
use noriba_viewer::link::ExternalKind;

#[test]
fn on_composition_update_mutates_focused_text_field_ime() {
    let mut modal = Modal::new_project();
    let snapshot = CompositionSnapshot {
        text: "かんじ".into(),
        attrs: vec![0, 0, 0],
        cursor_wchar: 3,
    };

    let tf = modal.text_field_mut().expect("NewProject has a text field");
    assert!(tf.ime.is_none());
    tf.on_composition_update(&snapshot);

    let ime = modal
        .text_field_mut()
        .expect("NewProject has a text field")
        .ime
        .as_ref()
        .expect("composition update should populate ime");
    assert_eq!(ime.text, "かんじ");
    assert_eq!(ime.cursor_wchar, 3);
}

fn about_info() -> AboutInfo {
    AboutInfo {
        version: "0.4.24".into(),
        commit: "e952eb0".into(),
        rustc: "rustc 1.98.1 (abcdef012 2026-09-24)".into(),
        os: "Windows 11 (Build 26300)".into(),
        arch: "x86_64".into(),
    }
}

#[test]
fn about_modal_is_one_ok_button_with_four_body_lines() {
    let mut modal = Modal::about(about_info());
    assert_eq!(modal.form.kind_name(), "About");
    assert_eq!(modal.focusable_count(), 1);
    assert_eq!(modal.initial_focus(), WidgetId::ModalPrimaryButton);
    assert_eq!(modal.focused_widget_id(), WidgetId::ModalPrimaryButton);
    let view = modal.build_form_view(&[], Rect::new(0.0, 0.0, 1280.0, 800.0));
    let ModalFormView::Confirm {
        title,
        body_lines,
        buttons,
        ..
    } = view
    else {
        panic!("About is drawn as a Confirm view");
    };
    assert_eq!(title, "About noriba");
    assert_eq!(body_lines, about_info().body_lines());
    assert_eq!(buttons.len(), 1);
    assert_eq!(buttons[0].label, "OK");
    assert_eq!(buttons[0].widget_id, WidgetId::ModalPrimaryButton);
    assert!(buttons[0].focused);
}

#[test]
fn about_dialog_height_fits_four_body_lines() {
    let modal = Modal::about(about_info());
    let (_, h) = modal.desired_size();
    let line_h = noriba_gallery::tokens::TextStyle::BodyMd.line_height_px();
    let needed = ModalFrame::TITLE_HEIGHT_DIP
        + ModalFrame::BODY_PADDING_DIP
        + 4.0 * (line_h + 4.0)
        + ModalFrame::FOOTER_HEIGHT_DIP;
    assert!(h >= needed, "height {h} < needed {needed}");
}

#[test]
fn about_keys_enter_and_escape() {
    let mut modal = Modal::about(about_info());
    let none = KeyMods::default();
    assert!(matches!(
        handle_modal_key(&mut modal, 0x0D, none, None),
        ModalKeyAction::Confirm
    ));
    assert!(matches!(
        handle_modal_key(&mut modal, 0x1B, none, None),
        ModalKeyAction::Cancel
    ));
    // Tab keeps focus on the only button.
    let _ = handle_modal_key(&mut modal, 0x09, none, None);
    modal.focus_next();
    assert_eq!(modal.focused_widget_id(), WidgetId::ModalPrimaryButton);
}

type OpenView = (String, Vec<String>, Vec<ButtonView>, Option<usize>);

fn open_external_view(kind: ExternalKind, target: &str) -> OpenView {
    let mut modal = Modal::open_external(kind, target.to_string());
    let ModalFormView::Confirm {
        title,
        body_lines,
        buttons,
        mono_from,
    } = modal.build_form_view(&[], Rect::new(0.0, 0.0, 1280.0, 800.0))
    else {
        panic!("OpenExternal is drawn as a Confirm view");
    };
    (title, body_lines, buttons, mono_from)
}

#[test]
fn open_external_titles_and_lines_per_kind() {
    let folder_line = if cfg!(target_os = "macos") {
        "Finder will open:"
    } else {
        "File Explorer will open:"
    };
    for (kind, title, line) in [
        (
            ExternalKind::Url,
            "Open this link?",
            "Your default browser will open:",
        ),
        (ExternalKind::Folder, "Open this folder?", folder_line),
        (
            ExternalKind::Image,
            "Open this file?",
            "Your default app will open:",
        ),
        (
            ExternalKind::File,
            "Open this file?",
            "Your default app will open:",
        ),
    ] {
        let (t, lines, buttons, mono_from) = open_external_view(kind, "the-target");
        assert_eq!(mono_from, Some(1), "only the target lines are mono");
        assert_eq!(t, title);
        assert_eq!(lines, [line, "the-target"]);
        assert_eq!(buttons.len(), 2);
        assert_eq!(buttons[0].label, "Cancel");
        assert_eq!(buttons[0].kind, ModalButtonKind::Secondary);
        assert_eq!(buttons[0].widget_id, WidgetId::ModalSecondaryButton);
        assert!(buttons[0].focused);
        assert_eq!(buttons[1].label, "Open");
        assert_eq!(buttons[1].kind, ModalButtonKind::Primary);
        assert_eq!(buttons[1].widget_id, WidgetId::ModalDestructiveButton);
        assert!(!buttons[1].focused);
    }
}

#[test]
fn open_external_starts_on_cancel_with_two_focus_stops() {
    let mut modal = Modal::open_external(ExternalKind::Url, "https://a.example/x".into());
    assert_eq!(modal.form.kind_name(), "OpenExternal");
    assert_eq!(modal.focusable_count(), 2);
    assert_eq!(modal.initial_focus(), WidgetId::ModalSecondaryButton);
    assert_eq!(modal.focused_widget_id(), WidgetId::ModalSecondaryButton);
    assert!(!modal.scrim_close_ok);
    modal.focus_next();
    assert_eq!(modal.focused_widget_id(), WidgetId::ModalDestructiveButton);
}

#[test]
fn long_targets_wrap_and_keep_head_and_tail() {
    let url: String = format!(
        "https://a.example/{}",
        (0..400)
            .map(|i| char::from(b'a' + (i % 26) as u8))
            .collect::<String>()
    );
    let (_, lines, _, _) = open_external_view(ExternalKind::Url, &url);
    assert!(lines.len() <= 8, "{} lines", lines.len());
    assert_eq!(lines[0], "Your default browser will open:");
    assert!(lines[1].starts_with("https://a.example/"));
    assert!(
        url.starts_with(&lines[1])
            && lines[1].chars().count() == noriba_gallery::target_wrap::TARGET_LINE_CELLS
    );
    assert!(lines.contains(&"…".to_string()));
    assert!(url.ends_with(lines.last().unwrap()));
}

#[test]
fn open_external_height_grows_with_the_wrapped_lines() {
    let short = Modal::open_external(ExternalKind::Url, "https://a.example/x".into());
    let long = Modal::open_external(ExternalKind::Url, "x".repeat(400));
    let (_, hs) = short.desired_size();
    let (_, hl) = long.desired_size();
    assert!(hs >= 200.0);
    assert!(hl > hs);
    let line_h = noriba_gallery::tokens::TextStyle::BodyMd.line_height_px();
    let needed = ModalFrame::TITLE_HEIGHT_DIP
        + ModalFrame::BODY_PADDING_DIP * 2.0
        + 7.0 * (line_h + 4.0)
        + ModalFrame::FOOTER_HEIGHT_DIP;
    assert!(hl >= needed, "height {hl} < needed {needed}");
}
