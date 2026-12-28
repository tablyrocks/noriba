use super::*;

#[test]
fn open_request_round_trips() {
    let req = IpcRequest::Open {
        terminal: "t1".into(),
        path: PathBuf::from("/w/a.md"),
        at: None,
    };
    let line = encode_request(&req).unwrap();
    assert!(
        line.ends_with('\n') && line.contains("\"v\":1") && line.contains("\"op\":\"open\""),
        "{line}"
    );
    assert_eq!(decode_request(line.trim_end()).unwrap(), req);
}

#[cfg(unix)]
#[test]
fn non_utf8_path_is_an_encode_error() {
    use std::os::unix::ffi::OsStrExt;
    let path = PathBuf::from(std::ffi::OsStr::from_bytes(b"a\xff.md"));
    let req = IpcRequest::Open {
        terminal: "t1".into(),
        path,
        at: None,
    };
    assert!(encode_request(&req).is_err());
}

#[cfg(windows)]
#[test]
fn non_utf8_path_is_an_encode_error() {
    use std::os::windows::ffi::OsStringExt;
    let path = PathBuf::from(std::ffi::OsString::from_wide(&[0xD800]));
    let req = IpcRequest::Open {
        terminal: "t1".into(),
        path,
        at: None,
    };
    assert!(encode_request(&req).is_err());
}

#[test]
fn close_request_round_trips() {
    let req = IpcRequest::Close {
        terminal: "t1".into(),
        slot: None,
    };
    assert_eq!(
        decode_request(encode_request(&req).unwrap().trim_end()).unwrap(),
        req
    );
}

#[test]
fn msg_ipc_requests_roundtrip() {
    let join = IpcRequest::MsgJoin {
        terminal: "t1".into(),
        role: "worker".into(),
        desc: Some("DirectX tests".into()),
        auto_enter: true,
        raw: true,
        share_screen: false,
    };
    assert_eq!(
        decode_request(encode_request(&join).unwrap().trim_end()).unwrap(),
        join
    );

    let send = IpcRequest::MsgSend {
        terminal: "t1".into(),
        target_id: Some("peer-a".into()),
        target_role: None,
        message: "ls -la".into(),
        wait_secs: Some(5),
        no_enter: false,
        all: false,
    };
    assert_eq!(
        decode_request(encode_request(&send).unwrap().trim_end()).unwrap(),
        send
    );

    let status = IpcRequest::MsgStatus {
        terminal: "t1".into(),
    };
    assert_eq!(
        decode_request(encode_request(&status).unwrap().trim_end()).unwrap(),
        status
    );

    let leave = IpcRequest::MsgLeave {
        terminal: "t1".into(),
    };
    assert_eq!(
        decode_request(encode_request(&leave).unwrap().trim_end()).unwrap(),
        leave
    );

    // `msg list` with and without `--role`, and a join with no `--desc`:
    // the `Option` fields must survive both ways.
    for role_filter in [Some("worker".to_string()), None] {
        let list = IpcRequest::MsgList {
            terminal: "t1".into(),
            role_filter,
        };
        assert_eq!(
            decode_request(encode_request(&list).unwrap().trim_end()).unwrap(),
            list
        );
    }
    let join_without_desc = IpcRequest::MsgJoin {
        terminal: "t1".into(),
        role: "manager".into(),
        desc: None,
        auto_enter: false,
        raw: false,
        share_screen: true,
    };
    assert_eq!(
        decode_request(encode_request(&join_without_desc).unwrap().trim_end()).unwrap(),
        join_without_desc
    );
}

/// v0.5.7: `raw` is optional on the wire so a join sent by an older
/// `noriba-cli` keeps the sender header.
#[test]
fn a_join_without_raw_reads_as_a_header_join() {
    let req = decode_request(
        r#"{"v":1,"op":"msgjoin","terminal":"t1","role":"dev","desc":null,"auto_enter":true}"#,
    )
    .unwrap();
    assert_eq!(
        req,
        IpcRequest::MsgJoin {
            terminal: "t1".into(),
            role: "dev".into(),
            desc: None,
            auto_enter: true,
            raw: false,
            share_screen: true,
        }
    );
}

