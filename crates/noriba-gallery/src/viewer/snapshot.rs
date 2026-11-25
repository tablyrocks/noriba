//! Offscreen pixel snapshots of the gallery viewer pages plus two
//! harness-only scenes (spinner, raw grid) for the mac.1b migration gate.
//! The scene list is data: later tasks change how a scene is drawn, never
//! which scenes exist (spec §7.2).

use std::path::Path;
use std::time::Duration;

use anyhow::{Context, Result};
use noriba_config::{FontConfig, ThemeConfig};
use noriba_render::grid::CompositionView;
use noriba_render::snapshot::{self, Image};
use noriba_render::{Canvas, Color, GridPainter, RenderBackend};
use noriba_terminal::{CursorStyle, Row, Terminal};

use crate::primitives::{ElevationShadow, Spinner};
use crate::tokens::{Elevation, Palette};
use crate::ui_fonts::UiFonts;

/// The offscreen entry both backends provide (v0.4.18 spec §3.6).
pub trait OffscreenBackend: RenderBackend {
    fn render_offscreen_dyn(
        &mut self,
        width_px: u32,
        height_px: u32,
        scale: f32,
        f: &mut dyn FnMut(&mut dyn Canvas),
    ) -> Result<(Vec<u8>, Duration), noriba_render::RenderError>;
}

#[cfg(target_os = "windows")]
impl OffscreenBackend for noriba_render::d2d::D2dBackend {
    fn render_offscreen_dyn(
        &mut self,
        w: u32,
        h: u32,
        scale: f32,
        f: &mut dyn FnMut(&mut dyn Canvas),
    ) -> Result<(Vec<u8>, Duration), noriba_render::RenderError> {
        self.render_offscreen(w, h, scale, |c| f(c))
    }
}

#[cfg(target_os = "macos")]
impl OffscreenBackend for noriba_render::metal::MetalBackend {
    fn render_offscreen_dyn(
        &mut self,
        w: u32,
        h: u32,
        scale: f32,
        f: &mut dyn FnMut(&mut dyn Canvas),
    ) -> Result<(Vec<u8>, Duration), noriba_render::RenderError> {
        self.render_offscreen(w, h, scale, |c| f(c))
    }
}

/// One backend per scale, built the way each OS's gallery viewer builds it.
#[cfg(target_os = "windows")]
fn new_backend(scale: f32) -> Result<noriba_render::d2d::D2dBackend> {
    noriba_render::d2d::D2dBackend::new_offscreen(1, 1, scale).context("D2dBackend::new_offscreen")
}

#[cfg(target_os = "macos")]
fn new_backend(scale: f32) -> Result<noriba_render::metal::MetalBackend> {
    let mut backend =
        noriba_render::metal::MetalBackend::new(objc2_quartz_core::CAMetalLayer::new())
            .map_err(|e| anyhow::anyhow!("MetalBackend::new: {e:?}"))?;
    backend
        .set_dpi(scale)
        .map_err(|e| anyhow::anyhow!("set_dpi: {e:?}"))?;
    Ok(backend)
}

#[cfg(target_os = "windows")]
pub const SCALES: [f32; 2] = [1.0, 1.5];
#[cfg(target_os = "macos")]
pub const SCALES: [f32; 2] = [1.0, 2.0];
const TILE_DIP: f32 = 1024.0;
const PAGE_WIDTH_DIP: f32 = 1280.0;

const SPINNER_SIZE_DIP: f32 = 80.0;

const GRID_W_DIP: f32 = 640.0;
const GRID_H_DIP: f32 = 320.0;
const GRID_COLS: u16 = 50;
const GRID_ROWS: u16 = 7;

