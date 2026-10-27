//! v0.5.14 viewer navigation on `App`: `view goto` / `find` / `outline` /
//! `status` and `view open <file>:<line>` (spec §2.3-§2.7, §6.2, §6.3).
//! Markdown and source files are answered from the text the host holds;
//! a PDF find / outline is parked until the page answers it
//! (`viewer_page_requests`, deadline `PAGE_REPLY_SECS`).

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use noriba_viewer::find::{FindError, MAX_MATCHES, find_in_text, fold};
use noriba_viewer::location::{Location, format_location};
use noriba_viewer::protocol::{IpcRequest, IpcResponse, JumpTarget, OutlineItem, PdfMatch};
use noriba_viewer::resolve::{DocumentKind, document_kind};

use super::messaging::{IpcStep, ParkedTicket};
use super::viewer::tid_of;
use super::{App, DeadlineKind};
use crate::state::ids::TerminalId;
use crate::viewer::ipc::PendingRequest;
use crate::viewer::state::{DocContent, DocStatus, FindSession, FoundMatch, PageRequestKind};

const NO_FILE: &str = "no file is open in the viewer";
const LOADING: &str = "the document is still loading, retry";
const NOT_ON_SCREEN: &str = "the PDF is not on screen (switch to this terminal and show the window), so it cannot be searched";
const NO_ANSWER: &str = "the viewer page did not answer";
const PDF_BY_PAGE: &str = "a PDF is addressed by page (p.3), not by line";
const TEXT_BY_LINE: &str = "a Markdown or source file is addressed by line (12), not by page";
const IMAGE_NO_PLACE: &str = "an image has no lines or pages to address";
const NO_PREVIOUS_FIND: &str = "no previous find";
const BACKGROUND: &str = " (shown when this terminal is active)";
/// How many characters of a line a `goto` reply quotes.
const LINE_TEXT_CHARS: usize = 80;
/// How many characters of an excerpt or outline title a reply quotes.
const MAX_TEXT_CHARS: usize = 200;

/// Document or page text made safe for the CLI's stdout (spec §7): every
/// control character (C0, DEL, C1) is dropped, as `txt_value` does, so a
/// file or a PDF bookmark cannot write escape sequences into the agent's
/// terminal, and the result is capped at `MAX_TEXT_CHARS`.
fn clean(s: &str) -> String {
    s.chars()
        .filter(|&c| !(c.is_control() || ('\u{80}'..='\u{9f}').contains(&c)))
        .take(MAX_TEXT_CHARS)
        .collect()
}

/// The page's matches with at most `MAX_MATCHES` kept (spec §7); a longer
/// list counts as truncated.
fn cap_matches(mut matches: Vec<PdfMatch>, truncated: bool) -> (Vec<PdfMatch>, bool) {
    let over = matches.len() > MAX_MATCHES;
    matches.truncate(MAX_MATCHES);
    (matches, truncated || over)
}

/// The number of lines in `text` as the page numbers them: a final newline
/// does not start another line, and an empty text still has line 1.
fn line_count(text: &str) -> u32 {
    u32::try_from(text.lines().count().max(1)).unwrap_or(u32::MAX)
}

/// Line `line` (1-based) folded as `find` folds it, cut to 80 characters.
fn line_text(text: &str, line: u32) -> String {
    let raw = text
        .lines()
        .nth(line.saturating_sub(1) as usize)
        .unwrap_or("");
    clean(fold(raw).trim())
        .chars()
        .take(LINE_TEXT_CHARS)
        .collect()
}

/// The kind name `view status` shows: `Markdown`, `PDF`, the language or
/// the image format.
fn kind_name(path: &Path, content: Option<&DocContent>) -> &'static str {
    let kind = match content {
        Some(DocContent::Markdown { .. }) => DocumentKind::Markdown,
        Some(DocContent::Pdf { .. }) => DocumentKind::Pdf,
        Some(DocContent::Code { .. }) => DocumentKind::Code,
        Some(DocContent::Image { .. }) => DocumentKind::Image,
        None => document_kind(path),
    };
    kind.label(path)
}

