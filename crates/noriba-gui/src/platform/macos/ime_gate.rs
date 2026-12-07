//! #354: limiting a window's text input to Roman input sources (allowedInputSourceLocales, as an NSSecureTextField does) while a masked field has the focus.

use objc2::rc::Retained;
use objc2_app_kit::{NSAllRomanInputSourcesLocaleIdentifier, NSView};
use objc2_foundation::{NSArray, NSString};

use super::window::Window;

impl Window {
    /// #354: `false` limits the text input of the top sheet (else the main
    /// view) to Roman input sources and drops any composition in progress,
    /// as an `NSSecureTextField` does; `true` lifts the limit. A headless
    /// window with no sheet does nothing.
    pub fn set_ime_allowed(&self, allowed: bool) {
        // Same target as `cancel_ime_composition`; the view is cloned out
        // first, so no sheet-host borrow is held across the AppKit calls.
        let view: Option<Retained<NSView>> = match self.top_sheet_view() {
            Some(sheet) => Some(Retained::into_super(sheet)),
            None => self.view(),
        };
        let Some(context) = view.and_then(|v| v.inputContext()) else {
            return;
        };
        if allowed {
            context.setAllowedInputSourceLocales(None);
        } else {
            context.discardMarkedText();
            // SAFETY: reading an AppKit string constant.
            let roman: &NSString = unsafe { NSAllRomanInputSourcesLocaleIdentifier };
            let locales = NSArray::from_slice(&[roman]);
            context.setAllowedInputSourceLocales(Some(&locales));
        }
    }
}
