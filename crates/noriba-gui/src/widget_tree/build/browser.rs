//! #169: the browser card's header data, shaped from `BrowserHub`. The
//! page's URL goes into the tree for the header only; its title never does
//! (spec §5.12).

use std::time::Instant;

use noriba_gallery::widgets::{HeaderSecurity, HeaderUrl, StatusTone};

use crate::browser::state::{NoticeAction, NoticeKind, Security};
use crate::state::app_state::AppState;
use crate::state::ids::TerminalId;
use crate::widget_tree::node::{BrowserHeaderView, BrowserNoticeView};

/// The label of a notice's action button.
pub const SHOW_IN_FOLDER: &str = "Show in folder";
/// The body text of a page that crashed twice in a row.
pub const PAGE_CRASHED: &str = "Page crashed";
/// The button under [`PAGE_CRASHED`].
pub const RELOAD: &str = "Reload";

/// The browser card's header data for `tid`, or `None` without a page.
pub(super) fn browser_header_view(
    state: &AppState,
    tid: TerminalId,
    now: Instant,
) -> Option<BrowserHeaderView> {
    let s = state.browser.get(tid)?;
    let d = s.url.display();
    let notice = s
        .notice
        .as_ref()
        .filter(|n| now < n.expires_at)
        .map(|n| BrowserNoticeView {
            text: n.text.clone(),
            tone: match n.kind {
                NoticeKind::Saved => StatusTone::Success,
                NoticeKind::Blocked => StatusTone::Waiting,
            },
            action: n.action.as_ref().map(|a| match a {
                NoticeAction::ShowInFolder(_) => SHOW_IN_FOLDER.to_owned(),
            }),
        });
    // A platform failure (no WebView2 at all) outranks a page crash.
    let (body_text, body_action) = match &state.browser.platform_error {
        Some(msg) => (Some(msg.clone()), None),
        None if s.crashed => (Some(PAGE_CRASHED.to_owned()), Some(RELOAD.to_owned())),
        None => (None, None),
    };
    Some(BrowserHeaderView {
        url: HeaderUrl {
            scheme: d.scheme,
            subdomain: d.subdomain,
            registrable: d.registrable,
            port: d.port,
            rest: d.rest,
        },
        security: match s.security {
            Security::Https => HeaderSecurity::Secure,
            Security::Http => HeaderSecurity::NotSecure,
            Security::Other => HeaderSecurity::Other,
        },
        can_back: s.can_go_back,
        can_forward: s.can_go_forward,
        loading: s.loading,
        pane_switch: both_panes(state, tid),
        notice,
        url_highlight: s.url_highlighted(now),
        body_text,
        body_action,
    })
}

/// The front pane, when the terminal has both a file and a page (the only
/// time the `[file | web]` switch is shown).
pub(super) fn both_panes(
    state: &AppState,
    tid: TerminalId,
) -> Option<crate::browser::pane::PaneFront> {
    if state.viewer.get(tid).is_some() && state.browser.get(tid).is_some() {
        state.effective_front(tid)
    } else {
        None
    }
}