/// The searchable text of a Markdown (its source) or source file.
fn source_text(content: &DocContent) -> Option<&str> {
    match content {
        DocContent::Markdown { raw, .. } => Some(raw),
        DocContent::Code { text, .. } => Some(text),
        DocContent::Pdf { .. } | DocContent::Image { .. } => None,
    }
}

/// `1 match`, `3 matches`, `100+ matches` (every reply counts this way).
fn matches_text(n: usize, truncated: bool) -> String {
    match (n, truncated) {
        (n, true) => format!("{n}+ matches"),
        (1, false) => "1 match".to_string(),
        (n, false) => format!("{n} matches"),
    }
}

/// A location in the quote form: `docs/plan.md:12-20` / `paper.pdf p.3`.
fn location_text(path: &str, loc: Location) -> String {
    match loc {
        Location::Lines { .. } => format!("{path}:{}", format_location(loc)),
        Location::Pages { .. } => format!("{path} {}", format_location(loc)),
    }
}

/// Refuse a location whose unit does not fit the file's kind (by extension,
/// so a file not loaded yet is refused too).
fn check_unit(path: &Path, at: Location) -> Result<(), String> {
    let kind = document_kind(path);
    if kind == DocumentKind::Image {
        return Err(IMAGE_NO_PLACE.into());
    }
    match (kind.has_pages(), at.is_pages()) {
        (true, false) => Err(PDF_BY_PAGE.into()),
        (false, true) => Err(TEXT_BY_LINE.into()),
        _ => Ok(()),
    }
}

fn text_matches(text: &str, query: &str) -> Result<(Vec<FoundMatch>, bool), String> {
    let (found, truncated) = find_in_text(text, query).map_err(|e| match e {
        FindError::EmptyQuery => "nothing to find (the search text is empty)".to_string(),
    })?;
    let matches = found
        .into_iter()
        .map(|m| FoundMatch {
            location: Location::Lines {
                first: m.first_line,
                last: m.last_line,
            },
            excerpt: clean(&m.excerpt),
            target: JumpTarget::Lines {
                first: m.first_line,
                last: m.last_line,
                text: Some(m.matched),
            },
        })
        .collect();
    Ok((matches, truncated))
}

fn pdf_matches(matches: Vec<PdfMatch>) -> Vec<FoundMatch> {
    matches
        .into_iter()
        .map(|m| FoundMatch {
            location: Location::Pages {
                first: m.page,
                last: m.page,
            },
            excerpt: clean(&m.excerpt),
            target: JumpTarget::PdfMatch {
                page: m.page,
                start: m.start,
                end: m.end,
            },
        })
        .collect()
}

/// What a finished search is for: a `find` (list only, or jump to match
/// `nth`), or a `find --next` / `--prev` continuing from `current`.
enum FindUse {
    First { list: bool, nth: Option<u32> },
    Step { forward: bool },
}

fn outline_text_rows(items: &[OutlineItem]) -> String {
    items
        .iter()
        .map(|i| {
            let line = i.line.map_or_else(|| "?".to_string(), |l| l.to_string());
            format!(
                "{line}  {} {}",
                "#".repeat(usize::from(i.level)),
                clean(&i.title)
            )
        })
        .collect::<Vec<_>>()
        .join("\n")
}

fn outline_pdf_rows(items: &[OutlineItem]) -> String {
    items
        .iter()
        .map(|i| {
            let page = i.page.map_or_else(|| "?".to_string(), |p| p.to_string());
            let indent = "  ".repeat(usize::from(i.level.saturating_sub(1)));
            format!("p.{page}  {indent}{}", clean(&i.title))
        })
        .collect::<Vec<_>>()
        .join("\n")
}

