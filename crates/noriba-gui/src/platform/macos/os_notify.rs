//! v0.5.2: OS notifications on macOS through `UNUserNotificationCenter`
//! (spec §5).
//!
//! - Nothing here touches `UNUserNotificationCenter` without a bundle id
//!   ([`notification_center`] is the only way to it): outside a `.app` the center
//!   aborts the process (spike M6). `cargo run`, `cargo test` and the
//!   `macos_events` harness are unbundled, so their host stays
//!   [`AuthState::NotBundled`] and makes no call at all.
//! - `App` only declares commands (`Window::apply_os_notifications` ->
//!   [`queue`]); every UN call runs on its own main-queue turn, never
//!   while `App` is borrowed, and never while the [`OsNotifyHost`] cell is
//!   borrowed. The host's decisions are pure (`OsNotifyHost::plan` and
//!   friends) and unit-tested.
//! - UN completion handlers run on a non-main queue (spike M9): they only
//!   read their argument and hop back to the main queue.
//! - UN calls are not routed through `side_effects`: the center is
//!   unreachable in every test process (unbundled), so they are covered by
//!   the manual OSNOTIFY-010.
//! - Only this instance's notifications are ever removed: identifiers are
//!   `<instance key>:<terminal id>` and `userInfo.instance` is the key.

use std::cell::RefCell;
use std::collections::HashSet;
use std::ptr::NonNull;
use std::sync::OnceLock;

use block2::{DynBlock, RcBlock};
use dispatch2::DispatchQueue;
use objc2::rc::{Retained, Weak};
use objc2::runtime::{Bool, ProtocolObject};
use objc2::{DefinedClass, MainThreadOnly, define_class, msg_send};
use objc2_foundation::{
    MainThreadMarker, NSArray, NSDictionary, NSError, NSObject, NSObjectProtocol, NSString,
};
use objc2_user_notifications::{
    UNAuthorizationOptions, UNAuthorizationStatus, UNMutableNotificationContent, UNNotification,
    UNNotificationPresentationOptions, UNNotificationRequest, UNNotificationResponse,
    UNNotificationSettings, UNNotificationSound, UNUserNotificationCenter,
    UNUserNotificationCenterDelegate,
};

use super::event_loop::{PendingInput, TerminalView};
use super::os_state;
use super::window::{Inner, Window};
use crate::os_notify::{NotifyKey, OsNotifyAvailability, OsNotifyCommand, UnavailableReason};

/// `userInfo` key of the notification key identifier (`NotifyKey::identifier`; a bare UUID for a terminal, as it
/// always was, so a notification shown by an earlier run still routes).
const INFO_TERMINAL: &str = "terminal";
/// `userInfo` key of the instance key.
const INFO_INSTANCE: &str = "instance";

/// What `willPresentNotification:` answers: show the banner while noriba
/// is active too (spike M3; the planner already decided to post).
const FOREGROUND_PRESENTATION: UNNotificationPresentationOptions =
    UNNotificationPresentationOptions::Banner
        .union(UNNotificationPresentationOptions::List)
        .union(UNNotificationPresentationOptions::Sound);

/// The instance key (`platform::instance_key_for_exe`), set once by
/// `main_macos` before the window exists. Tests leave it empty.
static INSTANCE_KEY: OnceLock<String> = OnceLock::new();

/// Record this process's instance key (exposed as
/// `noriba_gui::window::init_os_notifications`, the Windows boot's name).
/// Only the first call counts.
pub fn set_instance_key(key: &str) {
    let _ = INSTANCE_KEY.set(key.to_owned());
}

fn instance_key() -> &'static str {
    INSTANCE_KEY.get().map(String::as_str).unwrap_or("")
}

/// The authorization state the host keeps (spec §5.2).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum AuthState {
    /// No bundle id: never touch the center.
    NotBundled,
    NotDetermined,
    /// `requestAuthorization` was called and has not answered yet.
    Requesting,
    Authorized,
    Denied,
}

pub(crate) fn availability_for(s: AuthState) -> OsNotifyAvailability {
    match s {
        AuthState::Authorized => OsNotifyAvailability::Available,
        AuthState::NotDetermined | AuthState::Requesting => OsNotifyAvailability::NotDetermined,
        AuthState::Denied => OsNotifyAvailability::Unavailable(UnavailableReason::DeniedBySystem),
        AuthState::NotBundled => OsNotifyAvailability::Unavailable(UnavailableReason::NotBundled),
    }
}