// SGR colour (indexed and truecolor), full-width Japanese, box drawing and
// an emoji cluster — the same content `grid_golden.rs` uses, plus a ZWJ
// family cluster line (spec resolution for Task 2).
const GRID_SAMPLE: &[u8] = b"\x1b[32m$ pnpm dev\x1b[0m\r\n\
    \x1b[38;2;120;200;255mready on http://localhost:3000\x1b[0m\r\n\
    \xe6\x97\xa5\xe6\x9c\xac\xe8\xaa\x9e\xe3\x81\xae\xe8\xa1\xa8\xe7\xa4\xba\r\n\
    \xe2\x94\x8c\xe2\x94\x80\xe2\x94\x80\xe2\x94\x90 box drawing\r\n\
    \xf0\x9f\x8e\x89 emoji cluster\r\n";
/// The hovered link the `grid` scenes underline: the URL on row 1.
const GRID_LINK_SPANS: [(u16, u16, u16); 1] = [(1, 9, 29)];
const GRID_ZWJ_LINE: &str = "\u{1F468}\u{200D}\u{1F469}\u{200D}\u{1F466} zwj\r\n";

/// Which of the three viewer pages a `PageSpec` entry draws.
#[derive(Clone, Copy)]
enum ScenePage {
    Primitives,
    Widgets,
    Modals,
}

/// One row of the scene table for a tiled viewer page. `height` is a
/// function pointer to that page's own `calculate_total_height`, kept
/// lazy (rather than called eagerly here) because it must always match
/// what `draw_*_page` itself lays out.
struct PageSpec {
    name: &'static str,
    height: fn() -> f32,
    page: ScenePage,
}

/// Scene table: the identity of every rendered viewer page. Later tasks
/// change how a page is drawn, never which pages exist (spec §7.2).
const PAGES: [PageSpec; 3] = [
    PageSpec {
        name: "primitives",
        height: crate::viewer::sections::calculate_total_height,
        page: ScenePage::Primitives,
    },
    PageSpec {
        name: "widgets",
        height: crate::viewer::widget_sections::calculate_total_height,
        page: ScenePage::Widgets,
    },
    PageSpec {
        name: "modals",
        height: crate::viewer::modal_sections::calculate_total_height,
        page: ScenePage::Modals,
    },
];

pub fn tiles_for(height_dip: f32) -> Vec<f32> {
    let mut out = vec![0.0];
    let mut y = TILE_DIP;
    while y < height_dip {
        out.push(y);
        y += TILE_DIP;
    }
    out
}

pub fn file_name(scene: &str, scale: f32) -> String {
    format!("{scene}@{scale:.1}.bmp")
}

pub fn physical(dip: f32, scale: f32) -> u32 {
    (dip * scale).ceil() as u32
}

/// The full set of scene identifiers this module renders, independent of
/// scale (`file_name` applies the scale axis separately).
pub fn scene_names() -> Vec<String> {
    let mut names = Vec::new();
    for spec in &PAGES {
        for i in 0..tiles_for((spec.height)()).len() {
            names.push(format!("{}-t{i}", spec.name));
        }
    }
    names.push("spinner".to_string());
    names.push("grid".to_string());
    names.push("grid-unfocused".to_string());
    names.push("grid-ime-input".to_string());
    names.push("grid-campbell".to_string());
    names
}

/// One rendered scene: its name, pixels, and median draw time.
pub struct Shot {
    pub name: String,
    pub image: Image,
    pub median: Duration,
}

/// Draws one scene into a temporary `width_dip x height_dip` offscreen
/// target at `scale` through `backend.render_offscreen` (20 timed
/// BeginDraw..EndDraw runs, median; the Task 3 baseline's methodology),
/// clearing to `bg` first on every run.
fn shot(
    backend: &mut impl OffscreenBackend,
    name: String,
    width_dip: f32,
    height_dip: f32,
    scale: f32,
    bg: Color,
    mut draw: impl FnMut(&mut dyn Canvas),
) -> Result<Shot> {
    let (width, height) = (physical(width_dip, scale), physical(height_dip, scale));
    let (bgra, median) = backend
        .render_offscreen_dyn(width, height, scale, &mut |canvas| {
            canvas.clear(bg);
            draw(canvas);
        })
        .with_context(|| format!("render_offscreen {name}"))?;
    Ok(Shot {
        name,
        image: Image {
            width,
            height,
            bgra,
        },
        median,
    })
}

