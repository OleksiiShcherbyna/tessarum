//! `cargo xtask throughput`: how fast a terminal takes a big stream of output. Run it inside the
//! terminal under test; every case prints a stream to the screen and reports the megabytes per
//! second it took for the terminal to accept it (the write only finishes as fast as the terminal
//! reads). The median of three runs, the same streams for every terminal.

use std::io::Write;
use std::time::Instant;

const MB: usize = 1_000_000;

fn ascii(total: usize) -> Vec<u8> {
    let line =
        b"The quick brown fox jumps over the lazy dog 0123456789 abcdefghijklmnopqrstuvwxyz\n";
    line.iter().cycle().take(total).copied().collect()
}

fn sgr16(total: usize) -> Vec<u8> {
    let mut out = Vec::with_capacity(total + 64);
    let mut i = 0u32;
    while out.len() < total {
        let colour = 30 + i % 8;
        out.extend_from_slice(
            format!(
                "\x1b[{colour}mcolored words in sixteen colours \x1b[1;{colour}mbold \x1b[0m{i}\n"
            )
            .as_bytes(),
        );
        i += 1;
    }
    out
}

fn truecolor(total: usize) -> Vec<u8> {
    let mut out = Vec::with_capacity(total + 64);
    let mut i = 0u32;
    while out.len() < total {
        let (r, g, b) = (i * 7 % 256, i * 13 % 256, i * 29 % 256);
        out.extend_from_slice(
            format!("\x1b[38;2;{r};{g};{b}mtrue colour text number {i} \x1b[48;2;{b};{r};{g}mwith a background\x1b[0m\n")
                .as_bytes(),
        );
        i += 1;
    }
    out
}

fn unicode(total: usize) -> Vec<u8> {
    let line =
        "Привет, мир! Это обычный русский текст │ 日本語のテキストと漢字 ┌──┬──┐ ░▒▓█ café\n";
    line.as_bytes()
        .iter()
        .cycle()
        .take(total)
        .copied()
        .collect()
}

fn seq(total: usize) -> Vec<u8> {
    let mut out = Vec::with_capacity(total + 16);
    let mut n = 1u32;
    while out.len() < total {
        out.extend_from_slice(n.to_string().as_bytes());
        out.push(b'\n');
        n += 1;
    }
    out
}

fn push(data: &[u8]) -> f64 {
    let stdout = std::io::stdout();
    let mut out = stdout.lock();
    let start = Instant::now();
    for chunk in data.chunks(1 << 16) {
        if out.write_all(chunk).is_err() {
            break;
        }
    }
    let _ = out.flush();
    start.elapsed().as_secs_f64()
}

pub fn command() -> super::Result<()> {
    let total = 64 * MB;
    let cases: Vec<(&str, Vec<u8>)> = vec![
        ("plain ASCII", ascii(total)),
        ("colours (16, bold, reset)", sgr16(total)),
        ("true colour", truecolor(total)),
        ("Unicode (Cyrillic, CJK, boxes)", unicode(total)),
        ("seq (short lines)", seq(total)),
    ];
    let mut results = Vec::new();
    for (name, data) in &cases {
        let mut runs: Vec<f64> = (0..3).map(|_| push(data)).collect();
        runs.sort_by(|a, b| a.total_cmp(b));
        results.push((*name, data.len(), runs[1]));
    }
    // Clear the screen of what was printed, then the table.
    print!("\x1b[2J\x1b[H");
    println!("{:<34} {:>8} {:>9}", "stream", "MB", "MB/s");
    for (name, len, secs) in results {
        println!(
            "{name:<34} {:>8.0} {:>9.0}",
            len as f64 / MB as f64,
            len as f64 / MB as f64 / secs
        );
    }
    Ok(())
}
