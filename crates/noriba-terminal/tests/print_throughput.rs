//! v0.4.14 perf budget: the ASCII print hot path. Ignored by default; run
//! with
//! `cargo test -p noriba-terminal --release --test print_throughput -- --ignored --nocapture`
//! and compare the printed time against the base measurement recorded in
//! the v0.4.14 spec (budget: at most +15%).

use noriba_terminal::Terminal;
use std::time::Instant;

#[test]
#[ignore = "benchmark; run in release with --ignored --nocapture"]
fn ascii_lines_into_80x24() {
    // 79 printable ASCII characters + CRLF per line, ~25 MB in total.
    let line: Vec<u8> = (0..79u8).map(|i| b'!' + i % 94).chain(*b"\r\n").collect();
    let total = 25 * 1024 * 1024;
    let data: Vec<u8> = line.iter().copied().cycle().take(total).collect();

    let mut t = Terminal::new(80, 24);
    let start = Instant::now();
    // PTY-sized chunks, as the reader thread delivers them.
    for chunk in data.chunks(64 * 1024) {
        t.feed(chunk);
    }
    let elapsed = start.elapsed();
    std::hint::black_box(t.cursor());
    println!(
        "print_throughput: {} bytes in {:.1} ms ({:.1} MB/s)",
        data.len(),
        elapsed.as_secs_f64() * 1000.0,
        data.len() as f64 / elapsed.as_secs_f64() / 1_000_000.0
    );
}
