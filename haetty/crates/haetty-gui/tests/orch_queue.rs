mod common;

use std::collections::BTreeMap;
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::Duration;

use common::{bin, connect, daemon_env, endpoint, TestDaemon};
use haetty_cc::json::Json;
use haetty_proto::paths::Endpoint;
use haetty_proto::query::{load_tasks, Task};

const LIMIT: Duration = Duration::from_secs(180);
const POLL: Duration = Duration::from_millis(200);

#[cfg(unix)]
const FAKE: &str = r#"#!/bin/sh
for last; do :; done
run='@RUN@'
bin='@BIN@'
first=$(printf '%s\n' "$last" | head -n 1)
act=$(printf '%s' "$first" | sed -n 's/.*act-\([a-z]*\)-\([a-z0-9]*\).*/\1/p')
name=$(printf '%s' "$first" | sed -n 's/.*act-\([a-z]*\)-\([a-z0-9]*\).*/\2/p')
printf '%s %s %s %s\n' "$$" "$name" "$act" "${HAETTY_ORCH_ITEM:--}" >> "$run/fake-started"
sid="c-$name-$$"
hk() {
  printf '%s' "$2" | "$bin" hook "$1"
}
report() {
  hk Stop "{\"session_id\":\"$sid\",\"last_assistant_message\":\"$1\"}"
}
(
  hk SessionStart "{\"session_id\":\"$sid\"}"
  hk UserPromptSubmit "{\"session_id\":\"$sid\"}"
  sleep 1
  case "$act" in
    verified)
      report 'Done.\nSTATUS: verified\nEVIDENCE: fake check ran'
      ;;
    quick)
      report 'Done.\nSTATUS: verified\nEVIDENCE: fake check ran'
      sleep 0.2
      kill $$
      ;;
    blocked)
      report 'Stuck.\nSTATUS: blocked\nEVIDENCE: none\nBLOCKERS: the fake was told to block'
      ;;
    ask)
      hk PermissionRequest "{\"session_id\":\"$sid\",\"tool_name\":\"Bash\"}"
      n=0
      while [ ! -e "$run/answer-$name" ] && [ "$n" -lt 1800 ]; do
        sleep 0.1
        n=$((n + 1))
      done
      hk PostToolUse "{\"session_id\":\"$sid\",\"tool_name\":\"Bash\"}"
      report 'Done after the answer.\nSTATUS: verified\nEVIDENCE: fake check ran'
      ;;
    background)
      hk Stop "{\"session_id\":\"$sid\",\"last_assistant_message\":\"A build runs in the background.\",\"background_tasks\":[{\"id\":\"b1\",\"command\":\"make\"}]}"
      sleep 5
      hk UserPromptSubmit "{\"session_id\":\"$sid\"}"
      sleep 1
      report 'Done after the build.\nSTATUS: verified\nEVIDENCE: fake check ran'
      ;;
  esac
  printf '%s\n' "$name" >> "$run/fake-reported"
) </dev/null >/dev/null 2>&1 &
exec python3 -I '@REC@' "$run/stdin-$name"
"#;

#[cfg(unix)]
const RECORDER: &str = "import os, sys, tty\n\
                        tty.setraw(0)\n\
                        out = os.open(sys.argv[1], os.O_WRONLY | os.O_CREAT | os.O_APPEND, 0o600)\n\
                        while True:\n\
                        \x20   b = os.read(0, 4096)\n\
                        \x20   if not b:\n\
                        \x20       break\n\
                        \x20   os.write(out, b)\n";

