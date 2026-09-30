# htop

- Recorded: 2026-10-01 on macOS 26.3.1, htop 3.5.3 (Homebrew)
- Command (run from `crates/noriba-terminal/tests/fixtures/vt`): `cargo run -p noriba-pty --example vt_record -- htop/script.txt htop/output.bin -- /bin/sh -c 'unset XDG_CONFIG_HOME; mkdir -p "$HOME/.config/htop" && cp <abs path>/htop/htoprc "$HOME/.config/htop/htoprc" && { sleep 60 & sleep 0.3; exec /opt/homebrew/bin/htop -p $!; }'`
- Size: 80x24, `TERM=xterm-256color`, `LANG=en_US.UTF-8`; `$HOME` is the recorder's fresh temporary directory, so htop reads and rewrites only the copy of `htoprc` there — the user's `~/.config/htop/htoprc` is never read or written, and the committed `htoprc` is never modified
- Determinism: a live htop screen shows the machine's processes, user name, CPU / memory / load / uptime. `htoprc` removes all of that: a single `Blank` header meter (`header_layout=one_100`, `header_margin=0`), no screen tabs, no mouse, only the `STATE` and `Command` columns (no PID / USER / TIME), and `-p` limits the list to one `sleep 60` started by the wrapper (`sleep 0.3` lets it exec before htop reads its command line; htop is started with `update_process_names=0`). With `delay=5` the script's 3 s wait covers about six refresh cycles; htop sends only the changed cells, and nothing changes, so re-recording gives byte-identical output (checked twice).
- Recorded bytes: 489 (1 DECSTBM `CSI 1;24 r`, 3 VPA `CSI d`, 0 RI/IL/DL); scanned for user / host names and absolute paths: none.
- The `sleep 60` receives SIGHUP when the PTY closes after `q`; no process is left behind.
- Expected screen: derived by hand from `htoprc` and htop's fixed layout (see the comments in `expected.txt`), not copied from noriba's output.
- Reference: tmux 3.7c (`tmux -L noriba-ref -f /dev/null new-session -d -x 80 -y 24`, status off, `env -i` with a fresh `HOME`, the same wrapper command, `capture-pane -p` after 3 s); every row listed in `expected.txt` and the cursor matched the tmux screen (0 mismatches). No `expected.txt` correction was needed.
- Scope: htop's own scrolling / resize are not recorded here; the pane half of VT-006 is `tmux_split`, and resizing is covered by the random-resize invariant test.
