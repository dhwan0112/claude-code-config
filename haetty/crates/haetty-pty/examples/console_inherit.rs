//! Whether a program that `std::process::Command` starts while [`haetty_pty::Console::start`] starts its own keeps
//! that program's pipes open after it has ended, on Windows (stage PW5's item F1, the record). A measurement: the
//! gates build it and never run it.
//!
//! ```text
//! cargo run --release -p haetty-pty --example console_inherit --target x86_64-pc-windows-gnu -- [MODE] [ROUNDS]
//! ```
//! MODE is `race` (the default), `lock` or `none`. Three threads start `PING.EXE -n 2 127.0.0.1` (about a second)
//! through `std::process::Command`, without a window, each keeping at most eight of them running (`none`: no
//! threads). ROUNDS times (default 2000) the main thread opens a console on Windows' own host, starts
//! `PING.EXE -n 30 127.0.0.1` on it, ends that program by its handle and reads its standard output: a round is late
//! when that output has not ended one second after the program was gone. With `lock` every start of either kind
//! takes one mutex, so none happens inside another. The last line names the mode, the rounds, the threads' starts,
//! the late rounds, the rounds whose output had not ended 16 s after, and the latest end; the exit code is 1 when a
//! round was late. It writes no file. After the last round, what it started has ended when it returns. An error
//! (exit code 3: no console, a program not started, or one not gone 10 s after its end) returns at once: the threads'
//! `PING.EXE`s (about a second each) and a program that was not gone (up to 30 s) are left to end by themselves.

#[cfg(not(windows))]
fn main() {
    println!("console_inherit measures Windows' handle inheritance: there is nothing to run on this platform");
}

#[cfg(windows)]
fn main() {
    std::process::exit(measure::run());
}

#[cfg(windows)]
mod measure {
    use std::fs::File;
    use std::io::Read;
    use std::os::windows::process::CommandExt;
    use std::process::{Child, Command, Stdio};
    use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
    use std::sync::{Arc, Mutex};
    use std::time::{Duration, Instant};

    use haetty_pty::{CommandSpec, Console, Piped, PtyOptions, PtySize};

    const PING: &str = r"C:\Windows\System32\PING.EXE";
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    const THREADS: usize = 3;
    const RUNNING_PER_THREAD: usize = 8;

    pub fn run() -> i32 {
        let args: Vec<String> = std::env::args().skip(1).collect();
        let mode = args.first().map(String::as_str).unwrap_or("race").to_string();
        let rounds: usize = args.get(1).and_then(|s| s.parse().ok()).unwrap_or(2000);
        if !["race", "lock", "none"].contains(&mode.as_str()) {
            eprintln!("usage: console_inherit [race|lock|none] [ROUNDS]");
            return 2;
        }
        let lock = Arc::new(Mutex::new(()));
        let stop = Arc::new(AtomicBool::new(false));
        let started = Arc::new(AtomicUsize::new(0));
        let threads: Vec<_> = (0..if mode == "none" { 0 } else { THREADS })
            .map(|_| {
                let (lock, stop, started, locked) = (lock.clone(), stop.clone(), started.clone(), mode == "lock");
                std::thread::spawn(move || starter(&lock, &stop, &started, locked))
            })
            .collect();
        let own = PtyOptions { conpty_sideload: false, conpty_embedded: false, ..PtyOptions::default() };
        let (mut late, mut never, mut latest) = (0usize, 0usize, Duration::ZERO);
        for round in 0..rounds {
            let (console, shown, _keys) = match Console::open(PtySize::cells(120, 30), &own) {
                Ok(opened) => opened,
                Err(e) => {
                    eprintln!("round {round}: no console: {e}");
                    return 3;
                }
            };
            drain(shown);
            let spec = CommandSpec::new(PING).args(["-n", "30", "127.0.0.1"]);
            let guard = (mode == "lock").then(|| lock.lock().unwrap_or_else(|p| p.into_inner()));
            let piped = console.start(&spec);
            drop(guard);
            let Piped { program, stdin: _stdin, stdout, stderr: _stderr } = match piped {
                Ok(piped) => piped,
                Err(e) => {
                    eprintln!("round {round}: not started: {e}");
                    return 3;
                }
            };
            if !program.end(Duration::from_secs(10)) {
                eprintln!("round {round}: the program was not gone 10 s after its end");
                return 3;
            }
            let gone = Instant::now();
            if !ends_within(&stdout, Duration::from_secs(1)) {
                late += 1;
                if ends_within(&stdout, Duration::from_secs(15)) {
                    latest = latest.max(gone.elapsed());
                    println!("round {round}: its output ended {:?} after the program was gone", gone.elapsed());
                } else {
                    never += 1;
                    println!("round {round}: its output had not ended 16 s after the program was gone");
                }
            }
            drop(console);
        }
        stop.store(true, Ordering::SeqCst);
        for t in threads {
            let _ = t.join();
        }
        println!(
            "console_inherit mode={mode} rounds={rounds} starts={} late={late} never={never} latest={latest:?}",
            started.load(Ordering::SeqCst)
        );
        i32::from(late > 0)
    }

    fn starter(lock: &Mutex<()>, stop: &AtomicBool, started: &AtomicUsize, locked: bool) {
        let mut running: Vec<Child> = Vec::new();
        while !stop.load(Ordering::SeqCst) {
            running.retain_mut(|c| matches!(c.try_wait(), Ok(None)));
            if running.len() >= RUNNING_PER_THREAD {
                std::thread::sleep(Duration::from_millis(20));
                continue;
            }
            let mut ping = Command::new(PING);
            ping.args(["-n", "2", "127.0.0.1"])
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .creation_flags(CREATE_NO_WINDOW);
            let guard = locked.then(|| lock.lock().unwrap_or_else(|p| p.into_inner()));
            let child = ping.spawn();
            drop(guard);
            match child {
                Ok(child) => {
                    running.push(child);
                    started.fetch_add(1, Ordering::SeqCst);
                }
                Err(e) => {
                    eprintln!("PING.EXE not started: {e}");
                    std::thread::sleep(Duration::from_millis(200));
                }
            }
        }
        for mut child in running {
            let _ = child.wait();
        }
    }

    fn drain(mut from: File) {
        std::thread::spawn(move || {
            let mut buf = [0u8; 4096];
            while let Ok(1..) = from.read(&mut buf) {}
        });
    }

    fn ends_within(from: &File, wait: Duration) -> bool {
        let Ok(mut from) = from.try_clone() else { return false };
        let (told, ended) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let mut buf = [0u8; 256];
            while let Ok(1..) = from.read(&mut buf) {}
            let _ = told.send(());
        });
        ended.recv_timeout(wait).is_ok()
    }
}