impl App {
    /// Whether `tid`'s page is on screen: it is the active terminal, the
    /// last frame declared its viewer surface and the window is not hidden
    /// (a hidden window skips Phase B, so `viewer_declared` is stale and
    /// `PageSync` never pushes a request to the page).
    pub(super) fn page_shows(&self, tid: TerminalId) -> bool {
        self.state.active_terminal == Some(tid)
            && self.viewer_declared == Some(tid)
            && !self.state.window_state.is_hidden()
    }

    /// `doc` as the terminal's quotes name it (relative to its cwd).
    fn display_path_for(&self, tid: TerminalId, doc: &Path) -> String {
        let cwd = self.state.find_terminal(tid).and_then(|t| t.cwd.clone());
        noriba_viewer::quote::display_path(doc, cwd.as_deref())
    }

    /// `goto` / `find` / `find --next` / `outline` / `status`.
    pub(super) fn answer_view_request(&mut self, req: IpcRequest) -> IpcStep {
        let terminal = match &req {
            IpcRequest::Goto { terminal, .. }
            | IpcRequest::Find { terminal, .. }
            | IpcRequest::FindStep { terminal, .. }
            | IpcRequest::Outline { terminal }
            | IpcRequest::ViewStatus { terminal } => terminal,
            _ => unreachable!("only view navigation requests are answered here"),
        };
        let Some(tid) = tid_of(terminal, &self.state) else {
            return IpcStep::Reply(IpcResponse::err("unknown terminal"));
        };
        if self.state.viewer.get(tid).is_none() {
            return IpcStep::Reply(IpcResponse::err(NO_FILE));
        }
        match req {
            IpcRequest::Goto { at, .. } => IpcStep::Reply(self.goto(tid, at)),
            IpcRequest::Find {
                query, list, nth, ..
            } => self.find(tid, query, FindUse::First { list, nth }, None),
            IpcRequest::FindStep { forward, .. } => self.find_step(tid, forward),
            IpcRequest::Outline { .. } => self.outline(tid),
            IpcRequest::ViewStatus { .. } => IpcStep::Reply(self.view_status(tid)),
            _ => unreachable!("matched above"),
        }
    }

    /// Validate `at` against `tid`'s document and build its jump and the
    /// reply text. A document still loading is not validated (the page
    /// clamps to its last line) and its reply carries no line text.
    fn plan_jump(&self, tid: TerminalId, at: Location) -> Result<(JumpTarget, String), String> {
        let s = self.state.viewer.get(tid).ok_or(NO_FILE)?;
        check_unit(&s.path, at)?;
        let path = self.display_path_for(tid, &s.path);
        match at {
            Location::Lines { first, last } => {
                let mut reply = location_text(&path, at);
                if let Some(text) = s.content.as_deref().and_then(source_text) {
                    let lines = line_count(text);
                    if last > lines {
                        return Err(format!(
                            "line {last} is beyond the end of the file ({lines} lines)"
                        ));
                    }
                    reply.push_str(&format!(" \"{}\"", line_text(text, first)));
                }
                Ok((
                    JumpTarget::Lines {
                        first,
                        last,
                        text: None,
                    },
                    reply,
                ))
            }
            Location::Pages { first, last } => {
                let pages = s.pdf_view.map(|v| v.pages).filter(|&p| p > 0);
                let mut reply = format!("{path} p.{first}");
                if let Some(pages) = pages {
                    if last > pages {
                        return Err(format!("page {last} is beyond the last page ({pages})"));
                    }
                    reply.push_str(&format!(" of {pages}"));
                }
                Ok((JumpTarget::Page { page: first }, reply))
            }
        }
    }

    fn jump_to(&mut self, tid: TerminalId, target: JumpTarget) {
        if self.state.viewer.set_jump(tid, target).is_some() {
            self.invalidate();
        }
    }

    fn goto(&mut self, tid: TerminalId, at: Location) -> IpcResponse {
        match self.plan_jump(tid, at) {
            Ok((target, mut reply)) => {
                self.jump_to(tid, target);
                if !self.page_shows(tid) {
                    reply.push_str(BACKGROUND);
                }
                IpcResponse::ok_with_data(reply)
            }
            Err(e) => IpcResponse::err(e),
        }
    }

