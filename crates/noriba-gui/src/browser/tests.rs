use std::time::{Duration, Instant};

use noriba_viewer::web::WebUrl;

use super::dialog::{DialogDisposition, DialogLimiter, auto_answer, dialog_shown};
use super::event::{BlockedKind, BrowserEvent, DialogAnswer, DialogKind};
use super::focus::{BrowserGotFocus, browser_got_focus};
use super::scheme_policy::{FrameKind, navigation_allowed};
use super::state::{
    BrowserHub, NOTICE_BLOCKED_SECS, NOTICE_SAVED_SECS, NoticeAction, NoticeKind, Security,
    URL_HIGHLIGHT_MS,
};
use super::ua::safari_suffix;
use super::{BROWSER_STORE_DEBUG, BROWSER_STORE_RELEASE, browser_data_dir};
use crate::state::ids::TerminalId;

fn tid() -> TerminalId {
    TerminalId::new()
}

fn url(s: &str) -> WebUrl {
    WebUrl::parse(s).unwrap()
}

fn navigated(u: &str) -> BrowserEvent {
    BrowserEvent::Navigated {
        url: u.into(),
        can_go_back: true,
        can_go_forward: false,
        security: Security::Https,
    }
}

#[test]
fn opening_a_url_bumps_the_generation_and_stale_events_are_dropped() {
    let mut hub = BrowserHub::default();
    let t = tid();
    let g1 = hub.open(t, url("https://a.example/"));
    let g2 = hub.open(t, url("https://b.example/"));
    assert!(g2 > g1);
    let now = Instant::now();
    assert!(!hub.apply(t, g1, &BrowserEvent::TitleChanged("old".into()), now));
    assert!(hub.apply(t, g2, &BrowserEvent::TitleChanged("new".into()), now));
    assert_eq!(hub.get(t).unwrap().title, "new");
    // An unknown terminal is stale too.
    assert!(!hub.apply(tid(), g2, &BrowserEvent::Created, now));
    // A newer generation can only be another terminal's page: refused.
    let other = tid();
    let g3 = hub.open(other, url("https://c.example/"));
    assert!(g3 > g2);
    assert!(!hub.apply(t, g3, &BrowserEvent::TitleChanged("x".into()), now));
    assert_eq!(hub.get(t).unwrap().title, "new");
}

#[test]
fn navigation_updates_url_and_seq_and_an_unparsable_url_keeps_the_last_one() {
    let mut hub = BrowserHub::default();
    let t = tid();
    let g = hub.open(t, url("https://a.example/"));
    let now = Instant::now();
    let seq0 = hub.get(t).unwrap().document_seq;
    assert!(hub.apply(t, g, &navigated("https://b.example/x?q"), now));
    let s = hub.get(t).unwrap();
    assert_eq!(s.url.host(), "b.example");
    // Only NavigationStarting starts a document: a same-document change
    // (pushState, a fragment) arrives as `Navigated` alone and must keep the
    // dialog mute and the download count (N3).
    assert_eq!(s.document_seq, seq0);
    assert!(s.can_go_back && !s.can_go_forward);
    assert!(hub.apply(t, g, &BrowserEvent::NavigationStarting, now));
    assert_eq!(hub.get(t).unwrap().document_seq, seq0 + 1);
    let ev = BrowserEvent::Navigated {
        url: "about:blank".into(),
        can_go_back: false,
        can_go_forward: false,
        security: Security::Other,
    };
    assert!(hub.apply(t, g, &ev, now));
    let s = hub.get(t).unwrap();
    assert_eq!(s.url.host(), "b.example");
    assert_eq!(s.security, Security::Other);
}

#[test]
fn titles_are_cleaned_when_applied() {
    let mut hub = BrowserHub::default();
    let t = tid();
    let g = hub.open(t, url("https://a.example/"));
    hub.apply(
        t,
        g,
        &BrowserEvent::TitleChanged("a\nb\u{202E}".into()),
        Instant::now(),
    );
    assert_eq!(hub.get(t).unwrap().title, "a b");
}

