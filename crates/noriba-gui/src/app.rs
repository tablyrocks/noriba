use std::path::PathBuf;

use noriba_input::{encode, KeyEvent};
use noriba_pty::{Pty, PtySpec, WindowsPty};
use noriba_render::Renderer;
use noriba_terminal::Terminal;
use windows::Win32::Foundation::HWND;

#[derive(Debug, thiserror::Error)]
pub enum AppError {
    #[error("render: {0}")]
    Render(#[from] noriba_render::RenderError),
    #[error("pty: {0}")]
    Pty(#[from] noriba_pty::PtyError),
}

pub struct App {
    pty: Box<dyn Pty>,
    terminal: Terminal,
    renderer: Renderer,
    cols: u16,
    rows: u16,
}

impl App {
    pub fn new(hwnd: HWND, width: u32, height: u32) -> Result<Self, AppError> {
        let renderer = Renderer::new(hwnd, width, height, "Cascadia Mono", 14.0)?;
        let (cw, ch) = renderer.cell_size();
        let cols = ((width as f32) / cw).floor().max(1.0) as u16;
        let rows = ((height as f32) / ch).floor().max(1.0) as u16;
        let terminal = Terminal::new(cols, rows);
        // Force PowerShell's console I/O to UTF-8 so the bytes we already emit
        // (KeyCode::Char is UTF-8 encoded by noriba_input::encode) round-trip
        // Japanese and other non-ASCII input without going through CP932.
        let pty = WindowsPty::spawn(PtySpec {
            exe: PathBuf::from("powershell.exe"),
            args: vec![
                "-NoLogo".into(),
                "-NoProfile".into(),
                "-NoExit".into(),
                "-Command".into(),
                "[Console]::InputEncoding=[Console]::OutputEncoding=[Text.Encoding]::UTF8".into(),
            ],
            cols,
            rows,
        })?;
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
