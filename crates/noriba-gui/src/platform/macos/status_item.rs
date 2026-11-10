//! #144: the tray status item (menu bar extra) and its popup on macOS (spec §5.2).
//!
//! `Window`'s contract records what App asks for on every window (headless and test windows
//! show nothing else). The product's window is given a click target by `build_main_window`
//! (`enable_status_item`) and then also shows an `NSStatusItem`: the app icon at 18 pt (not a
//! template) with a coloured title for the tray state, in the colours of the menu bar's light /
//! dark appearance (#158), re-shown when that changes. Every AppKit change runs on a later
//! main-queue turn (`apply_status_item`), never while App is borrowed. The popup panel lives in
//! `status_popup.rs`.

use std::ptr::NonNull;
use std::rc::Rc;
use std::sync::PoisonError;

use block2::RcBlock;

use dispatch2::DispatchQueue;
use objc2::rc::{Retained, Weak};
use objc2::runtime::{AnyObject, NSObjectProtocol};
use objc2::{AnyThread, DefinedClass, MainThreadOnly, define_class, msg_send, sel};
use objc2_app_kit::{
    NSAppearanceCustomization, NSAppearanceNameAqua, NSAppearanceNameDarkAqua, NSCellImagePosition,
    NSColor, NSFont, NSFontAttributeName, NSForegroundColorAttributeName, NSImage, NSStatusBar,
    NSStatusBarButton, NSStatusItem, NSVariableStatusItemLength,
};
use objc2_foundation::{
    MainThreadMarker, NSArray, NSAttributedString, NSAttributedStringKey, NSData, NSDictionary,
    NSDistributedNotificationCenter, NSNotification, NSObject, NSOperationQueue, NSSize, NSString,
};

use noriba_gallery::tokens::Rgb;
use noriba_gallery::widgets::status_popup::POPUP_WIDTH_DIP;
use noriba_render::coretext::CoreTextFontLoader;
use noriba_render::{Canvas, RecordingCanvas};

use super::event_loop::{PendingInput, TerminalView};
use super::status_popup::{self, Popup};
use super::window::{Inner, Window};
use crate::status_item::menu_bar::{ICON_SIZE_PT, menu_bar_title};
use crate::status_item::{StatusItemInput, StatusItemView, TrayState};

/// The height cap of a recorded popup (the stand-in for 70% of the visible frame).
const HEADLESS_POPUP_MAX_HEIGHT: f32 = 600.0;

/// The app icon the menu bar item shows.
const APP_ICON_PNG: &[u8] = include_bytes!("../../../assets/noriba-256.png");

/// What a window records instead of (headless, test) or besides (product) the menu bar item.
#[derive(Default)]
pub(super) struct HeadlessStatusItem {
    view: Option<StatusItemView>,
    pushes: usize,
    /// The content height of the open popup; `None` while closed.
    popup_height: Option<f32>,
}

/// The status item state of an AppKit window. Main thread only; never borrowed across an
/// AppKit call.
#[derive(Default)]
pub(crate) struct StatusItemHost {
    recorder: HeadlessStatusItem,
    /// The menu bar item of the product's window; `None` on test windows, which only record.
    live: Option<LiveItem>,
    /// App's font loader, shared with the popup's Metal backend.
    pub(super) fonts: Option<Rc<CoreTextFontLoader>>,
    /// The popup panel (on a test window only from `test_create_status_popup_hidden`).
    pub(super) popup: Option<Popup>,
    /// An `apply_status_item` turn is queued.
    apply_queued: bool,
}

struct LiveItem {
    target: Retained<StatusItemTarget>,
    item: Option<Retained<NSStatusItem>>,
    /// The state and tooltip App wants shown; `None` removes the item.
    want: Option<(TrayState, String)>,
    /// What the item shows.
    shown: Option<(TrayState, String)>,
}

/// One AppKit change `apply_status_item` makes outside the host borrow.
enum Step {
    /// Create the item when `item` is `None`, then show `state` and `tooltip` on it.
    ShowItem {
        target: Retained<StatusItemTarget>,
        item: Option<Retained<NSStatusItem>>,
        state: TrayState,
        tooltip: String,
    },
    RemoveItem(Retained<NSStatusItem>),
    OpenPopup {
        content_dip: f32,
        item: Option<Retained<NSStatusItem>>,
    },
    ResizePopup(f32),
    ClosePopup(Box<Popup>),
}

