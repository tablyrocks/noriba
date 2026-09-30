# vim_vsplit

- Recorded: 2026-10-01 on macOS 26.3.1, vim 9.1 (2024 Jan 02, compiled Jan 16 2026, patches 1-1752)
- Command: `cargo run -p noriba-pty --example vt_record -- vim_vsplit/script.txt vim_vsplit/output.bin -- /usr/bin/vim -u NONE -N -i NONE lines.txt`
- Size: 80x24, `TERM=xterm-256color`, `LANG=en_US.UTF-8`, fresh `$HOME` / cwd holding `lines.txt` ("line 001".."line 200"); `-u NONE` / `-i NONE` keep the user's `~/.vimrc` / `~/.viminfo` out of it
- Recorded bytes: 32863 (1 DECSTBM, 0 RI/IL/DL). Re-recording gives byte-identical output.
- What it exercises: a vertical split cannot be scrolled with a (top / bottom) scroll region, so vim redraws each scrolled window row by row with absolute cursor moves (`CSI row;42H` for the right window, rows ending exactly at the last column) and leaves the other window, the `|` separator column and both status lines alone. The golden checks that the right window's rewrites land in columns 41-79 and the left window's in columns 0-39.
- Expected screen: derived by hand from `lines.txt` and the key script (see the comments in `expected.txt`), not copied from noriba's output: the new window is on the left and current, widths 40 + separator + 39, 22 text rows, status row 22 (`lines.txt` at column 0 and at column 41 because the left status line also covers the separator column), `scrolloff` = 0.
- Reference: tmux 3.7c, run as for `vim_page` (`tmux -L noriba-ref -f /dev/null new-session -d -x 80 -y 24`, `send-keys` with the same keys, `capture-pane -p`); every row listed in `expected.txt` matched the tmux screen (0 mismatches).
- Correction to the hand derivation: the command line (row 23) was first expected to still show `:vsplit`; the reference showed it blank (vim clears it when it redraws after the split), so `expected.txt` lists row 23 as empty.