/// #87: `share_screen` is optional on the wire; a join from a v0.5.14
/// `noriba-cli` shares, one that says `false` does not.
#[test]
fn a_join_without_share_screen_reads_as_sharing() {
    let req = decode_request(
        r#"{"v":1,"op":"msgjoin","terminal":"t1","role":"dev","desc":null,"auto_enter":true,"raw":false}"#,
    )
    .unwrap();
    assert!(matches!(
        req,
        IpcRequest::MsgJoin {
            share_screen: true,
            ..
        }
    ));
    let off = decode_request(
        r#"{"v":1,"op":"msgjoin","terminal":"t1","role":"dev","desc":null,"auto_enter":true,"share_screen":false}"#,
    )
    .unwrap();
    assert!(matches!(
        off,
        IpcRequest::MsgJoin {
            share_screen: false,
            ..
        }
    ));
}

#[test]
fn unknown_version_and_garbage_are_errors() {
    assert!(
        decode_request(r#"{"v":2,"op":"close","terminal":"t"}"#)
            .unwrap_err()
            .contains("version")
    );
    assert!(decode_request("not json").is_err());
    assert!(decode_request(r#"{"v":1,"op":"nope"}"#).is_err());
}

#[test]
fn response_round_trips() {
    let r = IpcResponse::err("no such file");
    assert_eq!(decode_response(encode_response(&r).trim_end()).unwrap(), r);
    assert!(
        decode_response(encode_response(&IpcResponse::ok()).trim_end())
            .unwrap()
            .ok
    );
}

#[test]
fn endpoint_names_are_per_instance() {
    let n = ipc_endpoint_name("abc", 42);
    if cfg!(windows) {
        assert_eq!(n, r"\\.\pipe\noriba-abc-42");
    } else {
        assert_eq!(n, "noriba-abc-42.sock");
    }
}

#[test]
fn pdf_messages_decode_and_copy_unit_defaults_to_line() {
    let copy = decode_page_message(
        r#"{"kind":"copy","text":"t","start_line":3,"end_line":4,"mode":"preview"}"#,
    )
    .unwrap();
    assert_eq!(
        copy,
        PageMessage::Copy {
            text: "t".into(),
            start_line: 3,
            end_line: 4,
            mode: "preview".into(),
            unit: CopyUnit::Line,
            version: None
        }
    );
    let copy = decode_page_message(
        r#"{"kind":"copy","text":"t","start_line":3,"end_line":4,"mode":"preview","unit":"page"}"#,
    )
    .unwrap();
    assert!(matches!(
        copy,
        PageMessage::Copy {
            unit: CopyUnit::Page,
            version: None,
            ..
        }
    ));
    let copy = decode_page_message(r#"{"kind":"copy","text":"t","start_line":3,"end_line":3,"mode":"preview","unit":"page","version":9}"#).unwrap();
    assert!(matches!(
        copy,
        PageMessage::Copy {
            version: Some(9),
            ..
        }
    ));
    let pos = decode_page_message(
        r#"{"kind":"pdf-position","version":7,"page":3,"pages":12,"y_ratio":0.25,"zoom":null}"#,
    )
    .unwrap();
    assert_eq!(
        pos,
        PageMessage::PdfPosition {
            version: 7,
            page: 3,
            pages: 12,
            y_ratio: 0.25,
            zoom: None
        }
    );
    let info = decode_page_message(r#"{"kind":"pdf-info","version":7,"pages":12}"#).unwrap();
    assert_eq!(
        info,
        PageMessage::PdfInfo {
            version: 7,
            pages: 12
        }
    );
    let err = decode_page_message(
        r#"{"kind":"pdf-error","version":7,"error":"unsupported","message":"import failed"}"#,
    )
    .unwrap();
    assert_eq!(
        err,
        PageMessage::PdfError {
            version: Some(7),
            error: PdfErrorKind::Unsupported,
            message: "import failed".into()
        }
    );
    let err = decode_page_message(
        r#"{"kind":"pdf-error","version":null,"error":"open","message":"Invalid PDF"}"#,
    )
    .unwrap();
    assert!(matches!(
        err,
        PageMessage::PdfError {
            version: None,
            error: PdfErrorKind::Open,
            ..
        }
    ));
}

#[test]
fn image_messages_decode() {
    assert_eq!(
        decode_page_message(r#"{"kind":"image-info","version":7,"width":1200,"height":800}"#)
            .unwrap(),
        PageMessage::ImageInfo {
            version: 7,
            width: 1200,
            height: 800
        }
    );
    assert_eq!(
        decode_page_message(
            r#"{"kind":"image-view","version":7,"zoom":0.75,"x_ratio":0.5,"y_ratio":0.25}"#
        )
        .unwrap(),
        PageMessage::ImageView {
            version: 7,
            zoom: Some(0.75),
            x_ratio: 0.5,
            y_ratio: 0.25
        }
    );
    assert!(matches!(
        decode_page_message(r#"{"kind":"image-view","version":7,"x_ratio":0,"y_ratio":0}"#)
            .unwrap(),
        PageMessage::ImageView { zoom: None, .. }
    ));
    assert_eq!(
        decode_page_message(r#"{"kind":"image-error","version":7}"#).unwrap(),
        PageMessage::ImageError { version: 7 }
    );
}

#[test]
fn page_messages_decode() {
    assert_eq!(
        decode_page_message(
            r#"{"kind":"copy","text":"a","start_line":3,"end_line":4,"mode":"preview"}"#
        )
        .unwrap(),
        PageMessage::Copy {
            text: "a".into(),
            start_line: 3,
            end_line: 4,
            mode: "preview".into(),
            unit: CopyUnit::Line,
            version: None
        }
    );
    assert_eq!(
        decode_page_message(r#"{"kind":"scroll","ratio":0.5,"version":7}"#).unwrap(),
        PageMessage::Scroll {
            ratio: 0.5,
            version: Some(7),
            first_line: None,
            last_line: None
        }
    );
    for no_version in [
        r#"{"kind":"scroll","ratio":0.5}"#,
        r#"{"kind":"scroll","ratio":0.5,"version":null}"#,
    ] {
        assert_eq!(
            decode_page_message(no_version).unwrap(),
            PageMessage::Scroll {
                ratio: 0.5,
                version: None,
                first_line: None,
                last_line: None
            },
            "{no_version}"
        );
    }
    assert_eq!(
        decode_page_message(r#"{"kind":"focus-terminal"}"#).unwrap(),
        PageMessage::FocusTerminal
    );
    assert_eq!(
        decode_page_message(r#"{"kind":"select-done"}"#).unwrap(),
        PageMessage::SelectDone
    );
    assert!(decode_page_message(r#"{"kind":"evil"}"#).is_err());
}

#[test]
fn view_requests_roundtrip_and_name_their_ops() {
    let at = Location::Lines {
        first: 12,
        last: 20,
    };
    let reqs = [
        IpcRequest::Open {
            terminal: "t".into(),
            path: "/a.md".into(),
            at: Some(at),
        },
        IpcRequest::Goto {
            terminal: "t".into(),
            at: Location::Pages { first: 3, last: 3 },
        },
        IpcRequest::Find {
            terminal: "t".into(),
            query: "x y".into(),
            list: false,
            nth: Some(2),
        },
        IpcRequest::FindStep {
            terminal: "t".into(),
            forward: false,
        },
        IpcRequest::Outline {
            terminal: "t".into(),
        },
        IpcRequest::ViewStatus {
            terminal: "t".into(),
            slot: None,
        },
    ];
    for (req, op) in reqs
        .iter()
        .zip(["open", "goto", "find", "findstep", "outline", "viewstatus"])
    {
        let line = encode_request(req).unwrap();
        assert!(line.contains(&format!("\"op\":\"{op}\"")), "{line}");
        assert_eq!(decode_request(line.trim_end()).unwrap(), *req);
    }
    // An old noriba-cli sends no `at`.
    let old = decode_request(r#"{"v":1,"op":"open","terminal":"t","path":"/a.md"}"#).unwrap();
    assert_eq!(
        old,
        IpcRequest::Open {
            terminal: "t".into(),
            path: "/a.md".into(),
            at: None
        }
    );
    assert_eq!(reqs[2].reply_secs(), PAGE_REPLY_SECS);
    assert_eq!(reqs[3].reply_secs(), PAGE_REPLY_SECS);
    assert_eq!(reqs[4].reply_secs(), PAGE_REPLY_SECS);
    assert_eq!(reqs[1].reply_secs(), REPLY_SECS);
    assert_eq!(
        IpcRequest::Close {
            terminal: "t".into(),
            slot: None
        }
        .reply_secs(),
        REPLY_SECS
    );
}

#[test]
fn navigation_page_messages_decode() {
    let s = decode_page_message(
        r#"{"kind":"scroll","ratio":0.5,"version":3,"first_line":40,"last_line":72}"#,
    )
    .unwrap();
    assert_eq!(
        s,
        PageMessage::Scroll {
            ratio: 0.5,
            version: Some(3),
            first_line: Some(40),
            last_line: Some(72)
        }
    );
    let old = decode_page_message(r#"{"kind":"scroll","ratio":0.5,"version":3}"#).unwrap();
    assert!(matches!(
        old,
        PageMessage::Scroll {
            first_line: None,
            last_line: None,
            ..
        }
    ));
    let f = decode_page_message(r#"{"kind":"find-result","req":7,"version":3,"matches":[{"page":2,"excerpt":"…p2 line 7…","start":{"item":5,"offset":3},"end":{"item":5,"offset":9}}],"truncated":false}"#).unwrap();
    assert_eq!(
        f,
        PageMessage::FindResult {
            req: 7,
            version: 3,
            truncated: false,
            matches: vec![PdfMatch {
                page: 2,
                excerpt: "…p2 line 7…".into(),
                start: TextPos { item: 5, offset: 3 },
                end: TextPos { item: 5, offset: 9 }
            }]
        }
    );
    let o = decode_page_message(r#"{"kind":"outline-result","req":8,"version":3,"items":[{"level":1,"title":"Chapter One","page":1},{"level":2,"title":"Section","page":null}]}"#).unwrap();
    assert_eq!(
        o,
        PageMessage::OutlineResult {
            req: 8,
            version: 3,
            items: vec![
                OutlineItem {
                    level: 1,
                    title: "Chapter One".into(),
                    line: None,
                    page: Some(1)
                },
                OutlineItem {
                    level: 2,
                    title: "Section".into(),
                    line: None,
                    page: None
                }
            ]
        }
    );
    assert!(decode_page_message(r#"{"kind":"jump-done"}"#).is_err());
}

#[test]
fn jump_targets_serialize_with_a_kind_tag() {
    let v = serde_json::to_value(JumpTarget::Lines {
        first: 1,
        last: 2,
        text: None,
    })
    .unwrap();
    assert_eq!(
        v,
        serde_json::json!({"kind":"lines","first":1,"last":2,"text":null})
    );
    let v = serde_json::to_value(JumpTarget::PdfMatch {
        page: 3,
        start: TextPos { item: 0, offset: 1 },
        end: TextPos { item: 0, offset: 4 },
    })
    .unwrap();
    assert_eq!(v["kind"], "pdf-match");
    assert_eq!(
        serde_json::to_value(JumpTarget::Page { page: 9 }).unwrap(),
        serde_json::json!({"kind":"page","page":9})
    );
}

#[test]
fn ipc_request_terminal_open_round_trips_json() {
    let req = IpcRequest::TerminalOpen {
        terminal: "term-123".into(),
        shell: Some("pwsh".into()),
        cwd: Some(PathBuf::from(r"C:\work")),
        command: vec!["claude".into(), "--model".into(), "sonnet".into()],
        close_on_exit: true,
        role: Some("coder".into()),
        desc: Some("auxiliary worker".into()),
        auto_enter: true,
        raw: false,
        share_screen: true,
        background: false,
    };
    let json = serde_json::to_string(&req).expect("serialize");
    let back: IpcRequest = serde_json::from_str(&json).expect("deserialize");
    assert_eq!(req, back);

    let encoded = encode_request(&req).expect("encode");
    assert!(encoded.contains(r#""op":"terminalopen""#));
    let decoded = decode_request(encoded.trim_end()).expect("decode");
    assert_eq!(req, decoded);

    // Test minimal fields with defaults
    let minimal_json = r#"{"v":1,"op":"terminalopen","terminal":"term-minimal"}"#;
    let decoded_minimal = decode_request(minimal_json).expect("decode minimal");
    assert_eq!(
        decoded_minimal,
        IpcRequest::TerminalOpen {
            terminal: "term-minimal".into(),
            shell: None,
            cwd: None,
            command: vec![],
            close_on_exit: false,
            role: None,
            desc: None,
            auto_enter: true,
            raw: false,
            share_screen: true,
            background: false,
        }
    );
}

#[test]
fn test_terminal_open_background() {
    let req = IpcRequest::TerminalOpen {
        terminal: "t".into(),
        shell: None,
        cwd: None,
        command: vec![],
        close_on_exit: false,
        role: None,
        desc: None,
        auto_enter: true,
        raw: false,
        share_screen: true,
        background: true,
    };
    let encoded = encode_request(&req).expect("encode");
    assert!(encoded.contains(r#""background":true"#));
    assert_eq!(decode_request(encoded.trim_end()).expect("decode"), req);

    // Older clients omit the field: it defaults to false.
    let old = r#"{"v":1,"op":"terminalopen","terminal":"t"}"#;
    match decode_request(old).expect("decode old") {
        IpcRequest::TerminalOpen { background, .. } => assert!(!background),
        other => panic!("unexpected: {other:?}"),
    }
}

#[test]
fn ipc_request_terminal_close_round_trips_json() {
    let req = IpcRequest::TerminalClose {
        terminal: "term-123".into(),
        target_id: "target-456".into(),
    };
    let json = serde_json::to_string(&req).expect("serialize");
    let back: IpcRequest = serde_json::from_str(&json).expect("deserialize");
    assert_eq!(req, back);

    let encoded = encode_request(&req).expect("encode");
    assert!(encoded.contains(r#""op":"terminalclose""#));
    let decoded = decode_request(encoded.trim_end()).expect("decode");
    assert_eq!(req, decoded);
}

#[test]
fn open_url_round_trips_with_op_openurl() {
    let req = IpcRequest::OpenUrl {
        terminal: "t".into(),
        url: "https://a.example/".into(),
    };
    let line = encode_request(&req).unwrap();
    assert!(line.contains("\"op\":\"openurl\""), "{line}");
    assert_eq!(decode_request(&line).unwrap(), req);
}

#[test]
fn close_and_status_without_slot_keep_the_old_wire_and_decode_old_lines() {
    let old = r#"{"v":1,"op":"close","terminal":"t"}"#;
    assert_eq!(
        decode_request(old).unwrap(),
        IpcRequest::Close {
            terminal: "t".into(),
            slot: None
        }
    );
    let line = encode_request(&IpcRequest::ViewStatus {
        terminal: "t".into(),
        slot: None,
    })
    .unwrap();
    assert!(!line.contains("slot"), "{line}");
    let web = r#"{"v":1,"op":"close","terminal":"t","slot":"web"}"#;
    assert_eq!(
        decode_request(web).unwrap(),
        IpcRequest::Close {
            terminal: "t".into(),
            slot: Some(Slot::Web)
        }
    );
}

#[test]
fn link_messages_from_old_pages_have_no_text_and_no_source() {
    assert_eq!(
        decode_page_message(r#"{"kind":"link","href":"https://a/"}"#).unwrap(),
        PageMessage::Link {
            href: "https://a/".into(),
            text: None,
            source: None
        }
    );
    assert_eq!(
        decode_page_message(
            r#"{"kind":"link","href":"https://a/","text":"https://a/","source":"pdf"}"#
        )
        .unwrap(),
        PageMessage::Link {
            href: "https://a/".into(),
            text: Some("https://a/".into()),
            source: Some(LinkSource::Pdf)
        }
    );
}

#[test]
fn a_link_that_fails_to_decode_still_yields_its_href() {
    for json in [
        r#"{"kind":"link","href":"https://a/","source":"gopher"}"#,
        r#"{"kind":"link","href":"https://a/","text":"x\ud83d","source":"markdown"}"#,
    ] {
        assert!(decode_page_message(json).is_err(), "{json}");
        assert_eq!(decode_link_href(json).as_deref(), Some("https://a/"));
    }
    // Another kind, a missing or non-string href, and garbage give nothing.
    assert_eq!(
        decode_link_href(r#"{"kind":"copy","href":"https://a/"}"#),
        None
    );
    assert_eq!(decode_link_href(r#"{"kind":"link"}"#), None);
    assert_eq!(decode_link_href(r#"{"kind":"link","href":7}"#), None);
    assert_eq!(decode_link_href("nope"), None);
}

#[test]
fn open_url_obeys_the_default_reply_timeout() {
    let req = IpcRequest::OpenUrl {
        terminal: "t".into(),
        url: "https://a.example/".into(),
    };
    assert_eq!(req.reply_secs(), REPLY_SECS);
}

#[test]
fn list_requests_round_trip_and_an_absent_title_is_not_written() {
    use crate::list::{ListOpen, ListRow};
    let set = IpcRequest::ListSet {
        terminal: "t".into(),
        title: None,
        rows: vec![ListRow {
            label: "a".into(),
            insert: "https://example.com/".into(),
            open: Some(ListOpen::Url {
                url: "https://example.com/".into(),
            }),
        }],
        display_only: false,
    };
    let line = encode_request(&set).unwrap();
    assert!(line.contains(r#""op":"listset""#), "{line}");
    assert!(!line.contains("title"), "{line}");
    assert_eq!(decode_request(line.trim_end()).unwrap(), set);
    let clear = IpcRequest::ListClear {
        terminal: "t".into(),
    };
    assert_eq!(
        decode_request(encode_request(&clear).unwrap().trim_end()).unwrap(),
        clear
    );
}

#[test]
fn a_display_only_list_set_round_trips_and_false_is_not_written() {
    use crate::list::ListRow;
    let row = || ListRow {
        label: "a".into(),
        insert: "a".into(),
        open: None,
    };
    let on = IpcRequest::ListSet {
        terminal: "t".into(),
        title: None,
        rows: vec![row()],
        display_only: true,
    };
    let line = encode_request(&on).unwrap();
    assert!(line.contains(r#""display_only":true"#), "{line}");
    assert_eq!(decode_request(line.trim_end()).unwrap(), on);

    let off = IpcRequest::ListSet {
        terminal: "t".into(),
        title: None,
        rows: vec![row()],
        display_only: false,
    };
    let line = encode_request(&off).unwrap();
    assert!(!line.contains("display_only"), "{line}");
    // The line an older client writes has no key and means `false`.
    assert_eq!(decode_request(line.trim_end()).unwrap(), off);
    match decode_request(line.trim_end()).unwrap() {
        IpcRequest::ListSet { display_only, .. } => assert!(!display_only),
        other => panic!("{other:?}"),
    }
}

#[test]
fn a_reply_without_targets_is_the_old_shape_and_decodes_with_none() {
    // The line an older noriba writes: no `targets` key at all.
    let old = r#"{"ok":true,"data":"Message delivered to 1 terminal(s)"}"#;
    let r = decode_response(old).unwrap();
    assert!(r.ok && r.targets.is_empty());
    assert_eq!(
        r.data.as_deref(),
        Some("Message delivered to 1 terminal(s)")
    );
    // A reply that carries none does not write the key, so an older client sees the old line.
    assert!(!encode_response(&r).contains("targets"));
}

#[test]
fn per_target_results_round_trip_and_an_older_reader_ignores_them() {
    let r = IpcResponse::ok_with_data("Message delivered to 1 terminal(s)").with_targets(vec![
        TargetOutcome {
            host: "MAC".into(),
            state: TargetState::Written,
            reason: None,
        },
        TargetOutcome {
            host: "DANDY".into(),
            state: TargetState::NotSent,
            reason: Some(
                "address paused after an authentication failure; retrying after 09:30".into(),
            ),
        },
    ]);
    let line = encode_response(&r);
    assert!(line.contains(r#""state":"written""#), "{line}");
    assert!(line.contains(r#""state":"notsent""#), "{line}");
    assert_eq!(decode_response(line.trim_end()).unwrap(), r);
    // The reply shape an older `noriba-cli` decodes: the same three fields, the rest ignored.
    #[derive(serde::Deserialize)]
    struct OldReply {
        ok: bool,
        data: Option<String>,
    }
    let old: OldReply = serde_json::from_str(line.trim_end()).unwrap();
    assert!(old.ok);
    assert_eq!(
        old.data.as_deref(),
        Some("Message delivered to 1 terminal(s)")
    );
}

/// #383: `terminal peek` goes out as op "terminalpeek"; `lines` is left out when absent.
#[test]
fn terminal_peek_round_trips() {
    let req = IpcRequest::TerminalPeek {
        terminal: "t".into(),
        target_id: "abcdef12".into(),
        lines: Some(5),
    };
    let line = encode_request(&req).unwrap();
    assert!(line.contains("\"op\":\"terminalpeek\""), "{line}");
    assert_eq!(decode_request(line.trim_end()).unwrap(), req);
    let bare = IpcRequest::TerminalPeek {
        terminal: "t".into(),
        target_id: "abcdef12".into(),
        lines: None,
    };
    let line = encode_request(&bare).unwrap();
    assert!(!line.contains("lines"), "{line}");
    assert_eq!(decode_request(line.trim_end()).unwrap(), bare);
}

/// #357 spec 5.7 ("IPC / CLI からプロジェクトのパスコードや名前を変える口は作らない"): only the dialog of this PC's
/// user advances a project's credential epoch, so no request may set or change a project's passcode or name (a local
/// script could refill the guess budgets at will). The match has no wildcard: adding a variant stops this test from
/// compiling until its author has decided which side it is on, and a variant that changes a credential must fail it.
#[test]
fn no_ipc_request_changes_a_projects_passcode_or_name() {
    enum Effect {
        /// Views, lists, joins, sends and terminal management: none of them touches a project's credential.
        NoCredential,
        /// A request that sets or changes a project's passcode or name.
        ChangesCredential,
    }
    fn effect(req: &IpcRequest) -> Effect {
        match req {
            IpcRequest::Open { .. }
            | IpcRequest::OpenUrl { .. }
            | IpcRequest::Close { .. }
            | IpcRequest::Goto { .. }
            | IpcRequest::Find { .. }
            | IpcRequest::FindStep { .. }
            | IpcRequest::Outline { .. }
            | IpcRequest::ViewStatus { .. }
            | IpcRequest::MsgJoin { .. }
            | IpcRequest::MsgLeave { .. }
            | IpcRequest::MsgStatus { .. }
            | IpcRequest::MsgList { .. }
            | IpcRequest::MsgSend { .. }
            | IpcRequest::TerminalOpen { .. }
            | IpcRequest::TerminalClose { .. }
            | IpcRequest::ListSet { .. }
            | IpcRequest::ListClear { .. }
            | IpcRequest::TerminalPeek { .. }
            | IpcRequest::PinAdd { .. } => Effect::NoCredential,
        }
    }
    let samples = [
        IpcRequest::MsgStatus {
            terminal: "t".into(),
        },
        IpcRequest::MsgLeave {
            terminal: "t".into(),
        },
    ];
    for req in &samples {
        assert!(matches!(effect(req), Effect::NoCredential));
    }
    let _ = Effect::ChangesCredential;
    // Nor does the wire format carry such a field on any request a script can send: the ops are the variants above.
    for op in [
        "setpasscode",
        "passcode",
        "rename",
        "renameproject",
        "setproject",
    ] {
        let line = format!(r#"{{"op":"{op}","terminal":"t"}}"#);
        assert!(
            serde_json::from_str::<IpcRequest>(&line).is_err(),
            "{op} must not be a request"
        );
    }
}
