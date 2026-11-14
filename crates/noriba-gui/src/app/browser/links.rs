//! #169: where a clicked http(s) link goes and whether it asks first. The
//! decision is `crate::browser::link_route::link_route`; this applies it.

use noriba_viewer::link::ExternalKind;
use noriba_viewer::web::WebUrl;

use super::super::App;
use crate::browser::link_route::{LinkOrigin, LinkRoute, link_route};
use crate::state::ids::TerminalId;
use crate::state::modal::{Modal, ModalForm};

impl App {
    /// Routes `url`, clicked in terminal `tid` (or its viewer), by
    /// `link_route`: opened in the browser, asked about first (the host is
    /// shown large), or handed to the OS browser through the usual
    /// `OpenExternal` confirmation. `shift` flips the destination.
    pub(in crate::app) fn route_web_link(
        &mut self,
        tid: TerminalId,
        url: WebUrl,
        origin: LinkOrigin,
        shift: bool,
    ) {
        let route = link_route(&origin, &url, shift, self.settings.browser.open_links_in);
        match route {
            LinkRoute::Browser { confirm: false } => self.open_url_in_browser(tid, url),
            LinkRoute::Browser { confirm: true } => {
                let target = url.as_str().to_owned();
                // A double click asks once, like `push_open_external`.
                let same = self.modal_stack().last().is_some_and(|m| {
                    matches!(&m.form, ModalForm::OpenInBrowser { tid: t, url: u } if *t == tid && *u == target)
                });
                if !same {
                    self.push_modal(Modal::open_in_browser(tid, target));
                }
            }
            LinkRoute::System => {
                self.push_open_external(ExternalKind::Url, url.as_str().to_owned());
            }
        }
    }
}
