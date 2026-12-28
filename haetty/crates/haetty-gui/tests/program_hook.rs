use std::io::Write;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use haetty_daemon::Config;
use haetty_proto::paths::Endpoint;
use haetty_proto::wire::{CreateSpec, Grid, ProgramState};
use haetty_proto::{Client, Role};
use haetty_testkit::platform::{endpoint_path, os, shell};

const BIN: &str = env!("CARGO_BIN_EXE_haetty");

struct Setup {
    dir: std::path::PathBuf,
    ep: Endpoint,
}

impl Setup {
    fn new(name: &str, programs: Option<&str>) -> Setup {
        let dir = haetty_testkit::run_dir(name);
        std::fs::create_dir_all(dir.join("config")).unwrap();
        if let Some(v) = programs {
            std::fs::write(dir.join("config").join("config"), format!("programs = {v}\n")).unwrap();
        }
        Setup { ep: Endpoint(endpoint_path(&dir)), dir }
    }

    fn run(&self, args: &[&str], session: Option<&str>, stdin: &str) {
        self.run_with_env(args, session, &[], stdin);
    }

    fn run_with_env(&self, args: &[&str], session: Option<&str>, extra_env: &[(&str, &str)], stdin: &str) {
        let mut c = Command::new(BIN);
        c.args(args)
            .env("HAETTY_SOCKET", &self.ep.0)
            .env("HAETTY_CONFIG_DIR", self.dir.join("config"))
            .env_remove("HAETTY_SESSION_ID")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        for m in haetty_core::CHILD_MARKERS {
            c.env_remove(m);
        }
        c.env_remove("CLAUDE_CODE_ENTRYPOINT");
        haetty_testkit::isolated(&mut c, &self.dir);
        if let Some(s) = session {
            c.env("HAETTY_SESSION_ID", s);
        }
        for (k, v) in extra_env {
            c.env(k, v);
        }
        let mut child = c.spawn().unwrap();
        let _ = child.stdin.take().unwrap().write_all(stdin.as_bytes());
        let out = haetty_testkit::output_within(child, Duration::from_secs(30), "haetty program-hook");
        assert!(out.status.success(), "{args:?}: {out:?}");
        let is_agy = args == ["hook", "--agy"]
            || (args.len() >= 2 && args[0] == "hook" && args[1] == "--agy")
            || (args.len() >= 2 && args[0] == "program-hook" && args[1] == "agy")
            || (args.len() >= 2 && args[0] == "statusline" && args[1] == "--agy");
        let want: &[u8] = if is_agy { b"{}\n" } else { b"" };
        assert_eq!(out.stdout, want, "{args:?}: unexpected stdout: {out:?}");
        assert!(out.stderr.is_empty(), "{args:?}: stderr: {out:?}");
    }

    fn daemon(&self) -> Client {
        let cfg = Config {
            endpoint: self.ep.clone(),
            state_dir: self.dir.join("state"),
            run_dir: self.dir.join("rt"),
            idle_exit: None,
            health_every: haetty_daemon::HEALTH_EVERY,
        };
        let handle = haetty_daemon::spawn(cfg);
        let end = Instant::now() + Duration::from_secs(30);
        loop {
            match Client::connect(&self.ep, Role::Control, "gui") {
                Ok(c) => return c,
                Err(_) if handle.is_finished() => panic!("the daemon ended: {:?}", handle.join()),
                Err(_) if Instant::now() < end => std::thread::sleep(Duration::from_millis(20)),
                Err(e) => panic!("daemon: {e}"),
            }
        }
    }
}

fn sleeper() -> CreateSpec {
    let (program, args) = shell(os("sleep 60", "Start-Sleep 60"));
    CreateSpec {
        program,
        args,
        cwd: None,
        env: vec![],
        size: Grid { cols: 40, rows: 8, cell_width: 9, cell_height: 18 },
        scrollback_limit: 100_000,
        default_fg: [200, 200, 200],
        default_bg: [20, 20, 20],
        palette: vec![],
        cursor_color: None,
        claude_integration: false,
        shell_integration: false,
        ide_integration: false,
        program_status: false,
        engine: String::new(),
    }
}

fn state(c: &Client, id: &str) -> Option<ProgramState> {
    c.list_sessions().unwrap().into_iter().find(|s| s.id == id).and_then(|s| s.program_mark).map(|m| m.state)
}

const STOP: &str = r#"{"hookEventName":"Stop","fullyIdle":true}"#;

