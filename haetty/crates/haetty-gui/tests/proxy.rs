//! The `claude` proxy (stage PH, H1): haetty started under the name `claude` from the proxy folder runs the real
//! claude with the same arguments plus the session's `--settings`, only when a person runs a conversation in a
//! terminal. A fake real claude records what it got. The terminal is `script`'s on Unix and a ConPTY session on
//! Windows. There the proxy is the test's `haetty.exe` under the name `claude.exe` (a console program in a test
//! build; a daemon's proxy folder holds `haetty-headless.exe` under that name, which runs the same
//! `haetty_cc::proxy::main`), and the fake real claude is a `haetty_testkit::fake::named` program.

#[cfg(windows)]
mod common;

use std::path::{Path, PathBuf};
use std::process::Command;

const BIN: &str = env!("CARGO_BIN_EXE_haetty");

const CLAUDE: &str = if cfg!(windows) { "claude.exe" } else { "claude" };

struct Setup {
    dir: PathBuf,
    proxy: PathBuf,
    real: PathBuf,
    settings: PathBuf,
    out: PathBuf,
}

/// A proxy folder and the folder of a fake real claude, which writes its pid, the recursion marker, its `PATH` and
/// its arguments, one per line, and exits with 7.
fn setup(name: &str) -> Setup {
    let dir = haetty_testkit::run_dir(name);
    let proxy = dir.join("rt").join("bin");
    let real = dir.join("real");
    std::fs::create_dir_all(&proxy).unwrap();
    std::fs::create_dir_all(&real).unwrap();
    let out = dir.join("out.txt");
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::os::unix::fs::symlink(BIN, proxy.join(CLAUDE)).unwrap();
        let fake = format!(
            "#!/bin/sh\n{{ echo \"pid=$$\"; echo \"proxied=$HAETTY_PROXIED\"; echo \"path=$PATH\"; for a in \"$@\"; do echo \"arg=$a\"; done; }} > {}\nexit 7\n",
            out.display()
        );
        std::fs::write(real.join(CLAUDE), fake).unwrap();
        std::fs::set_permissions(real.join(CLAUDE), std::fs::Permissions::from_mode(0o755)).unwrap();
    }
    #[cfg(windows)]
    {
        if std::fs::hard_link(BIN, proxy.join(CLAUDE)).is_err() {
            std::fs::copy(BIN, proxy.join(CLAUDE)).unwrap();
        }
        let fake = format!(
            "$o = @(\"pid=$PID\", \"proxied=$env:HAETTY_PROXIED\", \"path=$env:PATH\")\n\
             foreach ($a in $args) {{ $o += \"arg=$a\" }}\n\
             [IO.File]::WriteAllLines('{}', [string[]]$o)\nexit 7\n",
            out.display()
        );
        haetty_testkit::fake::named(&real.join(CLAUDE), &fake);
    }
    let settings = dir.join("rt").join("settings-s1.json");
    std::fs::write(&settings, r#"{"hooks":{"Stop":[{"hooks":[{"type":"command","command":"x"}]}]},"statusLine":{"type":"command","command":"y"}}"#).unwrap();
    Setup { dir, proxy, real, settings, out }
}

impl Setup {
    /// `PATH` with the proxy folder first, then the real claude's folder and the system's.
    fn path(&self) -> String {
        let (proxy, real) = (self.proxy.display(), self.real.display());
        if cfg!(windows) {
            let root = std::env::var("SystemRoot").unwrap_or_else(|_| r"C:\Windows".into());
            format!(r"{proxy};{real};{root}\System32;{root}")
        } else {
            format!("{proxy}:{real}:/usr/bin:/bin")
        }
    }

