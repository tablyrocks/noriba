use super::*;

#[test]
fn empty_and_blank_passcodes_mean_no_passcode() {
    assert_eq!(check("", "noriba"), Ok(PolicyVerdict::NoPasscode));
    assert_eq!(
        check("   \t\u{3000} ", "noriba"),
        Ok(PolicyVerdict::NoPasscode)
    );
}

#[test]
fn nine_characters_are_too_short_and_ten_pass() {
    assert_eq!(check("zq7!vk2#m", "noriba"), Err(PolicyError::TooShort));
    assert_eq!(check("zq7!vk2#mX", "noriba"), Ok(PolicyVerdict::Ok));
}

#[test]
fn a_listed_word_in_another_case_is_common() {
    assert!(blocklist().contains("qwertyuiop"));
    assert_eq!(check("qwertyuiop", "noriba"), Err(PolicyError::Common));
    assert_eq!(check("QwertyUIOP", "noriba"), Err(PolicyError::Common));
    assert_eq!(check("  QWERTYUIOP  ", "noriba"), Err(PolicyError::Common));
}

#[test]
fn a_passcode_containing_a_long_project_name_is_refused() {
    assert_eq!(
        check("my-noriba-key-77", "noriba"),
        Err(PolicyError::ContainsProjectName)
    );
    assert_eq!(
        check("my-NORIBA-key-77", "noriba"),
        Err(PolicyError::ContainsProjectName)
    );
    assert_eq!(
        check("my-noriba-key-77", " NORIBA "),
        Err(PolicyError::ContainsProjectName)
    );
    // NFD project name against an NFC passcode (and the reverse).
    assert_eq!(
        check("xx-caf\u{e9}-zz-91", "cafe\u{301}"),
        Err(PolicyError::ContainsProjectName)
    );
    assert_eq!(
        check("xx-cafe\u{301}-zz-91", "CAF\u{c9}"),
        Err(PolicyError::ContainsProjectName)
    );
}

#[test]
fn a_short_project_name_may_be_contained() {
    assert_eq!(check("my-abc-key-7731", "abc"), Ok(PolicyVerdict::Ok));
    assert_eq!(check("my-abc-key-7731", "  abc  "), Ok(PolicyVerdict::Ok));
}

#[test]
fn a_four_character_project_name_is_checked() {
    assert_eq!(
        check("my-abcd-key-7731", "abcd"),
        Err(PolicyError::ContainsProjectName)
    );
}

#[test]
fn length_is_counted_after_trimming() {
    assert_eq!(check(" 123456789 ", "noriba"), Err(PolicyError::TooShort));
    assert_eq!(check(" zq7!vk2#mX ", "noriba"), Ok(PolicyVerdict::Ok));
}

#[test]
fn length_is_counted_on_the_nfc_form() {
    // Ten NFC scalars; the NFD form has 14 and must not change the verdict.
    let ten_nfc = "\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}z7!q2";
    assert_eq!(ten_nfc.chars().count(), 10);
    let nfd: String = ten_nfc.replace('\u{e9}', "e\u{301}");
    assert!(nfd.chars().count() > 10);
    assert_eq!(check(ten_nfc, "noriba"), Ok(PolicyVerdict::Ok));
    assert_eq!(check(&nfd, "noriba"), Ok(PolicyVerdict::Ok));
    // Nine NFC scalars whose NFD form has more than ten scalars stay too short.
    let nine_nfc = "\u{e9}\u{e9}\u{e9}\u{e9}z7!q2";
    assert_eq!(nine_nfc.chars().count(), 9);
    let nine_nfd: String = nine_nfc.replace('\u{e9}', "e\u{301}");
    assert!(nine_nfd.chars().count() > 10);
    assert_eq!(check(nine_nfc, "noriba"), Err(PolicyError::TooShort));
    assert_eq!(check(&nine_nfd, "noriba"), Err(PolicyError::TooShort));
}