impl StatusItemHost {
    /// The next change that brings AppKit in line with what App asked for; clears
    /// `apply_queued` when there is none.
    fn next_step(&mut self) -> Option<Step> {
        if let Some(live) = self.live.as_mut()
            && live.want != live.shown
        {
            live.shown = live.want.clone();
            match live.want.clone() {
                Some((state, tooltip)) => {
                    return Some(Step::ShowItem {
                        target: live.target.clone(),
                        item: live.item.clone(),
                        state,
                        tooltip,
                    });
                }
                None => {
                    if let Some(item) = live.item.take() {
                        return Some(Step::RemoveItem(item));
                    }
                }
            }
        }
        if let Some(live) = self.live.as_ref() {
            let open = self.popup.as_ref().map(|p| (p.test, p.content_dip));
            match (self.recorder.popup_height, open) {
                // A test panel lives until its test destroys it.
                (_, Some((true, _))) => {}
                (None, Some(_)) => {
                    return self.popup.take().map(|p| Step::ClosePopup(Box::new(p)));
                }
                (Some(content_dip), None) => {
                    return Some(Step::OpenPopup {
                        content_dip,
                        item: live.item.clone(),
                    });
                }
                (Some(content_dip), Some((_, shown))) if shown != content_dip => {
                    return Some(Step::ResizePopup(content_dip));
                }
                _ => {}
            }
        }
        self.apply_queued = false;
        None
    }

    /// The content height App asked the popup for; `None` while closed.
    pub(super) fn recorder_popup_height(&self) -> Option<f32> {
        self.recorder.popup_height
    }

    /// Whether a change needs a turn that is not queued yet (marks it queued).
    fn wants_turn(&mut self) -> bool {
        self.live.is_some() && !std::mem::replace(&mut self.apply_queued, true)
    }
}

impl Window {
    /// Run `f` on the AppKit window's status item host (`None` headless, off the main thread or
    /// while it is borrowed). The borrow ends when `f` returns: never call AppKit in it.
    pub(super) fn with_status_item_host<R>(
        &self,
        f: impl FnOnce(&mut StatusItemHost) -> R,
    ) -> Option<R> {
        let Inner::AppKit { status_item, .. } = self.inner() else {
            return None;
        };
        let mtm = MainThreadMarker::new()?;
        match status_item.get(mtm).try_borrow_mut() {
            Ok(mut host) => Some(f(&mut host)),
            Err(_) => {
                tracing::debug!("status item host busy");
                None
            }
        }
    }

    /// Run `f` on what this window records (every window records).
    fn with_status_item_recorder<R>(
        &self,
        f: impl FnOnce(&mut HeadlessStatusItem) -> R,
    ) -> Option<R> {
        match self.inner() {
            Inner::Headless { status_item, .. } => Some(f(&mut status_item
                .lock()
                .unwrap_or_else(PoisonError::into_inner))),
            Inner::AppKit { .. } => self.with_status_item_host(|h| f(&mut h.recorder)),
        }
    }

    /// Show `view` in the menu bar; `None` removes the item. The AppKit call is deferred off the
    /// App borrow.
    pub fn set_status_item(&self, view: Option<StatusItemView>) {
        let want = view.as_ref().map(|v| (v.state, v.tooltip.clone()));
        let _ = self.with_status_item_recorder(move |s| {
            s.view = view;
            s.pushes += 1;
        });
        let queue = self
            .with_status_item_host(|h| match h.live.as_mut() {
                Some(live) => {
                    live.want = want;
                    h.wants_turn()
                }
                None => false,
            })
            .unwrap_or(false);
        if queue {
            self.queue_apply_status_item();
        }
    }

    /// Show `view` again even when it did not change, so the title takes the colours of the
    /// menu bar's current appearance (#158).
    pub fn refresh_status_item(&self, view: StatusItemView) {
        self.set_status_item(Some(view));
        self.reshow_status_item();
    }