    /// `view open <file>:<line>` / `<file> p.<n>` after the `Open` arm's
    /// checks: the same file jumps without a reload (validated against its
    /// text); another file is opened and the jump waits for its load.
    pub(super) fn open_at(&mut self, tid: TerminalId, path: PathBuf, at: Location) -> IpcResponse {
        if let Err(e) = check_unit(&path, at) {
            return IpcResponse::err(e);
        }
        let same = self.state.viewer.get(tid).is_some_and(|s| s.path == path);
        if !same {
            self.open_viewer(tid, path);
        }
        match self.plan_jump(tid, at) {
            Ok((target, mut reply)) => {
                self.jump_to(tid, target);
                // The page is about to show this terminal's new document,
                // so only a background terminal waits.
                if self.state.active_terminal != Some(tid) {
                    reply.push_str(BACKGROUND);
                }
                IpcResponse::ok_with_data(reply)
            }
            Err(e) => IpcResponse::err(e),
        }
    }

    /// A Markdown / source search runs here; a PDF search is parked for
    /// the page. `previous`: see `finish_find`.
    fn find(
        &mut self,
        tid: TerminalId,
        query: String,
        how: FindUse,
        previous: Option<usize>,
    ) -> IpcStep {
        let Some(s) = self.state.viewer.get(tid) else {
            return IpcStep::Reply(IpcResponse::err(NO_FILE));
        };
        // An image has no text to search (by extension, like `check_unit`).
        if document_kind(&s.path) == DocumentKind::Image {
            return IpcStep::Reply(IpcResponse::err(IMAGE_NO_PLACE));
        }
        let Some(content) = s.content.clone() else {
            return IpcStep::Reply(IpcResponse::err(LOADING));
        };
        let version = s.version;
        match source_text(&content) {
            Some(text) => IpcStep::Reply(match text_matches(text, &query) {
                Ok((matches, truncated)) => {
                    self.finish_find(tid, query, version, matches, truncated, how, previous)
                }
                Err(e) => IpcResponse::err(e),
            }),
            None => self.park_page_request(tid, PageRequestKind::FindInPdf { query }),
        }
    }

    /// `find --next` / `--prev`: continue the session, searching again
    /// first when the document changed since.
    fn find_step(&mut self, tid: TerminalId, forward: bool) -> IpcStep {
        let Some(s) = self.state.viewer.get(tid) else {
            return IpcStep::Reply(IpcResponse::err(NO_FILE));
        };
        let Some(session) = s.find.clone() else {
            return IpcStep::Reply(IpcResponse::err(NO_PREVIOUS_FIND));
        };
        if session.version == s.version {
            return IpcStep::Reply(self.step_session(tid, session, forward));
        }
        // A PDF answer reads `previous` from the session still stored.
        self.find(
            tid,
            session.query,
            FindUse::Step { forward },
            session.current,
        )
    }

