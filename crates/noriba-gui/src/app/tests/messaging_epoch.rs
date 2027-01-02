//! #357 Task 26: a project's credential epoch on the App (spec 5.7 "資格の世代"). The epoch is the pair of the
//! project's name and passcode; when the running settings switch to another pair the old host stops, its registry
//! is cut over and the guard advances before the new host exists, the undelivered messages and replies of the old
//! epoch are dropped and counted, and nothing of an older epoch is applied afterwards.

use std::cell::RefCell;
use std::rc::Rc;
use std::time::{Duration, Instant};

use noriba_messaging::mirror::InputAction;
use noriba_viewer::protocol::{IpcRequest, IpcResponse};
use std::net::{TcpListener, TcpStream};
use zeroize::Zeroizing;

use crate::app::App;
use crate::app::delivery_queue::{Delivery, DeliverySource};
use crate::app::messaging_epoch::EpochStep;
use crate::messaging::IncomingMessage;
use crate::messaging::registry::Registry;
use crate::messaging::remote_input::IncomingInput;
use crate::passcode_store::{StoreError, StoreOutcome};
use crate::state::ids::{ProjectId, TerminalId};
use crate::state::project::ProjectPasscode;

const FIRST: &str = "first-pass-0123";
const SECOND: &str = "second-pass-4567";

struct F {
    app: App,
    pid: ProjectId,
    tid: TerminalId,
}

/// A non-default project (a default one cannot be renamed) with a passcode, one joined terminal and its host built.
fn fixture() -> F {
    let mut app = App::new_test_app().unwrap();
    let pid = app.state_mut().add_project("Gamma".into());
    set_passcode(&mut app, pid, Some(FIRST));
    app.state_mut().set_active_project(pid);
    let tid = app.test_seed_active_terminal();
    let resp = app.handle_ipc_request(IpcRequest::MsgJoin {
        terminal: tid.into_uuid().to_string(),
        role: "dev".into(),
        desc: None,
        auto_enter: false,
        raw: true,
        share_screen: true,
    });
    assert!(resp.ok, "{resp:?}");
    F { app, pid, tid }
}

/// The value of the `Epoch-Discards:` line of a `msg status` text (a whole number, so `1` never matches `10`).
fn discards(text: &str) -> u64 {
    text.lines()
        .find_map(|l| l.strip_prefix("Epoch-Discards: "))
        .expect("an Epoch-Discards line")
        .trim()
        .parse()
        .expect("a number")
}

fn set_passcode(app: &mut App, pid: ProjectId, passcode: Option<&str>) {
    let p = app
        .state_mut()
        .projects
        .iter_mut()
        .find(|p| p.id == pid)
        .expect("project");
    p.passcode = passcode.map_or(ProjectPasscode::None, ProjectPasscode::set_in_store);
}

impl F {
    fn live_epoch(&self) -> u64 {
        self.app.messaging_nets[&self.pid].guard.live_epoch()
    }

    fn host_epoch(&self) -> u64 {
        self.app.messaging_hosts()[&self.pid].guard().epoch()
    }

    /// What a dialog save of `passcode` does: the project shows it at once and the store job is not waited for.
    fn save(&mut self, passcode: Option<&str>) {
        self.app
            .save_passcode(self.pid, passcode.map(str::to_string));
    }

    fn rename(&mut self, name: &str) {
        self.app
            .state_mut()
            .rename_project(self.pid, name.into())
            .unwrap();
    }

    fn sync(&mut self) {
        self.app.sync_messaging_hosts();
    }

    fn status(&mut self) -> String {
        self.app
            .handle_ipc_request(IpcRequest::MsgStatus {
                terminal: self.tid.into_uuid().to_string(),
            })
            .data
            .unwrap_or_default()
    }
}

/// A live transport registered with `registry`, as a peer thread of the host would have.
fn register_probe(
    registry: &Registry,
) -> (TcpStream, crate::messaging::registry::RegistrationGuard) {
    let l = TcpListener::bind("127.0.0.1:0").unwrap();
    let stream = TcpStream::connect(l.local_addr().unwrap()).unwrap();
    let registration = registry.register(&stream).expect("registered");
    (stream, registration)
}

