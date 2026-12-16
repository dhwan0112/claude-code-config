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
        let mut c = Command::new(bin());
        c.arg("mcp")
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
        let _ = input;
        spec("cmd", &["/c", &format!("echo {marker}& ping -n 120 127.0.0.1 > nul")])
    }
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
    #[cfg(unix)]
    {
        assert_eq!(std::fs::read_to_string(&a_in).unwrap_or_default(), "", "nothing reached A");
        assert_eq!(std::fs::read_to_string(&b_in).unwrap_or_default(), "", "nothing reached B");
    }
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
    use std::os::unix::fs::PermissionsExt;
    let dir = haetty_testkit::run_dir("mcp-install");
    let bin_dir = dir.join("bin");
    std::fs::create_dir_all(&bin_dir).unwrap();
    let got = dir.join("claude-args.txt");
    let claude = bin_dir.join("claude");
    std::fs::write(&claude, format!("#!/bin/sh\nprintf '%s\\n' \"$@\" > '{}'\n", got.display())).unwrap();
    std::fs::set_permissions(&claude, std::fs::Permissions::from_mode(0o755)).unwrap();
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
