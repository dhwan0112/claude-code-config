#![cfg(windows)]

mod common;

use std::ffi::OsString;
use std::os::windows::process::CommandExt as _;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use common::*;
use haetty_testkit::fake;

const ALONE: &str = "HAETTY_TEST_CHILD_CONSOLE";
const DETACHED_PROCESS: u32 = 0x0000_0008;
const SOON: Duration = Duration::from_secs(60);

const NOTING: &str = r#"using System; using System.IO; using System.Text; using System.Threading; using System.Runtime.InteropServices;
public static class NotingConsole {
    [DllImport("kernel32.dll")] static extern IntPtr GetConsoleWindow();
    [DllImport("kernel32.dll")] static extern uint GetConsoleProcessList(uint[] list, uint count);
    [DllImport("user32.dll")] static extern bool IsWindowVisible(IntPtr h);
    public static int Main(string[] a) {
        IntPtr w = GetConsoleWindow();
        uint n = GetConsoleProcessList(new uint[64], 64);
        bool ended = false;
        Thread t = new Thread(delegate() {
            byte[] b = new byte[64];
            Stream s = Console.OpenStandardInput();
            while (s.Read(b, 0, b.Length) > 0) { }
            ended = true;
        });
        t.IsBackground = true;
        t.Start();
        t.Join(5000);
        string self = System.Reflection.Assembly.GetEntryAssembly().Location;
        string line = "window=" + (w == IntPtr.Zero ? "none" : IsWindowVisible(w) ? "visible" : "hidden") + " consoles=" + n + " input=" + (ended ? "ended" : "waiting");
        File.WriteAllText(self + ".tmp", line, new UTF8Encoding(false));
        File.Move(self + ".tmp", self + ".seen");
        Console.Out.WriteLine("SAID BY THE CHILD");
        return 7;
    }
}
"#;

struct Rig {
    dir: PathBuf,
    exe: PathBuf,
    child: PathBuf,
}

fn rig(name: &str) -> Rig {
    let dir = haetty_testkit::run_dir(name);
    let claude = dir.join("cl");
    std::fs::create_dir_all(&claude).unwrap();
    let (cs, child) = (dir.join("noting.cs"), claude.join("claude.exe"));
    std::fs::write(&cs, NOTING).unwrap();
    let q = |p: &Path| p.display().to_string().replace('\'', "''");
    let built = Command::new(fake::powershell())
        .args(["-NoProfile", "-NonInteractive", "-Command"])
        .arg(format!(
            "Add-Type -TypeDefinition ([IO.File]::ReadAllText('{}')) -OutputAssembly '{}' -OutputType ConsoleApplication",
            q(&cs),
            q(&child)
        ))
        .creation_flags(CREATE_NO_WINDOW)
        .stdin(Stdio::null())
        .output()
        .unwrap();
    assert!(child.is_file(), "the stand-in: {}", String::from_utf8_lossy(&built.stderr));
    let exe = windowed_at(&dir.join("app").join("haetty.exe"));
    assert_eq!(subsystem(&exe), WINDOWED);
    Rig { dir, exe, child }
}

impl Rig {
    fn env(&self) -> Vec<(&'static str, OsString)> {
        let system = PathBuf::from(std::env::var_os("SystemRoot").unwrap());
        let path = [self.child.parent().unwrap().to_path_buf(), system.join("System32"), system];
        vec![
            ("HAETTY_INSTANCE", "dev".into()),
            ("HAETTY_STATE_DIR", self.dir.join("state").into()),
            ("HAETTY_CONFIG_DIR", self.dir.join("config").into()),
            ("PATH", std::env::join_paths(path).unwrap()),
        ]
    }

    fn slot_run(&self) -> Vec<OsString> {
        let mut v: Vec<OsString> = ["orch", "slot", "run", "heavy", "--"].map(OsString::from).into();
        v.push(self.child.clone().into());
        v
    }

    fn seen(&self, what: &str, said: &str) -> String {
        let note = PathBuf::from(format!("{}.seen", self.child.display()));
        let text =
            std::fs::read_to_string(&note).unwrap_or_else(|e| panic!("{what}: the child did not run ({e}): {said}"));
        std::fs::remove_file(&note).unwrap();
        println!("{what}: {text}");
        text
    }

    fn shim(&self) -> Option<PathBuf> {
        let headless = bin().with_file_name("haetty-headless.exe");
        if !headless.is_file() {
            println!("NOT RUN: {} is not built (cargo build -p haetty-headless)", headless.display());
            return None;
        }
        let proxy = self.dir.join("run").join("bin");
        let shim = linked(&headless, &proxy.join("haetty.exe"));
        std::fs::write(proxy.join("haetty.path"), self.exe.display().to_string()).unwrap();
        Some(shim)
    }
}

