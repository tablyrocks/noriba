//! `noriba-cli msg` requests and the per-project messaging hosts on `App`
//! (v0.5.4). The IPC server itself and its Phase A pump stay in
//! `app/viewer.rs`; this file classifies each request (`dispatch_ipc_request`),
//! answers the join / leave / status ones on the UI thread, keeps one
//! `MessagingHost` per project in step with the project list and injects the
//! messages the hosts received.

use std::collections::HashSet;
use std::time::Instant;

use noriba_messaging::net::payload_fits;
use noriba_messaging::protocol::MessagePayload;
use zeroize::Zeroizing;

use noriba_config::passcode_policy::{self, POLICY_CLI_ERROR};
use noriba_messaging::discovery::validate_role;
use noriba_viewer::protocol::{
    IpcRequest, IpcResponse, MSG_PASSCODE_LOADING, MSG_PASSCODE_UNREADABLE, NOT_RESPONDING,
};

use crate::messaging::status_view::diagnostic_lines;
use crate::state::project::ProjectPasscode;

use super::App;
use super::deliveries::Enqueued;
use super::delivery_queue::{Delivery, DeliverySource};
use super::messaging_epoch::EpochStep;
use super::viewer::tid_of;
use crate::messaging::{
    IncomingMessage, MessagingHost, NetJob, STARTING, SendFailure, SendReport, Sender, build_host,
    full_uuid_match, job_expired, local_payload, spawn_host_builder,
};
use crate::state::ids::{ProjectId, TerminalId};

/// The reply when the terminal's project has a name that another project's name equals once trimmed,
/// NFC-normalized and lowercased: the two would be one group on the network, so messaging runs for neither
/// (#357; renaming one of them brings it back).
pub(crate) const NAME_COLLISION: &str = "the project name matches another project's name once case and Unicode forms are ignored; rename one of them in the project settings";

/// The reply when the terminal's project has no passcode (the user sets one
/// in the project modal).
pub(crate) const NO_PASSCODE: &str = "no passcode configured for this project";

/// Why project `pid` has no messaging host for want of a usable passcode: the
/// store is still being read, the store could not give it back, or there is
/// none (also a blank one, or an unknown project). #332 A name that collides with another project's comes
/// first: whatever the passcode, that project runs no messaging until it is renamed (#357).
pub(crate) fn no_host_reason_of(
    state: &crate::state::app_state::AppState,
    pid: ProjectId,
) -> &'static str {
    if state.project_name_collides(pid) {
        return NAME_COLLISION;
    }
    passcode_reason_of(state, pid)
}

/// [`no_host_reason_of`] without the name collision check, for a caller that already has the colliding set
/// of this Phase A (#357). A stored passcode that fails the policy answers `POLICY_CLI_ERROR`: it is kept, but
/// the project runs no messaging until the user sets one that passes (spec 5.8).
fn passcode_reason_of(state: &crate::state::app_state::AppState, pid: ProjectId) -> &'static str {
    let Some(project) = state.projects.iter().find(|p| p.id == pid) else {
        return NO_PASSCODE;
    };
    match &project.passcode {
        ProjectPasscode::Loading => MSG_PASSCODE_LOADING,
        ProjectPasscode::Unreadable(_) => MSG_PASSCODE_UNREADABLE,
        ProjectPasscode::Set { value, .. } if passcode_fails_policy(value, &project.name) => {
            POLICY_CLI_ERROR
        }
        _ => NO_PASSCODE,
    }
}

/// Whether the stored `passcode` of the project named `name` fails the passcode policy. The policy trims first,
/// so a stored value with surrounding spaces is judged (and used, see `normalize_secret_input`) as its trimmed
/// form; a blank one is no passcode at all, not a failing one.
pub(crate) fn passcode_fails_policy(passcode: &str, name: &str) -> bool {
    passcode_policy::check(passcode, name).is_err()
}