/// One step of a cutover as the observer saw the world at that very moment.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Seen {
    step: EpochStep,
    /// Whether a transport registered with the old epoch's registry was still live.
    old_transport_live: bool,
    /// The project's live epoch.
    live_epoch: u64,
}

/// A live transport in the old registry and the log of every cutover step from now on.
struct Watch {
    log: Rc<RefCell<Vec<Seen>>>,
    _stream: TcpStream,
    _registration: crate::messaging::registry::RegistrationGuard,
}

impl Watch {
    fn on(f: &mut F) -> Self {
        let registry = f.app.messaging_hosts()[&f.pid].registry().clone();
        let (stream, registration) = register_probe(&registry);
        let mark = registration.mark();
        let guard = f.app.messaging_nets[&f.pid].guard.clone();
        let log = Rc::new(RefCell::new(Vec::new()));
        let sink = log.clone();
        f.app.test_watch_epoch_steps(move |_, step| {
            sink.borrow_mut().push(Seen {
                step,
                old_transport_live: registry.current(mark),
                live_epoch: guard.live_epoch(),
            });
        });
        Self {
            log,
            _stream: stream,
            _registration: registration,
        }
    }

    fn seen(&self) -> Vec<Seen> {
        self.log.borrow().clone()
    }

    fn steps(&self) -> Vec<EpochStep> {
        self.seen().iter().map(|s| s.step).collect()
    }
}

// ---- what moves the epoch ----

#[test]
fn a_dialog_save_of_a_new_passcode_advances_the_epoch_once_without_waiting_for_the_store() {
    let mut f = fixture();
    let before = f.live_epoch();
    let old_instance = f.app.messaging_hosts()[&f.pid].instance();
    // The store worker's answer is never applied here: the running settings switch at the save.
    f.save(Some(SECOND));
    f.sync();
    assert_eq!(f.live_epoch(), before + 1);
    assert_eq!(
        f.host_epoch(),
        before + 1,
        "the new host works in the new epoch"
    );
    assert_ne!(f.app.messaging_hosts()[&f.pid].instance(), old_instance);
    f.sync();
    f.sync();
    assert_eq!(
        f.live_epoch(),
        before + 1,
        "the same pair is the same epoch"
    );
}

#[test]
fn a_changed_passcode_clears_the_recorded_link_outcomes_but_the_same_pair_keeps_them() {
    use crate::messaging::link_outcomes::OutcomeKind;
    let mut f = fixture();
    let outcomes = f.app.messaging_nets[&f.pid].outcomes.clone();
    let addr = std::net::SocketAddrV4::new(std::net::Ipv4Addr::new(10, 0, 0, 7), 41100);
    outcomes.record(
        f.app.messaging_nets[&f.pid].guard.epoch(),
        addr,
        OutcomeKind::BadTag,
        Instant::now(),
    );
    f.sync();
    assert_eq!(
        outcomes.snapshot().len(),
        1,
        "the same pair is the same epoch"
    );
    f.save(Some(SECOND));
    f.sync();
    assert!(
        outcomes.snapshot().is_empty(),
        "an old BadTag means nothing under a new passcode"
    );
}

#[test]
fn a_dial_of_the_old_epoch_cannot_write_an_outcome_after_the_switch() {
    use crate::messaging::link_outcomes::OutcomeKind;
    let mut f = fixture();
    let net = f.app.messaging_nets[&f.pid].clone();
    let old = net.guard.live_epoch();
    let addr = std::net::SocketAddrV4::new(std::net::Ipv4Addr::new(10, 0, 0, 7), 41100);
    let outcomes = net.outcomes.clone();
    // A late thread of the old host writes right after the guard advanced.
    f.app.test_watch_epoch_steps(move |_, step| {
        if step == EpochStep::GuardAdvanced {
            outcomes.record(old, addr, OutcomeKind::BadTag, Instant::now());
        }
    });
    f.save(Some(SECOND));
    f.sync();
    assert!(
        net.outcomes.snapshot().is_empty(),
        "an old-epoch BadTag must not outlive the switch"
    );
}

#[test]
fn a_rename_advances_the_epoch_and_a_second_rename_a_second_time() {
    let mut f = fixture();
    let before = f.live_epoch();
    f.rename("Gamma2");
    f.sync();
    assert_eq!(f.live_epoch(), before + 1);
    f.rename("Gamma3");
    f.sync();
    assert_eq!(f.live_epoch(), before + 2);
    assert_eq!(f.app.messaging_hosts()[&f.pid].project_name(), "Gamma3");
}

