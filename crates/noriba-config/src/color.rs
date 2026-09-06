use serde::de::{Deserializer, Error as _};
use serde::ser::Serializer;
use serde::{Deserialize, Serialize};

/// 24-bit RGB triple. Serialised as a `#rrggbb` (or `#rgb`) hex string in
/// TOML so themes read the way people write them in editors and readmes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RgbColor(pub u8, pub u8, pub u8);

impl RgbColor {
    pub const fn new(r: u8, g: u8, b: u8) -> Self {
        Self(r, g, b)
    }
}

impl Serialize for RgbColor {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let s = format!("#{:02x}{:02x}{:02x}", self.0, self.1, self.2);
        serializer.serialize_str(&s)
    }
}

impl<'de> Deserialize<'de> for RgbColor {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let raw: String = String::deserialize(deserializer)?;
        parse_hex(&raw).ok_or_else(|| {
            D::Error::custom(format!(
                "invalid color `{}`: expected `#rgb` or `#rrggbb`",
                raw
            ))
        })
    }
}

/// Parse a `#rgb` or `#rrggbb` string into an RgbColor. Case-insensitive.
/// Returns `None` for any other shape so the deserializer can produce a
/// helpful error rather than silently mangling input.
fn parse_hex(s: &str) -> Option<RgbColor> {
    let hex = s.strip_prefix('#')?;
    match hex.len() {
        3 => {
            // `#rgb` expands each nibble by repeating it: `#abc` -> `#aabbcc`.
            let r = hex_digit(hex.as_bytes()[0])?;
            let g = hex_digit(hex.as_bytes()[1])?;
            let b = hex_digit(hex.as_bytes()[2])?;
            Some(RgbColor(r * 0x11, g * 0x11, b * 0x11))
        }
        6 => {
            let r = u8::from_str_radix(&hex[0..2], 16).ok()?;
            let g = u8::from_str_radix(&hex[2..4], 16).ok()?;
            let b = u8::from_str_radix(&hex[4..6], 16).ok()?;
            Some(RgbColor(r, g, b))
        }
        _ => None,
    }
}

fn hex_digit(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        b'A'..=b'F' => Some(b - b'A' + 10),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Debug, Deserialize, Serialize)]
    struct Wrap {
        c: RgbColor,
    }

    #[test]
    fn six_digit_hex_parses() {
        let w: Wrap = toml::from_str(r##"c = "#12ab34""##).unwrap();
        assert_eq!(w.c, RgbColor(0x12, 0xab, 0x34));
    }

    #[test]
    fn three_digit_hex_expands_each_nibble() {
        let w: Wrap = toml::from_str(r##"c = "#abc""##).unwrap();
        assert_eq!(w.c, RgbColor(0xaa, 0xbb, 0xcc));
    }

    #[test]
    fn uppercase_hex_is_accepted() {
        let w: Wrap = toml::from_str(r##"c = "#FFAA00""##).unwrap();
        assert_eq!(w.c, RgbColor(0xff, 0xaa, 0x00));
    }

    #[test]
    fn missing_hash_prefix_is_rejected() {
        let err = toml::from_str::<Wrap>(r##"c = "12ab34""##).unwrap_err();
        assert!(err.to_string().contains("invalid color"));
    }

    #[test]
    fn wrong_length_hex_is_rejected() {
        assert!(toml::from_str::<Wrap>(r##"c = "#1234""##).is_err());
        assert!(toml::from_str::<Wrap>(r##"c = "#12""##).is_err());
    }

    #[test]
    fn non_hex_character_is_rejected() {
        assert!(toml::from_str::<Wrap>(r##"c = "#12gg34""##).is_err());
    }

    #[test]
    fn round_trip_serialises_lowercase_six_digit() {
        let w = Wrap {
            c: RgbColor(0x0a, 0xff, 0x10),
        };
        let s = toml::to_string(&w).unwrap();
        assert!(s.contains(r##"c = "#0aff10""##));
    }
}