/// What `App::dispatch_ipc_request` makes of one `noriba-cli` request.
pub(crate) enum IpcStep {
    /// Answered on the UI thread.
    Reply(IpcResponse),
    /// Discovery or delivery for the terminal's project: that project's
    /// messaging worker answers from its thread.
    Network(ProjectId, NetJob),
    /// v0.5.14: the viewer page answers (a PDF find / outline); the request
    /// waits in `App::viewer_page_requests` until then or its deadline.
    Parked(ParkedTicket),
}

/// A request waiting for the viewer page: answered by the page message
/// with the same `req` and `version` (`App::on_find_result` /
/// `on_outline_result`), or with "did not answer" at `deadline`.
pub(crate) struct ParkedTicket {
    pub req: u64,
    pub tid: TerminalId,
    pub version: u64,
    pub deadline: std::time::Instant,
}

/// The terminal a `noriba-cli msg` request names and the project it belongs
/// to: messaging is always the terminal's own project, never the active one.
pub(super) fn tid_and_project_of(
    s: &str,
    state: &crate::state::app_state::AppState,
) -> Option<(TerminalId, ProjectId)> {
    let tid = tid_of(s, state)?;
    Some((tid, state.find_project_of(tid)?))
}

impl App {
    /// Execute one request from `noriba-cli` and wait for its answer. The
    /// Phase A pump uses `dispatch_ipc_request` instead so a network job never
    /// blocks the UI thread; this blocking form serves tests and other
    /// synchronous callers. Never switches the active terminal; a document
    /// opened in the background is marked unseen by `ViewerState::open`.
    pub fn handle_ipc_request(&mut self, req: IpcRequest) -> IpcResponse {
        match self.dispatch_ipc_request(req.clone(), Instant::now()) {
            IpcStep::Reply(resp) => resp,
            IpcStep::Parked(ticket) => {
                // Only a page message on this thread could answer it, so
                // this waits out the deadline (tests use `test_park_request`).
                let deadline = ticket.deadline;
                let (p, rx) = crate::viewer::ipc::PendingRequest::pair(req);
                self.viewer_page_requests.push((ticket, p));
                if let Ok(resp) =
                    rx.recv_timeout(deadline.saturating_duration_since(std::time::Instant::now()))
                {
                    return resp;
                }
                self.expire_page_requests_at(deadline);
                rx.try_recv()
                    .unwrap_or_else(|_| IpcResponse::err(NOT_RESPONDING))
            }
            IpcStep::Network(pid, job) => {
                let Some(host) = self.messaging.get(&pid) else {
                    return IpcResponse::err(self.no_host_reason(pid));
                };
                let (tx, rx) = std::sync::mpsc::channel();
                host.submit(
                    job,
                    Box::new(move |resp| {
                        let _ = tx.send(resp);
                    }),
                );
                rx.recv_timeout(crate::viewer::ipc::REPLY_TIMEOUT)
                    .unwrap_or_else(|_| IpcResponse::err(NOT_RESPONDING))
            }
        }
    }

    /// The terminals joined to project `pid`'s own host (UUID, role), copied for a network job: the worker never
    /// reads UI state, and another project's terminals are never in it.
    fn same_noriba_table(&self, pid: ProjectId) -> Vec<([u8; 16], String)> {
        self.messaging
            .get(&pid)
            .map(|host| {
                host.joined()
                    .map(|(tid, info)| (*tid.into_uuid().as_bytes(), info.role.clone()))
                    .collect()
            })
            .unwrap_or_default()
    }