#[test]
fn the_store_finishing_the_save_changes_nothing_in_the_epoch() {
    let mut f = fixture();
    f.save(Some(SECOND));
    f.sync();
    let epoch = f.live_epoch();
    let seq = f.app.passcode_seq[&f.pid];
    f.app.test_apply_store_outcome(StoreOutcome::Saved {
        id: f.pid.into_uuid(),
        seq,
        result: Ok(()),
    });
    f.sync();
    assert_eq!(f.live_epoch(), epoch);
}

#[test]
fn a_failed_store_save_tells_the_user_the_old_passcode_may_come_back_after_a_restart() {
    assert!(
        crate::app::passcodes::SAVE_FAILED_BODY
            .contains("previous passcode may come back after a restart"),
        "{}",
        crate::app::passcodes::SAVE_FAILED_BODY
    );
    let mut f = fixture();
    f.save(Some(SECOND));
    f.sync();
    let seq = f.app.passcode_seq[&f.pid];
    f.app.test_apply_store_outcome(StoreOutcome::Saved {
        id: f.pid.into_uuid(),
        seq,
        result: Err(StoreError::Missing),
    });
    // The new passcode keeps serving until quit.
    f.sync();
    assert_eq!(f.app.messaging_hosts()[&f.pid].passcode(), SECOND);
}

#[test]
fn clearing_the_passcode_ends_the_epoch_and_the_next_one_starts_without_a_second_advance() {
    let mut f = fixture();
    let before = f.live_epoch();
    f.save(None);
    f.sync();
    assert_eq!(f.live_epoch(), before + 1, "the epoch ended");
    assert!(!f.app.messaging_hosts().contains_key(&f.pid));
    assert!(f.app.messaging_nets.contains_key(&f.pid), "the guard stays");
    f.save(Some(SECOND));
    f.sync();
    assert_eq!(f.live_epoch(), before + 1, "a start is not a second end");
    assert_eq!(f.host_epoch(), before + 1);
}

#[test]
fn deleting_the_project_ends_the_epoch_and_drops_the_guard() {
    let mut f = fixture();
    let guard = f.app.messaging_nets[&f.pid].guard.clone();
    let before = guard.live_epoch();
    f.app.state_mut().delete_project_cascade(f.pid);
    f.sync();
    assert!(!f.app.messaging_hosts().contains_key(&f.pid));
    assert!(!f.app.messaging_nets.contains_key(&f.pid));
    assert!(f.app.messaging_epochs.creds.is_empty());
    assert_eq!(guard.live_epoch(), before + 1, "its epoch ended with it");
}

// ---- the order of a cutover ----

#[test]
fn the_old_host_stops_and_its_registry_is_cut_over_before_the_new_host_starts() {
    let mut f = fixture();
    let before = f.live_epoch();
    let old_registry = f.app.messaging_hosts()[&f.pid].registry().clone();
    let watch = Watch::on(&mut f);
    f.save(Some(SECOND));
    f.sync();
    let seen = watch.seen();
    assert_eq!(
        watch.steps(),
        vec![
            EpochStep::OldHostTakenOut,
            EpochStep::OldRegistryCutOver { farewell: false },
            EpochStep::GuardAdvanced,
            EpochStep::OldHostDropped,
            EpochStep::NewHostStarting,
        ]
    );
    // At the very moment each step ran: the old transports lived until the cutover, the guard moved after it, and
    // nothing of the new epoch existed before both were done.
    assert_eq!(
        seen.iter()
            .map(|s| s.old_transport_live)
            .collect::<Vec<_>>(),
        vec![true, false, false, false, false],
        "{seen:?}"
    );
    assert_eq!(
        seen.iter().map(|s| s.live_epoch).collect::<Vec<_>>(),
        vec![before, before, before + 1, before + 1, before + 1],
        "{seen:?}"
    );
    let host = &f.app.messaging_hosts()[&f.pid];
    assert!(!std::sync::Arc::ptr_eq(host.registry(), &old_registry));
}

