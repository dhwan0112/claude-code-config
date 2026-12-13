//! Hosts for SSH tabs (stage P6, DESIGN.md §2.1): the hosts named in the person's `~/.ssh/config` (its `Include`s
//! followed, wildcard and negated patterns left out, each one's values from `ssh -G`) and the devices of
//! `tailscale status --json` (only when `tailscale` is installed), merged into one list. haetty has no SSH of its own:
//! a connection is the system's `ssh` in a tab. Nothing here writes a file, handles a key or a password, turns on
//! agent forwarding or forwards a port; `tailscale` is only asked for its status.

use std::ffi::{OsStr, OsString};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use haetty_cc::json::Json;

/// The exit code `ssh` ends with when the connection failed or dropped (its own errors; ssh(1), "EXIT STATUS").
pub const LOST: u32 = 255;

/// The dim hint over the bottom row while the active tab's connection is lost (DESIGN.md §2.1).
pub const LOST_LINE: &str = "connection lost · Enter to reconnect";

const ASK_FOR: Duration = Duration::from_secs(5);

/// The `-F FILE` that every `ssh` haetty starts gets when `HAETTY_SSH_CONFIG` names one (tests: the person's own
/// `~/.ssh` is never read); empty otherwise, so `ssh` reads its usual files.
pub fn config_args() -> Vec<String> {
    haetty_proto::product::env_os("SSH_CONFIG")
        .map(|p| vec!["-F".into(), p.to_string_lossy().into_owned()])
        .unwrap_or_default()
}

/// `name` (or `name.exe`) is in a folder of `PATH`.
pub fn on_path(name: &str) -> bool {
    let Some(path) = std::env::var_os("PATH") else { return false };
    std::env::split_paths(&path).any(|d| d.join(name).is_file() || d.join(format!("{name}.exe")).is_file())
}

/// The user's SSH config file: `HAETTY_SSH_CONFIG`, else `~/.ssh/config`, with the `~` of the `ssh` on `PATH`. On
/// Windows that is the profile folder (`USERPROFILE`) for Windows' own `ssh.exe`, which takes it from the account
/// whatever `HOME` says, and `HOME`, then `HOMEDRIVE` with `HOMEPATH`, then `USERPROFILE` for an `ssh.exe` of Git for
/// Windows, MSYS2 or Cygwin.
pub fn config_path() -> Option<PathBuf> {
    if let Some(p) = haetty_proto::product::env_os("SSH_CONFIG") {
        return Some(p.into());
    }
    let home = tilde().or_else(|| std::env::var_os("USERPROFILE").map(PathBuf::from))?;
    Some(home.join(".ssh").join("config"))
}

fn tilde() -> Option<PathBuf> {
    if cfg!(windows) {
        let posix_layer = std::env::var_os("PATH").is_some_and(|path| posix_layer_ssh(&path));
        return windows_tilde(posix_layer, |name| std::env::var_os(name));
    }
    std::env::var_os("HOME").map(PathBuf::from)
}

fn windows_tilde(posix_layer: bool, var: impl Fn(&str) -> Option<OsString>) -> Option<PathBuf> {
    let set = |name: &str| var(name).filter(|value| !value.is_empty());
    let home = if posix_layer {
        let drive_and_path = set("HOMEDRIVE").zip(set("HOMEPATH")).map(|(mut drive, path)| {
            drive.push(path);
            drive
        });
        set("HOME").or(drive_and_path).or_else(|| set("USERPROFILE"))
    } else {
        set("USERPROFILE").or_else(|| set("HOME"))
    };
    home.map(PathBuf::from)
}

fn posix_layer_ssh(path: &OsStr) -> bool {
    std::env::split_paths(path)
        .find(|dir| dir.join("ssh.exe").is_file())
        .is_some_and(|dir| ["msys-2.0.dll", "cygwin1.dll"].iter().any(|dll| dir.join(dll).is_file()))
}

fn is_pattern(name: &str) -> bool {
    name.is_empty() || name.contains(['*', '?', '!', '%'])
}

fn words(line: &str) -> (String, Vec<String>) {
    let line = line.trim();
    let (key, rest) = match line.find(|c: char| c.is_whitespace() || c == '=') {
        Some(i) => (&line[..i], line[i..].trim_start_matches(|c: char| c.is_whitespace() || c == '=')),
        None => (line, ""),
    };
    let mut out = vec![];
    let mut cur = String::new();
    let mut quoted = false;
    for c in rest.chars() {
        match c {
            '"' => quoted = !quoted,
            c if c.is_whitespace() && !quoted => {
                if !cur.is_empty() {
                    out.push(std::mem::take(&mut cur));
                }
            }
            c => cur.push(c),
        }
    }
    if !cur.is_empty() {
        out.push(cur);
    }
    (key.to_ascii_lowercase(), out)
}

fn glob_match(pat: &str, name: &str) -> bool {
    fn go(p: &[char], n: &[char]) -> bool {
        match p.split_first() {
            None => n.is_empty(),
            Some(('*', rest)) => (0..=n.len()).any(|i| go(rest, &n[i..])),
            Some(('?', rest)) => !n.is_empty() && go(rest, &n[1..]),
            Some((c, rest)) => n.first() == Some(c) && go(rest, &n[1..]),
        }
    }
    go(&pat.chars().collect::<Vec<_>>(), &name.chars().collect::<Vec<_>>())
}