#[cfg(windows)]
const FAKE_CS: &str = r#"using System;
using System.Diagnostics;
using System.IO;
using System.Runtime.InteropServices;
using System.Text;
using System.Text.RegularExpressions;
using System.Threading;
public static class FakeOrchClaude {
    [DllImport("kernel32.dll")] static extern IntPtr GetStdHandle(int n);
    [DllImport("kernel32.dll")] static extern bool GetConsoleMode(IntPtr h, out uint mode);
    [DllImport("kernel32.dll")] static extern bool SetConsoleMode(IntPtr h, uint mode);
    static void AppendLine(string path, string line) {
        byte[] data = new UTF8Encoding(false).GetBytes(line + "\n");
        for (int i = 0; i < 40; i++) {
            try {
                using (FileStream fs = new FileStream(path, FileMode.Append, FileAccess.Write, FileShare.ReadWrite)) {
                    fs.Write(data, 0, data.Length);
                    fs.Flush();
                }
                return;
            } catch (IOException) {
                Thread.Sleep(25);
            }
        }
    }
    static void Hk(string bin, string ev, string json) {
        ProcessStartInfo psi = new ProcessStartInfo(bin, "hook " + ev);
        psi.UseShellExecute = false;
        psi.RedirectStandardInput = true;
        psi.RedirectStandardOutput = true;
        psi.RedirectStandardError = true;
        psi.CreateNoWindow = true;
        using (Process p = Process.Start(psi)) {
            p.OutputDataReceived += delegate { };
            p.ErrorDataReceived += delegate { };
            p.BeginOutputReadLine();
            p.BeginErrorReadLine();
            byte[] data = new UTF8Encoding(false).GetBytes(json);
            p.StandardInput.BaseStream.Write(data, 0, data.Length);
            p.StandardInput.BaseStream.Flush();
            p.StandardInput.Close();
            p.WaitForExit();
        }
    }
    public static int Main(string[] args) {
        string self = System.Reflection.Assembly.GetEntryAssembly().Location;
        string[] cfg = File.ReadAllLines(self + ".cfg", Encoding.UTF8);
        string run = cfg[0].Trim();
        string bin = cfg[1].Trim();
        string act = "";
        string name = "";
        for (int i = args.Length - 1; i >= 0; i--) {
            string arg = args[i] ?? "";
            int nl = arg.IndexOf('\n');
            string first = nl >= 0 ? arg.Substring(0, nl) : arg;
            Match m = Regex.Match(first, @"act-([a-z]+)-([a-z0-9]+)");
            if (m.Success) {
                act = m.Groups[1].Value;
                name = m.Groups[2].Value;
                break;
            }
        }
        int pid = Process.GetCurrentProcess().Id;
        string item = Environment.GetEnvironmentVariable("HAETTY_ORCH_ITEM");
        if (String.IsNullOrEmpty(item)) item = "-";
        AppendLine(Path.Combine(run, "fake-started"), pid + " " + name + " " + act + " " + item);
        string stdinPath = Path.Combine(run, "stdin-" + name);
        FileStream stdinLog = new FileStream(stdinPath, FileMode.Append, FileAccess.Write, FileShare.ReadWrite);
        string sid = "c-" + name + "-" + pid;
        Thread worker = new Thread(delegate() {
            Hk(bin, "SessionStart", "{\"session_id\":\"" + sid + "\"}");
            Hk(bin, "UserPromptSubmit", "{\"session_id\":\"" + sid + "\"}");
            Thread.Sleep(1000);
            if (act == "verified") {
                Hk(bin, "Stop", "{\"session_id\":\"" + sid + "\",\"last_assistant_message\":\"Done.\\nSTATUS: verified\\nEVIDENCE: fake check ran\"}");
            } else if (act == "quick") {
                Hk(bin, "Stop", "{\"session_id\":\"" + sid + "\",\"last_assistant_message\":\"Done.\\nSTATUS: verified\\nEVIDENCE: fake check ran\"}");
                Thread.Sleep(200);
                AppendLine(Path.Combine(run, "fake-reported"), name);
                stdinLog.Dispose();
                Environment.Exit(0);
            } else if (act == "blocked") {
                Hk(bin, "Stop", "{\"session_id\":\"" + sid + "\",\"last_assistant_message\":\"Stuck.\\nSTATUS: blocked\\nEVIDENCE: none\\nBLOCKERS: the fake was told to block\"}");
            } else if (act == "ask") {
                Hk(bin, "PermissionRequest", "{\"session_id\":\"" + sid + "\",\"tool_name\":\"Bash\"}");
                int n = 0;
                string answer = Path.Combine(run, "answer-" + name);
                while (!File.Exists(answer) && n < 1800) {
                    Thread.Sleep(100);
                    n++;
                }
                Hk(bin, "PostToolUse", "{\"session_id\":\"" + sid + "\",\"tool_name\":\"Bash\"}");
                Hk(bin, "Stop", "{\"session_id\":\"" + sid + "\",\"last_assistant_message\":\"Done after the answer.\\nSTATUS: verified\\nEVIDENCE: fake check ran\"}");
            } else if (act == "background") {
                Hk(bin, "Stop", "{\"session_id\":\"" + sid + "\",\"last_assistant_message\":\"A build runs in the background.\",\"background_tasks\":[{\"id\":\"b1\",\"command\":\"make\"}]}");
                Thread.Sleep(5000);
                Hk(bin, "UserPromptSubmit", "{\"session_id\":\"" + sid + "\"}");
                Thread.Sleep(1000);
                Hk(bin, "Stop", "{\"session_id\":\"" + sid + "\",\"last_assistant_message\":\"Done after the build.\\nSTATUS: verified\\nEVIDENCE: fake check ran\"}");
            }
            AppendLine(Path.Combine(run, "fake-reported"), name);
        });
        worker.IsBackground = true;
        worker.Start();
        IntPtr h = GetStdHandle(-10);
        uint mode;
        if (h != new IntPtr(-1) && GetConsoleMode(h, out mode)) {
            SetConsoleMode(h, mode & ~7u);
        }
        Stream input = Console.OpenStandardInput();
        byte[] buf = new byte[4096];
        try {
            int n;
            while ((n = input.Read(buf, 0, buf.Length)) > 0) {
                stdinLog.Write(buf, 0, n);
                stdinLog.Flush();
            }
        } catch (IOException) { } finally {
            stdinLog.Dispose();
        }
        return 0;
    }
}
"#;

#[cfg(windows)]
const KILL_PARENT_CS: &str = r#"using System;
using System.Diagnostics;
using System.Runtime.InteropServices;
public static class KillParent {
    [StructLayout(LayoutKind.Sequential)]
    struct Pbi {
        public IntPtr Reserved1;
        public IntPtr PebBaseAddress;
        public IntPtr Reserved2_0;
        public IntPtr Reserved2_1;
        public IntPtr UniqueProcessId;
        public IntPtr InheritedFromUniqueProcessId;
    }
    [DllImport("ntdll.dll")]
    static extern int NtQueryInformationProcess(IntPtr h, int cls, ref Pbi pbi, int len, out int ret);
    public static int Main() {
        Pbi pbi = new Pbi();
        int ret;
        int st = NtQueryInformationProcess(Process.GetCurrentProcess().Handle, 0, ref pbi, Marshal.SizeOf(pbi), out ret);
        if (st != 0) return 2;
        int ppid = pbi.InheritedFromUniqueProcessId.ToInt32();
        Process.GetProcessById(ppid).Kill();
        return 0;
    }
}
"#;

