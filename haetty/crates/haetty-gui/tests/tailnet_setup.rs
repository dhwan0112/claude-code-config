#![cfg(unix)]

mod common;

use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::Duration;

struct Run {
    code: i32,
    out: String,
}

fn fake(dir: &Path, name: &str, exit: i32) -> PathBuf {
    let bin = dir.join("fakebin");
    std::fs::create_dir_all(&bin).unwrap();
    let log = dir.join(format!("{name}.log"));
    let path = bin.join(name);
    haetty_testkit::executable_script(&path, format!("#!/bin/sh\necho \"$@\" >> '{}'\nexit {exit}\n", log.display()));
    log
}

fn setup(dir: &Path, stdin: &str, systemctl_exit: i32) -> Run {
    fake(dir, "systemctl", systemctl_exit);
    fake(dir, "loginctl", 0);
    let mut c = Command::new(common::bin());
    c.args(["remote", "tailnet-setup"])
        .env("HAETTY_INSTANCE", "dev")
        .env("HAETTY_CONFIG_DIR", dir.join("config"))
        .env("PATH", format!("{}:/usr/bin:/bin", dir.join("fakebin").display()))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    haetty_testkit::isolated(&mut c, dir);
    let mut child = c.spawn().unwrap();
    child.stdin.take().unwrap().write_all(stdin.as_bytes()).unwrap();
    let o = haetty_testkit::output_within(child, Duration::from_secs(30), "haetty remote tailnet-setup");
    Run { code: o.status.code().unwrap_or(-1), out: String::from_utf8_lossy(&o.stdout).into_owned() }
}

fn unit(dir: &Path) -> PathBuf {
    dir.join("home/.config/systemd/user/haetty-daemon-dev.service")
}

fn asked(dir: &Path, name: &str) -> Vec<String> {
    std::fs::read_to_string(dir.join(format!("{name}.log")))
        .map(|t| t.lines().map(str::to_string).collect())
        .unwrap_or_default()
}

#[test]
fn without_a_bare_enter_nothing_is_written_or_run() {
    let dir = haetty_testkit::run_dir("tsetup-cancel");
    for input in ["", "y\n", "no\r\n", " \n"] {
        let r = setup(&dir, input, 0);
        assert_eq!(r.code, 1, "{input:?}: {}", r.out);
        assert!(r.out.contains("cancelled; nothing was written or run"), "{input:?}: {}", r.out);
        assert!(
            r.out.contains("systemctl --user enable --now haetty-daemon-dev.service"),
            "the plan is shown first: {}",
            r.out
        );
        assert!(!unit(&dir).exists(), "{input:?}: a unit was written");
        assert!(asked(&dir, "systemctl").is_empty() && asked(&dir, "loginctl").is_empty(), "{input:?}");
    }
    haetty_testkit::remove_dir_all(&dir);
}

#[test]
fn enter_writes_the_unit_runs_the_two_systemctl_commands_and_prints_the_machine_steps() {
    let dir = haetty_testkit::run_dir("tsetup-enter");
    let r = setup(&dir, "\n", 0);
    assert_eq!(r.code, 0, "{}", r.out);
    let text = std::fs::read_to_string(unit(&dir)).unwrap();
    let exe = common::bin();
    assert!(text.contains(&format!("ExecStart=\"{}\" daemon\n", exe.display())), "{text}");
    assert!(text.contains("Environment=HAETTY_INSTANCE=dev\n") && text.contains("WantedBy=default.target"), "{text}");
    assert_eq!(asked(&dir, "systemctl"), ["--user daemon-reload", "--user enable --now haetty-daemon-dev.service"]);
    assert!(asked(&dir, "loginctl").is_empty(), "loginctl is never run");
    assert!(r.out.contains("loginctl enable-linger $USER"), "printed as a step of the person's: {}", r.out);
    assert!(!dir.join("config").join("config").exists(), "the config file is not written");
    let again = setup(&dir, "\n", 0);
    assert_eq!(again.code, 0, "{}", again.out);
    assert!(again.out.contains("the file is there already, the same"), "{}", again.out);
    haetty_testkit::remove_dir_all(&dir);
}

#[test]
fn a_systemctl_that_fails_is_reported_and_the_old_unit_is_kept_as_a_backup() {
    let dir = haetty_testkit::run_dir("tsetup-fail");
    std::fs::create_dir_all(unit(&dir).parent().unwrap()).unwrap();
    std::fs::write(unit(&dir), "old unit\n").unwrap();
    let r = setup(&dir, "\n", 1);
    assert_eq!(r.code, 1, "{}", r.out);
    assert!(r.out.contains("failed: systemctl --user daemon-reload"), "{}", r.out);
    assert!(asked(&dir, "loginctl").is_empty());
    assert_eq!(std::fs::read_to_string(unit(&dir).with_extension("service.bak")).unwrap(), "old unit\n");
    haetty_testkit::remove_dir_all(&dir);
}

#[test]
fn uninstall_is_refused_with_2_without_an_input_and_runs_nothing() {
    let dir = haetty_testkit::run_dir("tsetup-uninstall");
    fake(&dir, "systemctl", 0);
    fake(&dir, "loginctl", 0);
    std::fs::create_dir_all(unit(&dir).parent().unwrap()).unwrap();
    std::fs::write(unit(&dir), "old unit\n").unwrap();
    let mut c = Command::new(common::bin());
    c.args(["remote", "tailnet-setup", "--uninstall"])
        .env("HAETTY_INSTANCE", "dev")
        .env("HAETTY_CONFIG_DIR", dir.join("config"))
        .env("PATH", format!("{}:/usr/bin:/bin", dir.join("fakebin").display()))
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    haetty_testkit::isolated(&mut c, &dir);
    let o = haetty_testkit::output_within(c.spawn().unwrap(), Duration::from_secs(30), "haetty remote tailnet-setup");
    let out = String::from_utf8_lossy(&o.stdout);
    assert_eq!(o.status.code(), Some(2), "{out}");
    assert!(out.contains("only on Windows"), "{out}");
    assert!(asked(&dir, "systemctl").is_empty() && asked(&dir, "loginctl").is_empty(), "{out}");
    assert_eq!(std::fs::read_to_string(unit(&dir)).unwrap(), "old unit\n");
    haetty_testkit::remove_dir_all(&dir);
}