fn include_files(word: &str, base: &Path, home: Option<&Path>) -> Vec<PathBuf> {
    let p = match (word.strip_prefix("~/"), home) {
        (Some(rest), Some(h)) => h.join(rest),
        _ => base.join(word),
    };
    let name = p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    if !name.contains(['*', '?']) {
        return vec![p];
    }
    let Some(dir) = p.parent() else { return vec![] };
    let mut found: Vec<PathBuf> = std::fs::read_dir(dir)
        .map(|it| {
            it.flatten().filter(|e| glob_match(&name, &e.file_name().to_string_lossy())).map(|e| e.path()).collect()
        })
        .unwrap_or_default();
    found.sort();
    found
}

/// The host names a config file and its `Include`s name in `Host` lines, in order, each once; patterns (`*`, `?`,
/// `!name`) and `Match` blocks name no host.
pub fn config_hosts(path: &Path) -> Vec<String> {
    let base = path.parent().map(Path::to_path_buf).unwrap_or_default();
    let home = tilde();
    let mut out = vec![];
    read_hosts(path, &base, home.as_deref(), 0, &mut out);
    out
}

fn read_hosts(path: &Path, base: &Path, home: Option<&Path>, depth: usize, out: &mut Vec<String>) {
    if depth > 16 {
        return;
    }
    let Ok(text) = std::fs::read_to_string(path) else { return };
    for line in text.lines() {
        let t = line.trim();
        if t.is_empty() || t.starts_with('#') {
            continue;
        }
        let (key, args) = words(t);
        match key.as_str() {
            "host" => {
                for a in args {
                    if !is_pattern(&a) && !out.contains(&a) {
                        out.push(a);
                    }
                }
            }
            "include" => {
                for a in args {
                    for f in include_files(&a, base, home) {
                        read_hosts(&f, base, home, depth + 1, out);
                    }
                }
            }
            _ => {}
        }
    }
}

/// What `ssh -G HOST` resolved.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Resolved {
    pub hostname: String,
    pub user: String,
    pub port: u16,
    /// The config sets a `RemoteCommand`: haetty then adds no command of its own (ssh refuses both).
    pub remote_command: bool,
}

/// `ssh -G`'s output (one `keyword value` per line, keywords in lower case).
pub fn parse_g(text: &str) -> Resolved {
    let mut r = Resolved { port: 22, ..Resolved::default() };
    for line in text.lines() {
        let Some((k, v)) = line.split_once(' ') else { continue };
        match k {
            "hostname" => r.hostname = v.trim().to_string(),
            "user" => r.user = v.trim().to_string(),
            "port" => r.port = v.trim().parse().unwrap_or(22),
            "remotecommand" => r.remote_command = !v.trim().is_empty() && v.trim() != "none",
            _ => {}
        }
    }
    r
}

/// Windows: `c` starts with a console that has no window (`CREATE_NO_WINDOW`) when this process has no console window;
/// true then. A console program that a windowed program (the release `haetty.exe`) starts gets a console of its own
/// otherwise, and with it a window on the person's screen. Not `DETACHED_PROCESS`: a console program that such a child
/// starts in turn (ssh's `ProxyCommand` or `ProxyJump`, which Win32-OpenSSH starts without a flag) would get a window
/// again, where it shares the windowless console. A question of ssh's (a passphrase) waits there for an answer nobody
/// can give: a caller that connects gives up after a time.
pub(crate) fn without_console_window(c: &mut Command) -> bool {
    #[cfg(windows)]
    {
        #[link(name = "kernel32")]
        extern "system" {
            fn GetConsoleWindow() -> *mut core::ffi::c_void;
        }
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        // SAFETY: plain Win32 call without arguments.
        if unsafe { GetConsoleWindow() }.is_null() {
            std::os::windows::process::CommandExt::creation_flags(c, CREATE_NO_WINDOW);
            return true;
        }
    }
    let _ = c;
    false
}

pub(crate) fn output_within(mut c: Command, limit: Duration) -> Option<String> {
    without_console_window(&mut c);
    let mut child = c.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn().ok()?;
    let mut out = child.stdout.take()?;
    let reader = std::thread::spawn(move || {
        let mut s = String::new();
        let _ = out.read_to_string(&mut s);
        s
    });
    let t0 = Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(st)) => {
                let text = reader.join().ok()?;
                return st.success().then_some(text);
            }
            Ok(None) if t0.elapsed() < limit => std::thread::sleep(Duration::from_millis(20)),
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                return None;
            }
        }
    }
}

/// `ssh -G HOST` with haetty's config arguments.
pub fn resolve(host: &str) -> Option<Resolved> {
    let mut c = Command::new("ssh");
    c.args(config_args()).args(["-G", "--", host]);
    output_within(c, ASK_FOR).map(|t| parse_g(&t))
}

/// One device of `tailscale status --json`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Device {
    /// The machine's own name (`HostName`).
    pub name: String,
    /// The MagicDNS name without the final dot (`DNSName`), empty without MagicDNS.
    pub dns: String,
    pub ips: Vec<String>,
    pub online: bool,
    /// The device runs Tailscale SSH (it published SSH host keys, `sshHostKeys`).
    pub ssh: bool,
    /// The date an offline device was last seen (`LastSeen`, only present when offline), `YYYY-MM-DD`.
    pub last_seen: Option<String>,
}

impl Device {
    /// What `ssh` is given to reach it: the MagicDNS name, else its first address.
    pub fn target(&self) -> String {
        if self.dns.is_empty() {
            self.ips.first().cloned().unwrap_or_else(|| self.name.clone())
        } else {
            self.dns.clone()
        }
    }

