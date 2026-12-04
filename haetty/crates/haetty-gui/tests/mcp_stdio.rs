//! Windows: `haetty mcp` started the ways an MCP client and a person start it (stage P5's Windows lines, PW4). The
//! release `haetty.exe` is a windowed program (PE subsystem 2) that gets no console of its own; a client hands it
//! pipes, a shell hands it files. Checked for the console build, for a windowed one (`common::windowed_at`: the build
//! under test when it is windowed, else a copy of it with the subsystem field set to 2) and for the proxy folder's
//! console `haetty.exe` (`haetty-headless.exe` forwarding to the windowed one, when it was built beside the program
//! under test):
//! every line written ends with one `\n` and holds no `\r`, the bytes are UTF-8 whatever the console's code page, a
//! request ending in `\r\n` is answered, and a folder named in Hangul comes back as it was given. Shells run hidden;
//! what PowerShell's own pipeline makes of the bytes is printed, not judged.

#![cfg(windows)]

mod common;

use std::io::{Read, Write};
use std::os::windows::process::CommandExt as _;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

use common::*;
use haetty_cc::json::Json;

const HANGUL_ID: &str = "없는-탭";

/// A proxy folder as the daemon makes it: `haetty.exe` is the console program `headless`, `haetty.path` names `target`.
fn shim_folder(headless: &Path, target: &Path, dir: &Path) -> PathBuf {
    let folder = dir.join("proxy-bin");
    std::fs::create_dir_all(haetty_testkit::check(&folder)).unwrap();
    std::fs::write(folder.join("haetty.path"), target.display().to_string()).unwrap();
    linked(headless, &folder.join("haetty.exe"))
}

struct Ctx {
    dir: PathBuf,
    env: Vec<(&'static str, std::ffi::OsString)>,
    folder: String,
    session: String,
    input: PathBuf,
}

impl Ctx {
    fn command(&self, program: &Path) -> Command {
        let mut c = Command::new(program);
        c.envs(self.env.iter().map(|(k, v)| (k, v))).creation_flags(CREATE_NO_WINDOW);
        c
    }

