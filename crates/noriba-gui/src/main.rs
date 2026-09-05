#![cfg(target_os = "windows")]

mod app;
mod input;
mod window;

use app::App;
use input::{char_to_key_event, vk_to_key_event};
use window::{run_event_loop, Window, WindowHandler};

struct Runner {
    app: App,
}

impl WindowHandler for Runner {
    fn on_paint(&mut self) {
        self.app.render();
    }
    fn on_key_down(&mut self, vk: u32, mods: u32) {
        if let Some(ev) = vk_to_key_event(vk, mods) {
            self.app.handle_key(ev);
            self.app.render();
        }
    }
    fn on_char(&mut self, ch: u16) {
        if let Some(ev) = char_to_key_event(ch, 0) {
            self.app.handle_key(ev);
            self.app.render();
        }
    }
    fn on_resize(&mut self, w: u32, h: u32) {
        self.app.resize(w, h);
        // Force a redraw so the new grid dimensions become visible immediately;
        // WM_PAINT usually follows WM_SIZE but this keeps the surface clean
        // even when the OS coalesces paint messages during a live drag.
        self.app.render();
    }
    fn on_close(&mut self) {}
}

fn main() -> anyhow::Result<()> {
    tracing_subscriber::fmt().init();
    let window = Window::create("noriba v0.0.1", 960, 540)?;
    // CreateWindowExW takes total window dimensions (including title bar and
    // borders) whereas the swap chain, PTY, and terminal grid must all live
    // in the client area. Ask the window for the actual client size so the
    // grid's bottom row is not stranded behind the title bar.
    let (client_w, client_h) = window.client_size();
    let app = App::new(window.hwnd(), client_w, client_h)?;
    let mut runner = Runner { app };
    run_event_loop(window, &mut runner);
    Ok(())
}
