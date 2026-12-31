use std::path::{Path, PathBuf};

use crate::json::Json;
use crate::settings;

pub const DIR_ENV: &str = "HAETTY_PROXY_DIR";
pub const SETTINGS_ENV: &str = "HAETTY_CLAUDE_SETTINGS";
pub const PROXIED_ENV: &str = "HAETTY_PROXIED";
pub const SUBCOMMAND: &str = "claude-proxy";
pub const WINDOWS_CONSOLE_EXE: &str = "haetty-headless.exe";
pub const WINDOWS_TARGET_FILE: &str = "haetty.path";

pub const CONSOLE_INPUT_ENV: &str = "HAETTY_CONSOLE_INPUT";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Role {
    Claude,
    Haetty,
}

impl Role {
    pub fn of(argv0: &std::ffi::OsStr) -> Option<Role> {
        let stem = Path::new(argv0).file_stem()?.to_str()?.to_ascii_lowercase();
        match stem.as_str() {
            "claude" => Some(Role::Claude),
            "haetty" => Some(Role::Haetty),
            _ => None,
        }
    }
}

pub const NOT_CONVERSATION: &[&str] = &[
    "accept-program",
    "agents",
    "attach",
    "auth",
    "auto-mode",
    "bridge",
    "daemon",
    "doctor",
    "gateway",
    "import",
    "install",
    "logs",
    "mcp",
    "plugin",
    "plugins",
    "project",
    "purge",
    "rc",
    "remote",
    "remote-control",
    "respawn",
    "rm",
    "sandbox",
    "setup-token",
    "stop",
    "kill",
    "ultrareview",
    "update",
    "upgrade",
];

const PASS_FLAGS: &[&str] = &["-p", "--print", "--bg", "--background", "-v", "--version", "-h", "--help"];

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Pass {
    Off,
    Recursion,
    NotTerminal,
    NonInteractive(String),
    Subcommand(String),
}

pub fn decide(args: &[String], have_settings: bool, proxied: bool, stdout_tty: bool) -> Result<(), Pass> {
    if !have_settings {
        return Err(Pass::Off);
    }
    if proxied {
        return Err(Pass::Recursion);
    }
    if !stdout_tty {
        return Err(Pass::NotTerminal);
    }
    for a in args {
        if a == "--" {
            break;
        }
        if PASS_FLAGS.contains(&a.as_str()) || a.starts_with("--print=") {
            return Err(Pass::NonInteractive(a.clone()));
        }
    }
    if let Some(first) = subcommand(args) {
        return Err(Pass::Subcommand(first.to_string()));
    }
    Ok(())
}

pub fn subcommand(args: &[String]) -> Option<&str> {
    args.first().map(String::as_str).filter(|a| NOT_CONVERSATION.contains(a))
}

pub fn path_without(path: &std::ffi::OsStr, dir: &Path) -> std::ffi::OsString {
    let dir = canon(dir);
    let kept: Vec<PathBuf> = std::env::split_paths(path).filter(|p| canon(p) != dir).collect();
    std::env::join_paths(kept).unwrap_or_default()
}

fn canon(p: &Path) -> PathBuf {
    std::fs::canonicalize(p).unwrap_or_else(|_| p.to_path_buf())
}

fn names() -> Vec<String> {
    if cfg!(windows) {
        let ext = std::env::var("PATHEXT").unwrap_or_else(|_| ".COM;.EXE;.BAT;.CMD".into());
        ext.split(';').filter(|e| !e.is_empty()).map(|e| format!("claude{}", e.to_ascii_lowercase())).collect()
    } else {
        vec!["claude".into()]
    }
}

pub fn find_real(path: &std::ffi::OsStr, own_exe: &Path) -> Option<PathBuf> {
    let own = canon(own_exe);
    for d in std::env::split_paths(path) {
        for n in names() {
            let c = d.join(&n);
            if c.is_file() && canon(&c) != own && executable(&c) {
                return Some(c);
            }
        }
    }
    None
}

#[cfg(unix)]
fn executable(p: &Path) -> bool {
    use std::os::unix::fs::PermissionsExt;
    std::fs::metadata(p).is_ok_and(|m| m.permissions().mode() & 0o111 != 0)
}

#[cfg(not(unix))]
fn executable(_: &Path) -> bool {
    true
}

