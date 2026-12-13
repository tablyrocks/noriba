//! `Contents/Info.plist` for noriba.app (spec §1.3).

use std::path::Path;

pub const BUNDLE_ID: &str = "rocks.tably.noriba";

/// `noriba-gui`'s `[package] version`, the version the app reports.
pub fn read_gui_version(root: &Path) -> Result<String, String> {
    let path = root.join("crates").join("noriba-gui").join("Cargo.toml");
    let text = std::fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?;
    let doc: toml::Value = toml::from_str(&text).map_err(|e| format!("{}: {e}", path.display()))?;
    doc.get("package")
        .and_then(|p| p.get("version"))
        .and_then(|v| v.as_str())
        .map(str::to_string)
        .ok_or_else(|| format!("{}: no [package] version", path.display()))
}

/// Apple wants `CFBundleShortVersionString` / `CFBundleVersion` to be
/// period-separated integers, so a semver pre-release or build suffix
/// is dropped (`0.5.0-rc.1` -> `0.5.0`).
pub fn bundle_version(cargo_version: &str) -> String {
    cargo_version
        .split(['-', '+'])
        .next()
        .unwrap_or(cargo_version)
        .to_string()
}

fn xml_escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

/// The whole `Info.plist` document for `version` (already passed through
/// `bundle_version` by the caller).
pub fn info_plist(version: &str) -> String {
    let v = xml_escape(version);
    let entries: [(&str, String); 15] = [
        (
            "CFBundleIdentifier",
            format!("<string>{BUNDLE_ID}</string>"),
        ),
        ("CFBundleName", "<string>noriba</string>".into()),
        ("CFBundleExecutable", "<string>noriba</string>".into()),
        ("CFBundlePackageType", "<string>APPL</string>".into()),
        (
            "CFBundleShortVersionString",
            format!("<string>{v}</string>"),
        ),
        ("CFBundleVersion", format!("<string>{v}</string>")),
        ("CFBundleIconFile", "<string>noriba</string>".into()),
        (
            "CFBundleInfoDictionaryVersion",
            "<string>6.0</string>".into(),
        ),
        ("LSMinimumSystemVersion", "<string>14.0</string>".into()),
        (
            "LSApplicationCategoryType",
            "<string>public.app-category.developer-tools</string>".into(),
        ),
        ("NSHighResolutionCapable", "<true/>".into()),
        ("NSPrincipalClass", "<string>NSApplication</string>".into()),
        (
            "NSHumanReadableCopyright",
            "<string>Copyright © 2026 Yoichiro Tanaka</string>".into(),
        ),
        // Without these macOS drops the messaging mDNS multicast silently and gives no clear prompt (#373).
        (
            "NSLocalNetworkUsageDescription",
            "<string>noriba finds and messages terminals of the same project on the local network.</string>"
                .into(),
        ),
        (
            "NSBonjourServices",
            "<array>\n        <string>_noriba._tcp</string>\n    </array>".into(),
        ),
    ];
    let mut out = String::from(concat!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n",
        "<!DOCTYPE plist PUBLIC \"-//Apple//DTD PLIST 1.0//EN\" \"http://www.apple.com/DTDs/PropertyList-1.0.dtd\">\n",
        "<plist version=\"1.0\">\n<dict>\n",
    ));
    for (key, value) in entries {
        out.push_str(&format!("    <key>{key}</key>\n    {value}\n"));
    }
    out.push_str("</dict>\n</plist>\n");
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bundle_version_strips_prerelease_and_build_metadata() {
        assert_eq!(bundle_version("0.4.24"), "0.4.24");
        assert_eq!(bundle_version("0.5.0-rc.1"), "0.5.0");
        assert_eq!(bundle_version("0.5.0+build.7"), "0.5.0");
    }

    #[test]
    fn info_plist_has_every_required_key() {
        let p = info_plist("0.4.24");
        for (key, value) in [
            ("CFBundleIdentifier", "<string>rocks.tably.noriba</string>"),
            ("CFBundleName", "<string>noriba</string>"),
            ("CFBundleExecutable", "<string>noriba</string>"),
            ("CFBundlePackageType", "<string>APPL</string>"),
            ("CFBundleShortVersionString", "<string>0.4.24</string>"),
            ("CFBundleVersion", "<string>0.4.24</string>"),
            ("CFBundleIconFile", "<string>noriba</string>"),
            ("CFBundleInfoDictionaryVersion", "<string>6.0</string>"),
            ("LSMinimumSystemVersion", "<string>14.0</string>"),
            (
                "LSApplicationCategoryType",
                "<string>public.app-category.developer-tools</string>",
            ),
            ("NSHighResolutionCapable", "<true/>"),
            ("NSPrincipalClass", "<string>NSApplication</string>"),
            (
                "NSHumanReadableCopyright",
                "<string>Copyright © 2026 Yoichiro Tanaka</string>",
            ),
            (
                "NSLocalNetworkUsageDescription",
                "<string>noriba finds and messages terminals of the same project on the local network.</string>",
            ),
            (
                "NSBonjourServices",
                "<array>\n        <string>_noriba._tcp</string>\n    </array>",
            ),
        ] {
            let needle = format!("<key>{key}</key>\n    {value}");
            assert!(p.contains(&needle), "missing {needle}\n{p}");
        }
        assert!(p.starts_with("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n"));
        assert!(p.trim_end().ends_with("</plist>"));
    }

    #[test]
    fn info_plist_escapes_xml_in_the_version() {
        let p = info_plist("1.0<&>");
        assert!(p.contains("<string>1.0&lt;&amp;&gt;</string>"), "{p}");
    }

    #[test]
    fn read_gui_version_reads_the_package_version() {
        let dir = tempfile::tempdir().unwrap();
        let gui = dir.path().join("crates").join("noriba-gui");
        std::fs::create_dir_all(&gui).unwrap();
        std::fs::write(
            gui.join("Cargo.toml"),
            "[package]\nname = \"noriba-gui\"\nversion = \"0.4.24\"\n",
        )
        .unwrap();
        assert_eq!(read_gui_version(dir.path()).unwrap(), "0.4.24");
    }

    #[test]
    fn read_gui_version_of_the_real_repo_is_a_version() {
        let v = read_gui_version(&crate::repo_root()).unwrap();
        assert!(v.split('.').count() >= 3, "{v}");
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn info_plist_passes_plutil_lint() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("Info.plist");
        std::fs::write(&path, info_plist("0.4.24")).unwrap();
        let out = std::process::Command::new("plutil")
            .arg("-lint")
            .arg(&path)
            .output()
            .unwrap();
        assert!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stdout)
        );
    }
}
