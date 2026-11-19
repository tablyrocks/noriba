//! #158: `docs/guide/tools/status_colors.json` feeds the theme guide's status
//! swatches; it must equal `Palette::for_theme` for all 26 themes, so a palette
//! tweak cannot leave the guide stale. Regenerate the JSON from the palette
//! (and the guide swatches) when this fails.

use std::collections::BTreeMap;

use noriba_config::{AppTheme, ThemeConcept, ThemeMode};
use noriba_gallery::tokens::{Palette, Rgb};

type Colors = BTreeMap<String, BTreeMap<String, String>>;
/// One palette token: its name and how to read it.
type Token = (&'static str, fn(&Palette) -> Rgb);

/// The tokens the guide shows, read from the palette.
const TOKENS: [Token; 8] = [
    ("attention", |p| p.attention),
    ("attention_on_header", |p| p.attention_on_header),
    ("status_running", |p| p.status_running),
    ("status_success", |p| p.status_success),
    ("status_failed", |p| p.status_failed),
    ("status_running_on_header", |p| p.status_running_on_header),
    ("status_success_on_header", |p| p.status_success_on_header),
    ("status_failed_on_header", |p| p.status_failed_on_header),
];

fn hex(c: Rgb) -> String {
    format!("#{:02X}{:02X}{:02X}", c.r, c.g, c.b)
}

fn from_palette() -> Colors {
    let mut out = Colors::new();
    for concept in ThemeConcept::ALL {
        for mode in [ThemeMode::Light, ThemeMode::Dark] {
            let p = Palette::for_theme(AppTheme { concept, mode });
            let key = format!("{}-{}", concept.id(), mode.id());
            let tokens = TOKENS
                .iter()
                .map(|(name, token)| (name.to_string(), hex(token(&p))))
                .collect();
            out.insert(key, tokens);
        }
    }
    out
}

/// The JSON is two levels of `"key": ...` lines (as `json.dump(indent=2)`
/// writes it); a line-based read keeps the gallery free of a JSON dependency.
fn from_json(text: &str) -> Colors {
    let mut out = Colors::new();
    let mut theme: Option<String> = None;
    for line in text.lines().map(str::trim) {
        let Some(rest) = line.strip_prefix('"') else {
            continue;
        };
        let (key, value) = rest.split_once("\":").expect("a `\"key\": value` line");
        let value = value.trim().trim_end_matches(',');
        if value == "{" {
            theme = Some(key.to_string());
            out.insert(key.to_string(), BTreeMap::new());
        } else {
            let theme = theme.as_ref().expect("a token inside a theme");
            out.get_mut(theme)
                .unwrap()
                .insert(key.to_string(), value.trim_matches('"').to_string());
        }
    }
    out
}

#[test]
fn guide_status_colors_match_the_palette_for_every_theme() {
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../docs/guide/tools/status_colors.json"
    );
    let text = std::fs::read_to_string(path).expect("status_colors.json");
    let json = from_json(&text);
    let palette = from_palette();
    assert_eq!(json.len(), 26, "one entry per theme");
    assert_eq!(
        json, palette,
        "status_colors.json is stale: regenerate it from Palette::for_theme"
    );
}

#[test]
fn the_reader_sees_a_changed_color() {
    let text = "{\n  \"sky-light\": {\n    \"attention\": \"#9E5E00\",\n    \"status_running\": \"#1F63F7\"\n  }\n}\n";
    let json = from_json(text);
    assert_eq!(json["sky-light"]["attention"], "#9E5E00");
    assert_eq!(json["sky-light"]["status_running"], "#1F63F7");
    assert_eq!(json["sky-light"].len(), 2);
}
