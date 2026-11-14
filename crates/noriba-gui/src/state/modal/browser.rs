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
    OpenTarget, TARGET_LINE_CELLS, browser_confirm_height_with_host, confirm_height, open_intro,
    open_title, wrap_host, wrap_modal_target, wrap_target,
};
use noriba_viewer::web::{WebUrl, clean_file_name, clean_host, clean_title, registrable_domain};

use super::*;
use crate::browser::event::DialogKind;
use crate::widget_tree::node::{HostLineView, StopRowView};

/// A page's dialog as the modal needs it (the `BrowserEvent::Dialog` fields,
/// and the page it came from). Everything the page controls is untrusted.
#[derive(Debug, Clone, Copy)]
pub struct DialogRequest<'a> {
    pub generation: u64,
    pub request: u64,
    pub kind: DialogKind,
    pub domain: &'a str,
    pub message: &'a str,
    pub default_text: &'a str,
}

/// How long after a download confirmation opens its Save button ignores the
/// user (a click aimed at the page must not save a file).
pub const SAVE_GUARD: std::time::Duration = std::time::Duration::from_millis(500);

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

    /// A page's alert / confirm / prompt / beforeunload. The domain, the
    /// message and the default text come from the page: cleaned (and the
    /// message capped) here.
    pub fn browser_dialog(tid: TerminalId, req: &DialogRequest<'_>, offer_mute: bool) -> Self {
        let DialogRequest {
            generation,
            request,
            kind,
            domain,
            message,
            default_text,
        } = *req;
        let form = ModalForm::BrowserDialog {
            tid,
            generation,
            request,
            kind,
            // The host is never cut (a 200-character cap could drop the
            // registrable domain at its end): the title decides how to show it.
            domain: clean_host(domain),
            message: clean_message(message),
            input: prompt_field(default_text),
            offer_mute,
            stop_checked: false,
            field_in_tab: true,
            top_domain: String::new(),
            document_seq: 0,
            opened_at: Instant::now(),
        };
        // An alert has its one OK button; the others start on the safe side.
        Self::browser_modal(form, 0)
    }

    /// What the App knows of the page that raised the dialog: the top frame's
    /// host (for a frame with no usable origin), the document, and whether
    /// the page held the keyboard when the dialog arrived. A prompt then
    /// starts on Cancel with its field unfocused, so text typed for the
    /// terminal lands on the safe side.
    pub fn with_dialog_context(
        mut self,
        top_host: &str,
        document_seq: u64,
        page_held_keyboard: bool,
    ) -> Self {
        if let ModalForm::BrowserDialog {
            kind,
            top_domain,
            document_seq: seq,
            field_in_tab,
            ..
        } = &mut self.form
        {
            *top_domain = clean_host(top_host);
            *seq = document_seq;
            if *kind == DialogKind::Prompt && !page_held_keyboard {
                *field_in_tab = false;
                self.focused_ordinal = 1;
            }
        }
        self
    }

    /// The focus just landed on a prompt field that is out of the Tab order.
    pub(super) fn field_skipped_in_tab(&self) -> bool {
        self.focused_ordinal == 0
            && matches!(
                &self.form,
                ModalForm::BrowserDialog {
                    kind: DialogKind::Prompt,
                    field_in_tab: false,
                    ..
                }
            )
    }

    /// A click on the prompt's field: it joins the Tab order from now on.
    pub fn unlock_prompt_field(&mut self) {
        if let ModalForm::BrowserDialog { field_in_tab, .. } = &mut self.form {
            *field_in_tab = true;
        }
    }

    /// A page dialog or download confirmation raised less than `SAVE_GUARD`
    /// before `now`: input aimed at the terminal or the page a moment ago
    /// must not act on it (answer it, or pick its field).
    pub fn answer_guard_active(&self, now: Instant) -> bool {
        match &self.form {
            ModalForm::BrowserDialog { opened_at, .. }
            | ModalForm::BrowserDownload { opened_at, .. } => {
                now.saturating_duration_since(*opened_at) < SAVE_GUARD
            }
            _ => false,
        }
    }

    /// An executable download: save or discard. Discard is the initial focus.
    pub fn browser_download(tid: TerminalId, generation: u64, request: u64, name: &str) -> Self {
        let file_name = clean_file_name(name);
        Self::browser_modal(
            ModalForm::BrowserDownload {
                tid,
                generation,
                request,
                file_name,
                opened_at: Instant::now(),
            },
            0,
        )
    }

    /// "Clear browser data? You will be signed out of every site."
    pub fn clear_browser_data() -> Self {
        Self::browser_modal(ModalForm::ClearBrowserData, 0)
    }
}