    /// Runs `claude ARGS` through the proxy; `tty` runs it with a terminal on stdout. Returns the exit code and the
    /// fake's record. The run has no session id, so the proxy reports to no daemon.
    fn run(&self, args: &[&str], tty: bool, settings: bool, extra: &[(&str, &str)]) -> (i32, Vec<String>) {
        let _ = std::fs::remove_file(&self.out);
        let text = |p: &Path| p.to_string_lossy().into_owned();
        let mut env = vec![
            ("PATH", Some(self.path())),
            ("HAETTY_PROXY_DIR", Some(text(&self.proxy))),
            ("HAETTY_PROXIED", None),
            ("HAETTY_SESSION_ID", None),
            ("HAETTY_CLAUDE_SETTINGS", settings.then(|| text(&self.settings))),
        ];
        env.extend(extra.iter().map(|(k, v)| (*k, Some(v.to_string()))));
        let code = self.claude(args, tty, &env);
        let rec = std::fs::read_to_string(&self.out).unwrap_or_default().lines().map(str::to_string).collect();
        (code, rec)
    }

    /// `claude ARGS` as a shell finds it on `PATH`, under `script` (a terminal on stdout) when `tty`.
    #[cfg(unix)]
    fn claude(&self, args: &[&str], tty: bool, env: &[(&str, Option<String>)]) -> i32 {
        let quoted: Vec<String> = args.iter().map(|a| format!("'{}'", a.replace('\'', "'\\''"))).collect();
        let line = format!("claude {}", quoted.join(" "));
        let mut c = if tty {
            let mut c = Command::new("script");
            c.args(["-qec", &line, "/dev/null"]);
            c
        } else {
            let mut c = Command::new("/bin/sh");
            c.args(["-c", &line]);
            c
        };
        haetty_testkit::isolated(&mut c, &self.dir);
        for (k, v) in env {
            match v {
                Some(v) => c.env(k, v),
                None => c.env_remove(k),
            };
        }
        let child = c
            .current_dir(&self.dir)
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::piped())
            .spawn()
            .unwrap();
        let out = haetty_testkit::output_within(child, std::time::Duration::from_secs(60), &line);
        out.status.code().unwrap_or(-1)
    }

    /// The proxy folder's `claude.exe` with `ARGS`: in a ConPTY session of its own when `tty`, else with a pipe on
    /// stdout.
    #[cfg(windows)]
    fn claude(&self, args: &[&str], tty: bool, env: &[(&str, Option<String>)]) -> i32 {
        use std::time::{Duration, Instant};
        let exe = self.proxy.join(CLAUDE);
        if !tty {
            let mut c = Command::new(&exe);
            c.args(args);
            for (k, v) in env {
                match v {
                    Some(v) => c.env(k, v),
                    None => c.env_remove(k),
                };
            }
            return c.current_dir(&self.dir).output().unwrap().status.code().unwrap_or(-1);
        }
        let mut spec = haetty_core::CommandSpec::new(&exe).args(args.iter().copied()).cwd(&self.dir);
        for (k, v) in env {
            spec = match v {
                Some(v) => spec.env(k, v),
                None => spec.env_remove(k),
            };
        }
        let mut cfg = haetty_core::SessionConfig::new(spec);
        cfg.pty.conpty_dir = Some(self.dir.join("conpty"));
        let s = haetty_core::Session::spawn(cfg).expect("a terminal for the proxy");
        let end = Instant::now() + Duration::from_secs(60);
        loop {
            if let Ok(haetty_core::SessionEvent::Exited(st)) = s.events.recv_timeout(Duration::from_millis(50)) {
                return st.code.map_or(-1, |c| c as i32);
            }
            assert!(Instant::now() < end, "the proxy did not end in its terminal");
        }
    }
}

fn args_of(rec: &[String]) -> Vec<&str> {
    rec.iter().filter_map(|l| l.strip_prefix("arg=")).collect()
}

