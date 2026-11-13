//! #169: the in-app browser's modal forms (`OpenInBrowser`, `BrowserDialog`,
//! `BrowserDownload`, `ClearBrowserData`): constructors, texts, labels and
//! heights. What a button does is `app/browser/modals.rs`.
//!
//! All four use the confirm layout of the other modals (a title, wrapped
//! body lines, one or two footer buttons). Everything a page controls (the
//! domain, the dialog message, the file name) is cleaned of control and bidi
//! characters here, once, before it can reach a view.

use std::borrow::Cow;

use noriba_gallery::target_wrap::{
    OpenTarget, TARGET_LINE_CELLS, confirm_height, open_intro, open_title, wrap_modal_target,
    wrap_target,
};
use noriba_viewer::web::{WebUrl, clean_title};

use super::*;
use crate::browser::event::DialogKind;

/// Lines of a dialog message that fit before a long message is cut.
const MESSAGE_MAX_LINES: usize = 8;

impl Modal {
    fn browser_modal(form: ModalForm, focused_ordinal: usize) -> Self {
        Self {
            form,
            animation: ModalAnimation::Opening {
                started_at: Instant::now(),
            },
            scrim_close_ok: false,
            focused_ordinal,
        }
    }

    /// Confirm opening `url` in noriba's browser pane of `tid`. Cancel is the
    /// initial focus, as for every confirmation that leaves the page.
    pub fn open_in_browser(tid: TerminalId, url: String) -> Self {
        Self::browser_modal(ModalForm::OpenInBrowser { tid, url }, 0)
    }

    /// A page's alert / confirm / prompt / beforeunload. `message`, `domain`
    /// and `default_text` come from the page: cleaned here.
    #[allow(clippy::too_many_arguments)]
    pub fn browser_dialog(
        tid: TerminalId,
        generation: u64,
        request: u64,
        kind: DialogKind,
        domain: &str,
        message: &str,
        default_text: &str,
        offer_mute: bool,
    ) -> Self {
        let form = ModalForm::BrowserDialog {
            tid,
            generation,
            request,
            kind,
            domain: clean_title(domain),
            message: clean_message(message),
            input: clean_title(default_text),
            offer_mute,
        };
        // An alert has its one OK button; the others start on the safe side.
        Self::browser_modal(form, 0)
    }

    /// An executable download: save or discard. Discard is the initial focus.
    pub fn browser_download(tid: TerminalId, generation: u64, request: u64, name: &str) -> Self {
        let file_name = clean_title(name);
        Self::browser_modal(
            ModalForm::BrowserDownload {
                tid,
                generation,
                request,
                file_name,
            },
            0,
        )
    }

    /// "Clear browser data? You will be signed out of every site."
    pub fn clear_browser_data() -> Self {
        Self::browser_modal(ModalForm::ClearBrowserData, 0)
    }
}

/// A dialog message as lines of text: each line cleaned, the whole capped.
fn clean_message(raw: &str) -> String {
    raw.lines().map(clean_title).collect::<Vec<_>>().join("\n")
}

/// Whether the form is a page's dialog of `kind == Alert` (one OK button).
pub(super) fn is_alert(form: &ModalForm) -> bool {
    matches!(
        form,
        ModalForm::BrowserDialog {
            kind: DialogKind::Alert,
            ..
        }
    )
}

pub(super) fn title(form: &ModalForm) -> Cow<'static, str> {
    match form {
        ModalForm::OpenInBrowser { .. } => open_title(OpenTarget::NoribaBrowser).into(),
        ModalForm::BrowserDialog { kind, domain, .. } => match kind {
            DialogKind::BeforeUnload => "Leave this page?".into(),
            _ => format!("{domain} says").into(),
        },
        ModalForm::BrowserDownload { .. } => "Save this file?".into(),
        ModalForm::ClearBrowserData => "Clear browser data?".into(),
        _ => unreachable!("not a browser form"),
    }
}

/// The text of the secondary (left) button.
pub(super) fn secondary_label(form: &ModalForm) -> &'static str {
    match form {
        ModalForm::BrowserDialog {
            offer_mute: true, ..
        } => "Stop dialogs",
        ModalForm::BrowserDialog {
            kind: DialogKind::BeforeUnload,
            ..
        } => "Stay",
        ModalForm::BrowserDownload { .. } => "Discard",
        _ => "Cancel",
    }
}

/// The text of the action (right) button.
pub(super) fn action_label(form: &ModalForm) -> &'static str {
    match form {
        ModalForm::OpenInBrowser { .. } => "Open",
        ModalForm::BrowserDialog {
            kind: DialogKind::BeforeUnload,
            ..
        } => "Leave",
        ModalForm::BrowserDownload { .. } => "Save",
        ModalForm::ClearBrowserData => "Clear",
        _ => "OK",
    }
}

/// The host never gets elided: a long one wraps over as many lines as it
/// needs (`wrap_target` cuts only past `max_lines`, and none is set).
fn host_lines(url: &str) -> Vec<String> {
    match WebUrl::parse(url) {
        Ok(u) => wrap_target(u.host(), TARGET_LINE_CELLS, usize::MAX),
        Err(_) => Vec::new(),
    }
}