    /// Store a finished search and answer it (`how` says what for).
    /// `previous` is the current match of the session a step searched again.
    #[allow(clippy::too_many_arguments)]
    fn finish_find(
        &mut self,
        tid: TerminalId,
        query: String,
        version: u64,
        matches: Vec<FoundMatch>,
        truncated: bool,
        how: FindUse,
        previous: Option<usize>,
    ) -> IpcResponse {
        let Some(doc) = self.state.viewer.get(tid).map(|s| s.path.clone()) else {
            return IpcResponse::err(NO_FILE);
        };
        if matches.is_empty() {
            if let Some(s) = self.state.viewer.get_mut(tid) {
                s.find = None;
            }
            return IpcResponse::err(format!("no matches for \"{query}\""));
        }
        let mut session = FindSession {
            query,
            version,
            matches,
            current: None,
            truncated,
        };
        match how {
            FindUse::Step { forward } => {
                session.current = previous.filter(|&c| c < session.matches.len());
                self.step_session(tid, session, forward)
            }
            FindUse::First { list, nth } => {
                let n = nth.unwrap_or(1) as usize;
                if !list && (n == 0 || n > session.matches.len()) {
                    return IpcResponse::err(format!(
                        "match {n} does not exist ({})",
                        matches_text(session.matches.len(), truncated)
                    ));
                }
                let path = self.display_path_for(tid, &doc);
                let mut lines = vec![format!(
                    "{} for \"{}\" in {path}",
                    matches_text(session.matches.len(), truncated),
                    session.query
                )];
                for (i, m) in session.matches.iter().enumerate() {
                    lines.push(format!(
                        "{}  {}  {}",
                        i + 1,
                        location_text(&path, m.location),
                        m.excerpt
                    ));
                }
                if !list {
                    let m = &session.matches[n - 1];
                    lines.push(format!(
                        "jumped to #{n} ({})",
                        location_text(&path, m.location)
                    ));
                    let target = m.target.clone();
                    session.current = Some(n - 1);
                    self.jump_to(tid, target);
                }
                if let Some(s) = self.state.viewer.get_mut(tid) {
                    s.find = Some(session);
                }
                IpcResponse::ok_with_data(lines.join("\n"))
            }
        }
    }

    /// Move `session` one match on and jump there; at either end the
    /// session is kept as it was and the reply says why.
    fn step_session(
        &mut self,
        tid: TerminalId,
        mut session: FindSession,
        forward: bool,
    ) -> IpcResponse {
        let len = session.matches.len();
        let total = if session.truncated {
            format!("{len}+")
        } else {
            len.to_string()
        };
        let next = match (session.current, forward) {
            (None, true) => Ok(0),
            (None, false) => Ok(len - 1),
            (Some(c), true) if c + 1 < len => Ok(c + 1),
            (Some(c), true) => Err(format!("no more matches ({} of {total})", c + 1)),
            (Some(c), false) if c > 0 => Ok(c - 1),
            (Some(_), false) => Err("already at the first match".to_string()),
        };
        let reply = next.map(|i| {
            session.current = Some(i);
            let m = &session.matches[i];
            let path = self
                .state
                .viewer
                .get(tid)
                .map(|s| self.display_path_for(tid, &s.path))
                .unwrap_or_default();
            let reply = format!(
                "jumped to #{} of {total} ({})  {}",
                i + 1,
                location_text(&path, m.location),
                m.excerpt
            );
            (m.target.clone(), reply)
        });
        if let Some(s) = self.state.viewer.get_mut(tid) {
            s.find = Some(session);
        }
        match reply {
            Ok((target, reply)) => {
                self.jump_to(tid, target);
                IpcResponse::ok_with_data(reply)
            }
            Err(e) => IpcResponse::err(e),
        }
    }

    fn outline(&mut self, tid: TerminalId) -> IpcStep {
        let Some(s) = self.state.viewer.get(tid) else {
            return IpcStep::Reply(IpcResponse::err(NO_FILE));
        };
        let reply = match (document_kind(&s.path), s.content.as_deref()) {
            (_, Some(DocContent::Code { .. })) | (DocumentKind::Code, None) => {
                IpcResponse::ok_with_data("no outline (source file)")
            }
            (_, Some(DocContent::Image { .. })) | (DocumentKind::Image, None) => {
                IpcResponse::ok_with_data("no outline (image)")
            }
            (_, None) => IpcResponse::err(LOADING),
            (_, Some(DocContent::Markdown { raw, .. })) => {
                let items = noriba_viewer::markdown::outline(raw);
                IpcResponse::ok_with_data(if items.is_empty() {
                    "no outline (no headings)".to_string()
                } else {
                    outline_text_rows(&items)
                })
            }
            (_, Some(DocContent::Pdf { .. })) => {
                return self.park_page_request(tid, PageRequestKind::Outline);
            }
        };
        IpcStep::Reply(reply)
    }