#[test]
fn too_short_wins_over_common_and_project_name() {
    // "noriba" is shorter than the floor: TooShort comes first.
    assert_eq!(check("noriba-12", "noriba"), Err(PolicyError::TooShort));
}

#[test]
fn key_form_trims_and_normalizes_without_case_folding() {
    assert_eq!(key_form(" a b\u{3000}"), "a b");
    assert_eq!(key_form("Cafe\u{301}"), "Caf\u{e9}");
    assert_eq!(comparison_form(" CAFE\u{301} "), "caf\u{e9}");
}

#[test]
fn names_collide_on_the_comparison_form() {
    assert!(names_collide("Caf\u{e9}", " CAFE\u{301} "));
    assert!(names_collide("Cafe\u{301}", " CAF\u{c9}"));
    assert!(!names_collide("alpha", "beta"));
    assert!(!names_collide("cafe", "caf\u{e9}"));
}

#[test]
fn the_blocklist_is_well_formed() {
    let text = include_str!("passcode_blocklist.txt");
    let header_kept: usize = text
        .lines()
        .find_map(|l| l.strip_prefix("# Kept: "))
        .expect("header carries the kept count")
        .parse()
        .unwrap();
    let entries: Vec<&str> = text.lines().filter(|l| !l.starts_with('#')).collect();
    assert_eq!(entries.len(), header_kept);
    let mut seen = std::collections::HashSet::new();
    for e in &entries {
        assert!(!e.is_empty(), "blank line");
        assert!(e.chars().count() >= 10, "short entry {e:?}");
        assert_eq!(comparison_form(e), *e, "entry not in comparison form {e:?}");
        assert!(seen.insert(*e), "duplicate {e:?}");
        assert!(!e.starts_with('#'), "header-like entry {e:?}");
        assert!(
            !e.chars().any(|c| c.is_control() || is_format_char(c)),
            "control or format char in {e:?}"
        );
    }
    assert_eq!(blocklist().len(), header_kept);
}

/// The Unicode general category Cf characters a pasted list is most likely to
/// carry (zero-width, bidi controls, word joiners, BOM, soft hyphen).
fn is_format_char(c: char) -> bool {
    matches!(c, '\u{ad}' | '\u{200b}'..='\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2060}'..='\u{2064}' | '\u{feff}')
}

#[test]
fn the_alphabet_has_32_distinct_symbols_without_confusable_ones() {
    assert_eq!(PASSCODE_ALPHABET.len(), 32);
    let distinct: HashSet<u8> = PASSCODE_ALPHABET.iter().copied().collect();
    assert_eq!(distinct.len(), 32);
    for c in *b"0o1l" {
        assert!(!PASSCODE_ALPHABET.contains(&c));
    }
    assert!(
        PASSCODE_ALPHABET
            .iter()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit())
    );
}

#[test]
fn a_generated_passcode_is_four_hyphenated_groups_of_five() {
    let p = generate_passcode();
    assert_eq!(p.len(), 23);
    for (i, b) in p.bytes().enumerate() {
        if i == 5 || i == 11 || i == 17 {
            assert_eq!(b, b'-', "index {i}");
        } else {
            assert!(PASSCODE_ALPHABET.contains(&b), "index {i}: {}", b as char);
        }
    }
}

#[test]
fn generated_passcodes_pass_the_policy_differ_and_cover_the_alphabet() {
    let mut seen = HashSet::new();
    let mut codes = HashSet::new();
    for _ in 0..1000 {
        let p = generate_passcode();
        assert_eq!(check(&p, ""), Ok(PolicyVerdict::Ok), "{}", p.as_str());
        seen.extend(p.bytes().filter(|b| *b != b'-'));
        codes.insert(p.to_string());
    }
    assert_eq!(codes.len(), 1000);
    assert_eq!(seen.len(), 32);
}

#[test]
fn two_generated_passcodes_differ() {
    assert_ne!(*generate_passcode(), *generate_passcode());
}
