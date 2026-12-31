#![cfg(windows)]

mod common;

use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::Duration;

struct Run {
    code: i32,
    out: String,
}

fn schtasks(dir: &Path, query_exit: i32, create_exit: i32) -> PathBuf {
    let exe = dir.join("fakebin").join("schtasks.exe");
    let log = dir.join("schtasks.log");
    let copy = dir.join("imported.xml");
    let script = format!(
        "$line = ($args -join ' ')\nAdd-Content -LiteralPath '{log}' -Value $line\nif ($args[0] -eq '/Query') {{ if ({query_exit} -eq 0) {{ Write-Output '<Task>old</Task>' }}; exit {query_exit} }}\nif ($args[0] -eq '/Create') {{ Copy-Item -LiteralPath $args[4] -Destination '{copy}'; exit {create_exit} }}\nexit 0\n",
        log = log.display(),
        copy = copy.display()
    );
    haetty_testkit::fake::named(&exe, &script);
    exe
}

fn setup(dir: &Path, args: &[&str], stdin: &str, query_exit: i32, create_exit: i32) -> Run {
    let fake = schtasks(dir, query_exit, create_exit);
    let mut c = Command::new(common::bin());
    c.args(["remote", "tailnet-setup"])
        .args(args)
        .env("HAETTY_INSTANCE", "dev")
        .env("HAETTY_CONFIG_DIR", dir.join("config"))
        .env("HAETTY_STATE_DIR", dir.join("state"))
        .env("HAETTY_TEST_TMP", haetty_testkit::root())
        .env("HAETTY_TEST_SCHTASKS", &fake)
        .env("PATH", dir.join("fakebin"))
        .env("TEMP", dir.join("temp"))
        .env("TMP", dir.join("temp"))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    haetty_testkit::isolated(&mut c, dir);
    std::fs::create_dir_all(dir.join("temp")).unwrap();
    let mut child = c.spawn().unwrap();
    child.stdin.take().unwrap().write_all(stdin.as_bytes()).unwrap();
    let o = haetty_testkit::output_within(child, Duration::from_secs(60), "haetty remote tailnet-setup");
    Run { code: o.status.code().unwrap_or(-1), out: String::from_utf8_lossy(&o.stdout).into_owned() }
}

fn asked(dir: &Path) -> Vec<String> {
    std::fs::read_to_string(dir.join("schtasks.log"))
        .map(|t| t.trim_start_matches('\u{feff}').lines().map(str::to_string).collect())
        .unwrap_or_default()
}

#[test]
fn without_a_bare_enter_nothing_is_imported_or_run() {
    let dir = haetty_testkit::run_dir("tsetup-win-cancel");
    for input in ["", "y\r\n", "no\r\n", " \r\n"] {
        let r = setup(&dir, &[], input, 1, 0);
        assert_eq!(r.code, 1, "{input:?}: {}", r.out);
        assert!(r.out.contains("cancelled; nothing was written or run"), "{input:?}: {}", r.out);
        assert!(r.out.contains("schtasks /Create /TN haetty-daemon-dev /XML"), "the plan is shown first: {}", r.out);
        assert!(asked(&dir).iter().all(|l| l.starts_with("/Query")), "{input:?}: {:?}", asked(&dir));
        assert!(!dir.join("imported.xml").exists(), "{input:?}");
    }
    haetty_testkit::remove_dir_all(&dir);
}

