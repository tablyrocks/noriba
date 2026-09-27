//! Unit tests for the macOS platform layer (v0.5.0-mac.2 IME).
//! Compiled by `cargo check-mac`, executed on macOS hosts.

use objc2_foundation::NSString;

use super::event_loop::{TerminalViewIvars, ns_object_to_string};

#[test]
fn test_terminal_view_ivars_marked_text_lifecycle() {
    let ivars = TerminalViewIvars::default();

    // 1. Initial state: marked text is empty
    assert!(
        ivars.marked_text.borrow().is_empty(),
        "initial marked_text must be empty"
    );
    assert_eq!(*ivars.marked_text.borrow(), "");

    // 2. Simulating IME composition start (setMarkedText:)
    *ivars.marked_text.borrow_mut() = "こんにちは".to_string();
    assert!(
        !ivars.marked_text.borrow().is_empty(),
        "marked_text must not be empty during composition"
    );
    assert_eq!(*ivars.marked_text.borrow(), "こんにちは");

    // 3. Simulating IME composition change/conversion (setMarkedText:)
    *ivars.marked_text.borrow_mut() = "今日は".to_string();
    assert_eq!(*ivars.marked_text.borrow(), "今日は");

    // 4. Simulating IME commit (insertText:) or cancel (unmarkText:)
    ivars.marked_text.borrow_mut().clear();
    assert!(
        ivars.marked_text.borrow().is_empty(),
        "marked_text must be empty after commit or cancellation"
    );
    assert_eq!(*ivars.marked_text.borrow(), "");
}

#[test]
fn test_ns_object_to_string_with_nsstring() {
    let test_str = "日本語のIMEテスト文字列 123";
    let ns_str = NSString::from_str(test_str);
    let extracted = ns_object_to_string(&ns_str);
    assert_eq!(extracted, test_str);

    let empty_ns_str = NSString::from_str("");
    let extracted_empty = ns_object_to_string(&empty_ns_str);
    assert_eq!(extracted_empty, "");
}

#[test]
fn test_marked_text_composition_char_count_and_utf16_length() {
    // Standard Japanese hiragana
    let text = "とうきょう";
    assert_eq!(text.chars().count(), 5);
    assert_eq!(text.encode_utf16().count(), 5);
    assert_eq!(text.len(), 15); // 3 bytes per hiragana char in UTF-8

    // Text containing surrogate pairs (e.g. U+29E3D 𩸽)
    let surrogate_text = "𩸽定食";
    assert_eq!(surrogate_text.chars().count(), 3);
    assert_eq!(surrogate_text.encode_utf16().count(), 4); // 2 + 1 + 1
}