#[test]
fn injects_the_settings_into_a_conversation_and_passes_the_rest() {
    let s = setup("proxy-inject");
    let set = s.settings.to_string_lossy().into_owned();
    let (code, rec) = s.run(&["--model", "haiku", "fix it"], true, true, &[]);
    assert_eq!(code, 7, "the real claude's exit code: {rec:?}");
    assert_eq!(args_of(&rec), ["--model", "haiku", "fix it", "--settings", set.as_str()]);
    assert!(rec.contains(&"proxied=1".to_string()), "marked for recursion: {rec:?}");
    let path = rec.iter().find_map(|l| l.strip_prefix("path=")).unwrap();
    assert!(!std::env::split_paths(path).any(|p| p == s.proxy), "the proxy folder is off PATH: {path}");

    // Not injected: non-interactive, a subcommand, not a terminal, integration off, inside a proxied claude.
    for (args, tty, settings, extra) in [
        (vec!["-p", "hi"], true, true, vec![]),
        (vec!["mcp", "list"], true, true, vec![]),
        (vec!["update"], true, true, vec![]),
        (vec!["fix it"], false, true, vec![]),
        (vec!["fix it"], true, false, vec![]),
        (vec!["fix it"], true, true, vec![("HAETTY_PROXIED", "1")]),
    ] {
        let (code, rec) = s.run(&args, tty, settings, &extra);
        assert_eq!(code, 7);
        assert_eq!(args_of(&rec), args, "passed unchanged: {args:?} tty={tty} settings={settings} {extra:?}");
    }
    haetty_testkit::remove_dir_all(&s.dir);
}

