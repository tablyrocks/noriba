//! v0.5.0-mac.6: the `LANG` noriba hands a login shell when noriba itself
//! was started without any locale variable (Finder / Dock / Spotlight
//! launches get none from launchd).

use std::ffi::OsString;

/// Used when the macOS region has no matching `<locale>.UTF-8` (an
/// English UI with the region set to Japan reports `en_JP`, which
/// `/usr/share/locale` does not have).
pub const FALLBACK_LANG: &str = "en_US.UTF-8";

/// Any of these, set and non-empty, means the launcher already chose a
/// locale and noriba must not override it.
const LOCALE_VARS: [&str; 3] = ["LANG", "LC_ALL", "LC_CTYPE"];

/// The `LANG` to add to a login shell's environment, or `None` to leave
/// the inherited environment alone (spec §2). `inherited` reads noriba's
/// own startup environment, `apple_locale` is the user's `AppleLocale`
/// default (e.g. `ja_JP`, `ja_JP@calendar=japanese`), and `locale_exists`
/// answers whether a full name such as `ja_JP.UTF-8` is installed.
pub fn default_lang(
    inherited: impl Fn(&str) -> Option<OsString>,
    apple_locale: Option<&str>,
    locale_exists: impl Fn(&str) -> bool,
) -> Option<String> {
    if LOCALE_VARS
        .iter()
        .any(|k| inherited(k).is_some_and(|v| !v.is_empty()))
    {
        return None;
    }
    let candidate = apple_locale
        .map(|l| l.split('@').next().unwrap_or("").trim())
        .filter(|l| !l.is_empty())
        .map(|l| format!("{l}.UTF-8"));
    Some(match candidate {
        Some(name) if locale_exists(&name) => name,
        _ => FALLBACK_LANG.to_string(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn env(pairs: &'static [(&'static str, &'static str)]) -> impl Fn(&str) -> Option<OsString> {
        move |k| {
            pairs
                .iter()
                .find(|(n, _)| *n == k)
                .map(|(_, v)| OsString::from(*v))
        }
    }
    fn exists(names: &'static [&'static str]) -> impl Fn(&str) -> bool {
        move |n| names.contains(&n)
    }

    #[test]
    fn unset_environment_uses_the_apple_locale() {
        assert_eq!(
            default_lang(env(&[]), Some("ja_JP"), exists(&["ja_JP.UTF-8"])),
            Some("ja_JP.UTF-8".to_string())
        );
    }

    #[test]
    fn any_inherited_locale_variable_disables_it() {
        for var in ["LANG", "LC_ALL", "LC_CTYPE"] {
            let pairs: &'static [(&'static str, &'static str)] = match var {
                "LANG" => &[("LANG", "C")],
                "LC_ALL" => &[("LC_ALL", "C")],
                _ => &[("LC_CTYPE", "UTF-8")],
            };
            assert_eq!(
                default_lang(env(pairs), Some("ja_JP"), exists(&["ja_JP.UTF-8"])),
                None,
                "{var}"
            );
        }
    }

    #[test]
    fn empty_inherited_values_count_as_unset() {
        assert_eq!(
            default_lang(
                env(&[("LANG", ""), ("LC_ALL", "")]),
                Some("ja_JP"),
                exists(&["ja_JP.UTF-8"])
            ),
            Some("ja_JP.UTF-8".to_string())
        );
    }

    #[test]
    fn missing_locale_falls_back_to_en_us() {
        // English UI with the region set to Japan: en_JP.UTF-8 does not exist.
        assert_eq!(
            default_lang(
                env(&[]),
                Some("en_JP"),
                exists(&["ja_JP.UTF-8", "en_US.UTF-8"])
            ),
            Some(FALLBACK_LANG.to_string())
        );
    }

    #[test]
    fn calendar_and_other_keywords_are_dropped() {
        assert_eq!(
            default_lang(
                env(&[]),
                Some("ja_JP@calendar=japanese"),
                exists(&["ja_JP.UTF-8"])
            ),
            Some("ja_JP.UTF-8".to_string())
        );
    }

    #[test]
    fn absent_or_blank_apple_locale_falls_back_to_en_us() {
        for apple in [None, Some(""), Some("@calendar=gregorian")] {
            assert_eq!(
                default_lang(env(&[]), apple, exists(&["ja_JP.UTF-8"])),
                Some(FALLBACK_LANG.to_string()),
                "{apple:?}"
            );
        }
    }
}
