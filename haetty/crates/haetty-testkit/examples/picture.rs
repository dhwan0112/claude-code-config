use std::io::Write;
use std::time::{Duration, Instant};

fn arg(n: usize, default: u32) -> u32 {
    std::env::args().nth(n).and_then(|v| v.parse().ok()).unwrap_or(default)
}

fn main() {
    let fps = arg(1, 30).clamp(1, 120);
    let (cols, rows) = (arg(2, 30), arg(3, 8));
    let tick = Duration::from_nanos(1_000_000_000 / u64::from(fps));
    let mut out = std::io::stdout().lock();
    let _ = out.write_all(b"\x1b[?25l\x1b[2J");
    let start = Instant::now();
    let mut step = 0u32;
    loop {
        let mut text = String::from("\x1b[H");
        text.push_str(&haetty_testkit::picture::frame(cols, rows, step).join("\r\n"));
        if out.write_all(text.as_bytes()).and_then(|()| out.flush()).is_err() {
            return;
        }
        step = step.wrapping_add(1);
        let next = start + tick * step;
        if let Some(wait) = next.checked_duration_since(Instant::now()) {
            std::thread::sleep(wait);
        }
    }
}