    /// Classify one request: answered now, or handed to the messaging worker.
    pub(crate) fn dispatch_ipc_request(
        &mut self,
        req: IpcRequest,
        accepted_at: Instant,
    ) -> IpcStep {
        match req {
            IpcRequest::MsgList {
                terminal,
                role_filter,
            } => {
                let Some((_, pid)) = tid_and_project_of(&terminal, &self.state) else {
                    return IpcStep::Reply(IpcResponse::err("unknown terminal"));
                };
                if let Err(reason) = self.ensure_messaging_host(pid) {
                    return IpcStep::Reply(IpcResponse::err(reason));
                }
                // The same-noriba rows are the terminals joined to this sender's own project host (another
                // project of this process never appears), copied here because the worker never reads UI state.
                let same_noriba = self.same_noriba_table(pid);
                IpcStep::Network(
                    pid,
                    NetJob::List {
                        role_filter,
                        same_noriba,
                    },
                )
            }
            IpcRequest::MsgSend {
                terminal,
                target_id,
                target_role,
                message,
                no_enter,
                all,
                wait_secs,
            } => {
                let Some((tid, pid)) = tid_and_project_of(&terminal, &self.state) else {
                    return IpcStep::Reply(IpcResponse::err("unknown terminal"));
                };
                if let Err(reason) = self.ensure_messaging_host(pid) {
                    return IpcStep::Reply(IpcResponse::err(reason));
                }
                // v0.5.7: the payload names the role this terminal joined
                // with (none if it only sends), resolved here because the
                // worker has no join table.
                let sender_role = self
                    .messaging
                    .get(&pid)
                    .and_then(|host| host.get_info(tid))
                    .map(|info| info.role.clone());
                let same_noriba = self.same_noriba_table(pid);
                // A full UUID of a terminal of this same project host is delivered here and now (spec 5.3): the
                // UI thread only checks the job's age and queues the message, it never waits on the worker (a
                // remote send in progress) nor advances a PTY delivery. It wins over a directory row with the
                // same UUID, and an id decides alone (a role beside it is ignored, as `select` does).
                if !all
                    && let Some(target) = target_id
                        .as_deref()
                        .and_then(|id| full_uuid_match(id, &same_noriba))
                {
                    let sender = Sender {
                        host: &crate::messaging::gethostname(),
                        term: Some(terminal.as_str()),
                        role: sender_role.as_deref(),
                    };
                    let payload = local_payload(target, None, sender, &message, no_enter);
                    return IpcStep::Reply(self.deliver_same_noriba_now(pid, payload, accepted_at));
                }
                IpcStep::Network(
                    pid,
                    NetJob::Send {
                        sender_term: Some(terminal),
                        sender_role,
                        target_id,
                        target_role,
                        message,
                        no_enter,
                        all,
                        wait_secs,
                        same_noriba,
                        accepted_at,
                    },
                )
            }
            IpcRequest::TerminalOpen { .. } | IpcRequest::TerminalClose { .. } => {
                IpcStep::Reply(self.answer_terminal_request(req))
            }
            IpcRequest::ListSet { .. } | IpcRequest::ListClear { .. } => {
                IpcStep::Reply(self.answer_list_request(req))
            }
            IpcRequest::TerminalPeek {
                terminal,
                target_id,
                lines,
            } => IpcStep::Reply(self.answer_terminal_peek(&terminal, &target_id, lines)),
            IpcRequest::PinAdd { terminal, text } => {
                IpcStep::Reply(self.answer_pin_add(&terminal, &text))
            }
            IpcRequest::Goto { .. }
            | IpcRequest::Find { .. }
            | IpcRequest::FindStep { .. }
            | IpcRequest::Outline { .. }
            | IpcRequest::ViewStatus { .. } => self.answer_view_request(req),
            IpcRequest::OpenUrl { terminal, url } => {
                IpcStep::Reply(self.answer_browser_ipc(&terminal, &url))
            }
            other => IpcStep::Reply(self.answer_ipc_request(other)),
        }
    }

    /// The answer of a full-UUID send to a terminal of project `pid`'s own host: queued into the host's bounded
    /// incoming queue if the job has not expired and the message fits one frame; a full queue is `NotSent`.
    fn deliver_same_noriba_now(
        &self,
        pid: ProjectId,
        payload: MessagePayload,
        accepted_at: Instant,
    ) -> IpcResponse {
        if job_expired(accepted_at) {
            return IpcResponse::err(SendFailure::NotDelivered { paused_until: None }.to_string());
        }
        // The size rule of a remote send: the serialized payload must fit one frame.
        if !payload_fits(&payload) {
            return IpcResponse::err(
                SendFailure::TooLarge(noriba_messaging::frame::MAX_MESSAGE_FRAME).to_string(),
            );
        }
        match self.messaging.get(&pid) {
            Some(host) if host.enqueue_local(payload.into()) => IpcResponse::ok_with_data(
                SendReport {
                    written: 1,
                    uncertain: 0,
                    uncertain_hosts: Vec::new(),
                }
                .text(),
            ),
            Some(_) => {
                IpcResponse::err(SendFailure::NotDelivered { paused_until: None }.to_string())
            }
            None => IpcResponse::err(self.no_host_reason(pid)),
        }
    }