    /// Forget what the menu bar item shows, so the next turn shows App's view again.
    fn reshow_status_item(&self) {
        let queue = self
            .with_status_item_host(|h| match h.live.as_mut() {
                Some(live) => {
                    live.shown = None;
                    h.wants_turn()
                }
                None => false,
            })
            .unwrap_or(false);
        if queue {
            self.queue_apply_status_item();
        }
    }

    /// Open the popup, or resize it when open, for content `content_height_dip` tall; the height
    /// is capped by the work area.
    pub fn show_status_popup(&self, content_height_dip: f32) {
        self.set_status_popup_height(Some(content_height_dip));
    }

    pub fn hide_status_popup(&self) {
        self.set_status_popup_height(None);
    }

    fn set_status_popup_height(&self, height: Option<f32>) {
        let _ = self.with_status_item_recorder(|s| s.popup_height = height);
        if self
            .with_status_item_host(StatusItemHost::wants_turn)
            .unwrap_or(false)
        {
            self.queue_apply_status_item();
        }
    }

    /// Draw one frame of the open popup: `f` gets its canvas and size in DIPs. `false` when
    /// there is no popup surface.
    pub fn draw_status_popup(&self, f: impl FnOnce(&mut dyn Canvas, (f32, f32))) -> bool {
        let panel = self
            .with_status_item_host(|h| (h.popup.is_some(), h.live.is_some()))
            .unwrap_or((false, false));
        match panel {
            (true, _) => status_popup::draw(self, f),
            // The product's panel is not there yet (or failed): nothing to draw into.
            (false, true) => false,
            // Read the height first: `f` must not run under the recorder borrow.
            (false, false) => {
                let Some(Some(height)) = self.with_status_item_recorder(|s| s.popup_height) else {
                    return false;
                };
                let mut canvas = RecordingCanvas::new(1.0);
                f(
                    &mut canvas,
                    (POPUP_WIDTH_DIP, height.min(HEADLESS_POPUP_MAX_HEIGHT)),
                );
                true
            }
        }
    }

    /// Share App's CoreText fonts with the popup's Metal backend, so its text shapes like the
    /// main window's (called once from App on macOS).
    pub fn set_status_popup_fonts(&self, fonts: Rc<CoreTextFontLoader>) {
        let _ = self.with_status_item_host(|h| h.fonts = Some(fonts));
    }

    /// Give the product's window its menu bar item (`build_main_window`): from now on what App
    /// asks for is also shown. `target` is the item's click target, kept alive by `MainWindow`.
    pub fn enable_status_item(&self, target: Retained<StatusItemTarget>) {
        install_appearance_observer(target.ivars().view.clone());
        let queue = self
            .with_status_item_host(|h| {
                let want = h
                    .recorder
                    .view
                    .as_ref()
                    .map(|v| (v.state, v.tooltip.clone()));
                h.live = Some(LiveItem {
                    target,
                    item: None,
                    want,
                    shown: None,
                });
                h.wants_turn()
            })
            .unwrap_or(false);
        if queue {
            self.queue_apply_status_item();
        }
    }

    fn queue_apply_status_item(&self) {
        let window = self.clone();
        DispatchQueue::main().exec_async(move || window.apply_status_item());
    }

    /// The queued turn: make each change App asked for, with no App or host borrow held.
    fn apply_status_item(&self) {
        let Some(mtm) = MainThreadMarker::new() else {
            return;
        };
        let mut failed = false;
        while let Some(step) = self
            .with_status_item_host(StatusItemHost::next_step)
            .flatten()
        {
            match step {
                Step::ShowItem {
                    target,
                    item,
                    state,
                    tooltip,
                } => {
                    let item = item.unwrap_or_else(|| {
                        let item = create_item(mtm, &target);
                        let _ = self.with_status_item_host(|h| {
                            if let Some(live) = h.live.as_mut() {
                                live.item = Some(item.clone());
                            }
                        });
                        item
                    });
                    show_state(mtm, &item, state, &tooltip);
                }
                Step::RemoveItem(item) => NSStatusBar::systemStatusBar().removeStatusItem(&item),
                Step::OpenPopup { content_dip, item } => {
                    if !status_popup::open_for(self, mtm, item.as_deref(), content_dip) {
                        // Not retried: App is told the popup is gone.
                        let _ = self.with_status_item_recorder(|s| s.popup_height = None);
                        failed = true;
                    }
                }
                Step::ResizePopup(content_dip) => status_popup::resize(self, content_dip),
                Step::ClosePopup(popup) => status_popup::close(mtm, *popup),
            }
        }
        if failed && let Some(view) = self.terminal_view() {
            view.dispatch(PendingInput::StatusItem(StatusItemInput::Dismissed));
        }
    }

