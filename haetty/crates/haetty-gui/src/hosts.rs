use std::ffi::{OsStr, OsString};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use haetty_cc::json::Json;

pub const LOST: u32 = 255;

pub const LOST_LINE: &str = "connection lost · Enter to reconnect";

const ASK_FOR: Duration = Duration::from_secs(5);

pub fn config_args() -> Vec<String> {
    haetty_proto::product::env_os("SSH_CONFIG")
        .map(|p| vec!["-F".into(), p.to_string_lossy().into_owned()])
        .unwrap_or_default()
}

pub fn on_path(name: &str) -> bool {
    let Some(path) = std::env::var_os("PATH") else { return false };
    std::env::split_paths(&path).any(|d| d.join(name).is_file() || d.join(format!("{name}.exe")).is_file())
}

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

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Resolved {
    pub hostname: String,
    pub user: String,
    pub port: u16,
    pub remote_command: bool,
}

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

pub(crate) fn on_the_callers_console(c: &mut Command) {
    #[cfg(windows)]
    crate::attach_parent_console_for_a_child();
    without_console_window(c);
}

pub(crate) fn output_within(c: Command, limit: Duration) -> Option<String> {
    let (ok, text, _) = run_within(c, limit, false)?;
    ok.then_some(text)
}

fn run_within(mut c: Command, limit: Duration, errors: bool) -> Option<(bool, String, String)> {
    without_console_window(&mut c);
    let err = if errors { Stdio::piped() } else { Stdio::null() };
    let mut child =
        haetty_core::SpawnSerial::spawn_serial(c.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(err)).ok()?;
    let mut out = child.stdout.take()?;
    let reader = std::thread::spawn(move || {
        let mut s = String::new();
        let _ = out.read_to_string(&mut s);
        s
    });
    let err_reader = child.stderr.take().map(|mut e| {
        std::thread::spawn(move || {
            let mut s = String::new();
            let _ = e.read_to_string(&mut s);
            s
        })
    });
    let t0 = Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(st)) => {
                let text = reader.join().ok()?;
                let err = err_reader.and_then(|r| r.join().ok()).unwrap_or_default();
                return Some((st.success(), text, err));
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

pub fn resolve(host: &str) -> Option<Resolved> {
    let mut c = Command::new("ssh");
    c.args(config_args()).args(["-G", "--", host]);
    output_within(c, ASK_FOR).map(|t| parse_g(&t))
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Device {
    pub name: String,
    pub dns: String,
    pub ips: Vec<String>,
    pub online: bool,
    pub ssh: bool,
    pub last_seen: Option<String>,
}

impl Device {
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

pub fn parse_tailscale(text: &str) -> Vec<Device> {
    let Ok(j) = Json::parse(text) else { return vec![] };
    let mut out: Vec<Device> = match j.get("Peer") {
        Some(Json::Obj(peers)) => peers.iter().filter_map(|(_, p)| device(p)).collect(),
        _ => vec![],
    };
    out.sort_by_key(|d| d.name.to_lowercase());
    out
}

pub fn tailscale_status() -> (Vec<Device>, Option<crate::tailnet::Tailnet>) {
    let Some(cmd) = crate::tailnet::command() else { return (vec![], None) };
    let (devices, tailnet) = status_from(&cmd);
    (devices, Some(tailnet))
}

fn status_from(cmd: &Path) -> (Vec<Device>, crate::tailnet::Tailnet) {
    let mut c = Command::new(cmd);
    c.args(["status", "--json"]);
    match run_within(c, ASK_FOR, true) {
        Some((true, t, _)) => (parse_tailscale(&t), crate::tailnet::parse(&t).unwrap_or_default()),
        Some((false, _, e)) => {
            (vec![], crate::tailnet::Tailnet { in_use: crate::tailnet::in_use(&e), ..Default::default() })
        }
        None => (vec![], Default::default()),
    }
}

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

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Host {
    pub name: String,
    pub source: Source,
    pub address: String,
    pub remote_command: bool,
    pub online: Option<bool>,
    pub tailscale_ssh: Option<bool>,
    pub last_seen: Option<String>,
    pub device: Option<String>,
    pub ts_ip: Option<String>,
}

fn address(r: &Resolved) -> String {
    let user = if r.user.is_empty() { String::new() } else { format!("{}@", r.user) };
    let port = if r.port == 22 { String::new() } else { format!(":{}", r.port) };
    format!("{user}{}{port}", r.hostname)
}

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

pub fn read_all() -> Vec<Host> {
    read_with_tailnet().0
}

pub fn read_with_tailnet() -> (Vec<Host>, Option<crate::tailnet::Tailnet>) {
    let (_, list, tailnet) = read_with_config();
    (list, tailnet)
}

pub fn read_with_config() -> (Vec<(String, Resolved)>, Vec<Host>, Option<crate::tailnet::Tailnet>) {
    let names = config_path().map(|p| config_hosts(&p)).unwrap_or_default();
    let config: Vec<(String, Resolved)> =
        names.into_iter().map(|n| (n.clone(), resolve(&n).unwrap_or_default())).collect();
    let (devices, tailnet) = tailscale_status();
    let list = merge(&config, &devices);
    (config, list, tailnet)
}

fn quote(s: &str) -> String {
    format!("'{}'", s.replace('\'', "'\\''"))
}

pub fn remote_command(dir: Option<&str>, command: Option<&str>) -> String {
    let cd = dir.map(|d| format!("cd {} && ", quote(d))).unwrap_or_default();
    let run = command.map(|c| format!(" -c {}", quote(c))).unwrap_or_default();
    format!("{cd}exec env COLORTERM=truecolor TERM_PROGRAM=haetty \"$SHELL\" -l{run}")
}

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

pub fn short(host: &str) -> &str {
    host.rsplit_once('@').map_or(host, |(_, h)| h)
}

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
        match status {
            Some(json) => {
                std::fs::create_dir_all(dir).unwrap();
                let exe = dir.join("tailscale");
                std::fs::write(dir.join("status.json"), json).unwrap();
                let script = format!("#!/bin/sh\ncat '{}'\n", dir.join("status.json").display());
                haetty_testkit::executable_script(&exe, &script);
                exe
            }
            None => refusing_tailscale(dir, SERVICE_GONE),
        }
    }

    #[cfg(unix)]
    fn refusing_tailscale(dir: &Path, message: &str) -> PathBuf {
        std::fs::create_dir_all(dir).unwrap();
        let exe = dir.join("tailscale");
        haetty_testkit::executable_script(&exe, format!("#!/bin/sh\necho '{message}' >&2\nexit 1\n"));
        exe
    }

    #[cfg(windows)]
    fn fake_tailscale(dir: &Path, status: Option<&str>) -> PathBuf {
        match status {
            Some(json) => {
                std::fs::create_dir_all(dir).unwrap();
                let exe = dir.join("tailscale.exe");
                std::fs::write(haetty_testkit::check(&exe), haetty_testkit::fake::printing_exe(json)).unwrap();
                exe
            }
            None => refusing_tailscale(dir, SERVICE_GONE),
        }
    }

    #[cfg(windows)]
    fn refusing_tailscale(dir: &Path, message: &str) -> PathBuf {
        std::fs::create_dir_all(dir).unwrap();
        let exe = dir.join("tailscale.exe");
        std::fs::write(haetty_testkit::check(&exe), haetty_testkit::fake::failing_exe(&format!("{message}\n")))
            .unwrap();
        exe
    }

    #[cfg(unix)]
    fn args_tailscale(dir: &Path) -> (PathBuf, PathBuf) {
        std::fs::create_dir_all(dir).unwrap();
        let (exe, args) = (dir.join("tailscale"), dir.join("tailscale.args"));
        haetty_testkit::executable_script(&exe, format!("#!/bin/sh\nprintf '%s\\n' \"$@\" > '{}'\n", args.display()));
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
    fn a_service_used_by_another_account_says_so_and_a_stopped_one_still_says_not_running() {
        let d = haetty_testkit::run_dir("hosts-tailscale-in-use");
        let busy = refusing_tailscale(&d.join("bin-busy"), "Tailscale already in use by someone, pid 4");
        let (devices, t) = status_from(&busy);
        assert!(devices.is_empty() && t.backend.is_empty(), "{devices:?} {t:?}");
        assert_eq!(crate::tailnet::state_line(&t), "tailscale: in use by another account");
        let other = refusing_tailscale(&d.join("bin-other"), "some other failure");
        let (_, t) = status_from(&other);
        assert!(crate::tailnet::state_line(&t).contains("not running"), "{}", crate::tailnet::state_line(&t));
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

    use haetty_testkit::source::{product, product_of};

    fn body(src: &str, start: &str) -> String {
        let src = product(src);
        let i = src.find(start).unwrap_or_else(|| panic!("no {start}"));
        let end = src[i..].find("\n}\n").unwrap_or_else(|| panic!("no end of {start}"));
        src[i..i + end].to_string()
    }

    #[test]
    fn every_path_out_of_this_machine_reads_the_daemon_through_the_observer() {
        let paths = [
            ("mcp.rs", product(include_str!("mcp.rs"))),
            ("wait.rs", product(include_str!("wait.rs"))),
            ("hosts.rs", product(include_str!("hosts.rs"))),
            ("hostview.rs", product(include_str!("hostview.rs"))),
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
        assert!(product(include_str!("cli.rs")).contains("ObserverClient::connect(&ep, cmd)"));

        let local = ["cli.rs", "convos.rs", "coord.rs"];
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
        let mut found = vec![];
        for e in std::fs::read_dir(&dir).unwrap().flatten() {
            let name = e.file_name().to_string_lossy().into_owned();
            if !name.ends_with(".rs") {
                continue;
            }
            if product_of(&e.path()).contains("Role::Observe") {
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

    fn without_test_modules(src: &str) -> String {
        let src = src.replace("\r\n", "\n");
        let (mut code, mut lines) = (String::new(), src.lines().peekable());
        while let Some(line) = lines.next() {
            let of_tests = line == "#[cfg(test)]" || line.starts_with("#[cfg(all(test");
            let module = lines.peek().is_some_and(|l| {
                let l = l.strip_prefix("pub(crate) ").unwrap_or(l);
                l.starts_with("mod ") && l.ends_with('{')
            });
            if of_tests && module {
                assert!(lines.any(|l| l == "}"), "a test module without its closing brace");
                continue;
            }
            code.push_str(line);
            code.push('\n');
        }
        code
    }

    #[test]
    fn code_between_and_after_test_modules_is_read_and_so_is_a_file_with_windows_line_ends() {
        let src =
            "a\n#[cfg(test)]\nmod tests {\n    b\n}\nc\n#[cfg(all(test, windows))]\npub(crate) mod more {\n    d\n}\n\
                   #[cfg(test)]\nmod e;\n";
        assert_eq!(without_test_modules(src), "a\nc\n#[cfg(test)]\nmod e;\n");
        assert_eq!(without_test_modules(&src.replace('\n', "\r\n")), without_test_modules(src));
    }

    fn sources(dir: &std::path::Path, found: &mut Vec<std::path::PathBuf>) {
        for e in std::fs::read_dir(dir).unwrap().flatten() {
            let path = e.path();
            if path.is_dir() {
                sources(&path, found);
            } else if path.extension().is_some_and(|x| x == "rs") {
                found.push(path);
            }
        }
    }

    fn crate_sources() -> Vec<(String, String)> {
        let crates = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
        let mut files = vec![];
        for e in std::fs::read_dir(crates).unwrap().flatten() {
            let (src, name) = (e.path().join("src"), e.file_name().to_string_lossy().into_owned());
            if name == "haetty-testkit" || !src.is_dir() {
                continue;
            }
            let mut found = vec![];
            sources(&src, &mut found);
            for path in found {
                let file = path.strip_prefix(&src).unwrap().to_string_lossy().replace('\\', "/");
                let file = if name == "haetty-gui" { file } else { format!("{name}/{file}") };
                files.push((file, std::fs::read_to_string(path).unwrap()));
            }
        }
        files
    }

    #[test]
    fn a_git_haetty_starts_answers_in_english() {
        let other = [("refstrip.rs", "git"), ("haetty-cc/gitview.rs", "git_env"), ("githubs.rs", "run")];
        let (mut seen, mut missing) = (vec![], vec![]);
        for (file, text) in crate_sources() {
            let production = without_test_modules(&text);
            let lines: Vec<&str> = production.lines().collect();
            let starts: Vec<usize> = (0..lines.len()).filter(|&i| fn_name(lines[i]).is_some()).collect();
            for (k, &start) in starts.iter().enumerate() {
                let name = fn_name(lines[start]).unwrap();
                let body = lines[start..starts.get(k + 1).copied().unwrap_or(lines.len())].join("\n");
                let known = other.iter().find(|(f, n)| *f == file && *n == name);
                if !body.contains("Command::new(\"git\")") && known.is_none() {
                    continue;
                }
                seen.extend(known.copied());
                if !body.contains("english(") && (file.as_str(), name) != other[0] {
                    missing.push(format!("{file}: fn {name}"));
                }
            }
        }
        assert!(
            missing.is_empty(),
            "haetty reads what this git, gh or glab says, and it says it in the person's language: start it through \
             haetty_cc::english::english: {missing:#?}"
        );
        for known in &other {
            assert!(seen.contains(known), "{known:?} was not read");
        }
    }

    #[test]
    fn a_program_haetty_starts_gets_no_console_window_or_has_a_reason_here() {
        let not_hidden = [
            ("app.rs", "notify", "notify-send, Linux only"),
            ("coord.rs", "window_command", "haetty.exe, a program with a window of its own"),
            ("githubs.rs", "end", "kill, Unix only: the process group of a gh or glab past its time limit"),
            ("links.rs", "open", "the program the tests name in HAETTY_LINK_OPENER"),
            ("links.rs", "open_default", "xdg-open, not on Windows"),
            ("refstrip.rs", "git", "a test fixture of the reference frames, never in a build"),
            ("remote.rs", "bridge_command", "remote::check hides it; the window starts it on a console of its own"),
            ("tailnet_setup.rs", "run_systemctl", "systemctl, Linux only: the command returns before it on Windows"),
            ("titlebar.rs", "run", "Linux only"),
            ("updater.rs", "start_with_my_arguments", "haetty.exe, a program with a window of its own"),
            ("updater.rs", "relaunch", "haetty.exe, a program with a window of its own"),
            ("updater.rs", "restart_after_close", "haetty.exe, a program with a window of its own"),
            ("keychain/scan.rs", "scan", "keychain::scan::hidden gives it CREATE_NO_WINDOW"),
            ("sudo/run.rs", "system_ssh", "keychain::scan::hidden gives it CREATE_NO_WINDOW"),
            ("sudo/run.rs", "ssh", "a test's stand-in for ssh: the file is built for tests only"),
            (
                "sudo/run.rs",
                "a_value_that_is_not_one_line_or_a_program_that_does_not_start_writes_nothing",
                "a test: the program it names does not exist",
            ),
            (
                "sudo/run.rs",
                "a_native_program_receives_every_argument_as_it_was_built",
                "a test: the test kit's echo program, on the test's own console",
            ),
            ("haetty-cc/proxy.rs", "main", "the real claude, on the console of the tab that called it"),
            ("haetty-daemon/desktop/testx.rs", "start", "Xvfb, Linux only, for tests"),
            ("haetty-daemon/desktop/testx.rs", "drop", "kill, Linux only, for tests"),
            ("haetty-headless/shim.rs", "main", "a console program: its child gets the same console"),
            ("haetty-proto/client.rs", "daemon_command", "start_daemon gives it DETACHED_PROCESS: no console at all"),
            ("haetty-vtdiff/refs.rs", "new", "the reference helper of a development tool"),
        ];
        let files = crate_sources();
        for known in ["app.rs", "haetty-update/flow.rs", "haetty-cc/gitview.rs"] {
            assert!(files.iter().any(|(f, _)| f == known), "{known} was not read");
        }
        let (mut named, mut shown) = (vec![], vec![]);
        for (file, text) in &files {
            let production = without_test_modules(text);
            let lines: Vec<&str> = production.lines().collect();
            for (i, line) in lines.iter().enumerate() {
                if !line.contains("Command::new(") || line.trim_start().starts_with("//") {
                    continue;
                }
                let start = (0..=i).rev().find(|&j| fn_name(lines[j]).is_some()).expect("a function around it");
                let name = fn_name(lines[start]).unwrap();
                let end = (i + 1..lines.len()).find(|&j| fn_name(lines[j]).is_some()).unwrap_or(lines.len());
                let body = lines[start..end].join("\n");
                if body.contains("without_console_window(")
                    || body.contains("on_the_callers_console(")
                    || body.contains("output_within(")
                    || body.contains("run_within(")
                    || body.contains("creation_flags(CREATE_NO_WINDOW)")
                {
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