fn render_all(theme: noriba_config::AppTheme) -> Result<Vec<Shot>> {
    let mut shots = Vec::new();

    for &scale in &SCALES {
        // One backend (device + brush cache + shadow store) and one set of
        // fonts / shadows / painter per scale, like the Task 3 baseline;
        // each scene then draws into its own temporary offscreen target.
        // The backend's own 1x1 target is never drawn into.
        let mut backend = new_backend(scale)?;
        let fonts = UiFonts::new(backend.font_loader()).context("UiFonts::new")?;
        let palette = Palette::for_theme(theme);
        // Built in the same order `Viewer::new` uses (see its doc
        // comment): shadows before the painter.
        let elevation_shadows = [
            ElevationShadow::new_baked(&mut backend, Elevation::Level1, 20.0, &palette)
                .context("bake Level1 shadow")?,
            ElevationShadow::new_baked(&mut backend, Elevation::Level2, 20.0, &palette)
                .context("bake Level2 shadow")?,
            ElevationShadow::new_baked(&mut backend, Elevation::TerminalGlow, 20.0, &palette)
                .context("bake TerminalGlow shadow")?,
        ];
        let mut painter = GridPainter::new(
            &*backend.font_loader(),
            &FontConfig::default(),
            &ThemeConfig::default(),
            scale,
        )
        .context("GridPainter::new")?;
        let sample = crate::sample_terminal::build(60, 18);
        let [bg_r, bg_g, bg_b, bg_a] = palette.canvas.to_rgba_f32(1.0);
        let canvas_bg = Color {
            r: bg_r,
            g: bg_g,
            b: bg_b,
            a: bg_a,
        };

        for spec in &PAGES {
            let height = (spec.height)();
            for (i, tile_offset) in tiles_for(height).into_iter().enumerate() {
                shots.push(shot(
                    &mut backend,
                    file_name(&format!("{}-t{i}", spec.name), scale),
                    PAGE_WIDTH_DIP,
                    TILE_DIP,
                    scale,
                    canvas_bg,
                    |canvas| match spec.page {
                        ScenePage::Primitives => {
                            crate::viewer::sections::draw_primitives_page(
                                canvas,
                                &fonts,
                                &palette,
                                &elevation_shadows,
                                PAGE_WIDTH_DIP,
                                -tile_offset,
                            );
                        }
                        ScenePage::Widgets => {
                            crate::viewer::widget_sections::draw_widgets_page(
                                canvas,
                                &fonts,
                                &palette,
                                &elevation_shadows,
                                &mut painter,
                                &sample,
                                PAGE_WIDTH_DIP,
                                -tile_offset,
                            );
                        }
                        ScenePage::Modals => {
                            crate::viewer::modal_sections::draw_modals_page(
                                canvas,
                                &fonts,
                                &palette,
                                &elevation_shadows,
                                PAGE_WIDTH_DIP,
                                -tile_offset,
                            );
                        }
                    },
                )?);
            }
        }

        // ── spinner ──
        // Spinner has no other caller in the app (spec §4.2); this is
        // its only exercised draw path.
        shots.push(shot(
            &mut backend,
            file_name("spinner", scale),
            SPINNER_SIZE_DIP,
            SPINNER_SIZE_DIP,
            scale,
            canvas_bg,
            |canvas| {
                let spinner = Spinner {
                    center: (40.0, 40.0),
                    radius: 16.0,
                    color: (20, 184, 166, 255),
                    phase: 0.125,
                    sweep_deg: 270.0,
                    width: 1.5,
                };
                spinner.draw(canvas);
            },
        )?);

        // ── grid / grid-unfocused ──
        {
            let mut sample_bytes = GRID_SAMPLE.to_vec();
            sample_bytes.extend_from_slice(GRID_ZWJ_LINE.as_bytes());
            let mut term = Terminal::new(GRID_COLS, GRID_ROWS);
            term.feed(&sample_bytes);

            let rows: Vec<&Row> = (0..term.viewport_rows())
                .map(|r| term.visible_row(r).expect("visible_row"))
                .collect();

            let cursor = Some((4u16, 1u16, CursorStyle::Block));
            let selection_spans: [(u16, u16, u16); 1] = [(0, 0, 10)];
            let composition_text = "変換候補";
            let composition_attrs: [u8; 4] = [0, 1, 1, 3];
            let composition = Some(CompositionView {
                text: composition_text,
                attrs: composition_attrs.as_slice(),
                clauses: &[],
                cursor_wchar: 2,
                col: 6,
                row: 3,
            });

            let grid_bg = painter.background();
            for (name, focused) in [("grid", true), ("grid-unfocused", false)] {
                shots.push(shot(
                    &mut backend,
                    file_name(name, scale),
                    GRID_W_DIP,
                    GRID_H_DIP,
                    scale,
                    grid_bg,
                    |canvas| {
                        painter.paint(
                            canvas,
                            (0.0, 0.0),
                            &rows,
                            term.cols(),
                            term.viewport_rows(),
                            cursor,
                            focused,
                            &selection_spans,
                            composition,
                            &GRID_LINK_SPANS,
                        );
                    },
                )?);
            }

            // ── grid-ime-input (v0.5.9): typing — dotted preedit + caret ──
            let typing = Some(CompositionView {
                text: "きょうは",
                attrs: &[0, 0, 0, 0],
                clauses: &[],
                cursor_wchar: 2,
                col: 6,
                row: 3,
            });
            shots.push(shot(
                &mut backend,
                file_name("grid-ime-input", scale),
                GRID_W_DIP,
                GRID_H_DIP,
                scale,
                grid_bg,
                |canvas| {
                    painter.paint(
                        canvas,
                        (0.0, 0.0),
                        &rows,
                        term.cols(),
                        term.viewport_rows(),
                        cursor,
                        true,
                        &[],
                        typing,
                        &[],
                    );
                },
            )?);

            // ── grid-campbell (v0.5.9): blue target clause, readable selection ──
            let campbell = noriba_config::find_color_scheme("campbell")
                .context("campbell scheme")?
                .to_theme_config();
            let mut campbell_painter = GridPainter::new(
                &*backend.font_loader(),
                &FontConfig::default(),
                &campbell,
                scale,
            )
            .context("GridPainter::new (campbell)")?;
            let converting = Some(CompositionView {
                text: "今日はいい天気",
                attrs: &[0, 0, 0, 1, 1, 1, 1],
                clauses: &[0, 3, 7],
                cursor_wchar: 3,
                col: 6,
                row: 3,
            });
            let campbell_bg = campbell_painter.background();
            shots.push(shot(
                &mut backend,
                file_name("grid-campbell", scale),
                GRID_W_DIP,
                GRID_H_DIP,
                scale,
                campbell_bg,
                |canvas| {
                    campbell_painter.paint(
                        canvas,
                        (0.0, 0.0),
                        &rows,
                        term.cols(),
                        term.viewport_rows(),
                        cursor,
                        true,
                        &selection_spans,
                        converting,
                        &[],
                    );
                },
            )?);
        }
    }

    Ok(shots)
}