    /// Test-only: the view last pushed to this window.
    #[doc(hidden)]
    pub fn test_status_item(&self) -> Option<StatusItemView> {
        self.with_status_item_recorder(|s| s.view.clone()).flatten()
    }

    /// Test-only: how many times `set_status_item` was called on this window.
    #[doc(hidden)]
    pub fn test_status_item_pushes(&self) -> usize {
        self.with_status_item_recorder(|s| s.pushes).unwrap_or(0)
    }

    /// Test-only: whether this window's popup is open (as App asked).
    #[doc(hidden)]
    pub fn test_status_popup_open(&self) -> bool {
        self.with_status_item_recorder(|s| s.popup_height.is_some())
            .unwrap_or(false)
    }

    /// Test-only: whether this window shows a real menu bar item.
    #[doc(hidden)]
    pub fn test_status_item_is_live(&self) -> bool {
        self.with_status_item_host(|h| h.live.as_ref().is_some_and(|l| l.item.is_some()))
            .unwrap_or(false)
    }
}

/// `applicationWillTerminate:`: close the popup and remove the menu bar item (no App borrow is
/// alive there).
pub(crate) fn remove_on_terminate(window: &Window) {
    let Some(mtm) = MainThreadMarker::new() else {
        return;
    };
    let taken = window.with_status_item_host(|h| {
        let item = h.live.as_mut().and_then(|live| {
            live.want = None;
            live.shown = None;
            live.item.take()
        });
        (item, h.popup.take())
    });
    let Some((item, popup)) = taken else {
        return;
    };
    if let Some(popup) = popup {
        status_popup::close(mtm, popup);
    }
    if let Some(item) = item {
        NSStatusBar::systemStatusBar().removeStatusItem(&item);
    }
}

/// Add the item to the menu bar: the app icon, clicks to `target`.
fn create_item(mtm: MainThreadMarker, target: &StatusItemTarget) -> Retained<NSStatusItem> {
    let item = NSStatusBar::systemStatusBar().statusItemWithLength(NSVariableStatusItemLength);
    if let Some(button) = item.button(mtm) {
        match app_icon_image() {
            Some(image) => button.setImage(Some(&image)),
            None => tracing::warn!("status item: the app icon could not be decoded"),
        }
        let target: &AnyObject = target;
        // SAFETY: the target is kept alive by `MainWindow` and the host for as long as the item
        // exists (a button holds its target weakly); `statusItemClicked:` is its action.
        unsafe {
            button.setTarget(Some(target));
            button.setAction(Some(sel!(statusItemClicked:)));
        }
    }
    item
}

/// The app icon at the menu bar size; not a template, so it keeps its colours (spec §4.2).
fn app_icon_image() -> Option<Retained<NSImage>> {
    let data = NSData::with_bytes(APP_ICON_PNG);
    let image = NSImage::initWithData(NSImage::alloc(), &data)?;
    image.setSize(NSSize::new(ICON_SIZE_PT, ICON_SIZE_PT));
    image.setTemplate(false);
    Some(image)
}

/// Re-show the menu bar item when the light / dark mode changes (#158). Installed once, for the
/// product's window; the observer lives for the process lifetime and holds the view weakly
/// (as `install_activation_observer` does), so it keeps no window alive.
fn install_appearance_observer(view: Weak<TerminalView>) {
    let block: RcBlock<dyn Fn(NonNull<NSNotification>)> =
        RcBlock::new(move |_notification: NonNull<NSNotification>| {
            if let Some(view) = view.load() {
                if let Some(window) = view.window_services_handle() {
                    window.reshow_status_item();
                }
                view.dispatch(PendingInput::OsAppearanceChanged);
            }
        });
    let name = NSString::from_str("AppleInterfaceThemeChangedNotification");
    let center = NSDistributedNotificationCenter::defaultCenter();
    let queue = NSOperationQueue::mainQueue();
    // SAFETY: a valid name, any sender, the main queue (the block touches the status item
    // host, which is main thread only).
    let token = unsafe {
        center.addObserverForName_object_queue_usingBlock(Some(&name), None, Some(&queue), &block)
    };
    std::mem::forget(token);
}

