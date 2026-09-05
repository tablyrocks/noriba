use std::ffi::OsString;
use std::path::PathBuf;

use noriba_input::{encode, KeyEvent};
use noriba_pty::{Pty, PtySpec, WakeFn, WindowsPty};
use noriba_render::Renderer;
use noriba_terminal::Terminal;
use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::UI::WindowsAndMessaging::PostMessageW;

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
    pty: Box<dyn Pty>,
    terminal: Terminal,
    renderer: Renderer,
    cols: u16,
    rows: u16,
}

impl App {
    pub fn new(hwnd: HWND, width: u32, height: u32, shell: ShellChoice) -> Result<Self, AppError> {
        let renderer = Renderer::new(hwnd, width, height, "Cascadia Mono", 14.0)?;
        let (cw, ch) = renderer.cell_size();
        let cols = ((width as f32) / cw).floor().max(1.0) as u16;
        let rows = ((height as f32) / ch).floor().max(1.0) as u16;
        let terminal = Terminal::new(cols, rows);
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
        Ok(Self {
            pty: Box::new(pty),
            terminal,
            renderer,
            cols,
            rows,
        })
    }

    pub fn pump_pty(&mut self) {
        // Reader thread inside WindowsPty already decouples us from the blocking
        // ReadFile; here we just drain whatever chunks have arrived so far.
        let mut buf = [0u8; 8192];
        for _ in 0..8 {
            match self.pty.read(&mut buf) {
                Ok(0) => break,
                Ok(n) => self.terminal.feed(&buf[..n]),
                Err(_) => break,
            }
        }
    }

    pub fn handle_key(&mut self, ev: KeyEvent) {
        let bytes = encode(&ev);
        if !bytes.is_empty() {
            let _ = self.pty.write(&bytes);
        }
    }

    pub fn render(&mut self) {
        self.pump_pty();
        let _ = self.renderer.draw_grid(self.terminal.grid());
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
        if (cols, rows) != (self.cols, self.rows) {
            self.cols = cols;
            self.rows = rows;
            if let Err(e) = self.pty.resize(cols, rows) {
                tracing::warn!(error = %e, cols, rows, "pty resize failed");
            }
            self.terminal.resize(cols, rows);
        }
    }
}