/// Spec 5.7 line 333: the epoch is the pair of the passcode and the name, so a rename is a new epoch, though the
/// peers of the old epoch hold the same passcode. Line 336 says the old host does no work while the new one is
/// built, and a write after a cutover is refused (line 337): no farewell is sent before the cutover, the
/// cutover comes first, as for a passcode change.
#[test]
fn a_rename_only_rebuild_is_a_new_epoch_that_cuts_over_first_with_no_farewell() {
    let mut f = fixture();
    let watch = Watch::on(&mut f);
    f.rename("Gamma-renamed");
    f.sync();
    let seen = watch.seen();
    assert_eq!(
        seen[1].step,
        EpochStep::OldRegistryCutOver { farewell: false },
        "{seen:?}"
    );
    let last = seen.last().unwrap();
    assert_eq!(last.step, EpochStep::NewHostStarting, "{seen:?}");
    assert!(
        !last.old_transport_live,
        "the cutover came before the new host: {seen:?}"
    );
}

#[test]
fn a_deleted_project_says_goodbye_before_its_cutover_which_its_own_cleanup_does() {
    let mut f = fixture();
    let watch = Watch::on(&mut f);
    f.app.state_mut().delete_project_cascade(f.pid);
    f.sync();
    let seen = watch.steps();
    assert!(
        seen.contains(&EpochStep::OldRegistryCutOver { farewell: true }),
        "{seen:?}"
    );
    assert!(!seen.contains(&EpochStep::NewHostStarting), "{seen:?}");
}

/// The result of a builder of an epoch that ended is not installed. The 1.5 s pause lets that builder's key derivation
/// finish so its host waits in the channel; on a slower machine the builder is simply let go and the test still
/// holds, but then it passes without reaching the install path. The `is_stale()` check of `install_messaging_host`
/// alone is not pinned by this test (removing it needs the builder release removed too); the discard of the
/// builder and the stale handle are what the test proves.
#[test]
fn a_result_of_a_builder_of_an_ended_epoch_is_not_installed() {
    let mut f = fixture();
    f.app.test_set_messaging_async_start();
    f.save(Some(SECOND));
    f.sync(); // a builder starts for SECOND
    assert!(f.app.messaging_starting.contains_key(&f.pid));
    // Let that builder finish: its host waits in the channel, ready to be taken.
    std::thread::sleep(Duration::from_millis(1500));
    let third = "third-pass-89ab";
    f.save(Some(third));
    f.sync(); // the epoch of SECOND is over before its result was taken
    let deadline = Instant::now() + Duration::from_secs(15);
    while !f.app.messaging_hosts().contains_key(&f.pid) {
        assert!(
            Instant::now() < deadline,
            "the host of the last passcode never came"
        );
        f.sync();
        std::thread::sleep(Duration::from_millis(20));
    }
    let host = &f.app.messaging_hosts()[&f.pid];
    assert_eq!(
        host.passcode(),
        third,
        "the result of the ended epoch was not installed"
    );
    assert_eq!(host.guard().epoch(), f.live_epoch());
}

#[test]
fn a_double_rename_keeps_the_installed_hosts_tickets_only_for_its_own_epoch() {
    let mut f = fixture();
    f.app.test_set_messaging_async_start();
    let guard = f.app.messaging_nets[&f.pid].guard.clone();
    f.rename("Gamma-b");
    f.sync();
    f.rename("Gamma-c");
    f.sync();
    let deadline = Instant::now() + Duration::from_secs(15);
    while !f.app.messaging_hosts().contains_key(&f.pid) {
        assert!(
            Instant::now() < deadline,
            "the host of the last name never came"
        );
        f.sync();
        std::thread::sleep(Duration::from_millis(20));
    }
    let live = guard.live_epoch();
    let ticket = |epoch: u64, id: u8| noriba_messaging::handshake::PendingTicket {
        id: [id; 16],
        secret: Zeroizing::new([2; 32]),
        peer: [7; 16],
        epoch,
    };
    guard.install_ticket(ticket(live - 1, 1));
    assert!(
        !guard.has_tickets(&[7; 16]),
        "a ticket of the first rename's epoch is refused"
    );
    guard.install_ticket(ticket(live, 2));
    assert!(
        guard.has_tickets(&[7; 16]),
        "the installed host's own epoch keeps its ticket"
    );
}

// ---- the undelivered work of the old epoch ----

