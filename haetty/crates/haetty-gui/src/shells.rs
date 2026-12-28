use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

use crate::newtab::Shell;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Os {
    Linux,
    Macos,
    Windows,
}

impl Os {
    pub fn this() -> Os {
        if cfg!(windows) {
            Os::Windows
        } else if cfg!(target_os = "macos") {
            Os::Macos
        } else {
            Os::Linux
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Found {
    pub name: String,
    pub title: String,
    pub shell: Shell,
    pub default: bool,
}

pub trait Facts {
    fn env(&self, name: &str) -> Option<String>;
    fn read(&self, path: &str) -> Option<String>;
    fn is_file(&self, path: &str) -> bool;
    fn canonical(&self, path: &str) -> Option<String>;
    fn which(&self, name: &str) -> Option<String>;
    fn run(&self, program: &str, args: &[&str], limit: Duration) -> Option<Vec<u8>>;
}

pub const COMMON: [&str; 10] = ["bash", "zsh", "fish", "nu", "pwsh", "dash", "ksh", "tcsh", "xonsh", "elvish"];

const NOT_SHELLS: [&str; 6] = ["nologin", "false", "true", "git-shell", "screen", "tmux"];

pub fn slug(text: &str) -> String {
    let s: String = text
        .trim()
        .chars()
        .map(|c| match c.to_ascii_lowercase() {
            c if c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-') => c,
            _ => '-',
        })
        .collect();
    s.trim_matches('-').to_string()
}

pub fn valid_name(name: &str) -> bool {
    !name.is_empty() && name.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-'))
}

fn base_name(path: &str) -> &str {
    path.rsplit(['/', '\\']).next().unwrap_or(path)
}

fn unique_name(name: &str, taken: &[Found]) -> String {
    let base = if name.is_empty() { "shell".to_string() } else { name.to_string() };
    let mut candidate = base.clone();
    let mut n = 2;
    while taken.iter().any(|f| f.name == candidate) {
        candidate = format!("{base}-{n}");
        n += 1;
    }
    candidate
}

pub fn detect(os: Os, facts: &dyn Facts) -> Vec<Found> {
    match os {
        Os::Linux | Os::Macos => unix_shells(facts),
        Os::Windows => {
            let mut all = vec![windows_cmd(facts)];
            for f in crate::shells_windows::windows_extra(facts) {
                let name = unique_name(&f.name, &all);
                all.push(Found { name, ..f });
            }
            mark_windows_default(&mut all, facts);
            all
        }
    }
}

fn mark_windows_default(all: &mut [Found], facts: &dyn Facts) {
    let powershell = facts.which(crate::newtab::WINDOWS_POWERSHELL).is_some()
        && all.iter().any(|f| f.name == crate::shells_windows::POWERSHELL);
    for f in all.iter_mut() {
        f.default = if powershell { f.name == crate::shells_windows::POWERSHELL } else { f.name == "cmd" };
    }
}

fn windows_cmd(facts: &dyn Facts) -> Found {
    let comspec = facts.env("COMSPEC").filter(|c| !c.trim().is_empty()).unwrap_or_else(|| "cmd.exe".into());
    Found { name: "cmd".into(), title: "Command Prompt".into(), shell: Shell::new(comspec), default: false }
}

fn unix_shells(facts: &dyn Facts) -> Vec<Found> {
    let login = facts.env("SHELL").filter(|s| !s.trim().is_empty());
    let mut paths: Vec<String> = login.iter().cloned().collect();
    paths.extend(COMMON.iter().filter_map(|n| facts.which(n)));
    if let Some(text) = facts.read("/etc/shells") {
        paths.extend(text.lines().map(str::trim).filter(|l| l.starts_with('/')).map(str::to_string));
    }
    let login_id = login.as_deref().map(|l| facts.canonical(l).unwrap_or_else(|| l.to_string()));
    let mut out: Vec<Found> = vec![];
    let mut seen: Vec<String> = vec![];
    for path in paths {
        let base = base_name(&path);
        if NOT_SHELLS.contains(&base) || !facts.is_file(&path) {
            continue;
        }
        let id = facts.canonical(&path).unwrap_or_else(|| path.clone());
        if seen.contains(&id) {
            continue;
        }
        seen.push(id.clone());
        let name = unique_name(&slug(base), &out);
        out.push(Found {
            title: name.clone(),
            name,
            shell: Shell::new(path),
            default: login_id.as_deref() == Some(id.as_str()),
        });
    }
    out
}

pub struct System;

impl Facts for System {
    fn env(&self, name: &str) -> Option<String> {
        std::env::var_os(name).map(|v| v.to_string_lossy().into_owned())
    }

    fn read(&self, path: &str) -> Option<String> {
        std::fs::read_to_string(path).ok()
    }

    fn is_file(&self, path: &str) -> bool {
        std::path::Path::new(path).is_file()
    }

    fn canonical(&self, path: &str) -> Option<String> {
        std::fs::canonicalize(path).ok().map(|p| strip_verbatim(&p.to_string_lossy()))
    }

    fn which(&self, name: &str) -> Option<String> {
        let path = std::env::var_os("PATH")?;
        let extensions: &[&str] = if cfg!(windows) { &["exe", "cmd", "bat"] } else { &[] };
        std::env::split_paths(&path).find_map(|dir| {
            let plain = dir.join(name);
            let found = if plain.is_file() {
                Some(plain)
            } else {
                extensions.iter().map(|e| dir.join(format!("{name}.{e}"))).find(|p| p.is_file())
            };
            found.map(|p| p.to_string_lossy().into_owned())
        })
    }

    fn run(&self, program: &str, args: &[&str], limit: Duration) -> Option<Vec<u8>> {
        use std::io::Read;
        let mut command = std::process::Command::new(program);
        command
            .args(args)
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::null());
        crate::hosts::without_console_window(&mut command);
        let started = Instant::now();
        let mut child = haetty_core::SpawnSerial::spawn_serial(&mut command).ok()?;
        let out = child.stdout.take()?;
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let mut bytes = vec![];
            let _ = out.take(RUN_OUTPUT_MAX).read_to_end(&mut bytes);
            let _ = tx.send(bytes);
        });
        let Ok(bytes) = rx.recv_timeout(limit) else {
            let _ = child.kill();
            let _ = child.wait();
            return None;
        };
        loop {
            match child.try_wait() {
                Ok(Some(status)) => return status.success().then_some(bytes),
                Ok(None) if started.elapsed() < limit => std::thread::sleep(Duration::from_millis(10)),
                _ => {
                    let _ = child.kill();
                    let _ = child.wait();
                    return None;
                }
            }
        }
    }
}