/// The prompt answer field, filled with the page default text (cleaned).
fn prompt_field(default_text: &str) -> TextField {
    TextField::new(Rect::new(0.0, 0.0, 360.0, 32.0), &clean_title(default_text))
}

/// A control of a browser modal, in focus order.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BrowserSlot {
    /// The prompt text field.
    Field,
    /// Cancel / Stay / Discard.
    Secondary,
    /// OK / Leave / Save / Open / Clear.
    Action,
    /// "Stop dialogs": an addition to the buttons, for every dialog kind.
    Stop,
}

/// The controls of a browser form in focus order. The first one a user
/// lands on is never the one that does harm.
pub(super) fn slots(form: &ModalForm) -> Vec<BrowserSlot> {
    let mut v = match form {
        ModalForm::BrowserDialog {
            kind: DialogKind::Alert,
            ..
        } => vec![BrowserSlot::Action],
        ModalForm::BrowserDialog {
            kind: DialogKind::Prompt,
            ..
        } => vec![
            BrowserSlot::Field,
            BrowserSlot::Secondary,
            BrowserSlot::Action,
        ],
        _ => vec![BrowserSlot::Secondary, BrowserSlot::Action],
    };
    if matches!(
        form,
        ModalForm::BrowserDialog {
            offer_mute: true,
            ..
        }
    ) {
        v.push(BrowserSlot::Stop);
    }
    v
}

pub(super) fn slot_at(form: &ModalForm, ordinal: usize) -> Option<BrowserSlot> {
    slots(form).get(ordinal).copied()
}

pub(super) fn slot_widget(form: &ModalForm, slot: BrowserSlot) -> WidgetId {
    match slot {
        BrowserSlot::Field => WidgetId::ModalTextField,
        BrowserSlot::Secondary => WidgetId::ModalSecondaryButton,
        BrowserSlot::Action if is_alert(form) => WidgetId::ModalPrimaryButton,
        BrowserSlot::Action => WidgetId::ModalDestructiveButton,
        BrowserSlot::Stop => WidgetId::ModalStopButton,
    }
}

/// The view of a browser form: body lines, the prompt field under them and
/// the footer buttons; the Stop box, when offered, is a checkbox row at the
/// bottom of the body.
pub(super) fn form_view(
    form: &mut ModalForm,
    focused: usize,
    frame: &ModalFrame,
    title: String,
    body_lines: Vec<String>,
) -> ModalFormView {
    let order = slots(form);
    // The footer: Cancel / Stay / Discard (not for an alert), then the action.
    let mut specs = Vec::new();
    if let Some(ordinal) = order.iter().position(|s| *s == BrowserSlot::Secondary) {
        specs.push((
            ordinal,
            BrowserSlot::Secondary,
            secondary_label(form),
            ModalButtonKind::Secondary,
        ));
    }
    if let Some(ordinal) = order.iter().position(|s| *s == BrowserSlot::Action) {
        let kind = if matches!(
            form,
            ModalForm::ClearBrowserData | ModalForm::BrowserDownload { .. }
        ) {
            ModalButtonKind::Destructive
        } else {
            ModalButtonKind::Primary
        };
        specs.push((ordinal, BrowserSlot::Action, action_label(form), kind));
    }
    let rects = frame.footer_button_rects(specs.len());
    let buttons: Vec<ButtonView> = rects
        .into_iter()
        .zip(specs)
        .map(|(rect, (ordinal, slot, label, kind))| ButtonView {
            rect,
            label: label.into(),
            kind,
            enabled: true,
            focused: focused == ordinal,
            widget_id: slot_widget(form, slot),
        })
        .collect();
    let body = frame.body_rect();
    let pad = ModalFrame::BODY_PADDING_DIP;
    let line_h = TextStyle::BodyMd.line_height_px();
    let field = match form {
        ModalForm::BrowserDialog { input, kind, .. } if *kind == DialogKind::Prompt => {
            input.rect = Rect::new(
                body.x + pad,
                body.y + pad + body_lines.len() as f32 * (line_h + 4.0) + 4.0,
                body.width - pad * 2.0,
                32.0,
            );
            Some(Box::new(TextFieldView {
                rect: input.rect,
                text: input.text.clone(),
                cursor_pos: input.cursor_pos,
                selection: input.selection.clone(),
                focused: focused == 0,
                placeholder: input.placeholder.clone(),
                ime: input.ime.clone(),
                widget_id: WidgetId::ModalTextField,
                masked: false,
                scroll_offset_dip: input.scroll_offset_dip,
            }))
        }
        _ => None,
    };
    let stop = match (&*form, order.iter().position(|s| *s == BrowserSlot::Stop)) {
        (ModalForm::BrowserDialog { stop_checked, .. }, Some(ordinal)) => {
            Some(Box::new(StopRowView {
                // The row sits at the bottom of the body, under the message
                // (and under the prompt field).
                rect: Rect::new(
                    body.x + pad,
                    body.bottom() - pad - 16.0,
                    body.width - pad * 2.0,
                    16.0,
                ),
                label: STOP_LABEL,
                checked: *stop_checked,
                focused: focused == ordinal,
                widget_id: WidgetId::ModalStopButton,
            }))
        }
        _ => None,
    };
    ModalFormView::Confirm {
        title,
        body_lines,
        mono_from: mono_from(form),
        host: host_view(form),
        buttons,
        field,
        stop,
    }
}

