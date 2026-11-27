//! #5: RIS (`ESC c`), the full reset sent by `reset` / `tput reset`.

use super::Terminal;
use super::types::{Charset, MouseEncoding, MouseTrackingMode, SyncOutput};
use crate::screen::ActiveScreen;
use crate::{Attributes, Color};

impl Terminal {
    /// RIS: return the display state (both screens, scrollback, selection,
    /// pen, charsets, modes, scroll regions, saved cursors) to its power-on
    /// defaults. The size, the parser, the shell's context (title, cwd,
    /// home), everything queued for the GUI and replies queued for the PTY
    /// are kept. The cursor shape returns to the configured one.
    ///
    /// The pattern lists every field and has no `..` on purpose: a new field
    /// does not compile until it is reset or kept here.
    pub(in crate::terminal) fn reset_to_initial_state(&mut self) {
        let Self {
            primary,
            alternate,
            active,
            // The window decides the size, not the program.
            cols: _,
            viewport_rows,
            current_attrs,
            current_fg,
            current_bg,
            current_link,
            charsets,
            gl,
            // Already back in the ground state when the event is dispatched.
            parser: _,
            utf8_buf,
            last_leader,
            last_printed,
            bracketed_paste,
            focus_reporting,
            // Shell context: the sidebar and new terminals read these.
            title: _,
            title_updated: _,
            cwd: _,
            home: _,
            // On their way to the GUI: a reset must not swallow them.
            bell_count: _,
            fed_change: _,
            shell_events: _,
            notifications: _,
            program_status_events: _,
            // Notification / OSC 133 streams in progress.
            last_osc99_id: _,
            osc99_pending: _,
            pending_command_line: _,
            cursor_style,
            cursor_blinking,
            // The configured shape RIS returns to: read, never written.
            default_cursor_style,
            default_cursor_blinking,
            cursor_visible,
            cursor_key_app_mode,
            autowrap,
            origin_mode,
            selection,
            mouse_tracking,
            mouse_encoding,
            sync_output,
            // Replies queued before the reset are still owed to the program.
            out_buffer: _,
            // Belongs to the application, not to the program's state.
            app_version: _,
        } = self;

        primary.reset(*viewport_rows);
        alternate.reset(*viewport_rows);
        *active = ActiveScreen::Primary;
        *selection = None;

        *current_attrs = Attributes::default();
        *current_fg = Color::Default;
        *current_bg = Color::Default;
        *current_link = None;
        *charsets = [Charset::Ascii; 2];
        *gl = 0;

        utf8_buf.clear();
        *last_leader = None;
        *last_printed = None;

        *bracketed_paste = false;
        *focus_reporting = false;
        *cursor_style = *default_cursor_style;
        *cursor_blinking = *default_cursor_blinking;
        *cursor_visible = true;
        *cursor_key_app_mode = false;
        *autowrap = true;
        *origin_mode = false;
        *mouse_tracking = MouseTrackingMode::Off;
        *mouse_encoding = MouseEncoding::Default;
        *sync_output = SyncOutput::default();
    }
}