fn delivery(source: DeliverySource) -> Delivery {
    Delivery {
        text: "payload".into(),
        enter: true,
        allow_newlines: false,
        source,
    }
}

#[test]
fn a_cutover_drops_undelivered_messages_and_replies_keeps_the_enter_of_a_pasted_one_and_counts_them()
 {
    let mut f = fixture();
    let q = f.app.deliveries.entry(f.tid).or_default();
    // One paste already written, whose Enter is still due.
    assert!(q.push(delivery(DeliverySource::Message)));
    let now = Instant::now();
    let crate::app::delivery_queue::Step::Paste(pasted) = q.step(now, true, true, None) else {
        panic!("the first delivery is pasted");
    };
    q.pasted(&pasted, now);
    assert!(q.push(delivery(DeliverySource::Message)));
    assert!(q.push(delivery(DeliverySource::RemoteReply)));
    f.save(Some(SECOND));
    f.sync();
    let q = &f.app.deliveries[&f.tid];
    assert_eq!(
        q.queued_len(),
        0,
        "nothing of the old epoch waits to be pasted"
    );
    assert!(
        !q.is_idle(),
        "the Enter of the paste already written is still pressed"
    );
    let text = f.status();
    assert_eq!(discards(&text), 2, "{text}");
}

#[test]
fn an_undrained_message_of_the_old_host_is_counted_when_its_epoch_ends() {
    let mut f = fixture();
    let host = &f.app.messaging_hosts()[&f.pid];
    assert!(host.enqueue_local(msg(&f)));
    f.save(Some(SECOND));
    f.sync();
    assert_eq!(discards(&f.status()), 1);
}

fn msg(f: &F) -> IncomingMessage {
    IncomingMessage {
        target_id: Some(f.tid.into_uuid().to_string()),
        target_role: None,
        content: "hello".into(),
        no_enter: true,
        sender_host: "H".into(),
        sender_term: None,
        sender_role: None,
        epoch: 0,
    }
}

#[test]
fn an_incoming_message_of_another_epoch_is_dropped_at_queue_insertion_and_at_phase_a() {
    let mut f = fixture();
    let live = f.live_epoch();
    // Insertion: a host whose epoch is over takes nothing in (its peer threads may still be finishing a frame).
    let old_host_guard = f.app.messaging_hosts()[&f.pid].guard().clone();
    f.save(Some(SECOND));
    f.sync();
    assert!(old_host_guard.is_stale());
    // Phase A: a message stamped with an older epoch that is still in the new host's queue is not delivered.
    let host = &f.app.messaging_hosts()[&f.pid];
    assert!(
        host.test_push_incoming_at(msg(&f), live),
        "queued under the old stamp"
    );
    f.app.sync_messaging_incoming();
    assert_eq!(discards(&f.status()), 1);
    // A current one is not counted (the check does not reject everything).
    let epoch = f.live_epoch();
    let host = &f.app.messaging_hosts()[&f.pid];
    assert!(host.test_push_incoming_at(msg(&f), epoch));
    f.app.sync_messaging_incoming();
    assert_eq!(discards(&f.status()), 1);
}

#[test]
fn an_input_of_another_epoch_is_not_applied_and_a_current_one_is() {
    let mut f = fixture();
    // A terminal with a fake PTY, so what the App writes into it can be read back.
    let (ftid, fake) = f.app.test_seed_fake_session();
    let resp = f.app.handle_ipc_request(IpcRequest::MsgJoin {
        terminal: ftid.into_uuid().to_string(),
        role: "dev".into(),
        desc: None,
        auto_enter: false,
        raw: true,
        share_screen: true,
    });
    assert!(resp.ok, "{resp:?}");
    let live = f.live_epoch();
    f.save(Some(SECOND));
    f.sync();
    let terminal = *ftid.into_uuid().as_bytes();
    let input = move |epoch: u64| IncomingInput {
        subscriber: 1,
        host: "viewer".into(),
        instance: [9; 16],
        seq: 1,
        terminal,
        action: InputAction::Text("reply".into()),
        epoch,
    };
    let written = || fake.lock().unwrap().outgoing().to_vec();
    let host = &f.app.messaging_hosts()[&f.pid];
    host.test_push_remote_input(input(live));
    f.app.sync_remote_input();
    f.app
        .sync_deliveries(Instant::now() + Duration::from_secs(1));
    assert!(written().is_empty(), "the stale input reached the terminal");
    assert_eq!(discards(&f.status()), 1);
    // A current one is applied and not counted.
    let epoch = f.live_epoch();
    let host = &f.app.messaging_hosts()[&f.pid];
    host.test_push_remote_input(input(epoch));
    f.app.sync_remote_input();
    f.app
        .sync_deliveries(Instant::now() + Duration::from_secs(1));
    assert!(
        String::from_utf8_lossy(&written()).contains("reply"),
        "the current input was not applied"
    );
    assert_eq!(discards(&f.status()), 1);
}