const RUN_OUTPUT_MAX: u64 = 1 << 20;

pub fn strip_verbatim(path: &str) -> String {
    if let Some(rest) = path.strip_prefix(r"\\?\UNC\") {
        format!(r"\\{rest}")
    } else if let Some(rest) = path.strip_prefix(r"\\?\") {
        rest.to_string()
    } else {
        path.to_string()
    }
}

#[derive(Default)]
struct Shared {
    found: Vec<Found>,
    running: bool,
    done: bool,
}

#[derive(Clone)]
pub struct Finder {
    shared: Arc<(Mutex<Shared>, Condvar)>,
}

impl Finder {
    pub fn start() -> Finder {
        let f = Finder { shared: Arc::new((Mutex::new(Shared::default()), Condvar::new())) };
        f.refresh();
        f
    }

    pub fn refresh(&self) {
        {
            let mut s = self.shared.0.lock().unwrap_or_else(|e| e.into_inner());
            if s.running {
                return;
            }
            s.running = true;
        }
        let shared = self.shared.clone();
        let spawned = std::thread::Builder::new().name("shells".into()).spawn(move || {
            let found = detect(Os::this(), &System);
            let mut s = shared.0.lock().unwrap_or_else(|e| e.into_inner());
            s.found = found;
            s.running = false;
            s.done = true;
            shared.1.notify_all();
        });
        if spawned.is_err() {
            let mut s = self.shared.0.lock().unwrap_or_else(|e| e.into_inner());
            s.running = false;
            s.done = true;
        }
    }

    pub fn found(&self, wait: Duration) -> Vec<Found> {
        let end = Instant::now() + wait;
        let mut s = self.shared.0.lock().unwrap_or_else(|e| e.into_inner());
        while !s.done {
            let left = end.saturating_duration_since(Instant::now());
            if left.is_zero() {
                break;
            }
            s = self.shared.1.wait_timeout(s, left).unwrap_or_else(|e| e.into_inner()).0;
        }
        s.found.clone()
    }