    /// A shell started hidden with the program, the request file and the files for its output in `HAETTY_T_*`.
    fn shell(&self, shell: &Path, exe: &Path, io: &Path) -> Command {
        let mut c = self.command(shell);
        c.env("HAETTY_T_EXE", exe)
            .env("HAETTY_T_IN", &self.input)
            .env("HAETTY_T_OUT", io.join("out.jsonl"))
            .env("HAETTY_T_ERR", io.join("err.txt"))
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        c
    }
}

fn requests() -> Vec<u8> {
    let lines = [
        (r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-06-18","capabilities":{},"clientInfo":{"name":"t","version":"0"}}}"#.to_string(), "\r\n"),
        (r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#.to_string(), "\n"),
        (r#"{"jsonrpc":"2.0","id":2,"method":"tools/list"}"#.to_string(), "\r\n"),
        (r#"{"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"sessions","arguments":{}}}"#.to_string(), "\n"),
        (format!(r#"{{"jsonrpc":"2.0","id":4,"method":"tools/call","params":{{"name":"screen","arguments":{{"session":"{HANGUL_ID}"}}}}}}"#), "\r\n"),
        (r#"{"jsonrpc":"2.0","id":5,"method":"ping"}"#.to_string(), "\n"),
    ];
    lines.iter().flat_map(|(l, end)| [l.as_bytes(), end.as_bytes()].concat()).collect()
}

const ANSWERS: usize = 5;

fn tool_text(answer: &Json) -> (String, bool) {
    let r = answer.get("result").unwrap_or_else(|| panic!("no result: {answer}"));
    let text = r.get("content").and_then(Json::arr).and_then(|c| c.first()).and_then(|c| c.get("text"));
    (text.and_then(Json::str).unwrap_or_default().to_string(), r.get("isError").and_then(Json::bool) == Some(true))
}

/// The answers by id, when `out` is what the protocol asks for; else what is wrong with it.
fn answers(out: &[u8]) -> Result<Vec<(u64, Json)>, String> {
    if out.contains(&b'\r') {
        return Err("a carriage return in the output".into());
    }
    if out.starts_with(b"\xEF\xBB\xBF") {
        return Err("a byte order mark".into());
    }
    let text = std::str::from_utf8(out).map_err(|e| format!("not UTF-8: {e}"))?;
    let Some(body) = text.strip_suffix('\n') else { return Err("the last line has no line feed".into()) };
    let mut got = vec![];
    for line in body.split('\n') {
        let j = Json::parse(line).map_err(|e| format!("not JSON ({e}): {line:?}"))?;
        if j.get("jsonrpc").and_then(Json::str) != Some("2.0") {
            return Err(format!("no JSON-RPC object: {line:?}"));
        }
        let id = j.get("id").and_then(Json::num).ok_or(format!("an answer without a number as id: {line:?}"))?;
        got.push((id as u64, j));
    }
    got.sort_by_key(|(id, _)| *id);
    Ok(got)
}

/// Judges the bytes one way of starting gave; returns the line for the record.
fn judge(way: &str, ctx: &Ctx, out: &[u8]) -> String {
    let shown = String::from_utf8_lossy(out);
    let got = answers(out).unwrap_or_else(|e| panic!("{way}: {e}\n{shown}"));
    let ids: Vec<u64> = got.iter().map(|(id, _)| *id).collect();
    assert_eq!(ids, [1, 2, 3, 4, 5], "{way}: one answer per request\n{shown}");
    assert_eq!(got[0].1.at(&["result", "protocolVersion"]).and_then(Json::str), Some("2025-06-18"), "{way}");
    let (sessions, failed) = tool_text(&got[2].1);
    assert!(!failed, "{way}: sessions failed: {sessions}");
    let listed = Json::parse(&sessions).unwrap_or_else(|e| panic!("{way}: sessions is not JSON ({e}): {sessions}"));
    let rows = listed.get("sessions").and_then(Json::arr).unwrap_or_default();
    let row = rows.iter().find(|s| s.get("id").and_then(Json::str) == Some(ctx.session.as_str()));
    let cwd = row.and_then(|s| s.get("cwd")).and_then(Json::str).unwrap_or_default();
    assert_eq!(cwd, ctx.folder, "{way}: the Hangul folder as it was given\n{sessions}");
    assert_eq!(tool_text(&got[3].1), (format!("no observable session {HANGUL_ID}"), true), "{way}: Hangul sent back");
    let raw = out.windows("새 폴더".len()).any(|w| w == "새 폴더".as_bytes());
    assert!(raw, "{way}: the folder's Hangul as UTF-8 bytes in the output");
    let tail: Vec<String> = out[out.len().saturating_sub(4)..].iter().map(|b| format!("{b:02x}")).collect();
    format!(
        "{way}: {} bytes, {} line feeds, 0 carriage returns, UTF-8, last bytes {}, cwd {cwd}",
        out.len(),
        out.iter().filter(|b| **b == b'\n').count(),
        tail.join(" ")
    )
}

/// As Claude Code starts a server: pipes for input and output, the input left open until every answer came.
fn piped(ctx: &Ctx, exe: &Path, name: &str, input: &[u8], want: usize) -> Vec<u8> {
    let err = std::fs::File::create(haetty_testkit::check(&ctx.dir.join(format!("{name}-err.txt")))).unwrap();
    let mut child = ctx
        .command(exe)
        .arg("mcp")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(err)
        .spawn()
        .unwrap_or_else(|e| panic!("{}: {e}", exe.display()));
    let mut stdin = child.stdin.take().unwrap();
    let mut stdout = child.stdout.take().unwrap();
    let (tx, rx) = std::sync::mpsc::channel::<Vec<u8>>();
    let reader = std::thread::spawn(move || {
        let mut buf = [0u8; 8192];
        while let Ok(n) = stdout.read(&mut buf) {
            if n == 0 || tx.send(buf[..n].to_vec()).is_err() {
                break;
            }
        }
    });
    stdin.write_all(input).unwrap();
    stdin.flush().unwrap();
    let mut out = vec![];
    let end = Instant::now() + Duration::from_secs(30);
    while out.iter().filter(|b| **b == b'\n').count() < want && Instant::now() < end {
        if let Ok(chunk) = rx.recv_timeout(Duration::from_millis(200)) {
            out.extend(chunk);
        }
    }
    let open = child.try_wait().unwrap().is_none();
    assert!(open, "{name}: the server ended while its input was open");
    drop(stdin);
    assert_eq!(ended(&mut child, Duration::from_secs(15)), Some(0), "{name}: ends with its input");
    let _ = reader.join();
    out.extend(rx.try_iter().flatten());
    out
}

fn io_dir(ctx: &Ctx, name: &str) -> PathBuf {
    let io = ctx.dir.join(format!("io-{name}"));
    std::fs::create_dir_all(haetty_testkit::check(&io)).unwrap();
    io
}

/// Runs the shell to its end (stopped after `within`); the exit code when it ended by itself, and the output file.
fn ran(way: &str, mut c: Command, io: &Path, within: Duration) -> (Option<i32>, Vec<u8>) {
    let mut child = c.spawn().unwrap_or_else(|e| panic!("{way}: {e}"));
    let code = ended(&mut child, within);
    (code, std::fs::read(io.join("out.jsonl")).unwrap_or_default())
}

fn output_of(way: &str, io: &Path, got: (Option<i32>, Vec<u8>)) -> Vec<u8> {
    let err = std::fs::read(io.join("err.txt")).unwrap_or_default();
    assert!(got.0.is_some(), "{way}: did not end in time; stderr: {}", String::from_utf8_lossy(&err));
    got.1
}

fn cmd_way(ctx: &Ctx, exe: &Path, name: &str, page: u32) -> Vec<u8> {
    let io = io_dir(ctx, name);
    let system = std::env::var_os("SystemRoot").map_or_else(|| PathBuf::from(r"C:\Windows"), PathBuf::from);
    let mut c = ctx.shell(&system.join(r"System32\cmd.exe"), exe, &io);
    c.raw_arg(format!(
        r#"/d /s /c "chcp {page} >nul & "%HAETTY_T_EXE%" mcp < "%HAETTY_T_IN%" > "%HAETTY_T_OUT%" 2> "%HAETTY_T_ERR%"""#
    ));
    output_of(name, &io, ran(name, c, &io, Duration::from_secs(60)))
}

fn bash_way(ctx: &Ctx, bash: &Path, exe: &Path, name: &str, page: u32) -> Vec<u8> {
    let io = io_dir(ctx, name);
    let script = io.join("run.sh");
    let text = format!(
        "chcp.com {page} > /dev/null 2>&1\n\"$HAETTY_T_EXE\" mcp < \"$HAETTY_T_IN\" > \"$HAETTY_T_OUT\" 2> \"$HAETTY_T_ERR\"\n"
    );
    std::fs::write(&script, text).unwrap();
    let mut c = ctx.shell(bash, exe, &io);
    c.arg(&script);
    output_of(name, &io, ran(name, c, &io, Duration::from_secs(60)))
}

fn powershell_way(ctx: &Ctx, shell: &Path, exe: &Path, name: &str, script: &str) -> (PathBuf, (Option<i32>, Vec<u8>)) {
    let io = io_dir(ctx, name);
    let file = io.join("run.ps1");
    haetty_testkit::fake::write_script(&file, script);
    let mut c = ctx.shell(shell, exe, &io);
    c.args(["-NoProfile", "-NonInteractive", "-ExecutionPolicy", "Bypass", "-File"]).arg(&file);
    let got = ran(name, c, &io, Duration::from_secs(60));
    (io, got)
}

/// The program's own handles are the files: nothing of PowerShell's is between them and the program.
const PS_FILES: &str = r#"[void](chcp.com PAGE)
$p = Start-Process -FilePath $env:HAETTY_T_EXE -ArgumentList 'mcp' -RedirectStandardInput $env:HAETTY_T_IN -RedirectStandardOutput $env:HAETTY_T_OUT -RedirectStandardError $env:HAETTY_T_ERR -NoNewWindow -Wait -PassThru
exit $p.ExitCode
"#;

/// PowerShell's pipeline: it encodes the request lines for the program and decodes the program's output itself.
const PS_PIPELINE: &str = r#"[void](chcp.com 949)
SETUP
$r = @(Get-Content -Encoding UTF8 $env:HAETTY_T_IN | & $env:HAETTY_T_EXE mcp 2> $env:HAETTY_T_ERR)
[IO.File]::WriteAllText($env:HAETTY_T_OUT, (($r -join "`n") + "`n"), (New-Object Text.UTF8Encoding $false))
"#;

/// The three settings a person's PowerShell has: a Korean console left as it is, the usual two lines for UTF-8 (in
/// Windows PowerShell 5.1 they put a byte order mark before the first line sent), and UTF-8 without the mark.
const PS_SETUPS: [(&str, &str); 3] = [
    ("cp949", "[Console]::OutputEncoding = [Text.Encoding]::GetEncoding(949)"),
    ("utf8", "[Console]::OutputEncoding = [Text.Encoding]::UTF8; $OutputEncoding = [Text.Encoding]::UTF8"),
    ("utf8-no-mark", "$u = New-Object Text.UTF8Encoding $false; [Console]::OutputEncoding = $u; $OutputEncoding = $u"),
];

/// The test's daemon and its sessions, ended when the test ends or fails (a daemon left running keeps the handles
/// the test run's output goes to).
struct Stage {
    daemon: Child,
    client: haetty_proto::Client,
}

impl Drop for Stage {
    fn drop(&mut self) {
        close_sessions(&self.client);
        let _ = self.daemon.kill();
        let _ = self.daemon.wait();
    }
}

/// What came out of a PowerShell pipeline, for the record only.
fn describe(way: &str, got: &(Option<i32>, Vec<u8>)) -> String {
    let text = String::from_utf8_lossy(&got.1);
    let end = got.0.map_or("stopped after 60 s".to_string(), |c| format!("exit {c}"));
    let lines: Vec<&str> = text.lines().filter(|l| !l.trim().is_empty()).collect();
    let json: Vec<Json> = lines.iter().filter_map(|l| Json::parse(l).ok()).collect();
    let ids: Vec<String> = json.iter().filter_map(|j| j.get("id").map(|i| i.to_string())).collect();
    let errors = json.iter().filter(|j| j.get("error").is_some()).count();
    format!(
        "{way} (PowerShell's pipeline, not judged): {end}, {} lines, {} JSON, ids [{}], {errors} errors, folder's Hangul intact: {}, sent Hangul intact: {}",
        lines.len(),
        json.len(),
        ids.join(","),
        text.contains("새 폴더"),
        text.contains(HANGUL_ID)
    )
}

fn pwsh() -> Option<PathBuf> {
    let path = std::env::var_os("PATH")?;
    std::env::split_paths(&path).map(|d| d.join("pwsh.exe")).find(|p| p.is_file())
}

#[test]
fn the_bytes_of_haetty_mcp_through_pipes_and_shells() {
    let dir = haetty_testkit::run_dir("mcp-stdio");
    let ep = endpoint(&dir, "mcp-stdio");
    let stage = Stage { daemon: daemon(&dir, &ep), client: connect(&ep, "test-control") };
    let c = &stage.client;
    let folder = dir.join("새 폴더").join("proj");
    std::fs::create_dir_all(haetty_testkit::check(&folder)).unwrap();
    let mut shown = spec("cmd", &["/c", "echo shown& ping -n 900 127.0.0.1 > nul"]);
    shown.cwd = Some(folder.to_string_lossy().into_owned());
    let session = c.create(shown).unwrap();
    c.set_observable(&session, true).unwrap();
    assert!(c.sync(Duration::from_secs(5)));

    let input = dir.join("requests.jsonl");
    std::fs::write(&input, requests()).unwrap();
    let ctx = Ctx {
        env: vec![
            ("HAETTY_INSTANCE", "dev".into()),
            ("HAETTY_SOCKET", ep.0.clone().into()),
            ("HAETTY_STATE_DIR", dir.join("state").into()),
        ],
        folder: folder.to_string_lossy().into_owned(),
        session,
        input,
        dir: dir.clone(),
    };

    let built = bin();
    let kind = subsystem(&built);
    println!("the program under test: PE subsystem {kind} ({})", if kind == WINDOWED { "windowed" } else { "console" });
    let windowed = windowed_at(&dir.join("windowed").join("haetty.exe"));
    let mut programs: Vec<(&str, PathBuf)> = vec![];
    if kind != WINDOWED {
        programs.push(("console build", built.clone()));
    }
    programs.push(("windowed", windowed.clone()));
    let headless = built.with_file_name("haetty-headless.exe");
    if headless.is_file() {
        programs.push(("proxy folder's console haetty.exe", shim_folder(&headless, &windowed, &dir)));
    } else {
        println!("NOT RUN: the proxy folder's console haetty.exe ({} is not built)", headless.display());
    }
    let powershell = haetty_testkit::fake::powershell();
    let (bash, pwsh) = (haetty_testkit::fake::git_bash(), pwsh());

    let mut record = vec![];
    for (n, (what, exe)) in programs.iter().enumerate() {
        let way = |w: &str| format!("{what}, {w}");
        let tag = |w: &str| format!("{n}-{w}");
        record.push(judge(&way("pipes"), &ctx, &piped(&ctx, exe, &tag("pipes"), &requests(), ANSWERS)));
        for page in [949, 65001] {
            let w = format!("cmd-{page}");
            record.push(judge(&way(&w), &ctx, &cmd_way(&ctx, exe, &tag(&w), page)));
        }
        match &bash {
            Some(b) => record.push(judge(&way("bash-949"), &ctx, &bash_way(&ctx, b, exe, &tag("bash-949"), 949))),
            None => record.push(way("Git Bash: NOT RUN (no bash.exe)")),
        }
        let shells = [("powershell-5.1", Some(powershell.clone())), ("pwsh-7", pwsh.clone())];
        for (shell_name, shell) in &shells {
            let Some(shell) = shell else {
                record.push(way(&format!("{shell_name}: NOT RUN (not found)")));
                continue;
            };
            for page in ["949", "65001"] {
                let w = format!("{shell_name}-files-{page}");
                let (io, got) = powershell_way(&ctx, shell, exe, &tag(&w), &PS_FILES.replace("PAGE", page));
                record.push(judge(&way(&w), &ctx, &output_of(&w, &io, got)));
            }
            for (setup_name, setup) in PS_SETUPS {
                let w = format!("{shell_name}-pipeline-{setup_name}");
                let (_, got) = powershell_way(&ctx, shell, exe, &tag(&w), &PS_PIPELINE.replace("SETUP", setup));
                record.push(describe(&way(&w), &got));
            }
        }
    }
    for line in &record {
        println!("{line}");
    }
    let root = haetty_testkit::root().file_name().unwrap().to_string_lossy().into_owned();
    let left = processes_matching(&format!("{root}.mcp-stdio.(windowed|proxy-bin|io-)"));
    for p in &left {
        let _ = Command::new("taskkill").args(["/PID", &p.pid.to_string(), "/F"]).output();
    }
    assert!(left.is_empty(), "programs of this test still running (stopped by PID now): {left:?}");

    drop(stage);
    haetty_testkit::remove_dir_all(&dir);
}

/// A request file saved by Notepad or by Windows PowerShell 5.1, and 5.1's pipeline once `$OutputEncoding` is UTF-8,
/// start with a byte order mark.
#[test]
fn a_byte_order_mark_before_the_first_request_is_passed_over() {
    let dir = haetty_testkit::run_dir("mcp-stdio-mark");
    let ctx = Ctx {
        env: vec![("HAETTY_INSTANCE", "dev".into()), ("HAETTY_STATE_DIR", dir.join("state").into())],
        folder: String::new(),
        session: String::new(),
        input: dir.join("none"),
        dir: dir.clone(),
    };
    let mut input = b"\xEF\xBB\xBF".to_vec();
    input.extend_from_slice(b"{\"jsonrpc\":\"2.0\",\"id\":1,\"method\":\"initialize\",\"params\":{}}\r\n");
    input.extend_from_slice(b"{\"jsonrpc\":\"2.0\",\"id\":2,\"method\":\"ping\"}\n");
    let out = piped(&ctx, &bin(), "mark", &input, 2);
    let got = answers(&out).unwrap_or_else(|e| panic!("{e}\n{}", String::from_utf8_lossy(&out)));
    assert_eq!(got.iter().map(|(id, _)| *id).collect::<Vec<_>>(), [1, 2], "{}", String::from_utf8_lossy(&out));
    assert!(got[0].1.at(&["result", "serverInfo"]).is_some(), "{}", got[0].1);
    haetty_testkit::remove_dir_all(&dir);
}
