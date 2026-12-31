use std::io::{self, Read, Write};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use crate::client::{first_answer, hello_limit, spawn_daemon, version_refusal, Asked, ConnectError};
use crate::paths::Endpoint;
use crate::transport::{dial, Dial, Stream};
use crate::wire::{read_hello, write_msg, ClientMsg, DaemonMsg, HelloRead, Role, Secret, Via, MAGIC, VERSION};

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
    input: impl Read + Send + 'static,
    output: impl Write,
    ep: &Endpoint,
    observe: bool,
    env: Vec<(String, String)>,
    start: bool,
) -> io::Result<End> {
    carry(input, output, ep, observe, env, start, hello_limit)
}

fn carry(
    mut input: impl Read + Send + 'static,
    mut output: impl Write,
    ep: &Endpoint,
    observe: bool,
    env: Vec<(String, String)>,
    start: bool,
    limit: impl Fn(Role) -> Option<Duration>,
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
    let answer = match first_answer(&mut d, limit(role), Asked::ByBridge) {
        Ok(answer) => answer,
        Err(ConnectError::Io(e)) if e.kind() == io::ErrorKind::TimedOut => return refuse(&mut output, e.to_string()),
        Err(ConnectError::Io(e)) => return Err(e),
        Err(e) => return Err(io::Error::other(e.to_string())),
    };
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
    use crate::transport::Listener;
    use crate::wire::read_msg;

    #[test]
    fn a_daemon_that_does_not_answer_the_bridge_is_a_refusal_the_window_shows() {
        const LIMIT: Duration = Duration::from_millis(500);
        #[cfg(windows)]
        let ep = Endpoint(format!(r"\\.\pipe\haetty-test-bridge-silent-{}", std::process::id()).into());
        #[cfg(unix)]
        let ep = Endpoint(
            std::env::var_os("HAETTY_TEST_TMP")
                .map(std::path::PathBuf::from)
                .unwrap_or_else(std::env::temp_dir)
                .join(format!("bs{}", std::process::id()))
                .join("s"),
        );
        let listener = Listener::bind(&ep).unwrap();
        let (saw, seen) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let mut s = listener.accept().unwrap();
            let hello = read_msg::<ClientMsg>(&mut s).ok();
            let mut b = [0u8; 64];
            let _ = saw.send((hello, s.read(&mut b).ok()));
        });
        let mut hello = Vec::new();
        let said = ClientMsg::Hello {
            magic: MAGIC,
            version: VERSION,
            role: Role::Control,
            name: "gui".into(),
            via: Via::Direct,
        };
        write_msg(&mut hello, &said).unwrap();
        let mut answered = Vec::new();
        let began = Instant::now();
        let end = carry(io::Cursor::new(hello), &mut answered, &ep, false, vec![], false, |_| Some(LIMIT));
        let took = began.elapsed();
        let daemon_saw = seen.recv_timeout(Duration::from_secs(10));
        #[cfg(unix)]
        if let Some(dir) = ep.0.parent() {
            let _ = std::fs::remove_dir_all(dir);
        }
        let Ok(End::Refused(reason)) = end else { panic!("{end:?}") };
        assert!(took >= LIMIT, "{took:?}");
        assert!(reason.starts_with("the daemon on that machine"), "{reason}");
        assert!(reason.contains("end that `haetty daemon` process on that machine"), "{reason}");
        #[cfg(any(windows, target_os = "linux"))]
        assert!(
            reason
                .contains(&format!("(its process there: {}, which is no process of this machine)", std::process::id())),
            "{reason}"
        );
        assert!(reason.contains("did not answer within 0.5 s. Nothing was ended."), "{reason}");
        assert_eq!(read_msg::<DaemonMsg>(&mut &answered[..]).unwrap(), DaemonMsg::Refused { reason: reason.clone() });
        let shown = crate::client::remote_refusal(&reason);
        assert!(shown.starts_with("remote: the daemon on that machine"), "{shown}");
        let named = crate::client::name_machine(&shown, "pauli");
        assert!(
            named.starts_with("remote: the daemon on pauli (") || named.starts_with("remote: the daemon on pauli did")
        );
        assert!(named.contains("process on pauli (its sessions end with it)") && !named.contains("that machine"));
        let (hello, read) = daemon_saw.expect("the daemon's end still holds the bridge's connection");
        assert!(
            matches!(hello, Some(ClientMsg::Hello { via: Via::Bridge { .. }, role: Role::Control, .. })),
            "{hello:?}"
        );
        assert!(matches!(read, None | Some(0)), "{read:?}");
    }

    #[test]
    fn the_bridge_waits_for_its_daemon_as_long_as_a_window_does() {
        let src = include_str!("bridge.rs");
        let code = &src[..src.find("#[cfg(test)]").unwrap()];
        assert_eq!(code.matches("carry(input, output, ep, observe, env, start, hello_limit)").count(), 1);
        assert_eq!(code.matches("first_answer(&mut d, limit(role), Asked::ByBridge)").count(), 1);
        assert_eq!(code.matches("Asked::Here").count(), 0, "the bridge's daemon is never this machine's to the reader");
        assert_eq!(code.matches("read_msg::<DaemonMsg>(").count(), 0);
        assert_eq!(hello_limit(Role::Control), hello_limit(Role::Observe));
        assert_eq!(hello_limit(Role::Control), Some(crate::client::HELLO_LIMIT));
    }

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
