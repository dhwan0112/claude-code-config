//! Windows: the proxy folder's console `haetty.exe` (this program under that name, `haetty.path` beside it) started
//! with pipes, as a client or a shell's redirection starts it: the arguments, the bytes in both directions and the
//! exit code pass through, and the program it starts is not told of a terminal that is not there. With this file
//! `cargo test` builds `haetty-headless.exe`, which haetty-gui's tests of the proxy folder (`tests/mcp_stdio.rs`,
//! `tests/mcp_install.rs`) look for beside their `haetty.exe`.

#![cfg(windows)]

use std::io::Write as _;
use std::process::{Command, Stdio};

#[test]
fn pipes_arguments_and_the_exit_code_pass_through() {
    let dir = haetty_testkit::run_dir("shim-pipes");
    let seen = dir.join("seen.txt");
    let target = dir.join("app").join("haetty.exe");
    let script = format!(
        "$text = [Console]::In.ReadToEnd()\n\
         [IO.File]::WriteAllLines('{}', [string[]]@(\"marker=$env:{}\", \"args=$($args -join '|')\"))\n\
         [Console]::Out.Write('got:' + ($text -replace \"`r?`n\", '|'))\n\
         exit 7\n",
        seen.display(),
        haetty_cc::proxy::CONSOLE_INPUT_ENV
    );
    haetty_testkit::fake::named(&target, &script);
    let proxy = dir.join("bin");
    std::fs::create_dir_all(haetty_testkit::check(&proxy)).unwrap();
    let shim = proxy.join("haetty.exe");
    if std::fs::hard_link(env!("CARGO_BIN_EXE_haetty-headless"), &shim).is_err() {
        std::fs::copy(env!("CARGO_BIN_EXE_haetty-headless"), &shim).unwrap();
    }
    std::fs::write(proxy.join(haetty_cc::proxy::WINDOWS_TARGET_FILE), target.display().to_string()).unwrap();

    let mut child = Command::new(&shim)
        .args(["mcp", "a b", "한글"])
        .env(haetty_cc::proxy::CONSOLE_INPUT_ENV, "1")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("the console haetty.exe");
    child.stdin.take().unwrap().write_all(b"one\ntwo\n").unwrap();
    let out = child.wait_with_output().unwrap();
    let said = format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
    assert_eq!(out.status.code(), Some(7), "the program's exit code: {said}");
    assert_eq!(String::from_utf8_lossy(&out.stdout), "got:one|two|", "its output through the pipe: {said}");
    let seen = std::fs::read_to_string(&seen).unwrap_or_default();
    let lines: Vec<&str> = seen.trim_start_matches('\u{feff}').lines().collect();
    assert_eq!(lines, ["marker=", "args=mcp|a b|한글"], "no terminal is named when the input is a pipe: {said}");
    haetty_testkit::remove_dir_all(&dir);
}