pub fn with_settings(args: &[String], base: &Path, cwd: Option<&Path>, pid: u32) -> Result<Vec<String>, String> {
    let (rest, user) = settings::split_user_settings(args);
    let file = match user {
        None => base.to_path_buf(),
        Some(v) => {
            let ours = std::fs::read_to_string(base).map_err(|e| format!("{}: {e}", base.display()))?;
            let ours = Json::parse(&ours).map_err(|e| format!("{}: {e}", base.display()))?;
            let user = settings::load_user(&v, cwd)?;
            let (merged, warnings) = settings::merge(ours, Some(user));
            for w in warnings {
                eprintln!("haetty: {w}");
            }
            let stem = base.file_stem().and_then(|s| s.to_str()).unwrap_or("settings");
            let p = base.with_file_name(format!("{stem}-p{pid}.json"));
            write_private(&p, merged.to_string().as_bytes()).map_err(|e| format!("{}: {e}", p.display()))?;
            p
        }
    };
    Ok(settings::ours_first(&file, rest))
}

fn write_private(p: &Path, bytes: &[u8]) -> std::io::Result<()> {
    #[cfg(windows)]
    let own = haetty_proto::transport::owner_only;
    #[cfg(not(windows))]
    let own = |_: &Path| Ok(());
    if let Some(warning) = write_owned(p, bytes, own)? {
        eprintln!("haetty: {warning}");
    }
    Ok(())
}

fn write_owned(
    p: &Path,
    bytes: &[u8],
    own: impl FnOnce(&Path) -> std::io::Result<()>,
) -> std::io::Result<Option<String>> {
    use std::io::Write as _;
    let mut o = std::fs::OpenOptions::new();
    o.write(true).create(true).truncate(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        o.mode(0o600);
    }
    o.open(p)?.write_all(bytes)?;
    Ok(own(p).err().map(|e| format!("{}: not made private to this user: {e}", p.display())))
}

pub fn main(args: Vec<String>) -> ! {
    use std::io::IsTerminal as _;
    let path = std::env::var_os("PATH").unwrap_or_default();
    let dir = std::env::var_os(DIR_ENV).map(PathBuf::from);
    let path = match &dir {
        Some(d) => path_without(&path, d),
        None => path,
    };
    let own = std::env::current_exe().unwrap_or_default();
    let Some(real) = find_real(&path, &own) else {
        eprintln!("haetty: claude: command not found");
        std::process::exit(127);
    };
    let settings_file = std::env::var_os(SETTINGS_ENV).map(PathBuf::from).filter(|p| p.is_file());
    let proxied = std::env::var_os(PROXIED_ENV).is_some();
    let mut ide_port = None;
    let args = match (&settings_file, decide(&args, settings_file.is_some(), proxied, std::io::stdout().is_terminal()))
    {
        (Some(base), Ok(())) => {
            let cwd = std::env::current_dir().ok();
            match with_settings(&args, base, cwd.as_deref(), std::process::id()) {
                Ok(a) => {
                    report_args(&args);
                    ide_port = std::env::var(crate::ide::PORT_ENV).ok().filter(|p| p.parse::<u16>().is_ok());
                    a
                }
                Err(e) => {
                    eprintln!("haetty: {e}; claude starts without haetty's integration");
                    args
                }
            }
        }
        _ => args,
    };
    let mut cmd = std::process::Command::new(&real);
    cmd.args(&args).env("PATH", &path).env(PROXIED_ENV, "1");
    if let Some(p) = ide_port {
        cmd.env(crate::ide::SSE_PORT_ENV, p);
    }
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt as _;
        let e = cmd.exec();
        eprintln!("haetty: {}: {e}", real.display());
        std::process::exit(126);
    }
    #[cfg(windows)]
    outlive_ctrl_c();
    #[cfg(not(unix))]
    match cmd.status() {
        Ok(s) => std::process::exit(s.code().unwrap_or(1)),
        Err(e) => {
            eprintln!("haetty: {}: {e}", real.display());
            std::process::exit(126);
        }
    }
}

