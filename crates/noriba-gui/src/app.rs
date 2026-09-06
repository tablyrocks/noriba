use std::ffi::OsString;
use std::path::PathBuf;

use noriba_config::{Config, ShellKind};
use noriba_input::{encode, KeyEvent};
use noriba_pty::{PtySpec, WakeFn, WindowsPty};
use noriba_render::Renderer;
use noriba_terminal::{SelectionMode, TerminalDefaults};
use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::UI::WindowsAndMessaging::PostMessageW;

use crate::session::Session;
use crate::window::WM_NORIBA_WAKE;

#[derive(Debug, thiserror::Error)]
pub enum AppError {
    #[error("render: {0}")]
    Render(#[from] noriba_render::RenderError),
    #[error("pty: {0}")]
    Pty(#[from] noriba_pty::PtyError),
}

/// Which shell App should spawn on startup. Derived from
/// `Config::shell` — the config supplies the *what*, this enum supplies the
/// *how* (per-shell command line, environment setup).
#[derive(Debug, Clone)]
enum ShellChoice {
    PowerShell,
    Wsl {
        /// `wsl.exe -d <name>`. `None` uses the user's default distribution.
        distribution: Option<String>,
    },
}

impl ShellChoice {
    fn from_config(config: &Config) -> Self {
        match config.shell.kind {
            ShellKind::PowerShell => ShellChoice::PowerShell,
            ShellKind::Wsl => ShellChoice::Wsl {
                distribution: config.shell.distribution.clone(),
            },
        }
    }

    fn to_pty_spec(&self, cols: u16, rows: u16) -> PtySpec {
        match self {
            ShellChoice::PowerShell => PtySpec {
                exe: PathBuf::from("powershell.exe"),
                args: vec![
                    "-NoLogo".into(),
                    "-NoProfile".into(),
                    "-NoExit".into(),
                    "-Command".into(),
                    // Force PowerShell's console I/O to UTF-8 so the bytes we
                    // emit (KeyCode::Char is UTF-8 encoded by
                    // noriba_input::encode) round-trip Japanese and other
                    // non-ASCII input without going through CP932.
                    "[Console]::InputEncoding=[Console]::OutputEncoding=[Text.Encoding]::UTF8"
                        .into(),
                ],
                cols,
                rows,
            },
            ShellChoice::Wsl { distribution } => {
                let mut args: Vec<OsString> = Vec::new();
                if let Some(d) = distribution {
                    args.push("-d".into());
                    args.push(d.into());
                }
                // WSL distros default to UTF-8 locales, so no extra
                // initialisation is needed on that side.
                PtySpec {
                    exe: PathBuf::from("wsl.exe"),
                    args,
                    cols,
                    rows,
                }
            }
        }
    }
}

pub struct App {
    session: Session,
    renderer: Renderer,
    // Cached copy of the last observed title so `render` can detect when the
    // shell has changed it via OSC 0 / 2. v0.1.0 only logs the change;
    // v0.2.0 will forward it to the OS window title.
    last_title: Option<String>,
    // Cursor blink phase, toggled by `toggle_blink` on the window's blink
    // timer. `true` means "cursor visible" for the current frame; `false`
    // means the blink is in its off phase. Steady (non-blinking) cursor
    // styles ignore this because `render` always shows them.
    blink_visible: bool,
}

impl App {
    pub fn new(hwnd: HWND, width: u32, height: u32, config: &Config) -> Result<Self, AppError> {
        // Ask the OS what DPI this window was born on so the first frame
        // renders at the correct physical size. Without this, a laptop
        // that lives at 150% would open the first shell at 100% scale
        // and only correct itself the moment the user dragged the
        // window between monitors. `GetDpiForWindow` requires the
        // process to be PMv2-aware (declared in `main`), and returns 96
        // as a safe fallback if the query fails.
        let dpi = unsafe { windows::Win32::UI::HiDpi::GetDpiForWindow(hwnd) };
        let dpi_scale = if dpi == 0 { 1.0 } else { dpi as f32 / 96.0 };
        let renderer = Renderer::new(
            hwnd,
            width,
            height,
            &config.font,
            &config.theme,
            dpi_scale,
            1.0,
        )?;
        let (cw, ch) = renderer.cell_size();
        let cols = ((width as f32) / cw).floor().max(1.0) as u16;
        let rows = ((height as f32) / ch).floor().max(1.0) as u16;
        // HWND wraps a raw pointer that is not `Send`, but the numeric handle
        // value itself is thread-safe to pass to `PostMessage`. Squash it to
        // `isize` for the move and reconstitute it inside the closure.
        let hwnd_raw = hwnd.0 as isize;
        let wake: WakeFn = Box::new(move || unsafe {
            let _ = PostMessageW(
                HWND(hwnd_raw as *mut _),
                WM_NORIBA_WAKE,
                WPARAM(0),
                LPARAM(0),
            );
        });
        let shell = ShellChoice::from_config(config);
        let pty = WindowsPty::spawn_with_wake(shell.to_pty_spec(cols, rows), Some(wake))?;
        let defaults = TerminalDefaults {
            cursor_style: config.cursor.style.into(),
            cursor_blinking: config.cursor.blinking,
            scrollback_lines: config.scrollback.lines,
        };
        let session = Session::with_defaults(Box::new(pty), cols, rows, defaults);
        Ok(Self {
            session,
            renderer,
            last_title: None,
            blink_visible: true,
        })
    }

    pub fn handle_key(&mut self, ev: KeyEvent) {
        let bytes = encode(&ev);
        if !bytes.is_empty() {
            // Any keypress that will be sent to the shell also snaps the
            // viewport back to the live tail: browsing history must never
            // eat what the user is trying to type.
            self.session.scroll_to_live();
            let _ = self.session.send(&bytes);
        }
    }

    /// Shift the viewport `rows` rows in the scrollback direction (positive)
    /// or back toward live (negative). Called from the mouse-wheel path in
    /// `Runner::on_wheel`.
    pub fn scroll_by(&mut self, rows: i32) {
        self.session.scroll_by(rows);
    }

    /// Scroll one visible screen upward into history. Bound to
    /// Shift+PageUp in the GUI.
    pub fn scroll_page_up(&mut self) {
        self.session.scroll_by(self.session.rows() as i32);
    }

    /// Scroll one visible screen back toward live. Bound to Shift+PageDown
    /// in the GUI.
    pub fn scroll_page_down(&mut self) {
        self.session.scroll_by(-(self.session.rows() as i32));
    }

    /// Snap directly back to the live tail, ignoring any current offset.
    #[allow(dead_code)] // reserved for a future explicit "jump to end" shortcut
    pub fn scroll_to_live(&mut self) {
        self.session.scroll_to_live();
    }

    /// Whether the viewport is currently showing history. `App::render`
    /// consults this to hide the cursor while scrolled — matching Windows
    /// Terminal / iTerm behaviour.
    pub fn is_scrolled(&self) -> bool {
        self.session.is_scrolled()
    }

    /// Paste clipboard-style text into the running shell. Windows clipboards
    /// hold CRLF; shells expect LF (a lone CR echoes as `^M`). If the shell
    /// has enabled xterm bracketed-paste mode we wrap the payload with the
    /// `ESC[200~` / `ESC[201~` markers so the line editor treats it as one
    /// atomic paste rather than a series of typed characters - critical for
    /// bash+readline / PSReadLine, and safe to skip when the shell has not
    /// opted in (bare markers would otherwise be echoed literally).
    pub fn paste(&mut self, text: &str) {
        let normalised = normalise_paste_newlines(text);
        if normalised.is_empty() {
            return;
        }
        // Drain any pending shell output first so `bracketed_paste_active`
        // reflects the latest `ESC[?2004h/l` the shell sent. Without this,
        // pasting shortly after the prompt appears would still see the
        // default `false` and send raw text.
        self.session.pump();
        let bracketed = self.session.bracketed_paste_active();
        tracing::info!(
            bracketed_paste_active = bracketed,
            raw_len = text.len(),
            normalised_len = normalised.len(),
            "paste"
        );
        if bracketed {
            let mut buf = Vec::with_capacity(normalised.len() + 12);
            buf.extend_from_slice(b"\x1b[200~");
            buf.extend_from_slice(normalised.as_bytes());
            buf.extend_from_slice(b"\x1b[201~");
            let _ = self.session.send(&buf);
        } else {
            let _ = self.session.send(normalised.as_bytes());
        }
    }

    /// Flip the blink phase. Called from the blink-timer tick; the resulting
    /// visibility is applied on the next `render`.
    pub fn toggle_blink(&mut self) {
        self.blink_visible = !self.blink_visible;
    }

    pub fn render(&mut self) {
        self.session.pump();
        self.log_title_and_bell();
        // Cursor visibility: hidden while the user is scrolled into
        // history (the shell's caret is off-screen from their view) or
        // while a blinking cursor is in its off phase; drawn at the
        // viewport's cursor slot otherwise. `viewport_cursor` translates
        // buffer coords to the current window position for us and
        // returns `None` when the cursor sits outside what's on screen —
        // that's what we want to skip drawing in every case.
        let hide =
            self.session.is_scrolled() || (self.session.cursor_blinking() && !self.blink_visible);
        let cursor = if hide {
            None
        } else {
            self.session
                .terminal()
                .viewport_cursor()
                .map(|(col, row)| (col, row, self.session.cursor_style()))
        };
        let rows = self.session.visible_rows();
        let cols = self.session.cols();
        let lines = self.session.rows();
        let selection = self.session.terminal().selection_screen_spans();
        let _ = self.renderer.draw(&rows, cols, lines, cursor, &selection);
    }

    /// v0.1.0 surfaces OSC 0/2 title changes and BEL receipts through
    /// `tracing` only. v0.2.0 will replace this with the OS window title
    /// update and a visual/audio bell.
    fn log_title_and_bell(&mut self) {
        let current = self.session.title().map(str::to_owned);
        if current != self.last_title {
            if let Some(ref t) = current {
                tracing::info!(title = %t, "window title change");
            }
            self.last_title = current;
        }
        let bells = self.session.take_bell_events();
        if bells > 0 {
            tracing::info!(count = bells, "BEL received");
        }
    }

    pub fn resize(&mut self, width: u32, height: u32) {
        // Skip degenerate sizes (typically a minimize).
        if width == 0 || height == 0 {
            return;
        }
        if let Err(e) = self.renderer.resize(width, height) {
            tracing::warn!(error = %e, width, height, "renderer resize failed");
            return;
        }
        let (cw, ch) = self.renderer.cell_size();
        let cols = ((width as f32) / cw).floor().max(1.0) as u16;
        let rows = ((height as f32) / ch).floor().max(1.0) as u16;
        if let Err(e) = self.session.resize(cols, rows) {
            tracing::warn!(error = %e, cols, rows, "session resize failed");
        }
    }

    /// Adopt a new DPI scale. Called by `Runner::on_dpi_changed` after
    /// the OS reports WM_DPICHANGED. The window's physical size has
    /// already been updated by the WM_DPICHANGED handler's
    /// `SetWindowPos`, which sends WM_SIZE — so we only rebuild the
    /// text pipeline here; `resize` (via the incoming WM_SIZE) recomputes
    /// the grid dimensions against the new cell size.
    pub fn rescale(&mut self, scale: f32) {
        if let Err(e) = self.renderer.rebuild_text_engine_for_dpi(scale) {
            tracing::warn!(error = %e, scale, "renderer DPI rebuild failed");
        } else {
            tracing::info!(scale, "DPI scale changed");
        }
    }

    /// Pixel position (client-area coordinates) where an IME composition
    /// window should anchor: the top-left of the current cursor cell,
    /// expressed in the shell's live-viewport coordinates (via
    /// `Terminal::cursor`, not `viewport_cursor`). Using the live position
    /// keeps the IME preview parked where the shell thinks the caret is
    /// even when the user has scrolled back into history — the actual
    /// typing goes to the shell regardless of what they're looking at, so
    /// the composition window should follow.
    pub fn cursor_pixel_pos(&self) -> (i32, i32) {
        let cur = self.session.terminal().cursor();
        let (cw, ch) = self.renderer.cell_size();
        let x = (cur.col as f32 * cw) as i32;
        let y = (cur.row as f32 * ch) as i32;
        (x, y)
    }

    /// Convert client-area pixels to a `(col, screen_row)` cell address,
    /// clamped to the terminal's current dimensions. Negative pixel
    /// values (which happen when the mouse is captured outside the
    /// window during a drag) round down to `(0, 0)`; values past the
    /// right / bottom edge snap to the last cell.
    fn pixel_to_cell(&self, x: i32, y: i32) -> (u16, u16) {
        let (cw, ch) = self.renderer.cell_size();
        let cols = self.session.cols();
        let rows = self.session.rows();
        let col = if x <= 0 {
            0
        } else {
            let c = (x as f32 / cw).floor() as i32;
            c.clamp(0, cols as i32 - 1) as u16
        };
        let row = if y <= 0 {
            0
        } else {
            let r = (y as f32 / ch).floor() as i32;
            r.clamp(0, rows as i32 - 1) as u16
        };
        (col, row)
    }

    /// Begin a mouse selection at the client-area pixel `(x, y)` using
    /// `mode`. Called on WM_LBUTTONDOWN by `Runner`.
    pub fn begin_selection(&mut self, x: i32, y: i32, mode: SelectionMode) {
        let (col, row) = self.pixel_to_cell(x, y);
        self.session.begin_selection(row, col, mode);
    }

    /// Extend the active selection to client-area pixel `(x, y)`. Called
    /// on WM_MOUSEMOVE with the left button held.
    pub fn update_selection(&mut self, x: i32, y: i32) {
        let (col, row) = self.pixel_to_cell(x, y);
        self.session.update_selection(row, col);
    }

    /// Discard any active selection.
    #[allow(dead_code)] // callers land as Feature 6 grows (Escape to cancel etc.)
    pub fn clear_selection(&mut self) {
        self.session.clear_selection();
    }

    /// Selection text ready for the clipboard, if any. `Runner` writes
    /// this out via `clipboard::write_text` on Ctrl+Shift+C.
    pub fn selected_text(&self) -> Option<String> {
        self.session.selected_text()
    }
}

/// Normalise clipboard newlines for terminal paste: CRLF and lone CR both
/// collapse to LF so shells don't render CR as `^M`. Extracted so the tests
/// can exercise it without a real clipboard.
fn normalise_paste_newlines(text: &str) -> String {
    // First pass: CRLF -> LF (must precede the lone-CR pass to avoid
    // eating the LF half of a CRLF pair).
    let intermediate = text.replace("\r\n", "\n");
    // Second pass: any surviving CR -> LF.
    intermediate.replace('\r', "\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalise_paste_newlines_collapses_crlf_to_lf() {
        assert_eq!(normalise_paste_newlines("a\r\nb\r\nc"), "a\nb\nc");
    }

    #[test]
    fn normalise_paste_newlines_collapses_lone_cr_to_lf() {
        assert_eq!(normalise_paste_newlines("a\rb\rc"), "a\nb\nc");
    }

    #[test]
    fn normalise_paste_newlines_leaves_lf_alone() {
        assert_eq!(normalise_paste_newlines("a\nb\nc"), "a\nb\nc");
    }
}
