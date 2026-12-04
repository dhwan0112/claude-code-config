//! Windows: `haetty mcp install` / `uninstall` (stage P5's Windows lines, PW4), with a recording fake claude first on
//! `PATH` (never the real one): the line `--print` shows is pasted into cmd, Windows PowerShell 5.1, PowerShell 7 and
//! Git Bash (each hidden) and must start claude with the same arguments in all of them, also when haetty's own path
//! has a space or Hangul; Enter runs `claude.exe` and an npm-style `claude.cmd` with those arguments; the program
//! named is the `haetty.exe` on `PATH` behind the install's `current` junction and never a `\\?\` path; and in a tab
//! (the proxy folder's console `haetty.exe` in a terminal of its own, no window) Enter reaches the question.

#![cfg(windows)]

mod common;

use std::ffi::OsString;
use std::io::{Read, Write};
use std::os::windows::process::CommandExt as _;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use common::*;
use haetty_testkit::fake;

const NAME: &str = "haetty-dev";

fn system() -> PathBuf {
    std::env::var_os("SystemRoot").map_or_else(|| PathBuf::from(r"C:\Windows"), PathBuf::from)
}

/// `PATH` for a run: `first`, then the system's folders (no other claude and no other haetty can be on it).
fn path_of(first: &[&Path]) -> OsString {
    let system = system();
    let dirs = first.iter().map(|p| p.to_path_buf()).chain([system.join("System32"), system.clone()]);
    std::env::join_paths(dirs).unwrap()
}

struct Ran {
    code: Option<i32>,
    out: String,
    err: String,
}

impl Ran {
    fn all(&self) -> String {
        format!("{}{}", self.out, self.err)
    }
}

fn haetty(exe: &Path, state: &Path, path: &OsString) -> Command {
    let mut c = Command::new(exe);
    c.env("HAETTY_INSTANCE", "dev")
        .env("HAETTY_STATE_DIR", state)
        .env("PATH", path)
        .env_remove("HAETTY_PROXY_DIR")
        .creation_flags(CREATE_NO_WINDOW);
    c
}

/// `exe mcp ARGS` with `input` on its standard input; both outputs are pipes (a windowed program writes there).
fn mcp(mut c: Command, args: &[&str], input: &str) -> Ran {
    c.arg("mcp").args(args).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped());
    let mut child = c.spawn().expect("haetty mcp");
    child.stdin.take().unwrap().write_all(input.as_bytes()).unwrap();
    let code = ended(&mut child, Duration::from_secs(60));
    let (mut out, mut err) = (vec![], vec![]);
    child.stdout.take().unwrap().read_to_end(&mut out).unwrap();
    child.stderr.take().unwrap().read_to_end(&mut err).unwrap();
    Ran { code, out: String::from_utf8(out).expect("UTF-8 output"), err: String::from_utf8_lossy(&err).into_owned() }
}

/// What the fake claude recorded (its arguments, one per line) since `args` was last removed.
fn recorded(args: &Path) -> Option<Vec<String>> {
    let text = std::fs::read_to_string(args).ok()?;
    let _ = std::fs::remove_file(args);
    Some(text.lines().map(String::from).collect())
}

fn install_args(scope: &str, exe: &Path) -> Vec<String> {
    let exe = exe.to_string_lossy();
    ["mcp", "add", "--scope", scope, NAME, "-e", "HAETTY_INSTANCE=dev", "--", &exe, "mcp"].map(String::from).into()
}

/// Runs `line` as a person who pasted it into `shell` would; the shell's own output for a failure's message.
fn pasted(shell: &str, program: &Path, line: &str, dir: &Path, path: &OsString) -> String {
    let work = dir.join(format!("paste-{shell}"));
    std::fs::create_dir_all(haetty_testkit::check(&work)).unwrap();
    let mut c = Command::new(program);
    c.env("PATH", path)
        .env_remove("HAETTY_PROXY_DIR")
        .creation_flags(CREATE_NO_WINDOW)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    match shell {
        "cmd" => {
            c.raw_arg(format!("/d /s /c \"{line}\""));
        }
        "bash" => {
            let script = work.join("line.sh");
            std::fs::write(&script, format!("{line}\n")).unwrap();
            c.arg(&script);
        }
        _ => {
            let script = work.join("line.ps1");
            fake::write_script(&script, &format!("{line}\n"));
            c.args(["-NoProfile", "-NonInteractive", "-ExecutionPolicy", "Bypass", "-File"]).arg(&script);
        }
    }
    let mut child = c.spawn().unwrap_or_else(|e| panic!("{shell}: {e}"));
    let code = ended(&mut child, Duration::from_secs(60));
    let (mut out, mut err) = (vec![], vec![]);
    child.stdout.take().unwrap().read_to_end(&mut out).unwrap();
    child.stderr.take().unwrap().read_to_end(&mut err).unwrap();
    format!("exit {code:?}: {}{}", String::from_utf8_lossy(&out).trim(), String::from_utf8_lossy(&err).trim())
}

