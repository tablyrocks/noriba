//! IME adapter: marked text, commit / cancel / unmark (spec §4.3) and the
//! attributed preedit (v0.5.0-mac.4 F2: NSMarkedClauseSegment /
//! NSUnderlineStyle).

use objc2_app_kit::{
    NSMarkedClauseSegmentAttributeName, NSUnderlineStyle, NSUnderlineStyleAttributeName,
};
use objc2_foundation::{
    NSAttributedString, NSMutableAttributedString, NSNumber, NSRange, NSString,
};

use super::{outgoing, seeded_host};
use crate::composition::{
    MarkedDecoration, MarkedSegment, NS_UNDERLINE_STYLE_THICK, marked_decoration,
};
use crate::platform::macos::event_loop::{ImeSnapshot, PendingInput};
use crate::platform::macos::ime::{marked_attrs_and_cursor, marked_segments, ns_object_to_string};

#[test]
fn marked_selection_maps_to_target_attrs_and_utf16_cursor() {
    // Typing: caret at the end, nothing converted.
    assert_eq!(marked_attrs_and_cursor(4, 4, 0), (vec![0; 4], 4));
    // Converting the middle clause: target attrs, caret after it.
    assert_eq!(marked_attrs_and_cursor(4, 1, 2), (vec![0, 1, 1, 0], 3));
    // NSNotFound / out-of-range selections clamp to the string.
    assert_eq!(marked_attrs_and_cursor(4, usize::MAX, 0), (vec![0; 4], 4));
    assert_eq!(marked_attrs_and_cursor(4, 3, 5), (vec![0, 0, 0, 1], 4));
    assert_eq!(marked_attrs_and_cursor(0, 0, 0), (vec![], 0));
}

#[test]
fn ns_object_to_string_reads_plain_and_attributed_strings() {
    let text = "日本語のIMEテスト文字列 123";
    assert_eq!(ns_object_to_string(&NSString::from_str(text)), text);
    assert_eq!(ns_object_to_string(&NSString::from_str("")), "");
    let attributed = NSAttributedString::from_nsstring(&NSString::from_str("𩸽定食"));
    assert_eq!(ns_object_to_string(&attributed), "𩸽定食");
}

#[test]
fn ime_snapshot_defaults_to_no_marked_text() {
    let snap = ImeSnapshot::default();
    assert_eq!(snap.marked_len_utf16, None);
}

#[test]
fn mac_host_ime_marks_then_commits_to_the_terminal() {
    let Some((mut host, fake)) = seeded_host() else {
        return;
    };
    host.apply(PendingInput::ImeSetMarked {
        text: "にほん".into(),
        selected: (3, 0),
    });
    assert_eq!(host.app.ime_marked_utf16_len(), Some(3));
    assert!(host.app.composition().is_some());
    assert!(outgoing(&fake).is_empty(), "preedit never reaches the PTY");

    host.apply(PendingInput::ImeInsert("日本".into()));
    assert_eq!(host.app.ime_marked_utf16_len(), None);
    assert!(host.app.composition().is_none());
    assert_eq!(outgoing(&fake), "日本".as_bytes());

    // Without marked text, inserted text goes scalar by scalar.
    host.apply(PendingInput::ImeInsert("ab".into()));
    assert_eq!(outgoing(&fake), "日本ab".as_bytes());
}

#[test]
fn mac_host_emptied_preedit_cancels_the_composition() {
    let Some((mut host, fake)) = seeded_host() else {
        return;
    };
    host.apply(PendingInput::ImeSetMarked {
        text: "か".into(),
        selected: (1, 0),
    });
    host.apply(PendingInput::ImeSetMarked {
        text: String::new(),
        selected: (0, 0),
    });
    assert!(host.app.composition().is_none());
    assert!(outgoing(&fake).is_empty(), "setMarkedText:\"\" is a cancel");
}

#[test]
fn mac_host_unmark_commits_the_terminal_preedit() {
    let Some((mut host, fake)) = seeded_host() else {
        return;
    };
    host.apply(PendingInput::ImeSetMarked {
        text: "かな".into(),
        selected: (2, 0),
    });
    // Apple: unmarkText accepts the marked text as if inserted normally.
    host.apply(PendingInput::ImeUnmark);
    assert!(host.app.composition().is_none());
    assert_eq!(host.app.ime_marked_utf16_len(), None);
    assert_eq!(outgoing(&fake), "かな".as_bytes());
    // Nothing left to commit: a second unmark is a no-op.
    host.apply(PendingInput::ImeUnmark);
    assert_eq!(outgoing(&fake), "かな".as_bytes());
}