#[test]
fn the_program_hook_prints_empty_json_for_agy_and_nothing_for_others_and_exits_0_in_every_case() {
    let s = Setup::new("program-hook-silent", Some("on"));
    s.run(&["program-hook", "agy", "Stop"], None, STOP);
    s.run(&["program-hook", "agy", "Stop"], Some("no-such-session"), STOP);
    s.run(&["program-hook", "agy"], Some("no-such-session"), STOP);
    s.run(&["hook", "--agy", "Stop"], Some("no-such-session"), STOP);
    s.run(&["hook", "--agy"], None, STOP);
    s.run(&["statusline", "--agy"], None, STOP);
    s.run(&["program-hook"], Some("s1"), STOP);
    s.run(&["program-hook", "gemini", "Stop"], Some("s1"), STOP);
    s.run(&["program-hook", "claude", "Stop"], Some("s1"), STOP);
    s.run(&["program-hook", "agy", "Stop"], Some("s1"), "not json at all");
    s.run(&["program-hook", "agy", "Stop"], Some("s1"), "");
    s.run(&["program-hook", "codex", "Stop x:y"], Some("s1"), STOP);
    let off = Setup::new("program-hook-off", None);
    off.run(&["program-hook", "agy", "Stop"], Some("s1"), STOP);
    off.run(&["hook", "--agy", "Stop"], Some("s1"), STOP);
    let word = Setup::new("program-hook-word", Some("off"));
    word.run(&["program-hook", "codex", "Stop"], Some("s1"), STOP);
    for dir in [&s.dir, &off.dir, &word.dir] {
        haetty_testkit::remove_dir_all(dir);
    }
}

#[test]
fn the_program_hook_reports_only_for_agy_and_codex_and_only_with_programs_on() {
    let s = Setup::new("phook-on", Some("on"));
    let gui = s.daemon();
    let id = gui.create(sleeper()).unwrap();
    s.run(&["program-hook", "gemini", "Stop"], Some(&id), STOP);
    s.run(&["program-hook", "opencode", "Stop"], Some(&id), STOP);
    s.run(&["program-hook", "agy", "Stop"], None, STOP);
    assert!(gui.sync(Duration::from_secs(5)));
    assert_eq!(state(&gui, &id), None, "not a program that reports through hooks, or no tab");
    s.run(&["program-hook", "agy", "Stop"], Some(&id), STOP);
    haetty_testkit::wait_until("the mark", Duration::from_secs(20), || state(&gui, &id) == Some(ProgramState::Done));
    s.run(&["program-hook", "agy", "PreInvocation"], Some(&id), r#"{"hookEventName":"PreInvocation"}"#);
    haetty_testkit::wait_until("the next mark", Duration::from_secs(20), || {
        state(&gui, &id) == Some(ProgramState::Working)
    });
    s.run(&["program-hook", "codex", "Stop"], Some(&id), r#"{"hook_event_name":"Stop"}"#);
    s.run(&["program-hook", "agy", ""], Some(&id), r#"{"hookEventName":"Stop","fullyIdle":true}"#);
    haetty_testkit::wait_until("the mark from the JSON's event name", Duration::from_secs(20), || {
        state(&gui, &id) == Some(ProgramState::Done)
    });
    s.run(&["hook", "--agy", "PreInvocation"], Some(&id), r#"{"hookEventName":"PreInvocation"}"#);
    haetty_testkit::wait_until("the mark from the hook --agy alias", Duration::from_secs(20), || {
        state(&gui, &id) == Some(ProgramState::Working)
    });
    s.run_with_env(&["program-hook", "agy", "Stop"], Some(&id), &[("CLAUDECODE", "1")], STOP);
    s.run_with_env(&["program-hook", "agy", "Stop"], Some(&id), &[("CLAUDE_CODE_ENTRYPOINT", "cli")], STOP);
    assert!(gui.sync(Duration::from_secs(5)));
    assert_eq!(state(&gui, &id), Some(ProgramState::Working), "Claude child markers suppress agy reports");
    gui.close(&id).unwrap();
    assert!(gui.sync(Duration::from_secs(5)));
    haetty_testkit::remove_dir_all(&s.dir);

    let off = Setup::new("phook-off", Some("off"));
    let gui = off.daemon();
    let id = gui.create(sleeper()).unwrap();
    off.run(&["program-hook", "agy", "Stop"], Some(&id), STOP);
    assert!(gui.sync(Duration::from_secs(5)));
    std::thread::sleep(Duration::from_millis(300));
    assert_eq!(state(&gui, &id), None, "programs = off: nothing is sent");
    gui.close(&id).unwrap();
    assert!(gui.sync(Duration::from_secs(5)));
    haetty_testkit::remove_dir_all(&off.dir);
}

#[test]
fn the_program_hook_help_and_the_subcommand_lists_know_it() {
    let out = Command::new(BIN).args(["program-hook", "--help"]).output().unwrap();
    let text = String::from_utf8_lossy(&out.stdout);
    assert!(out.status.success() && text.contains("haetty program-hook PROGRAM [EVENT]"), "{text}");
}