#[cfg(windows)]
fn outlive_ctrl_c() {
    #[link(name = "kernel32")]
    extern "system" {
        fn SetConsoleCtrlHandler(handler: Option<unsafe extern "system" fn(u32) -> i32>, add: i32) -> i32;
    }
    unsafe extern "system" fn handled(event: u32) -> i32 {
        i32::from(event <= 1)
    }
    // SAFETY: registers a handler that touches nothing and only answers whether the event was handled.
    unsafe {
        SetConsoleCtrlHandler(Some(handled), 1);
    }
}

pub const REPORT_LIMIT: std::time::Duration = std::time::Duration::from_secs(1);

fn report_args(args: &[String]) {
    use haetty_proto::{paths::Endpoint, product};
    let Some(session) = product::env("SESSION_ID").filter(|s| !s.is_empty()) else { return };
    let Ok(ep) = Endpoint::default_for_user() else { return };
    report_within(ep, session, crate::launch::kept(args), REPORT_LIMIT);
}

fn report_within(
    ep: haetty_proto::paths::Endpoint,
    session: String,
    args: Vec<String>,
    limit: std::time::Duration,
) -> bool {
    let (done, waits) = std::sync::mpsc::channel();
    let started = std::thread::Builder::new().name("haetty-proxy-report".into()).spawn(move || {
        report_to(ep, session, args);
        let _ = done.send(());
    });
    started.is_ok() && waits.recv_timeout(limit).is_ok()
}