#[test]
fn enter_imports_a_utf_16_task_for_this_user_runs_it_and_removes_the_file() {
    let dir = haetty_testkit::run_dir("tsetup-win-enter");
    let r = setup(&dir, &[], "\r\n", 0, 0);
    assert_eq!(r.code, 0, "{}", r.out);
    let calls = asked(&dir);
    assert_eq!(calls.len(), 3, "{calls:?}");
    assert_eq!(calls[0], "/Query /TN haetty-daemon-dev /XML");
    assert!(calls[1].starts_with("/Create /TN haetty-daemon-dev /XML ") && calls[1].ends_with(" /F"), "{calls:?}");
    assert_eq!(calls[2], "/Run /TN haetty-daemon-dev");
    let bytes = std::fs::read(dir.join("imported.xml")).unwrap();
    assert_eq!(&bytes[..2], [0xFF, 0xFE]);
    let units: Vec<u16> = bytes[2..].chunks(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect();
    let xml = String::from_utf16(&units).unwrap();
    let sid = haetty_proto::transport::current_user_sid().unwrap();
    assert!(xml.contains(&format!("<UserId>{sid}</UserId>")) && xml.contains("<LogonTrigger>"), "{xml}");
    assert!(xml.contains("<RunLevel>LeastPrivilege</RunLevel>") && !xml.contains("HighestAvailable"), "{xml}");
    assert!(xml.contains("HAETTY_INSTANCE=dev") && xml.contains("daemon"), "{xml}");
    assert!(std::fs::read_dir(dir.join("temp")).unwrap().next().is_none(), "the imported file is removed");
    assert_eq!(
        std::fs::read_to_string(dir.join("state").join("haetty-daemon-dev.task.bak.xml")).unwrap().trim(),
        "<Task>old</Task>"
    );
    assert!(r.out.contains("Windows user who uses Tailscale"), "printed as a step of the person's: {}", r.out);
    assert!(!dir.join("config").join("config").exists(), "the config file is not written");
    haetty_testkit::remove_dir_all(&dir);
}

#[test]
fn the_device_question_after_the_task_writes_one_unpinned_line_without_tailscale() {
    let dir = haetty_testkit::run_dir("tsetup-win-device");
    let r = setup(&dir, &[], "\r\nphone\r\nview\r\n\r\n", 1, 0);
    assert_eq!(r.code, 0, "{}", r.out);
    assert!(r.out.contains("Which device may connect?") && r.out.contains("NOT pinned"), "{}", r.out);
    assert_eq!(std::fs::read_to_string(dir.join("config").join("config")).unwrap(), "tailnet-allow = phone/view\n");
    haetty_testkit::remove_dir_all(&dir);
}

#[test]
fn a_schtasks_that_fails_is_reported_and_the_task_is_not_run() {
    let dir = haetty_testkit::run_dir("tsetup-win-fail");
    let r = setup(&dir, &[], "\r\n", 1, 1);
    assert_eq!(r.code, 1, "{}", r.out);
    assert!(r.out.contains("failed: schtasks /Create"), "{}", r.out);
    assert!(asked(&dir).iter().all(|l| !l.starts_with("/Run")), "{:?}", asked(&dir));
    assert!(std::fs::read_dir(dir.join("temp")).unwrap().next().is_none());
    haetty_testkit::remove_dir_all(&dir);
}

#[test]
fn uninstall_asks_first_and_deletes_only_the_task() {
    let dir = haetty_testkit::run_dir("tsetup-win-uninstall");
    let r = setup(&dir, &["--uninstall"], "n\r\n", 0, 0);
    assert_eq!(r.code, 1, "{}", r.out);
    assert!(asked(&dir).iter().all(|l| l.starts_with("/Query")), "{:?}", asked(&dir));
    let r = setup(&dir, &["--uninstall"], "\r\n", 0, 0);
    assert_eq!(r.code, 0, "{}", r.out);
    assert_eq!(asked(&dir).last().unwrap(), "/Delete /TN haetty-daemon-dev /F");
    let r = setup(&dir, &["--uninstall"], "\r\n", 1, 0);
    assert_eq!(r.code, 0, "{}", r.out);
    assert!(r.out.contains("there is no task"), "{}", r.out);
    haetty_testkit::remove_dir_all(&dir);
}

#[test]
fn without_an_input_it_refuses_and_asks_schtasks_nothing() {
    let dir = haetty_testkit::run_dir("tsetup-win-noinput");
    let fake = schtasks(&dir, 1, 0);
    let mut c = Command::new(common::bin());
    c.args(["remote", "tailnet-setup"])
        .env("HAETTY_INSTANCE", "dev")
        .env("HAETTY_CONFIG_DIR", dir.join("config"))
        .env("HAETTY_STATE_DIR", dir.join("state"))
        .env("HAETTY_TEST_TMP", haetty_testkit::root())
        .env("HAETTY_TEST_SCHTASKS", &fake)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    haetty_testkit::isolated(&mut c, &dir);
    let o = haetty_testkit::output_within(c.spawn().unwrap(), Duration::from_secs(30), "haetty remote tailnet-setup");
    let err = String::from_utf8_lossy(&o.stderr);
    assert_eq!(o.status.code(), Some(2), "{err}");
    assert!(err.contains("Nothing was read or changed"), "{err}");
    assert!(asked(&dir).is_empty() && !dir.join("config").exists(), "{:?}", asked(&dir));
    haetty_testkit::remove_dir_all(&dir);
}