/// `UNNotificationSettings.authorizationStatus` as a host state.
/// Provisional / ephemeral authorization shows notifications too; an
/// unknown future status is treated as denied (nothing is posted).
pub(crate) fn auth_state_for_status(status: UNAuthorizationStatus) -> AuthState {
    match status {
        UNAuthorizationStatus::Authorized
        | UNAuthorizationStatus::Provisional
        | UNAuthorizationStatus::Ephemeral => AuthState::Authorized,
        UNAuthorizationStatus::NotDetermined => AuthState::NotDetermined,
        _ => AuthState::Denied,
    }
}

/// The request identifier of `key`'s notification: `<instance>:<identifier>`.
pub(crate) fn request_identifier(instance: &str, key: NotifyKey) -> String {
    format!("{instance}:{}", key.identifier())
}

/// The key a clicked notification belongs to, if it was posted by this instance (`mine`) and carries a valid
/// identifier. Only the key is decided here: what the click does is `NotifyKey::click_action`, which never
/// looks a terminal up for a project-scoped key.
pub(crate) fn clicked_key(
    identifier: Option<&str>,
    instance: Option<&str>,
    mine: &str,
) -> Option<NotifyKey> {
    if instance != Some(mine) {
        return None;
    }
    NotifyKey::parse(identifier?)
}

/// v0.5.2: what a headless window records for OS notifications.
#[derive(Default)]
pub(super) struct HeadlessOsNotify {
    pub(super) commands: Vec<OsNotifyCommand>,
    pub(super) availability: Option<OsNotifyAvailability>,
    pub(super) bring_to_front: u32,
}

/// Posts declared while authorization is being requested (spec §5.2).
#[derive(Debug, Default)]
pub(crate) struct PendingPosts(Vec<OsNotifyCommand>);

impl PendingPosts {
    pub(crate) fn push(&mut self, post: OsNotifyCommand) {
        if let OsNotifyCommand::Post { key, .. } = &post {
            let key = *key;
            self.remove(key);
        }
        self.0.push(post);
    }
    pub(crate) fn remove(&mut self, key: NotifyKey) {
        self.0
            .retain(|c| !matches!(c, OsNotifyCommand::Post { key: k, .. } if *k == key));
    }
    pub(crate) fn clear(&mut self) {
        self.0.clear();
    }
    pub(crate) fn drain(&mut self) -> Vec<OsNotifyCommand> {
        std::mem::take(&mut self.0)
    }
}

/// One notification to add, fully decided by the host.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Shown {
    pub(crate) id: String,
    pub(crate) identifier: String,
    pub(crate) instance: String,
    pub(crate) title: String,
    pub(crate) body: String,
    pub(crate) group: String,
}

/// What one command needs from the center, decided by
/// [`OsNotifyHost::plan`] (no UN call is made while deciding).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Step {
    Nothing,
    /// Call `requestAuthorizationWithOptions:` (the post is pending).
    Ask,
    Show(Shown),
    /// Remove these identifiers (delivered and pending).
    Remove(Vec<String>),
}

/// The per-window notification state (spec §5.2), stored in
/// `Inner::AppKit` and borrowed only for its pure methods.
#[derive(Debug)]
pub(crate) struct OsNotifyHost {
    state: AuthState,
    instance: String,
    pending: PendingPosts,
    /// Keys whose notification this instance added and has not
    /// removed: what `RemoveAll` and the terminate cleanup remove.
    posted: HashSet<NotifyKey>,
    /// Commands declared by `App`, applied on the next main-queue turn.
    queued: Vec<OsNotifyCommand>,
    turn_queued: bool,
    /// Bumped when a request starts and when it is answered: a settings
    /// read issued before either is stale and is dropped.
    epoch: u64,
}

impl OsNotifyHost {
    /// The product host: `NotBundled` without a bundle id.
    pub(crate) fn new() -> Self {
        let state = if os_state::bundle_identifier().is_some() {
            AuthState::NotDetermined
        } else {
            AuthState::NotBundled
        };
        Self::with_state(state, instance_key())
    }

    pub(crate) fn with_state(state: AuthState, instance: &str) -> Self {
        Self {
            state,
            instance: instance.to_owned(),
            pending: PendingPosts::default(),
            posted: HashSet::new(),
            queued: Vec::new(),
            turn_queued: false,
            epoch: 0,
        }
    }

