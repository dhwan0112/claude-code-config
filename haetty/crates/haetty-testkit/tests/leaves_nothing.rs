#![cfg(windows)]

use std::io::{BufRead, BufReader, Read};
use std::process::{Command, Stdio};
use std::sync::mpsc::{channel, RecvTimeoutError};
use std::time::{Duration, SystemTime};

use haetty_testkit::held::Held;

const HOW: &str = "HAETTY_TEST_LEAVES_A_PROGRAM";

#[test]
fn leaves_a_program() {
    let Some(how) = std::env::var_os(HOW) else { return };
    haetty_testkit::run_dir("leaves-a-program");
    let ping = Command::new("ping.exe")
        .args(["-n", "300", "127.0.0.1"])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::inherit())
        .spawn()
        .unwrap();
    eprintln!("left {}", ping.id());
    std::mem::forget(ping);
    if how == "killed" {
        std::thread::sleep(Duration::from_secs(120));
    }
    assert!(how != "failing", "fails on purpose");
}

fn left_by_a_test(how: &str, keep: bool) -> (Option<i32>, bool) {
    let mut c = Command::new(std::env::current_exe().unwrap());
    c.args(["--exact", "leaves_a_program", "--nocapture"]).env(HOW, how).env_remove("HAETTY_TEST_KEEP_LEFT");
    if keep {
        c.env("HAETTY_TEST_KEEP_LEFT", "1");
    }
    let mut test = c.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::piped()).spawn().unwrap();
    let mut told = BufReader::new(test.stderr.take().unwrap());
    let mut left = None;
    let mut line = String::new();
    while left.is_none() && told.read_line(&mut line).unwrap() > 0 {
        let pid = line.trim().strip_prefix("left ").map(|pid| pid.parse().unwrap());
        left = pid.and_then(|pid| Held::of(pid, SystemTime::now()));
        line.clear();
    }
    let left = left.expect("the program that the test leaves");
    if how == "killed" {
        test.kill().unwrap();
    }
    let code = test.wait().unwrap().code();
    let (tx, rx) = channel();
    std::thread::spawn(move || {
        let _ = told.read_to_end(&mut Vec::new());
        let _ = tx.send(());
    });
    let ended = rx.recv_timeout(Duration::from_secs(if keep { 3 } else { 30 })) != Err(RecvTimeoutError::Timeout);
    if !ended {
        left.end();
    }
    (code, ended)
}

#[test]
fn what_a_test_process_leaves_ends_with_it_and_its_exit_code_stays() {
    assert_eq!(left_by_a_test("passing", false), (Some(0), true), "a test that passes");
    assert_eq!(left_by_a_test("failing", false), (Some(101), true), "a test that fails");
    assert_eq!(left_by_a_test("killed", false), (Some(1), true), "a test process that is killed");
    assert_eq!(left_by_a_test("passing", true), (Some(0), false), "HAETTY_TEST_KEEP_LEFT keeps it for counting");
}
