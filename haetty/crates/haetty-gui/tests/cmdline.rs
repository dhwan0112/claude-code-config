//! The exit code and the line of a command line that cannot be used, as a program that started `haetty` with pipes
//! gets them (the PW3 merge's `16dee2f`): the real executable, not the parser. Every command line here is one the
//! parser refuses, so nothing connects, starts a daemon or opens a window. On Windows a release build's `haetty.exe`
//! is a GUI-subsystem program (a debug build's is a console program): the test prints which one it ran.

mod common;

use std::process::{Command, Stdio};

fn run(dir: &std::path::Path, args: &[&str]) -> (Option<i32>, String, String) {
    let mut c = Command::new(common::bin());
    c.args(args)
        .env("HAETTY_INSTANCE", "dev")
        .env("HAETTY_SOCKET", &common::endpoint(dir, "cmdline").0)
        .env("HAETTY_STATE_DIR", dir.join("state"))
        .env("HAETTY_CONFIG_DIR", dir.join("cfg"))
        .env_remove("HAETTY_SESSION_ID")
        .current_dir(dir)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    #[cfg(unix)]
    c.env("XDG_RUNTIME_DIR", dir.join("rt"));
    let o = c.output().unwrap();
    let text = |b: &[u8]| String::from_utf8_lossy(b).trim().to_string();
    (o.status.code(), text(&o.stdout), text(&o.stderr))
}

/// The subsystem a Windows executable was linked for: 2 a window program, 3 a console program.
#[cfg(windows)]
fn subsystem(exe: &std::path::Path) -> u16 {
    let b = std::fs::read(exe).unwrap();
    let pe = u32::from_le_bytes(b[0x3c..0x40].try_into().unwrap()) as usize;
    assert_eq!(&b[pe..pe + 4], b"PE\0\0");
    u16::from_le_bytes(b[pe + 92..pe + 94].try_into().unwrap())
}

#[test]
fn a_refused_command_line_gives_its_reader_the_line_and_exit_2() {
    let dir = haetty_testkit::run_dir("cmdline");
    #[cfg(windows)]
    println!(
        "haetty.exe under test: {}",
        match subsystem(&common::bin()) {
            2 => "a GUI-subsystem program".to_string(),
            3 => "a console program".to_string(),
            n => format!("subsystem {n}"),
        }
    );
    for (bad, line) in [
        (&["handoff", "--to", "x"][..], "usage: haetty handoff [--to new-tab|new-window|worktree]"),
        (&["handoff", "--to", "elsewhere"], "usage: haetty handoff"),
        (&["handoff", "--model"], "usage: haetty handoff"),
        (&["send"], "usage: haetty send"),
        (&["ask"], "usage: haetty ask"),
        (&["task"], "usage: haetty task"),
        (&["task", "new"], "a task needs --title"),
        (&["status", "--bogus"], ""),
        (&["sessions", "x"], ""),
        (&["lesson"], ""),
        (&["daemon", "x"], ""),
        (&["--cols", "x"], ""),
    ] {
        let (code, out, err) = run(&dir, bad);
        assert_eq!(code, Some(2), "{bad:?}: {out} | {err}");
        assert!(out.is_empty(), "{bad:?}: nothing on the output: {out}");
        assert!(!err.is_empty() && err.starts_with(line), "{bad:?}: the line on the error stream: {err:?}");
    }
    for asked in [&["--help"][..], &["-h"], &["handoff", "--help"], &["status", "-h"], &["workers", "--help", "x"]] {
        let (code, out, err) = run(&dir, asked);
        assert_eq!(code, Some(0), "{asked:?}: {out} | {err}");
        assert!(
            out.starts_with("usage: haetty") && err.is_empty(),
            "{asked:?}: the help on the output: {out:?} {err:?}"
        );
    }
    let (code, out, err) = run(&dir, &["--version"]);
    assert!(code == Some(0) && out.starts_with("haetty ") && err.is_empty(), "{code:?} {out:?} {err:?}");
    haetty_testkit::remove_dir_all(&dir);
}