fn shells() -> Vec<(&'static str, PathBuf)> {
    let mut v = vec![("cmd", system().join(r"System32\cmd.exe")), ("powershell", fake::powershell())];
    let path = std::env::var_os("PATH").unwrap_or_default();
    match std::env::split_paths(&path).map(|d| d.join("pwsh.exe")).find(|p| p.is_file()) {
        Some(p) => v.push(("pwsh", p)),
        None => println!("NOT RUN: PowerShell 7 (no pwsh.exe on PATH)"),
    }
    match fake::git_bash() {
        Some(b) => v.push(("bash", b)),
        None => println!("NOT RUN: Git Bash (no bash.exe)"),
    }
    v
}

#[test]
fn the_printed_line_starts_claude_the_same_way_in_every_shell() {
    let dir = haetty_testkit::run_dir("mcp-install-line");
    let claude_dir = dir.join("cl");
    let args = fake::args_recording(&claude_dir.join("claude.exe"));
    let path = path_of(&[&claude_dir]);
    let built = bin();
    println!("the program under test: PE subsystem {}", subsystem(&built));
    let programs = [
        ("in a folder with Hangul and a space", linked(&built, &dir.join("새 폴더 a").join("haetty.exe"))),
        ("windowed, in Program Files", windowed_at(&dir.join("Program Files").join("haetty").join("haetty.exe"))),
    ];
    let shells = shells();
    let mut wrong = vec![];
    for (what, exe) in &programs {
        let shown = mcp(haetty(exe, &dir.join("state"), &path), &["install", "--print"], "");
        assert_eq!(shown.code, Some(0), "{what}: {}", shown.all());
        assert!(shown.out.ends_with('\n') && !shown.out.contains('\r'), "{what}: one line: {:?}", shown.out);
        let line = shown.out.trim_end();
        println!("{what}: {line}");
        assert!(recorded(&args).is_none(), "{what}: --print runs nothing");
        let want = install_args("user", exe);
        for (shell, program) in &shells {
            let said = pasted(shell, program, line, &dir, &path);
            match recorded(&args) {
                Some(got) if got == want => {
                    println!("{what}: {shell} started claude with these {} arguments", got.len())
                }
                got => wrong.push(format!("{what}: pasted into {shell}: claude got {got:?}; {shell}: {said}")),
            }
        }
    }
    assert!(wrong.is_empty(), "the line does not start claude with its arguments:\n{}", wrong.join("\n"));
    haetty_testkit::remove_dir_all(&dir);
}

