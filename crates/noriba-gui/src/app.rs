use std::ffi::OsString;
use std::path::PathBuf;

use noriba_input::{encode, KeyEvent};
use noriba_pty::{PtySpec, WakeFn, WindowsPty};
use noriba_render::Renderer;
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

/// Which shell App should spawn on startup. Extend with new variants (pwsh,
/// custom exe, remote, ...) as the roadmap grows; for now v0.0.1.x covers
/// the two backends listed in spec §3.2.
#[derive(Debug, Clone)]
pub enum ShellChoice {
    PowerShell,
    Wsl {
        /// `wsl.exe -d <name>`. `None` uses the user's default distribution.
        distribution: Option<String>,
    },
}

impl Default for ShellChoice {
    fn default() -> Self {
        Self::PowerShell
    }
}

impl ShellChoice {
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
}

impl App {
    pub fn new(hwnd: HWND, width: u32, height: u32, shell: ShellChoice) -> Result<Self, AppError> {
        let renderer = Renderer::new(hwnd, width, height, "Cascadia Mono", 14.0)?;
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
        let pty = WindowsPty::spawn_with_wake(shell.to_pty_spec(cols, rows), Some(wake))?;
        let session = Session::new(Box::new(pty), cols, rows);
        Ok(Self { session, renderer })
    }

    pub fn handle_key(&mut self, ev: KeyEvent) {
        let bytes = encode(&ev);
        if !bytes.is_empty() {
            let _ = self.session.send(&bytes);
        }
    }

    pub fn render(&mut self) {
        self.session.pump();
        let _ = self.renderer.draw_grid(self.session.grid());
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

    /// Pixel position (client-area coordinates) where an IME composition
    /// window should anchor: the top-left of the current cursor cell. This
    /// is where the composition preview text is drawn from, so it sits in
    /// the same row as the cursor rather than one row below; the candidate
    /// popup Windows drops beneath the preview still ends up below the
    /// cursor line, which is the natural placement.
    pub fn cursor_pixel_pos(&self) -> (i32, i32) {
        let cur = self.session.grid().cursor();
        let (cw, ch) = self.renderer.cell_size();
        let x = (cur.col as f32 * cw) as i32;
        let y = (cur.row as f32 * ch) as i32;
        (x, y)
    }
}
