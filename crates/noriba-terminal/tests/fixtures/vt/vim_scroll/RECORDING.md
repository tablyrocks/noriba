# vim_scroll

- Recorded: 2026-09-30 on macOS 26.3.1, vim 9.1 (2024 Jan 02, compiled Jan 16 2026)
- Command: `cargo run -p noriba-pty --example vt_record -- vim_scroll/script.txt vim_scroll/output.bin -- /usr/bin/vim -u NONE -N -i NONE lines.txt`
- Size: 80x24, `TERM=xterm-256color`, `LANG=en_US.UTF-8`, fresh `$HOME` / cwd holding `lines.txt` ("line 001".."line 200")
- Recorded bytes: 2109 (10 DECSTBM, 0 RI/IL lines matching the sanity grep)
- Expected screen: derived by hand from `lines.txt` and the key script (see the comments in `expected.txt`), not copied from noriba's output.
- Reference: tmux 3.7c served as the independent reference emulator (Terminal.app cannot be driven from the agent). The same command and keys were run in `tmux -L noriba-ref new-session -d -x 80 -y 24` with `send-keys` and read back with `capture-pane -p`; every row listed in `expected.txt` matched the tmux screen exactly (0 mismatches). No `expected.txt` correction was needed.