    /// Hand one classified request on: answer it, give it to its project's
    /// messaging worker, or park it for the viewer page.
    pub(crate) fn settle_ipc_step(&mut self, step: IpcStep, p: crate::viewer::ipc::PendingRequest) {
        match step {
            IpcStep::Reply(resp) => p.reply(resp),
            IpcStep::Network(pid, job) => match self.messaging.get(&pid) {
                // The worker answers the CLI from its own thread; the UI
                // thread never waits on discovery or a TCP connect.
                Some(host) => host.submit(job, Box::new(move |resp| p.reply(resp))),
                None => {
                    let reason = self.no_host_reason(pid);
                    p.reply(IpcResponse::err(reason))
                }
            },
            IpcStep::Parked(ticket) => self.viewer_page_requests.push((ticket, p)),
        }
    }

    /// The `msg` requests answered on the UI thread: join, leave, status.
    pub(super) fn answer_messaging_request(&mut self, req: IpcRequest) -> IpcResponse {
        match req {
            IpcRequest::MsgJoin {
                terminal,
                role,
                desc,
                auto_enter,
                raw,
                share_screen,
            } => {
                if let Err(e) = validate_role(&role) {
                    return IpcResponse::err(format!("invalid role: {e}"));
                }
                let Some((tid, pid)) = tid_and_project_of(&terminal, &self.state) else {
                    return IpcResponse::err("unknown terminal");
                };
                if let Err(reason) = self.ensure_messaging_host(pid) {
                    return IpcResponse::err(reason);
                }
                let Some(messaging) = self.messaging.get_mut(&pid) else {
                    return IpcResponse::err(no_host_reason_of(&self.state, pid));
                };
                match messaging.join(tid, &role, desc.as_deref(), auto_enter, raw, share_screen) {
                    Ok(()) => {
                        if let Some(t) = self.state.find_terminal_mut(tid) {
                            t.messaging = Some(noriba_config::workspace::PersistedMessagingJoin {
                                role: role.clone(),
                                desc: desc.clone(),
                                auto_enter,
                                raw,
                                share_screen,
                            });
                        }
                        self.mark_dirty();
                        self.invalidate();
                        IpcResponse::ok()
                    }
                    Err(e) => IpcResponse::err(format!("failed to join messaging: {e}")),
                }
            }
            IpcRequest::MsgLeave { terminal } => {
                let Some((tid, pid)) = tid_and_project_of(&terminal, &self.state) else {
                    return IpcResponse::err("unknown terminal");
                };
                self.mirror_terminal_left(tid);
                if let Some(t) = self.state.find_terminal_mut(tid) {
                    t.messaging = None;
                }
                // A delivery not yet pasted must not land after the leave; the Enter of a
                // paste already written still follows it (#288).
                if let Some(q) = self.deliveries.get_mut(&tid) {
                    q.drop_source(DeliverySource::Message);
                    q.drop_source(DeliverySource::RemoteReply);
                }
                // Leaving needs no host: a project whose passcode is missing, weak or unreadable has none, and
                // its terminal's saved join must still be cleared and saved (#357).
                if let Some(messaging) = self.messaging.get_mut(&pid) {
                    let _ = messaging.leave(tid);
                }
                self.mark_dirty();
                self.invalidate();
                IpcResponse::ok()
            }
            IpcRequest::MsgStatus { terminal } => {
                let Some((tid, pid)) = tid_and_project_of(&terminal, &self.state) else {
                    return IpcResponse::err("unknown terminal");
                };
                if let Err(reason) = self.ensure_messaging_host(pid) {
                    return IpcResponse::err(reason);
                }
                let Some(messaging) = self.messaging.get(&pid) else {
                    return IpcResponse::err(self.no_host_reason(pid));
                };
                // The host-wide diagnostics (dropped incoming messages, epoch discards, route refusals) follow
                // the terminal's own lines, each only when it has something to say.
                let diagnostics: String =
                    diagnostic_lines(&messaging.guard().status(), messaging.incoming_dropped())
                        .iter()
                        .map(|line| format!("\n{line}"))
                        .collect();
                if let Some(info) = messaging.get_info(tid) {
                    let mut data = format!(
                        "Joined: true\nRole: {}\nAuto-Enter: {}\nSender-Header: {}",
                        info.role,
                        if info.auto_enter { "ON" } else { "OFF" },
                        if info.raw { "OFF" } else { "ON" }
                    );
                    data.push_str(&format!(
                        "
Screen: {}
Viewers: {}",
                        if info.share_screen { "shared" } else { "off" },
                        messaging.viewers()
                    ));
                    if let Some(d) = &info.desc {
                        data.push_str(&format!("\nDescription: {}", d));
                    }
                    data.push_str(&diagnostics);
                    IpcResponse::ok_with_data(data)
                } else {
                    IpcResponse::ok_with_data(format!("Joined: false\nRole: none{diagnostics}"))
                }
            }
            IpcRequest::MsgList { .. } | IpcRequest::MsgSend { .. } => {
                unreachable!("network requests are classified by dispatch_ipc_request")
            }
            IpcRequest::Open { .. } | IpcRequest::Close { .. } => {
                unreachable!("viewer requests are answered by answer_ipc_request")
            }
            IpcRequest::TerminalOpen { .. } | IpcRequest::TerminalClose { .. } => {
                unreachable!("terminal requests are answered by answer_terminal_request")
            }
            IpcRequest::ListSet { .. } | IpcRequest::ListClear { .. } => {
                unreachable!("list requests are answered by answer_list_request")
            }
            IpcRequest::PinAdd { .. } => unreachable!("pin add is answered by answer_pin_add"),
            IpcRequest::TerminalPeek { .. } => {
                unreachable!("terminal peek is answered by answer_terminal_peek")
            }
            IpcRequest::OpenUrl { .. } => {
                unreachable!("web page requests are answered by dispatch_ipc_request")
            }
            IpcRequest::Goto { .. }
            | IpcRequest::Find { .. }
            | IpcRequest::FindStep { .. }
            | IpcRequest::Outline { .. }
            | IpcRequest::ViewStatus { .. } => {
                unreachable!("view navigation is classified by dispatch_ipc_request")
            }
        }
    }

