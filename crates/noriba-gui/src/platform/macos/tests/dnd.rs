//! File drag-and-drop from Finder (v0.5.0-mac.4 spec §4-1).

use std::path::PathBuf;

use objc2::msg_send;
use objc2::rc::Retained;
use objc2::runtime::ProtocolObject;
use objc2_app_kit::{NSDragOperation, NSPasteboard, NSPasteboardWriting};
use objc2_foundation::{NSArray, NSString, NSURL};

use super::{outgoing, seeded_host};
use crate::platform::macos::dnd::{drag_operation, file_paths_from_pasteboard, file_url_to_path};
use crate::platform::macos::event_loop::PendingInput;

#[test]
fn drag_operation_is_copy_when_accepted_and_none_when_refused() {
    assert_eq!(drag_operation(Some(true)), NSDragOperation::Copy);
    assert_eq!(drag_operation(Some(false)), NSDragOperation::None);
}

#[test]
fn drag_operation_is_optimistic_while_the_host_is_busy() {
    // `App::on_drop_files` re-runs the gate when the queued drop applies,
    // so an optimistic answer can never inject a refused drop.
    assert_eq!(drag_operation(None), NSDragOperation::Copy);
}

#[test]
fn file_url_maps_to_its_path_with_spaces_and_japanese() {
    let path = "/tmp/noriba dnd/日本語 (1).txt";
    let url = NSURL::from_file_path(path).expect("file URL");
    assert_eq!(file_url_to_path(&url), Some(PathBuf::from(path)));
}

#[test]
fn non_file_url_has_no_path() {
    let url = NSURL::URLWithString(&NSString::from_str("https://example.com/x")).expect("URL");
    assert_eq!(file_url_to_path(&url), None);
}

#[test]
fn pasteboard_file_urls_read_back_in_order_and_skip_web_urls() {
    let pasteboard = NSPasteboard::pasteboardWithUniqueName();
    pasteboard.clearContents();
    let a = NSURL::from_file_path("/tmp/a b.txt").expect("file URL");
    let web = NSURL::URLWithString(&NSString::from_str("https://example.com/x")).expect("URL");
    let c = NSURL::from_file_path("/tmp/c.txt").expect("file URL");
    let objects: Vec<Retained<ProtocolObject<dyn NSPasteboardWriting>>> = vec![
        ProtocolObject::from_retained(a),
        ProtocolObject::from_retained(web),
        ProtocolObject::from_retained(c),
    ];
    assert!(pasteboard.writeObjects(&NSArray::from_retained_slice(&objects)));

    assert_eq!(
        file_paths_from_pasteboard(&pasteboard),
        vec![PathBuf::from("/tmp/a b.txt"), PathBuf::from("/tmp/c.txt")]
    );

    // SAFETY: `releaseGlobally` takes no arguments and returns void; it
    // frees this test's uniquely named pasteboard in the pasteboard server.
    let _: () = unsafe { msg_send![&*pasteboard, releaseGlobally] };
}

#[test]
fn mac_host_drop_files_goes_through_on_drop_files() {
    let Some((mut host, fake)) = seeded_host() else {
        return;
    };
    host.render();
    let body = host
        .app
        .main_terminal_body_rect()
        .expect("body rect after the first frame");
    let scale = host.app.present_scale();
    let x = ((body.x + body.width / 2.0) * scale) as i32;
    let y = ((body.y + body.height / 2.0) * scale) as i32;
    assert!(host.app.drop_would_accept(x, y));

    host.apply(PendingInput::DropFiles {
        paths: vec![PathBuf::from("/tmp/a b.txt")],
        x,
        y,
    });

    assert_eq!(outgoing(&fake), b"/tmp/a\\ b.txt");
}

#[test]
fn mac_host_drop_files_outside_the_body_is_ignored() {
    let Some((mut host, fake)) = seeded_host() else {
        return;
    };
    host.render();
    host.apply(PendingInput::DropFiles {
        paths: vec![PathBuf::from("/tmp/a.txt")],
        x: 0,
        y: 0,
    });
    assert!(outgoing(&fake).is_empty());
}