fn piped(
    program: &Path,
    args: &[OsString],
    env: &[(&str, OsString)],
    input: &str,
    flags: u32,
) -> (Option<i32>, String) {
    use std::io::Write as _;
    let mut c = Command::new(program);
    c.args(args)
        .env_remove("HAETTY_PROXY_DIR")
        .env_remove("HAETTY_ORCH_ITEM")
        .envs(env.iter().map(|(k, v)| (*k, v)))
        .creation_flags(flags)
        .stdin(if input.is_empty() { Stdio::null() } else { Stdio::piped() })
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let mut child = c.spawn().unwrap();
    if let Some(mut to) = child.stdin.take() {
        to.write_all(input.as_bytes()).unwrap();
    }
    let out = haetty_testkit::output_within(child, SOON, "haetty and the program it started");
    (out.status.code(), format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr)))
}

#[test]
fn starts_haetty_from_a_program_without_a_console() {
    let Some(exe) = std::env::var_os(ALONE).map(PathBuf::from) else { return };
    let args: Vec<OsString> =
        std::env::var("HAETTY_TEST_CHILD_ARGS").unwrap().split('\n').map(OsString::from).collect();
    let (code, said) = piped(&exe, &args, &[], &std::env::var("HAETTY_TEST_CHILD_INPUT").unwrap(), 0);
    println!("{said}\nENDED {code:?}");
}

#[test]
fn a_program_started_with_redirected_output_gets_no_window() {
    let r = rig("child-console");
    let install: Vec<OsString> = ["mcp", "install"].map(OsString::from).into();
    let cases = [("slot run", r.slot_run(), ""), ("mcp install", install, "\r\n")];
    let want = "window=none consoles=1 input=ended";
    for (what, args, input) in &cases {
        let mut env = r.env();
        env.push((ALONE, r.exe.clone().into()));
        env.push(("HAETTY_TEST_CHILD_ARGS", args.join(std::ffi::OsStr::new("\n"))));
        env.push(("HAETTY_TEST_CHILD_INPUT", (*input).into()));
        let alone: Vec<OsString> =
            ["--exact", "starts_haetty_from_a_program_without_a_console", "--nocapture"].map(OsString::from).into();
        let (code, said) = piped(&std::env::current_exe().unwrap(), &alone, &env, "", DETACHED_PROCESS);
        assert_eq!(code, Some(0), "{what}: {said}");
        assert!(said.contains("SAID BY THE CHILD") && said.contains("ENDED Some(7)"), "{what}: {said}");
        assert_eq!(r.seen(&format!("{what}, no console anywhere"), &said), want, "{said}");
    }
    if let Some(shim) = r.shim() {
        for (what, args, input) in &cases {
            let (code, said) = piped(&shim, args, &r.env(), input, CREATE_NO_WINDOW);
            assert!(code == Some(7) && said.contains("SAID BY THE CHILD"), "{what}: {code:?} {said}");
            assert_eq!(r.seen(&format!("{what}, as Claude Code's Bash starts it"), &said), want, "{said}");
        }
    }
    haetty_testkit::remove_dir_all(&r.dir);
}

#[test]
fn a_program_started_in_a_tab_shares_the_tab_s_console() {
    let r = rig("child-console-tab");
    let Some(shim) = r.shim() else { return };
    let line = r.dir.join("enter.cmd");
    std::fs::write(&line, format!("@echo.| \"{}\" mcp install\r\n@exit /b %ERRORLEVEL%\r\n", shim.display())).unwrap();
    let cmd = PathBuf::from(std::env::var_os("SystemRoot").unwrap()).join(r"System32\cmd.exe");
    let by_cmd: Vec<OsString> = vec!["/d".into(), "/c".into(), line.into()];
    for (what, program, args) in
        [("slot run in a tab", &shim, r.slot_run()), ("mcp install in a tab, Enter from a pipe", &cmd, by_cmd)]
    {
        let mut spec = haetty_core::CommandSpec::new(program).args(args).cwd(&r.dir);
        for (k, v) in r.env() {
            spec = spec.env(k, v);
        }
        let mut cfg = haetty_core::SessionConfig::new(spec);
        cfg.pty.conpty_dir = Some(r.dir.join("conpty"));
        let s = haetty_core::Session::spawn(cfg).expect("a terminal for the tab");
        let screen = || s.handle.snapshot().map(|snap| snap.text()).unwrap_or_default();
        let end = Instant::now() + SOON;
        let code = loop {
            if let Ok(haetty_core::SessionEvent::Exited(st)) = s.events.recv_timeout(Duration::from_millis(50)) {
                break st.code;
            }
            assert!(Instant::now() < end, "{what} did not end:\n{}", screen());
        };
        let screen = screen();
        assert!(code == Some(7) && screen.contains("SAID BY THE CHILD"), "{what}: {code:?}\n{screen}");
        let seen = r.seen(what, &screen);
        assert!(!seen.contains("consoles=1 ") && !seen.contains("window=visible"), "{what}: {seen}");
        assert!(seen.ends_with("input=ended"), "{what}: {seen}");
    }
    haetty_testkit::remove_dir_all(&r.dir);
}