    fn names(&self) -> Vec<String> {
        let mut n = vec![self.name.to_lowercase(), self.dns.to_lowercase()];
        n.push(self.dns.split('.').next().unwrap_or_default().to_lowercase());
        n.extend(self.ips.iter().cloned());
        n.retain(|s| !s.is_empty());
        n
    }
}

fn device(j: &Json) -> Option<Device> {
    let s = |k: &str| j.get(k).and_then(Json::str).unwrap_or_default().to_string();
    let d = Device {
        name: s("HostName"),
        dns: s("DNSName").trim_end_matches('.').to_string(),
        ips: j
            .get("TailscaleIPs")
            .and_then(Json::arr)
            .map(|a| a.iter().filter_map(|x| x.str().map(str::to_string)).collect())
            .unwrap_or_default(),
        online: j.get("Online").and_then(Json::bool).unwrap_or(false),
        ssh: j.get("sshHostKeys").and_then(Json::arr).is_some_and(|a| !a.is_empty()),
        last_seen: j
            .get("LastSeen")
            .and_then(Json::str)
            .map(|t| t.split('T').next().unwrap_or_default().to_string())
            .filter(|d| d.len() == 10 && !d.starts_with("0001")),
    };
    (!d.name.is_empty() || !d.dns.is_empty()).then_some(d)
}

/// The other devices of `tailscale status --json` (`Peer`; this machine, `Self`, is left out), by name.
pub fn parse_tailscale(text: &str) -> Vec<Device> {
    let Ok(j) = Json::parse(text) else { return vec![] };
    let mut out: Vec<Device> = match j.get("Peer") {
        Some(Json::Obj(peers)) => peers.iter().filter_map(|(_, p)| device(p)).collect(),
        _ => vec![],
    };
    out.sort_by_key(|d| d.name.to_lowercase());
    out
}

/// The devices of the tailnet and its state; no state when `tailscale` is not installed, an empty `backend` when the
/// command could not reach its daemon.
pub fn tailscale_status() -> (Vec<Device>, Option<crate::tailnet::Tailnet>) {
    let Some(cmd) = crate::tailnet::command() else { return (vec![], None) };
    let (devices, tailnet) = status_from(&cmd);
    (devices, Some(tailnet))
}

fn status_from(cmd: &Path) -> (Vec<Device>, crate::tailnet::Tailnet) {
    let mut c = Command::new(cmd);
    c.args(["status", "--json"]);
    match output_within(c, ASK_FOR) {
        Some(t) => (parse_tailscale(&t), crate::tailnet::parse(&t).unwrap_or_default()),
        None => (vec![], Default::default()),
    }
}

/// Where a row came from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Source {
    Ssh,
    Tailscale,
    Both,
}

impl Source {
    pub fn name(self) -> &'static str {
        match self {
            Source::Ssh => "ssh config",
            Source::Tailscale => "tailscale",
            Source::Both => "ssh config, tailscale",
        }
    }
}

/// One machine of the Hosts screen.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Host {
    /// What `ssh` is given: the config's name, else the device's MagicDNS name or address.
    pub name: String,
    pub source: Source,
    /// `user@hostname:port` as `ssh -G` resolved it (empty for a device the config does not name).
    pub address: String,
    pub remote_command: bool,
    /// From Tailscale: online or not; `None` when Tailscale does not know the machine.
    pub online: Option<bool>,
    /// From Tailscale: it runs Tailscale SSH.
    pub tailscale_ssh: Option<bool>,
    /// From Tailscale: the date an offline device was last seen.
    pub last_seen: Option<String>,
    /// From Tailscale: the name `tailscale ping` is given (its MagicDNS name or address).
    pub device: Option<String>,
    /// From Tailscale: the device's first IPv4 address, where the daemon's tailnet listener would be (stage TS).
    pub ts_ip: Option<String>,
}

fn address(r: &Resolved) -> String {
    let user = if r.user.is_empty() { String::new() } else { format!("{}@", r.user) };
    let port = if r.port == 22 { String::new() } else { format!(":{}", r.port) };
    format!("{user}{}{port}", r.hostname)
}

/// The config's hosts and the tailnet's devices as one list: a config host whose resolved host name (or name) is a
/// device's name, MagicDNS name, its first label or one of its addresses is that device's row.
pub fn merge(config: &[(String, Resolved)], devices: &[Device]) -> Vec<Host> {
    let mut used = vec![false; devices.len()];
    let mut out = vec![];
    for (name, r) in config {
        let keys = [r.hostname.to_lowercase(), name.to_lowercase()];
        let d = devices.iter().position(|d| d.names().iter().any(|n| keys.contains(n)));
        if let Some(i) = d {
            used[i] = true;
        }
        out.push(Host {
            name: name.clone(),
            source: if d.is_some() { Source::Both } else { Source::Ssh },
            address: address(r),
            remote_command: r.remote_command,
            online: d.map(|i| devices[i].online),
            tailscale_ssh: d.map(|i| devices[i].ssh),
            last_seen: d.and_then(|i| devices[i].last_seen.clone()),
            device: d.map(|i| devices[i].target()),
            ts_ip: d.and_then(|i| crate::tsway::first_ipv4(&devices[i].ips)).map(|a| a.to_string()),
        });
    }
    for d in devices.iter().zip(&used).filter(|(_, u)| !**u).map(|(d, _)| d) {
        out.push(Host {
            name: d.target(),
            source: Source::Tailscale,
            address: String::new(),
            remote_command: false,
            online: Some(d.online),
            tailscale_ssh: Some(d.ssh),
            last_seen: d.last_seen.clone(),
            device: Some(d.target()),
            ts_ip: crate::tsway::first_ipv4(&d.ips).map(|a| a.to_string()),
        });
    }
    out
}