// ---- secrets and the IPC surface ----

fn assert_zeroizing(_: &Zeroizing<String>) {}

#[test]
fn no_plain_string_copy_of_the_passcode_stays_on_the_app() {
    let mut f = fixture();
    f.app.test_set_messaging_async_start();
    f.save(Some(SECOND));
    f.sync();
    // The builder keeps no credential at all: its thread owns the one wiped copy it needs.
    assert!(f.app.messaging_starting.contains_key(&f.pid));
    for cred in f.app.messaging_epochs.creds.values() {
        assert_zeroizing(&cred.passcode);
    }
    // A failed build keeps only its reason (`messaging_failed` holds `String`s of reasons, no credential).
}

#[test]
fn a_msg_status_of_a_project_without_a_host_still_answers_after_a_cutover() {
    let mut f = fixture();
    f.save(None);
    f.sync();
    let resp: IpcResponse = f.app.handle_ipc_request(IpcRequest::MsgStatus {
        terminal: f.tid.into_uuid().to_string(),
    });
    assert!(!resp.ok);
}

// ---- a cutover leaves no transport writing ----

/// (a) A live mirror: the subscriber that was sent the project's list when the passcode changes gets nothing more
/// under the old credential (no later list, no goodbye) and its connection ends. (b) a pending subscriber handoff
/// and (c) a `msg send` between its handshake and its body are the registry's own tests
/// (`a_commit_after_a_cutover_records_no_ticket_and_no_mirror`, `a_cutover_between_the_handshake_and_the_body_gives_not_sent_and_writes_no_body`);
/// this one shows the App cuts the registry over at the switch.
#[test]
fn a_passcode_change_leaves_a_live_mirror_subscriber_with_nothing_more_written() {
    use crate::messaging::mirror_test_client::TestMirrorClient;
    use noriba_messaging::mirror::MirrorFrame;
    let mut f = fixture();
    f.app.sync_mirror_publish(Instant::now());
    let host = &f.app.messaging_hosts()[&f.pid];
    let key = noriba_messaging::crypto::MasterKey::derive(host.project_name(), FIRST);
    let mut c =
        TestMirrorClient::connect_with_version(host.listener_port(), &key, [9; 16], "0.5.25");
    match c.wait_for(Duration::from_secs(3), |fr| {
        matches!(fr, MirrorFrame::TerminalsV2 { .. })
    }) {
        Some(MirrorFrame::TerminalsV2 { .. }) => {}
        other => panic!("expected the registration list, got {other:?}"),
    }
    f.save(Some(SECOND));
    f.sync();
    let (frames, closed) = c.frames_until_closed(Duration::from_secs(5));
    assert!(closed, "the old epoch's transport is shut down");
    assert!(
        !frames
            .iter()
            .any(|fr| matches!(fr, MirrorFrame::TerminalsV2 { .. })),
        "no list after the cutover: {frames:?}"
    );
}

/// Spec 5.7 line 333: the epoch is the pair of the NORMALIZED passcode and name. A re-save whose text differs only
/// in the Unicode form derives the same key, so it is the same epoch: nothing is cut over, refilled or dropped.
#[test]
fn a_resave_that_differs_only_in_unicode_normalization_is_the_same_epoch() {
    let nfc = "pa\u{00e4}ss-w\u{00f6}rd-4567";
    let nfd = "pa\u{0061}\u{0308}ss-wo\u{0308}rd-4567";
    assert_ne!(nfc, nfd);
    let mut f = fixture();
    f.rename("Caf\u{00e9}");
    f.save(Some(nfc));
    f.sync();
    let epoch = f.live_epoch();
    let instance = f.app.messaging_hosts()[&f.pid].instance();
    f.rename("Cafe\u{0301}");
    f.save(Some(nfd));
    f.sync();
    assert_eq!(f.live_epoch(), epoch, "the same key is the same epoch");
    assert_eq!(f.app.messaging_hosts()[&f.pid].instance(), instance);
    // A different passcode still is another epoch.
    f.save(Some("other-pass-89ab"));
    f.sync();
    assert_eq!(f.live_epoch(), epoch + 1);
}

