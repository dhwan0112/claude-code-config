use std::path::{Path, PathBuf};

use crate::json::Json;
use crate::settings;

pub const SETTINGS_ENV: &str = "HAETTY_AGY_SETTINGS";
pub const PROXIED_ENV: &str = "HAETTY_AGY_PROXIED";
pub const SUBCOMMAND: &str = "agy-proxy";

pub const NOT_CONVERSATION: &[&str] = &[
    "acp",
    "agent",
    "agents",
    "agentview",
    "changelog",
    "conversations",
    "help",
    "install",
    "login",
    "logout",
    "mcp",
    "mic-serve",
    "models",
    "plugin",
    "plugins",
    "remote-control",
    "server",
    "update",
    "usage",
];

const PASS_FLAGS: &[&str] = &["-p", "--print", "--prompt", "--hub", "-v", "--version", "-h", "--help"];

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Pass {
    Off,
    Recursion,
    NotTerminal,
    NonInteractive(String),
    Subcommand(String),
}

pub fn is_proxy_argv0(argv0: &std::ffi::OsStr) -> bool {
    Path::new(argv0).file_stem().and_then(|s| s.to_str()).is_some_and(|s| s.eq_ignore_ascii_case("agy"))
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
        if PASS_FLAGS.contains(&a.as_str()) || a.starts_with("--print=") || a.starts_with("--prompt=") {
            return Err(Pass::NonInteractive(a.clone()));
        }
    }
    if let Some(first) = args.first().filter(|a| NOT_CONVERSATION.contains(&a.as_str())) {
        return Err(Pass::Subcommand(first.clone()));
    }
    Ok(())
}

fn canon(p: &Path) -> PathBuf {
    std::fs::canonicalize(p).unwrap_or_else(|_| p.to_path_buf())
}

fn names() -> Vec<String> {
    if cfg!(windows) {
        let ext = std::env::var("PATHEXT").unwrap_or_else(|_| ".COM;.EXE;.BAT;.CMD".into());
        ext.split(';').filter(|e| !e.is_empty()).map(|e| format!("agy{}", e.to_ascii_lowercase())).collect()
    } else {
        vec!["agy".into()]
    }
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
            let stem = base.file_stem().and_then(|s| s.to_str()).unwrap_or("agy-settings");
            let p = base.with_file_name(format!("{stem}-p{pid}.json"));
            write_private(&p, merged.to_string().as_bytes()).map_err(|e| format!("{}: {e}", p.display()))?;
            p
        }
    };
    Ok(settings::ours_first(&file, rest))
}

fn write_private(p: &Path, bytes: &[u8]) -> std::io::Result<()> {
    use std::io::Write as _;
    let mut o = std::fs::OpenOptions::new();
    o.write(true).create(true).truncate(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        o.mode(0o600);
    }
    o.open(p)?.write_all(bytes)?;
    #[cfg(windows)]
    if let Err(e) = haetty_proto::transport::owner_only(p) {
        eprintln!("haetty: {}: not made private to this user: {e}", p.display());
    }
    Ok(())
}

pub fn main(args: Vec<String>) -> ! {
    use std::io::IsTerminal as _;
    let path = std::env::var_os("PATH").unwrap_or_default();
    let dir = std::env::var_os(haetty_cc::proxy::DIR_ENV).map(PathBuf::from);
    let path = match &dir {
        Some(d) => haetty_cc::proxy::path_without(&path, d),
        None => path,
    };
    let own = std::env::current_exe().unwrap_or_default();
    let Some(real) = find_real(&path, &own) else {
        eprintln!("haetty: agy: command not found");
        std::process::exit(127);
    };
    let settings_file = std::env::var_os(SETTINGS_ENV).map(PathBuf::from).filter(|p| p.is_file());
    let proxied = std::env::var_os(PROXIED_ENV).is_some();
    let args = match (&settings_file, decide(&args, settings_file.is_some(), proxied, std::io::stdout().is_terminal()))
    {
        (Some(base), Ok(())) => {
            let cwd = std::env::current_dir().ok();
            match with_settings(&args, base, cwd.as_deref(), std::process::id()) {
                Ok(a) => {
                    report_args(&args);
                    a
                }
                Err(e) => {
                    eprintln!("haetty: {e}; agy starts without haetty's integration");
                    args
                }
            }
        }
        _ => args,
    };
    let mut cmd = std::process::Command::new(&real);
    cmd.args(&args).env("PATH", &path).env(PROXIED_ENV, "1");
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

fn report_args(args: &[String]) {
    use haetty_proto::wire::{ClientMsg, Secret};
    use haetty_proto::{paths::Endpoint, product, Client, Role};
    let Some(session) = product::env("SESSION_ID").filter(|s| !s.is_empty()) else { return };
    let Ok(ep) = Endpoint::default_for_user() else { return };
    let dial = std::time::Duration::from_millis(50);
    let Ok(c) = Client::connect_with(&ep, Role::Report, "agy-proxy", dial) else { return };
    if c.send(&ClientMsg::ClaudeArgs { session, args: Secret(crate::launch::kept(args)) }).is_ok() {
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
    fn decides_when_to_inject_for_agy() {
        assert_eq!(decide(&v(&[]), true, false, true), Ok(()));
        assert_eq!(decide(&v(&["--model", "carbon", "--effort", "high"]), true, false, true), Ok(()));
        assert_eq!(decide(&v(&["--resume", "abc"]), true, false, true), Ok(()));
        assert_eq!(decide(&v(&[]), false, false, true), Err(Pass::Off));
        assert_eq!(decide(&v(&[]), true, true, true), Err(Pass::Recursion));
        assert_eq!(decide(&v(&[]), true, false, false), Err(Pass::NotTerminal));
        assert_eq!(decide(&v(&["-p", "hi"]), true, false, true), Err(Pass::NonInteractive("-p".into())));
        assert_eq!(decide(&v(&["--hub"]), true, false, true), Err(Pass::NonInteractive("--hub".into())));
        assert_eq!(decide(&v(&["plugin", "list"]), true, false, true), Err(Pass::Subcommand("plugin".into())));
        assert_eq!(decide(&v(&["mcp", "list"]), true, false, true), Err(Pass::Subcommand("mcp".into())));
        assert_eq!(decide(&v(&["--", "-p"]), true, false, true), Ok(()));
    }
}