    /// Queue `cmds`; `true` when the caller must schedule the apply turn.
    /// An unbundled host keeps nothing.
    pub(crate) fn enqueue(&mut self, cmds: Vec<OsNotifyCommand>) -> bool {
        if self.state == AuthState::NotBundled {
            return false;
        }
        self.queued.extend(cmds);
        !std::mem::replace(&mut self.turn_queued, true)
    }

    /// The apply turn takes the queued commands.
    pub(crate) fn take_queued(&mut self) -> Vec<OsNotifyCommand> {
        self.turn_queued = false;
        std::mem::take(&mut self.queued)
    }

    fn shown(&mut self, cmd: OsNotifyCommand) -> Option<Shown> {
        let OsNotifyCommand::Post {
            key,
            title,
            body,
            group,
        } = cmd
        else {
            return None;
        };
        self.posted.insert(key);
        Some(Shown {
            id: request_identifier(&self.instance, key),
            identifier: key.identifier(),
            instance: self.instance.clone(),
            title,
            body,
            group,
        })
    }

    /// Decide what one command needs (spec §5.2 / §5.3).
    pub(crate) fn plan(&mut self, cmd: OsNotifyCommand) -> Step {
        match cmd {
            OsNotifyCommand::Post { .. } => match self.state {
                AuthState::NotDetermined => {
                    self.state = AuthState::Requesting;
                    self.epoch += 1;
                    self.pending.push(cmd);
                    Step::Ask
                }
                AuthState::Requesting => {
                    self.pending.push(cmd);
                    Step::Nothing
                }
                AuthState::Authorized => self.shown(cmd).map_or(Step::Nothing, Step::Show),
                AuthState::Denied | AuthState::NotBundled => Step::Nothing,
            },
            OsNotifyCommand::Remove { tid } => {
                let key = NotifyKey::Terminal(tid);
                self.pending.remove(key);
                if self.posted.remove(&key) {
                    Step::Remove(vec![request_identifier(&self.instance, key)])
                } else {
                    Step::Nothing
                }
            }
            OsNotifyCommand::RemoveAll => {
                self.pending.clear();
                let ids = self.take_posted_ids();
                if ids.is_empty() {
                    Step::Nothing
                } else {
                    Step::Remove(ids)
                }
            }
        }
    }

    /// Every identifier this instance added (forgotten as removed).
    pub(crate) fn take_posted_ids(&mut self) -> Vec<String> {
        let instance = &self.instance;
        self.posted
            .drain()
            .map(|key| request_identifier(instance, key))
            .collect()
    }

    /// The authorization request answered: what to show now (nothing
    /// when denied; the pending posts are dropped either way).
    pub(crate) fn answered(&mut self, granted: bool) -> Vec<Shown> {
        self.state = if granted {
            AuthState::Authorized
        } else {
            AuthState::Denied
        };
        self.epoch += 1;
        let posts = self.pending.drain();
        if !granted {
            return Vec::new();
        }
        posts.into_iter().filter_map(|p| self.shown(p)).collect()
    }

    /// The epoch a settings read is issued at.
    pub(crate) fn epoch(&self) -> u64 {
        self.epoch
    }

    /// A settings read issued at `epoch` came back as `read`: applied
    /// unless a request is in flight (the status reads `Denied` then,
    /// spike note 3) or a request started / answered since. `true` when
    /// the state changed.
    pub(crate) fn settings_read(&mut self, epoch: u64, read: AuthState) -> bool {
        if matches!(self.state, AuthState::Requesting | AuthState::NotBundled)
            || epoch != self.epoch
            || read == AuthState::NotBundled
        {
            return false;
        }
        std::mem::replace(&mut self.state, read) != read
    }

    /// Of the identifiers left by an earlier run (`userInfo.instance` is
    /// ours), the ones to remove: never one this run has added since.
    pub(crate) fn stale_ids(&self, ids: Vec<String>) -> Vec<String> {
        let live: HashSet<String> = self
            .posted
            .iter()
            .map(|key| request_identifier(&self.instance, *key))
            .collect();
        ids.into_iter().filter(|id| !live.contains(id)).collect()
    }
}

/// The only way to the center: `None` without a bundle id (the center
/// aborts the process there, spike M6).
fn notification_center() -> Option<Retained<UNUserNotificationCenter>> {
    os_state::bundle_identifier()?;
    Some(UNUserNotificationCenter::currentNotificationCenter())
}

/// Run `f` on the host (`None` headless or off the main thread). The
/// borrow ends when `f` returns: never call UN / AppKit in it.
fn with_host<R>(window: &Window, f: impl FnOnce(&mut OsNotifyHost) -> R) -> Option<R> {
    let Inner::AppKit { os_notify, .. } = window.inner() else {
        return None;
    };
    let mtm = MainThreadMarker::new()?;
    Some(f(&mut os_notify.get(mtm).borrow_mut()))
}

