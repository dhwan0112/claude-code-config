//! The local side of `haetty bridge` (design/14 §14.4, stage R1): the `ssh` command that starts it on a host, refused
//! unless the person wrote `ssh-host.NAME.daemon = yes` (decision 17), and `haetty remote check HOST`.

use std::process::Command;
use std::time::Duration;

use haetty_proto::client::Spawned;
use haetty_proto::ObserverClient;

use crate::config::{RemoteShell, SshHost};

/// What ssh runs on the host: the haetty a remote install links (`~/.local/bin`, not always on a non-interactive
/// `PATH`), else the one on `PATH`, without a display: a haetty older than 0.8.0 has no `bridge` and would take the
/// word for a program to open a window for (with X forwarding, on this screen); without a display it ends at once.
/// POSIX shell words; a Windows login shell: [`remote_bridge_in`]; a fish login shell is not served.
pub fn remote_bridge(observe: bool) -> String {
    let opt = if observe { " --observe" } else { "" };
    format!(
        "h=\"$HOME/.local/bin/haetty\"; [ -x \"$h\" ] || h=haetty; exec env -u DISPLAY -u WAYLAND_DISPLAY \"$h\" bridge{opt}"
    )
}

/// [`remote_bridge`]'s words for a host whose login shell is `shell`. A Windows host (Windows' own OpenSSH server runs
/// the command through its `DefaultShell`, `cmd.exe` unless set) gets the same choice in its shell's words: the
/// haetty that `tools\install-stable.ps1` installs (`%LOCALAPPDATA%\Programs\haetty\current`), else the one on
/// `PATH`.
pub fn remote_bridge_in(shell: RemoteShell, observe: bool) -> String {
    let opt = if observe { " --observe" } else { "" };
    match shell {
        RemoteShell::Posix => remote_bridge(observe),
        RemoteShell::Cmd => format!(
            "if exist \"{WINDOWS_INSTALL_CMD}\" (\"{WINDOWS_INSTALL_CMD}\" bridge{opt}) else (haetty bridge{opt})"
        ),
        RemoteShell::PowerShell => format!(
            "$h = 'haetty'; if ($env:LOCALAPPDATA) {{ $i = $env:LOCALAPPDATA + '\\{WINDOWS_INSTALL_UNDER_LOCALAPPDATA}'; \
             if (Test-Path -LiteralPath $i) {{ $h = $i }} }}; & $h bridge{opt}; exit $LASTEXITCODE"
        ),
    }
}

const WINDOWS_INSTALL_UNDER_LOCALAPPDATA: &str = r"Programs\haetty\current\haetty.exe";
const WINDOWS_INSTALL_CMD: &str = r"%LOCALAPPDATA%\Programs\haetty\current\haetty.exe";

/// `ssh [haetty's config arguments] -T -- HOST <remote_bridge_in>`; refused, with the reason, on a host whose
/// `ssh-host.NAME.daemon` is not `yes` and on one whose ssh config sets a `RemoteCommand` (ssh would refuse both).
pub fn bridge_command(
    host: &str,
    set: &SshHost,
    observe: bool,
    config_remote_command: bool,
) -> Result<Command, String> {
    if !set.daemon {
        return Err(format!(
            "{host}: haetty starts nothing there (only on a host with `ssh-host.{host}.daemon = yes` in the config file)"
        ));
    }
    if config_remote_command {
        return Err(format!("{host}: its ssh config sets a RemoteCommand, so ssh cannot run haetty bridge there"));
    }
    let mut c = Command::new("ssh");
    c.args(crate::hosts::config_args()).args(["-T", "--", host]).arg(remote_bridge_in(set.shell, observe));
    Ok(c)
}

/// How long [`check`] waits for the remote daemon's answer when ssh has no console window: a question of ssh's (a
/// passphrase, a password, a new host key) would wait there for ever.
const WITHOUT_WINDOW_FOR: Duration = Duration::from_secs(30);