/// The label of the burst checkbox.
pub const STOP_LABEL: &str = "Stop dialogs from this page";

/// A page's dialog message, cleaned and capped when the modal is built (it
/// is wrapped on every paint, so the stored text must be small): at most
/// `MESSAGE_MAX_LINES` lines, a longer one keeping its head and its last two
/// lines around a "…" line. Each line is cut by `clean_title`, so the whole is
/// bounded by `MESSAGE_MAX_LINES` times a line.
fn clean_message(raw: &str) -> String {
    let mut lines = raw.lines();
    let mut kept: Vec<String> = lines
        .by_ref()
        .take(MESSAGE_MAX_LINES)
        .map(clean_title)
        .collect();
    if lines.next().is_some() {
        kept.truncate(MESSAGE_MAX_LINES - 3);
        kept.push("…".into());
        let mut tail: Vec<String> = raw.lines().rev().take(2).map(clean_title).collect();
        tail.reverse();
        kept.extend(tail);
    }
    kept.join("\n")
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
        ModalForm::BrowserDialog { kind, .. } => match kind {
            DialogKind::BeforeUnload => "Leave this page?".into(),
            _ => dialog_subject(form).title.into(),
        },
        ModalForm::BrowserDownload { .. } => "Save this file?".into(),
        ModalForm::ClearBrowserData => "Clear browser data?".into(),
        _ => unreachable!("not a browser form"),
    }
}

/// The longest title (in characters) that is drawn whole in the modal.
const TITLE_FITS_CHARS: usize = 26;

/// Cells of a body line that always fit the 360 DIP body in the proportional
/// body font even for wide letters (about 10 DIP each): a host is wrapped at
/// this width, never cut.
const HOST_BODY_CELLS: usize = 30;

/// Who a page dialog speaks for. The title names the registrable domain
/// (never cut); one that does not fit says so in general terms and the full
/// host goes in the body, wrapped over as many lines as it needs.
struct DialogSubject {
    title: String,
    /// Body lines naming the host when the title could not.
    host_lines: Vec<String>,
}

fn dialog_subject(form: &ModalForm) -> DialogSubject {
    let ModalForm::BrowserDialog {
        domain, top_domain, ..
    } = form
    else {
        unreachable!("a dialog form");
    };
    // An empty origin (a data: / srcdoc / blob: frame, a sandboxed one) must
    // never read as noriba speaking: name the page it is embedded in.
    let embedded = domain.is_empty();
    let host = if embedded { top_domain } else { domain };
    let registrable = registrable_domain(host);
    let full = if embedded {
        format!("An embedded page on {registrable} says")
    } else {
        format!("{registrable} says")
    };
    if full.chars().count() <= TITLE_FITS_CHARS {
        return DialogSubject {
            title: full,
            host_lines: Vec::new(),
        };
    }
    DialogSubject {
        title: if embedded {
            "An embedded page says".into()
        } else {
            "This page says".into()
        },
        host_lines: if embedded {
            wrap_target(&format!("on {registrable}"), HOST_BODY_CELLS, usize::MAX)
        } else {
            wrap_target(host, HOST_BODY_CELLS, usize::MAX)
        },
    }
}