    fn view_status(&self, tid: TerminalId) -> IpcResponse {
        let Some(s) = self.state.viewer.get(tid) else {
            return IpcResponse::err(NO_FILE);
        };
        let path = self.display_path_for(tid, &s.path);
        let Some(content) = s.content.as_deref() else {
            return IpcResponse::ok_with_data(format!("{path} (loading)"));
        };
        let reply = match source_text(content) {
            None => match (content, s.pdf_view) {
                (DocContent::Image { .. }, _) => {
                    let kind = kind_name(&s.path, Some(content));
                    match (&s.status, s.image_view) {
                        (DocStatus::NotImage, _) => format!("{path} ({kind}; cannot be decoded)"),
                        (_, None) => format!("{path} ({kind}; not shown yet)"),
                        (_, Some(v)) => {
                            let zoom = v
                                .zoom
                                .map_or("fit".to_string(), |z| format!("{}%", (z * 100.0).round()));
                            format!("{path} ({kind} {}×{}, {zoom})", v.width, v.height)
                        }
                    }
                }
                (_, Some(v)) if v.pages > 0 => {
                    format!("{path} p.{} of {} (PDF)", v.page, v.pages)
                }
                (_, Some(v)) => format!("{path} p.{} (PDF)", v.page),
                (_, None) => format!("{path} (PDF; not shown yet)"),
            },
            Some(text) => {
                let kind = kind_name(&s.path, Some(content));
                let lines = line_count(text);
                match s.lines_on_screen {
                    Some((first, last)) => format!(
                        "{} ({kind}, {lines} lines)",
                        location_text(&path, Location::Lines { first, last })
                    ),
                    None => format!("{path} ({kind}, {lines} lines; not shown yet)"),
                }
            }
        };
        IpcResponse::ok_with_data(reply)
    }

    /// Ask `tid`'s page (`PageSync` pushes the request) and park the CLI
    /// request until the answer. Only a page on screen can answer.
    fn park_page_request(&mut self, tid: TerminalId, kind: PageRequestKind) -> IpcStep {
        if !self.page_shows(tid) {
            return IpcStep::Reply(IpcResponse::err(NOT_ON_SCREEN));
        }
        let Some(version) = self.state.viewer.get(tid).map(|s| s.version) else {
            return IpcStep::Reply(IpcResponse::err(NO_FILE));
        };
        let Some(req) = self.state.viewer.set_page_request(tid, kind) else {
            return IpcStep::Reply(IpcResponse::err(NO_FILE));
        };
        self.invalidate();
        let deadline = Instant::now() + self.page_reply_wait;
        // Phase A answers "did not answer" at the deadline, so a frame must
        // run then even if nothing else wakes one.
        self.arm_frame_deadline(DeadlineKind::PageRequest, deadline);
        IpcStep::Parked(ParkedTicket {
            req,
            tid,
            version,
            deadline,
        })
    }

    /// Take the parked request the page answered (same `req` and
    /// `version`) and drop the page request it was waiting on.
    fn take_parked(&mut self, tid: TerminalId, req: u64, version: u64) -> Option<PendingRequest> {
        let i = self
            .viewer_page_requests
            .iter()
            .position(|(t, _)| t.tid == tid && t.req == req && t.version == version)?;
        let (_, pending) = self.viewer_page_requests.remove(i);
        if let Some(s) = self.state.viewer.get_mut(tid)
            && s.page_request.as_ref().is_some_and(|p| p.req == req)
        {
            s.page_request = None;
        }
        Some(pending)
    }