/// Whether the menu bar under `button` is dark (its effective appearance is Dark Aqua).
fn menu_bar_is_dark(button: &NSStatusBarButton) -> bool {
    // SAFETY: both names are immutable AppKit string constants.
    let (aqua, dark) = unsafe { (NSAppearanceNameAqua, NSAppearanceNameDarkAqua) };
    button
        .effectiveAppearance()
        .bestMatchFromAppearancesWithNames(&NSArray::from_slice(&[aqua, dark]))
        .is_some_and(|best| &*best == dark)
}

/// Show `state` as the item's title and `tooltip` as its tooltip.
fn show_state(mtm: MainThreadMarker, item: &NSStatusItem, state: TrayState, tooltip: &str) {
    let Some(button) = item.button(mtm) else {
        return;
    };
    match menu_bar_title(state, menu_bar_is_dark(&button)) {
        None => {
            button.setTitle(&NSString::new());
            button.setImagePosition(NSCellImagePosition::ImageOnly);
        }
        Some((text, colour)) => {
            button.setAttributedTitle(&coloured_title(&text, colour));
            button.setImagePosition(NSCellImagePosition::ImageLeft);
        }
    }
    button.setToolTip(Some(&NSString::from_str(tooltip)));
}

/// `text` in the menu bar font and `colour`.
fn coloured_title(text: &str, colour: Rgb) -> Retained<NSAttributedString> {
    let colour = NSColor::colorWithSRGBRed_green_blue_alpha(
        f64::from(colour.r) / 255.0,
        f64::from(colour.g) / 255.0,
        f64::from(colour.b) / 255.0,
        1.0,
    );
    let font = NSFont::menuBarFontOfSize(0.0);
    // SAFETY: both names are immutable AppKit string constants.
    let keys: [&NSAttributedStringKey; 2] =
        unsafe { [NSForegroundColorAttributeName, NSFontAttributeName] };
    let values: [&AnyObject; 2] = [&colour, &font];
    let attributes = NSDictionary::from_slices(&keys, &values);
    // SAFETY: the attributes are a colour under the foreground key and a font under the font
    // key, the types those keys take.
    unsafe { NSAttributedString::new_with_attributes(&NSString::from_str(text), &attributes) }
}

/// Instance variables for `StatusItemTarget`.
pub struct StatusItemTargetIvars {
    /// The view whose `App` gets the clicks. Weak: the view is owned by its window.
    view: Weak<TerminalView>,
}

define_class!(
    // SAFETY:
    // - The superclass NSObject does not have any subclassing requirements.
    // - `StatusItemTarget` does not implement `Drop`.
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "NoribaStatusItemTarget"]
    #[ivars = StatusItemTargetIvars]
    pub struct StatusItemTarget;

    // SAFETY: NSObjectProtocol has no requirements beyond NSObject's own.
    unsafe impl NSObjectProtocol for StatusItemTarget {}

    impl StatusItemTarget {
        /// The menu bar item's action: open or close the popup, except the click that took the
        /// key away from the open panel (it already closed it).
        #[unsafe(method(statusItemClicked:))]
        fn status_item_clicked(&self, _sender: Option<&AnyObject>) {
            if status_popup::take_dismiss_echo() {
                return;
            }
            if let Some(view) = self.ivars().view.load() {
                view.dispatch(PendingInput::StatusItem(StatusItemInput::IconClicked));
            }
        }
    }
);

impl StatusItemTarget {
    /// A target that queues the item's clicks on `view` (borrow rule 2).
    pub fn new(mtm: MainThreadMarker, view: &TerminalView) -> Retained<Self> {
        let this = Self::alloc(mtm).set_ivars(StatusItemTargetIvars {
            view: Weak::new(view),
        });
        // SAFETY: The signature of `NSObject`'s `init` method is correct.
        unsafe { msg_send![super(this), init] }
    }
}