/// `Window::os_notify_availability` on an AppKit window.
pub(crate) fn availability(window: &Window) -> OsNotifyAvailability {
    with_host(window, |h| availability_for(h.state)).unwrap_or(OsNotifyAvailability::Unavailable(
        UnavailableReason::NotBundled,
    ))
}

/// `Window::apply_os_notifications` on an AppKit window: only enqueues;
/// one apply turn runs on the main queue (at most one queued at a time).
pub(crate) fn queue(window: &Window, cmds: Vec<OsNotifyCommand>) {
    if with_host(window, |h| h.enqueue(cmds)).unwrap_or(false) {
        let window = window.clone();
        DispatchQueue::main().exec_async(move || apply(&window));
    }
}

/// The queued turn: decide each command with the host borrowed, then
/// make its UN calls with no borrow held.
fn apply(window: &Window) {
    let Some(cmds) = with_host(window, OsNotifyHost::take_queued) else {
        return;
    };
    let Some(center) = notification_center() else {
        return;
    };
    for cmd in cmds {
        match with_host(window, |h| h.plan(cmd)) {
            Some(Step::Ask) => request_authorization(window, &center),
            Some(Step::Show(shown)) => add_request(&center, &shown),
            Some(Step::Remove(ids)) => remove_identifiers(&center, &ids),
            Some(Step::Nothing) | None => {}
        }
    }
}

fn request_authorization(window: &Window, center: &UNUserNotificationCenter) {
    let window = window.clone();
    // Called on a UN queue, not the main one (spike M9).
    let block = RcBlock::new(move |granted: Bool, _error: *mut NSError| {
        let window = window.clone();
        let granted = granted.as_bool();
        DispatchQueue::main().exec_async(move || authorization_answered(&window, granted));
    });
    center.requestAuthorizationWithOptions_completionHandler(
        UNAuthorizationOptions::Alert | UNAuthorizationOptions::Sound,
        &block,
    );
}

fn authorization_answered(window: &Window, granted: bool) {
    let Some(shown) = with_host(window, |h| h.answered(granted)) else {
        return;
    };
    tracing::info!(granted, "notification authorization answered");
    if let Some(center) = notification_center() {
        for s in &shown {
            add_request(&center, s);
        }
    }
    status_changed(window);
}

/// Ask `App` for a frame; its Phase A re-reads the availability and
/// updates an open Terminal Settings hint.
fn status_changed(window: &Window) {
    if let Some(view) = window.terminal_view() {
        view.dispatch(PendingInput::OsNotifyStatusChanged);
    }
}

fn add_request(center: &UNUserNotificationCenter, shown: &Shown) {
    let content = UNMutableNotificationContent::new();
    content.setTitle(&NSString::from_str(&shown.title));
    content.setBody(&NSString::from_str(&shown.body));
    content.setSound(Some(&UNNotificationSound::defaultSound()));
    content.setThreadIdentifier(&NSString::from_str(&shown.group));
    let keys = [
        NSString::from_str(INFO_TERMINAL),
        NSString::from_str(INFO_INSTANCE),
    ];
    let values = [
        NSString::from_str(&shown.identifier),
        NSString::from_str(&shown.instance),
    ];
    let info: Retained<NSDictionary<NSString, NSString>> =
        NSDictionary::from_slices(&[&*keys[0], &*keys[1]], &[&*values[0], &*values[1]]);
    // SAFETY: an NSDictionary of NSString keys and values is a valid
    // property-list dictionary, which is what `userInfo` requires.
    unsafe { content.setUserInfo(info.cast_unchecked()) };
    let request = UNNotificationRequest::requestWithIdentifier_content_trigger(
        &NSString::from_str(&shown.id),
        &content,
        None,
    );
    center.addNotificationRequest_withCompletionHandler(&request, None);
}

fn remove_identifiers(center: &UNUserNotificationCenter, ids: &[String]) {
    if ids.is_empty() {
        return;
    }
    let ns: Vec<Retained<NSString>> = ids.iter().map(|s| NSString::from_str(s)).collect();
    let array = NSArray::from_retained_slice(&ns);
    center.removeDeliveredNotificationsWithIdentifiers(&array);
    center.removePendingNotificationRequestsWithIdentifiers(&array);
}