/// What is queued at the switch is drained after the guard moved on and counted once. The race of a producer that
/// reaches the queue as the epoch ends is closed by the stale check and the insert sharing one lock, and is pinned
/// deterministically by `a_message_that_reaches_the_lock_after_the_epoch_ended_is_refused_and_counted` (incoming_tests)
/// and `an_input_that_reaches_the_lock_after_the_epoch_ended_is_refused_and_counted` (mirror_publish_epoch_tests).
#[test]
fn what_is_queued_at_the_switch_is_counted_once_after_the_guard_moved_on() {
    let mut f = fixture();
    let host = &f.app.messaging_hosts()[&f.pid];
    assert!(host.enqueue_local(msg(&f)));
    assert!(host.enqueue_local(msg(&f)));
    f.save(Some(SECOND));
    f.sync();
    assert_eq!(discards(&f.status()), 2);
}

/// #357 M1: a passcode change drops the roster the old credentials authenticated, so `msg list` and the dial
/// candidates (both read the directory) never carry an old-epoch row.
#[test]
fn a_passcode_change_drops_the_roster_of_the_old_epoch() {
    let mut f = fixture();
    let dir = f.app.messaging_hosts()[&f.pid].directory().clone();
    let addr: std::net::SocketAddrV4 = "127.0.0.1:9".parse().unwrap();
    let session = dir.claim([7; 16], addr, "OTHERPC").unwrap();
    assert!(dir.set_terminals([7; 16], session, vec![([1; 16], "dev".into())]));
    assert_eq!(dir.snapshot().len(), 1, "the row exists before the change");
    f.save(Some(SECOND));
    f.sync();
    assert!(dir.snapshot().is_empty(), "no old-epoch row after it");
    assert!(!dir.has_other_pc());
    assert!(
        dir.claim_in(0, [7; 16], addr, "OTHERPC").is_err(),
        "a dial of the old epoch cannot write a row"
    );
}

#[test]
fn the_apps_peer_links_follow_the_projects_own_snapshots() {
    use crate::app::PeerLink;
    use crate::messaging::link_outcomes::OutcomeKind;
    use crate::messaging::named::{LookupNameState, NameStatus, PortState, TagLookup};
    use noriba_messaging::named::NameState;
    use std::net::{Ipv4Addr, SocketAddrV4};
    let f = fixture();
    assert!(f.app.peer_links_of(f.pid).is_empty());
    assert!(!f.app.project_needs_attention(f.pid));
    // The project's tag is the one of its own name, which pins the pid -> name -> tag lookup. A named PC is used
    // because the running watcher owns the LAN snapshot.
    let tag = noriba_messaging::lookup::tag_bytes(&noriba_messaging::crypto::project_tag("Gamma"))
        .unwrap();
    let addr = SocketAddrV4::new(Ipv4Addr::new(100, 120, 19, 4), 4000);
    f.app.named_hub.set_states(
        vec![NameStatus {
            name: "home".into(),
            state: NameState::Resolved(vec![*addr.ip()]),
            lookup: LookupNameState::Reachable,
            tags: vec![(tag, TagLookup::Answered)],
        }],
        PortState::Listening,
    );
    f.app
        .named_hub
        .set_answers(tag, vec![(addr, "home".into())]);
    let net = &f.app.messaging_nets[&f.pid];
    net.outcomes.record(
        net.guard.live_epoch(),
        addr,
        OutcomeKind::BadTag,
        Instant::now(),
    );
    let rows = f.app.peer_links_of(f.pid);
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].label, "home");
    assert_eq!(rows[0].state, PeerLink::PasscodeMismatch);
    assert!(f.app.project_needs_attention(f.pid));
    // A project that does not exist has no list and no mark.
    let unknown = ProjectId::new();
    assert!(f.app.peer_links_of(unknown).is_empty());
    assert!(!f.app.project_needs_attention(unknown));
}