    pub fn ready(&self) -> bool {
        self.shared.0.lock().unwrap_or_else(|e| e.into_inner()).done
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    #[derive(Default)]
    struct Fake {
        env: HashMap<&'static str, &'static str>,
        files: HashMap<&'static str, &'static str>,
        links: HashMap<&'static str, &'static str>,
        path: Vec<(&'static str, &'static str)>,
    }

    impl Facts for Fake {
        fn env(&self, name: &str) -> Option<String> {
            self.env.get(name).map(|v| v.to_string())
        }
        fn read(&self, path: &str) -> Option<String> {
            self.files.get(path).map(|v| v.to_string())
        }
        fn is_file(&self, path: &str) -> bool {
            self.files.contains_key(self.links.get(path).copied().unwrap_or(path)) || self.files.contains_key(path)
        }
        fn canonical(&self, path: &str) -> Option<String> {
            self.is_file(path).then(|| self.links.get(path).copied().unwrap_or(path).to_string())
        }
        fn which(&self, name: &str) -> Option<String> {
            self.path.iter().find(|(n, _)| *n == name).map(|(_, p)| p.to_string())
        }
        fn run(&self, _: &str, _: &[&str], _: Duration) -> Option<Vec<u8>> {
            None
        }
    }

    fn names(v: &[Found]) -> Vec<&str> {
        v.iter().map(|f| f.name.as_str()).collect()
    }

    fn linux() -> Fake {
        Fake {
            env: HashMap::from([("SHELL", "/usr/bin/zsh")]),
            files: HashMap::from([
                ("/etc/shells", "# /etc/shells\n/bin/sh\n/bin/bash\n/usr/bin/bash\n/bin/zsh\n/usr/bin/zsh\n/usr/bin/fish\n/usr/sbin/nologin\n/usr/bin/screen\n/bin/gone\n\n"),
                ("/usr/bin/bash", ""),
                ("/usr/bin/zsh", ""),
                ("/usr/bin/fish", ""),
                ("/usr/bin/dash", ""),
                ("/usr/sbin/nologin", ""),
                ("/usr/bin/screen", ""),
                ("/usr/local/bin/nu", ""),
            ]),
            links: HashMap::from([
                ("/bin/bash", "/usr/bin/bash"),
                ("/bin/zsh", "/usr/bin/zsh"),
                ("/bin/sh", "/usr/bin/dash"),
            ]),
            path: vec![("bash", "/usr/bin/bash"), ("zsh", "/usr/bin/zsh"), ("fish", "/usr/bin/fish"), ("nu", "/usr/local/bin/nu")],
        }
    }

    #[test]
    fn linux_lists_the_login_shell_first_and_each_file_once() {
        let found = detect(Os::Linux, &linux());
        assert_eq!(names(&found), ["zsh", "bash", "fish", "nu", "sh"], "{found:?}");
        assert_eq!(found.iter().filter(|f| f.default).map(|f| f.name.as_str()).collect::<Vec<_>>(), ["zsh"]);
        assert_eq!(found[0].shell, Shell::new("/usr/bin/zsh"), "the login shell as $SHELL names it");
        assert_eq!(found[1].shell, Shell::new("/usr/bin/bash"), "the PATH's file, not /bin/bash too");
        assert_eq!(found[4].shell, Shell::new("/bin/sh"), "a file only /etc/shells names");
    }

    #[test]
    fn linux_without_shells_file_or_login_shell_still_finds_the_path() {
        let mut f = linux();
        f.files.remove("/etc/shells");
        f.env.clear();
        let found = detect(Os::Linux, &f);
        assert_eq!(names(&found), ["bash", "zsh", "fish", "nu"]);
        assert!(found.iter().all(|s| !s.default), "no $SHELL, no login shell");
        assert!(detect(Os::Linux, &Fake::default()).is_empty());
    }

    #[test]
    fn the_login_shell_is_marked_whichever_path_names_it() {
        let mut f = linux();
        f.env.insert("SHELL", "/bin/bash");
        let found = detect(Os::Linux, &f);
        assert_eq!(names(&found)[0], "bash");
        assert!(found[0].default);
        assert_eq!(found.iter().filter(|s| s.default).count(), 1);
        f.env.insert("SHELL", "/no/such/shell");
        let found = detect(Os::Linux, &f);
        assert!(found.iter().all(|s| !s.default), "a login shell that is no file is not listed");
    }

    #[test]
    fn two_files_with_one_name_get_numbered_names() {
        let mut f = linux();
        f.files.insert("/opt/homebrew/bin/bash", "");
        f.files.insert("/etc/shells", "/usr/bin/bash\n/opt/homebrew/bin/bash\n");
        let found = detect(Os::Linux, &f);
        let bashes: Vec<_> = found.iter().filter(|s| s.name.starts_with("bash")).map(|s| s.name.as_str()).collect();
        assert_eq!(bashes, ["bash", "bash-2"]);
        assert_eq!(found.iter().find(|s| s.name == "bash-2").unwrap().shell, Shell::new("/opt/homebrew/bin/bash"));
    }

    #[test]
    fn macos_reads_the_same_sources() {
        let f = Fake {
            env: HashMap::from([("SHELL", "/bin/zsh")]),
            files: HashMap::from([
                ("/etc/shells", "/bin/bash\n/bin/csh\n/bin/dash\n/bin/ksh\n/bin/sh\n/bin/tcsh\n/bin/zsh\n"),
                ("/bin/bash", ""),
                ("/bin/csh", ""),
                ("/bin/dash", ""),
                ("/bin/ksh", ""),
                ("/bin/sh", ""),
                ("/bin/tcsh", ""),
                ("/bin/zsh", ""),
                ("/opt/homebrew/bin/fish", ""),
            ]),
            links: HashMap::new(),
            path: vec![("bash", "/bin/bash"), ("zsh", "/bin/zsh"), ("fish", "/opt/homebrew/bin/fish")],
        };
        let found = detect(Os::Macos, &f);
        assert_eq!(names(&found), ["zsh", "bash", "fish", "csh", "dash", "ksh", "sh", "tcsh"], "{found:?}");
        assert!(found[0].default && found.iter().filter(|s| s.default).count() == 1);
    }

    #[test]
    fn windows_lists_cmd_from_comspec_and_nothing_else_on_a_bare_pc() {
        let mut f = Fake::default();
        f.env.insert("COMSPEC", r"C:\Windows\System32\cmd.exe");
        let found = detect(Os::Windows, &f);
        assert_eq!(
            found,
            vec![Found {
                name: "cmd".into(),
                title: "Command Prompt".into(),
                shell: Shell::new(r"C:\Windows\System32\cmd.exe"),
                default: true
            }]
        );
        f.env.clear();
        assert_eq!(detect(Os::Windows, &f)[0].shell, Shell::new("cmd.exe"));
        f.env.insert("COMSPEC", "  ");
        assert_eq!(detect(Os::Windows, &f)[0].shell, Shell::new("cmd.exe"), "a blank COMSPEC is none");
    }

    #[test]
    fn verbatim_prefixes_are_stripped_so_one_file_is_one_profile() {
        assert_eq!(strip_verbatim(r"\\?\C:\Windows\System32\cmd.exe"), r"C:\Windows\System32\cmd.exe");
        assert_eq!(strip_verbatim(r"\\?\UNC\host\share\sh.exe"), r"\\host\share\sh.exe");
        assert_eq!(strip_verbatim("/usr/bin/zsh"), "/usr/bin/zsh");
        assert_eq!(strip_verbatim(r"C:\a"), r"C:\a");
    }

    #[cfg(unix)]
    #[test]
    fn run_returns_the_output_of_a_command_that_succeeds_and_nothing_else() {
        let limit = Duration::from_millis(300);
        assert_eq!(System.run("echo", &["hi"], Duration::from_secs(10)), Some(b"hi\n".to_vec()));
        assert_eq!(System.run("false", &[], Duration::from_secs(10)), None);
        assert_eq!(System.run("haetty-no-such-program", &[], limit), None);
        let started = Instant::now();
        assert_eq!(System.run("sleep", &["30"], limit), None);
        assert!(started.elapsed() < Duration::from_secs(10), "a command that does not end is killed at the limit");
    }

    #[cfg(windows)]
    #[test]
    fn run_returns_the_output_of_a_command_that_succeeds_and_nothing_else() {
        let limit = Duration::from_millis(500);
        assert_eq!(System.run("cmd", &["/c", "echo hi"], Duration::from_secs(10)), Some(b"hi\r\n".to_vec()));
        assert_eq!(System.run("cmd", &["/c", "exit 3"], Duration::from_secs(10)), None);
        assert_eq!(System.run("haetty-no-such-program", &[], limit), None);
        let started = Instant::now();
        assert_eq!(System.run("ping", &["-n", "30", "127.0.0.1"], limit), None);
        assert!(started.elapsed() < Duration::from_secs(10));
    }

    #[test]
    fn names_are_plain_and_unique() {
        assert_eq!(slug("Ubuntu-22.04"), "ubuntu-22.04");
        assert_eq!(slug("Git Bash"), "git-bash");
        assert_eq!(slug(" (x) "), "x");
        assert!(valid_name("wsl-ubuntu_2.1") && !valid_name("a b") && !valid_name("") && !valid_name("a=b"));
        let taken = vec![Found { name: "x".into(), title: "x".into(), shell: Shell::new("x"), default: false }];
        assert_eq!(unique_name("x", &taken), "x-2");
        assert_eq!(unique_name("", &[]), "shell");
    }

    #[test]
    fn the_finder_answers_within_the_time_it_is_given() {
        let f = Finder::start();
        let found = f.found(Duration::from_secs(10));
        assert!(f.ready());
        assert_eq!(found, f.found(Duration::ZERO));
        f.refresh();
        f.found(Duration::from_secs(10));
        assert!(f.ready());
    }
}
