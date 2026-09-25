// spike-04-pty-unix: portable-pty unix backend + zsh dialogue.
// Pass conditions:
//   1. zsh process spawns
//   2. `ls` send + stdout receive
//   3. `echo あいう` UTF-8 round-trip
//   4. Ctrl+C interrupts foreground process
//
// This spike validates `portable-pty`'s unix backend (`openpty` on top of
// the real macOS `posix_openpt`/`forkpty` machinery) fully independent of
// Cocoa/Metal/CoreText — pure Rust process management + stdio. It mirrors
// the shape of the existing Windows ConPTY backend at
// `crates/noriba-pty/src/conpty.rs` in the main noriba workspace (see
// notes.md for the side-by-side API comparison), but keeps the test driver
// inline in `main` rather than behind a `Pty` trait impl, since this is a
// throwaway feasibility spike, not production code.

use portable_pty::{CommandBuilder, PtySize, native_pty_system};
use std::io::{Read, Write};
use std::time::Duration;

fn main() {
    let pty_system = native_pty_system();
    let pair = pty_system
        .openpty(PtySize {
            rows: 24,
            cols: 80,
            pixel_width: 0,
            pixel_height: 0,
        })
        .expect("openpty failed");

    // Spawn zsh — macOS's default login shell since Catalina.
    let mut cmd = CommandBuilder::new("zsh");
    cmd.env("TERM", "xterm-256color");
    cmd.env("LANG", "en_US.UTF-8");
    cmd.env("LC_ALL", "en_US.UTF-8");

    let mut child = pair.slave.spawn_command(cmd).expect("spawn zsh failed");
    // Close the slave side in the parent process — the child now owns the
    // only remaining reference, so the master side observes EOF once the
    // child (and any of its descendants) closes the pty.
    drop(pair.slave);

    let mut reader = pair.master.try_clone_reader().expect("clone reader failed");
    let mut writer = pair.master.take_writer().expect("take writer failed");

    // Reader thread: drains PTY output to stdout as it arrives and exits
    // cleanly on EOF (Ok(0)) rather than trying to outlive `child.wait()`.
    // The parent joins this thread after `child.wait()` returns below, so
    // by the time `main` exits, all buffered output has been flushed.
    let reader_handle = std::thread::spawn(move || {
        let mut buf = [0u8; 1024];
        loop {
            match reader.read(&mut buf) {
                Ok(0) => break,
                Ok(n) => {
                    let s = String::from_utf8_lossy(&buf[..n]);
                    print!("{s}");
                    let _ = std::io::stdout().flush();
                }
                Err(e) => {
                    eprintln!("[spike-04] reader error: {e}");
                    break;
                }
            }
        }
    });

    // Give zsh time to print its initial prompt.
    std::thread::sleep(Duration::from_millis(500));

    // Test 1: `ls` — verifies stdout round-trips through the PTY.
    writeln!(writer, "ls").expect("write ls");
    std::thread::sleep(Duration::from_millis(500));

    // Test 2: UTF-8 round-trip.
    writeln!(writer, "echo あいう").expect("write echo あいう");
    std::thread::sleep(Duration::from_millis(500));

    // Extra: capture macOS default zsh environment (ZDOTDIR / HISTFILE) for
    // notes.md. Quoted so zsh does not treat the brackets as a glob pattern
    // (an earlier unquoted attempt hit "no matches found" on empty values).
    writeln!(writer, "echo \"ZDOTDIR=[$ZDOTDIR] HISTFILE=[$HISTFILE]\"").expect("write env probe");
    std::thread::sleep(Duration::from_millis(500));

    // Test 3: Ctrl+C interrupt — spawn `sleep 10` then send SIGINT via the
    // terminal's control character (0x03), not `child.kill()`, since the
    // point is to validate that the PTY line discipline itself delivers
    // the interrupt to the foreground process group.
    writeln!(writer, "sleep 10").expect("write sleep 10");
    std::thread::sleep(Duration::from_millis(500));
    write!(writer, "\x03").expect("write Ctrl+C");
    std::thread::sleep(Duration::from_millis(500));

    // Cleanup: exit shell.
    writeln!(writer, "exit").expect("write exit");
    std::thread::sleep(Duration::from_millis(500));

    drop(writer);
    let _ = child.wait();
    reader_handle.join().expect("reader thread panicked");

    println!("\n[spike-04] Session ended successfully");
}