/// The text of the secondary (left) button.
pub(super) fn secondary_label(form: &ModalForm) -> &'static str {
    match form {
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

/// The destination host as the headline of the link confirmation (the
/// approved gallery sample): the subdomain dim, the registrable domain (and
/// port) emphasized. The host never gets elided: a long one wraps over as many
/// lines as it needs (`noriba_gallery::target_wrap::wrap_host`, shared with the
/// gallery sample). Empty for every other form.
pub(super) fn host_view(form: &ModalForm) -> Vec<HostLineView> {
    let ModalForm::OpenInBrowser { url, .. } = form else {
        return Vec::new();
    };
    let Ok(parsed) = WebUrl::parse_serialized(url) else {
        return Vec::new();
    };
    let d = parsed.display();
    wrap_host(&d.subdomain, &format!("{}{}", d.registrable, d.port))
        .into_iter()
        .map(|(dim, strong)| HostLineView { dim, strong })
        .collect()
}

/// The index of the first line drawn in the monospace style, if any.
pub(super) fn mono_from(form: &ModalForm) -> Option<usize> {
    match form {
        ModalForm::OpenInBrowser { .. } => Some(1),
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
        // The intro, then the whole URL; the host headline between them is
        // `host_view` (drawn large, not as a body line).
        ModalForm::OpenInBrowser { url, .. } => {
            let mut lines = vec![open_intro(OpenTarget::NoribaBrowser, is_macos).to_string()];
            lines.extend(wrap_modal_target(url));
            lines
        }
        // The approved copy: the page message, or for beforeunload the fixed
        // sentence and the page domain.
        ModalForm::BrowserDialog {
            kind: DialogKind::BeforeUnload,
            domain,
            top_domain,
            ..
        } => {
            let mut lines = vec!["Changes you made may not be saved.".to_string()];
            // The whole host, wrapped: its end is the registrable domain and
            // must not be elided by the drawing.
            lines.extend(wrap_target(
                if domain.is_empty() {
                    top_domain
                } else {
                    domain
                },
                HOST_BODY_CELLS,
                usize::MAX,
            ));
            lines
        }
        ModalForm::BrowserDialog { message, .. } => {
            let mut lines = dialog_subject(form).host_lines;
            lines.extend(wrapped_message(message));
            lines
        }
        ModalForm::BrowserDownload { file_name, .. } => {
            let mut lines = wrap_target(
                &format!("{file_name} can run programs on your computer."),
                TARGET_LINE_CELLS,
                usize::MAX,
            );
            lines.push("Save it to your Downloads folder?".to_string());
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
    // The prompt field takes about two lines under the message.
    let field = if matches!(
        form,
        ModalForm::BrowserDialog {
            kind: DialogKind::Prompt,
            ..
        }
    ) {
        2
    } else {
        0
    };
    // The burst checkbox row takes one more line.
    let stop = usize::from(matches!(
        form,
        ModalForm::BrowserDialog {
            offer_mute: true,
            ..
        }
    ));
    if matches!(form, ModalForm::OpenInBrowser { .. }) {
        // The gallery sample's height holds one host line; a wrapped host
        // adds a headline row per extra line.
        let lines = body_lines(form, is_macos).len() - 1;
        return browser_confirm_height_with_host(host_view(form).len(), lines);
    }
    confirm_height(body_lines(form, is_macos).len() + field + stop)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn request<'a>(kind: DialogKind, domain: &'a str, message: &'a str) -> DialogRequest<'a> {
        DialogRequest {
            generation: 1,
            request: 1,
            kind,
            domain,
            message,
            default_text: "",
        }
    }

    #[test]
    fn a_huge_message_is_capped_when_the_modal_is_built() {
        let huge = "x\n".repeat(2_000_000);
        let m = Modal::browser_dialog(
            TerminalId::new(),
            &request(DialogKind::Alert, "a.example", &huge),
            false,
        );
        let ModalForm::BrowserDialog { message, .. } = &m.form else {
            panic!("a dialog");
        };
        assert!(message.len() <= MESSAGE_MAX_LINES * 4, "{}", message.len());
        assert_eq!(message.lines().count(), MESSAGE_MAX_LINES);
        assert_eq!(body_lines(&m.form, false).len(), MESSAGE_MAX_LINES);
        // One enormous line is bounded too.
        let one_line = "y".repeat(5_000_000);
        let m = Modal::browser_dialog(
            TerminalId::new(),
            &request(DialogKind::Alert, "a.example", &one_line),
            false,
        );
        let ModalForm::BrowserDialog { message, .. } = &m.form else {
            panic!("a dialog");
        };
        assert!(message.len() < 10_000, "{}", message.len());
    }

    fn host_of(url: &str) -> Vec<crate::widget_tree::node::HostLineView> {
        host_view(&Modal::open_in_browser(TerminalId::new(), url.into()).form)
    }

    #[test]
    fn the_link_confirmation_view_carries_the_host_lines_and_the_body_does_not_repeat_them() {
        use crate::widget_tree::node::ModalFormView;
        let mut m = Modal::open_in_browser(
            TerminalId::new(),
            "https://accounts.google.com.verify-session.example.net:8443/a?b=1".into(),
        );
        let ModalFormView::Confirm {
            host, body_lines, ..
        } = m.build_form_view(
            &[],
            noriba_gallery::primitives::Rect::new(0.0, 0.0, 1000.0, 800.0),
        )
        else {
            panic!("Confirm view expected");
        };
        assert!(host.len() > 1, "a long host wraps: {host:?}");
        let dim: String = host.iter().map(|l| l.dim.as_str()).collect();
        let strong: String = host.iter().map(|l| l.strong.as_str()).collect();
        assert_eq!(dim, "accounts.google.com.verify-session.");
        assert_eq!(strong, "example.net:8443");
        // The body is the intro + the URL: the host is drawn only as the headline.
        assert_eq!(
            body_lines[0],
            open_intro(OpenTarget::NoribaBrowser, cfg!(target_os = "macos"))
        );
        let url_part = body_lines[1..].join("");
        assert!(url_part.contains("/a?b=1"));
        assert!(
            !body_lines
                .iter()
                .any(|l| l.contains("accounts.google.com.verify-session.")
                    && !l.contains("https://")),
            "the host must not repeat as a plain body line: {body_lines:?}"
        );
    }

    #[test]
    fn the_link_confirmation_shows_the_host_with_the_registrable_domain_emphasized() {
        let lines = host_of("https://accounts.google.com.verify-session.example.net:8443/a?b=1");
        let dim: String = lines.iter().map(|l| l.dim.as_str()).collect();
        let strong: String = lines.iter().map(|l| l.strong.as_str()).collect();
        assert_eq!(dim, "accounts.google.com.verify-session.");
        assert_eq!(strong, "example.net:8443");
        // The path and query are in the URL lines, never in the headline.
        let m = Modal::open_in_browser(TerminalId::new(), "https://a.example.net/p?q=1".into());
        let body = body_lines(&m.form, false);
        assert_eq!(body[0], open_intro(OpenTarget::NoribaBrowser, false));
        assert!(body[1..].join("").contains("/p?q=1"));
        // A bare host and an IDN host (punycode as is) stay whole.
        let one = host_of("http://localhost:3000/");
        assert_eq!(one.len(), 1);
        assert_eq!(format!("{}{}", one[0].dim, one[0].strong), "localhost:3000");
        let idn = host_of("https://xn--pple-43d.com/sign-in");
        assert_eq!(
            format!("{}{}", idn[0].dim, idn[0].strong),
            "xn--pple-43d.com"
        );
    }

    #[test]
    fn a_long_host_in_the_link_confirmation_is_wrapped_and_never_elided() {
        let host = format!("{}.example.org", "a".repeat(100));
        let lines = host_of(&format!("https://{host}/path"));
        let joined: String = lines
            .iter()
            .flat_map(|l| [l.dim.as_str(), l.strong.as_str()])
            .collect();
        assert_eq!(joined, host);
        assert!(lines.len() > 1, "a long host wraps over lines");
        assert!(
            lines
                .iter()
                .all(|l| l.dim.chars().count() + l.strong.chars().count()
                    <= noriba_gallery::target_wrap::HOST_LINE_CELLS),
            "{lines:?}"
        );
        assert!(!joined.contains('…'));
    }

    #[test]
    fn the_confirmation_grows_with_the_host_lines_it_wraps() {
        let short = Modal::open_in_browser(TerminalId::new(), "https://a.example.org/".into());
        let long = Modal::open_in_browser(
            TerminalId::new(),
            format!("https://{}.example.org/", "a".repeat(100)),
        );
        assert!(desired_height(&long.form, false) > desired_height(&short.form, false));
    }

    #[test]
    fn page_text_is_cleaned_before_it_reaches_a_view() {
        let m = Modal::browser_dialog(
            TerminalId::new(),
            &request(
                DialogKind::Confirm,
                "docs.\u{202E}google.com",
                "line one\u{202E}\nline\u{0}two",
            ),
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
        assert_eq!(title(&m.form), "google.com says");
    }

    #[test]
    fn a_link_past_the_typed_text_cap_still_gets_its_host_headline() {
        let url = WebUrl::parse(&format!("https://docs.example.org/{}", "あ".repeat(2000)))
            .unwrap()
            .as_str()
            .to_owned();
        assert!(url.chars().count() > noriba_viewer::web::MAX_URL_CHARS);
        let lines = host_of(&url);
        assert!(!lines.is_empty(), "the host headline was dropped");
        let joined: String = lines
            .iter()
            .map(|l| format!("{}{}", l.dim, l.strong))
            .collect();
        assert_eq!(joined, "docs.example.org");
    }

    #[test]
    fn a_long_host_is_wrapped_never_cut_in_the_title_fallback_and_the_beforeunload_body() {
        let host = format!(
            "accounts.google.com.{}.evil-registrable-domain.example",
            "a".repeat(40)
        );
        // A registrable domain of 27 characters does not fit the title.
        let m = Modal::browser_dialog(
            TerminalId::new(),
            &request(DialogKind::Alert, &host, "m"),
            false,
        );
        assert_eq!(title(&m.form), "This page says");
        let body = body_lines(&m.form, false);
        assert!(
            body.iter().all(|l| l.chars().count() <= HOST_BODY_CELLS),
            "{body:?}"
        );
        assert_eq!(
            body[..body.len() - 1].concat(),
            host,
            "the whole host, in order"
        );
        // beforeunload: the same wrapping, the registrable domain at the end.
        let u = Modal::browser_dialog(
            TerminalId::new(),
            &request(DialogKind::BeforeUnload, &host, ""),
            false,
        );
        let body = body_lines(&u.form, false);
        assert_eq!(body[0], "Changes you made may not be saved.");
        assert!(
            body[1..]
                .iter()
                .all(|l| l.chars().count() <= HOST_BODY_CELLS)
        );
        assert_eq!(body[1..].concat(), host);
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
    fn stop_is_an_addition_to_the_buttons_of_every_kind() {
        let dialog = |kind, mute| {
            Modal::browser_dialog(TerminalId::new(), &request(kind, "a.example", "m"), mute)
        };
        for kind in [
            DialogKind::Alert,
            DialogKind::Confirm,
            DialogKind::Prompt,
            DialogKind::BeforeUnload,
        ] {
            let plain = slots(&dialog(kind, false).form);
            let burst = slots(&dialog(kind, true).form);
            assert!(!plain.contains(&BrowserSlot::Stop));
            assert_eq!(burst.last(), Some(&BrowserSlot::Stop), "{kind:?}");
            assert_eq!(burst[..burst.len() - 1], plain[..], "{kind:?}");
        }
        let burst_unload = dialog(DialogKind::BeforeUnload, true);
        assert_eq!(secondary_label(&burst_unload.form), "Stay");
        assert_eq!(action_label(&burst_unload.form), "Leave");
        assert_eq!(
            secondary_label(&dialog(DialogKind::Confirm, true).form),
            "Cancel"
        );
    }

    #[test]
    fn the_approved_copy_is_used_for_downloads_and_beforeunload() {
        let d = Modal::browser_download(TerminalId::new(), 1, 1, "setup.exe");
        assert_eq!(
            body_lines(&d.form, false),
            vec![
                "setup.exe can run programs on your computer.".to_string(),
                "Save it to your Downloads folder?".to_string()
            ]
        );
        let u = Modal::browser_dialog(
            TerminalId::new(),
            &request(DialogKind::BeforeUnload, "docs.google.com", ""),
            false,
        );
        assert_eq!(
            body_lines(&u.form, false),
            vec![
                "Changes you made may not be saved.".to_string(),
                "docs.google.com".to_string()
            ]
        );
    }
}