#[test]
fn mac_host_unmark_commits_the_text_field_preedit() {
    let Some((mut host, fake)) = seeded_host() else {
        return;
    };
    host.app
        .push_modal(crate::state::modal::Modal::new_project());
    host.apply(PendingInput::ImeSetMarked {
        text: "あ".into(),
        selected: (1, 0),
    });
    host.apply(PendingInput::ImeUnmark);
    assert_eq!(host.app.ime_marked_utf16_len(), None);
    let typed = host.app.modal_stack()[0]
        .text_field()
        .map(|tf| tf.text.clone());
    assert_eq!(typed.as_deref(), Some("あ"));
    assert!(outgoing(&fake).is_empty(), "the modal traps the commit");
}

#[test]
fn mac_host_unmark_in_a_button_focused_modal_is_a_no_op() {
    let Some((mut host, fake)) = seeded_host() else {
        return;
    };
    host.app.push_modal(crate::state::modal::Modal::exit_app(1));
    // The modal arm cancels this preedit (`discardMarkedText`), so the
    // re-entrant unmark finds nothing to commit and must not recurse.
    host.apply(PendingInput::ImeSetMarked {
        text: "あ".into(),
        selected: (1, 0),
    });
    host.apply(PendingInput::ImeUnmark);
    assert_eq!(host.app.ime_marked_utf16_len(), None);
    assert!(host.app.composition().is_none());
    assert!(outgoing(&fake).is_empty());
}

/// "変換候補" as Kotoeri sends it mid-conversion: clause 0 thick, clause 1 single.
fn kotoeri_preedit() -> objc2::rc::Retained<NSMutableAttributedString> {
    let s = NSMutableAttributedString::from_nsstring(&NSString::from_str("変換候補"));
    // SAFETY: AppKit's exported attribute-name statics; NSNumber is the
    // documented value type for both keys; every range lies inside the
    // 4-unit string.
    unsafe {
        s.addAttribute_value_range(
            NSMarkedClauseSegmentAttributeName,
            &NSNumber::new_isize(0),
            NSRange::new(0, 2),
        );
        s.addAttribute_value_range(
            NSMarkedClauseSegmentAttributeName,
            &NSNumber::new_isize(1),
            NSRange::new(2, 2),
        );
        s.addAttribute_value_range(
            NSUnderlineStyleAttributeName,
            &NSNumber::new_isize(NSUnderlineStyle::Thick.0),
            NSRange::new(0, 2),
        );
        s.addAttribute_value_range(
            NSUnderlineStyleAttributeName,
            &NSNumber::new_isize(NSUnderlineStyle::Single.0),
            NSRange::new(2, 2),
        );
    }
    s
}

#[test]
fn thick_constant_matches_appkit() {
    assert_eq!(NS_UNDERLINE_STYLE_THICK, NSUnderlineStyle::Thick.0);
}

#[test]
fn marked_segments_walk_clause_and_underline_runs() {
    let s = kotoeri_preedit();
    assert_eq!(
        marked_segments(&s),
        vec![
            MarkedSegment {
                start: 0,
                len: 2,
                clause: Some(0),
                underline: NSUnderlineStyle::Thick.0
            },
            MarkedSegment {
                start: 2,
                len: 2,
                clause: Some(1),
                underline: NSUnderlineStyle::Single.0
            },
        ]
    );
    let d = marked_decoration(4, &marked_segments(&s));
    assert_eq!(d.attrs, Some(vec![1, 1, 0, 0]));
    assert_eq!(d.clauses, vec![0, 2, 4]);
}

#[test]
fn an_attribute_less_attributed_string_has_no_decoration() {
    let s = NSAttributedString::from_nsstring(&NSString::from_str("にほん"));
    assert_eq!(
        marked_decoration(3, &marked_segments(&s)),
        MarkedDecoration::default()
    );
    let empty = NSAttributedString::from_nsstring(&NSString::from_str(""));
    assert!(marked_segments(&empty).is_empty());
}

#[test]
fn mac_host_decorated_marked_text_reaches_the_composition_with_clauses() {
    let Some((mut host, fake)) = seeded_host() else {
        return;
    };
    host.apply(PendingInput::ImeSetMarkedDecorated {
        text: "変換候補".into(),
        selected: (0, 2),
        decoration: MarkedDecoration {
            attrs: Some(vec![1, 1, 0, 0]),
            clauses: vec![0, 2, 4],
        },
    });
    let state = host.app.composition().expect("terminal composition");
    assert_eq!(state.attrs, vec![1, 1, 0, 0]);
    assert_eq!(state.clauses, vec![0, 2, 4]);
    assert_eq!(state.cursor_wchar, 2);
    assert!(outgoing(&fake).is_empty(), "preedit never reaches the PTY");

    // No thick run → the selectedRange estimate still marks the target.
    host.apply(PendingInput::ImeSetMarkedDecorated {
        text: "変換候補".into(),
        selected: (2, 2),
        decoration: MarkedDecoration {
            attrs: None,
            clauses: vec![0, 2, 4],
        },
    });
    let state = host.app.composition().expect("still composing");
    assert_eq!(state.attrs, vec![0, 0, 1, 1]);
    assert_eq!(state.clauses, vec![0, 2, 4]);
}
