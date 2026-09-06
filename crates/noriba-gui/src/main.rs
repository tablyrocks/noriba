#![cfg(target_os = "windows")]

mod app;
mod cli;
mod clipboard;
mod input;
mod session;
mod window;

use app::App;
use input::{char_to_key_event, vk_to_key_event};
use noriba_config::Config;
use noriba_input::CharDecoder;
use window::{run_event_loop, Window, WindowHandler, MOD_CTRL, MOD_SHIFT};

/// VK_V - virtual-key for the "V" key. Reserved for the Ctrl+Shift+V paste
/// shortcut (Ctrl+V alone is left to the shell so PSReadLine / readline can
/// bind it as usual).
const VK_V: u32 = 0x56;
/// VK_PRIOR / VK_NEXT — Win32 virtual keys for PageUp / PageDown. Kept
/// alongside `VK_V` so the shortcut table lives in one place.
const VK_PRIOR: u32 = 0x21;
const VK_NEXT: u32 = 0x22;
/// How many physical grid rows the mouse wheel scrolls per notch. Matches
/// the Windows Terminal / iTerm default; small enough to feel responsive
/// without launching the viewport past the visible screen in one flick.
const WHEEL_LINES_PER_NOTCH: i32 = 3;

fn is_paste_shortcut(vk: u32, mods: u32) -> bool {
    vk == VK_V && (mods & MOD_CTRL) != 0 && (mods & MOD_SHIFT) != 0
}

fn is_scroll_page_up_shortcut(vk: u32, mods: u32) -> bool {
    vk == VK_PRIOR && (mods & MOD_SHIFT) != 0
}

fn is_scroll_page_down_shortcut(vk: u32, mods: u32) -> bool {
    vk == VK_NEXT && (mods & MOD_SHIFT) != 0
}

struct Runner {
    app: App,
    char_decoder: CharDecoder,
    hwnd: windows::Win32::Foundation::HWND,
    /// Set when a WM_KEYDOWN was handled as a terminal-level shortcut
    /// (currently only Ctrl+Shift+V paste). Windows still turns the key
    /// into a WM_CHAR via `TranslateMessage`, so without this flag Ctrl+V's
    /// SYN (0x16) would race the paste bytes into the PTY and put the
    /// shell's line editor into quoted-insert - which then swallows the
    /// next Enter as a literal `^M`.
    swallow_next_char: bool,
}

impl WindowHandler for Runner {
    fn on_paint(&mut self) {
        self.app.render();
    }
    fn on_key_down(&mut self, vk: u32, mods: u32) {
        if is_paste_shortcut(vk, mods) {
            self.swallow_next_char = true;
            if let Some(text) = clipboard::read_text(self.hwnd) {
                self.app.paste(&text);
                self.app.render();
            }
            return;
        }
        // Scroll-history shortcuts stay local: they must never reach the
        // shell (PSReadLine would misinterpret Shift+PgUp as a history
        // search) and they specifically do NOT snap the viewport back to
        // live — that's the whole point of using them.
        if is_scroll_page_up_shortcut(vk, mods) {
            self.app.scroll_page_up();
            self.invalidate();
            return;
        }
        if is_scroll_page_down_shortcut(vk, mods) {
            self.app.scroll_page_down();
            self.invalidate();
            return;
        }
        if let Some(ev) = vk_to_key_event(vk, mods) {
            self.app.handle_key(ev);
            self.app.render();
        }
    }
    fn on_char(&mut self, ch: u16) {
        if self.swallow_next_char {
            self.swallow_next_char = false;
            // Also drop any partially-buffered surrogate half so the next
            // real character starts from a clean state.
            self.char_decoder = CharDecoder::new();
            return;
        }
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
    fn on_blink_tick(&mut self) {
        self.app.toggle_blink();
        // Ask Windows to repaint. Using `InvalidateRect` (not calling
        // `app.render` directly) keeps rendering serialised through
        // WM_PAINT — coalescing pending invalidations and matching the
        // path every other event already takes.
        self.invalidate();
    }
    fn on_wheel(&mut self, notches: i32) {
        // Positive notches = wheel rolled away from the user = walk into
        // history (matching every mainstream terminal).
        self.app.scroll_by(notches * WHEEL_LINES_PER_NOTCH);
        self.invalidate();
    }
}

impl Runner {
    /// Shared helper for the handlers that don't render directly. Marks the
    /// client area dirty so Windows schedules a WM_PAINT.
    fn invalidate(&self) {
        unsafe {
            let _ = windows::Win32::Graphics::Gdi::InvalidateRect(self.hwnd, None, false);
        }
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

    // Load user config, then let the CLI flags override any values the user
    // wanted to change for this run only. A missing file is silent; a
    // corrupt or wrong-schema file logs a warning and falls back to
    // defaults inside `load_or_default`.
    let mut config = Config::load_or_default();
    config.apply_cli(&parsed.overrides);

    let window = Window::create("noriba v0.0.1", 960, 540)?;
    let (client_w, client_h) = window.client_size();
    let hwnd = window.hwnd();
    let app = App::new(hwnd, client_w, client_h, &config)?;
    let mut runner = Runner {
        app,
        char_decoder: CharDecoder::new(),
        hwnd,
        swallow_next_char: false,
    };
    run_event_loop(window, &mut runner);
    Ok(())
}
