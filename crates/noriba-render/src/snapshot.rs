//! Pixel snapshot helpers for the mac.1b render-abstraction migration.
//!
//! Pure Rust (file IO only) so the format and comparison logic are unit
//! tested on every target. Images are BGRA8, row-major, tightly packed —
//! the layout `D2dBackend::read_back` returns. BMP is written by hand
//! (32-bit BI_RGB, top-down) so no image crate is needed and Windows'
//! built-in viewer opens the files.

use std::path::Path;
use std::time::Duration;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Image {
    pub width: u32,
    pub height: u32,
    /// BGRA8, row-major, `width * 4` bytes per row.
    pub bgra: Vec<u8>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DiffReport {
    pub differing_pixels: u64,
    /// Inclusive `(min_x, min_y, max_x, max_y)` of the differing pixels.
    pub bbox: Option<(u32, u32, u32, u32)>,
}

const FILE_HEADER: usize = 14;
const INFO_HEADER: usize = 40;

pub fn write_bmp(path: &Path, image: &Image) -> std::io::Result<()> {
    let pixel_bytes = image.bgra.len();
    let mut out = Vec::with_capacity(FILE_HEADER + INFO_HEADER + pixel_bytes);
    let file_size = (FILE_HEADER + INFO_HEADER + pixel_bytes) as u32;
    out.extend_from_slice(b"BM");
    out.extend_from_slice(&file_size.to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes()); // reserved
    out.extend_from_slice(&((FILE_HEADER + INFO_HEADER) as u32).to_le_bytes());
    out.extend_from_slice(&(INFO_HEADER as u32).to_le_bytes());
    out.extend_from_slice(&(image.width as i32).to_le_bytes());
    // Negative height = top-down rows, matching the BGRA buffer order.
    out.extend_from_slice(&(-(image.height as i32)).to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes()); // planes
    out.extend_from_slice(&32u16.to_le_bytes()); // bpp
    out.extend_from_slice(&0u32.to_le_bytes()); // BI_RGB
    out.extend_from_slice(&(pixel_bytes as u32).to_le_bytes());
    out.extend_from_slice(&2835i32.to_le_bytes()); // 72 DPI
    out.extend_from_slice(&2835i32.to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes());
    out.extend_from_slice(&image.bgra);
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    std::fs::write(path, out)
}

/// Reads back only the exact layout `write_bmp` produces.
pub fn read_bmp(path: &Path) -> std::io::Result<Image> {
    let bytes = std::fs::read(path)?;
    let bad = |m: &str| std::io::Error::new(std::io::ErrorKind::InvalidData, m.to_string());
    if bytes.len() < FILE_HEADER + INFO_HEADER || &bytes[0..2] != b"BM" {
        return Err(bad("not a BMP written by write_bmp"));
    }
    let u32_at = |o: usize| u32::from_le_bytes(bytes[o..o + 4].try_into().unwrap());
    let i32_at = |o: usize| i32::from_le_bytes(bytes[o..o + 4].try_into().unwrap());
    let offset = u32_at(10) as usize;
    let width = i32_at(18);
    let height = i32_at(22);
    let bpp = u16::from_le_bytes(bytes[28..30].try_into().unwrap());
    if width <= 0 || height >= 0 || bpp != 32 {
        return Err(bad("unsupported BMP layout (expect 32bpp top-down)"));
    }
    let (w, h) = (width as u32, (-height) as u32);
    let len = w
        .checked_mul(h)
        .and_then(|px| px.checked_mul(4))
        .ok_or_else(|| bad("buffer size overflow"))? as usize;
    let bgra = bytes
        .get(offset..offset + len)
        .ok_or_else(|| bad("truncated pixel data"))?
        .to_vec();
    Ok(Image {
        width: w,
        height: h,
        bgra,
    })
}

pub fn compare(expected: &Image, actual: &Image) -> Result<DiffReport, String> {
    if expected.width != actual.width || expected.height != actual.height {
        return Err(format!(
            "size mismatch: expected {}x{}, actual {}x{}",
            expected.width, expected.height, actual.width, actual.height
        ));
    }
    let mut differing = 0u64;
    let mut bbox: Option<(u32, u32, u32, u32)> = None;
    for (i, (e, a)) in expected
        .bgra
        .as_chunks::<4>()
        .0
        .iter()
        .zip(actual.bgra.as_chunks::<4>().0.iter())
        .enumerate()
    {
        if e != a {
            differing += 1;
            let x = (i as u32) % expected.width;
            let y = (i as u32) / expected.width;
            bbox = Some(match bbox {
                None => (x, y, x, y),
                Some((x0, y0, x1, y1)) => (x0.min(x), y0.min(y), x1.max(x), y1.max(y)),
            });
        }
    }
    Ok(DiffReport {
        differing_pixels: differing,
        bbox,
    })
}

/// Differences in opaque red over a dimmed copy of `expected`.
pub fn write_diff_bmp(path: &Path, expected: &Image, actual: &Image) -> std::io::Result<()> {
    let mut bgra = Vec::with_capacity(expected.bgra.len());
    for (e, a) in expected
        .bgra
        .as_chunks::<4>()
        .0
        .iter()
        .zip(actual.bgra.as_chunks::<4>().0.iter())
    {
        if e == a {
            bgra.extend_from_slice(&[e[0] / 3, e[1] / 3, e[2] / 3, 255]);
        } else {
            bgra.extend_from_slice(&[0, 0, 255, 255]);
        }
    }
    write_bmp(
        path,
        &Image {
            width: expected.width,
            height: expected.height,
            bgra,
        },
    )
}

pub fn median(samples: &mut [Duration]) -> Duration {
    if samples.is_empty() {
        return Duration::ZERO;
    }
    samples.sort();
    samples[samples.len() / 2]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn img(w: u32, h: u32, fill: [u8; 4]) -> Image {
        Image {
            width: w,
            height: h,
            bgra: fill.repeat((w * h) as usize),
        }
    }

    #[test]
    fn bmp_round_trips_bytes_exactly() {
        let dir = std::env::temp_dir().join("noriba-snapshot-rt");
        let mut a = img(3, 2, [1, 2, 3, 255]);
        a.bgra[4] = 9; // make it non-uniform
        let path = dir.join("rt.bmp");
        write_bmp(&path, &a).unwrap();
        let b = read_bmp(&path).unwrap();
        assert_eq!(a, b);
    }

    #[test]
    fn compare_identical_reports_zero() {
        let a = img(4, 4, [10, 20, 30, 255]);
        let r = compare(&a, &a.clone()).unwrap();
        assert_eq!(r.differing_pixels, 0);
        assert_eq!(r.bbox, None);
    }

    #[test]
    fn compare_counts_and_bounds_differences() {
        let a = img(4, 4, [0, 0, 0, 255]);
        let mut b = a.clone();
        let (x, y) = (2usize, 1usize);
        let i = (y * 4 + x) * 4;
        b.bgra[i] = 1;
        let r = compare(&a, &b).unwrap();
        assert_eq!(r.differing_pixels, 1);
        assert_eq!(r.bbox, Some((2, 1, 2, 1)));
    }

    #[test]
    fn compare_rejects_size_mismatch() {
        assert!(compare(&img(2, 2, [0; 4]), &img(3, 2, [0; 4])).is_err());
    }

    #[test]
    fn median_of_odd_and_even() {
        use std::time::Duration;
        let ms = |v: u64| Duration::from_millis(v);
        assert_eq!(median(&mut [ms(3), ms(1), ms(2)]), ms(2));
        assert_eq!(median(&mut [ms(4), ms(1), ms(3), ms(2)]), ms(3));
    }
}
