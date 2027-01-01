use std::path::Path;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

pub const MARK_ENV: &str = "HAETTY_TEST_BESIDE_CONSOLE";
const CONSOLE_EXE: &str = "haetty-headless.exe";

pub fn ran_beside_console(test: &str, limit: Duration) -> bool {
    if std::env::var_os(MARK_ENV).is_some_and(|v| v == test) {
        return false;
    }
    let name: String = test.chars().map(|c| if c.is_ascii_alphanumeric() { c } else { '-' }).take(24).collect();
    let dir = crate::run_dir(&format!("beside-{name}-{:08x}", hash(test)));
    let me = std::env::current_exe().expect("this test program's path");
    let copy = dir.join("test.exe");
    for to in [&copy, &dir.join(CONSOLE_EXE)] {
        link_or_copy(&me, to);
    }
    let said = dir.join("said.txt");
    let out = std::fs::File::create(crate::check(&said)).expect("the copy's output file");
    let mut start = Command::new(&copy);
    start
        .args(["--exact", test, "--nocapture", "--test-threads", "1"])
        .env(MARK_ENV, test)
        .env("HAETTY_TEST_TMP", &dir)
        .stdin(Stdio::null())
        .stderr(out.try_clone().expect("the copy's output file"))
        .stdout(out);
    let mut child = crate::platform::starting(|| start.spawn()).unwrap_or_else(|e| panic!("{}: {e}", copy.display()));
    let end = Instant::now() + limit;
    let status = loop {
        match child.try_wait().expect("waiting for the copy") {
            Some(status) => break Some(status),
            None if Instant::now() < end => std::thread::sleep(Duration::from_millis(20)),
            None => {
                let _ = child.kill();
                let _ = child.wait();
                break None;
            }
        }
    };
    let text = String::from_utf8_lossy(&std::fs::read(&said).unwrap_or_default()).into_owned();
    let Some(status) = status else {
        panic!("{test}: its copy was still running after {limit:?} (pid {}, ended)\n{text}", child.id())
    };
    assert!(status.success(), "{test} failed in its copy ({status})\n{text}");
    assert!(text.contains("test result: ok. 1 passed;"), "{test}: the copy did not run exactly one test\n{text}");
    crate::remove_dir_all(&dir);
    true
}

fn hash(text: &str) -> u32 {
    text.bytes().fold(0x811c_9dc5, |h, b| (h ^ u32::from(b)).wrapping_mul(0x0100_0193))
}

fn link_or_copy(from: &Path, to: &Path) {
    if std::fs::hard_link(from, crate::check(to)).is_err() {
        std::fs::copy(from, to).unwrap_or_else(|e| panic!("{}: {e}", to.display()));
    }
}
