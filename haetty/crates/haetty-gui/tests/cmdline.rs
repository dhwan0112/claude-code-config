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

#[cfg(windows)]
#[test]
fn a_plan_thrown_away_is_refused_before_an_answer_is_read() {
    let dir = haetty_testkit::run_dir("cmdline-nul");
    let cfg = dir.join("cfg");
    std::fs::create_dir_all(&cfg).unwrap();
    let before = "tailnet-allow = foo, bar\n";
    let exe = common::bin();
    let mut wrong = Vec::new();
    for (case, tab, line, agreed) in [
        ("a tab, Enter in a pipe, to NUL", true, "echo.|HAETTY tailnet deny foo > NUL", false),
        ("a tab, Enter to be typed, to NUL", true, "HAETTY tailnet deny foo < NUL > NUL", false),
        ("a console outside, Enter in a pipe, to NUL", false, "echo.|HAETTY tailnet deny foo > NUL", false),
        ("a console outside, Enter in a pipe, to a file", false, "echo.|HAETTY tailnet deny foo > plan.txt", true),
    ] {
        std::fs::write(cfg.join("config"), before).unwrap();
        let script = format!("@{}\r\n", line.replace("HAETTY", &format!("\"{}\"", exe.display())));
        let run = dir.join("run.cmd");
        std::fs::write(&run, script).unwrap();
        let spec = haetty_pty::CommandSpec::new("cmd.exe")
            .args(["/d", "/c"])
            .arg(&run)
            .cwd(&dir)
            .env("HAETTY_INSTANCE", "dev")
            .env("HAETTY_STATE_DIR", dir.join("state"))
            .env("HAETTY_CONFIG_DIR", &cfg);
        let spec = if tab { spec.env("HAETTY_CONSOLE_INPUT", "1") } else { spec.env_remove("HAETTY_CONSOLE_INPUT") };
        let size = haetty_pty::PtySize::cells(240, 40);
        let opts = haetty_pty::PtyOptions { conpty_dir: Some(dir.join("conpty")), ..haetty_pty::PtyOptions::default() };
        let haetty_pty::Spawned { mut reader, writer, control, mut child } =
            haetty_pty::spawn(&spec, size, &opts).unwrap();
        std::thread::spawn(move || std::io::copy(&mut reader, &mut std::io::sink()));
        let limit = std::time::Instant::now() + std::time::Duration::from_secs(20);
        let mut code = None;
        while code.is_none() && std::time::Instant::now() < limit {
            code = child.try_wait().unwrap().map(|s| s.code);
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
        if code.is_none() {
            child.kill().unwrap();
        }
        drop((writer, control));
        let same = std::fs::read_to_string(cfg.join("config")).unwrap() == before;
        if (code, same) != (Some(Some(if agreed { 0 } else { 2 })), !agreed) {
            wrong.push(format!("{case}: exit {code:?} (None: it waited), config unchanged: {same}"));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
    haetty_testkit::remove_dir_all(&dir);
}
