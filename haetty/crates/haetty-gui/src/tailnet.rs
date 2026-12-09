//! Tailscale on the Hosts screen (stage T1, design/14 §14.11, decision 14): what the local `tailscale` command says
//! (`status --json`: this machine's `BackendState`, the exit node in use and the devices that can be one) and the
//! changes it can make: `up`, `down`, `set --exit-node=…`, each shown on the screen's last row and run only by Enter,
//! in a new tab, where a `sudo` password or a UAC prompt is the person's to answer. `ping` is a read and runs off the
//! UI thread. Nothing of the admin console or the API: no approval, ACL, key expiry, tag, lock or login key.

use std::ffi::OsString;
use std::path::PathBuf;
use std::process::Command;
use std::time::Duration;

use haetty_cc::json::Json;

const PING_FOR: Duration = Duration::from_secs(12);

/// This machine's Tailscale as `status --json` gave it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Tailnet {
    /// `BackendState` (`NeedsLogin`, `NeedsMachineAuth`, `Stopped`, `Starting`, `Running`); empty when the command
    /// could not reach the daemon.
    pub backend: String,
    /// The device in use as the exit node, by its name.
    pub exit_node: Option<String>,
    /// The devices that can be one (`ExitNodeOption`), by name.
    pub exit_options: Vec<String>,
}

/// A change the screen can run.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Change {
    Up,
    Down,
    /// `None`: no exit node.
    ExitNode(Option<String>),
}

impl Change {
    pub fn args(&self) -> Vec<String> {
        match self {
            Change::Up => vec!["up".into()],
            Change::Down => vec!["down".into()],
            Change::ExitNode(n) => vec!["set".into(), format!("--exit-node={}", n.as_deref().unwrap_or(""))],
        }
    }

    /// What the last row shows and the new tab is named: `tailscale up`, `sudo tailscale up`.
    pub fn line(&self, sudo: bool) -> String {
        let sudo = if sudo && !cfg!(windows) { "sudo " } else { "" };
        format!("{sudo}tailscale {}", self.args().join(" "))
    }
}

/// The `tailscale` command: on `PATH`; on Windows also `%ProgramFiles%\Tailscale\tailscale.exe`.
pub fn command() -> Option<PathBuf> {
    command_in(std::env::var_os("PATH"), std::env::var_os("ProgramFiles"))
}

/// [`command`] with the values of `PATH` and `ProgramFiles` given.
pub fn command_in(path: Option<OsString>, program_files: Option<OsString>) -> Option<PathBuf> {
    let name = if cfg!(windows) { "tailscale.exe" } else { "tailscale" };
    if let Some(path) = path {
        if let Some(p) =
            std::env::split_paths(&path).filter(|d| d.is_absolute()).map(|d| d.join(name)).find(|p| p.is_file())
        {
            return Some(p);
        }
    }
    if cfg!(windows) {
        let p = PathBuf::from(program_files?).join("Tailscale").join(name);
        return p.is_file().then_some(p);
    }
    None
}

fn device_name(p: &Json) -> String {
    let dns = p.get("DNSName").and_then(Json::str).unwrap_or_default();
    let first = dns.split('.').next().unwrap_or_default();
    if first.is_empty() {
        p.get("HostName").and_then(Json::str).unwrap_or_default().to_string()
    } else {
        first.to_string()
    }
}

/// The state part of `status --json`; `None` when it is not that JSON.
pub fn parse(text: &str) -> Option<Tailnet> {
    let j = Json::parse(text).ok()?;
    let backend = j.get("BackendState").and_then(Json::str)?.to_string();
    let mut t = Tailnet { backend, ..Tailnet::default() };
    if let Some(Json::Obj(peers)) = j.get("Peer") {
        for (_, p) in peers {
            let flag = |k: &str| p.get(k).and_then(Json::bool).unwrap_or(false);
            let name = device_name(p);
            if name.is_empty() {
                continue;
            }
            if flag("ExitNode") {
                t.exit_node = Some(name.clone());
            }
            if flag("ExitNodeOption") {
                t.exit_options.push(name);
            }
        }
    }
    t.exit_options.sort_by_key(|n| n.to_lowercase());
    Some(t)
}

/// The dim line at the top of the Hosts screen.
pub fn state_line(t: &Tailnet) -> String {
    if t.backend.is_empty() {
        return if cfg!(windows) {
            "tailscale: Tailscale service not running · start it in an elevated prompt: net start Tailscale".into()
        } else {
            "tailscale: tailscaled not running · start it: sudo systemctl start tailscaled".into()
        };
    }
    let exit = match &t.exit_node {
        Some(n) => format!(" · exit node {n}"),
        None if t.backend == "Running" => " · no exit node".into(),
        None => String::new(),
    };
    format!("tailscale: {}{exit}", t.backend)
}