/// Unix: the merged file has mode 0600, and the real claude replaces the proxy (`exec`: the same pid, so signals and
/// the exit code are its own). Windows has neither a mode nor `exec`: the real claude is the proxy's child, and its
/// arguments and exit code are checked.
#[test]
fn merges_the_users_settings_and_execs_the_real_claude() {
    let s = setup("proxy-merge");
    let (code, rec) = s.run(&["--settings", r#"{"model":"x","hooks":{"Stop":[]}}"#, "hi"], true, true, &[]);
    assert_eq!(code, 7);
    let a = args_of(&rec);
    assert_eq!(a[..1], ["hi"], "the user's --settings is taken out: {a:?}");
    assert_eq!(a[1], "--settings");
    let merged = Path::new(a[2]);
    assert!(merged.file_name().unwrap().to_string_lossy().starts_with("settings-s1-p"), "{merged:?}");
    let text = std::fs::read_to_string(merged).unwrap();
    assert!(text.contains("\"model\"") && text.contains("statusLine"), "ours and the user's keys: {text}");
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        assert_eq!(std::fs::metadata(merged).unwrap().permissions().mode() & 0o777, 0o600);
    }
    let _ = std::fs::remove_file(&s.out);
    let mut child = haetty_testkit::isolated(&mut Command::new(s.proxy.join(CLAUDE)), &s.dir)
        .args(["-p", "x"])
        .env("PATH", s.path())
        .env("HAETTY_PROXY_DIR", &s.proxy)
        .env_remove("HAETTY_PROXIED")
        .spawn()
        .unwrap();
    let pid = child.id();
    assert_eq!(child.wait().unwrap().code(), Some(7));
    let rec = std::fs::read_to_string(&s.out).unwrap();
    #[cfg(unix)]
    assert!(rec.lines().any(|l| l == format!("pid={pid}")), "same process: {pid} vs {rec}");
    #[cfg(windows)]
    assert!(pid != 0 && rec.lines().filter_map(|l| l.strip_prefix("arg=")).eq(["-p", "x"]), "{rec}");
    haetty_testkit::remove_dir_all(&s.dir);
}

#[test]
fn a_missing_real_claude_is_command_not_found() {
    let s = setup("proxy-missing");
    std::fs::remove_file(s.real.join(CLAUDE)).unwrap();
    let st = Command::new(s.proxy.join(CLAUDE))
        .env("PATH", std::env::join_paths([&s.proxy, &s.real]).unwrap())
        .env("HAETTY_PROXY_DIR", &s.proxy)
        .output()
        .unwrap();
    assert_eq!(st.status.code(), Some(127));
    assert_eq!(String::from_utf8_lossy(&st.stderr).trim(), "haetty: claude: command not found");
    // The proxy never finds itself: a PATH with only the proxy folder (even under another name) has no claude.
    let st = Command::new(s.proxy.join(CLAUDE)).env("PATH", &s.proxy).output().unwrap();
    assert_eq!(st.status.code(), Some(127));
    haetty_testkit::remove_dir_all(&s.dir);
}

/// Windows: the arguments the proxy reports for resuming come from Report only and reach the Claude Code state. On
/// Unix `tests/daemon.rs` of haetty-daemon checks it with a daemon inside the test process; a daemon on Windows makes
/// the proxy folder, which makes a shell tab count, only with `haetty-headless.exe` beside its executable, so this
/// one is a real `haetty daemon` started from `common::proxy_layout`.
#[cfg(windows)]
#[test]
fn the_proxys_claude_arguments_come_from_report_only_and_reach_the_claude_state() {
    use haetty_proto::wire::{ClientMsg, DaemonMsg, Secret};
    use haetty_proto::{Client, Role};
    use std::process::Stdio;
    use std::time::Duration;

    struct Daemon(std::process::Child);
    impl Drop for Daemon {
        fn drop(&mut self) {
            let _ = self.0.kill();
            let _ = self.0.wait();
        }
    }

    let dir = haetty_testkit::run_dir("proxy-launch-args");
    let ep = common::endpoint(&dir, "proxy-launch-args");
    let mut c = Command::new(common::proxy_layout(&dir));
    c.arg("daemon")
        .env("HAETTY_INSTANCE", "dev")
        .env("HAETTY_SOCKET", &ep.0)
        .env("HAETTY_STATE_DIR", dir.join("state"))
        .env("HAETTY_CONFIG_DIR", dir.join("config"))
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    for v in ["HAETTY_PROXY_DIR", "HAETTY_CLAUDE_SETTINGS", "HAETTY_PROXIED", "HAETTY_SESSION_ID"] {
        c.env_remove(v);
    }
    let daemon = Daemon(c.spawn().expect("start daemon"));
    let ctl = common::connect(&ep, "gui");
    let (program, shell_args) = haetty_testkit::platform::shell("Start-Sleep 30");
    let mut sp = common::spec(&program, &shell_args.iter().map(String::as_str).collect::<Vec<_>>());
    sp.claude_integration = true;
    let id = ctl.create(sp).unwrap();
    let args = vec!["--model".to_string(), "opus".to_string(), "--add-dir".to_string(), "/w/my dir 한글".to_string()];
    ctl.send(&ClientMsg::ClaudeArgs { session: id.clone(), args: Secret(vec!["--x".into()]) }).unwrap();
    assert!(matches!(ctl.next_reply(Duration::from_secs(3)), Some(DaemonMsg::Denied { .. })), "Control may not report");
    let rep = Client::connect(&ep, Role::Report, "claude-proxy").unwrap();
    rep.send(&ClientMsg::ClaudeArgs { session: id.clone(), args: Secret(args.clone()) }).unwrap();
    assert!(rep.sync(Duration::from_secs(5)));
    rep.send(&ClientMsg::Hook {
        session: Some(id.clone()),
        event: "SessionStart".into(),
        json: Secret(r#"{"session_id":"s1","source":"startup"}"#.into()),
        ts_ms: 1,
        snapshot: None,
    })
    .unwrap();
    assert!(rep.sync(Duration::from_secs(5)));
    assert_eq!(ctl.claude_state(&id).unwrap().launch_args.0, args);
    ctl.close(&id).unwrap();
    drop(daemon);
    haetty_testkit::remove_dir_all(&dir);
}