#[test]
fn a_crash_reloads_once_and_a_quick_second_crash_gives_up() {
    let mut hub = BrowserHub::default();
    let t = tid();
    let g = hub.open(t, url("https://a.example/"));
    let t0 = Instant::now();
    hub.apply(t, g, &BrowserEvent::Crashed, t0);
    let s = hub.get(t).unwrap();
    assert!(!s.crashed);
    assert_eq!(s.reloaded_after_crash_at, Some(t0));
    hub.apply(t, g, &BrowserEvent::Crashed, t0 + Duration::from_secs(2));
    assert!(hub.get(t).unwrap().crashed);
}

#[test]
fn close_and_forget_drop_the_state() {
    let mut hub = BrowserHub::default();
    let t = tid();
    hub.open(t, url("https://a.example/"));
    assert!(hub.close(t));
    assert!(!hub.close(t));
    hub.open(t, url("https://a.example/"));
    hub.forget(t);
    assert!(hub.get(t).is_none());
}

#[test]
fn notices_expire_and_blocked_events_make_one() {
    let mut hub = BrowserHub::default();
    let t = tid();
    let g = hub.open(t, url("https://a.example/"));
    let now = Instant::now();
    hub.apply(
        t,
        g,
        &BrowserEvent::Blocked {
            what: BlockedKind::ExternalApp,
        },
        now,
    );
    let n = hub.get(t).unwrap().notice.clone().unwrap();
    assert!(n.text.contains("app"));
    assert_eq!(n.kind, NoticeKind::Blocked);
    assert_eq!(n.expires_at, now + Duration::from_secs(NOTICE_BLOCKED_SECS));
    let path = std::path::PathBuf::from("a.zip");
    hub.apply(
        t,
        g,
        &BrowserEvent::DownloadSaved {
            file_name: "a.zip".into(),
            path: path.clone(),
        },
        now,
    );
    let n = hub.get(t).unwrap().notice.clone().unwrap();
    assert_eq!(n.action, Some(NoticeAction::ShowInFolder(path)));
    assert_eq!(n.kind, NoticeKind::Saved);
    assert_eq!(n.expires_at, now + Duration::from_secs(NOTICE_SAVED_SECS));
}

#[test]
fn persisted_has_no_query_or_fragment_and_restore_round_trips() {
    let mut hub = BrowserHub::default();
    let t = tid();
    hub.open(t, url("https://a.example/p?token=x#f"));
    let p = hub.persisted(t).unwrap();
    assert_eq!(p.url, "https://a.example/p");
    let mut fresh = BrowserHub::default();
    assert!(fresh.restore(t, &p));
    assert_eq!(fresh.get(t).unwrap().url.as_str(), "https://a.example/p");
    assert_eq!(fresh.terminals().collect::<Vec<_>>(), vec![t]);
}

#[test]
fn restore_refuses_an_unparsable_or_over_long_url() {
    let mut hub = BrowserHub::default();
    let t = tid();
    let long = format!("https://a.example/{}", "x".repeat(3000));
    for bad in [
        "javascript:alert(1)",
        long.as_str(),
        "https://u:p@a.example/",
    ] {
        let p = noriba_config::workspace::PersistedBrowser { url: bad.into() };
        assert!(!hub.restore(t, &p));
        assert!(hub.get(t).is_none());
    }
}

#[test]
fn dialog_limiter_offers_mute_on_the_third_within_ten_seconds_and_mute_lasts_until_navigation() {
    let mut l = DialogLimiter::default();
    let t0 = Instant::now();
    assert_eq!(
        l.on_dialog(t0, 1),
        DialogDisposition::Show { offer_mute: false }
    );
    assert_eq!(
        l.on_dialog(t0 + Duration::from_secs(3), 1),
        DialogDisposition::Show { offer_mute: false }
    );
    assert_eq!(
        l.on_dialog(t0 + Duration::from_secs(9), 1),
        DialogDisposition::Show { offer_mute: true }
    );
    assert_eq!(
        l.on_dialog(t0 + Duration::from_secs(30), 1),
        DialogDisposition::Show { offer_mute: false }
    );
    l.mute(1);
    assert_eq!(
        l.on_dialog(t0 + Duration::from_secs(31), 1),
        DialogDisposition::AutoDismiss
    );
    assert_eq!(
        l.on_dialog(t0 + Duration::from_secs(32), 2),
        DialogDisposition::Show { offer_mute: false }
    );
}