/// What `u` arms: `down` while running, `up` otherwise; nothing while the daemon cannot be reached.
pub fn toggle(t: &Tailnet) -> Option<Change> {
    match t.backend.as_str() {
        "" => None,
        "Running" | "Starting" => Some(Change::Down),
        _ => Some(Change::Up),
    }
}

/// The change's output asks for more rights than the user has (`tailscale up` without root or `--operator`).
pub fn denied(text: &str) -> bool {
    let l = text.to_lowercase();
    l.contains("access denied") || l.contains("permission denied") || l.contains("must be root")
}

/// A change's tab ended with `code` after showing `text`: whether the next change is shown and run with `sudo`, and
/// what the log line about the end adds.
pub fn after_change(code: Option<u32>, text: &str) -> (bool, &'static str) {
    if cfg!(windows) {
        let note = if code == Some(0) {
            ""
        } else {
            "; not done: its tab says why (no sudo on Windows; haetty elevates nothing)"
        };
        return (false, note);
    }
    let sudo = code != Some(0) && denied(text);
    (sudo, if sudo { "; it needs root: the next change is shown with sudo" } else { "" })
}

/// `tailscale ping -c 1 HOST`'s answer as the row shows it: `ping: direct 3ms`, `ping: relayed (DERP sin) 45ms`.
pub fn ping_text(out: Option<&str>) -> String {
    let Some(line) = out.and_then(|o| o.lines().rev().find(|l| l.starts_with("pong from"))) else {
        return "ping: no answer".into();
    };
    let time = line.rsplit(" in ").next().unwrap_or_default().trim();
    match line.split(" via ").nth(1).map(|v| v.split(" in ").next().unwrap_or_default()) {
        Some(v) if v.starts_with("DERP(") => format!("ping: relayed (DERP {}) {time}", v[5..].trim_end_matches(')')),
        Some(_) => format!("ping: direct {time}"),
        None => format!("ping: {time}"),
    }
}

/// `tailscale ping -c 1 HOST` (blocking, at most 12 s).
pub fn ping(host: &str) -> String {
    let Some(cmd) = command() else { return "ping: tailscale not found".into() };
    let mut c = Command::new(cmd);
    c.args(["ping", "-c", "1", "--", host]);
    ping_text(crate::hosts::output_within(c, PING_FOR).as_deref())
}

#[cfg(test)]
mod tests {
    use super::*;

