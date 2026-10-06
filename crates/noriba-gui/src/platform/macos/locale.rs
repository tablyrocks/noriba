//! v0.5.0-mac.6 (spec §2.2): the user's region for the login shell's
//! `LANG`. Read once by `main_macos` before the run loop; headless tests
//! and the `MacHarness` boot with `lang = None`, so this is not an
//! `os_state` read.

use std::path::Path;

use objc2_core_foundation::{CFPreferencesCopyAppValue, CFString, kCFPreferencesAnyApplication};

/// The global `AppleLocale` default (e.g. `ja_JP`), or `None` when it is
/// unset or not a string. `NSLocale.currentLocale` is not used: for an
/// app without localizations its language part can follow the bundle's
/// development region instead of the user's choice.
pub fn apple_locale() -> Option<String> {
    let key = CFString::from_static_str("AppleLocale");
    // SAFETY: `kCFPreferencesAnyApplication` is an immutable CoreFoundation
    // constant that lives for the whole process.
    let app = unsafe { kCFPreferencesAnyApplication };
    let value = CFPreferencesCopyAppValue(&key, app)?;
    let s = value.downcast::<CFString>().ok()?;
    Some(s.to_string())
}

/// Whether `/usr/share/locale/<name>` is an installed locale directory.
/// `name` must be a bare locale name, never a path.
pub fn locale_exists(name: &str) -> bool {
    !name.is_empty()
        && !name.contains('/')
        && !name.contains("..")
        && Path::new("/usr/share/locale").join(name).is_dir()
}

/// The `LANG` for this launch, from noriba's own environment.
pub fn boot_lang() -> Option<String> {
    crate::locale::default_lang(
        |k| std::env::var_os(k),
        apple_locale().as_deref(),
        locale_exists,
    )
}