/// A `userInfo` string value.
fn user_info_string(info: &NSDictionary, key: &str) -> Option<String> {
    let value = info.objectForKey(&NSString::from_str(key))?;
    Some(value.downcast::<NSString>().ok()?.to_string())
}

/// Re-read the authorization (`applicationDidBecomeActive:`), on its own
/// main-queue turn.
pub(crate) fn refresh(window: &Window) {
    schedule_refresh(window, false);
}

/// At launch: re-read the authorization and remove what an earlier run of
/// this instance left behind (spec §5.5).
pub(crate) fn refresh_at_launch(window: &Window) {
    schedule_refresh(window, true);
}

fn schedule_refresh(window: &Window, launch: bool) {
    let bundled = with_host(window, |h| h.state != AuthState::NotBundled).unwrap_or(false);
    if !bundled {
        return;
    }
    let window = window.clone();
    DispatchQueue::main().exec_async(move || run_refresh(&window, launch));
}

fn run_refresh(window: &Window, launch: bool) {
    let Some((epoch, instance)) = with_host(window, |h| (h.epoch(), h.instance.clone())) else {
        return;
    };
    let Some(center) = notification_center() else {
        return;
    };
    let w = window.clone();
    // Called on a UN queue (spike M9): read the status, then hop back.
    let block = RcBlock::new(move |settings: NonNull<UNNotificationSettings>| {
        // SAFETY: UN passes a valid settings object for the call.
        let read = auth_state_for_status(unsafe { settings.as_ref() }.authorizationStatus());
        let w = w.clone();
        DispatchQueue::main().exec_async(move || {
            if with_host(&w, |h| h.settings_read(epoch, read)).unwrap_or(false) {
                status_changed(&w);
            }
        });
    });
    center.getNotificationSettingsWithCompletionHandler(&block);
    if launch {
        let w = window.clone();
        let block = RcBlock::new(move |delivered: NonNull<NSArray<UNNotification>>| {
            // SAFETY: UN passes a valid array for the call.
            let ids = own_identifiers(unsafe { delivered.as_ref() }, &instance);
            if ids.is_empty() {
                return;
            }
            let w = w.clone();
            DispatchQueue::main().exec_async(move || {
                let Some(stale) = with_host(&w, |h| h.stale_ids(ids)) else {
                    return;
                };
                if let Some(center) = notification_center() {
                    remove_identifiers(&center, &stale);
                }
            });
        });
        center.getDeliveredNotificationsWithCompletionHandler(&block);
    }
}

/// The identifiers of the delivered notifications whose
/// `userInfo.instance` is `instance`.
fn own_identifiers(delivered: &NSArray<UNNotification>, instance: &str) -> Vec<String> {
    let pairs = delivered.iter().map(|n| {
        let request = n.request();
        let info = request.content().userInfo();
        (
            request.identifier().to_string(),
            user_info_string(&info, INFO_INSTANCE),
        )
    });
    identifiers_of_instance(pairs, instance)
}

/// Of `(identifier, userInfo.instance)` pairs, the identifiers posted by
/// `mine`: another instance's and those without an instance are skipped.
pub(crate) fn identifiers_of_instance(
    pairs: impl IntoIterator<Item = (String, Option<String>)>,
    mine: &str,
) -> Vec<String> {
    pairs
        .into_iter()
        .filter_map(|(id, instance)| (instance.as_deref() == Some(mine)).then_some(id))
        .collect()
}

/// `applicationWillTerminate:` (spec §5.5): remove what this instance
/// added. AppKit `exit()`s next, so this runs synchronously here.
pub(crate) fn remove_own_on_terminate(window: &Window) {
    let Some(ids) = with_host(window, |h| {
        h.pending.clear();
        h.take_posted_ids()
    }) else {
        return;
    };
    if ids.is_empty() {
        return;
    }
    if let Some(center) = notification_center() {
        remove_identifiers(&center, &ids);
    }
}

/// Test-only: the AppKit host's state as one line
/// (`<state> queued=<n> turn=<bool> posted=<n> pending=<n>`); `None`
/// headless or off the main thread.
#[doc(hidden)]
pub fn test_host_summary(window: &Window) -> Option<String> {
    with_host(window, |h| {
        format!(
            "{:?} queued={} turn={} posted={} pending={}",
            h.state,
            h.queued.len(),
            h.turn_queued,
            h.posted.len(),
            h.pending.0.len()
        )
    })
}

/// Instance variables of [`NoribaNotificationDelegate`].
pub struct NotificationDelegateIvars {
    view: RefCell<Option<Weak<TerminalView>>>,
    mine: String,
}