    const STATUS: &str = r#"{"BackendState":"Running","Self":{"HostName":"here","ExitNodeOption":false},
      "Peer":{
        "k1":{"HostName":"pauli","DNSName":"pauli.tail1.ts.net.","Online":true,"ExitNodeOption":true,"ExitNode":true},
        "k2":{"HostName":"Dirac","DNSName":"dirac.tail1.ts.net.","Online":true,"ExitNodeOption":true},
        "k3":{"HostName":"phone","DNSName":"","Online":false,"LastSeen":"2026-12-01T08:00:00Z"}}}"#;

    #[test]
    fn the_state_and_the_exit_nodes() {
        let t = parse(STATUS).unwrap();
        assert_eq!(t.backend, "Running");
        assert_eq!(t.exit_node.as_deref(), Some("pauli"));
        assert_eq!(t.exit_options, ["dirac", "pauli"]);
        assert_eq!(state_line(&t), "tailscale: Running · exit node pauli");
        assert_eq!(toggle(&t), Some(Change::Down));
        for (state, change) in [("NeedsLogin", Change::Up), ("NeedsMachineAuth", Change::Up), ("Stopped", Change::Up)] {
            let t = parse(&format!(r#"{{"BackendState":"{state}","Peer":null}}"#)).unwrap();
            assert_eq!(state_line(&t), format!("tailscale: {state}"));
            assert_eq!(toggle(&t), Some(change));
        }
        let down = Tailnet::default();
        assert!(state_line(&down).contains("not running"), "{}", state_line(&down));
        assert_eq!(toggle(&down), None, "nothing to arm while the daemon cannot be reached");
        assert_eq!(parse("failed to connect to local tailscaled"), None);
    }

    #[test]
    fn the_commands_are_only_the_local_ones() {
        assert_eq!(Change::Up.line(false), "tailscale up");
        assert_eq!(Change::Down.line(false), "tailscale down");
        assert_eq!(Change::ExitNode(Some("pauli".into())).line(false), "tailscale set --exit-node=pauli");
        assert_eq!(Change::ExitNode(None).line(false), "tailscale set --exit-node=");
        assert_eq!(Change::Up.line(true), if cfg!(windows) { "tailscale up" } else { "sudo tailscale up" });
        let src = include_str!("tailnet.rs");
        let code = &src[..src.find("#[cfg(test)]").unwrap()];
        for admin in ["\"lock", "\"cert", "\"serve", "\"funnel", "--advertise", "--auth-key", "\"login", "\"logout"] {
            assert!(!code.contains(admin), "{admin}");
        }
    }

    #[test]
    fn access_denied_and_ping() {
        assert!(denied("Access denied: prefs write access denied\n\nUse 'sudo tailscale up'"));
        assert!(!denied("Success."));
        assert_eq!(
            ping_text(Some("pong from pauli (100.64.0.2) via DERP(sin) in 45ms\n")),
            "ping: relayed (DERP sin) 45ms"
        );
        assert_eq!(ping_text(Some("pong from pauli (100.64.0.2) via 192.168.1.2:41641 in 3ms")), "ping: direct 3ms");
        assert_eq!(ping_text(None), "ping: no answer");
        assert_eq!(ping_text(Some("timeout waiting for ping reply")), "ping: no answer");
    }

    #[test]
    fn after_a_refused_change_windows_shows_no_sudo_and_elevates_nothing() {
        let linux_denied = "Access denied: prefs write access denied\n\nUse 'sudo tailscale up'.";
        let windows_refused = "Tailscale running in server mode (\"a\"); connection from \"b\" not allowed";
        assert_eq!(after_change(Some(0), "Success."), (false, ""));
        if cfg!(windows) {
            for (code, text) in [(Some(1), linux_denied), (Some(1), windows_refused), (None, "")] {
                let (sudo, note) = after_change(code, text);
                assert!(!sudo, "{text}");
                assert!(!note.contains("root") && !note.contains("with sudo"), "{note}");
                assert!(note.contains("its tab says why") && note.contains("elevates nothing"), "{note}");
            }
        } else {
            assert_eq!(
                after_change(Some(1), linux_denied),
                (true, "; it needs root: the next change is shown with sudo")
            );
            assert_eq!(after_change(Some(1), windows_refused), (false, ""));
        }
    }

    fn lookup_dirs(name: &str) -> (PathBuf, PathBuf, PathBuf, PathBuf) {
        let d = haetty_testkit::run_dir(name);
        let exe = if cfg!(windows) { "tailscale.exe" } else { "tailscale" };
        let (on_path, empty, pf) = (d.join("on-path"), d.join("empty"), d.join("pf"));
        for dir in [&on_path, &empty, &pf.join("Tailscale")] {
            std::fs::create_dir_all(dir).unwrap();
        }
        std::fs::write(on_path.join(exe), b"").unwrap();
        std::fs::write(pf.join("Tailscale").join(exe), b"").unwrap();
        (d, on_path, empty, pf)
    }

    fn joined(dirs: &[&std::path::Path]) -> Option<OsString> {
        Some(std::env::join_paths(dirs).unwrap())
    }

    #[test]
    fn the_command_is_found_on_path_then_in_program_files() {
        let (d, on_path, empty, pf) = lookup_dirs("tailnet-lookup");
        let exe = if cfg!(windows) { "tailscale.exe" } else { "tailscale" };
        let pf_os = Some(pf.clone().into_os_string());
        assert_eq!(command_in(joined(&[&empty, &on_path]), pf_os.clone()), Some(on_path.join(exe)));
        let in_files = cfg!(windows).then(|| pf.join("Tailscale").join(exe));
        assert_eq!(command_in(joined(&[&empty]), pf_os.clone()), in_files);
        assert_eq!(command_in(None, pf_os), in_files);
        assert_eq!(command_in(joined(&[&empty]), Some(empty.clone().into_os_string())), None);
        assert_eq!(command_in(joined(&[&empty]), None), None);
        assert_eq!(command_in(None, None), None);
        haetty_testkit::remove_dir_all(&d);
    }

    #[test]
    fn a_relative_path_entry_is_skipped() {
        let (d, on_path, empty, _) = lookup_dirs("tailnet-relative");
        let exe = if cfg!(windows) { "tailscale.exe" } else { "tailscale" };
        let here = std::env::current_dir().unwrap();
        let up = here.components().filter(|c| matches!(c, std::path::Component::Normal(_))).count();
        let mut relative: PathBuf = std::iter::repeat_n("..", up).collect();
        relative.extend(on_path.components().filter(|c| matches!(c, std::path::Component::Normal(_))));
        assert!(relative.is_relative() && relative.join(exe).is_file(), "{}", relative.display());
        assert_eq!(command_in(joined(&[&relative]), None), None, "{}", relative.display());
        assert_eq!(command_in(joined(&[&relative, &empty, &on_path]), None), Some(on_path.join(exe)));
        haetty_testkit::remove_dir_all(&d);
    }
}