#[cfg(windows)]
fn compile_cs(name: &str, source: &str) -> Vec<u8> {
    use std::collections::HashMap;
    use std::sync::Mutex;
    static BUILT: Mutex<Option<HashMap<String, Vec<u8>>>> = Mutex::new(None);
    let mut built = BUILT.lock().unwrap_or_else(|p| p.into_inner());
    if let Some(b) = built.get_or_insert_with(HashMap::new).get(name) {
        return b.clone();
    }
    let dir = haetty_testkit::root().join(format!("fake-{name}"));
    std::fs::create_dir_all(haetty_testkit::check(&dir)).unwrap();
    let (cs, exe) = (dir.join(format!("{name}.cs")), dir.join(format!("{name}.exe")));
    std::fs::write(haetty_testkit::check(&cs), source).unwrap();
    let q = |p: &Path| p.display().to_string().replace('\'', "''");
    let mut compile = Command::new(haetty_testkit::fake::powershell());
    compile
        .args(["-NoProfile", "-NonInteractive", "-Command"])
        .arg(format!(
            "Add-Type -TypeDefinition ([IO.File]::ReadAllText('{}')) -OutputAssembly '{}' -OutputType ConsoleApplication",
            q(&cs),
            q(haetty_testkit::check(&exe))
        ))
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let out = haetty_testkit::platform::starting(|| compile.spawn())
        .and_then(|c| c.wait_with_output())
        .expect("powershell.exe");
    let bytes = std::fs::read(&exe).unwrap_or_else(|e| {
        panic!(
            "the fake program {name} was not built ({e}): {}{}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        )
    });
    built.get_or_insert_with(HashMap::new).insert(name.to_string(), bytes.clone());
    bytes
}

fn stripped() -> Vec<String> {
    let mut v: Vec<String> = [
        "CLAUDECODE",
        "HAETTY_SESSION_ID",
        "HAETTY_COORDINATOR",
        "HAETTY_PROXIED",
        "HAETTY_PROXY_DIR",
        "HAETTY_CLAUDE_SETTINGS",
        "HAETTY_IDE_PORT",
        "HAETTY_ORCH_ITEM",
        "SSH_CONNECTION",
        "SSH_CLIENT",
        "SSH_TTY",
        "SSH_AUTH_SOCK",
    ]
    .into_iter()
    .map(String::from)
    .collect();
    v.extend(
        std::env::vars_os()
            .filter_map(|(k, _)| k.into_string().ok())
            .filter(|k| k.starts_with("CLAUDE_CODE_") || (k.starts_with("CLAUDE_") && k.contains("SESSION"))),
    );
    v
}

fn guarded_path(dir: &Path) -> OsString {
    let mut parts = vec![dir.join("bin")];
    parts.extend(std::env::var_os("PATH").map(|p| std::env::split_paths(&p).collect::<Vec<_>>()).unwrap_or_default());
    std::env::join_paths(parts).unwrap()
}

fn isolation(dir: &Path) -> Vec<(&'static str, OsString)> {
    let home = dir.join("home");
    #[cfg(unix)]
    {
        vec![
            ("HOME", home.clone().into()),
            ("ZDOTDIR", home.clone().into()),
            ("SHELL", "/bin/sh".into()),
            ("XDG_CONFIG_HOME", home.join(".config").into()),
            ("XDG_STATE_HOME", home.join(".local/state").into()),
            ("XDG_DATA_HOME", home.join(".local/share").into()),
            ("XDG_CACHE_HOME", home.join(".cache").into()),
            ("CLAUDE_CONFIG_DIR", dir.join("claude-config").into()),
            ("HAETTY_CONFIG_DIR", dir.join("config").into()),
            ("GIT_CONFIG_NOSYSTEM", "1".into()),
            ("GIT_CONFIG_GLOBAL", "/dev/null".into()),
            ("PATH", guarded_path(dir)),
        ]
    }
    #[cfg(windows)]
    {
        vec![
            ("HOME", home.clone().into()),
            ("USERPROFILE", home.clone().into()),
            ("APPDATA", home.join("AppData/Roaming").into()),
            ("LOCALAPPDATA", home.join("AppData/Local").into()),
            ("CLAUDE_CONFIG_DIR", dir.join("claude-config").into()),
            ("HAETTY_CONFIG_DIR", dir.join("config").into()),
            ("GIT_CONFIG_NOSYSTEM", "1".into()),
            ("GIT_CONFIG_GLOBAL", "NUL".into()),
            ("PATH", guarded_path(dir)),
        ]
    }
}

fn git(dir: &Path, args: &[&str]) {
    let o = Command::new("git")
        .arg("-C")
        .arg(dir)
        .args(["-c", "user.name=t", "-c", "user.email=t@example.invalid", "-c", "commit.gpgsign=false"])
        .args(args)
        .env("HOME", dir)
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_CONFIG_GLOBAL", if cfg!(windows) { "NUL" } else { "/dev/null" })
        .stdin(Stdio::null())
        .output()
        .expect("git");
    assert!(o.status.success(), "git {args:?}: {}", String::from_utf8_lossy(&o.stderr));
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
fn fake_claude(dir: &Path) -> PathBuf {
    std::fs::create_dir_all(dir.join("bin")).unwrap();
    let rec = dir.join("bin/record.py");
    std::fs::write(&rec, RECORDER).unwrap();
    let fake = dir.join("bin/claude");
    let text = FAKE
        .replace("@RUN@", &dir.display().to_string())
        .replace("@BIN@", &bin().display().to_string())
        .replace("@REC@", &rec.display().to_string());
    haetty_testkit::executable_script(&fake, text);
    fake
}

#[cfg(windows)]
fn fake_claude(dir: &Path) -> PathBuf {
    std::fs::create_dir_all(dir.join("bin")).unwrap();
    let fake = dir.join("bin").join("claude.exe");
    std::fs::write(haetty_testkit::check(&fake), compile_cs("orch-claude", FAKE_CS)).unwrap();
    let cfg = PathBuf::from(format!("{}.cfg", fake.display()));
    std::fs::write(haetty_testkit::check(&cfg), format!("{}\n{}\n", dir.display(), bin().display())).unwrap();
    fake
}

struct Rig {
    dir: PathBuf,
    ep: Endpoint,
    repo: PathBuf,
    _daemon: TestDaemon,
}

fn rig(name: &str, settings: &[&str]) -> Rig {
    let dir = haetty_testkit::run_dir(name);
    std::fs::create_dir_all(dir.join("home")).unwrap();
    #[cfg(windows)]
    {
        std::fs::create_dir_all(dir.join("home/AppData/Roaming")).unwrap();
        std::fs::create_dir_all(dir.join("home/AppData/Local")).unwrap();
    }
    let ep = endpoint(&dir, name);
    let fake = fake_claude(&dir);
    let repo = repo(&dir, "repo");
    let mut lines = vec![format!("worker-command = \"{}\"", fake.display())];
    lines.extend(settings.iter().map(|s| s.to_string()));
    std::fs::create_dir_all(dir.join("config")).unwrap();
    std::fs::write(dir.join("config/config"), lines.join("\n") + "\n").unwrap();
    let remove = stripped();
    let remove: Vec<&str> = remove.iter().map(String::as_str).collect();
    let env = isolation(&dir);
    let set: Vec<(&str, &std::ffi::OsStr)> = env.iter().map(|(k, v)| (*k, v.as_os_str())).collect();
    let d = daemon_env(&dir, &ep, &remove, &set);
    assert!(connect(&ep, "orch-queue-test").sync(Duration::from_secs(5)));
    Rig { dir, ep, repo, _daemon: d }
}

fn haetty(r: &Rig, args: &[&str]) -> Command {
    let mut c = Command::new(bin());
    for k in stripped() {
        c.env_remove(k);
    }
    for (k, v) in isolation(&r.dir) {
        c.env(k, v);
    }
    c.args(args)
        .env("HAETTY_INSTANCE", "dev")
        .env("HAETTY_SOCKET", &r.ep.0)
        .env("HAETTY_STATE_DIR", r.dir.join("state"))
        .current_dir(&r.repo)
        .stdin(Stdio::null());
    #[cfg(unix)]
    c.env("XDG_RUNTIME_DIR", r.dir.join("rt"));
    c
}

fn ran(c: &mut Command) -> (Option<i32>, String, String) {
    let o = c.output().unwrap();
    let text = |b: &[u8]| String::from_utf8_lossy(b).trim().to_string();
    (o.status.code(), text(&o.stdout), text(&o.stderr))
}

fn orch(r: &Rig, args: &[&str]) -> (Option<i32>, String, String) {
    let mut all = vec!["orch"];
    all.extend_from_slice(args);
    ran(&mut haetty(r, &all))
}

fn orch_ok(r: &Rig, args: &[&str]) -> String {
    let (code, out, err) = orch(r, args);
    assert_eq!(code, Some(0), "haetty orch {args:?}: {out} {err}");
    out
}

fn llm(r: &Rig, args: &[&str]) -> (Option<i32>, String, String) {
    let mut all = vec!["orch"];
    all.extend_from_slice(args);
    ran(haetty(r, &all).env("CLAUDECODE", "1"))
}

#[derive(Clone, Debug)]
struct Row {
    status: String,
    attempts: u32,
    approved: bool,
    held: Option<String>,
    why: String,
}

fn items(r: &Rig) -> BTreeMap<String, Row> {
    let text = orch_ok(r, &["list", "--json"]);
    let j = Json::parse(&text).unwrap_or_else(|e| panic!("orch list --json: {e}: {text}"));
    let s = |i: &Json, k: &str| i.get(k).and_then(Json::str).unwrap_or_default().to_string();
    j.arr()
        .unwrap()
        .iter()
        .map(|i| {
            let row = Row {
                status: s(i, "status"),
                attempts: i.get("attempts").and_then(Json::num).unwrap_or(-1.0) as u32,
                approved: i.get("approved").and_then(Json::bool).unwrap(),
                held: i.get("held").and_then(Json::str).map(str::to_string),
                why: s(i, "why"),
            };
            (s(i, "id"), row)
        })
        .collect()
}

fn version(r: &Rig, id: &str) -> u64 {
    let text = orch_ok(r, &["show", id, "--json"]);
    let j = Json::parse(&text).unwrap_or_else(|e| panic!("orch show {id} --json: {e}: {text}"));
    j.get("version").and_then(Json::num).unwrap_or_else(|| panic!("no version: {text}")) as u64
}

fn decisions(r: &Rig) -> Vec<(String, String)> {
    let text = orch_ok(r, &["decisions", "--json"]);
    let j = Json::parse(&text).unwrap_or_else(|e| panic!("orch decisions --json: {e}: {text}"));
    j.arr()
        .unwrap()
        .iter()
        .map(|d| {
            let s = |k: &str| d.get(k).and_then(Json::str).unwrap_or("-").to_string();
            (s("item"), s("what"))
        })
        .collect()
}

fn pair(item: &str, what: &str) -> (String, String) {
    (item.to_string(), what.to_string())
}

#[derive(Debug)]
struct Ev {
    kind: String,
    item: String,
    fields: BTreeMap<String, String>,
}

fn events(r: &Rig) -> Vec<Ev> {
    let log = std::fs::read_to_string(r.dir.join("state/orch/events.log")).unwrap_or_default();
    let mut seqs = Vec::new();
    let evs = log
        .lines()
        .map(|l| {
            let mut p = l.split('\t');
            seqs.push(p.next().unwrap().parse::<u64>().unwrap());
            p.next().unwrap();
            let kind = p.next().unwrap().to_string();
            let item = p.next().unwrap_or_default().to_string();
            let fields = p.filter_map(|kv| kv.split_once('=')).map(|(k, v)| (k.to_string(), v.to_string())).collect();
            Ev { kind, item, fields }
        })
        .collect();
    assert_eq!(seqs, (1..=seqs.len() as u64).collect::<Vec<_>>(), "events.log numbers its lines in order");
    evs
}

fn count(evs: &[Ev], kind: &str, item: &str) -> usize {
    evs.iter().filter(|e| e.kind == kind && e.item == item).count()
}

fn first(evs: &[Ev], kind: &str, item: &str) -> Option<usize> {
    evs.iter().position(|e| e.kind == kind && e.item == item)
}

fn went_through(evs: &[Ev], item: &str, to: &str) -> bool {
    evs.iter().any(|e| e.kind == "orch_status" && e.item == item && e.fields.get("to").is_some_and(|t| t == to))
}

fn check_starts(evs: &[Ev], after: &[(&str, &[&str])], active: usize) {
    let mut status: BTreeMap<&str, &str> = BTreeMap::new();
    for e in evs.iter().filter(|e| e.kind == "orch_status") {
        let to = e.fields["to"].as_str();
        status.insert(e.item.as_str(), to);
        if to != "starting" {
            continue;
        }
        let busy: Vec<&str> =
            status.iter().filter(|(_, s)| matches!(**s, "starting" | "running")).map(|(i, _)| *i).collect();
        assert!(busy.len() <= active, "{} started while {busy:?} were starting or running", e.item);
        if let Some((_, deps)) = after.iter().find(|(i, _)| *i == e.item) {
            for d in *deps {
                let s = status.get(d).copied().unwrap_or("pending");
                assert!(matches!(s, "done" | "skipped"), "{} started while its dependency {d} was {s}", e.item);
            }
        }
    }
}

fn fake_items(r: &Rig) -> BTreeMap<String, String> {
    let text = std::fs::read_to_string(r.dir.join("fake-started")).unwrap_or_default();
    text.lines()
        .filter_map(|l| {
            let f: Vec<&str> = l.split_whitespace().collect();
            Some((f.get(1)?.to_string(), f.get(3)?.to_string()))
        })
        .collect()
}

fn branches(r: &Rig) -> Vec<String> {
    let o = Command::new("git")
        .arg("-C")
        .arg(&r.repo)
        .args(["branch", "--list", "--format=%(refname:short)", "task/*"])
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_CONFIG_GLOBAL", if cfg!(windows) { "NUL" } else { "/dev/null" })
        .output()
        .unwrap();
    String::from_utf8_lossy(&o.stdout).lines().map(str::to_string).collect()
}

fn fakes_started(r: &Rig) -> Vec<String> {
    let text = std::fs::read_to_string(r.dir.join("fake-started")).unwrap_or_default();
    let mut v: Vec<String> = text.lines().filter_map(|l| l.split_whitespace().nth(1)).map(str::to_string).collect();
    v.sort();
    v
}

fn tasks(r: &Rig) -> Vec<Task> {
    load_tasks(&r.dir.join("state/tasks"))
}

fn tasks_of(all: &[Task], item: &str) -> usize {
    let prefix = format!("{item}: ");
    all.iter().filter(|t| t.title.starts_with(&prefix)).count()
}

fn sessions(r: &Rig) -> usize {
    connect(&r.ep, "orch-queue-list").list_sessions().unwrap().len()
}

struct Runner {
    child: Child,
    out: PathBuf,
}

impl Drop for Runner {
    fn drop(&mut self) {
        if matches!(self.child.try_wait(), Ok(None)) {
            let _ = self.child.kill();
        }
        let _ = self.child.wait();
    }
}

fn runner(r: &Rig, name: &str) -> Runner {
    let out = r.dir.join(format!("{name}.out"));
    let err = r.dir.join(format!("{name}.err"));
    let child = haetty(r, &["orch", "run"])
        .stdout(std::fs::File::create(&out).unwrap())
        .stderr(std::fs::File::create(&err).unwrap())
        .spawn()
        .expect("haetty orch run");
    Runner { child, out }
}

fn stop_runner(r: &Rig, run: &mut Runner) {
    let text = orch_ok(r, &["stop"]);
    assert!(text.starts_with("stopped the queue"), "{text}");
    let code = common::ended(&mut run.child, Duration::from_secs(10));
    let said = std::fs::read_to_string(&run.out).unwrap_or_default();
    assert_eq!(code, Some(0), "the runner ends with 0 after orch stop: {said}");
    assert!(said.trim_end().ends_with("stopped by orch stop"), "{said}");
}

fn waited<T>(what: &str, mut poll: impl FnMut() -> Option<T>) -> T {
    haetty_testkit::wait_for(what, LIMIT, || {
        let found = poll();
        if found.is_none() {
            std::thread::sleep(POLL);
        }
        found
    })
}

fn finish(r: Rig, runners: Vec<Runner>) {
    let dir = r.dir.clone();
    drop(runners);
    drop(r);
    haetty_testkit::remove_dir_all(&dir);
}

#[test]
fn ten_items_run_to_the_end_two_at_a_time_in_their_order_and_no_question_is_answered() {
    let r = rig("orch-queue-run", &["orch = on", "orch-active = 2", "orch-open = 6"]);
    let adds: [(&str, &[&str]); 10] = [
        ("q1", &["--title", "act-verified-a"]),
        ("q2", &["--title", "act-verified-b", "--after", "q1"]),
        ("q3", &["--title", "act-ask-c"]),
        ("q4", &["--title", "act-blocked-d"]),
        ("q5", &["--title", "act-background-e"]),
        ("q6", &["--title", "act-verified-f", "--after", "q2,q5"]),
        ("q7", &["--title", "act-verified-g"]),
        ("q8", &["--title", "act-verified-h"]),
        ("q9", &["--title", "act-verified-i"]),
        ("q10", &["--title", "act-verified-j", "--after", "q9"]),
    ];
    for (id, flags) in adds {
        let mut args = vec!["add"];
        args.extend_from_slice(flags);
        if id == "q7" {
            let (code, out, err) = llm(&r, &args);
            let hint = "q7 (waits for the person: haetty orch show q7, then haetty orch approve q7 --seen VERSION)";
            assert_eq!((code, out.as_str()), (Some(0), hint), "{err}");
        } else {
            assert_eq!(orch_ok(&r, &args), id);
        }
    }
    let (code, _, err) = llm(&r, &["approve", "q7", "--seen", "1"]);
    assert_eq!(code, Some(1), "an LLM cannot approve its own item: {err}");
    assert!(err.contains("grade plan may not approve"), "{err}");
    let shown = version(&r, "q7");
    assert_eq!(shown, 1);
    let (code, out, err) = llm(&r, &["edit", "q7", "--priority", "-1"]);
    assert_eq!(code, Some(0), "the LLM edits q7 after the person read it: {out}{err}");
    let (code, out, err) = orch(&r, &["approve", "q7", "--seen", &shown.to_string()]);
    assert_eq!((code, out.as_str()), (Some(1), ""), "{err}");
    assert_eq!(err, "haetty orch: q7 changed after version 1: read it again with haetty orch show q7");
    assert!(orch_ok(&r, &["pause", "q8"]).starts_with("held q8"));
    assert_eq!(orch_ok(&r, &["skip", "q9"]), "skipped q9: skipped");
    let before = items(&r);
    assert!(!before["q7"].approved && before["q1"].approved);
    assert_eq!(before["q8"].held.as_deref(), Some("person"));
    assert_eq!((before["q9"].status.as_str(), before["q10"].status.as_str()), ("skipped", "ready"));
    assert_eq!((before["q2"].status.as_str(), before["q6"].status.as_str()), ("pending", "pending"));

    let mut run = runner(&r, "run");
    let not_started = |rows: &BTreeMap<String, Row>, id: &str| {
        let row = &rows[id];
        assert!(row.status == "ready" && row.attempts == 0, "{id} started too early: {row:?}");
    };
    let asked = waited("q3 to ask and show in the decisions", || {
        let rows = items(&r);
        not_started(&rows, "q7");
        not_started(&rows, "q8");
        let d = decisions(&r);
        d.contains(&pair("q3", "asks")).then_some(d)
    });
    assert!(asked.contains(&pair("q7", "approve")), "{asked:?}");
    assert!(!asked.iter().any(|(i, _)| i == "q8"), "a held item is not a decision: {asked:?}");
    std::thread::sleep(Duration::from_secs(3));
    assert!(decisions(&r).contains(&pair("q3", "asks")), "the question still waits for the person");
    assert_eq!(std::fs::read(r.dir.join("stdin-c")).unwrap(), b"", "nothing was typed into the asking worker");
    assert_eq!(items(&r)["q3"].status, "asks");

    assert_eq!(orch_ok(&r, &["resume", "q8"]), "released q8: ready");
    std::fs::write(r.dir.join("answer-c"), "the person answered in the window\n").unwrap();

    let done_but_g = ["q1", "q2", "q3", "q5", "q6", "q8", "q10"];
    waited("every item but q7 to end", || {
        let rows = items(&r);
        not_started(&rows, "q7");
        (done_but_g.iter().all(|i| rows[*i].status == "done") && rows["q4"].status == "blocked").then_some(())
    });
    assert!(decisions(&r).contains(&pair("q7", "approve")));
    let now = version(&r, "q7");
    assert_eq!(now, 2);
    let approved = orch_ok(&r, &["approve", "q7", "--seen", &now.to_string()]);
    assert!(approved.starts_with("approved q7: ready\nversion  2\ntitle    act-verified-g\n"), "{approved}");
    waited("q7 to end after the approval", || (items(&r)["q7"].status == "done").then_some(()));

    let rows = items(&r);
    let statuses: Vec<(&str, &str)> = rows.iter().map(|(i, row)| (i.as_str(), row.status.as_str())).collect();
    let mut want = vec![
        ("q1", "done"),
        ("q10", "done"),
        ("q2", "done"),
        ("q3", "done"),
        ("q4", "blocked"),
        ("q5", "done"),
        ("q6", "done"),
        ("q7", "done"),
        ("q8", "done"),
        ("q9", "skipped"),
    ];
    want.sort();
    assert_eq!(statuses, want);
    assert_eq!(decisions(&r), vec![pair("q4", "blocked")]);

    let evs = events(&r);
    for id in ["q1", "q2", "q3", "q4", "q5", "q6", "q7", "q8", "q10"] {
        assert_eq!((count(&evs, "orch_start", id), count(&evs, "orch_started", id)), (1, 1), "{id} started once");
    }
    assert_eq!(count(&evs, "orch_start", "q9"), 0, "a skipped item never starts");
    check_starts(&evs, &[("q2", &["q1"]), ("q6", &["q2", "q5"]), ("q10", &["q9"])], 2);
    assert!(first(&evs, "orch_approved", "q7") < first(&evs, "orch_start", "q7"));
    assert_eq!(count(&evs, "orch_approved", "q7"), 1, "the stale approve wrote nothing");
    let ok = &evs[first(&evs, "orch_approved", "q7").unwrap()];
    assert_eq!(ok.fields.get("version").map(String::as_str), Some("2"));
    assert!(first(&evs, "orch_edited", "q7") < first(&evs, "orch_approved", "q7"));
    assert!(first(&evs, "orch_unheld", "q8") < first(&evs, "orch_start", "q8"));
    assert!(first(&evs, "orch_approved", "q7").is_some() && first(&evs, "orch_unheld", "q8").is_some());
    assert!(went_through(&evs, "q3", "asks") && went_through(&evs, "q5", "background"));
    assert!(went_through(&evs, "q4", "blocked"));

    let all = tasks(&r);
    assert_eq!(all.len(), 9);
    for id in ["q1", "q2", "q3", "q4", "q5", "q6", "q7", "q8", "q10"] {
        assert_eq!(tasks_of(&all, id), 1, "{id} has one task");
    }
    assert_eq!(sessions(&r), 9, "one worker per started item");
    assert_eq!(fakes_started(&r), ["a", "b", "c", "d", "e", "f", "g", "h", "j"]);

    stop_runner(&r, &mut run);
    for name in ["a", "b", "c", "d", "e", "f", "g", "h", "j"] {
        let got = std::fs::read(r.dir.join(format!("stdin-{name}"))).unwrap();
        assert!(got.is_empty(), "worker {name} got input: {:?}", String::from_utf8_lossy(&got));
    }
    finish(r, vec![run]);
}

#[test]
fn a_runner_killed_in_the_middle_of_a_start_comes_back_without_a_second_worker() {
    let r = rig("orch-queue-restart", &["orch = on", "orch-active = 2"]);
    let lock = r.dir.join("state/tasks/.lock");
    std::fs::create_dir_all(lock.parent().unwrap()).unwrap();
    std::fs::write(&lock, "0\n").unwrap();
    let mut gone = runner(&r, "run1");
    for n in 1..=4 {
        assert_eq!(orch_ok(&r, &["add", "--title", &format!("act-verified-r{n}")]), format!("q{n}"));
    }
    waited("the first start", || first(&events(&r), "orch_start", "q1"));
    let (code, _, err) = orch(&r, &["run", "--once"]);
    assert_eq!((code, err), (Some(1), format!("a runner runs (pid {})", gone.child.id())));
    let pid = gone.child.id();
    gone.child.kill().unwrap();
    gone.child.wait().unwrap();
    assert!(!common::alive(pid));
    let cut: Vec<String> = items(&r).into_iter().filter(|(_, row)| row.status == "starting").map(|(i, _)| i).collect();
    assert!(cut.contains(&"q1".to_string()), "{cut:?}");
    assert!(tasks(&r).is_empty(), "the killed runner made no task");
    std::fs::remove_file(&lock).unwrap();

    let mut again = runner(&r, "run2");
    waited("all four to end", || items(&r).values().all(|row| row.status == "done").then_some(()));
    let all = tasks(&r);
    let evs = events(&r);
    let rows = items(&r);
    for id in ["q1", "q2", "q3", "q4"] {
        let twice = cut.iter().any(|c| c == id);
        assert_eq!(tasks_of(&all, id), 1, "{id} has one task");
        assert_eq!(count(&evs, "orch_started", id), 1, "{id} was started once");
        assert_eq!(count(&evs, "orch_start", id), 1 + usize::from(twice), "{id}: a cut start is made again");
        assert_eq!(rows[id].attempts, 1 + u32::from(twice));
    }
    assert_eq!(all.len(), 4);
    assert_eq!(sessions(&r), 4, "no item has two workers");
    assert_eq!(fakes_started(&r), ["r1", "r2", "r3", "r4"]);
    check_starts(&evs, &[], 2);
    stop_runner(&r, &mut again);
    finish(r, vec![gone, again]);
}

#[test]
fn the_runner_refuses_and_starts_nothing_while_orch_is_off() {
    let r = rig("orch-queue-off", &["orch-active = 2"]);
    assert_eq!(orch_ok(&r, &["add", "--title", "act-verified-x"]), "q1");
    for args in [&["run"][..], &["run", "--once"][..]] {
        let (code, out, err) = orch(&r, args);
        assert_eq!((code, out.as_str(), err.as_str()), (Some(2), "", "orch is off (config: orch = on)"));
    }
    assert!(orch_ok(&r, &["status"]).starts_with("orch: off"));
    std::thread::sleep(Duration::from_secs(1));
    let rows = items(&r);
    assert_eq!((rows["q1"].status.as_str(), rows["q1"].attempts), ("ready", 0));
    assert_eq!(count(&events(&r), "orch_start", "q1"), 0);
    assert!(tasks(&r).is_empty());
    assert_eq!(sessions(&r), 0);
    assert!(fakes_started(&r).is_empty());
    assert!(orch_ok(&r, &["status"]).contains("runner: none"));
    finish(r, vec![]);
}

#[test]
fn a_start_that_keeps_failing_gives_up_after_three_attempts_and_never_starts_a_fourth_time() {
    let r = rig("orch-queue-gave-up", &["orch = on"]);
    let broken = repo(&r.dir, "broken");
    let broken_text = broken.display().to_string();
    assert_eq!(orch_ok(&r, &["add", "--title", "act-verified-x", "--repo", &broken_text]), "q1");
    std::fs::remove_dir_all(broken.join(".git")).unwrap();
    let mut run = runner(&r, "run");
    for n in 1..=3u32 {
        let row = waited(&format!("start {n} to be refused"), || {
            let row = items(&r).remove("q1").unwrap();
            (row.status == "start_refused" && row.attempts == n).then_some(row)
        });
        assert!(row.why.contains("not a git repository"), "{row:?}");
        let text = orch_ok(&r, &["requeue", "q1"]);
        if n < 3 {
            assert_eq!(text, "requeued q1: ready");
        } else {
            assert!(text.starts_with("requeued q1: gave_up (gave up after 3 attempts"), "{text}");
        }
    }
    std::thread::sleep(Duration::from_secs(5));
    let row = items(&r).remove("q1").unwrap();
    assert_eq!((row.status.as_str(), row.attempts), ("gave_up", 3));
    let evs = events(&r);
    assert_eq!((count(&evs, "orch_start", "q1"), count(&evs, "orch_start_refused", "q1")), (3, 3));
    let (code, _, err) = orch(&r, &["requeue", "q1"]);
    assert_eq!(code, Some(1));
    assert!(err.contains("gave up after 3 attempts"), "{err}");
    assert_eq!(decisions(&r), vec![pair("q1", "gave_up")]);
    assert!(tasks(&r).is_empty());
    assert_eq!(sessions(&r), 0);
    assert!(fakes_started(&r).is_empty());
    stop_runner(&r, &mut run);
    finish(r, vec![run]);
}

#[test]
fn a_cancel_and_a_stop_while_starts_wait_for_the_task_lock_leave_no_task_and_no_worker() {
    let r = rig("orch-queue-inflight", &["orch = on", "orch-active = 2"]);
    let lock = r.dir.join("state/tasks/.lock");
    std::fs::create_dir_all(lock.parent().unwrap()).unwrap();
    std::fs::write(&lock, "0\n").unwrap();
    for n in 1..=3 {
        assert_eq!(orch_ok(&r, &["add", "--title", &format!("act-verified-s{n}")]), format!("q{n}"));
    }
    let mut run = runner(&r, "run");
    waited("both starts journaled", || {
        let rows = items(&r);
        (rows["q1"].status == "starting" && rows["q2"].status == "starting").then_some(())
    });
    let cancel = orch_ok(&r, &["cancel", "q2"]);
    assert!(
        cancel.starts_with("cancelled q2: cancelled (cancelled while starting: the runner does not make"),
        "{cancel}"
    );
    let stop = orch_ok(&r, &["stop", "--close"]);
    assert!(stop.contains("\nstarting: q1 (the runner checks the stop again"), "{stop}");
    std::fs::remove_file(&lock).unwrap();
    let code = common::ended(&mut run.child, Duration::from_secs(60));
    let said = std::fs::read_to_string(&run.out).unwrap_or_default();
    assert_eq!(code, Some(0), "{said}");
    assert!(said.contains("q1 not started: stopped by person before the start; it is ready again"), "{said}");
    assert!(said.contains("q2 start refused: cancelled before its start"), "{said}");
    assert!(said.trim_end().ends_with("stopped by orch stop"), "{said}");
    std::thread::sleep(Duration::from_secs(2));
    let rows = items(&r);
    assert_eq!((rows["q1"].status.as_str(), rows["q2"].status.as_str()), ("ready", "cancelled"), "{rows:?}");
    assert_eq!(rows["q3"].status, "ready");
    assert_eq!(sessions(&r), 0, "no worker was made after the cancel and the stop");
    assert!(tasks(&r).is_empty(), "the task made while the stop came was taken back");
    assert!(branches(&r).is_empty(), "{:?}", branches(&r));
    assert!(fakes_started(&r).is_empty());
    finish(r, vec![run]);
}

#[test]
fn a_runner_killed_while_it_makes_a_task_comes_back_and_finishes_without_a_refusal() {
    let r = rig("orch-queue-kill-in-git", &["orch = on", "orch-active = 1"]);
    let hook = r.repo.join(".git/hooks/post-checkout");
    let marker = r.dir.join("hook-in");
    #[cfg(unix)]
    haetty_testkit::executable_script(&hook, format!("#!/bin/sh\ntouch '{}'\nsleep 3\n", marker.display()));
    #[cfg(windows)]
    std::fs::write(&hook, format!("#!/bin/sh\ntouch '{}'\nsleep 3\n", marker.to_string_lossy().replace('\\', "/")))
        .unwrap();
    for n in 1..=2 {
        assert_eq!(orch_ok(&r, &["add", "--title", &format!("act-verified-k{n}")]), format!("q{n}"));
    }
    let mut gone = runner(&r, "run1");
    waited("git worktree add inside the runner's start", || marker.exists().then_some(()));
    let pid = gone.child.id();
    gone.child.kill().unwrap();
    gone.child.wait().unwrap();
    assert!(!common::alive(pid));
    let _ = std::fs::remove_file(&hook);
    waited("the orphaned git to finish its branch", || (!branches(&r).is_empty()).then_some(()));
    if hook.exists() {
        std::fs::remove_file(&hook).unwrap();
    }
    std::thread::sleep(Duration::from_secs(1));
    assert!(r.dir.join("state/tasks/.lock").exists(), "the killed runner left the task lock");
    assert!(tasks(&r).is_empty(), "no task record was written");
    let mut again = runner(&r, "run2");
    waited("both items done", || items(&r).values().all(|row| row.status == "done").then_some(()));
    let rows = items(&r);
    assert_eq!((rows["q1"].attempts, rows["q2"].attempts), (2, 1), "{rows:?}");
    let all = tasks(&r);
    assert_eq!((tasks_of(&all, "q1"), tasks_of(&all, "q2"), all.len()), (1, 1, 2));
    assert!(all.iter().all(|t| t.id != "t1"), "the leftover t1 branch was skipped: {all:?}");
    let evs = events(&r);
    assert_eq!(count(&evs, "orch_start_refused", "q1"), 0);
    assert_eq!(sessions(&r), 2);
    assert_eq!(fakes_started(&r), ["k1", "k2"]);
    stop_runner(&r, &mut again);
    finish(r, vec![gone, again]);
}

#[test]
fn a_worker_that_reports_verified_and_exits_is_done_and_its_dependent_runs() {
    let r = rig("orch-queue-quick", &["orch = on"]);
    assert_eq!(orch_ok(&r, &["add", "--title", "act-quick-z"]), "q1");
    assert_eq!(orch_ok(&r, &["add", "--title", "act-verified-y", "--after", "q1"]), "q2");
    let mut run = runner(&r, "run");
    waited("both done", || items(&r).values().all(|row| row.status == "done").then_some(()));
    assert!(decisions(&r).is_empty(), "{:?}", decisions(&r));
    let env = fake_items(&r);
    assert_eq!((env["z"].as_str(), env["y"].as_str()), ("q1", "q2"), "each worker knows its item: {env:?}");
    stop_runner(&r, &mut run);
    finish(r, vec![run]);
}

#[test]
fn a_dead_slot_holder_is_reclaimed_by_the_next_slot_run_while_no_runner_runs() {
    let r = rig("orch-queue-slot", &[]);
    #[cfg(unix)]
    {
        let (code, _, _) = orch(&r, &["slot", "run", "heavy:2", "--", "sh", "-c", "kill -9 $PPID"]);
        assert_eq!(code, None, "the holder was killed by a signal");
        let (code, out, err) = orch(&r, &["slot", "run", "heavy:1", "--timeout", "4", "--", "true"]);
        assert_eq!(code, Some(0), "{out} {err}");
    }
    #[cfg(windows)]
    {
        let killer = r.dir.join("bin").join("kill-parent.exe");
        std::fs::write(haetty_testkit::check(&killer), compile_cs("kill-parent", KILL_PARENT_CS)).unwrap();
        let killer_str = killer.display().to_string();
        let (code, _, _) = orch(&r, &["slot", "run", "heavy:2", "--", &killer_str]);
        assert_ne!(code, Some(0), "the holder was killed");
        let (code, out, err) =
            orch(&r, &["slot", "run", "heavy:1", "--timeout", "4", "--", "cmd.exe", "/c", "exit", "0"]);
        assert_eq!(code, Some(0), "{out} {err}");
    }
    let st = orch_ok(&r, &["status", "--json"]);
    assert!(st.contains(r#""runner":null,"runner_runs":false"#), "{st}");
    let evs = events(&r);
    assert_eq!(evs.iter().filter(|e| e.kind == "orch_release").count(), 2, "{evs:?}");
    finish(r, vec![]);
}

#[test]
fn a_damaged_line_in_the_middle_of_the_journal_refuses_every_write_and_says_why() {
    let r = rig("orch-queue-damage", &[]);
    assert_eq!(orch_ok(&r, &["add", "--title", "one"]), "q1");
    assert_eq!(orch_ok(&r, &["add", "--title", "two"]), "q2");
    let j = r.dir.join("state/orch/journal");
    let text = std::fs::read_to_string(&j).unwrap();
    let mut lines: Vec<&str> = text.lines().collect();
    lines.insert(1, "{\"not\":\"an op\"}");
    std::fs::write(&j, lines.join("\n") + "\n").unwrap();
    let damaged = std::fs::read_to_string(&j).unwrap();
    let (code, out, err) = orch(&r, &["add", "--title", "three"]);
    assert_eq!(code, Some(1), "{out}");
    assert!(err.contains("line 2 is damaged") && err.contains("nothing is written to the queue"), "{err}");
    let (code, out, err) = orch(&r, &["list"]);
    assert_eq!(code, Some(0));
    assert!(out.starts_with("q1") && !out.contains("q2"), "{out}");
    assert!(err.contains("the read stopped there"), "the list says what it could not read: {err}");
    assert_eq!(std::fs::read_to_string(&j).unwrap(), damaged, "nothing was appended");
    finish(r, vec![]);
}
