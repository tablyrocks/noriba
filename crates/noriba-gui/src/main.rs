#![cfg(target_os = "windows")]

mod app;
mod cli;
mod input;
mod session;
mod window;

use app::App;
use input::{char_to_key_event, vk_to_key_event};
use noriba_input::CharDecoder;
use window::{run_event_loop, Window, WindowHandler};

struct Runner {
    app: App,
    char_decoder: CharDecoder,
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
        // WM_CHAR delivers UTF-16 code units. Astral scalars (emoji,
        // higher-plane CJK) arrive as a surrogate pair across two messages;
        // the decoder buffers the high half until the low half lands.
        let Some(scalar) = self.char_decoder.feed(ch) else {
            return;
        };
        if let Some(ev) = char_to_key_event(scalar, 0) {
            self.app.handle_key(ev);
            self.app.render();
        }
    }
    fn on_resize(&mut self, w: u32, h: u32) {
        self.app.resize(w, h);
        self.app.render();
    }
    fn on_close(&mut self) {}
    fn on_ime_query_pos(&mut self) -> Option<(i32, i32)> {
        Some(self.app.cursor_pixel_pos())
    }
}

fn main() -> anyhow::Result<()> {
    tracing_subscriber::fmt().init();

    // Skip argv[0] (the program name) before handing the rest to cli::parse.
    let raw_args: Vec<String> = std::env::args().skip(1).collect();
    let parsed = cli::parse(raw_args);

    if parsed.show_help {
        print!("{}", cli::HELP_TEXT);
        return Ok(());
    }
    if parsed.show_version {
        println!("noriba {}", env!("CARGO_PKG_VERSION"));
        return Ok(());
    }
    if let Some(bad) = parsed.unknown_arg.as_deref() {
        eprintln!("noriba: unknown argument `{bad}`\n\n{}", cli::HELP_TEXT);
        std::process::exit(2);
    }

    let window = Window::create("noriba v0.0.1", 960, 540)?;
    let (client_w, client_h) = window.client_size();
    let app = App::new(window.hwnd(), client_w, client_h, parsed.shell)?;
    let mut runner = Runner {
        app,
        char_decoder: CharDecoder::new(),
    };
    run_event_loop(window, &mut runner);
    Ok(())
}
