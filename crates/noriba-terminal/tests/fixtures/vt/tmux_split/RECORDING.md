# tmux_split

- Recorded: 2026-09-30 on macOS 26.3.1, tmux 3.7c
- Command: `cargo run -p noriba-pty --example vt_record -- tmux_split/script.txt tmux_split/output.bin -- /opt/homebrew/bin/tmux -f <abs path>/tmux_split/tmux.conf -L noriba-vt new-session`
- Size: 80x24, `TERM=xterm-256color`, `LANG=en_US.UTF-8`, `/bin/sh` with `PS1='$ '` (see `tmux.conf`, keeps the user / host name out of the recording)
- Recorded bytes: 1803 (6 DECSTBM, 0 RI/IL in the first recording; the scenario scrolls only the top pane's region)
- Expected screen: derived from the key script (`seq 1 40` in the top pane), with the pane geometry taken from the reference.
- Reference: tmux 3.7c nested inside an outer reference tmux (`-L noriba-ref` outer, `-L noriba-vt2` inner, `TMUX` unset for the inner one), `capture-pane -p` of the outer pane.
- Correction to the plan's hand derivation: the plan assumed top pane rows 0-10 / separator 11 / bottom pane 12-23. The reference shows top pane rows 0-11 (the larger half goes to the top pane: 23 = 12 + 11), separator row 12, bottom pane rows 13-23. So the top pane shows `30`..`40` in rows 0-10 with the shell prompt in row 11, and `expected.txt` lists rows 0-10 as `30`..`40` (not `31`..`40` in rows 0-9). Everything else follows the plan (prompt row and bottom pane are not compared).