/// Both sources read and merged (blocking: `ssh -G` once per config host, `tailscale status` once).
pub fn read_all() -> Vec<Host> {
    read_with_tailnet().0
}

/// [`read_all`] and the tailnet's state from the same `tailscale status`.
pub fn read_with_tailnet() -> (Vec<Host>, Option<crate::tailnet::Tailnet>) {
    let names = config_path().map(|p| config_hosts(&p)).unwrap_or_default();
    let config: Vec<(String, Resolved)> =
        names.into_iter().map(|n| (n.clone(), resolve(&n).unwrap_or_default())).collect();
    let (devices, tailnet) = tailscale_status();
    (merge(&config, &devices), tailnet)
}

fn quote(s: &str) -> String {
    format!("'{}'", s.replace('\'', "'\\''"))
}

/// The remote command that gives the remote shell `COLORTERM` and `TERM_PROGRAM` without any server setting
/// (`SendEnv` needs the server's `AcceptEnv`): the login shell started again through `env`, in `dir` when given,
/// running `command` when given.
pub fn remote_command(dir: Option<&str>, command: Option<&str>) -> String {
    let cd = dir.map(|d| format!("cd {} && ", quote(d))).unwrap_or_default();
    let run = command.map(|c| format!(" -c {}", quote(c))).unwrap_or_default();
    format!("{cd}exec env COLORTERM=truecolor TERM_PROGRAM=haetty \"$SHELL\" -l{run}")
}

/// A connection's `ssh` arguments with the host's settings: in `dir` when set; with `claude`, running `command` (or
/// `claude`) there.
pub fn connect_args(
    host: &str,
    set: &crate::config::SshHost,
    claude: bool,
    config_remote_command: bool,
) -> Vec<String> {
    let dir = Some(set.dir.as_str()).filter(|d| !d.is_empty());
    let command = claude.then_some(if set.command.is_empty() { "claude" } else { set.command.as_str() });
    ssh_args(host, dir, command, config_remote_command)
}