    /// The page's `find-result`.
    pub(super) fn on_find_result(
        &mut self,
        tid: TerminalId,
        req: u64,
        version: u64,
        matches: Vec<PdfMatch>,
        truncated: bool,
    ) {
        let Some(pending) = self.take_parked(tid, req, version) else {
            return;
        };
        let (matches, truncated) = cap_matches(matches, truncated);
        let session = self.state.viewer.get(tid).and_then(|s| s.find.clone());
        let (query, how, previous) = match &pending.request {
            IpcRequest::Find {
                query, list, nth, ..
            } => (
                query.clone(),
                FindUse::First {
                    list: *list,
                    nth: *nth,
                },
                None,
            ),
            IpcRequest::FindStep { forward, .. } => {
                let Some(session) = session else {
                    pending.reply(IpcResponse::err(NO_PREVIOUS_FIND));
                    return;
                };
                (
                    session.query,
                    FindUse::Step { forward: *forward },
                    session.current,
                )
            }
            _ => {
                pending.reply(IpcResponse::err(NO_ANSWER));
                return;
            }
        };
        let resp = self.finish_find(
            tid,
            query,
            version,
            pdf_matches(matches),
            truncated,
            how,
            previous,
        );
        pending.reply(resp);
    }

    /// The page's `outline-result` (the PDF's bookmarks).
    pub(super) fn on_outline_result(
        &mut self,
        tid: TerminalId,
        req: u64,
        version: u64,
        items: Vec<OutlineItem>,
    ) {
        let Some(pending) = self.take_parked(tid, req, version) else {
            return;
        };
        pending.reply(IpcResponse::ok_with_data(if items.is_empty() {
            "no outline (the PDF has no bookmarks)".to_string()
        } else {
            outline_pdf_rows(&items)
        }));
    }

    /// Answer every parked request whose deadline is not after `now`.
    pub(crate) fn expire_page_requests_at(&mut self, now: Instant) {
        if self.viewer_page_requests.is_empty() {
            return;
        }
        let (due, waiting): (Vec<_>, Vec<_>) = std::mem::take(&mut self.viewer_page_requests)
            .into_iter()
            .partition(|(t, _)| t.deadline <= now);
        self.viewer_page_requests = waiting;
        for (ticket, pending) in due {
            if let Some(s) = self.state.viewer.get_mut(ticket.tid)
                && s.page_request.as_ref().is_some_and(|p| p.req == ticket.req)
            {
                s.page_request = None;
            }
            pending.reply(IpcResponse::err(NO_ANSWER));
        }
        // The frame deadline holds one time per kind: wake for the next one.
        if let Some(next) = self
            .viewer_page_requests
            .iter()
            .map(|(t, _)| t.deadline)
            .min()
        {
            self.arm_frame_deadline(DeadlineKind::PageRequest, next);
        }
    }

    /// Test-only: how long a request parked for the page waits (normally
    /// `PAGE_REPLY_SECS`).
    #[doc(hidden)]
    pub fn test_set_page_reply_wait(&mut self, wait: Duration) {
        self.page_reply_wait = wait;
    }

    /// Test-only: serve `noriba-cli` requests from `server` (a test
    /// endpoint), drained by `sync_viewer_requests` as in the real app.
    #[doc(hidden)]
    pub fn test_set_viewer_ipc(&mut self, server: crate::viewer::ipc::IpcServer) {
        self.viewer_ipc = Some(server);
    }

    /// Test-only: dispatch `req` as the Phase A pump does; the receiver
    /// gets the answer at once, or when the parked request is answered.
    #[doc(hidden)]
    pub fn test_park_request(&mut self, req: IpcRequest) -> std::sync::mpsc::Receiver<IpcResponse> {
        let (p, rx) = PendingRequest::pair(req.clone());
        let step = self.dispatch_ipc_request(req);
        self.settle_ipc_step(step, p);
        rx
    }