/// The index of the first line drawn in the monospace style, if any.
pub(super) fn mono_from(form: &ModalForm) -> Option<usize> {
    match form {
        ModalForm::OpenInBrowser { .. } => Some(1),
        ModalForm::BrowserDialog {
            kind: DialogKind::Prompt,
            message,
            ..
        } => Some(wrapped_message(message).len()),
        _ => None,
    }
}

fn wrapped_message(message: &str) -> Vec<String> {
    let lines: Vec<String> = message
        .split('\n')
        .flat_map(|l| {
            if l.is_empty() {
                vec![String::new()]
            } else {
                wrap_target(l, TARGET_LINE_CELLS, usize::MAX)
            }
        })
        .collect();
    if lines.len() > MESSAGE_MAX_LINES {
        // Head and tail, like a long target.
        let tail = lines[lines.len() - 2..].to_vec();
        let mut out = lines[..MESSAGE_MAX_LINES - 3].to_vec();
        out.push("…".into());
        out.extend(tail);
        return out;
    }
    lines
}

pub(super) fn body_lines(form: &ModalForm, is_macos: bool) -> Vec<String> {
    match form {
        // The intro, the destination's host in full (wrapped, never elided),
        // then the whole URL.
        ModalForm::OpenInBrowser { url, .. } => {
            let mut lines = vec![open_intro(OpenTarget::NoribaBrowser, is_macos).to_string()];
            lines.extend(host_lines(url));
            lines.extend(wrap_modal_target(url));
            lines
        }
        ModalForm::BrowserDialog {
            kind,
            domain,
            message,
            input,
            ..
        } => {
            let mut lines = Vec::new();
            if *kind == DialogKind::BeforeUnload {
                lines.push(format!("{domain} asks before you leave."));
            }
            lines.extend(wrapped_message(message));
            // A prompt shows the text it will answer (typing it is not
            // possible yet: OK answers this text).
            if *kind == DialogKind::Prompt {
                lines.extend(wrap_target(input, TARGET_LINE_CELLS, usize::MAX));
            }
            lines
        }
        ModalForm::BrowserDownload { file_name, .. } => {
            let mut lines = vec!["This kind of file can run code on your computer:".to_string()];
            lines.extend(wrap_target(file_name, TARGET_LINE_CELLS, usize::MAX));
            lines
        }
        ModalForm::ClearBrowserData => vec![
            "You will be signed out of every site.".to_string(),
            "This cannot be undone.".to_string(),
        ],
        _ => unreachable!("not a browser form"),
    }
}

pub(super) fn desired_height(form: &ModalForm, is_macos: bool) -> f32 {
    confirm_height(body_lines(form, is_macos).len())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_long_host_in_the_link_confirmation_is_wrapped_and_never_elided() {
        let host = format!("{}.example.org", "a".repeat(100));
        let m = Modal::open_in_browser(TerminalId::new(), format!("https://{host}/path"));
        let lines = body_lines(&m.form, false);
        let shown: String = lines.iter().skip(1).cloned().collect::<Vec<_>>().join("");
        assert!(shown.contains(&host), "{lines:?}");
        assert!(
            !lines.iter().any(|l| l.contains('…')),
            "nothing is elided: {lines:?}"
        );
    }

    #[test]
    fn page_text_is_cleaned_before_it_reaches_a_view() {
        let m = Modal::browser_dialog(
            TerminalId::new(),
            1,
            1,
            DialogKind::Confirm,
            "docs.\u{202E}google.com",
            "line one\u{202E}\nline\u{0}two",
            "",
            false,
        );
        let ModalForm::BrowserDialog {
            domain, message, ..
        } = &m.form
        else {
            panic!("a dialog");
        };
        assert_eq!(domain, "docs.google.com");
        assert_eq!(message, "line one\nlinetwo");
        assert_eq!(title(&m.form), "docs.google.com says");
    }

    #[test]
    fn a_long_message_keeps_its_head_and_tail() {
        let msg = (0..30)
            .map(|i| format!("line {i}"))
            .collect::<Vec<_>>()
            .join("\n");
        let lines = wrapped_message(&msg);
        assert_eq!(lines.len(), MESSAGE_MAX_LINES);
        assert_eq!(lines[0], "line 0");
        assert_eq!(lines[MESSAGE_MAX_LINES - 3], "…");
        assert_eq!(lines[MESSAGE_MAX_LINES - 1], "line 29");
    }

    #[test]
    fn the_burst_offers_stop_dialogs_in_place_of_cancel() {
        let dialog = |kind, mute| {
            Modal::browser_dialog(TerminalId::new(), 1, 1, kind, "a.example", "m", "", mute)
        };
        assert_eq!(
            secondary_label(&dialog(DialogKind::Confirm, false).form),
            "Cancel"
        );
        assert_eq!(
            secondary_label(&dialog(DialogKind::Confirm, true).form),
            "Stop dialogs"
        );
        assert_eq!(
            secondary_label(&dialog(DialogKind::BeforeUnload, false).form),
            "Stay"
        );
        assert_eq!(
            action_label(&dialog(DialogKind::BeforeUnload, false).form),
            "Leave"
        );
    }
}