#[test]
fn enter_runs_claude_exe_or_claude_cmd_with_these_arguments() {
    let dir = haetty_testkit::run_dir("mcp-install-enter");
    let state = dir.join("state");
    let exe = linked(&bin(), &dir.join("새 폴더 a").join("haetty.exe"));
    let claude_dir = dir.join("cl");
    let args = fake::args_recording(&claude_dir.join("claude.exe"));
    let path = path_of(&[&claude_dir]);
    let run = |a: &[&str], input: &str| mcp(haetty(&exe, &state, &path), a, input);

    let none = run(&["install"], "");
    assert!(none.code == Some(1) && none.all().contains("cancelled"), "end of input cancels: {}", none.all());
    let no = run(&["install"], "no\r\n");
    assert!(no.code == Some(1) && recorded(&args).is_none(), "anything but Enter cancels: {}", no.all());
    for enter in ["\n", "\r\n"] {
        let ran = run(&["install", "--scope", "local"], enter);
        assert_eq!(ran.code, Some(0), "{}", ran.all());
        assert_eq!(recorded(&args), Some(install_args("local", &exe)), "Enter as {enter:?}: {}", ran.all());
    }
    let gone = run(&["uninstall", "--scope", "project"], "\r\n");
    assert_eq!(gone.code, Some(0), "{}", gone.all());
    assert_eq!(recorded(&args), Some(["mcp", "remove", "--scope", "project", NAME].map(String::from).into()));
    let bad = run(&["install", "--scope", "everywhere"], "");
    assert!(bad.code == Some(2) && bad.all().contains("usage: haetty mcp"), "{}", bad.all());

    let npm = dir.join("npm bin");
    let behind = fake::args_recording(&npm.join("real").join("claude.exe"));
    std::fs::write(npm.join("claude.cmd"), "@\"%~dp0real\\claude.exe\" %*\r\n").unwrap();
    let ran = mcp(haetty(&exe, &state, &path_of(&[&npm, &claude_dir])), &["install"], "\r\n");
    assert_eq!(ran.code, Some(0), "claude.cmd: {}", ran.all());
    assert_eq!(
        recorded(&behind),
        Some(install_args("user", &exe)),
        "claude.cmd, first on PATH, got them: {}",
        ran.all()
    );
    assert!(recorded(&args).is_none(), "the claude.exe later on PATH was not run");

    let both = dir.join("both");
    let by_exe = fake::args_recording(&both.join("claude.exe"));
    std::fs::write(both.join("claude.cmd"), "@exit /b 9\r\n").unwrap();
    let ran = mcp(haetty(&exe, &state, &path_of(&[&both])), &["uninstall"], "\n");
    assert_eq!(ran.code, Some(0), "claude.exe before claude.cmd in one folder, as cmd picks: {}", ran.all());
    assert!(recorded(&by_exe).is_some());

    let proxy = dir.join("proxy");
    let in_proxy = fake::args_recording(&proxy.join("claude.exe"));
    let mut c = haetty(&exe, &state, &path_of(&[&proxy, &claude_dir]));
    c.env("HAETTY_PROXY_DIR", &proxy);
    let ran = mcp(c, &["install"], "\n");
    assert_eq!(ran.code, Some(0), "{}", ran.all());
    assert!(recorded(&in_proxy).is_none() && recorded(&args).is_some(), "the proxy folder's claude is passed over");

    let nowhere = mcp(haetty(&exe, &state, &path_of(&[])), &["install", "--print"], "");
    assert!(nowhere.code == Some(1) && nowhere.all().contains("no claude on PATH"), "{}", nowhere.all());
    haetty_testkit::remove_dir_all(&dir);
}

