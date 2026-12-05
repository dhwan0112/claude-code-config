//! `haetty bridge [--observe]` (design/14 §14.4–§14.5): run on the remote machine by `ssh HOST haetty bridge`, it
//! answers the client's `Hello` on its standard input and output, connects to that machine's daemon (starting it as
//! the GUI does) with `via: Bridge` and its own environment, and then copies frames both ways until either side ends.
//! A `Hello` of another version is answered here with this side's versions; Report is never carried, and with
//! `--observe` only Observe is.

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

/// How a bridge ended.
#[derive(Debug, PartialEq, Eq)]
pub enum End {
    /// The `Hello` was refused (by the bridge or the daemon); the reason went to the client.
    Refused(String),
    /// Either side closed; bytes copied from the client to the daemon and back.
    Closed { up: u64, down: u64 },
}

/// What a bridge started by ssh gives the sessions it creates: its own environment (the remote login's) with the
/// two variables haetty's tabs carry.
pub fn environment() -> Vec<(String, String)> {
    let mut env: Vec<(String, String)> = std::env::vars_os()
        .filter_map(|(k, v)| Some((k.into_string().ok()?, v.into_string().ok()?)))
        .filter(|(k, _)| k != "COLORTERM" && k != "TERM_PROGRAM")
        .collect();
    env.push(("COLORTERM".into(), "truecolor".into()));
    env.push(("TERM_PROGRAM".into(), "haetty".into()));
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

/// Serves one client on `input`/`output` against the daemon at `ep` (started when none runs and `start` is set).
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
        HelloRead::Hello { role: Role::Report, .. } => {
            return refuse(&mut output, "Report is not accepted through a bridge".into())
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
