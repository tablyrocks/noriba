//! Pins `noriba_config::passcode_policy` (which cannot depend on
//! `noriba-messaging`) to the normalization `noriba-messaging` really applies,
//! so a typed passcode is checked in exactly the form the key is derived from.

use noriba_config::passcode_policy::{key_form, names_collide};
use noriba_messaging::crypto::normalize_secret_input;

const INPUTS: &[&str] = &[
    "plain-ascii-9",
    "  leading and trailing  ",
    "\u{3000}full width space\u{3000}",
    "\t\ttabs and\nnewlines\r\n",
    "Cafe\u{301}",
    "Caf\u{e9}",
    "プロジェクト",
    "フ\u{3099}ロジェクト",
    "ハ\u{309A}スコード",
    "",
    "     ",
    "MiXeD CaSe KeEpS Case",
    "inner  double  spaces",
];

#[test]
fn key_form_equals_normalize_secret_input() {
    for x in INPUTS {
        assert_eq!(key_form(x), normalize_secret_input(x), "input {x:?}");
    }
}

#[test]
fn neither_form_folds_case() {
    assert_eq!(key_form("AbC"), "AbC");
    assert_eq!(normalize_secret_input("AbC"), "AbC");
}

#[test]
fn names_collide_agrees_with_the_lowercased_normalization() {
    let pairs = [
        ("Noriba", " noriba "),
        ("Café", "Cafe\u{301}"),
        ("プロジェクト", "フ\u{3099}ロジェクト"),
        ("alpha", "beta"),
        ("", "   "),
        ("ＡＢＣ", "abc"),
        ("Straße", "STRASSE"),
    ];
    for (a, b) in pairs {
        let expected =
            normalize_secret_input(a).to_lowercase() == normalize_secret_input(b).to_lowercase();
        assert_eq!(names_collide(a, b), expected, "{a:?} vs {b:?}");
    }
}

#[test]
fn a_japanese_nfd_pair_collides_and_a_different_kana_does_not() {
    // フ + U+3099 composes to ブ (not プ), so this pair names different projects.
    let (a, b) = ("プロジェクト", "フ\u{3099}ロジェクト");
    assert!(!names_collide(a, b));
    assert_ne!(key_form(a), key_form(b));
    assert_ne!(normalize_secret_input(a), normalize_secret_input(b));

    // ジ = シ + U+3099 and プ = フ + U+309A: the same names in NFD.
    for nfd in ["プロシ\u{3099}ェクト", "フ\u{309A}ロジェクト"] {
        assert!(names_collide("プロジェクト", nfd), "{nfd:?}");
        assert_eq!(key_form("プロジェクト"), key_form(nfd));
        assert_eq!(
            normalize_secret_input("プロジェクト"),
            normalize_secret_input(nfd)
        );
    }
}

/// #357 nit: NFC can grow the text (U+0344 is 2 bytes and becomes 4, U+FB2A 3 bytes and becomes 6), so both
/// forms reserve three times the input at once and never regrow, which would leave an unwiped partial copy.
#[test]
fn both_forms_reserve_for_the_growth_of_nfc_up_front() {
    for x in ["\u{0344}\u{0344}\u{0344}", "\u{FB2A}\u{FB2A}", "plain"] {
        let (k, n) = (key_form(x), normalize_secret_input(x));
        assert!(k.capacity() >= x.len() * 3, "key_form {x:?}");
        assert!(n.capacity() >= x.len() * 3, "normalize {x:?}");
        assert_eq!(k, n);
    }
}