#[test]
fn the_program_named_is_the_one_on_path_and_never_a_verbatim_path() {
    let dir = haetty_testkit::run_dir("mcp-install-path");
    let state = dir.join("state");
    let claude_dir = dir.join("cl");
    fake::args_recording(&claude_dir.join("claude.exe"));
    let root = dir.join("Programs").join("haetty");
    let version = root.join("0.6.1-test");
    let by_version = linked(&bin(), &version.join("haetty.exe"));
    let current = root.join("current");
    let made = Command::new(system().join(r"System32\cmd.exe"))
        .args(["/d", "/c", "mklink", "/J"])
        .arg(&current)
        .arg(&version)
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .unwrap();
    assert!(made.status.success(), "mklink /J: {}", String::from_utf8_lossy(&made.stderr));
    let on_path = current.join("haetty.exe");
    let path = path_of(&[&claude_dir, &current]);
    for start in [&by_version, &on_path] {
        let shown = mcp(haetty(start, &state, &path), &["install", "--print"], "");
        let named = format!("\"{}\" mcp", on_path.display());
        assert!(
            shown.code == Some(0) && shown.out.trim_end().ends_with(&named),
            "{}: {}",
            start.display(),
            shown.all()
        );
    }

    let plain = linked(&bin(), &dir.join("새 폴더 a").join("haetty.exe"));
    let verbatim = PathBuf::from(format!(r"\\?\{}", plain.display()));
    let off_path = path_of(&[&claude_dir]);
    let shown = mcp(haetty(&verbatim, &state, &off_path), &["install", "--print"], "");
    println!("started as {}: {}", verbatim.display(), shown.out.trim_end());
    assert_eq!(shown.code, Some(0), "{}", shown.all());
    assert!(!shown.out.contains(r"\\?\"), "a verbatim path in the line: {}", shown.out);
    assert!(shown.out.trim_end().ends_with(&format!("\"{}\" mcp", plain.display())), "{}", shown.out);

    let ascii = linked(&bin(), &dir.join("plain").join("haetty.exe"));
    let script = dir.join("verbatim.ps1");
    fake::write_script(&script, "& $env:HAETTY_T_EXE mcp install --print\nexit $LASTEXITCODE\n");
    let mut c = haetty(&fake::powershell(), &state, &off_path);
    c.env("HAETTY_T_EXE", format!(r"\\?\{}", ascii.display()))
        .args(["-NoProfile", "-NonInteractive", "-ExecutionPolicy", "Bypass", "-File"])
        .arg(&script)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let mut child = c.spawn().unwrap();
    let code = ended(&mut child, Duration::from_secs(60));
    let (mut out, mut err) = (vec![], vec![]);
    child.stdout.take().unwrap().read_to_end(&mut out).unwrap();
    child.stderr.take().unwrap().read_to_end(&mut err).unwrap();
    let (by_shell, said) = (String::from_utf8_lossy(&out), String::from_utf8_lossy(&err));
    println!(
        "started by PowerShell's & as \\\\?\\{}: exit {code:?}: {}{}",
        ascii.display(),
        by_shell.trim_end(),
        said.trim_end()
    );
    assert!(!by_shell.contains(r"\\?\"), "a verbatim path in the line: {by_shell}");
    assert!(by_shell.trim_end().ends_with(&format!("\"{}\" mcp", ascii.display())), "{by_shell}{said}");

    let _ = Command::new(system().join(r"System32\cmd.exe"))
        .args(["/d", "/c", "rmdir"])
        .arg(&current)
        .creation_flags(CREATE_NO_WINDOW)
        .output();
    haetty_testkit::remove_dir_all(&dir);
}

/// In a tab `haetty` is the proxy folder's console program, which starts the windowed `haetty.exe` without the
/// terminal as its input: the question must still get the person's Enter.
#[test]
fn enter_in_a_tab_reaches_the_question() {
    let built = bin();
    let headless = built.with_file_name("haetty-headless.exe");
    if !headless.is_file() {
        println!("NOT RUN: {} is not built (cargo build -p haetty-headless)", headless.display());
        return;
    }
    let dir = haetty_testkit::run_dir("mcp-install-tab");
    let claude_dir = dir.join("cl");
    let args = fake::args_recording(&claude_dir.join("claude.exe"));
    let windowed = windowed_at(&dir.join("app").join("haetty.exe"));
    let proxy = dir.join("run").join("bin");
    let shim = linked(&headless, &proxy.join("haetty.exe"));
    std::fs::write(proxy.join("haetty.path"), windowed.display().to_string()).unwrap();

    let ask = |keys: Option<&str>| -> (Option<u32>, String) {
        let spec = haetty_core::CommandSpec::new(&shim)
            .args(["mcp", "install"])
            .cwd(&dir)
            .env("HAETTY_INSTANCE", "dev")
            .env("HAETTY_STATE_DIR", dir.join("state"))
            .env("PATH", path_of(&[&proxy, &claude_dir]))
            .env("HAETTY_PROXY_DIR", &proxy);
        let mut cfg = haetty_core::SessionConfig::new(spec);
        cfg.pty.conpty_dir = Some(dir.join("conpty"));
        let s = haetty_core::Session::spawn(cfg).expect("a terminal for the tab");
        let screen = || s.handle.snapshot().map(|snap| snap.text()).unwrap_or_default();
        let end = Instant::now() + Duration::from_secs(60);
        let mut sent = false;
        loop {
            if let Ok(haetty_core::SessionEvent::Exited(st)) = s.events.recv_timeout(Duration::from_millis(50)) {
                return (st.code, screen());
            }
            if !sent && screen().contains("Enter runs it") {
                sent = true;
                match keys {
                    Some(k) => s.handle.write(k.as_bytes().to_vec()),
                    None => std::thread::sleep(Duration::from_secs(3)),
                }
                if keys.is_none() {
                    let waiting = s.events.try_iter().all(|e| !matches!(e, haetty_core::SessionEvent::Exited(_)));
                    let text = screen();
                    assert!(waiting && !text.contains("cancelled"), "the question waits for a key:\n{text}");
                    s.handle.write(b"n\r".to_vec());
                }
            }
            assert!(Instant::now() < end, "haetty mcp install did not end in its terminal:\n{}", screen());
        }
    };

    let (code, screen) = ask(None);
    assert!(screen.contains("cancelled") && code == Some(1), "anything but Enter cancels (exit {code:?}):\n{screen}");
    assert!(recorded(&args).is_none(), "nothing ran");
    let (code, screen) = ask(Some("\r"));
    assert_eq!(recorded(&args), Some(install_args("user", &windowed)), "Enter ran it (exit {code:?}):\n{screen}");
    assert_eq!(code, Some(0), "{screen}");
    haetty_testkit::remove_dir_all(&dir);
}
