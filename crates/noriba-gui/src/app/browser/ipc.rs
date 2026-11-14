//! #169: the `noriba-cli` requests that concern the web slot: `OpenUrl`, and
//! the reply of `view status` for a page (the slot-aware `Close` and the
//! refusal of `goto` / `find` / `outline` sit at their old entrances).

use noriba_viewer::protocol::IpcResponse;
use noriba_viewer::web::{WebUrl, WebUrlError, clean_title};

use super::super::App;
use super::super::viewer::tid_of;
use crate::state::ids::TerminalId;

/// What `view status` says when a slot is asked for but holds nothing.
pub(in crate::app) const NO_PAGE: &str = "no web page is open in the viewer";

fn url_error_text(e: &WebUrlError) -> &'static str {
    match e {
        WebUrlError::Empty => "the URL is empty",
        WebUrlError::TooLong => "the URL is too long",
        WebUrlError::HiddenCharacter => "the URL has a control or invisible character",
        WebUrlError::NotHttp => "only http and https URLs open in the browser",
        WebUrlError::Invalid => "the URL is not valid",
        WebUrlError::UserInfo => "the URL has a user name or password",
        WebUrlError::NoHost => "the URL has no host",
    }
}

impl App {
    /// `OpenUrl`: show a page in a local terminal's web slot. The terminal
    /// must exist; no project limit is added (the CLI's own terminal id is
    /// the authority, as for `Open`).
    pub(in crate::app) fn answer_browser_ipc(&mut self, terminal: &str, url: &str) -> IpcResponse {
        let Some(tid) = tid_of(terminal, &self.state) else {
            return IpcResponse::err("unknown terminal");
        };
        // The CLI sends the serialization of a URL it already parsed (with the
        // typed-text cap): percent-encoding can inflate that past the cap.
        match WebUrl::parse_serialized(url) {
            Ok(url) => {
                self.open_url_in_browser(tid, url);
                IpcResponse::ok()
            }
            Err(e) => IpcResponse::err(format!("cannot open the URL: {}", url_error_text(&e))),
        }
    }

    /// `view status` of a web pane: `<origin><path> (Web, "<title>")`, the
    /// persisted form of the URL (no query, no fragment) and the cleaned title.
    pub(in crate::app) fn web_status(&self, tid: TerminalId) -> IpcResponse {
        let Some(s) = self.state.browser.get(tid) else {
            return IpcResponse::err(NO_PAGE);
        };
        IpcResponse::ok_with_data(format!(
            "{} (Web, \"{}\")",
            s.url.persisted(),
            clean_title(&s.title)
        ))
    }
}