    /// Test-only: what the last frame declared (see `page_shows`).
    #[doc(hidden)]
    pub fn test_set_viewer_declared(&mut self, tid: Option<TerminalId>) {
        self.viewer_declared = tid;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn line_count_counts_as_the_page_numbers_lines() {
        assert_eq!(line_count("a\nb\n"), 2);
        assert_eq!(line_count("a\nb"), 2);
        assert_eq!(line_count(""), 1);
        assert_eq!(line_count("a\n\n"), 2);
    }

    #[test]
    fn line_text_is_folded_and_cut_to_80_chars() {
        assert_eq!(line_text("x\n  ## Over\tView  \n", 2), "## over view");
        assert_eq!(line_text("a\n", 9), "");
        let long = "é".repeat(100);
        assert_eq!(line_text(&long, 1).chars().count(), 80);
    }

    #[test]
    fn kind_name_comes_from_the_content_or_the_extension() {
        let md = DocContent::Markdown {
            html: String::new(),
            raw: String::new(),
        };
        assert_eq!(kind_name(Path::new("a.md"), Some(&md)), "Markdown");
        assert_eq!(kind_name(Path::new("a.pdf"), None), "PDF");
        assert_eq!(kind_name(Path::new("main.rs"), None), "Rust");
        assert_eq!(kind_name(Path::new("notes.txt"), None), "Text");
    }

    #[test]
    fn match_counts_are_pluralised_in_one_place() {
        assert_eq!(matches_text(1, false), "1 match");
        assert_eq!(matches_text(3, false), "3 matches");
        assert_eq!(matches_text(100, true), "100+ matches");
    }

    #[test]
    fn outline_rows_indent_pdf_bookmarks_and_mark_unresolved_pages() {
        let item = |level, title: &str, page| OutlineItem {
            level,
            title: title.into(),
            line: None,
            page,
        };
        assert_eq!(
            outline_pdf_rows(&[item(1, "A", Some(1)), item(3, "B", None)]),
            "p.1  A\np.?      B"
        );
        let heading = OutlineItem {
            level: 2,
            title: "Overview".into(),
            line: Some(12),
            page: None,
        };
        assert_eq!(outline_text_rows(&[heading]), "12  ## Overview");
    }

    #[test]
    fn page_text_loses_control_characters_and_is_capped() {
        assert_eq!(clean("\x1b[31mred\x07 ti\u{85}tle\x7f"), "[31mred title");
        assert_eq!(clean("\x1b]0;owned\x07章"), "]0;owned章");
        let long = "あ".repeat(MAX_TEXT_CHARS + 10);
        assert_eq!(clean(&long).chars().count(), MAX_TEXT_CHARS);
        let found = text_matches("a \x1b[2Jfox\n", "fox").unwrap().0;
        assert!(!found[0].excerpt.contains('\x1b'), "{:?}", found[0].excerpt);
        assert_eq!(line_text("\x1b[2J# T\x07\n", 1), "[2j# t");
        let m = |excerpt: &str| PdfMatch {
            page: 1,
            excerpt: excerpt.into(),
            start: noriba_viewer::protocol::TextPos { item: 0, offset: 0 },
            end: noriba_viewer::protocol::TextPos { item: 0, offset: 1 },
        };
        assert_eq!(pdf_matches(vec![m("\u{9b}x\x1b")])[0].excerpt, "x");
        let item = OutlineItem {
            level: 1,
            title: "\x1b]0;pwn\x07Intro".into(),
            line: None,
            page: Some(1),
        };
        assert_eq!(
            outline_pdf_rows(std::slice::from_ref(&item)),
            "p.1  ]0;pwnIntro"
        );
        let heading = OutlineItem {
            line: Some(3),
            page: None,
            ..item
        };
        assert_eq!(outline_text_rows(&[heading]), "3  # ]0;pwnIntro");
    }

    #[test]
    fn a_find_result_longer_than_max_matches_is_cut_and_marked_truncated() {
        let m = PdfMatch {
            page: 1,
            excerpt: "x".into(),
            start: noriba_viewer::protocol::TextPos { item: 0, offset: 0 },
            end: noriba_viewer::protocol::TextPos { item: 0, offset: 1 },
        };
        let (kept, truncated) = cap_matches(vec![m.clone(); MAX_MATCHES + 1], false);
        assert_eq!((kept.len(), truncated), (MAX_MATCHES, true));
        let (kept, truncated) = cap_matches(vec![m.clone(); MAX_MATCHES], false);
        assert_eq!((kept.len(), truncated), (MAX_MATCHES, false));
        let (kept, truncated) = cap_matches(vec![m; 3], true);
        assert_eq!((kept.len(), truncated), (3, true));
    }
}