/// `theme` (`sky-dark`) only exists to take screenshots for review: it is a command-line
/// argument `cargo xtask` never passes, so baselines are always the default theme.
pub fn run_snapshot(out_dir: &Path, theme: Option<&str>) -> Result<()> {
    let theme = match theme {
        Some(id) => noriba_config::AppTheme::parse(id)
            .ok_or_else(|| anyhow::anyhow!("unknown theme '{id}', e.g. sky-dark"))?,
        None => noriba_config::AppTheme::default(),
    };
    std::fs::create_dir_all(out_dir).with_context(|| format!("create {}", out_dir.display()))?;
    let mut timings = String::new();
    for shot in render_all(theme)? {
        snapshot::write_bmp(&out_dir.join(&shot.name), &shot.image)
            .with_context(|| format!("write {}", shot.name))?;
        timings.push_str(&format!("{} {}\n", shot.name, shot.median.as_micros()));
    }
    std::fs::write(out_dir.join("timings.txt"), timings)?;
    println!("snapshot written to {}", out_dir.display());
    Ok(())
}

/// Returns `true` when every scene matches the baseline byte-for-byte.
pub fn run_compare(baseline_dir: &Path) -> Result<bool> {
    let baseline_timings =
        std::fs::read_to_string(baseline_dir.join("timings.txt")).unwrap_or_default();
    let diff_dir = baseline_dir.with_file_name(format!(
        "{}-diff",
        baseline_dir
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("pixel")
    ));
    let shots = render_all(noriba_config::AppTheme::default())?;
    let mut differing = 0usize;
    for shot in &shots {
        let expected = snapshot::read_bmp(&baseline_dir.join(&shot.name))
            .with_context(|| format!("read baseline {}", shot.name))?;
        let report = snapshot::compare(&expected, &shot.image).map_err(anyhow::Error::msg)?;
        let base_us: Option<f64> = baseline_timings
            .lines()
            .find_map(|l| l.strip_prefix(&format!("{} ", shot.name)))
            .and_then(|v| v.trim().parse().ok());
        let now_us = shot.median.as_micros() as f64;
        let delta = base_us.map(|b| (now_us - b) / b * 100.0);
        println!(
            "{:<28} differing={:<8} bbox={:?} time={}us delta%={}",
            shot.name,
            report.differing_pixels,
            report.bbox,
            now_us,
            delta
                .map(|d| format!("{d:+.1}"))
                .unwrap_or_else(|| "n/a".into())
        );
        if report.differing_pixels > 0 {
            differing += 1;
            std::fs::create_dir_all(&diff_dir)
                .with_context(|| format!("create {}", diff_dir.display()))?;
            snapshot::write_diff_bmp(&diff_dir.join(&shot.name), &expected, &shot.image)?;
        }
    }
    println!(
        "snapshot compare: {} scenes, {} differing",
        shots.len(),
        differing
    );
    Ok(differing == 0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tiles_cover_the_page_in_1024_dip_steps() {
        assert_eq!(tiles_for(10.0), vec![0.0]);
        assert_eq!(tiles_for(1024.0), vec![0.0]);
        assert_eq!(tiles_for(1025.0), vec![0.0, 1024.0]);
        assert_eq!(tiles_for(3000.0), vec![0.0, 1024.0, 2048.0]);
    }

    #[test]
    fn the_grid_link_span_covers_exactly_the_sample_url() {
        let mut term = Terminal::new(GRID_COLS, GRID_ROWS);
        term.feed(GRID_SAMPLE);
        let (row, from, to) = GRID_LINK_SPANS[0];
        let text: String = term.visible_row(row).expect("row").cells[from as usize..=to as usize]
            .iter()
            .map(|c| c.ch)
            .collect();
        assert_eq!(text, "http://localhost:3000");
    }

    #[test]
    fn file_name_encodes_scene_and_scale() {
        assert_eq!(file_name("spinner", 1.5), "spinner@1.5.bmp");
        assert_eq!(file_name("grid", 1.0), "grid@1.0.bmp");
    }

    #[test]
    fn physical_size_rounds_up() {
        assert_eq!(physical(1280.0, 1.5), 1920);
        assert_eq!(physical(80.0, 1.5), 120);
        assert_eq!(physical(1023.5, 1.0), 1024);
    }

    #[test]
    fn scene_names_lists_pages_and_harness_scenes() {
        let names = scene_names();
        assert!(names.contains(&"primitives-t0".to_string()));
        assert!(names.contains(&"widgets-t0".to_string()));
        assert!(names.contains(&"modals-t0".to_string()));
        assert!(names.contains(&"spinner".to_string()));
        assert!(names.contains(&"grid".to_string()));
        assert!(names.contains(&"grid-unfocused".to_string()));
        assert!(names.contains(&"grid-ime-input".to_string()));
        assert!(names.contains(&"grid-campbell".to_string()));
    }
}
