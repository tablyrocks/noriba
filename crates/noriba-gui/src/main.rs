#![cfg(target_os = "windows")]

mod input;
mod window;

use noriba_render::Renderer;
use noriba_terminal::Terminal;
use window::{run_event_loop, Window, WindowHandler};

struct App {
    renderer: Renderer,
    terminal: Terminal,
}

impl WindowHandler for App {
    fn on_paint(&mut self) {
        let _ = self.renderer.draw_grid(self.terminal.grid());
    }
    fn on_key_down(&mut self, _vk: u32, _mods: u32) {}
    fn on_char(&mut self, _ch: u16) {}
    fn on_resize(&mut self, w: u32, h: u32) {
        let _ = self.renderer.resize(w.max(1), h.max(1));
    }
    fn on_close(&mut self) {}
}

fn main() -> anyhow::Result<()> {
    tracing_subscriber::fmt().init();
    let window = Window::create("noriba v0.0.1", 960, 540)?;
    let renderer = Renderer::new(window.hwnd(), 960, 540, "Cascadia Mono", 14.0)?;
    let terminal = Terminal::new(80, 24);
    let mut app = App { renderer, terminal };
    run_event_loop(window, &mut app);
    Ok(())
}