#[test]
fn dialogs_show_only_for_the_visible_front_web_pane() {
    assert!(dialog_shown(true, true, false));
    for (a, w, m) in [
        (false, true, false),
        (true, false, false),
        (true, true, true),
    ] {
        assert!(!dialog_shown(a, w, m));
    }
    assert_eq!(auto_answer(DialogKind::Alert), DialogAnswer::Ok);
    assert_eq!(auto_answer(DialogKind::Confirm), DialogAnswer::Cancel);
    assert_eq!(auto_answer(DialogKind::Prompt), DialogAnswer::Cancel);
    assert_eq!(auto_answer(DialogKind::BeforeUnload), DialogAnswer::Leave);
}

#[test]
fn got_focus_without_a_user_action_is_handed_back() {
    use BrowserGotFocus::*;
    assert_eq!(browser_got_focus(true, false, false), Report);
    assert_eq!(browser_got_focus(false, true, true), Absorb);
    assert_eq!(browser_got_focus(false, true, false), HandBack);
    assert_eq!(browser_got_focus(false, false, true), HandBack);
    assert_eq!(browser_got_focus(false, false, false), HandBack);
}

#[test]
fn scheme_policy_matches_spec_section_4() {
    for ok in ["http://a/", "https://a/", "about:blank", "HTTPS://A/"] {
        assert!(navigation_allowed(ok, FrameKind::TopLevel), "{ok}");
    }
    for bad in [
        "blob:https://a/1",
        "data:text/html,x",
        "file:///c:/",
        "javascript:1",
        "edge://settings",
        "chrome://gpu",
        "mailto:a@b",
        "ms-settings:",
        "noriba-viewer://app/",
        "about:srcdoc",
        "view-source:https://a/",
        "",
    ] {
        assert!(!navigation_allowed(bad, FrameKind::TopLevel), "{bad}");
    }
    for ok in [
        "about:srcdoc",
        "blob:https://a/1",
        "data:text/html,x",
        "https://a/",
    ] {
        assert!(navigation_allowed(ok, FrameKind::Frame), "{ok}");
    }
    for bad in ["file:///", "javascript:1", "edge://x", "mailto:a"] {
        assert!(!navigation_allowed(bad, FrameKind::Frame), "{bad}");
    }
}

#[test]
fn safari_suffix_uses_major_and_minor_only() {
    assert_eq!(
        safari_suffix(Some("27.0.1")).as_deref(),
        Some("Version/27.0 Safari/605.1.15")
    );
    assert_eq!(
        safari_suffix(Some("18")).as_deref(),
        Some("Version/18.0 Safari/605.1.15")
    );
    assert_eq!(safari_suffix(Some("x")), None);
    assert_eq!(safari_suffix(None), None);
}

#[test]
fn data_dirs_and_store_ids_differ_between_release_and_debug() {
    assert_ne!(BROWSER_STORE_RELEASE, BROWSER_STORE_DEBUG);
    let d = browser_data_dir().unwrap();
    assert_eq!(
        d.file_name().unwrap(),
        if cfg!(debug_assertions) {
            "browser-debug"
        } else {
            "browser"
        }
    );
    assert_ne!(d, crate::viewer::webview_data_dir().unwrap());
}

#[test]
fn every_dialog_of_a_burst_after_the_second_offers_the_mute() {
    let mut l = DialogLimiter::default();
    let t0 = Instant::now();
    let offers: Vec<bool> = (0..6)
        .map(|i| match l.on_dialog(t0 + Duration::from_secs(i), 1) {
            DialogDisposition::Show { offer_mute } => offer_mute,
            DialogDisposition::AutoDismiss => panic!("not muted"),
        })
        .collect();
    assert_eq!(offers, [false, false, true, true, true, true]);
}

#[test]
fn a_new_document_starts_a_new_burst() {
    let mut l = DialogLimiter::default();
    let t0 = Instant::now();
    l.on_dialog(t0, 1);
    l.on_dialog(t0 + Duration::from_secs(1), 1);
    assert_eq!(
        l.on_dialog(t0 + Duration::from_secs(2), 2),
        DialogDisposition::Show { offer_mute: false }
    );
    // The third dialog of the new document is the one that offers it.
    l.on_dialog(t0 + Duration::from_secs(3), 2);
    assert_eq!(
        l.on_dialog(t0 + Duration::from_secs(4), 2),
        DialogDisposition::Show { offer_mute: true }
    );
}

