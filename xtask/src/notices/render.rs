//! Assembly of the notices file: the crates part followed by the bundled assets. The
//! same input gives the same bytes, because freshness is checked by byte comparison.

use std::path::Path;

use super::assets::{Asset, AssetList};

/// Append the bundled-asset sections to `crates_part`. The result uses LF only and ends
/// with exactly one newline.
pub fn render(crates_part: &str, list: &AssetList, root: &Path) -> Result<String, String> {
    let mut out = lf(crates_part).trim_end_matches('\n').to_string();
    out.push_str("\n\n## Bundled assets\n\n");
    out.push_str("Files that are not Rust crates but are compiled into or shipped with noriba.\n");
    for asset in &list.assets {
        push_asset(&mut out, asset, root)?;
    }
    // The list's own strings may carry CR (a TOML multi-line string in a CRLF checkout).
    Ok(lf(&out))
}

fn push_asset(out: &mut String, asset: &Asset, root: &Path) -> Result<(), String> {
    out.push_str(&format!("\n### {} {}\n\n", asset.name, asset.version));
    out.push_str(&format!("- Source: {}\n", asset.source));
    out.push_str(&format!("- License: {}", asset.license));
    if let Some(chosen) = &asset.chosen {
        out.push_str(&format!(" (used under {chosen})"));
    }
    let has = |os: &str| asset.ships_in.iter().any(|s| s == os);
    let ships_in = match (has("windows"), has("macos")) {
        (true, true) => "Windows and macOS",
        (true, false) => "Windows only",
        (false, true) => "macOS only",
        (false, false) => return Err(format!("asset {}: ships in no known OS", asset.name)),
    };
    out.push_str(&format!("\n- Ships in: {ships_in}\n"));
    if let Some(note) = &asset.note {
        out.push_str(&format!("- Note: {note}\n"));
    }
    for file in &asset.license_files {
        // Forward slashes on every OS, so both produce the same bytes.
        let shown = file.to_string_lossy().replace('\\', "/");
        let bytes =
            std::fs::read(root.join(file)).map_err(|e| format!("license file {shown}: {e}"))?;
        let text =
            String::from_utf8(bytes).map_err(|_| format!("license file {shown} is not UTF-8"))?;
        let text = lf(&text);
        let fence = fence_for(&text);
        out.push_str(&format!(
            "\nLicense text (`{shown}`):\n\n{fence}\n{}\n{fence}\n",
            text.trim_end()
        ));
    }
    Ok(())
}

fn lf(text: &str) -> String {
    text.replace("\r\n", "\n").replace('\r', "\n")
}

/// A backtick fence longer than any run of backticks in `text`, three at least.
fn fence_for(text: &str) -> String {
    let longest = text.split(|c| c != '`').map(str::len).max().unwrap_or(0);
    "`".repeat((longest + 1).max(3))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn asset(name: &str, ships_in: &[&str], files: &[&str]) -> Asset {
        Asset {
            name: name.into(),
            version: "1.0".into(),
            source: format!("https://example.com/{name}"),
            license: "MIT".into(),
            chosen: None,
            license_files: files.iter().map(Into::into).collect(),
            ships_in: ships_in.iter().map(|s| s.to_string()).collect(),
            note: None,
        }
    }

    fn list(assets: Vec<Asset>) -> AssetList {
        AssetList {
            allow: vec!["MIT".into()],
            assets,
        }
    }

    fn root(files: &[(&str, &[u8])]) -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap();
        for (path, text) in files {
            let path = dir.path().join(path);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, text).unwrap();
        }
        dir
    }

    #[test]
    fn renders_the_crates_part_then_each_asset_in_file_order() {
        let dir = root(&[("a/L1", b"first text\n"), ("a/L2", b"second text\n")]);
        let mut zed = asset("zed", &["windows"], &["a/L1", "a/L2"]);
        zed.license = "MPL-2.0 OR MIT".into();
        zed.chosen = Some("MIT".into());
        zed.note = Some("static library".into());
        let l = list(vec![
            zed,
            asset("mac", &["macos"], &["a/L2"]),
            asset("both", &["macos", "windows"], &["a/L1"]),
        ]);
        let expected = "\
# Notices

crates

## Bundled assets

Files that are not Rust crates but are compiled into or shipped with noriba.

### zed 1.0

- Source: https://example.com/zed
- License: MPL-2.0 OR MIT (used under MIT)
- Ships in: Windows only
- Note: static library

License text (`a/L1`):

```
first text
```

License text (`a/L2`):

```
second text
```

### mac 1.0

- Source: https://example.com/mac
- License: MIT
- Ships in: macOS only

License text (`a/L2`):

```
second text
```

### both 1.0

- Source: https://example.com/both
- License: MIT
- Ships in: Windows and macOS

License text (`a/L1`):

```
first text
```
";
        let out = render("# Notices\n\ncrates\n", &l, dir.path()).unwrap();
        assert_eq!(out, expected);
    }

    #[test]
    fn output_is_lf_only_ends_with_one_newline_and_repeats_byte_for_byte() {
        let dir = root(&[("L", b"one\r\ntwo  \r\n\r\n")]);
        let l = list(vec![asset("a", &["windows"], &["L"])]);
        let out = render("crates\r\nmore\r\n\r\n\r\n", &l, dir.path()).unwrap();
        assert!(
            out.starts_with("crates\nmore\n\n## Bundled assets\n"),
            "{out:?}"
        );
        assert!(out.contains("```\none\ntwo\n```\n"), "{out:?}");
        assert!(!out.contains('\r'));
        assert!(out.ends_with("```\n") && !out.ends_with("\n\n"), "{out:?}");
        assert_eq!(
            out,
            render("crates\r\nmore\r\n\r\n\r\n", &l, dir.path()).unwrap()
        );
    }

    #[test]
    fn backticks_in_a_license_text_get_a_longer_fence() {
        let dir = root(&[("L", b"a ```` b ``` c\n")]);
        let l = list(vec![asset("a", &["windows"], &["L"])]);
        let out = render("crates", &l, dir.path()).unwrap();
        assert!(out.contains("\n`````\na ```` b ``` c\n`````\n"), "{out:?}");
    }

    #[test]
    fn a_missing_or_non_utf8_license_file_is_an_error_naming_it() {
        let dir = root(&[("bad", b"\xff\xfe")]);
        for file in ["bad", "absent"] {
            let l = list(vec![asset("a", &["windows"], &[file])]);
            let err = render("crates", &l, dir.path()).unwrap_err();
            assert!(err.contains(file), "{err}");
        }
    }

    #[test]
    fn an_asset_shipping_in_no_known_os_is_an_error() {
        let dir = root(&[("L", b"text\n")]);
        let l = list(vec![asset("a", &["linux"], &["L"])]);
        let err = render("crates", &l, dir.path()).unwrap_err();
        assert!(err.contains("asset a: ships in no known OS"), "{err}");
    }

    #[test]
    fn cr_inside_the_lists_own_strings_is_normalised() {
        let dir = root(&[("L", b"text\n")]);
        let mut a = asset("a", &["windows"], &["L"]);
        a.source = "one\r\ntwo\rthree".into();
        let out = render("crates", &list(vec![a]), dir.path()).unwrap();
        assert!(out.contains("- Source: one\ntwo\nthree\n"), "{out:?}");
        assert!(!out.contains('\r'));
    }
}