fn report_to(ep: haetty_proto::paths::Endpoint, session: String, args: Vec<String>) {
    use haetty_proto::wire::{ClientMsg, Secret};
    use haetty_proto::{Client, Role};
    let dial = std::time::Duration::from_millis(50);
    let Ok(c) = Client::connect_with(&ep, Role::Report, "claude-proxy", dial) else { return };
    if c.send(&ClientMsg::ClaudeArgs { session, args: Secret(args) }).is_ok() {
        let _ = c.sync(std::time::Duration::from_millis(500));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn v(a: &[&str]) -> Vec<String> {
        a.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn decides_when_to_inject() {
        assert_eq!(decide(&v(&[]), true, false, true), Ok(()));
        assert_eq!(decide(&v(&["--model", "haiku", "fix the tests"]), true, false, true), Ok(()));
        assert_eq!(decide(&v(&["--resume", "abc"]), true, false, true), Ok(()));
        assert_eq!(decide(&v(&[]), false, false, true), Err(Pass::Off));
        assert_eq!(decide(&v(&[]), true, true, true), Err(Pass::Recursion));
        assert_eq!(decide(&v(&[]), true, false, false), Err(Pass::NotTerminal));
        assert_eq!(decide(&v(&["-p", "hi"]), true, false, true), Err(Pass::NonInteractive("-p".into())));
        assert_eq!(decide(&v(&["x", "--print"]), true, false, true), Err(Pass::NonInteractive("--print".into())));
        assert_eq!(decide(&v(&["--bg"]), true, false, true), Err(Pass::NonInteractive("--bg".into())));
        assert_eq!(decide(&v(&["mcp", "list"]), true, false, true), Err(Pass::Subcommand("mcp".into())));
        assert_eq!(decide(&v(&["update"]), true, false, true), Err(Pass::Subcommand("update".into())));
        assert_eq!(decide(&v(&["--model", "x", "update the docs"]), true, false, true), Ok(()));
        assert_eq!(decide(&v(&["--", "-p"]), true, false, true), Ok(()));
    }

    #[test]
    fn remote_control_and_its_aliases_get_no_settings_but_the_flag_does() {
        for verb in ["remote-control", "rc", "remote", "bridge"] {
            assert_eq!(decide(&v(&[verb]), true, false, true), Err(Pass::Subcommand(verb.into())), "{verb}");
            assert_eq!(
                decide(&v(&[verb, "--name", "kdh02"]), true, false, true),
                Err(Pass::Subcommand(verb.into())),
                "{verb}"
            );
        }
        for verb in ["accept-program", "daemon", "sandbox", "project"] {
            assert_eq!(decide(&v(&[verb, "status"]), true, false, true), Err(Pass::Subcommand(verb.into())), "{verb}");
        }
        assert_eq!(decide(&v(&["--remote-control"]), true, false, true), Ok(()));
        assert_eq!(decide(&v(&["--remote-control", "kdh02"]), true, false, true), Ok(()));
        assert_eq!(decide(&v(&["--remote-control-session-name-prefix", "kramers"]), true, false, true), Ok(()));
        assert_eq!(decide(&v(&["fix the remote-control tab"]), true, false, true), Ok(()));
        assert_eq!(subcommand(&v(&["remote-control", "--name", "x"])), Some("remote-control"));
        assert_eq!(subcommand(&v(&["--remote-control", "x"])), None);
        assert_eq!(subcommand(&v(&[])), None);
    }

    #[test]
    fn every_subcommand_in_the_list_is_unique() {
        let mut seen = std::collections::BTreeSet::new();
        for w in NOT_CONVERSATION {
            assert!(seen.insert(*w), "{w} twice");
            assert!(!w.starts_with('-') && !w.contains(' '), "{w}");
        }
    }

    #[test]
    fn the_injected_settings_come_before_a_prompt_given_as_an_argument() {
        let dir = haetty_testkit::run_dir("proxy-prompt-arg");
        let base = dir.join("settings-s1.json");
        std::fs::write(&base, r#"{"hooks":{}}"#).unwrap();
        let ours = base.to_string_lossy().into_owned();
        for (given, want) in [
            (v(&["fix the tests"]), v(&["--settings", &ours, "fix the tests"])),
            (v(&["--model", "haiku", "fix it"]), v(&["--settings", &ours, "--model", "haiku", "fix it"])),
            (v(&["fix it", "--", "--settings", "x"]), v(&["--settings", &ours, "fix it", "--", "--settings", "x"])),
            (v(&["--", "-p"]), v(&["--settings", &ours, "--", "-p"])),
            (v(&[]), v(&["--settings", &ours])),
        ] {
            assert_eq!(with_settings(&given, &base, Some(&dir), 7).unwrap(), want, "{given:?}");
        }
        let user = dir.join("user.json");
        std::fs::write(&user, r#"{"model":"haiku"}"#).unwrap();
        let merged = dir.join("settings-s1-p7.json").to_string_lossy().into_owned();
        let given = v(&["--settings", &user.to_string_lossy(), "fix it"]);
        assert_eq!(with_settings(&given, &base, Some(&dir), 7).unwrap(), v(&["--settings", &merged, "fix it"]));
        haetty_testkit::remove_dir_all(&dir);
    }

    #[test]
    fn the_merged_settings_file_is_written_whole_also_where_it_cannot_be_made_private() {
        let dir = haetty_testkit::run_dir("proxy-private-refused");
        let p = dir.join("settings-s1-p7.json");
        let text = br#"{"hooks":{},"statusLine":{"type":"command","command":"x"}}"#;
        let refused = |_: &Path| Err(std::io::Error::other("this volume keeps no access lists"));
        let warning = write_owned(&p, text, refused).unwrap().expect("a warning");
        assert!(
            warning.contains("not made private to this user") && warning.contains("keeps no access lists"),
            "{warning}"
        );
        assert!(warning.contains(&p.display().to_string()), "the warning names the file: {warning}");
        assert_eq!(std::fs::read(&p).unwrap(), text, "the file is there, whole");
        assert_eq!(write_owned(&p, b"{}", |_| Ok(())).unwrap(), None, "no warning when it worked");
        assert_eq!(std::fs::read(&p).unwrap(), b"{}", "a second run writes it again");
        haetty_testkit::remove_dir_all(&dir);
    }

    #[cfg(windows)]
    fn access_entries(p: &Path) -> Vec<String> {
        let out = std::process::Command::new("icacls").arg(p).output().unwrap();
        let text = String::from_utf8_lossy(&out.stdout).into_owned();
        text.lines().filter(|l| l.contains(":(")).map(|l| l.trim().to_string()).collect()
    }

    #[cfg(windows)]
    #[test]
    fn the_merged_settings_file_is_the_users_alone_and_keeps_its_text_and_place() {
        let dir = haetty_testkit::run_dir("proxy-private");
        let base = dir.join("settings-s1.json");
        std::fs::write(&base, r#"{"hooks":{},"statusLine":{"type":"command","command":"ours"}}"#).unwrap();
        let user = dir.join("user.json");
        std::fs::write(&user, r#"{"model":"haiku"}"#).unwrap();
        let from_the_folder = access_entries(&base);
        let args = v(&["--settings", &user.to_string_lossy(), "hello"]);
        let out = with_settings(&args, &base, Some(&dir), 7).unwrap();
        let merged = dir.join("settings-s1-p7.json");
        assert_eq!(out, v(&["--settings", &merged.to_string_lossy(), "hello"]), "the same file beside the session's");
        let text = std::fs::read_to_string(&merged).unwrap();
        assert!(text.contains(r#""model":"haiku""#) && text.contains("ours"), "the merged text: {text}");
        let entries = access_entries(&merged);
        assert_eq!(entries.len(), 1, "one entry, the user's (a plain file there has {from_the_folder:?}): {entries:?}");
        assert!(
            entries[0].ends_with(":(F)") && !entries[0].contains("(I)"),
            "full access, nothing inherited: {entries:?}"
        );
        println!(
            "a plain file in {}: {} entries; the merged settings file: {entries:?}",
            dir.display(),
            from_the_folder.len()
        );
        haetty_testkit::remove_dir_all(&dir);
    }

    #[test]
    fn path_loses_only_the_proxy_folder() {
        let p = std::env::join_paths(["/a", "/proxy/bin", "/b", "/proxy/bin"]).unwrap();
        let out = path_without(&p, Path::new("/proxy/bin"));
        assert_eq!(std::env::split_paths(&out).collect::<Vec<_>>(), [PathBuf::from("/a"), PathBuf::from("/b")]);
    }

    mod report {
        use super::super::*;
        use haetty_proto::paths::Endpoint;
        use haetty_proto::transport::{Listener, Stream};
        use haetty_proto::wire::{read_msg, write_msg, ClientMsg, DaemonMsg, Role, VERSION};
        use std::sync::mpsc::{channel, Receiver, Sender};
        use std::time::{Duration, Instant};

        const SOON: Duration = Duration::from_secs(30);
        const BEFORE: Duration = Duration::from_secs(3);

        fn endpoint(name: &str) -> Endpoint {
            #[cfg(windows)]
            return Endpoint(format!(r"\\.\pipe\haetty-test-proxy-{name}-{}", std::process::id()).into());
            #[cfg(unix)]
            return Endpoint(
                std::env::var_os("HAETTY_TEST_TMP")
                    .map(std::path::PathBuf::from)
                    .unwrap_or_else(std::env::temp_dir)
                    .join(format!("px-{name}-{}", std::process::id()))
                    .join("s"),
            );
        }

        fn tidy(ep: &Endpoint) {
            #[cfg(unix)]
            if let Some(dir) = ep.0.parent() {
                let _ = std::fs::remove_dir_all(dir);
            }
            #[cfg(windows)]
            let _ = ep;
        }

        fn answers(mut s: Stream, saw: &Sender<ClientMsg>) {
            if write_msg(&mut s, &DaemonMsg::Welcome { version: VERSION, daemon_pid: 1 }).is_err() {
                return;
            }
            while let Ok(m) = read_msg::<ClientMsg>(&mut s) {
                let synced = matches!(m, ClientMsg::Sync);
                let _ = saw.send(m);
                if synced && write_msg(&mut s, &DaemonMsg::Synced).is_err() {
                    return;
                }
            }
        }

        fn daemon(name: &str, silent: bool) -> (Endpoint, Receiver<ClientMsg>, Sender<()>) {
            let ep = endpoint(name);
            let listener = Listener::bind(&ep).unwrap();
            let (saw, seen) = channel::<ClientMsg>();
            let (go, held) = channel::<()>();
            std::thread::spawn(move || {
                let mut s = listener.accept().unwrap();
                let Ok(hello) = read_msg::<ClientMsg>(&mut s) else { return };
                let _ = saw.send(hello);
                if silent && held.recv().is_err() {
                    return;
                }
                answers(s, &saw);
            });
            (ep, seen, go)
        }

        fn args() -> Vec<String> {
            vec!["--model".to_string(), "opus".to_string()]
        }

        fn is_hello(m: &Result<ClientMsg, std::sync::mpsc::RecvTimeoutError>) -> bool {
            matches!(m, Ok(ClientMsg::Hello { role: Role::Report, name, .. }) if name == "claude-proxy")
        }

        fn is_report(m: &Result<ClientMsg, std::sync::mpsc::RecvTimeoutError>) -> bool {
            matches!(m, Ok(ClientMsg::ClaudeArgs { session, args: a }) if session == "s1" && a.0 == args())
        }

        #[test]
        fn the_report_alone_does_not_return_while_the_daemon_is_silent() {
            let (ep, seen, go) = daemon("alone", true);
            let (done, waits) = channel();
            let at = ep.clone();
            std::thread::spawn(move || {
                report_to(at, "s1".to_string(), args());
                let _ = done.send(());
            });
            let hello = seen.recv_timeout(SOON);
            let early = waits.recv_timeout(BEFORE);
            drop(go);
            let end = waits.recv_timeout(SOON);
            tidy(&ep);
            assert!(is_hello(&hello), "{hello:?}");
            assert!(early.is_err(), "the report returned by itself");
            assert!(end.is_ok(), "the report did not return when the daemon dropped the connection");
        }

        #[test]
        fn the_proxy_goes_on_after_its_limit_while_the_daemon_is_silent_and_the_report_still_goes_out_later() {
            let (ep, seen, go) = daemon("silent", true);
            let start = Instant::now();
            let finished = report_within(ep.clone(), "s1".to_string(), args(), REPORT_LIMIT);
            let took = start.elapsed();
            let hello = seen.recv_timeout(SOON);
            let quiet = seen.recv_timeout(Duration::from_millis(200));
            go.send(()).unwrap();
            let late = seen.recv_timeout(SOON);
            tidy(&ep);
            assert!(!finished);
            assert!(took >= REPORT_LIMIT && took < Duration::from_secs(10), "{took:?}");
            assert_eq!(REPORT_LIMIT, Duration::from_secs(1));
            assert!(is_hello(&hello), "{hello:?}");
            assert!(quiet.is_err(), "{quiet:?}");
            assert!(is_report(&late), "{late:?}");
        }

        #[test]
        fn a_daemon_that_answers_gets_the_report_as_before_and_the_proxy_does_not_wait_for_the_limit() {
            let (ep, seen, _go) = daemon("alive", false);
            let start = Instant::now();
            let finished = report_within(ep.clone(), "s1".to_string(), args(), SOON);
            let took = start.elapsed();
            let got = [seen.recv_timeout(SOON), seen.recv_timeout(SOON), seen.recv_timeout(SOON)];
            tidy(&ep);
            assert!(finished);
            assert!(took < Duration::from_secs(10), "{took:?}");
            assert!(is_hello(&got[0]), "{:?}", got[0]);
            assert!(is_report(&got[1]), "{:?}", got[1]);
            assert!(matches!(got[2], Ok(ClientMsg::Sync)), "{:?}", got[2]);
        }

        #[test]
        fn with_no_daemon_the_proxy_goes_on_at_once() {
            let ep = endpoint("nobody");
            let start = Instant::now();
            let finished = report_within(ep.clone(), "s1".to_string(), args(), SOON);
            let took = start.elapsed();
            tidy(&ep);
            assert!(finished);
            assert!(took < Duration::from_secs(10), "{took:?}");
        }

        #[test]
        fn the_limit_is_around_the_one_report_and_claude_starts_whatever_it_returns() {
            let whole = include_str!("proxy.rs");
            let code = &whole[..whole.find("#[cfg(test)]").unwrap()];
            let from = |name: &str| {
                let at = code.find(name).unwrap_or_else(|| panic!("{name}"));
                let rest = &code[at..];
                &rest[..rest.find("\n}\n").unwrap()]
            };
            let main = from("pub fn main(args: Vec<String>) -> ! {");
            let call = main.find("report_args(&args);").unwrap();
            assert_eq!(code.matches("report_args(").count(), 2);
            assert!(main[call..].contains("let mut cmd = std::process::Command::new(&real);"));
            let report = from("fn report_args(args: &[String]) {");
            assert_eq!(code.matches("report_within(").count(), 2);
            assert!(
                report.ends_with("report_within(ep, session, crate::launch::kept(args), REPORT_LIMIT);"),
                "{report}"
            );
            let within = from("fn report_within(");
            assert_eq!(code.matches("report_to(").count(), 2);
            assert!(within.contains("report_to(ep, session, args);"));
            assert!(within.ends_with("started.is_ok() && waits.recv_timeout(limit).is_ok()"), "{within}");
            for body in [report, within, from("fn report_to(")] {
                assert!(!body.contains("exit("), "{body}");
                assert!(!body.contains("panic"), "{body}");
            }
        }
    }
}