#[test]
fn the_saved_notice_shows_a_cleaned_file_name() {
    let mut hub = BrowserHub::default();
    let t = tid();
    let g = hub.open(t, url("https://a.example/"));
    hub.apply(
        t,
        g,
        &BrowserEvent::DownloadSaved {
            file_name: "a\u{202E}gpj.exe\u{2028}\u{061C}\n".into(),
            path: std::path::PathBuf::from("x"),
        },
        Instant::now(),
    );
    let text = hub.get(t).unwrap().notice.clone().unwrap().text;
    assert_eq!(text, "Saved agpj.exe");
}

#[test]
fn a_navigation_the_url_type_cannot_hold_keeps_the_url_but_loses_the_lock() {
    let long = format!("https://evil.example/{}", "x".repeat(2100));
    for bad in ["https://x@evil.example/", long.as_str()] {
        let mut hub = BrowserHub::default();
        let t = tid();
        let g = hub.open(t, url("https://trusted.example/"));
        let now = Instant::now();
        hub.apply(t, g, &navigated("https://trusted.example/"), now);
        assert_eq!(hub.get(t).unwrap().security, Security::Https);
        assert!(hub.apply(t, g, &navigated(bad), now));
        let s = hub.get(t).unwrap();
        assert_eq!(s.url.host(), "trusted.example");
        assert_eq!(s.security, Security::Other);
    }
}

#[test]
fn a_saved_url_longer_than_the_restore_cap_falls_back_to_the_origin() {
    let mut hub = BrowserHub::default();
    let t = tid();
    let path = "あ".repeat(1000);
    hub.open(t, url(&format!("https://a.example/{path}")));
    let p = hub.persisted(t).unwrap();
    assert!(p.url.chars().count() <= noriba_viewer::web::MAX_URL_CHARS);
    assert_eq!(p.url, "https://a.example");
    let mut fresh = BrowserHub::default();
    assert!(fresh.restore(t, &p));
    assert_eq!(fresh.get(t).unwrap().url.host(), "a.example");
}

#[test]
fn saved_lasts_longer_than_blocked_and_each_expires_on_its_own() {
    const { assert!(NOTICE_SAVED_SECS > NOTICE_BLOCKED_SECS) };
    let mut hub = BrowserHub::default();
    let t = tid();
    let g = hub.open(t, url("https://a.example/"));
    let now = Instant::now();
    hub.apply(
        t,
        g,
        &BrowserEvent::Blocked {
            what: BlockedKind::Scheme,
        },
        now,
    );
    let just_before = now + Duration::from_secs(NOTICE_BLOCKED_SECS) - Duration::from_millis(1);
    assert!(!hub.expire(just_before));
    assert!(hub.get(t).unwrap().notice.is_some());
    assert!(hub.expire(now + Duration::from_secs(NOTICE_BLOCKED_SECS)));
    assert!(hub.get(t).unwrap().notice.is_none());
}

#[test]
fn dismissing_clears_the_notice_and_copied_is_a_timed_highlight_not_a_notice() {
    let mut hub = BrowserHub::default();
    let t = tid();
    let g = hub.open(t, url("https://a.example/"));
    let now = Instant::now();
    hub.apply(
        t,
        g,
        &BrowserEvent::Blocked {
            what: BlockedKind::Download,
        },
        now,
    );
    assert!(hub.dismiss_notice(t));
    assert!(!hub.dismiss_notice(t));

    hub.highlight_url(t, now);
    let s = hub.get(t).unwrap();
    assert!(s.notice.is_none(), "Copied is not a notice");
    assert!(s.url_highlighted(now));
    let end = now + Duration::from_millis(URL_HIGHLIGHT_MS);
    assert!(s.url_highlighted(end - Duration::from_millis(1)));
    assert!(!s.url_highlighted(end));
    assert_eq!(hub.next_expiry(), Some(end));
    assert!(hub.expire(end));
    assert_eq!(hub.next_expiry(), None);
}
