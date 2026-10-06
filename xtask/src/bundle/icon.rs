//! `Contents/Resources/noriba.icns` from the 1024 px master (spec §1.2).

/// `(pixels, file name)` for every slot `iconutil -c icns` expects in an
/// `.iconset` directory.
pub const ICON_SIZES: [(u32, &str); 10] = [
    (16, "icon_16x16.png"),
    (32, "icon_16x16@2x.png"),
    (32, "icon_32x32.png"),
    (64, "icon_32x32@2x.png"),
    (128, "icon_128x128.png"),
    (256, "icon_128x128@2x.png"),
    (256, "icon_256x256.png"),
    (512, "icon_256x256@2x.png"),
    (512, "icon_512x512.png"),
    (1024, "icon_512x512@2x.png"),
];

/// Scale `png` into an `.iconset` under `work` with `sips` and convert it
/// to `icns` with `iconutil`.
#[cfg(target_os = "macos")]
pub fn make_icns(
    png: &std::path::Path,
    icns: &std::path::Path,
    work: &std::path::Path,
) -> Result<(), String> {
    use crate::exec::Cmd;
    let set = work.join("noriba.iconset");
    std::fs::create_dir_all(&set).map_err(|e| format!("create {}: {e}", set.display()))?;
    for (px, name) in ICON_SIZES {
        super::sign::tool(
            Cmd::new("sips")
                .args(["-z", &px.to_string(), &px.to_string()])
                .arg(png.to_string_lossy())
                .arg("--out")
                .arg(set.join(name).to_string_lossy()),
        )?;
    }
    super::sign::tool(
        Cmd::new("iconutil")
            .args(["-c", "icns"])
            .arg(set.to_string_lossy())
            .arg("-o")
            .arg(icns.to_string_lossy()),
    )?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn icon_sizes_cover_every_iconutil_slot() {
        let names: Vec<&str> = ICON_SIZES.iter().map(|(_, n)| *n).collect();
        for base in [16, 32, 128, 256, 512] {
            let one = format!("icon_{base}x{base}.png");
            let two = format!("icon_{base}x{base}@2x.png");
            let px1 = ICON_SIZES.iter().find(|(_, n)| *n == one).map(|(p, _)| *p);
            let px2 = ICON_SIZES.iter().find(|(_, n)| *n == two).map(|(p, _)| *p);
            assert_eq!(px1, Some(base), "{one}");
            assert_eq!(px2, Some(base * 2), "{two}");
        }
        assert_eq!(names.len(), 10);
    }
}