/// `haetty remote check HOST`: through the bridge as an observer, the remote daemon's protocol and its sessions.
pub fn check(host: &str, set: &SshHost) -> (String, i32) {
    if let Err(e) = bridge_command(host, set, true, false) {
        return (e, 2);
    }
    let rc = crate::hosts::resolve(host).is_some_and(|r| r.remote_command);
    let mut cmd = match bridge_command(host, set, true, rc) {
        Ok(c) => c,
        Err(e) => return (e, 2),
    };
    let hidden = crate::hosts::without_console_window(&mut cmd);
    let sp = match Spawned::start(cmd) {
        Ok(s) => s,
        Err(e) => return (format!("{host}: ssh: {e}"), 1),
    };
    let stream = match sp.stream.try_clone() {
        Ok(s) => s,
        Err(e) => return (format!("{host}: {e}"), 1),
    };
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let answer = ObserverClient::over(stream, "remote-check").map(|mut o| {
            let sessions = o.sessions();
            (o.daemon_pid, sessions)
        });
        let _ = tx.send(answer);
    });
    let answer = if hidden { rx.recv_timeout(WITHOUT_WINDOW_FOR).ok() } else { rx.recv().ok() };
    let Some(answer) = answer else {
        sp.stream.shutdown();
        if !hidden {
            return (format!("{host}: the check ended without an answer"), 1);
        }
        return (
            format!(
                "{host}: no answer within {} s; ssh runs without a window here, so a question of its own (a passphrase, \
                 a password, a new host key) cannot be answered: connect once with `ssh {host}` in a terminal, or use \
                 ssh-agent",
                WITHOUT_WINDOW_FOR.as_secs()
            ),
            1,
        );
    };
    match answer {
        Err(e) => (format!("{host}: {}", sp.why(e)), 1),
        Ok((pid, Ok(v))) => {
            let open = v.iter().filter(|s| s.observable).count();
            let p = haetty_proto::wire::VERSION;
            (
                format!(
                    "{host}: haetty daemon (protocol {p}, pid {pid}), {} sessions, {open} allow observing",
                    v.len()
                ),
                0,
            )
        }
        Ok((_, Err(e))) => (format!("{host}: {e}"), 1),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn no_bridge_starts_on_a_host_without_daemon_yes() {
        let no = SshHost::default();
        let e = bridge_command("hpc", &no, false, false).unwrap_err();
        assert!(e.contains("ssh-host.hpc.daemon = yes"), "{e}");
        let yes = SshHost { daemon: true, ..SshHost::default() };
        assert!(bridge_command("pauli", &yes, false, true).unwrap_err().contains("RemoteCommand"));
        let c = bridge_command("pauli", &yes, true, false).unwrap();
        let args: Vec<String> = c.get_args().map(|a| a.to_string_lossy().into_owned()).collect();
        let n = args.len();
        assert_eq!(&args[n - 4..n - 1], ["-T", "--", "pauli"]);
        assert!(args[n - 1].ends_with("exec env -u DISPLAY -u WAYLAND_DISPLAY \"$h\" bridge --observe"), "{args:?}");
        for a in &args[..n - 1] {
            assert!(
                !["-A", "-L", "-R", "-D", "-o"].contains(&a.as_str()),
                "haetty adds no ssh option of its own: {args:?}"
            );
        }
    }

    #[test]
    fn the_remote_words_for_each_login_shell() {
        for observe in [false, true] {
            let opt = if observe { " --observe" } else { "" };
            let posix = format!(
                "h=\"$HOME/.local/bin/haetty\"; [ -x \"$h\" ] || h=haetty; exec env -u DISPLAY -u WAYLAND_DISPLAY \"$h\" bridge{opt}"
            );
            assert_eq!(remote_bridge(observe), posix);
            assert_eq!(remote_bridge_in(RemoteShell::Posix, observe), posix);
            assert_eq!(
                remote_bridge_in(RemoteShell::Cmd, observe),
                format!(
                    r#"if exist "%LOCALAPPDATA%\Programs\haetty\current\haetty.exe" ("%LOCALAPPDATA%\Programs\haetty\current\haetty.exe" bridge{opt}) else (haetty bridge{opt})"#
                )
            );
            assert_eq!(
                remote_bridge_in(RemoteShell::PowerShell, observe),
                format!(
                    r"$h = 'haetty'; if ($env:LOCALAPPDATA) {{ $i = $env:LOCALAPPDATA + '\Programs\haetty\current\haetty.exe'; if (Test-Path -LiteralPath $i) {{ $h = $i }} }}; & $h bridge{opt}; exit $LASTEXITCODE"
                )
            );
        }
        let win = SshHost { daemon: true, shell: RemoteShell::Cmd, ..SshHost::default() };
        let c = bridge_command("win", &win, false, false).unwrap();
        let last = c.get_args().last().unwrap().to_string_lossy().into_owned();
        assert_eq!(last, remote_bridge_in(RemoteShell::Cmd, false));
    }

    /// The words of each Windows login shell run by that shell as Windows' own OpenSSH server starts it (cmd:
    /// `cmd.exe /c "WORDS"`; PowerShell: its `-c` argument) and the POSIX words by Git's bash, with stand-ins for
    /// haetty that note their arguments, in folders with a space and Hangul in their names: the install place when it
    /// holds haetty, else `PATH`; each starts exactly one haetty, with exactly `bridge` (`bridge --observe`).
    #[cfg(windows)]
    #[test]
    fn each_login_shell_starts_haetty_bridge_once_from_the_install_place_or_path() {
        use std::os::windows::process::CommandExt as _;
        use std::path::{Path, PathBuf};
        let dir = haetty_testkit::run_dir("remote-words");
        let system = PathBuf::from(std::env::var_os("SystemRoot").unwrap()).join("System32");
        let local = dir.join("로컬 폴더 b");
        let installed = local.join(r"Programs\haetty\current\haetty.exe");
        let on_path = dir.join("설치 폴더 a").join("haetty.exe");
        let home = dir.join("홈 폴더 c");
        let linked = home.join(r".local\bin\haetty.exe");
        let empty = dir.join("빈 폴더 d");
        std::fs::create_dir_all(&empty).unwrap();
        for exe in [&installed, &on_path, &linked] {
            haetty_testkit::fake::recording(exe);
        }
        let pwsh = std::env::split_paths(&std::env::var_os("PATH").unwrap_or_default())
            .map(|d| d.join("pwsh.exe"))
            .find(|p| p.is_file());
        let shells: Vec<(&str, PathBuf, RemoteShell)> = [
            Some(("cmd.exe /c \"WORDS\"", system.join("cmd.exe"), RemoteShell::Cmd)),
            Some((
                "powershell.exe -NoProfile -c WORDS",
                system.join(r"WindowsPowerShell\v1.0\powershell.exe"),
                RemoteShell::PowerShell,
            )),
            pwsh.map(|p| ("pwsh -NoProfile -c WORDS", p, RemoteShell::PowerShell)),
            haetty_testkit::fake::git_bash().map(|b| ("Git's bash -c WORDS", b, RemoteShell::Posix)),
        ]
        .into_iter()
        .flatten()
        .collect();
        if shells.len() < 4 {
            println!("SKIP for the shells not found here: {} of 4 run", shells.len());
        }
        let ran = |exe: &Path| haetty_testkit::fake::started(exe).map(|(_, args)| args);
        for (name, program, shell) in &shells {
            for (place, expected) in
                [("the install place", &installed), ("PATH", &on_path), ("PATH, LOCALAPPDATA unset", &on_path)]
            {
                for observe in [false, true] {
                    for exe in [&installed, &on_path, &linked] {
                        let _ = std::fs::remove_file(format!("{}.started", exe.display()));
                    }
                    let first = if *shell == RemoteShell::Posix { &linked } else { &installed };
                    let mut c = Command::new(program);
                    let words = remote_bridge_in(*shell, observe);
                    match shell {
                        RemoteShell::Cmd => {
                            c.raw_arg(format!("/c \"{words}\""));
                        }
                        RemoteShell::PowerShell => {
                            c.args(["-NoProfile", "-NonInteractive", "-c", &words]);
                        }
                        RemoteShell::Posix => {
                            c.args(["-c", &words]);
                        }
                    }
                    let path = std::env::join_paths([on_path.parent().unwrap(), system.as_path()]).unwrap();
                    let at_first = place == "the install place";
                    c.env("PATH", path)
                        .env("LOCALAPPDATA", if at_first && *shell != RemoteShell::Posix { &local } else { &empty })
                        .env("HOME", if at_first && *shell == RemoteShell::Posix { &home } else { &empty })
                        .current_dir(&empty)
                        .stdin(std::process::Stdio::null())
                        .creation_flags(0x0800_0000);
                    if place == "PATH, LOCALAPPDATA unset" {
                        c.env_remove("LOCALAPPDATA");
                    }
                    let out = c.output().unwrap();
                    let said = String::from_utf8_lossy(&out.stderr).into_owned();
                    assert!(out.status.success(), "{name}, {place}: {:?} {said}", out.status);
                    let started = if at_first { first } else { expected };
                    let want: Vec<String> =
                        ["bridge"].into_iter().chain(observe.then_some("--observe")).map(str::to_string).collect();
                    assert_eq!(ran(started), Some(want), "{name}, {place}: {said}");
                    for other in [&installed, &on_path, &linked].into_iter().filter(|e| *e != started) {
                        assert_eq!(ran(other), None, "{name}, {place}: {} started as well", other.display());
                    }
                }
            }
            println!(
                "{name} ({}): one start of haetty bridge [--observe], install place first, else PATH",
                program.display()
            );
        }
        haetty_testkit::remove_dir_all(&dir);
    }
}
