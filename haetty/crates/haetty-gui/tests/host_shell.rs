mod common;

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use common::{bin, endpoint};

const WINDOWS_HOSTS: [(&str, &str); 2] = [("win-c", "cmd"), ("win-p", "powershell")];
const OTHER_HOSTS: [&str; 2] = ["lin-s", "lin-d"];
const CONFIG: &str = "ssh-host.win-c.daemon = yes\nssh-host.win-c.shell = cmd\n\
                      ssh-host.win-p.daemon = yes\nssh-host.win-p.shell = powershell\n\
                      ssh-host.lin-s.daemon = yes\nssh-host.lin-s.shell = posix\n\
                      ssh-host.lin-d.daemon = yes\n";

#[cfg(windows)]
fn fake_ssh(dir: &Path) -> PathBuf {
    haetty_testkit::fake::args_recording(&dir.join("ssh.exe"))
}

#[cfg(unix)]
fn fake_ssh(dir: &Path) -> PathBuf {
    use std::os::unix::fs::PermissionsExt;
    let ssh = dir.join("ssh");
    std::fs::create_dir_all(dir).unwrap();
    std::fs::write(&ssh, "#!/bin/sh\nprintf '%s\\n' \"$@\" > \"$0.args\"\n").unwrap();
    std::fs::set_permissions(&ssh, std::fs::Permissions::from_mode(0o755)).unwrap();
    dir.join("ssh.args")
}

fn system_folders() -> Vec<PathBuf> {
    if cfg!(windows) {
        vec![PathBuf::from(std::env::var_os("SystemRoot").unwrap()).join("System32")]
    } else {
        vec!["/usr/bin".into(), "/bin".into()]
    }
}

fn routes(host: &str, summary: &Path) -> Vec<(&'static str, Vec<String>)> {
    let words = |w: &[&str]| w.iter().map(|s| s.to_string()).collect::<Vec<_>>();
    let summary = summary.to_str().unwrap();
    let any = format!("any:{host}");
    vec![
        ("task new", words(&["task", "new", "--title", "x", "--repo", "/srv/r", "--host", host])),
        ("handoff", words(&["handoff", "--summary", summary, "--to", "worktree", "--repo", "/srv/r", "--host", host])),
        ("wait worker", words(&["wait", "worker", "t1", "--timeout", "5", "--host", host])),
        ("the choice of a host", words(&["task", "new", "--title", "x", "--repo", "/srv/r", "--host", &any])),
    ]
}

struct Ran {
    code: Option<i32>,
    text: String,
    sent: Option<String>,
}

struct Place {
    dir: PathBuf,
    args: PathBuf,
    summary: PathBuf,
}

impl Place {
    fn new(name: &str) -> Place {
        let dir = haetty_testkit::run_dir(name);
        let args = fake_ssh(&dir.join("bin"));
        std::fs::create_dir_all(dir.join("cfg")).unwrap();
        std::fs::write(dir.join("cfg").join("config"), CONFIG).unwrap();
        std::fs::write(dir.join("ssh_config"), "").unwrap();
        let summary = dir.join("summary.md");
        std::fs::write(&summary, "what is left\n").unwrap();
        Place { dir, args, summary }
    }

    fn run(&self, args: &[String]) -> Ran {
        let _ = std::fs::remove_file(&self.args);
        let mut path = vec![self.dir.join("bin")];
        path.extend(system_folders());
        let mut c = Command::new(bin());
        c.args(args)
            .env_remove("HAETTY_SESSION_ID")
            .env("HAETTY_INSTANCE", "dev")
            .env("HAETTY_SOCKET", &endpoint(&self.dir, "host-shell").0)
            .env("HAETTY_STATE_DIR", self.dir.join("state"))
            .env("HAETTY_CONFIG_DIR", self.dir.join("cfg"))
            .env("HAETTY_SSH_CONFIG", self.dir.join("ssh_config"))
            .env("PATH", std::env::join_paths(path).unwrap())
            .current_dir(&self.dir)
            .stdin(Stdio::null());
        #[cfg(windows)]
        std::os::windows::process::CommandExt::creation_flags(&mut c, common::CREATE_NO_WINDOW);
        let out = c.output().unwrap();
        let text = format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
        Ran { code: out.status.code(), text, sent: std::fs::read_to_string(&self.args).ok() }
    }
}

#[test]
fn a_host_set_as_windows_is_refused_before_ssh_on_every_way_to_send_work() {
    let p = Place::new("host-shell-windows");
    let mut wrong = vec![];
    for (host, shell) in WINDOWS_HOSTS {
        for (what, args) in routes(host, &p.summary) {
            let r = p.run(&args);
            let named = format!("set as a Windows host (ssh-host.{host}.shell = {shell})");
            if r.sent.is_some() || r.code != Some(1) || !r.text.contains(&named) || r.text.trim().lines().count() != 1 {
                wrong.push(format!("{what} to {host}: exit {:?}, said {:?}, ssh got {:?}", r.code, r.text, r.sent));
            }
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
    haetty_testkit::remove_dir_all(&p.dir);
}

#[test]
fn a_host_with_a_posix_shell_or_none_set_is_still_asked_over_ssh() {
    let p = Place::new("host-shell-posix");
    for host in OTHER_HOSTS {
        for (what, args) in routes(host, &p.summary) {
            let r = p.run(&args);
            let sent = r.sent.unwrap_or_default();
            assert!(
                sent.contains(&format!("--\n{host}\n")) && sent.contains("h=\"$HOME/.local/bin/haetty\""),
                "{what} to {host}: ssh got {sent:?}; said {:?}",
                r.text
            );
            assert_eq!(r.code, Some(1), "{what} to {host}: the fake answers nothing: {:?}", r.text);
            assert!(!r.text.contains("Windows host"), "{what} to {host}: {:?}", r.text);
        }
    }
    haetty_testkit::remove_dir_all(&p.dir);
}
