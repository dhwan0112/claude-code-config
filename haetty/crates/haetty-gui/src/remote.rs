//! The local side of `haetty bridge` (design/14 §14.4, stage R1): the `ssh` command that starts it on a host, refused
//! unless the person wrote `ssh-host.NAME.daemon = yes` (decision 17), and `haetty remote check HOST`.

use std::process::Command;

use haetty_proto::client::Spawned;
use haetty_proto::ObserverClient;

use crate::config::SshHost;

/// What ssh runs on the host: the haetty a remote install links (`~/.local/bin`, not always on a non-interactive
/// `PATH`), else the one on `PATH`, without a display: a haetty older than 0.8.0 has no `bridge` and would take the
/// word for a program to open a window for (with X forwarding, on this screen); without a display it ends at once.
/// POSIX shell words: a Windows or fish login shell is not served yet.
pub fn remote_bridge(observe: bool) -> String {
    let opt = if observe { " --observe" } else { "" };
    format!(
        "h=\"$HOME/.local/bin/haetty\"; [ -x \"$h\" ] || h=haetty; exec env -u DISPLAY -u WAYLAND_DISPLAY \"$h\" bridge{opt}"
    )
}

/// `ssh [haetty's config arguments] -T -- HOST <remote_bridge>`; refused, with the reason, on a host whose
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
    c.args(crate::hosts::config_args()).args(["-T", "--", host]).arg(remote_bridge(observe));
    Ok(c)
}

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
    crate::hosts::without_console_window(&mut cmd);
    let sp = match Spawned::start(cmd) {
        Ok(s) => s,
        Err(e) => return (format!("{host}: ssh: {e}"), 1),
    };
    let stream = match sp.stream.try_clone() {
        Ok(s) => s,
        Err(e) => return (format!("{host}: {e}"), 1),
    };
    let mut o = match ObserverClient::over(stream, "remote-check") {
        Ok(o) => o,
        Err(e) => return (format!("{host}: {}", sp.why(e)), 1),
    };
    match o.sessions() {
        Ok(v) => {
            let open = v.iter().filter(|s| s.observable).count();
            let p = haetty_proto::wire::VERSION;
            let pid = o.daemon_pid;
            (
                format!(
                    "{host}: haetty daemon (protocol {p}, pid {pid}), {} sessions, {open} allow observing",
                    v.len()
                ),
                0,
            )
        }
        Err(e) => (format!("{host}: {e}"), 1),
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
}
