#![cfg(target_os = "macos")]
//! v0.5.0-mac.6: the real `AppleLocale` default is readable and turns
//! into an installed UTF-8 locale (read-only; nothing is written).

use noriba_gui::locale::default_lang;
use noriba_gui::platform::macos::locale::{apple_locale, locale_exists};

#[test]
fn apple_locale_is_readable_and_maps_to_an_installed_utf8_locale() {
    let apple = apple_locale();
    assert!(apple.is_some(), "AppleLocale should be set on a real Mac");
    let lang = default_lang(|_| None, apple.as_deref(), locale_exists).expect("no inherited env");
    assert!(lang.ends_with(".UTF-8"), "{lang}");
    assert!(
        locale_exists(&lang),
        "{lang} is not under /usr/share/locale"
    );
}

#[test]
fn locale_exists_rejects_paths_and_unknown_names() {
    assert!(locale_exists("en_US.UTF-8"));
    assert!(!locale_exists("en_JP.UTF-8"));
    assert!(!locale_exists("zz_ZZ.UTF-8"));
    assert!(!locale_exists("../locale/en_US.UTF-8"));
    assert!(!locale_exists(""));
}