define_class!(
    // SAFETY:
    // - The superclass NSObject does not have any subclassing requirements.
    // - `NoribaNotificationDelegate` does not implement `Drop`.
    // - UN calls its delegate on the main thread (spike M9).
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[ivars = NotificationDelegateIvars]
    pub struct NoribaNotificationDelegate;

    // SAFETY: NSObjectProtocol has no requirements beyond NSObject's own.
    unsafe impl NSObjectProtocol for NoribaNotificationDelegate {}

    // SAFETY: the methods below match the UNUserNotificationCenterDelegate
    // selectors' signatures.
    unsafe impl UNUserNotificationCenterDelegate for NoribaNotificationDelegate {
        /// noriba is active: show the banner anyway (the planner decided).
        #[unsafe(method(userNotificationCenter:willPresentNotification:withCompletionHandler:))]
        fn will_present(
            &self,
            _center: &UNUserNotificationCenter,
            _notification: &UNNotification,
            handler: &DynBlock<dyn Fn(UNNotificationPresentationOptions)>,
        ) {
            handler.call((FOREGROUND_PRESENTATION,));
        }

        /// A click: route this instance's terminal to `App` (spec §5.4).
        #[unsafe(method(userNotificationCenter:didReceiveNotificationResponse:withCompletionHandler:))]
        fn did_receive(
            &self,
            _center: &UNUserNotificationCenter,
            response: &UNNotificationResponse,
            handler: &DynBlock<dyn Fn()>,
        ) {
            self.clicked(response);
            handler.call(());
        }
    }
);

impl NoribaNotificationDelegate {
    fn new(mtm: MainThreadMarker, view: &TerminalView, mine: &str) -> Retained<Self> {
        let this = Self::alloc(mtm).set_ivars(NotificationDelegateIvars {
            view: RefCell::new(Some(Weak::new(view))),
            mine: mine.to_owned(),
        });
        // SAFETY: The signature of `NSObject`'s `init` method is correct.
        unsafe { msg_send![super(this), init] }
    }

    fn clicked(&self, response: &UNNotificationResponse) {
        let info = response.notification().request().content().userInfo();
        let identifier = user_info_string(&info, INFO_TERMINAL);
        let instance = user_info_string(&info, INFO_INSTANCE);
        let Some(key) = clicked_key(
            identifier.as_deref(),
            instance.as_deref(),
            &self.ivars().mine,
        ) else {
            return;
        };
        // The ivar borrow ends with this statement.
        let view = self.ivars().view.borrow().as_ref().and_then(Weak::load);
        if let Some(view) = view {
            view.dispatch(PendingInput::OsNotificationClicked(key));
        }
    }
}

