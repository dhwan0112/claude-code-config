mod common;

use std::io::{BufRead, BufReader, Write};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::mpsc::{channel, Receiver};
use std::time::{Duration, Instant};

use common::*;
use haetty_cc::json::Json;

struct Server {
    child: Child,
    input: ChildStdin,
    lines: Receiver<String>,
}

impl Server {
    fn start(dir: &std::path::Path, ep: &haetty_proto::paths::Endpoint) -> Server {
        Server::start_with(dir, ep, &[])
    }

    fn start_with(dir: &std::path::Path, ep: &haetty_proto::paths::Endpoint, extra: &[&str]) -> Server {
        let mut c = Command::new(bin());
        c.arg("mcp")
            .args(extra)
            .env_remove("SSH_CONNECTION")
            .env_remove("SSH_CLIENT")
            .env_remove("SSH_TTY")
            .env("HOME", dir.join("home"))
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .env("GIT_CONFIG_GLOBAL", if cfg!(windows) { "NUL" } else { "/dev/null" })
            .env("HAETTY_INSTANCE", "dev")
            .env("HAETTY_SOCKET", &ep.0)
            .env("HAETTY_STATE_DIR", dir.join("state"))
            .env("HAETTY_CONFIG_DIR", dir.join("config"))
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null());
        #[cfg(unix)]
        c.env("XDG_RUNTIME_DIR", dir.join("rt"));
        let mut child = c.spawn().expect("haetty mcp");
        let input = child.stdin.take().unwrap();
        let out = child.stdout.take().unwrap();
        let (tx, lines) = channel();
        std::thread::spawn(move || {
            for l in BufReader::new(out).lines() {
                let Ok(l) = l else { break };
                if tx.send(l).is_err() {
                    break;
                }
            }
        });
        Server { child, input, lines }
    }

    fn send(&mut self, line: &str) {
        self.input.write_all(line.as_bytes()).unwrap();
        self.input.write_all(b"\n").unwrap();
        self.input.flush().unwrap();
    }

    fn next(&self, within: Duration) -> Option<Json> {
        let l = self.lines.recv_timeout(within).ok()?;
        let j = Json::parse(&l).unwrap_or_else(|e| panic!("not JSON ({e}): {l}"));
        assert_eq!(j.get("jsonrpc").and_then(Json::str), Some("2.0"), "{l}");
        Some(j)
    }

    fn answer(&self, id: &str) -> Json {
        let j = self.next(Duration::from_secs(40)).expect("an answer in time");
        assert_eq!(j.get("id").map(|v| v.to_string()).as_deref(), Some(id), "an answer to another id: {j}");
        j
    }

    fn ask(&mut self, id: u64, method: &str, params: &str) -> Json {
        self.send(&format!(r#"{{"jsonrpc":"2.0","id":{id},"method":"{method}","params":{params}}}"#));
        self.answer(&id.to_string())
    }

    fn tool(&mut self, id: u64, name: &str, args: &str) -> (String, bool) {
        let j = self.ask(id, "tools/call", &format!(r#"{{"name":"{name}","arguments":{args}}}"#));
        let r = j.get("result").unwrap_or_else(|| panic!("{name}: no result: {j}"));
        let text = r.get("content").and_then(Json::arr).and_then(|c| c.first()).and_then(|c| c.get("text"));
        (text.and_then(Json::str).unwrap_or_default().to_string(), r.get("isError").and_then(Json::bool) == Some(true))
    }

    fn error_code(j: &Json) -> Option<f64> {
        j.at(&["error", "code"]).and_then(Json::num)
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

fn marked(marker: &str, input: &std::path::Path) -> haetty_proto::wire::CreateSpec {
    #[cfg(unix)]
    {
        spec("sh", &["-c", &format!("printf '{marker}\\n'; cat > '{}'", input.display())])
    }
    #[cfg(windows)]
    {
        let f = input.display().to_string().replace('\'', "''");
        let s = format!(
            "[IO.File]::WriteAllText('{f}', ''); Write-Output '{marker}'; \
             while ($true) {{ $k = [Console]::ReadKey($true); [IO.File]::AppendAllText('{f}', [string]$k.KeyChar) }}"
        );
        let ps = haetty_testkit::fake::powershell().to_string_lossy().into_owned();
        spec(&ps, &["-NoProfile", "-NonInteractive", "-Command", &s])
    }
}

fn orch(dir: &std::path::Path, args: &[&str]) {
    let out = Command::new(bin())
        .arg("orch")
        .args(args)
        .env_remove("CLAUDECODE")
        .env("HOME", dir.join("home"))
        .env("HAETTY_INSTANCE", "dev")
        .env("HAETTY_STATE_DIR", dir.join("state"))
        .env("HAETTY_CONFIG_DIR", dir.join("config"))
        .output()
        .unwrap();
    assert!(out.status.success(), "{args:?}: {}", String::from_utf8_lossy(&out.stdout));
}

#[test]
fn the_queue_tools_come_only_with_the_flag_and_work_only_while_the_queue_is_on() {
    let dir = haetty_testkit::run_dir("mcp-orch");
    let ep = endpoint(&dir, "mcp-orch");
    std::fs::create_dir_all(dir.join("config")).unwrap();
    let names = |s: &mut Server| -> Vec<String> {
        s.ask(1, "initialize", r#"{"protocolVersion":"2025-06-18"}"#);
        let list = s.ask(2, "tools/list", "{}");
        let tools = list.at(&["result", "tools"]).and_then(Json::arr).unwrap();
        for t in tools.iter().filter(|t| t.to_string().contains("orch_")) {
            let writes = ["orch_add", "orch_pause"].contains(&t.get("name").and_then(Json::str).unwrap());
            assert_eq!(t.at(&["annotations", "readOnlyHint"]).and_then(Json::bool), Some(!writes), "{t}");
        }
        tools.iter().filter_map(|t| t.get("name").and_then(Json::str)).map(String::from).collect()
    };
    let mut plain = Server::start(&dir, &ep);
    assert!(names(&mut plain).iter().all(|n| !n.starts_with("orch_")));
    let j = plain.ask(3, "tools/call", r#"{"name":"orch_list","arguments":{}}"#);
    assert_eq!(Server::error_code(&j), Some(-32602.0), "{j}");
    drop(plain);

    let mut s = Server::start_with(&dir, &ep, &["--orch", "bot"]);
    let with = names(&mut s);
    assert_eq!(with.iter().filter(|n| n.starts_with("orch_")).count(), 5, "{with:?}");
    assert!(!with.iter().any(|n| n == "task_new"), "{with:?}");
    let (text, failed) = s.tool(4, "orch_decisions", "{}");
    assert!(failed && text.contains("orch is off"), "{text}");
    let (text, failed) = s.tool(8, "orch_pause", "{}");
    assert!(failed && text.contains("orch is off"), "{text}");
    assert!(!dir.join("state/orch").exists(), "nothing was made");

    std::fs::write(dir.join("config/config"), "orch = on\n").unwrap();
    assert_eq!(s.tool(5, "orch_list", "{}"), ("[]".to_string(), false));
    orch(&dir, &["pause", "--reason", "lunch"]);
    let (text, failed) = s.tool(6, "orch_decisions", "{}");
    assert!(!failed && text.contains("paused") && text.contains("lunch"), "{text}");
    let (text, failed) = s.tool(7, "orch_wait", r#"{"timeout":1}"#);
    assert!(!failed && text.contains(r#""met":false"#), "{text}");
    let (text, failed) = s.tool(9, "orch_pause", r#"{"reason":"mine"}"#);
    assert!(!failed && text.contains(r#""already":true"#), "{text}");
    let here = Json::Str(env!("CARGO_MANIFEST_DIR").into()).to_string();
    let (text, failed) = s.tool(10, "orch_add", &format!(r#"{{"repo":{here},"brief":"b"}}"#));
    assert!(failed && text.contains("not a repository listed"), "{text}");
    drop(s);
    haetty_testkit::remove_dir_all(&dir);
}

#[test]
fn every_tool_reads_only_observable_sessions() {
    let dir = haetty_testkit::run_dir("mcp");
    let ep = endpoint(&dir, "mcp");
    let mut d = daemon(&dir, &ep);
    let c = connect(&ep, "test-control");
    let (a_in, b_in) = (dir.join("a-input.txt"), dir.join("b-input.txt"));
    let a = c.create(marked("hidden-a", &a_in)).unwrap();
    let b = c.create(marked("shown-b", &b_in)).unwrap();
    c.set_observable(&b, true).unwrap();
    assert!(c.sync(Duration::from_secs(5)));
    haetty_testkit::wait_until("both programs to open their input files", Duration::from_secs(30), || {
        a_in.exists() && b_in.exists()
    });

    std::fs::create_dir_all(dir.join("state/tasks")).unwrap();
    std::fs::write(
        dir.join("state/tasks/t1.task"),
        format!("id=t1\ntitle=hidden-title\nsession={a}\nworktree=/secret/path\n"),
    )
    .unwrap();
    std::fs::write(dir.join("state/tasks/t2.task"), format!("id=t2\ntitle=shown-title\nsession={b}\n")).unwrap();
    let mut s = Server::start(&dir, &ep);
    let init = s.ask(
        1,
        "initialize",
        r#"{"protocolVersion":"2025-06-18","capabilities":{},"clientInfo":{"name":"t","version":"0"}}"#,
    );
    assert_eq!(init.at(&["result", "protocolVersion"]).and_then(Json::str), Some("2025-06-18"), "{init}");
    assert_eq!(init.at(&["result", "serverInfo", "name"]).and_then(Json::str), Some("haetty"), "{init}");
    assert!(init.at(&["result", "capabilities", "tools"]).is_some(), "{init}");
    s.send(r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#);
    let newer = s.ask(2, "initialize", r#"{"protocolVersion":"2099-01-01"}"#);
    assert_eq!(newer.at(&["result", "protocolVersion"]).and_then(Json::str), Some("2025-11-25"), "{newer}");

    let list = s.ask(3, "tools/list", "{}");
    let tools = list.at(&["result", "tools"]).and_then(Json::arr).expect("tools");
    let names: Vec<&str> = tools.iter().filter_map(|t| t.get("name").and_then(Json::str)).collect();
    assert_eq!(names, ["sessions", "screen", "events", "wait", "workers", "agents", "processes", "fleet", "run_log"]);
    for t in tools {
        assert_eq!(t.at(&["annotations", "readOnlyHint"]).and_then(Json::bool), Some(true), "{t}");
        assert_eq!(t.at(&["inputSchema", "type"]).and_then(Json::str), Some("object"), "{t}");
    }

    let (text, failed) = s.tool(10, "sessions", "{}");
    assert!(!failed && text.contains(&format!(r#""id":"{b}""#)), "{text}");
    assert!(!text.contains(&a), "a session whose observing is off is not listed: {text}");

    let (ps, failed) = s.tool(15, "processes", "{}");
    assert!(!failed && ps.contains(&format!(r#""id":"{b}""#)) && !ps.contains(&a), "{ps}");
    #[cfg(unix)]
    assert!(ps.contains(r#""name":"sh""#) && !ps.contains("printf") && !ps.contains("cat >"), "names only: {ps}");
    #[cfg(windows)]
    assert!(
        ps.to_ascii_lowercase().contains(r#""name":"powershell.exe""#)
            && !ps.contains("Write-Output")
            && !ps.contains("ReadKey"),
        "names only: {ps}"
    );
    assert_eq!(
        s.tool(16, "processes", &format!(r#"{{"session":"{a}"}}"#)),
        (format!("no observable session {a}"), true)
    );

    let (fleet, failed) = s.tool(17, "fleet", "{}");
    assert!(!failed && fleet.starts_with(r#"{"hosts":[{"name":"local","host":null,"state":"local""#), "{fleet}");
    assert!(fleet.contains(r#""waiting":[]"#) && !fleet.contains(&a), "{fleet}");
    assert!(fleet.contains("shown-title"), "{fleet}");
    assert!(!fleet.contains("hidden-title") && !fleet.contains("/secret/path"), "{fleet}");

    let end = Instant::now() + Duration::from_secs(10);
    let screen = loop {
        let (text, failed) = s.tool(11, "screen", &format!(r#"{{"session":"{b}"}}"#));
        assert!(!failed, "{text}");
        if text.contains("shown-b") || Instant::now() > end {
            break text;
        }
        std::thread::sleep(Duration::from_millis(100));
    };
    assert!(screen.contains("shown-b") && screen.contains(r#""state":"running""#), "{screen}");
    let hidden = s.tool(12, "screen", &format!(r#"{{"session":"{a}"}}"#));
    assert_eq!(hidden, (format!("no observable session {a}"), true), "answered like an unknown id");
    assert_eq!(s.tool(13, "screen", r#"{"session":"zz-none"}"#), ("no observable session zz-none".into(), true));
    assert!(s.tool(14, "screen", "{}").1);

    let (ev, failed) = s.tool(20, "events", r#"{"since":0}"#);
    assert!(!failed && ev.contains(&format!(r#""session":"{b}""#)) && !ev.contains(&a), "{ev}");
    let first = Json::parse(&ev).unwrap();
    let cursor = first.get("cursor").and_then(Json::num).unwrap();
    let (one, _) = s.tool(21, "events", r#"{"since":0,"limit":1}"#);
    let one = Json::parse(&one).unwrap();
    assert_eq!(one.get("events").and_then(Json::arr).map(|e| e.len()), Some(1), "{one}");
    let t0 = Instant::now();
    let (none, _) = s.tool(22, "events", &format!(r#"{{"since":{cursor},"wait":1}}"#));
    assert!(t0.elapsed() >= Duration::from_millis(900), "waited for a new event");
    assert!(none.contains(r#""events":[]"#), "{none}");

    let (met, failed) =
        s.tool(30, "wait", &format!(r#"{{"for":"screen","session":"{b}","text":"shown-b","timeout":10}}"#));
    assert!(!failed && met.contains(r#""met":true"#), "{met}");
    let (late, failed) =
        s.tool(31, "wait", &format!(r#"{{"for":"screen","session":"{b}","text":"never-there","timeout":1}}"#));
    assert!(!failed && late.contains(r#""met":false"#) && late.contains("timed out"), "{late}");
    let hidden = s.tool(32, "wait", &format!(r#"{{"for":"turn_end","session":"{a}","timeout":1}}"#));
    assert_eq!(hidden, (format!("no observable session {a}"), true));
    assert!(s.tool(33, "wait", r#"{"for":"keys","session":"x"}"#).1);
    let (no_claude, failed) = s.tool(34, "wait", &format!(r#"{{"for":"turn_end","session":"{b}","timeout":1}}"#));
    assert!(failed && no_claude.contains("no Claude Code integration"), "{no_claude}");
    let (w, failed) = s.tool(35, "wait", r#"{"for":"worker","worker":"any","until":"verified","timeout":1}"#);
    assert!(!failed && w.contains(r#""met":false"#), "{w}");
    assert!(s.tool(36, "wait", r#"{"for":"worker","until":"typing"}"#).1);

    let (workers, failed) = s.tool(40, "workers", "{}");
    assert!(!failed && workers.contains("shown-title") && !workers.contains("hidden-title"), "{workers}");
    assert_eq!(s.tool(41, "agents", "{}"), (r#"{"sessions":[]}"#.into(), false));
    assert_eq!(s.tool(42, "agents", &format!(r#"{{"session":"{a}"}}"#)), (format!("no observable session {a}"), true));

    assert_eq!(s.tool(50, "run_log", "{}"), ("haetty log: no runs yet".into(), false));
    let runs = dir.join("state").join("runs");
    std::fs::create_dir_all(&runs).unwrap();
    std::fs::write(runs.join("1764700000000-1-echo.log"), "one\ntwo\nthree\n").unwrap();
    std::fs::write(dir.join("state").join("secret.log"), "outside\n").unwrap();
    let (listed, _) = s.tool(51, "run_log", "{}");
    assert!(listed.contains("1764700000000-1-echo.log"), "{listed}");
    assert_eq!(s.tool(52, "run_log", r#"{"name":"1764700000000-1-echo.log","tail":1}"#), ("3: three".into(), false));
    assert_eq!(
        s.tool(53, "run_log", r#"{"name":"1764700000000-1-echo.log","lines":"1:2"}"#),
        ("1: one\n2: two".into(), false)
    );
    for bad in ["../secret.log", "/etc/passwd", "..\\\\secret.log", ".hidden.log", "x.txt"] {
        let (t, failed) = s.tool(54, "run_log", &format!(r#"{{"name":"{bad}"}}"#));
        assert!(failed && !t.contains("outside"), "{bad}: {t}");
    }

    let calls = [
        ("not json", -32700.0),
        ("[1,2]", -32600.0),
        (r#"{"jsonrpc":"2.0","id":60,"method":"nope"}"#, -32601.0),
        (r#"{"jsonrpc":"1.0","id":61,"method":"ping"}"#, -32600.0),
        (r#"{"jsonrpc":"2.0","id":{},"method":"ping"}"#, -32600.0),
        (r#"{"jsonrpc":"2.0","id":62,"method":"tools/call","params":{"name":"type_text"}}"#, -32602.0),
        (r#"{"jsonrpc":"2.0","id":63,"method":"tools/call","params":{"name":"screen","arguments":"x"}}"#, -32602.0),
        (r#"{"jsonrpc":"2.0","id":64,"method":"tools/call","params":{}}"#, -32602.0),
    ];
    for (line, code) in calls {
        s.send(line);
        let j = s.next(Duration::from_secs(10)).unwrap_or_else(|| panic!("no answer to {line}"));
        assert_eq!(Server::error_code(&j), Some(code), "{line}: {j}");
    }
    s.send(&"x".repeat((1 << 20) + 10));
    let j = s.next(Duration::from_secs(10)).expect("an answer to a long line");
    assert_eq!(Server::error_code(&j), Some(-32700.0), "{j}");
    assert!(s.ask(65, "ping", "{}").get("result").is_some());

    s.send(r#"{"jsonrpc":"2.0","id":70,"method":"tools/call","params":{"name":"wait","arguments":{"for":"screen","session":"SESSION","text":"never","timeout":2}}}"#.replace("SESSION", &b).as_str());
    s.send(r#"{"jsonrpc":"2.0","method":"notifications/cancelled","params":{"requestId":70}}"#);
    assert!(s.ask(71, "ping", "{}").get("result").is_some(), "a ping is answered during a wait");
    assert!(s.next(Duration::from_secs(4)).is_none(), "a cancelled call gets no answer");

    fuzz(&mut s, &a);
    assert!(s.ask(80, "ping", "{}").get("result").is_some(), "still answering after the fuzzing");
    assert!(s.child.try_wait().unwrap().is_none());

    drop(s);
    std::thread::sleep(Duration::from_millis(300));
    assert_eq!(std::fs::read_to_string(&a_in).unwrap(), "", "nothing reached A");
    assert_eq!(std::fs::read_to_string(&b_in).unwrap(), "", "nothing reached B");
    close_sessions(&c);
    let _ = d.kill();
    let _ = d.wait();
    let _ = std::fs::remove_dir_all(&dir);
}

fn fuzz(s: &mut Server, hidden: &str) {
    let seeds = [
        r#"{"jsonrpc":"2.0","id":1,"method":"tools/list"}"#,
        r#"{"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"sessions","arguments":{}}}"#,
        r#"{"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"events","arguments":{"since":0,"limit":2}}}"#,
        r#"{"jsonrpc":"2.0","id":4,"method":"tools/call","params":{"name":"run_log","arguments":{"name":"a.log"}}}"#,
        r#"{"jsonrpc":"2.0","id":5,"method":"initialize","params":{"protocolVersion":"2025-06-18"}}"#,
    ];
    let mut x: u64 = 0x9e37_79b9_7f4a_7c15;
    let mut rnd = move || {
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        x
    };
    for round in 0..1500 {
        let line: Vec<u8> = if round % 3 == 0 {
            (0..rnd() % 200).map(|_| (rnd() % 255 + 1) as u8).filter(|b| *b != b'\n').collect()
        } else {
            let mut v = seeds[(rnd() % seeds.len() as u64) as usize].as_bytes().to_vec();
            for _ in 0..1 + rnd() % 4 {
                let i = (rnd() % v.len() as u64) as usize;
                match rnd() % 3 {
                    0 => v[i] = (rnd() % 94 + 32) as u8,
                    1 => v.truncate(i.max(1)),
                    _ => v.insert(i, b"{}[]\":,\\0"[(rnd() % 9) as usize]),
                }
            }
            v
        };
        s.input.write_all(&line).unwrap();
        s.input.write_all(b"\n").unwrap();
    }
    s.input.flush().unwrap();
    let end = Instant::now() + Duration::from_secs(20);
    while let Some(j) = s.next(end.saturating_duration_since(Instant::now()).min(Duration::from_secs(3))) {
        assert!(j.get("result").is_some() || j.get("error").is_some(), "{j}");
        assert!(!j.to_string().contains(hidden), "{j}");
    }
}

#[cfg(unix)]
#[test]
fn install_shows_claude_codes_command_and_runs_it_after_enter() {
    let dir = haetty_testkit::run_dir("mcp-install");
    let bin_dir = dir.join("bin");
    std::fs::create_dir_all(&bin_dir).unwrap();
    let got = dir.join("claude-args.txt");
    let claude = bin_dir.join("claude");
    haetty_testkit::executable_script(&claude, format!("#!/bin/sh\nprintf '%s\\n' \"$@\" > '{}'\n", got.display()));
    let run = |args: &[&str], input: &str| {
        let mut c = Command::new(bin());
        c.arg("mcp")
            .args(args)
            .env("HAETTY_INSTANCE", "dev")
            .env("HAETTY_STATE_DIR", dir.join("state"))
            .env("PATH", format!("{}:/usr/bin:/bin", bin_dir.display()))
            .env_remove("HAETTY_PROXY_DIR")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        let mut child = c.spawn().unwrap();
        child.stdin.take().unwrap().write_all(input.as_bytes()).unwrap();
        let out = child.wait_with_output().unwrap();
        (out.status.code(), format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr)))
    };
    let exe = bin().canonicalize().unwrap();
    let (code, shown) = run(&["install", "--print"], "");
    let want =
        format!("{} mcp add --scope user haetty-dev -e HAETTY_INSTANCE=dev -- {} mcp", claude.display(), exe.display());
    assert_eq!((code, shown.trim()), (Some(0), want.as_str()));
    assert!(!got.exists(), "--print runs nothing");

    let (code, out) = run(&["install"], "");
    assert!(code == Some(1) && out.contains("cancelled") && !got.exists(), "end of input cancels: {out}");
    let (code, out) = run(&["install"], "no\n");
    assert!(code == Some(1) && !got.exists(), "anything but Enter cancels: {out}");

    let (code, out) = run(&["install", "--scope", "local"], "\n");
    assert_eq!(code, Some(0), "{out}");
    let args = std::fs::read_to_string(&got).unwrap();
    assert_eq!(
        args.lines().collect::<Vec<_>>(),
        [
            "mcp",
            "add",
            "--scope",
            "local",
            "haetty-dev",
            "-e",
            "HAETTY_INSTANCE=dev",
            "--",
            exe.to_str().unwrap(),
            "mcp"
        ]
    );
    std::fs::remove_file(&got).unwrap();
    let (code, _) = run(&["uninstall", "--scope", "project"], "\n");
    assert_eq!(code, Some(0));
    let args = std::fs::read_to_string(&got).unwrap();
    assert_eq!(args.lines().collect::<Vec<_>>(), ["mcp", "remove", "--scope", "project", "haetty-dev"]);

    let (code, out) = run(&["install", "--scope", "everywhere"], "");
    assert!(code == Some(2) && out.contains("usage: haetty mcp"), "{out}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[cfg(windows)]
#[test]
fn install_shows_claude_codes_command_and_runs_it_after_enter_on_windows() {
    let dir = haetty_testkit::run_dir("mcp-install-win");
    let bin_dir = dir.join("bin");
    let claude = bin_dir.join("claude.exe");
    haetty_testkit::fake::recording(&claude);
    let started = std::path::PathBuf::from(format!("{}.started", claude.display()));
    let system = std::env::var_os("SystemRoot").map_or_else(|| r"C:\Windows".into(), std::path::PathBuf::from);
    let run = |args: &[&str], input: &str| {
        let mut c = Command::new(bin());
        c.arg("mcp")
            .args(args)
            .env("HAETTY_INSTANCE", "dev")
            .env("HAETTY_STATE_DIR", dir.join("state"))
            .env("PATH", format!("{};{}", bin_dir.display(), system.join("System32").display()))
            .env_remove("HAETTY_PROXY_DIR")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        let mut child = c.spawn().unwrap();
        child.stdin.take().unwrap().write_all(input.as_bytes()).unwrap();
        let out = child.wait_with_output().unwrap();
        (out.status.code(), format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr)))
    };
    let exe = haetty_cc::winpath::plain_path(&bin().canonicalize().unwrap()).to_string_lossy().into_owned();
    let (code, shown) = run(&["install", "--print"], "");
    let want = format!(
        "claude mcp add --scope user haetty-dev -e HAETTY_INSTANCE=dev -- {} mcp",
        haetty_cc::launch::quote_windows(&exe)
    );
    assert_eq!((code, shown.trim()), (Some(0), want.as_str()));
    assert!(!started.exists(), "--print runs nothing");

    let (code, out) = run(&["install"], "");
    assert!(code == Some(1) && out.contains("cancelled") && !started.exists(), "end of input cancels: {out}");
    let (code, out) = run(&["install"], "no\n");
    assert!(code == Some(1) && !started.exists(), "anything but Enter cancels: {out}");

    let (code, out) = run(&["install", "--scope", "local"], "\n");
    assert_eq!(code, Some(0), "{out}");
    let (_, args) = haetty_testkit::fake::started(&claude).expect("claude was run");
    assert_eq!(
        args,
        ["mcp", "add", "--scope", "local", "haetty-dev", "-e", "HAETTY_INSTANCE=dev", "--", exe.as_str(), "mcp"]
    );
    std::fs::remove_file(&started).unwrap();
    let (code, _) = run(&["uninstall", "--scope", "project"], "\n");
    assert_eq!(code, Some(0));
    let (_, args) = haetty_testkit::fake::started(&claude).expect("claude was run again");
    assert_eq!(args, ["mcp", "remove", "--scope", "project", "haetty-dev"]);

    let (code, out) = run(&["install", "--scope", "everywhere"], "");
    assert!(code == Some(2) && out.contains("usage: haetty mcp"), "{out}");
    haetty_testkit::remove_dir_all(&dir);
}

mod tasks {
    use super::*;
    use haetty_proto::wire::{ClientMsg, DaemonMsg, Origin, Secret, SessionState};
    use haetty_proto::{Client, Role, TaskClient};
    use std::path::{Path, PathBuf};

    fn git(dir: &Path, args: &[&str]) {
        let out = Command::new("git")
            .args(args)
            .current_dir(dir)
            .env("HOME", dir)
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .env("GIT_CONFIG_GLOBAL", if cfg!(windows) { "NUL" } else { "/dev/null" })
            .env("GIT_AUTHOR_NAME", "t")
            .env("GIT_AUTHOR_EMAIL", "t@t")
            .env("GIT_COMMITTER_NAME", "t")
            .env("GIT_COMMITTER_EMAIL", "t@t")
            .output()
            .unwrap();
        assert!(out.status.success(), "git {args:?}: {}", String::from_utf8_lossy(&out.stderr));
    }

    fn repo(dir: &Path, name: &str) -> PathBuf {
        let r = dir.join(name);
        std::fs::create_dir_all(&r).unwrap();
        git(&r, &["init", "-q", "-b", "main"]);
        std::fs::write(r.join("a.txt"), "a\n").unwrap();
        git(&r, &["add", "a.txt"]);
        git(&r, &["commit", "-q", "-m", "first"]);
        haetty_cc::winpath::plain_path(&std::fs::canonicalize(&r).unwrap())
    }

    #[cfg(unix)]
    fn fake_claude(dir: &Path) -> (PathBuf, PathBuf) {
        std::fs::create_dir_all(dir.join("bin")).unwrap();
        let marker = dir.join("claude-started.txt");
        let fake = dir.join("bin/claude");
        haetty_testkit::executable_script(
            &fake,
            format!("#!/bin/sh\necho started > '{}'\nexec sleep 60\n", marker.display()),
        );
        (fake, marker)
    }

    #[cfg(windows)]
    fn fake_claude(dir: &Path) -> (PathBuf, PathBuf) {
        std::fs::create_dir_all(dir.join("bin")).unwrap();
        let marker = dir.join("claude-started.txt");
        let fake = dir.join("bin").join("claude.exe");
        let escaped = marker.display().to_string().replace('\'', "''");
        haetty_testkit::fake::named(
            &fake,
            &format!("Set-Content -LiteralPath '{escaped}' -Value 'started'\nStart-Sleep -Seconds 60\n"),
        );
        (fake, marker)
    }

    fn settings(dir: &Path, lines: &[String]) {
        std::fs::create_dir_all(dir.join("config")).unwrap();
        std::fs::write(dir.join("config/config"), lines.join("\n") + "\n").unwrap();
    }

    struct Rig {
        dir: PathBuf,
        ep: haetty_proto::paths::Endpoint,
        _d: TestDaemon,
        marker: PathBuf,
        repo: PathBuf,
    }

    impl Rig {
        fn close(self, s: Server) {
            let dir = self.dir.clone();
            drop(s);
            drop(self);
            haetty_testkit::remove_dir_all(&dir);
        }

        fn close_only(self) {
            let dir = self.dir.clone();
            drop(self);
            haetty_testkit::remove_dir_all(&dir);
        }
    }

    fn rig(name: &str, worker_extra: &str, more: &[&str]) -> Rig {
        let dir = haetty_testkit::run_dir(name);
        let ep = endpoint(&dir, name);
        let d = daemon(&dir, &ep);
        let (fake, marker) = fake_claude(&dir);
        let repo = repo(&dir, "repo");
        let mut lines = vec![
            format!("mcp-task-repos = {}", repo.display()),
            format!("worker-command = \"{}\"{worker_extra}", fake.display()),
        ];
        lines.extend(more.iter().map(|m| m.to_string()));
        settings(&dir, &lines);
        assert!(connect(&ep, "test-control").sync(Duration::from_secs(5)));
        Rig { dir, ep, _d: d, marker, repo }
    }

    fn init(s: &mut Server) {
        s.ask(1, "initialize", r#"{"protocolVersion":"2025-06-18"}"#);
        s.send(r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#);
    }

    fn brief_args(repo: &Path, brief: &str) -> String {
        format!(r#"{{"repo":{:?},"brief":"{brief}"}}"#, repo.to_string_lossy())
    }

    fn held(ep: &haetty_proto::paths::Endpoint) -> Vec<haetty_proto::wire::SessionInfo> {
        connect(ep, "test-list")
            .list_sessions()
            .unwrap()
            .into_iter()
            .filter(|s| s.state == SessionState::Held)
            .collect()
    }

    #[test]
    fn no_task_tool_without_the_flag() {
        let r = rig("mcp-task-off", "", &[]);
        let mut s = Server::start(&r.dir, &r.ep);
        init(&mut s);
        let list = s.ask(2, "tools/list", "{}");
        let names: Vec<&str> = list
            .at(&["result", "tools"])
            .and_then(Json::arr)
            .unwrap()
            .iter()
            .filter_map(|t| t.get("name").and_then(Json::str))
            .collect();
        assert!(!names.contains(&"task_new"), "{names:?}");
        let j = s.ask(3, "tools/call", &format!(r#"{{"name":"task_new","arguments":{}}}"#, brief_args(&r.repo, "x")));
        assert_eq!(Server::error_code(&j), Some(-32602.0), "{j}");
        assert!(held(&r.ep).is_empty() && !r.dir.join("repo-tasks").exists());
        r.close(s);
    }

    #[test]
    fn a_repo_not_listed_is_refused() {
        let r = rig("mcp-task-repo", "", &[]);
        let other = repo(&r.dir, "other");
        let mut s = Server::start_with(&r.dir, &r.ep, &["--tasks", "rakazo"]);
        init(&mut s);
        let list = s.ask(2, "tools/list", "{}");
        let tool = list
            .at(&["result", "tools"])
            .and_then(Json::arr)
            .unwrap()
            .iter()
            .find(|t| t.get("name").and_then(Json::str) == Some("task_new"))
            .expect("the tool with the flag")
            .clone();
        assert_eq!(tool.at(&["annotations", "readOnlyHint"]).and_then(Json::bool), Some(false), "{tool}");
        for (id, asked) in [(3, other.clone()), (4, r.repo.join("sub")), (5, r.dir.join("nowhere"))] {
            std::fs::create_dir_all(r.repo.join("sub")).unwrap();
            let (text, failed) = s.tool(id, "task_new", &brief_args(&asked, "do it"));
            assert!(failed, "{asked:?}: {text}");
            assert!(!text.contains(&other.display().to_string()) || text.contains("not a repository listed"), "{text}");
        }
        let (text, _) = s.tool(6, "task_new", &brief_args(&other, "do it"));
        assert!(text.contains("not a repository listed in mcp-task-repos"), "{text}");
        assert!(held(&r.ep).is_empty(), "no session was made");
        assert!(!r.dir.join("other-tasks").exists() && !r.dir.join("repo-tasks").exists(), "no worktree was made");
        assert!(
            !r.dir.join("state/tasks").exists() || std::fs::read_dir(r.dir.join("state/tasks")).unwrap().count() == 0
        );
        settings(&r.dir, &[]);
        let (text, failed) = s.tool(7, "task_new", &brief_args(&r.repo, "do it"));
        assert!(failed && text.contains("not a repository listed in mcp-task-repos"), "{text}");
        r.close(s);
    }

    #[test]
    fn a_held_worker_runs_no_claude_until_a_control_start() {
        let r = rig("mcp-task-held", "", &[]);
        let mut s = Server::start_with(&r.dir, &r.ep, &["--tasks", "rakazo"]);
        init(&mut s);
        let (text, failed) = s.tool(2, "task_new", &brief_args(&r.repo, "# Fix the parser\\nDone when tests pass."));
        assert!(!failed, "{text}");
        let j = Json::parse(&text).unwrap();
        assert_eq!(j.get("state").and_then(Json::str), Some("held"));
        let session = j.get("session").and_then(Json::str).unwrap().to_string();
        let file = std::fs::read_to_string(r.dir.join("state/tasks/t1.task")).unwrap();
        assert!(file.contains("by=rakazo\n") && file.contains("title=Fix the parser\n"), "{file}");
        let worktree = j.get("worktree").and_then(Json::str).unwrap();
        assert!(Path::new(worktree).exists(), "{worktree}");
        assert!(!worktree.starts_with(r"\\?\"), "plain path expected, got {worktree}");
        let ctl = connect(&r.ep, "test-control");
        let info = ctl.list_sessions().unwrap().into_iter().find(|i| i.id == session).unwrap();
        assert_eq!((info.state, info.pid), (SessionState::Held, None));
        std::thread::sleep(Duration::from_millis(1200));
        assert!(!r.marker.exists(), "no claude ran while held");
        ctl.start_held(&session, Origin::Human).unwrap();
        let end = Instant::now() + Duration::from_secs(30);
        while !r.marker.exists() {
            assert!(Instant::now() < end, "claude did not start after the Control start");
            std::thread::sleep(Duration::from_millis(50));
        }
        assert_eq!(
            ctl.list_sessions().unwrap().into_iter().find(|i| i.id == session).unwrap().state,
            SessionState::Running
        );
        drop(ctl);
        r.close(s);
    }

    #[test]
    fn the_fourth_open_task_is_refused() {
        let r = rig("mcp-task-four", "", &[]);
        let mut s = Server::start_with(&r.dir, &r.ep, &["--tasks", "rakazo"]);
        init(&mut s);
        for i in 0..3 {
            let (text, failed) = s.tool(2 + i, "task_new", &brief_args(&r.repo, &format!("job {i}")));
            assert!(!failed, "{text}");
        }
        let (text, failed) = s.tool(9, "task_new", &brief_args(&r.repo, "job 3"));
        assert!(failed && text.contains("at most 3"), "{text}");
        assert_eq!(held(&r.ep).len(), 3);
        assert_eq!(std::fs::read_dir(r.dir.join("repo-tasks")).unwrap().count(), 3, "no fourth worktree");
        assert!(!r.marker.exists());
        r.close(s);
    }

    #[test]
    fn a_brief_over_16_kib_is_refused() {
        let r = rig("mcp-task-size", "", &[]);
        let mut s = Server::start_with(&r.dir, &r.ep, &["--tasks", "rakazo"]);
        init(&mut s);
        let (text, failed) = s.tool(2, "task_new", &brief_args(&r.repo, &"x".repeat(16 * 1024 + 1)));
        assert!(failed && text.contains("at most 16 KiB"), "{}", &text[..text.len().min(200)]);
        assert!(held(&r.ep).is_empty() && !r.dir.join("repo-tasks").exists());
        let (text, failed) = s.tool(3, "task_new", &brief_args(&r.repo, &"x".repeat(16 * 1024)));
        assert!(!failed, "exactly 16 KiB is taken: {text}");
        r.close(s);
    }

    #[test]
    fn at_once_stays_held_when_the_worker_command_bypasses() {
        let r = rig("mcp-task-bypass", " --dangerously-skip-permissions", &["mcp-task-start = at-once"]);
        let mut s = Server::start_with(&r.dir, &r.ep, &["--tasks", "rakazo"]);
        init(&mut s);
        let (text, failed) = s.tool(2, "task_new", &brief_args(&r.repo, "job"));
        assert!(!failed, "{text}");
        let j = Json::parse(&text).unwrap();
        assert_eq!(j.get("state").and_then(Json::str), Some("held"));
        assert!(j.get("start").and_then(Json::str).unwrap().contains("ignored"), "{text}");
        std::thread::sleep(Duration::from_millis(1200));
        assert_eq!(held(&r.ep).len(), 1);
        assert!(!r.marker.exists(), "no claude ran");
        r.close(s);
    }

    #[test]
    fn one_refusal_text_for_every_reason_a_repo_is_not_taken() {
        let r = rig("mcp-task-same", "", &[]);
        let mut s = Server::start_with(&r.dir, &r.ep, &["--tasks", "rakazo"]);
        init(&mut s);
        let plain_file = r.dir.join("file.txt");
        std::fs::write(&plain_file, "x").unwrap();
        let folder = r.dir.join("not-git");
        std::fs::create_dir_all(&folder).unwrap();
        let other = repo(&r.dir, "other");
        let mut texts = vec![];
        for (i, asked) in [plain_file, folder, other, r.dir.join("missing")].iter().enumerate() {
            let (text, failed) = s.tool(2 + i as u64, "task_new", &brief_args(asked, "job"));
            assert!(failed, "{text}");
            texts.push(text.replace(&asked.display().to_string(), "PATH"));
        }
        assert!(texts.iter().all(|t| *t == texts[0]), "{texts:?}");
        r.close(s);
    }

    #[test]
    fn a_brief_with_a_nul_or_a_control_character_is_refused_before_anything_is_made() {
        let r = rig("mcp-task-nul", "", &[]);
        let mut s = Server::start_with(&r.dir, &r.ep, &["--tasks", "rakazo"]);
        init(&mut s);
        for (i, bad) in ["a\\u0000b", "a\\u001b[2Jb", "a\\rb", "a\\u202eb"].iter().enumerate() {
            let (text, failed) = s.tool(2 + i as u64, "task_new", &brief_args(&r.repo, bad));
            assert!(failed && text.contains("control characters"), "{bad}: {text}");
        }
        assert!(held(&r.ep).is_empty() && !r.dir.join("repo-tasks").exists());
        assert!(
            !r.dir.join("state/tasks").exists() || std::fs::read_dir(r.dir.join("state/tasks")).unwrap().count() == 0
        );
        let (text, failed) = s.tool(9, "task_new", &brief_args(&r.repo, "line one\\n\\tline two"));
        assert!(!failed, "newline and tab are fine: {text}");
        r.close(s);
    }

    #[test]
    fn at_once_starts_nothing_the_server_does_and_says_who_does() {
        let r = rig("mcp-task-once", "", &["mcp-task-start = at-once"]);
        let mut s = Server::start_with(&r.dir, &r.ep, &["--tasks", "rakazo"]);
        init(&mut s);
        let (text, failed) = s.tool(2, "task_new", &brief_args(&r.repo, "job"));
        assert!(!failed, "{text}");
        assert!(text.contains("the person's window starts it"), "{text}");
        std::thread::sleep(Duration::from_millis(1200));
        assert_eq!(held(&r.ep).len(), 1, "the tool's own process started nothing");
        assert!(!r.marker.exists());
        r.close(s);
    }

    #[test]
    fn at_once_stays_held_for_every_permission_option_that_changes_the_questions() {
        for (i, extra) in [
            " --permission-mode acceptEdits",
            " --allow-dangerously-skip-permissions",
            " --settings /x/y.json",
            " --allowedTools Bash",
        ]
        .iter()
        .enumerate()
        {
            let r = rig(&format!("mcp-task-opt{i}"), extra, &["mcp-task-start = at-once"]);
            let mut s = Server::start_with(&r.dir, &r.ep, &["--tasks", "rakazo"]);
            init(&mut s);
            let (text, failed) = s.tool(2, "task_new", &brief_args(&r.repo, "job"));
            assert!(!failed && text.contains("ignored"), "{extra}: {text}");
            r.close(s);
        }
    }

    #[test]
    fn a_tasks_server_is_not_served_when_an_ssh_login_moved_its_folders() {
        let r = rig("mcp-task-ssh", "", &[]);
        let out = Command::new(bin())
            .args(["mcp", "--tasks", "rakazo"])
            .env("HAETTY_INSTANCE", "dev")
            .env("HAETTY_SOCKET", &r.ep.0)
            .env("HAETTY_STATE_DIR", r.dir.join("state"))
            .env("HAETTY_CONFIG_DIR", r.dir.join("config"))
            .env("SSH_CONNECTION", "1.2.3.4 5 6.7.8.9 22")
            .stdin(Stdio::null())
            .output()
            .unwrap();
        assert_eq!(out.status.code(), Some(1));
        assert!(out.stdout.is_empty());
        let err = String::from_utf8_lossy(&out.stderr);
        assert!(err.contains("HAETTY_CONFIG_DIR") && err.contains("restrict"), "{err}");
        r.close_only();
    }

    #[test]
    fn a_task_connection_only_creates_held_sessions_with_the_daemons_environment() {
        let dir = haetty_testkit::run_dir("mcp-task-role");
        let ep = endpoint(&dir, "mcp-task-role");
        let d = daemon_env(
            &dir,
            &ep,
            &["HAETTY_TEST_CLIENT_ONLY"],
            &[("HAETTY_TEST_DAEMON_ONLY", std::ffi::OsStr::new("from-daemon"))],
        );
        let ctl = connect(&ep, "test-control");
        let live = ctl.create(marked("live-session", &dir.join("live.txt"))).unwrap();
        ctl.set_observable(&live, true).unwrap();
        assert!(ctl.sync(Duration::from_secs(5)));

        let out = dir.join("env.txt");
        #[cfg(unix)]
        let mut held_spec = spec(
            "sh",
            &[
                "-c",
                &format!(
                    "echo \"C=${{HAETTY_TEST_CLIENT_ONLY:-none}} D=${{HAETTY_TEST_DAEMON_ONLY:-none}}\" > '{}'; sleep 30",
                    out.display()
                ),
            ],
        );
        #[cfg(windows)]
        let mut held_spec = {
            assert!(!out.to_string_lossy().contains(' '), "{}", out.display());
            let line = format!(
                "set C=none& set D=none& (if defined HAETTY_TEST_CLIENT_ONLY set C=!HAETTY_TEST_CLIENT_ONLY!)& \
                 (if defined HAETTY_TEST_DAEMON_ONLY set D=!HAETTY_TEST_DAEMON_ONLY!)& echo C=!C! D=!D!>{}& \
                 ping -n 30 127.0.0.1 >nul",
                out.display()
            );
            spec("cmd.exe", &["/d", "/v:on", "/c", &line])
        };
        held_spec.env = vec![("HAETTY_TEST_CLIENT_ONLY".into(), "from-client".into())];

        let mut tc = TaskClient::connect(&ep, "rakazo").unwrap();
        let held_id = tc.create_held(held_spec, "rakazo").unwrap();
        let info = ctl.list_sessions().unwrap().into_iter().find(|s| s.id == held_id).unwrap();
        assert_eq!((info.state, info.pid), (SessionState::Held, None));

        let raw = Client::connect(&ep, Role::Task, "rakazo-raw").unwrap();
        assert!(raw.sync(Duration::from_secs(5)));
        let denied = [
            ClientMsg::ListSessions,
            ClientMsg::GetHealth,
            ClientMsg::Create { req: 1, spec: marked("bad", &dir.join("bad.txt")) },
            ClientMsg::StartHeld { session: held_id.clone(), origin: Origin::Human },
            ClientMsg::Write { session: live.clone(), origin: Origin::Human, bytes: Secret(b"x\n".to_vec()) },
            ClientMsg::Paste { session: live.clone(), origin: Origin::Human, text: Secret("x\n".into()) },
            ClientMsg::Close { session: live.clone() },
            ClientMsg::SetObservable { session: live.clone(), on: false },
            ClientMsg::GetScreen { session: live.clone() },
            ClientMsg::ReadEvents { cursor: 0, follow: false },
            ClientMsg::Attach { session: live.clone() },
            ClientMsg::Query { req: 2, query: haetty_proto::query::Query::ListTasks },
            ClientMsg::SendMessage {
                req: 3,
                from: None,
                from_name: "rakazo".into(),
                to: Some(live.clone()),
                ask: false,
                text: Secret("hi".into()),
                host: None,
                depth: 0,
            },
        ];
        for m in &denied {
            raw.send(m).unwrap();
            match raw.next_reply(Duration::from_secs(5)) {
                Some(DaemonMsg::Denied { what }) => assert!(what.contains("as Task"), "{m:?}: {what}"),
                other => panic!("{m:?}: expected Denied, got {other:?}"),
            }
        }
        assert!(!out.exists(), "nothing ran while held");

        ctl.start_held(&held_id, Origin::Human).unwrap();
        let end = Instant::now() + Duration::from_secs(30);
        while !std::fs::read_to_string(&out).is_ok_and(|t| t.ends_with('\n')) && Instant::now() < end {
            std::thread::sleep(Duration::from_millis(50));
        }
        assert_eq!(
            std::fs::read_to_string(&out).unwrap().trim(),
            "C=none D=from-daemon",
            "a held session made by Role::Task gets the daemon's environment, never the client's"
        );

        drop(raw);
        drop(tc);
        drop(ctl);
        drop(d);
        haetty_testkit::remove_dir_all(&dir);
    }
}