    /// The reply for a project that has no host because of its passcode.
    pub(crate) fn no_host_reason(&self, pid: ProjectId) -> &'static str {
        no_host_reason_of(&self.state, pid)
    }

    /// v0.5.4: every project host, keyed by project.
    pub fn messaging_hosts(&self) -> &std::collections::HashMap<ProjectId, MessagingHost> {
        &self.messaging
    }

    /// Make the host of project `pid` match the project: none without a
    /// passcode, a fresh one after a rename or passcode change (a new credential
    /// epoch: the old host leaves service first, and the joins come back from the
    /// persisted join state). `Err` says why no host is usable right now, in the
    /// words `noriba-cli` shows: a missing passcode is the user's to fix in
    /// the project modal (`NO_PASSCODE`; a loading or unreadable passcode of the
    /// OS credential store answers `MSG_PASSCODE_LOADING` /
    /// `MSG_PASSCODE_UNREADABLE` instead, see `no_host_reason_of`), a daemon /
    /// listener that cannot start is not, and
    /// `STARTING` means the host is being built off the UI thread (#74) so the
    /// caller should retry. Phase A calls this for every project with a
    /// passcode, so hosts exist from boot; a host of an ended epoch does no work
    /// while its successor is built (spec 5.7). A project whose name collides with another's answers
    /// `NAME_COLLISION` (or `POLICY_CLI_ERROR` for a stored passcode that fails the policy) and ends its epoch like a
    /// cleared passcode (#357).
    pub(crate) fn ensure_messaging_host(&mut self, pid: ProjectId) -> Result<(), String> {
        let colliding = self.state.colliding_project_ids();
        self.ensure_messaging_host_in(pid, &colliding)
    }

    /// [`Self::ensure_messaging_host`] with the colliding projects of this Phase A already computed, so a loop over
    /// every project normalizes the names once (`AppState::colliding_project_ids`).
    pub(crate) fn ensure_messaging_host_in(
        &mut self,
        pid: ProjectId,
        colliding: &HashSet<ProjectId>,
    ) -> Result<(), String> {
        let project = self.state.projects.iter().find(|p| p.id == pid).map(|p| {
            (
                p.name.clone(),
                p.passcode
                    .as_set()
                    .map(|s| Zeroizing::new(s.to_string()))
                    .filter(|s| !s.trim().is_empty()),
            )
        });
        let project_gone = project.is_none();
        // A stored passcode that fails the policy is kept (never discarded) but not used: the project runs no
        // messaging, its saved joins wait, and its epoch ends the way a cleared passcode's does (#357, spec 5.8).
        let weak_passcode = project.as_ref().is_some_and(|(name, passcode)| {
            passcode
                .as_ref()
                .is_some_and(|p| passcode_fails_policy(p, name))
        });
        // A project whose name collides with another's has no messaging, whatever its passcode: its epoch ends the
        // way a cleared passcode's does, and renaming it makes the next one (#357, spec 5.8).
        let project = project.filter(|_| !colliding.contains(&pid) && !weak_passcode);
        let Some((project_name, Some(passcode))) = project else {
            // A deleted project says goodbye before its epoch ends; a cleared passcode ends the epoch first, because
            // its peers may no longer hold the passcode.
            self.end_messaging_epoch(pid, project_gone);
            if project_gone {
                // The project's guard, admission and directory go with it.
                self.messaging_nets.remove(&pid);
            }
            return Err(if colliding.contains(&pid) {
                NAME_COLLISION
            } else {
                passcode_reason_of(&self.state, pid)
            }
            .into());
        };
        // The epoch is the pair of the name and the passcode: when the running settings switch to another pair, the
        // old epoch is over before anything of the next one exists (spec 5.7).
        self.begin_messaging_epoch(pid, &project_name, &passcode);
        if self.messaging.contains_key(&pid) {
            return Ok(());
        }
        if self.messaging_starting.contains_key(&pid) {
            return Err(STARTING.into());
        }
        if let Some(reason) = self.messaging_failed.get(&pid) {
            return Err(reason.clone());
        }

        let wake = self
            .wake_fn
            .clone()
            .unwrap_or_else(|| self.window().make_wake_fn());
        if let Some(reason) = &self.messaging_test_failure {
            let reason = format!("messaging could not start: {reason}");
            tracing::warn!("{reason}");
            self.drop_messaging_host(pid, false);
            return Err(reason);
        }
        // The project's state is made with its first host and kept across rebuilds; the registry is the new
        // host's own (a credential epoch has one).
        let hub = self.named_hub.clone();
        let parts = self
            .messaging_nets
            .entry(pid)
            .or_insert_with(|| crate::messaging::ProjectNet::new().with_named(hub))
            .host_parts();
        self.note_epoch_step(pid, EpochStep::NewHostStarting);
        if !self.messaging_sync_start {
            let builder =
                spawn_host_builder(project_name, passcode, wake, self.messaging_mdns, parts);
            self.messaging_starting.insert(pid, builder);
            return Err(STARTING.into());
        }
        match build_host(&project_name, passcode, wake, self.messaging_mdns, parts) {
            Ok(host) => {
                self.install_messaging_host(pid, host);
                Ok(())
            }
            Err(e) => {
                tracing::warn!("failed to initialize messaging host: {e}");
                self.drop_messaging_host(pid, false);
                Err(format!("messaging could not start: {e}"))
            }
        }
    }

    /// Take `pid`'s host out of service; the remote terminals its watcher
    /// found go with it (#87). With `farewell` the host's subscribers hear the empty list before their connections
    /// end: the epoch is then cut over by the dropped host's own cleanup, after the farewell is flushed (a write after
    /// a cutover is refused). Without it the epoch ends now, and nothing more is written under its credential.
    fn drop_messaging_host(&mut self, pid: ProjectId, farewell: bool) {
        if let Some(host) = self.messaging.remove(&pid) {
            if !farewell {
                // The host's credential epoch is over: its live connections are shut down now, not when the
                // host's threads notice.
                host.registry().cutover();
            }
            self.forget_remote_project(pid);
        }
    }

    /// Put `host` in service for `pid`. A host that replaces another one still
    /// in service (not the epoch path, which takes the old one out first) keeps
    /// its joins; otherwise the joins come back from the persisted join state.
    /// The old one unregisters its instances when it drops, before the new
    /// registrations go out.
    fn install_messaging_host(&mut self, pid: ProjectId, mut host: MessagingHost) {
        // A host built in an epoch that has ended since is not wanted (spec 5.7: a result of the old epoch is ignored).
        if host.guard().is_stale() {
            tracing::debug!("messaging: a host of an ended credential epoch was discarded");
            return;
        }
        if let Some(old) = self.messaging.remove(&pid) {
            let joins: Vec<_> = old.joined().map(|(t, i)| (t, i.clone())).collect();
            // The replaced host's transports end with its epoch; the guard (budgets, backoff, notice counts)
            // stays with the project (a changed name or passcode ended its epoch before this host was built).
            old.registry().cutover();
            drop(old);
            self.forget_remote_project(pid);
            for (tid, info) in joins {
                if let Err(e) = host.join(
                    tid,
                    &info.role,
                    info.desc.as_deref(),
                    info.auto_enter,
                    info.raw,
                    info.share_screen,
                ) {
                    tracing::warn!("failed to re-join a terminal after a project change: {e}");
                }
            }
        } else if let Some(proj) = self.state.projects.iter().find(|p| p.id == pid) {
            let joins: Vec<_> = proj
                .terminals
                .iter()
                .filter_map(|t| t.messaging.as_ref().map(|m| (t.id, m.clone())))
                .collect();
            for (tid, info) in joins {
                if let Err(e) = host.join(
                    tid,
                    &info.role,
                    info.desc.as_deref(),
                    info.auto_enter,
                    info.raw,
                    info.share_screen,
                ) {
                    tracing::warn!("failed to re-join a terminal from saved state: {e}");
                }
            }
        }
        // The guard's tickets belong to the installed host: its instance becomes the owner (a host that was built and
        // discarded never did), and the new publisher has been given no list yet.
        host.adopt_instance();
        for (tid, _) in host.joined() {
            self.mirror_forget_published(tid);
        }
        self.messaging.insert(pid, host);
    }

    /// Phase A: keep the hosts in step with the project list. Every project
    /// with a passcode gets a host from boot (built on a worker thread); a
    /// deleted project or a cleared passcode drops its host; a rename or a new
    /// passcode is a new credential epoch whose host is built after the old one
    /// left service (the joins come back from the persisted join state).
    /// Test entry point of [`Self::sync_messaging_hosts_in`], which Phase A calls.
    #[cfg(test)]
    pub(crate) fn sync_messaging_hosts(&mut self) {
        let colliding = self.state.colliding_project_ids();
        self.sync_messaging_hosts_in(&colliding);
    }

    /// Phase A: keep the hosts in step with the project list. Every project
    /// with a passcode gets a host from boot (built on a worker thread); a
    /// deleted project or a cleared passcode drops its host; a rename or a new
    /// passcode is a new credential epoch whose host is built after the old one
    /// left service (the joins come back from the persisted join state). The colliding
    /// projects are computed once by the caller (#357): they get no host.
    pub(crate) fn sync_messaging_hosts_in(&mut self, colliding: &HashSet<ProjectId>) {
        let pids: Vec<ProjectId> = self.state.projects.iter().map(|p| p.id).collect();
        let stale: Vec<ProjectId> = self
            .messaging
            .keys()
            .chain(self.messaging_starting.keys())
            .chain(self.messaging_failed.keys())
            .chain(self.messaging_nets.keys())
            .filter(|pid| !pids.contains(pid))
            .copied()
            .collect();
        for pid in pids.into_iter().chain(stale) {
            // The reason is logged inside; the next `noriba-cli msg` request
            // reports it to its caller.
            let _ = self.ensure_messaging_host_in(pid, colliding);
        }
        let ready: Vec<_> = self
            .messaging_starting
            .iter()
            .filter_map(|(pid, b)| b.try_take().map(|r| (*pid, r)))
            .collect();
        for (pid, result) in ready {
            self.messaging_starting.remove(&pid);
            match result {
                Ok(host) => self.install_messaging_host(pid, host),
                Err(e) => {
                    tracing::warn!("failed to initialize messaging host: {e}");
                    self.drop_messaging_host(pid, false);
                    self.messaging_failed
                        .insert(pid, format!("messaging could not start: {e}"));
                }
            }
        }
    }

    /// Phase A: drain incoming network messages and inject into matching terminals.
    pub(crate) fn sync_messaging_incoming(&mut self) {
        // The sender resolves roles and id prefixes (`select_destinations`); the
        // receiver trusts only the exact id of one of its own joined
        // terminals, so a message never lands in two terminals. A role in
        // the payload is the role the sender asked for: the advertised role
        // is unauthenticated (anyone with the project tag, computable from the project name alone, can publish a
        // record naming our id under any role), so it must be the role this
        // terminal really joined with.
        let mut deliveries: Vec<(TerminalId, bool, bool, IncomingMessage)> = Vec::new();
        for host in self.messaging.values() {
            let live = host.guard().live_epoch();
            for msg in host.drain_incoming() {
                // Stamped under an epoch that has ended since: applied to nothing, and counted (spec 5.7).
                if msg.epoch != live {
                    host.guard().add_epoch_discards(1);
                    continue;
                }
                let Some(target) = msg.target_id.as_deref() else {
                    continue;
                };
                let hit = host
                    .joined()
                    .find(|(tid, _)| tid.into_uuid().to_string().eq_ignore_ascii_case(target));
                if let Some((tid, info)) = hit {
                    let role_ok = msg
                        .target_role
                        .as_deref()
                        .is_none_or(|role| info.role.eq_ignore_ascii_case(role));
                    if !role_ok {
                        tracing::warn!(
                            "messaging: dropped a message for {tid:?} addressed to role {:?} (joined as {:?})",
                            msg.target_role,
                            info.role
                        );
                        continue;
                    }
                    deliveries.push((tid, info.auto_enter, info.raw, msg));
                }
            }
        }

        for (tid, auto_enter, raw, msg) in deliveries {
            // ExecuteEnter = receiver.auto_enter && !message.no_enter, and the
            // Enter goes after the paste bracket, as its own write
            // `enter_delay` later (the delivery queue; Codex takes an Enter
            // in the paste's write as a newline, #288): a multi-line message
            // is one paste, never a sequence of commands.
            let execute = auto_enter && !msg.no_enter;
            // v0.5.7: the sender header comes first so the receiving agent
            // knows who is talking and where to answer; a `--raw` join (a
            // plain shell running the delivered commands) gets the text
            // alone. Either way the result is typed, never interpreted: no
            // escape sequences, and no raw newline either unless execution
            // was allowed anyway.
            let text = if raw {
                msg.content
            } else {
                let header = crate::messaging::format_sender_header(
                    &msg.sender_host,
                    msg.sender_term.as_deref(),
                    msg.sender_role.as_deref(),
                );
                format!("{header}\n{}", msg.content)
            };
            let content = crate::messaging::sanitize_content(&text);
            let delivery = Delivery {
                text: content,
                enter: execute,
                allow_newlines: execute,
                source: DeliverySource::Message,
            };
            if self.enqueue_delivery(tid, delivery) == Enqueued::Queued {
                self.mark_dirty();
                self.invalidate();
            }
        }
        // A caller that runs only this function still gets due Enters.
        self.sync_deliveries(Instant::now());
    }
}
