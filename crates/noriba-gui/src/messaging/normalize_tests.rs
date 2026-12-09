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
