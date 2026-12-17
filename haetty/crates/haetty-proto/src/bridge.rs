use std::io::{self, Read, Write};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use crate::client::{spawn_daemon, version_refusal};
use crate::paths::Endpoint;
use crate::transport::{dial, Dial, Stream};
use crate::wire::{
    read_hello, read_msg, write_msg, ClientMsg, DaemonMsg, HelloRead, Role, Secret, Via, MAGIC, VERSION,
};

#[derive(Debug, PartialEq, Eq)]
pub enum End {
    Refused(String),
    Closed { up: u64, down: u64 },
}

pub fn environment() -> Vec<(String, String)> {
    environment_from(std::env::vars_os().filter_map(|(k, v)| Some((k.into_string().ok()?, v.into_string().ok()?))))
}

fn environment_from(vars: impl Iterator<Item = (String, String)>) -> Vec<(String, String)> {
    let own =
        |k: &str| haetty_core::TERMINAL_ENV.iter().any(|(t, _)| *t == k) || haetty_core::CHILD_MARKERS.contains(&k);
    let mut env: Vec<(String, String)> = vars.filter(|(k, _)| !own(k)).collect();
    env.extend(haetty_core::TERMINAL_ENV.iter().filter_map(|(k, v)| Some((k.to_string(), (*v)?.to_string()))));
    env
}

fn refuse(out: &mut impl Write, reason: String) -> io::Result<End> {
    log::warn!("bridge: refused: {reason}");
    write_msg(out, &DaemonMsg::Refused { reason: reason.clone() })?;
    Ok(End::Refused(reason))
}

fn daemon(ep: &Endpoint, start: bool) -> io::Result<Stream> {
    let end = Instant::now() + Duration::from_secs(3);
    let mut started = false;
    loop {
        match dial(ep, Duration::from_secs(2)) {
            Dial::Connected(s) => return Ok(s),
            Dial::Failed(e) => return Err(e),
            Dial::NotRunning if start && !started => {
                spawn_daemon()?;
                started = true;
            }
            Dial::NotRunning if started && Instant::now() < end => std::thread::sleep(Duration::from_millis(20)),
            Dial::NotRunning => return Err(io::Error::new(io::ErrorKind::NotFound, "no daemon is running")),
        }
    }
}

pub fn serve(
    mut input: impl Read + Send + 'static,
    mut output: impl Write,
    ep: &Endpoint,
    observe: bool,
    env: Vec<(String, String)>,
    start: bool,
) -> io::Result<End> {
    let (role, name) = match read_hello(&mut input)? {
        HelloRead::Version(_) => return refuse(&mut output, version_refusal()),
        HelloRead::NotHello => return refuse(&mut output, "expected Hello".into()),
        HelloRead::Hello { via: Via::Tailnet { .. }, .. } => {
            return refuse(&mut output, "a client cannot choose to come through the tailnet".into())
        }
        HelloRead::Hello { role: role @ (Role::Report | Role::Task), .. } => {
            return refuse(&mut output, format!("{role:?} is not accepted through a bridge"))
        }
        HelloRead::Hello { role, .. } if observe && role != Role::Observe => {
            return refuse(&mut output, "this bridge carries Observe only (haetty bridge --observe)".into())
        }
        HelloRead::Hello { role, name, .. } => (role, name),
    };
    let mut d = match daemon(ep, start) {
        Ok(d) => d,
        Err(e) => return refuse(&mut output, format!("the remote daemon: {e}")),
    };
    let via = Via::Bridge { env: Secret(env) };
    write_msg(&mut d, &ClientMsg::Hello { magic: MAGIC, version: VERSION, role, name: name.clone(), via })?;
    let answer = read_msg::<DaemonMsg>(&mut d)?;
    write_msg(&mut output, &answer)?;
    if let DaemonMsg::Refused { reason } = answer {
        log::warn!("bridge: the daemon refused: {reason}");
        return Ok(End::Refused(reason));
    }
    log::info!("bridge: {name} connected as {role:?}");
    let up = Arc::new(AtomicU64::new(0));
    let mut to_daemon = d.try_clone()?;
    let (count, closer) = (up.clone(), d.try_clone()?);
    std::thread::Builder::new().name("haetty-bridge-up".into()).spawn(move || {
        let mut buf = vec![0u8; 64 << 10];
        while let Ok(n @ 1..) = input.read(&mut buf) {
            if to_daemon.write_all(&buf[..n]).and_then(|_| to_daemon.flush()).is_err() {
                break;
            }
            count.fetch_add(n as u64, Ordering::Relaxed);
        }
        closer.shutdown();
    })?;
    let mut down = 0u64;
    let mut buf = vec![0u8; 64 << 10];
    while let Ok(n @ 1..) = d.read(&mut buf) {
        if output.write_all(&buf[..n]).and_then(|_| output.flush()).is_err() {
            break;
        }
        down += n as u64;
    }
    d.shutdown();
    let up = up.load(Ordering::Relaxed);
    log::info!("bridge: {name} ended, {up} bytes up, {down} down");
    Ok(End::Closed { up, down })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_bridged_session_gets_the_login_s_environment_without_its_terminal_variables() {
        let login = [
            ("HOME", "/home/u"),
            ("PATH", "/usr/bin"),
            ("TERM", "tmux-256color"),
            ("TMUX", "/tmp/tmux-1000/default,1,0"),
            ("TMUX_PANE", "%1"),
            ("COLORTERM", "24bit"),
            ("TERM_PROGRAM", "tmux"),
            ("CLAUDECODE", "1"),
        ];
        let env = environment_from(login.iter().map(|(k, v)| (k.to_string(), v.to_string())));
        let get = |k: &str| env.iter().filter(|(n, _)| n == k).map(|(_, v)| v.as_str()).collect::<Vec<_>>();
        assert_eq!(get("HOME"), ["/home/u"]);
        assert_eq!(get("PATH"), ["/usr/bin"]);
        assert_eq!(get("TERM"), ["xterm-256color"]);
        assert_eq!(get("COLORTERM"), ["truecolor"]);
        assert_eq!(get("TERM_PROGRAM"), ["haetty"]);
        assert!(get("TMUX").is_empty() && get("TMUX_PANE").is_empty() && get("CLAUDECODE").is_empty(), "{env:?}");
    }
}