/// `haetty ssh --list [--json]`: the Hosts screen's rows as text or JSON.
pub fn list_text(hosts: &[Host], json: bool) -> String {
    if json {
        let b = |o: Option<bool>| o.map_or(Json::Null, Json::Bool);
        let items = hosts
            .iter()
            .map(|h| {
                haetty_cc::json::obj([
                    ("name", Json::Str(h.name.clone())),
                    ("address", Json::Str(h.address.clone())),
                    ("source", Json::Str(h.source.name().into())),
                    ("online", b(h.online)),
                    ("tailscale_ssh", b(h.tailscale_ssh)),
                    ("remote_command", Json::Bool(h.remote_command)),
                ])
            })
            .collect();
        return Json::Arr(items).to_string();
    }
    if hosts.is_empty() {
        return "no hosts".into();
    }
    let w = hosts.iter().map(|h| h.name.len()).max().unwrap_or(4);
    hosts
        .iter()
        .map(|h| {
            let online = match h.online {
                Some(true) => "online",
                Some(false) => "offline",
                None => "-",
            };
            format!("{:<w$}  {:<7}  {}  {}", h.name, online, h.source.name(), h.address).trim_end().to_string()
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// The arguments of `ssh` for a connection to `host`: haetty's config arguments, `-t` and the remote command of
/// [`remote_command`] unless the person's config sets a `RemoteCommand` (ssh refuses both; the shell then gets only
/// what ssh passes itself). Never `-A`, `-L`, `-R`, `-D` or an `-o` of haetty's own.
pub fn ssh_args(host: &str, dir: Option<&str>, command: Option<&str>, config_remote_command: bool) -> Vec<String> {
    let mut a = config_args();
    if config_remote_command {
        a.extend(["--".into(), host.to_string()]);
    } else {
        a.extend(["-t".into(), "--".into(), host.to_string(), remote_command(dir, command)]);
    }
    a
}

const WITH_VALUE: &str = "BbcDEeFIiJLlmOoPpQRSWw";

/// The host of a tab whose program is `ssh`: its first word that is not an option or an option's value.
pub fn host_of(program: &str, args: &[String]) -> Option<String> {
    let name = program.rsplit(['/', '\\']).next()?.to_lowercase();
    if name != "ssh" && name != "ssh.exe" {
        return None;
    }
    let mut it = args.iter();
    while let Some(a) = it.next() {
        if a == "--" {
            return it.next().cloned();
        }
        let Some(opts) = a.strip_prefix('-').filter(|o| !o.is_empty()) else { return Some(a.clone()) };
        for (i, c) in opts.char_indices() {
            if WITH_VALUE.contains(c) {
                if i + c.len_utf8() == opts.len() {
                    it.next();
                }
                break;
            }
        }
    }
    None
}

/// The user part of a host for display: `user@host` → `host`.
pub fn short(host: &str) -> &str {
    host.rsplit_once('@').map_or(host, |(_, h)| h)
}

/// A tab's program ended as `ssh` does when its connection failed or dropped: it is `ssh` with a host, and its exit
/// code is [`LOST`].
pub fn lost(program: &str, args: &[String], exit_code: Option<u32>) -> bool {
    exit_code == Some(LOST) && host_of(program, args).is_some()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn v(s: &[&str]) -> Vec<String> {
        s.iter().map(|x| x.to_string()).collect()
    }

    #[test]
    fn config_hosts_follow_includes_and_skip_patterns() {
        let dir = haetty_testkit::run_dir("hosts-config");
        std::fs::create_dir_all(dir.join("conf.d")).unwrap();
        std::fs::write(
            dir.join("config"),
            "# comment\nHost alpha\n  HostName alpha.example\nInclude conf.d/*.conf\nHost=*.wild beta \"gamma\"\n\
             Match host beta\n  Port 2202\nHost !delta delta2 alpha\n",
        )
        .unwrap();
        std::fs::write(dir.join("conf.d/a.conf"), "Host inc1 inc?\nInclude b.conf\n").unwrap();
        std::fs::write(dir.join("conf.d/z.conf"), "HOST inc2\n").unwrap();
        std::fs::write(dir.join("b.conf"), "Host nested\nInclude config\n").unwrap();
        std::fs::write(dir.join("conf.d/skip.txt"), "Host never\n").unwrap();
        let hosts = config_hosts(&dir.join("config"));
        assert_eq!(hosts, v(&["alpha", "inc1", "nested", "inc2", "beta", "gamma", "delta2"]));
        assert!(config_hosts(&dir.join("missing")).is_empty());
        haetty_testkit::remove_dir_all(&dir);
    }

    #[test]
    fn ssh_g_output() {
        let r = parse_g("user ann\nhostname alpha.example\nport 2202\nforwardagent no\nremotecommand tmux a\n");
        assert_eq!(
            r,
            Resolved { hostname: "alpha.example".into(), user: "ann".into(), port: 2202, remote_command: true }
        );
        assert!(!parse_g("hostname x\nport 22\n").remote_command);
        assert_eq!(address(&r), "ann@alpha.example:2202");
        assert_eq!(address(&parse_g("hostname h\nport 22\n")), "h");
    }

    const STATUS: &str = r#"{"Version":"1.104.5","BackendState":"Running",
      "Self":{"HostName":"here","DNSName":"here.tail1.ts.net.","TailscaleIPs":["100.64.0.1"],"Online":true},
      "Peer":{
        "nodekey:b":{"HostName":"pauli","DNSName":"pauli.tail1.ts.net.","TailscaleIPs":["100.64.0.2","fd7a::2"],
                     "Online":true,"sshHostKeys":["ssh-ed25519 AAAA"]},
        "nodekey:a":{"HostName":"Phone","DNSName":"","TailscaleIPs":["100.64.0.3"],"Online":false},
        "nodekey:c":{"HostName":"","DNSName":"","TailscaleIPs":[]}
      }}"#;

    #[test]
    fn tailscale_status() {
        let d = parse_tailscale(STATUS);
        assert_eq!(d.len(), 2, "{d:?}");
        assert_eq!(
            (d[0].name.as_str(), d[0].target(), d[0].online, d[0].ssh),
            ("pauli", "pauli.tail1.ts.net".into(), true, true)
        );
        assert_eq!(
            (d[1].name.as_str(), d[1].target(), d[1].online, d[1].ssh),
            ("Phone", "100.64.0.3".into(), false, false)
        );
        assert!(parse_tailscale("not json").is_empty());
        assert!(parse_tailscale(r#"{"BackendState":"NeedsLogin","Peer":null}"#).is_empty());
    }

    const SERVICE_GONE: &str = "failed to connect to local tailscaled process; is the Tailscale service running?";

    #[cfg(unix)]
    fn fake_tailscale(dir: &Path, status: Option<&str>) -> PathBuf {
        use std::os::unix::fs::PermissionsExt;
        std::fs::create_dir_all(dir).unwrap();
        let exe = dir.join("tailscale");
        let script = match status {
            Some(json) => {
                std::fs::write(dir.join("status.json"), json).unwrap();
                format!("#!/bin/sh\ncat '{}'\n", dir.join("status.json").display())
            }
            None => format!("#!/bin/sh\necho '{SERVICE_GONE}' >&2\nexit 1\n"),
        };
        std::fs::write(&exe, script).unwrap();
        std::fs::set_permissions(&exe, std::fs::Permissions::from_mode(0o755)).unwrap();
        exe
    }

    #[cfg(windows)]
    fn fake_tailscale(dir: &Path, status: Option<&str>) -> PathBuf {
        std::fs::create_dir_all(dir).unwrap();
        let exe = dir.join("tailscale.exe");
        let bytes = match status {
            Some(json) => haetty_testkit::fake::printing_exe(json),
            None => haetty_testkit::fake::failing_exe(&format!("{SERVICE_GONE}\n")),
        };
        std::fs::write(haetty_testkit::check(&exe), bytes).unwrap();
        exe
    }

    #[cfg(unix)]
    fn args_tailscale(dir: &Path) -> (PathBuf, PathBuf) {
        use std::os::unix::fs::PermissionsExt;
        std::fs::create_dir_all(dir).unwrap();
        let (exe, args) = (dir.join("tailscale"), dir.join("tailscale.args"));
        std::fs::write(&exe, format!("#!/bin/sh\nprintf '%s\\n' \"$@\" > '{}'\n", args.display())).unwrap();
        std::fs::set_permissions(&exe, std::fs::Permissions::from_mode(0o755)).unwrap();
        (exe, args)
    }

    #[cfg(windows)]
    fn args_tailscale(dir: &Path) -> (PathBuf, PathBuf) {
        let exe = dir.join("tailscale.exe");
        let args = haetty_testkit::fake::args_recording(&exe);
        (exe, args)
    }

    #[test]
    fn the_state_line_from_the_command_in_each_state_and_with_its_service_stopped() {
        let d = haetty_testkit::run_dir("hosts-tailscale-states");
        for (i, (backend, exit, line)) in [
            ("Running", true, "tailscale: Running · exit node far"),
            ("Running", false, "tailscale: Running · no exit node"),
            ("Stopped", false, "tailscale: Stopped"),
            ("NeedsLogin", false, "tailscale: NeedsLogin"),
        ]
        .into_iter()
        .enumerate()
        {
            let status = format!(
                r#"{{"BackendState":"{backend}","Self":{{"HostName":"here"}},"Peer":{{"k1":{{"HostName":"far",
                "DNSName":"far.t.ts.net.","Online":true,"ExitNodeOption":true,"ExitNode":{exit}}}}}}}"#
            );
            let (devices, t) = status_from(&fake_tailscale(&d.join(format!("bin-{i}")), Some(&status)));
            assert_eq!(crate::tailnet::state_line(&t), line);
            assert_eq!(devices.iter().map(|d| d.target()).collect::<Vec<_>>(), ["far.t.ts.net"]);
        }
        let (devices, t) = status_from(&fake_tailscale(&d.join("bin-stopped"), None));
        assert!(devices.is_empty() && t.backend.is_empty(), "{devices:?} {t:?}");
        assert_eq!(
            crate::tailnet::state_line(&t),
            if cfg!(windows) {
                "tailscale: Tailscale service not running · start it in an elevated prompt: net start Tailscale"
            } else {
                "tailscale: tailscaled not running · start it: sudo systemctl start tailscaled"
            }
        );
        let (exe, args) = args_tailscale(&d.join("bin-args"));
        let _ = status_from(&exe);
        let args = std::fs::read_to_string(&args).unwrap_or_else(|e| panic!("{}: {e}", args.display()));
        assert_eq!(args.lines().collect::<Vec<_>>(), ["status", "--json"]);
        haetty_testkit::remove_dir_all(&d);
    }

    #[test]
    fn one_row_per_machine() {
        let devices = parse_tailscale(STATUS);
        let r = |h: &str, u: &str| Resolved { hostname: h.into(), user: u.into(), port: 22, remote_command: false };
        let config = vec![
            ("p".to_string(), r("pauli.tail1.ts.net", "kim")),
            ("work".to_string(), r("10.0.0.5", "")),
            ("phone".to_string(), r("phone", "")),
        ];
        let hosts = merge(&config, &devices);
        let rows: Vec<(&str, Source, Option<bool>, Option<bool>)> =
            hosts.iter().map(|h| (h.name.as_str(), h.source, h.online, h.tailscale_ssh)).collect();
        assert_eq!(
            rows,
            [
                ("p", Source::Both, Some(true), Some(true)),
                ("work", Source::Ssh, None, None),
                ("phone", Source::Both, Some(false), Some(false)),
            ]
        );
        assert_eq!(hosts[0].address, "kim@pauli.tail1.ts.net");
        let only_ts = merge(&[], &devices);
        assert_eq!(only_ts.iter().map(|h| h.name.as_str()).collect::<Vec<_>>(), ["pauli.tail1.ts.net", "100.64.0.3"]);
        assert!(only_ts.iter().all(|h| h.source == Source::Tailscale && h.address.is_empty()));
    }

    #[test]
    fn the_remote_command_and_ssh_arguments() {
        assert_eq!(remote_command(None, None), "exec env COLORTERM=truecolor TERM_PROGRAM=haetty \"$SHELL\" -l");
        assert_eq!(
            remote_command(Some("~/it's here"), Some("claude --model x")),
            "cd '~/it'\\''s here' && exec env COLORTERM=truecolor TERM_PROGRAM=haetty \"$SHELL\" -l -c 'claude --model x'"
        );
        let a = ssh_args("box", None, None, false);
        assert_eq!(&a[a.len() - 4..a.len() - 1], v(&["-t", "--", "box"]).as_slice());
        assert_eq!(ssh_args("box", Some("/x"), None, true).last().map(String::as_str), Some("box"));
        for a in [ssh_args("h", Some("d"), Some("c"), false), ssh_args("h", None, None, true)] {
            let opts: Vec<&String> = a.iter().take_while(|w| *w != "--").collect();
            assert!(
                opts.iter().all(|w| ["-t", "-F"].contains(&w.as_str()) || !w.starts_with('-')),
                "no forwarding and no option of haetty's own: {a:?}"
            );
        }
    }

    fn code(src: &str) -> &str {
        &src[..src.find("#[cfg(test)]").unwrap_or(src.len())]
    }

    fn body<'a>(src: &'a str, start: &str) -> &'a str {
        let i = src.find(start).unwrap_or_else(|| panic!("no {start}"));
        let end = src[i..].find("\n}\n").map_or(src.len(), |j| i + j);
        &src[i..end]
    }

    #[test]
    fn every_path_out_of_this_machine_reads_the_daemon_through_the_observer() {
        let paths = [
            ("mcp.rs", code(include_str!("mcp.rs"))),
            ("wait.rs", code(include_str!("wait.rs"))),
            ("hosts.rs", code(include_str!("hosts.rs"))),
            ("hostview.rs", code(include_str!("hostview.rs"))),
            ("cli.rs events", body(include_str!("cli.rs"), "pub fn events(")),
            ("cli.rs observe_screen", body(include_str!("cli.rs"), "pub fn observe_screen(")),
        ];
        for (name, c) in paths {
            for word in ["Client::", "Role::", "ClientMsg", "list_sessions", "connect_or_spawn", "RemoteHandle"] {
                assert!(
                    !c.contains(word),
                    "{name} names {word}: a path other tools reach over SSH must use ObserverClient"
                );
            }
        }
        assert!(code(include_str!("cli.rs")).contains("ObserverClient::connect(&ep, cmd)"));

        let local = ["cli.rs", "convos.rs", "coord.rs"];
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
        let mut found = vec![];
        for e in std::fs::read_dir(&dir).unwrap().flatten() {
            let name = e.file_name().to_string_lossy().into_owned();
            if !name.ends_with(".rs") {
                continue;
            }
            let src = std::fs::read_to_string(e.path()).unwrap();
            if code(&src).contains("Role::Observe") {
                found.push(name);
            }
        }
        found.sort();
        assert_eq!(
            found, local,
            "the full client as Observe (every session, every field) is for haetty's local commands only; a new \
             reader for other tools uses ObserverClient"
        );
    }

    fn fn_name(line: &str) -> Option<&str> {
        let mut l = line.trim_start();
        for p in ["pub(crate) ", "pub(super) ", "pub ", "const ", "unsafe "] {
            l = l.strip_prefix(p).unwrap_or(l);
        }
        let rest = l.strip_prefix("fn ")?;
        rest.split(['(', '<']).next()
    }

    #[test]
    fn a_program_this_crate_starts_gets_no_console_window_or_has_a_reason_here() {
        let not_hidden = [
            ("app.rs", "notify", "notify-send, Linux only"),
            ("coord.rs", "window_command", "haetty.exe, a program with a window of its own"),
            ("links.rs", "open", "the program the tests name in HAETTY_LINK_OPENER"),
            ("links.rs", "open_default", "xdg-open, not on Windows"),
            ("mcp.rs", "admin", "the real claude, started on the person's answer to a question on the command line"),
            ("remote.rs", "bridge_command", "remote::check hides it; the window starts it on a console of its own"),
            ("tailnet_setup.rs", "run_systemctl", "systemctl, Linux only: the command returns before it on Windows"),
            ("titlebar.rs", "run", "Linux only"),
            ("updater.rs", "relaunch", "haetty.exe, a program with a window of its own"),
            ("updater.rs", "restart_after_close", "haetty.exe, a program with a window of its own"),
            ("updater.rs", "old_daemon_note", "haetty.exe, a program with a window of its own, its output read"),
        ];
        let src = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
        let mut files = vec![];
        for dir in [src.clone(), src.join("render")] {
            for e in std::fs::read_dir(&dir).unwrap().flatten() {
                if e.path().extension().is_some_and(|x| x == "rs") {
                    let name = e.path().strip_prefix(&src).unwrap().to_string_lossy().replace('\\', "/");
                    files.push((name, std::fs::read_to_string(e.path()).unwrap()));
                }
            }
        }
        let (mut named, mut shown) = (vec![], vec![]);
        for (file, text) in &files {
            let text = text.replace("\r\n", "\n");
            let production = ["\n#[cfg(test)]\nmod ", "\n#[cfg(test)]\npub(crate) mod "]
                .iter()
                .filter_map(|m| text.find(m))
                .min()
                .map_or(text.as_str(), |i| &text[..i]);
            let lines: Vec<&str> = production.lines().collect();
            for (i, line) in lines.iter().enumerate() {
                if !line.contains("Command::new(") || line.trim_start().starts_with("//") {
                    continue;
                }
                let start = (0..=i).rev().find(|&j| fn_name(lines[j]).is_some()).expect("a function around it");
                let name = fn_name(lines[start]).unwrap();
                let end = (i + 1..lines.len()).find(|&j| fn_name(lines[j]).is_some()).unwrap_or(lines.len());
                let body = lines[start..end].join("\n");
                if body.contains("without_console_window(") || body.contains("output_within(") {
                    continue;
                }
                match not_hidden.iter().find(|(f, n, _)| f == file && *n == name) {
                    Some(known) => named.push(*known),
                    None => shown.push(format!("{file}: fn {name}: {}", line.trim())),
                }
            }
        }
        assert!(
            shown.is_empty(),
            "a console program that the windowed haetty.exe starts without without_console_window gets a console \
             window of its own on the person's screen; go through it, or name the function in not_hidden with the \
             reason: {shown:#?}"
        );
        for known in &not_hidden {
            assert!(named.contains(known), "not_hidden names a function that starts no program now: {known:?}");
        }
    }

    #[test]
    fn the_host_of_an_ssh_tab() {
        assert_eq!(host_of("ssh", &v(&["-t", "--", "box", "cmd"])), Some("box".into()));
        assert_eq!(host_of("/usr/bin/ssh", &v(&["-p", "2202", "-lkim", "box"])), Some("box".into()));
        assert_eq!(host_of("ssh", &v(&["-F", "/c", "-tt", "kim@box", "ls"])), Some("kim@box".into()));
        assert_eq!(host_of("ssh", &v(&["-oBatchMode=yes", "-i", "k", "box"])), Some("box".into()));
        assert_eq!(host_of("C:\\Windows\\System32\\OpenSSH\\ssh.exe", &v(&["box"])), Some("box".into()));
        assert_eq!(host_of("ssh", &v(&["-v"])), None);
        assert_eq!(host_of("sshd", &v(&["box"])), None);
        assert_eq!(host_of("zsh", &v(&["box"])), None);
        assert_eq!(short("kim@box"), "box");
    }

    #[test]
    fn only_an_ssh_tab_that_ended_with_255_lost_its_connection() {
        let connection = v(&["-F", "c", "-t", "--", "box", "exec env \"$SHELL\" -l"]);
        assert!(lost("ssh", &connection, Some(LOST)));
        assert!(lost("C:\\Windows\\System32\\OpenSSH\\ssh.exe", &connection, Some(255)));
        for code in [Some(0), Some(3), Some(254), Some(256), Some(u32::MAX), None] {
            assert!(!lost("ssh", &connection, code), "{code:?} is the remote program's own end, or no code at all");
        }
        assert!(!lost("cmd.exe", &v(&["/c", "exit 255"]), Some(LOST)), "another program's 255");
        assert!(!lost("ssh", &v(&["-V"]), Some(LOST)), "ssh without a host");
    }

    fn made_up(vars: &'static [(&'static str, &'static str)]) -> impl Fn(&str) -> Option<OsString> {
        move |name| vars.iter().find(|(k, _)| *k == name).map(|(_, value)| OsString::from(value))
    }

    #[test]
    fn two_made_up_homes_and_the_one_each_ssh_reads_its_config_from() {
        const A: &str = r"C:\made-up\a";
        const B: &str = r"D:\made-up\b";
        let all = &[("USERPROFILE", A), ("HOME", B), ("HOMEDRIVE", "E:"), ("HOMEPATH", r"\made-up\c")];
        assert_eq!(windows_tilde(false, made_up(all)), Some(A.into()), "Windows' own ssh.exe: the profile folder");
        assert_eq!(windows_tilde(true, made_up(all)), Some(B.into()), "Git's ssh.exe: HOME first");
        let no_home = &[("USERPROFILE", A), ("HOME", ""), ("HOMEDRIVE", "E:"), ("HOMEPATH", r"\made-up\c")];
        assert_eq!(windows_tilde(true, made_up(no_home)), Some(r"E:\made-up\c".into()), "then HOMEDRIVE and HOMEPATH");
        assert_eq!(windows_tilde(false, made_up(no_home)), Some(A.into()));
        let half = &[("USERPROFILE", A), ("HOMEDRIVE", "E:")];
        assert_eq!(windows_tilde(true, made_up(half)), Some(A.into()), "then the profile folder");
        let only_home = &[("HOME", B)];
        assert_eq!(windows_tilde(false, made_up(only_home)), Some(B.into()), "without a profile folder, what there is");
        assert_eq!(windows_tilde(false, made_up(&[])), None);
        assert_eq!(windows_tilde(true, made_up(&[])), None);
    }

    #[test]
    fn the_first_ssh_of_path_is_a_posix_layer_s_when_its_dll_is_beside_it() {
        let dir = haetty_testkit::run_dir("hosts-ssh-kind");
        let layout: [(&str, &[&str]); 5] = [
            ("none", &[]),
            ("own", &["ssh.exe"]),
            ("git", &["ssh.exe", "msys-2.0.dll"]),
            ("cygwin", &["ssh.exe", "cygwin1.dll"]),
            ("dll-alone", &["msys-2.0.dll"]),
        ];
        for (folder, files) in layout {
            std::fs::create_dir_all(dir.join(folder)).unwrap();
            for f in files {
                std::fs::write(dir.join(folder).join(f), "").unwrap();
            }
        }
        let path = |folders: &[&str]| std::env::join_paths(folders.iter().map(|f| dir.join(f))).unwrap();
        assert!(!posix_layer_ssh(&path(&["none", "own", "git"])), "Windows' own comes first");
        assert!(posix_layer_ssh(&path(&["none", "git", "own"])), "Git's comes first");
        assert!(posix_layer_ssh(&path(&["cygwin", "own"])));
        assert!(
            !posix_layer_ssh(&path(&["dll-alone", "own", "git"])),
            "a DLL without an ssh.exe beside it says nothing"
        );
        assert!(!posix_layer_ssh(&path(&["none"])), "no ssh.exe at all");
        haetty_testkit::remove_dir_all(&dir);
    }

    #[test]
    fn an_include_s_tilde_is_the_home_given() {
        let dir = haetty_testkit::run_dir("hosts-include-home");
        std::fs::create_dir_all(dir.join("home/.ssh/more")).unwrap();
        std::fs::create_dir_all(dir.join("elsewhere")).unwrap();
        std::fs::write(dir.join("home/.ssh/more/one.conf"), "Host included\n").unwrap();
        std::fs::write(dir.join("elsewhere/config"), "Include ~/.ssh/more/*.conf\nHost named\n").unwrap();
        let (config, base, home) = (dir.join("elsewhere/config"), dir.join("elsewhere"), dir.join("home"));
        let mut hosts = vec![];
        read_hosts(&config, &base, Some(home.as_path()), 0, &mut hosts);
        assert_eq!(hosts, v(&["included", "named"]));
        let mut without = vec![];
        read_hosts(&config, &base, None, 0, &mut without);
        assert_eq!(without, v(&["named"]), "no home: such an Include names no file");
        haetty_testkit::remove_dir_all(&dir);
    }
}