/// Install the center's delegate before `NSApp.run()` (a click on a
/// notification of an exited noriba launches it and arrives right after
/// launch, spike). `None` without a bundle id. The center holds its
/// delegate weakly: the caller keeps the returned object alive.
pub(crate) fn install_delegate(
    mtm: MainThreadMarker,
    view: &TerminalView,
) -> Option<Retained<NoribaNotificationDelegate>> {
    let center = notification_center()?;
    let delegate = NoribaNotificationDelegate::new(mtm, view, instance_key());
    center.setDelegate(Some(ProtocolObject::from_ref(&*delegate)));
    Some(delegate)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::ids::TerminalId;

    #[test]
    fn identifier_and_user_info_carry_the_instance() {
        let t = TerminalId::new();
        let id = request_identifier("abc", NotifyKey::Terminal(t));
        assert_eq!(id, format!("abc:{}", t.into_uuid()));
        let s = t.into_uuid().to_string();
        let key = NotifyKey::Terminal(t);
        assert_eq!(clicked_key(Some(&s), Some("abc"), "abc"), Some(key));
        assert_eq!(
            clicked_key(Some(&s), Some("other"), "abc"),
            None,
            "another noriba's"
        );
        assert_eq!(clicked_key(Some("garbage"), Some("abc"), "abc"), None);
        assert_eq!(clicked_key(None, Some("abc"), "abc"), None);
    }

    #[test]
    fn a_project_key_has_its_own_identifier_and_its_click_only_brings_the_window_forward() {
        let p = crate::state::ids::ProjectId::new();
        let key = NotifyKey::PasscodeMismatch(p);
        let id = request_identifier("abc", key);
        assert_eq!(id, format!("abc:pm:{}", p.into_uuid()));
        assert_ne!(id, request_identifier("abc", NotifyKey::PasscodePolicy(p)));
        let routed = clicked_key(Some(&key.identifier()), Some("abc"), "abc");
        assert_eq!(routed, Some(key));
        assert_eq!(
            routed.map(|k| k.click_action()),
            Some(crate::os_notify::ClickAction::BringForward)
        );
    }

    #[test]
    fn status_maps_to_availability() {
        assert_eq!(
            availability_for(AuthState::Authorized),
            OsNotifyAvailability::Available
        );
        assert_eq!(
            availability_for(AuthState::NotDetermined),
            OsNotifyAvailability::NotDetermined
        );
        assert_eq!(
            availability_for(AuthState::Requesting),
            OsNotifyAvailability::NotDetermined
        );
        assert_eq!(
            availability_for(AuthState::Denied),
            OsNotifyAvailability::Unavailable(UnavailableReason::DeniedBySystem)
        );
        assert_eq!(
            availability_for(AuthState::NotBundled),
            OsNotifyAvailability::Unavailable(UnavailableReason::NotBundled)
        );
    }

    #[test]
    fn requesting_keeps_the_latest_post_per_terminal_and_drops_removed() {
        let mut q = PendingPosts::default();
        let (a, b) = (TerminalId::new(), TerminalId::new());
        q.push(post(a, "one"));
        q.push(post(a, "two"));
        q.push(post(b, "x"));
        q.remove(NotifyKey::Terminal(b));
        assert_eq!(q.drain(), vec![post(a, "two")]);
        q.push(post(a, "y"));
        q.clear();
        assert!(q.drain().is_empty());
    }

    #[test]
    fn status_reads_map_provisional_and_ephemeral_to_authorized() {
        for (status, want) in [
            (UNAuthorizationStatus::Authorized, AuthState::Authorized),
            (UNAuthorizationStatus::Provisional, AuthState::Authorized),
            (UNAuthorizationStatus::Ephemeral, AuthState::Authorized),
            (UNAuthorizationStatus::Denied, AuthState::Denied),
            (
                UNAuthorizationStatus::NotDetermined,
                AuthState::NotDetermined,
            ),
            (UNAuthorizationStatus(99), AuthState::Denied),
        ] {
            assert_eq!(auth_state_for_status(status), want, "{status:?}");
        }
    }

    #[test]
    fn an_unbundled_host_queues_nothing() {
        let mut h = OsNotifyHost::with_state(AuthState::NotBundled, "abc");
        assert!(!h.enqueue(vec![post(TerminalId::new(), "x")]));
        assert!(h.take_queued().is_empty());
        assert_eq!(h.plan(post(TerminalId::new(), "x")), Step::Nothing);
    }

    #[test]
    fn enqueue_schedules_one_turn_until_it_runs() {
        let mut h = OsNotifyHost::with_state(AuthState::Authorized, "abc");
        let t = TerminalId::new();
        assert!(h.enqueue(vec![post(t, "a")]), "first schedules");
        assert!(!h.enqueue(vec![post(t, "b")]), "one turn at a time");
        assert_eq!(h.take_queued(), vec![post(t, "a"), post(t, "b")]);
        assert!(
            h.enqueue(vec![OsNotifyCommand::RemoveAll]),
            "after the turn"
        );
    }

    #[test]
    fn the_first_post_asks_and_later_posts_wait_for_the_answer() {
        let mut h = OsNotifyHost::with_state(AuthState::NotDetermined, "abc");
        let (a, b) = (TerminalId::new(), TerminalId::new());
        assert_eq!(h.plan(post(a, "one")), Step::Ask);
        assert_eq!(h.state, AuthState::Requesting);
        assert_eq!(h.plan(post(a, "two")), Step::Nothing, "asked once");
        assert_eq!(h.plan(post(b, "x")), Step::Nothing);
        assert_eq!(h.plan(OsNotifyCommand::Remove { tid: b }), Step::Nothing);
        let shown = h.answered(true);
        assert_eq!(h.state, AuthState::Authorized);
        assert_eq!(shown.len(), 1, "only a's latest post: {shown:?}");
        assert_eq!(
            shown[0].id,
            request_identifier("abc", NotifyKey::Terminal(a))
        );
        assert_eq!(shown[0].identifier, a.into_uuid().to_string());
        assert_eq!(shown[0].instance, "abc");
        assert_eq!(shown[0].body, "two");
        assert_eq!(shown[0].group, "g");
        assert_eq!(
            h.plan(OsNotifyCommand::Remove { tid: a }),
            Step::Remove(vec![request_identifier("abc", NotifyKey::Terminal(a))]),
            "a shown post is removable"
        );
    }

    #[test]
    fn a_denied_request_drops_the_pending_posts_and_later_ones() {
        let mut h = OsNotifyHost::with_state(AuthState::NotDetermined, "abc");
        let a = TerminalId::new();
        assert_eq!(h.plan(post(a, "one")), Step::Ask);
        assert!(h.answered(false).is_empty());
        assert_eq!(h.state, AuthState::Denied);
        assert_eq!(h.plan(post(a, "two")), Step::Nothing);
        assert_eq!(h.plan(OsNotifyCommand::RemoveAll), Step::Nothing);
    }

    #[test]
    fn authorized_posts_show_and_remove_all_lists_only_this_instances_posts() {
        let mut h = OsNotifyHost::with_state(AuthState::Authorized, "abc");
        let (a, b) = (TerminalId::new(), TerminalId::new());
        let Step::Show(shown) = h.plan(post(a, "x")) else {
            panic!("authorized shows at once");
        };
        assert_eq!(shown.id, format!("abc:{}", a.into_uuid()));
        assert!(matches!(h.plan(post(b, "y")), Step::Show(_)));
        assert!(matches!(h.plan(post(a, "z")), Step::Show(_)), "replaces");
        let Step::Remove(mut ids) = h.plan(OsNotifyCommand::RemoveAll) else {
            panic!("remove all lists the posted ids");
        };
        ids.sort();
        let mut want = vec![
            request_identifier("abc", NotifyKey::Terminal(a)),
            request_identifier("abc", NotifyKey::Terminal(b)),
        ];
        want.sort();
        assert_eq!(ids, want);
        assert_eq!(h.plan(OsNotifyCommand::RemoveAll), Step::Nothing, "once");
        assert_eq!(
            h.plan(OsNotifyCommand::Remove { tid: a }),
            Step::Nothing,
            "nothing left to remove"
        );
    }

    #[test]
    fn a_settings_read_never_overwrites_requesting_or_a_newer_answer() {
        let mut h = OsNotifyHost::with_state(AuthState::NotDetermined, "abc");
        let before = h.epoch();
        assert_eq!(h.plan(post(TerminalId::new(), "x")), Step::Ask);
        // The status reads `Denied` while the request is pending.
        assert!(!h.settings_read(h.epoch(), AuthState::Denied));
        assert_eq!(h.state, AuthState::Requesting);
        h.answered(true);
        // A read issued before the request started arrives late.
        assert!(!h.settings_read(before, AuthState::Denied));
        assert_eq!(h.state, AuthState::Authorized);
        // A fresh read applies: the user turned noriba off.
        assert!(h.settings_read(h.epoch(), AuthState::Denied));
        assert_eq!(h.state, AuthState::Denied);
        assert!(!h.settings_read(h.epoch(), AuthState::Denied), "unchanged");
        assert!(h.settings_read(h.epoch(), AuthState::Authorized));
    }

    #[test]
    fn launch_cleanup_never_removes_a_post_of_this_run() {
        let mut h = OsNotifyHost::with_state(AuthState::Authorized, "abc");
        let (a, old) = (TerminalId::new(), TerminalId::new());
        assert!(matches!(h.plan(post(a, "x")), Step::Show(_)));
        let left = vec![
            request_identifier("abc", NotifyKey::Terminal(a)),
            request_identifier("abc", NotifyKey::Terminal(old)),
        ];
        assert_eq!(
            h.stale_ids(left),
            vec![request_identifier("abc", NotifyKey::Terminal(old))]
        );
    }

    #[test]
    fn launch_cleanup_keeps_only_this_instances_identifiers() {
        let pairs = vec![
            ("abc:1".to_string(), Some("abc".to_string())),
            ("other:2".to_string(), Some("other".to_string())),
            ("abc:3".to_string(), None),
            ("abc:4".to_string(), Some("abc".to_string())),
        ];
        assert_eq!(
            identifiers_of_instance(pairs, "abc"),
            vec!["abc:1".to_string(), "abc:4".to_string()],
            "ours kept, another instance's and a missing instance skipped"
        );
    }

    fn post(tid: TerminalId, body: &str) -> OsNotifyCommand {
        OsNotifyCommand::Post {
            key: NotifyKey::Terminal(tid),
            title: "t".into(),
            body: body.into(),
            group: "g".into(),
        }
    }
}
