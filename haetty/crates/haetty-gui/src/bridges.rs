use std::process::{Command, Stdio};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use haetty_proto::client::Spawned;
use haetty_proto::transport::Stream;
use haetty_proto::wire::SessionInfo;
use haetty_proto::{Client, Role};

use crate::tsway::{self, Target, Way};

pub const LOST_LINE: &str = "connection lost · reconnecting";
pub const PING_EVERY: Duration = Duration::from_secs(15);
pub const SILENT: Duration = Duration::from_secs(45);
const STEPS: [u64; 6] = [1, 2, 4, 8, 16, 30];
pub const STEADY: Duration = Duration::from_secs(10);

pub fn backoff(tries: u32) -> Duration {
    Duration::from_secs(STEPS[(tries as usize).min(STEPS.len() - 1)])
}

pub struct Connected(pub Result<(Client, Vec<SessionInfo>), String>);

impl std::fmt::Debug for Connected {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match &self.0 {
            Ok((_, v)) => write!(f, "Connected({} sessions)", v.len()),
            Err(_) => f.write_str("Connected(failed)"),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Verdict {
    Retry,
    Stop(String),
}

pub fn verdict(text: &str) -> Verdict {
    let t = text.trim();
    let named = [
        ("REMOTE HOST IDENTIFICATION HAS CHANGED", "the host key changed"),
        ("Host key verification failed", "the host key is not the known one, or not known yet"),
        ("Permission denied", "the login was refused"),
        ("Too many authentication failures", "the login was refused"),
    ];
    if let Some(stops) = crate::tsway::text_stops(t) {
        return if stops { Verdict::Stop(t.into()) } else { Verdict::Retry };
    }
    if let Some((_, why)) = named.iter().find(|(n, _)| t.contains(n)) {
        return Verdict::Stop((*why).into());
    }
    let as_said = ["remote haetty ", "remote: ", "haetty starts nothing there", "RemoteCommand"];
    if as_said.iter().any(|n| t.contains(n)) {
        return Verdict::Stop(t.into());
    }
    Verdict::Retry
}

#[derive(Debug)]
pub enum State {
    Connecting,
    Up,
    Lost { next: Instant },
    Stopped(String),
}

pub struct Link {
    pub host: String,
    pub client: Option<Arc<Client>>,
    pub state: State,
    pub tries: u32,
    pub quick: u32,
    pub up_since: Instant,
    pub prompt: String,
    pub open: bool,
    pub gen: u64,
    pub pinged: Instant,
    pub was_up: bool,
    tty: Option<Tty>,
    attempt: Attempt,
    pub ts: Option<Target>,
    pub trying_ts: bool,
    pub skip_ts: bool,
    pub went: Way,
    pub ssh: bool,
    pub said: String,
    pub relay: Option<crate::relay::Relay>,
    #[cfg(windows)]
    console: haetty_core::PtyOptions,
}

impl Link {
    pub fn new(host: &str) -> Link {
        Link {
            host: host.to_string(),
            client: None,
            state: State::Lost { next: Instant::now() },
            tries: 0,
            quick: 0,
            up_since: Instant::now(),
            prompt: String::new(),
            open: false,
            gen: 0,
            pinged: Instant::now(),
            was_up: false,
            tty: None,
            attempt: Attempt::default(),
            ts: None,
            trying_ts: false,
            skip_ts: false,
            went: Way::Ssh,
            ssh: true,
            said: String::new(),
            relay: None,
            #[cfg(windows)]
            console: haetty_core::PtyOptions {
                conpty_dir: Some(haetty_proto::paths::state_dir().join("conpty")),
                ..haetty_core::PtyOptions::default()
            },
        }
    }

    pub fn up(&self) -> Option<&Client> {
        if matches!(self.state, State::Up) {
            self.client.as_deref()
        } else {
            None
        }
    }

    pub fn shared(&self) -> Option<Arc<Client>> {
        self.up().and_then(|_| self.client.clone())
    }

    pub fn line(&self) -> Option<String> {
        let h = crate::hosts::short(&self.host);
        match &self.state {
            State::Up => None,
            State::Connecting if !self.prompt.trim().is_empty() => Some(format!("{h}: {}", self.prompt.trim())),
            State::Lost { .. } | State::Connecting if self.was_up => Some(LOST_LINE.into()),
            State::Lost { .. } if !self.said.is_empty() => Some(format!("{} · retrying", self.said)),
            State::Lost { .. } | State::Connecting => Some(format!("{h}: connecting")),
            State::Stopped(why) if self.versions_differ() && self.ssh => {
                Some(format!("{h}: {why} · Enter: haetty remote install {}", self.host))
            }
            State::Stopped(why) if self.versions_differ() => Some(format!("{h}: {why} · update haetty on {h}")),
            State::Stopped(why) if why.starts_with("refused by ") => Some(format!("{why} · Enter to retry")),
            State::Stopped(why) => Some(format!("{h}: {why} · Enter to retry")),
        }
    }

    pub fn versions_differ(&self) -> bool {
        matches!(&self.state, State::Stopped(w) if w.starts_with("remote haetty "))
    }

    pub fn offers_install(&self) -> bool {
        self.versions_differ() && self.ssh
    }

    pub fn by_ts(&self) -> bool {
        self.went == Way::Ts
    }

    pub fn by_view(&self) -> bool {
        self.up().is_some_and(|c| c.role == Role::View)
    }

    pub fn summary(&self) -> &'static str {
        match &self.state {
            State::Up => "connected",
            State::Connecting if self.open => "ssh asks a question on the tab's line",
            State::Connecting => "connecting",
            State::Lost { .. } => "waiting to retry",
            State::Stopped(_) => "stopped until Enter",
        }
    }

    pub fn asks(&self) -> bool {
        matches!(self.state, State::Connecting) && self.tty.is_some() && self.open
    }

    pub fn answer(&self, bytes: &[u8]) {
        if let Some(t) = &self.tty {
            t.write(bytes);
        }
    }

    pub fn lost(&mut self, now: Instant) {
        let was_up = matches!(self.state, State::Up);
        self.relay = None;
        self.client = None;
        self.drop_attempt();
        if was_up && now.saturating_duration_since(self.up_since) >= STEADY {
            self.quick = 0;
        }
        if !matches!(self.state, State::Stopped(_)) {
            self.state = State::Lost { next: now + backoff(self.tries + self.quick) };
            if was_up {
                self.quick += 1;
            }
        }
    }

    pub fn failed(&mut self, why: &str, now: Instant) {
        if self.trying_ts {
            self.said = why.to_string();
        }
        self.relay = None;
        let shown =
            if self.prompt.trim().is_empty() { why.to_string() } else { format!("{} {why}", self.prompt.trim()) };
        self.client = None;
        self.drop_attempt();
        self.state = match verdict(&shown) {
            Verdict::Stop(w) => State::Stopped(w),
            Verdict::Retry => {
                self.tries += 1;
                State::Lost { next: now + backoff(self.tries) }
            }
        };
    }

    pub fn connected(&mut self, client: Client) {
        self.client = Some(Arc::new(client));
        self.state = State::Up;
        self.tries = 0;
        self.was_up = true;
        self.went = if self.trying_ts { Way::Ts } else { Way::Ssh };
        self.said.clear();
        self.prompt.clear();
        self.open = false;
        self.tty = None;
        self.pinged = Instant::now();
        self.up_since = self.pinged;
    }

    pub fn retry_now(&mut self) {
        self.drop_attempt();
        self.tries = 0;
        self.quick = 0;
        self.state = State::Lost { next: Instant::now() };
    }

    fn drop_attempt(&mut self) {
        self.gen += 1;
        self.prompt.clear();
        self.open = false;
        #[cfg(windows)]
        if let (Some(tty), None) = (&self.tty, &self.client) {
            tty.0.end();
        }
        self.tty = None;
        let attempt = std::mem::take(&mut self.attempt);
        if self.client.is_none() {
            attempt.end();
        }
    }

    pub fn lost_text(&self, now: Instant) -> String {
        let wait = self.next().map_or(Duration::ZERO, |next| next.saturating_duration_since(now));
        format!("connection lost, the next try in {} s", wait.as_secs())
    }

    pub fn due(&self, now: Instant) -> bool {
        matches!(self.state, State::Lost { next } if next <= now)
    }

    pub fn next(&self) -> Option<Instant> {
        match self.state {
            State::Lost { next } => Some(next),
            State::Up => Some(self.pinged + PING_EVERY),
            _ => None,
        }
    }

    pub fn start(
        &mut self,
        cmd: Command,
        done: impl FnOnce(u64, Connected) + Send + 'static,
        said: impl Fn(u64, String, bool) + Send + 'static,
    ) {
        self.drop_attempt();
        self.state = State::Connecting;
        self.trying_ts = false;
        let gen = self.gen;
        #[cfg(unix)]
        let mut prepared = with_tty(cmd, gen, said);
        #[cfg(windows)]
        let mut prepared = with_tty(cmd, gen, said, &self.console);
        self.tty = prepared.tty.take();
        let attempt = self.attempt.clone();
        let spawned = std::thread::Builder::new().name("haetty-link".into()).spawn(move || {
            let r = connect(prepared, &attempt);
            done(gen, Connected(r));
        });
        if let Err(e) = spawned {
            self.failed(&e.to_string(), Instant::now());
        }
    }

    pub fn start_ts(&mut self, target: Target, done: impl FnOnce(u64, Connected) + Send + 'static) {
        self.drop_attempt();
        self.state = State::Connecting;
        self.trying_ts = true;
        let host = self.host.clone();
        let gen = self.gen;
        let spawned = std::thread::Builder::new().name("haetty-link-ts".into()).spawn(move || {
            let r = tsway::dial(&target).map_err(|f| tsway::failure_text(&host, &f));
            done(gen, Connected(r));
        });
        if let Err(e) = spawned {
            self.failed(&e.to_string(), Instant::now());
        }
    }

    pub fn tick(&mut self, now: Instant) -> bool {
        let Some(c) = self.up() else { return false };
        if now.saturating_duration_since(c.heard()) > SILENT {
            return true;
        }
        if now.saturating_duration_since(self.pinged) >= PING_EVERY {
            c.ping();
            self.pinged = now;
        }
        false
    }
}

impl Drop for Link {
    fn drop(&mut self) {
        if self.client.is_none() {
            self.drop_attempt();
        }
    }
}

#[derive(Clone, Default)]
struct Attempt(Arc<Mutex<Option<Stream>>>);

impl Attempt {
    fn held(&self) -> std::sync::MutexGuard<'_, Option<Stream>> {
        self.0.lock().unwrap_or_else(|p| p.into_inner())
    }

    fn end(self) {
        let Some(stream) = self.held().take() else { return };
        let ended = std::thread::Builder::new().name("haetty-link-end".into()).spawn(move || stream.shutdown());
        if let Err(e) = ended {
            log::warn!("remote: an attempt's ssh is left to end by itself: {e}");
        }
    }
}

fn connect(prepared: Prepared, attempt: &Attempt) -> Result<(Client, Vec<SessionInfo>), String> {
    let sp = prepared.start().map_err(|e| format!("ssh: {e}"))?;
    *attempt.held() = Some(sp.stream.try_clone().map_err(|e| e.to_string())?);
    let stream = sp.stream.try_clone().map_err(|e| e.to_string())?;
    let client = Client::over(stream, Role::Control, "gui").map_err(|e| sp.why(e).to_string())?;
    let live = client.list_sessions().map_err(|e| e.to_string())?;
    Ok((client, live))
}

#[cfg(unix)]
struct Tty(std::fs::File);

#[cfg(unix)]
impl Tty {
    fn write(&self, bytes: &[u8]) {
        use std::io::Write;
        let _ = (&self.0).write_all(bytes);
    }
}

struct Prepared {
    cmd: Command,
    stderr: Option<Stdio>,
    tty: Option<Tty>,
    #[cfg(windows)]
    console: Option<Arc<Asking>>,
}

impl Prepared {
    #[cfg(unix)]
    fn start(self) -> std::io::Result<Spawned> {
        Spawned::start_with(self.cmd, self.stderr)
    }

    #[cfg(windows)]
    fn start(self) -> std::io::Result<Spawned> {
        match self.console {
            Some(console) => console.start(self.cmd),
            None => Spawned::start_with(self.cmd, self.stderr),
        }
    }
}

#[cfg(unix)]
fn with_tty(mut cmd: Command, gen: u64, said: impl Fn(u64, String, bool) + Send + 'static) -> Prepared {
    use std::os::fd::{AsRawFd, FromRawFd, OwnedFd};
    use std::os::unix::process::CommandExt;
    let (mut m, mut s) = (-1, -1);
    let r = unsafe { libc::openpty(&mut m, &mut s, std::ptr::null_mut(), std::ptr::null(), std::ptr::null()) };
    if r != 0 {
        log::warn!("remote: no terminal for ssh's questions: {}", std::io::Error::last_os_error());
        return Prepared { cmd, stderr: None, tty: None };
    }
    let (master, slave) = unsafe { (OwnedFd::from_raw_fd(m), OwnedFd::from_raw_fd(s)) };
    let reader = match master.try_clone() {
        Ok(f) => std::fs::File::from(f),
        Err(e) => {
            log::warn!("remote: no terminal for ssh's questions: {e}");
            return Prepared { cmd, stderr: None, tty: None };
        }
    };
    let spawned = std::thread::Builder::new().name("haetty-link-tty".into()).spawn(move || {
        let mut line = Line::default();
        let mut buf = [0u8; 512];
        while let Ok(n @ 1..) = std::io::Read::read(&mut &reader, &mut buf) {
            if line.feed(&buf[..n]) {
                said(gen, line.shown(), line.is_open());
            }
        }
    });
    if let Err(e) = spawned {
        log::warn!("remote: no terminal for ssh's questions: {e}");
        return Prepared { cmd, stderr: None, tty: None };
    }
    let fd = slave.as_raw_fd();
    cmd.env_remove("DISPLAY").env_remove("WAYLAND_DISPLAY");
    unsafe {
        cmd.pre_exec(move || {
            if libc::setsid() < 0 || libc::ioctl(fd, libc::TIOCSCTTY as _, 0) < 0 {
                return Err(std::io::Error::last_os_error());
            }
            Ok(())
        });
    }
    Prepared { cmd, stderr: Some(Stdio::from(slave)), tty: Some(Tty(std::fs::File::from(master))) }
}

#[cfg(windows)]
struct Tty(Arc<Asking>);

#[cfg(windows)]
impl Tty {
    fn write(&self, bytes: &[u8]) {
        self.0.write(bytes);
    }
}

#[cfg(windows)]
fn with_tty(
    cmd: Command,
    gen: u64,
    said: impl Fn(u64, String, bool) + Send + 'static,
    host: &haetty_core::PtyOptions,
) -> Prepared {
    let asking = Arc::new(Asking {
        gen,
        host: host.clone(),
        said: Mutex::new(Some(Box::new(said))),
        held: Mutex::new(Held::default()),
    });
    Prepared { cmd, stderr: None, tty: Some(Tty(asking.clone())), console: Some(asking) }
}

#[cfg(any(windows, test))]
const COLUMNS: u16 = 200;
#[cfg(any(windows, test))]
const ROWS: u16 = 30;

#[cfg(windows)]
const GONE: Duration = Duration::from_secs(10);

#[cfg(windows)]
type Said = Box<dyn Fn(u64, String, bool) + Send>;

#[cfg(windows)]
struct Asking {
    gen: u64,
    host: haetty_core::PtyOptions,
    said: Mutex<Option<Said>>,
    held: Mutex<Held>,
}

#[cfg(windows)]
#[derive(Default)]
struct Held {
    over: bool,
    keys: Option<std::fs::File>,
    running: Option<Running>,
}

#[cfg(windows)]
struct Running {
    program: haetty_core::ConsoleProgram,
    console: haetty_core::Console,
}

#[cfg(windows)]
impl Running {
    fn end(self, keys: Option<std::fs::File>) {
        self.program.end(Duration::ZERO);
        let waited = std::thread::Builder::new().name("haetty-link-end".into()).spawn(move || {
            self.program.gone_within(GONE);
            drop((self.console, keys));
        });
        if let Err(e) = waited {
            log::warn!("remote: an ended ssh's console closed without the wait for its end: {e}");
        }
    }
}

#[cfg(windows)]
impl Asking {
    fn held(&self) -> std::sync::MutexGuard<'_, Held> {
        self.held.lock().unwrap_or_else(|p| p.into_inner())
    }

    fn write(&self, bytes: &[u8]) {
        if let Some(keys) = self.held().keys.as_mut() {
            let _ = std::io::Write::write_all(keys, bytes);
        }
    }

    fn end(&self) {
        let ended = {
            let mut held = self.held();
            held.over = true;
            let running = held.running.take();
            running.map(|running| (running, held.keys.take()))
        };
        if let Some((running, keys)) = ended {
            running.end(keys);
        }
    }

    fn start(self: Arc<Self>, cmd: Command) -> std::io::Result<Spawned> {
        use haetty_core::{CommandSpec, Console, Piped, PtySize};
        let given_up = || std::io::Error::other("the attempt was given up");
        if self.held().over {
            return Err(given_up());
        }
        let (console, mut shown, keys) = match Console::open(PtySize::cells(COLUMNS, ROWS), &self.host) {
            Ok(opened) => opened,
            Err(e) => {
                log::warn!("remote: no console for ssh's questions: {e}");
                return windowless(cmd);
            }
        };
        let said = self.said.lock().unwrap_or_else(|p| p.into_inner()).take();
        let gen = self.gen;
        let reader = std::thread::Builder::new().name("haetty-link-tty".into()).spawn(move || {
            let mut screen = Screen::new();
            let mut buf = [0u8; 512];
            while let Ok(n @ 1..) = std::io::Read::read(&mut shown, &mut buf) {
                if let (Some((line, open)), Some(said)) = (screen.feed(&buf[..n]), &said) {
                    said(gen, line, open);
                }
            }
        });
        if let Err(e) = reader {
            log::warn!("remote: no console for ssh's questions: {e}");
            drop(console);
            return windowless(cmd);
        }
        let mut spec = CommandSpec::new(cmd.get_program()).args(cmd.get_args());
        spec.env.extend(cmd.get_envs().map(|(name, value)| (name.to_os_string(), value.map(|v| v.to_os_string()))));
        spec.cwd = cmd.get_current_dir().map(|dir| dir.to_path_buf());
        {
            let mut held = self.held();
            if held.over {
                return Err(given_up());
            }
            held.keys = Some(keys);
        }
        let Piped { program, stdin, stdout, stderr } = match console.start(&spec) {
            Ok(piped) => piped,
            Err(e) => {
                drop(self.held().keys.take());
                return Err(e);
            }
        };
        let pid = program.pid();
        let running = Running { program, console };
        {
            let mut held = self.held();
            if held.over {
                let keys = held.keys.take();
                drop(held);
                running.end(keys);
                return Err(given_up());
            }
            held.running = Some(running);
        }
        Spawned::over(Stream::program(stdout, stdin, pid, move || self.end()), stderr)
    }
}

#[cfg(windows)]
fn windowless(mut cmd: Command) -> std::io::Result<Spawned> {
    use std::os::windows::process::CommandExt;
    cmd.creation_flags(windows_sys::Win32::System::Threading::CREATE_NO_WINDOW);
    Spawned::start_with(cmd, None)
}

#[cfg(any(windows, test))]
struct Screen {
    engine: haetty_core::native::NativeEngine,
    last: (String, bool),
}

#[cfg(any(windows, test))]
impl Screen {
    fn new() -> Screen {
        let black = haetty_core::Rgb { r: 0, g: 0, b: 0 };
        let init = haetty_core::vt::VtInit {
            size: haetty_core::GridSize::new(COLUMNS, ROWS),
            scrollback_limit: 0,
            colors: haetty_core::TermColors { default_fg: black, default_bg: black, palette: None, cursor_color: None },
            color_scheme: haetty_core::ColorSchemePref::Unknown,
            xtversion: String::new(),
        };
        Screen { engine: haetty_core::native::NativeEngine::new(&init), last: (String::new(), false) }
    }

    fn feed(&mut self, bytes: &[u8]) -> Option<(String, bool)> {
        use haetty_core::vt::VtEngine;
        self.engine.feed(bytes);
        drop((self.engine.take_replies(), self.engine.take_events()));
        let snap = self.engine.snapshot();
        let cursor = snap.cursor?;
        let mut line = Line::default();
        for y in 0..=cursor.y {
            line.feed(snap.row_text(y).as_bytes());
            if y < cursor.y && !snap.is_wrapped(y) {
                line.feed(b"\n");
            }
        }
        let now = (line.shown(), line.is_open());
        (now != self.last).then(|| {
            self.last = now.clone();
            now
        })
    }
}

#[derive(Default)]
pub struct Line {
    done: String,
    open: String,
    esc: u8,
}

impl Line {
    pub fn feed(&mut self, bytes: &[u8]) -> bool {
        let before = self.shown();
        for ch in String::from_utf8_lossy(bytes).chars() {
            match (self.esc, ch) {
                (1, '[') => self.esc = 2,
                (1, _) => self.esc = 0,
                (2, c) if ('@'..='~').contains(&c) => self.esc = 0,
                (2, _) => {}
                (_, '\u{1b}') => self.esc = 1,
                (_, '\n' | '\r') => {
                    if !self.open.trim().is_empty() {
                        self.done = std::mem::take(&mut self.open);
                    }
                    self.open.clear();
                }
                (_, c) if c.is_control() => {}
                (_, c) => {
                    if self.open.chars().count() < 200 {
                        self.open.push(c);
                    }
                }
            }
        }
        self.shown() != before
    }

    pub fn is_open(&self) -> bool {
        !self.open.trim().is_empty()
    }

    pub fn shown(&self) -> String {
        if self.open.trim().is_empty() {
            self.done.clone()
        } else {
            self.open.clone()
        }
    }
}

pub fn key_bytes(key: &str, text: Option<&str>, ctrl: bool) -> Option<Vec<u8>> {
    match key {
        "enter" if !ctrl => Some(b"\r".to_vec()),
        "backspace" if !ctrl => Some(vec![0x7f]),
        "c" if ctrl => Some(vec![3]),
        "d" | "u" if ctrl && cfg!(unix) => Some(vec![key.as_bytes()[0] - b'a' + 1]),
        _ if ctrl => None,
        _ => text.filter(|t| !t.is_empty() && !t.chars().any(char::is_control)).map(|t| t.as_bytes().to_vec()),
    }
}

pub fn not_up(link: Option<&Link>, host: &str) -> Option<String> {
    link.and_then(Link::up).is_none().then(|| format!("{} is not connected", crate::hosts::short(host)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn back_off_doubles_to_thirty_seconds() {
        let s: Vec<u64> = (0..8).map(|t| backoff(t).as_secs()).collect();
        assert_eq!(s, [1, 2, 4, 8, 16, 30, 30, 30]);
    }

    #[test]
    fn another_version_offers_the_install_and_other_stops_a_retry() {
        let mut l = Link::new("kim@pauli");
        l.state = State::Stopped("remote haetty 0.7.1 (protocol 24), here 0.8.0 (protocol 25)".into());
        assert!(l.versions_differ());
        assert_eq!(
            l.line().unwrap(),
            "pauli: remote haetty 0.7.1 (protocol 24), here 0.8.0 (protocol 25) · Enter: haetty remote install kim@pauli"
        );
        l.state = State::Stopped("the login was refused".into());
        assert!(!l.versions_differ());
        assert_eq!(l.line().unwrap(), "pauli: the login was refused · Enter to retry");
    }

    #[test]
    fn a_refusal_over_the_tailnet_stays_on_the_line_and_only_the_fixed_ones_stop() {
        let mut l = Link::new("kim@pauli");
        l.ts = Target::parse("100.64.0.2", 47501);
        l.trying_ts = true;
        let now = Instant::now();
        l.failed("refused by pauli: not allowed", now);
        assert!(matches!(l.state, State::Stopped(_)));
        assert_eq!(l.line().unwrap(), "refused by pauli: not allowed · Enter to retry");
        l.failed("refused by pauli: whois failed", now);
        assert!(matches!(l.state, State::Lost { .. }));
        assert_eq!(l.line().unwrap(), "refused by pauli: whois failed · retrying");
        l.failed("no answer from pauli on the tailnet (timed out)", now);
        assert_eq!(l.line().unwrap(), "no answer from pauli on the tailnet (timed out) · retrying");
        assert_eq!(verdict("refused by pauli: tagged"), Verdict::Stop("refused by pauli: tagged".into()));
        assert_eq!(verdict("refused by pauli: own address"), Verdict::Retry);
    }

    #[test]
    fn another_version_without_ssh_says_to_update_there_and_offers_no_install() {
        let mut l = Link::new("pauli.tail1.ts.net");
        l.ssh = false;
        let v = "remote haetty 0.7.1 (protocol 24), here 0.8.0 (protocol 25)";
        l.failed(v, Instant::now());
        assert!(l.versions_differ() && !l.offers_install());
        assert_eq!(l.line().unwrap(), format!("pauli.tail1.ts.net: {v} · update haetty on pauli.tail1.ts.net"));
        l.ssh = true;
        assert!(l.offers_install());
        assert!(l.line().unwrap().ends_with("· Enter: haetty remote install pauli.tail1.ts.net"));
    }

    #[test]
    fn refusals_that_will_not_change_stop_the_retries() {
        assert_eq!(
            verdict("@ WARNING: REMOTE HOST IDENTIFICATION HAS CHANGED! @\r\nHost key verification failed.\r\n"),
            Verdict::Stop("the host key changed".into()),
            "ssh prints both lines for a changed key"
        );
        assert_eq!(
            verdict("Host key verification failed."),
            Verdict::Stop("the host key is not the known one, or not known yet".into())
        );
        assert_eq!(verdict("user@h: Permission denied (publickey)."), Verdict::Stop("the login was refused".into()));
        let v = "remote haetty 0.7.1 (protocol 24), here 0.8.0 (protocol 25)";
        assert_eq!(verdict(v), Verdict::Stop(v.into()));
        assert_eq!(verdict("ssh: connect to host h port 22: Connection refused"), Verdict::Retry);
        assert_eq!(verdict("ssh: Could not resolve hostname h: Temporary failure"), Verdict::Retry);
        assert_eq!(verdict("Connection closed by 10.0.0.1 port 22"), Verdict::Retry);
        assert_eq!(
            verdict("ssh: connect to host h port 22: Connection refused the remote ended without answering; a haetty older than 0.8.0 has no `haetty bridge`"),
            Verdict::Retry
        );
    }

    #[test]
    fn the_line_shows_the_open_question_else_the_last_line() {
        let mut l = Line::default();
        assert!(l.feed(b"Warning: x\r\n"));
        assert_eq!(l.shown(), "Warning: x");
        assert!(!l.is_open());
        assert!(l.feed(b"\x1b[1mEnter passphrase for key 'k': \x1b[0m"));
        assert_eq!(l.shown(), "Enter passphrase for key 'k': ");
        assert!(l.is_open());
        assert!(!l.feed(b"\r\n"));
        assert_eq!(l.shown(), "Enter passphrase for key 'k': ");
        assert!(!l.feed(b"\x07"));
    }

    const HOST_KEY: &str = "Are you sure you want to continue connecting (yes/no/[fingerprint])?";

    #[test]
    fn a_console_s_output_is_read_as_the_line_its_program_waits_on() {
        let mut windows_own = Screen::new();
        assert_eq!(windows_own.feed(b"\x1b[?9001h\x1b[?1004h"), None);
        let first = "\x1b[?25l\x1b[2J\x1b[m\x1b[HThe authenticity of host '[10.0.0.7]:22 ([10.0.0.7]:22)' can't be \
                     established.\r\nED25519 key fingerprint is SHA256:made+up/fingerprint.\r\nThis key is not known \
                     by any other names.\r\nAre you sure you want to continue connecting \
                     (yes/no/[fingerprint])?\x1b[1C\x1b]0;C:\\WINDOWS\\System32\\OpenSSH\\ssh.exe\x07\x1b[?25h";
        assert_eq!(windows_own.feed(first.as_bytes()), Some((HOST_KEY.into(), true)));
        assert_eq!(windows_own.feed(b"\r\n"), Some((HOST_KEY.into(), false)), "answered: the line is not open");
        let asks = Some(("Enter passphrase for key 'C:/Users/me/.ssh/id_ed25519':".to_string(), true));
        assert_eq!(windows_own.feed(b"Enter passphrase for key 'C:/Users/me/.ssh/id_ed25519': "), asks);
        assert_eq!(windows_own.feed(b"\r\n").map(|(_, open)| open), Some(false));
        assert_eq!(windows_own.feed(b"Enter passphrase for key 'C:/Users/me/.ssh/id_ed25519': "), asks, "again");

        let mut title_inside = Screen::new();
        let start = b"\x1b[?25l\x1b[2J\x1b[m\x1b[HE\x1b]0;C:\\Program Files\\x\\asking.exe\x07\x1b[?25h";
        assert_eq!(title_inside.feed(start), Some(("E".into(), true)));
        assert_eq!(
            title_inside.feed(b"nter passphrase for key 'k': "),
            Some(("Enter passphrase for key 'k':".into(), true)),
            "the title Windows' own host sets after the first character is no part of the line"
        );

        let mut shipped = Screen::new();
        assert_eq!(shipped.feed(b"\x1b[1t"), None);
        assert_eq!(shipped.feed(b"\x1b[c\x1b[?1004h\x1b[?9001h"), None);
        let mut last = None;
        for key in "(me@pauli) Verification code: ".bytes() {
            last = shipped.feed(&[key]).or(last);
        }
        assert_eq!(last, Some(("(me@pauli) Verification code:".into(), true)));

        let mut mid_frame = Screen::new();
        assert_eq!(
            mid_frame.feed(b"\x1b[?25l\x1b[2J\x1b[m\x1b[HPass"),
            None,
            "the cursor is hidden while a frame is drawn"
        );
        assert_eq!(mid_frame.feed(b"word: \x1b[?25h"), Some(("Password:".into(), true)));
    }

    #[test]
    fn keys_for_ssh_s_question() {
        assert_eq!(key_bytes("enter", None, false), Some(b"\r".to_vec()));
        assert_eq!(key_bytes("backspace", None, false), Some(vec![0x7f]));
        assert_eq!(key_bytes("c", Some("c"), true), Some(vec![3]));
        assert_eq!(key_bytes("a", Some("a"), false), Some(b"a".to_vec()));
        assert_eq!(key_bytes("v", Some("v"), true), None);
        assert_eq!(key_bytes("f1", None, false), None);
        assert_eq!(key_bytes("d", Some("d"), true), cfg!(unix).then(|| vec![4]));
        assert_eq!(key_bytes("u", Some("u"), true), cfg!(unix).then(|| vec![0x15]));
    }

    #[test]
    fn a_link_names_its_state_without_the_question() {
        let mut l = Link::new("me@pauli");
        assert_eq!(l.line().as_deref(), Some("pauli: connecting"));
        l.state = State::Connecting;
        l.prompt = "(me@pauli) Verification code: ".into();
        l.open = true;
        assert_eq!(l.line().as_deref(), Some("pauli: (me@pauli) Verification code:"));
        assert!(!l.summary().contains("Verification"));
        l.was_up = true;
        l.prompt.clear();
        assert_eq!(l.line().as_deref(), Some(LOST_LINE));
        l.failed("Host key verification failed.", Instant::now());
        assert_eq!(
            l.line().as_deref(),
            Some("pauli: the host key is not the known one, or not known yet · Enter to retry")
        );
        assert!(!l.due(Instant::now() + Duration::from_secs(3600)));
        l.retry_now();
        assert!(l.due(Instant::now()));
        l.failed("Connection refused", Instant::now());
        assert_eq!(l.tries, 1);
        assert!(!l.due(Instant::now()));
        assert!(l.due(Instant::now() + Duration::from_secs(2)));
    }

    fn fake_client() -> Client {
        let mut welcome = Vec::new();
        haetty_proto::wire::write_msg(
            &mut welcome,
            &haetty_proto::DaemonMsg::Welcome { version: haetty_proto::wire::VERSION, daemon_pid: 1 },
        )
        .unwrap();
        let stream = haetty_proto::transport::Stream::pipes(std::io::Cursor::new(welcome), std::io::sink());
        Client::over(stream, Role::Control, "test").unwrap()
    }

    fn up_link(host: &str) -> Link {
        let mut l = Link::new(host);
        l.trying_ts = true;
        l.connected(fake_client());
        l
    }

    #[test]
    fn a_new_tab_from_fleet_is_refused_once_the_link_is_down_though_the_list_still_says_connected() {
        let host = "kim@pauli";
        let mut l = up_link(host);
        assert_eq!(not_up(Some(&l), host), None);
        l.lost(Instant::now());
        let why = Some("pauli is not connected".to_string());
        assert_eq!(not_up(Some(&l), host), why);
        assert_eq!(not_up(None, host), why);
        let src = include_str!("app_fleet.rs").replace("\r\n", "\n");
        let keys = &src[src.find("    pub(super) fn fleet_key").unwrap()..];
        let keys: String = keys[..keys.find("\n    }").unwrap()].split_whitespace().collect();
        let asked = "Key::New(host)=>matchcrate::bridges::not_up(self.link_of(&host),&host){Some(why)=>self.fleet_note(why),None=>self.fleet_new(&host),}";
        assert!(keys.contains(asked));
        assert_eq!(keys.matches("fleet_new(").count(), 1);
    }

    fn held_by(link: &Link) -> (Stream, std::sync::mpsc::Receiver<&'static str>) {
        let (tell, told) = std::sync::mpsc::channel();
        let ssh = Stream::program(std::io::empty(), std::io::sink(), 4242, move || tell.send("ended").unwrap());
        *link.attempt.held() = Some(ssh.try_clone().unwrap());
        (ssh, told)
    }

    const HEARD: Duration = Duration::from_secs(30);

    #[test]
    fn an_attempt_given_up_ends_its_ssh_through_the_process_it_holds() {
        let mut link = Link::new("kim@pauli");
        let (ssh, told) = held_by(&link);
        assert!(told.try_recv().is_err());
        link.retry_now();
        assert_eq!(told.recv_timeout(HEARD), Ok("ended"));
        assert!(link.attempt.held().is_none());
        drop(ssh);
        assert!(told.recv_timeout(HEARD).is_err(), "once");
    }

    #[test]
    fn an_ssh_that_was_ended_with_its_attempt_is_not_ended_again_by_the_failure() {
        let mut link = Link::new("kim@pauli");
        let (ssh, told) = held_by(&link);
        ssh.shutdown();
        assert_eq!(told.try_recv(), Ok("ended"));
        link.failed("ssh: connect to host pauli port 22: Connection refused", Instant::now());
        drop(ssh);
        assert!(told.recv_timeout(HEARD).is_err(), "the ended process is let go and nothing is ended by its number");
    }

    #[test]
    fn a_connection_s_ssh_is_ended_when_it_is_lost_and_not_when_only_the_attempt_is_dropped() {
        let mut link = up_link("kim@pauli");
        let (ssh, told) = held_by(&link);
        link.drop_attempt();
        assert!(told.recv_timeout(Duration::from_millis(200)).is_err(), "the connection goes on");
        *link.attempt.held() = Some(ssh.try_clone().unwrap());
        link.lost(Instant::now());
        assert_eq!(told.recv_timeout(HEARD), Ok("ended"));
    }

    fn secs(n: u64) -> Duration {
        Duration::from_secs(n)
    }

    #[test]
    fn a_link_that_drops_waits_one_second_and_each_failed_try_doubles_the_wait_up_to_thirty() {
        let t0 = Instant::now();
        let mut l = up_link("kim@pauli.tail1.ts.net");
        assert!(matches!(l.state, State::Up) && l.tries == 0 && l.was_up);
        l.lost(t0);
        assert!(l.client.is_none());
        assert_eq!(l.next(), Some(t0 + secs(1)));
        assert!(!l.due(t0) && !l.due(t0 + secs(1) - Duration::from_nanos(1)) && l.due(t0 + secs(1)));
        assert_eq!(l.line().as_deref(), Some(LOST_LINE));
        let mut clock = t0 + secs(1);
        for wait in [2, 4, 8, 16, 30, 30, 30] {
            l.failed("no answer from pauli on the tailnet (connection refused)", clock);
            assert_eq!(l.next(), Some(clock + secs(wait)), "after {} failure(s)", l.tries);
            assert!(!l.due(clock + secs(wait) - Duration::from_nanos(1)));
            assert_eq!(l.line().as_deref(), Some(LOST_LINE), "a link that was up keeps saying it reconnects");
            clock += secs(wait);
            assert!(l.due(clock));
        }
    }

    #[test]
    fn a_daemon_that_welcomes_and_closes_at_once_is_tried_on_the_back_off_until_a_link_stays_up_ten_seconds() {
        let mut l = up_link("kim@pauli.tail1.ts.net");
        for wait in [1, 2, 4, 8, 16, 30, 30] {
            let now = Instant::now();
            l.lost(now);
            assert_eq!(l.next(), Some(now + secs(wait)), "a drop right after the welcome waits {wait} s");
            l.connected(fake_client());
        }
        let later = Instant::now() + secs(10);
        l.lost(later);
        assert_eq!(l.next(), Some(later + secs(1)), "a link that stayed up 10 s starts the back off over");
        l.connected(fake_client());
        let now = Instant::now();
        l.lost(now);
        assert_eq!(l.next(), Some(now + secs(2)));
        l.retry_now();
        l.connected(fake_client());
        let now = Instant::now();
        l.lost(now);
        assert_eq!(l.next(), Some(now + secs(1)), "Enter starts the back off over");
    }

    #[test]
    fn the_log_of_a_lost_link_names_the_wait_that_was_set() {
        let mut l = up_link("kim@pauli.tail1.ts.net");
        for wait in [1, 2, 4, 8, 16, 30, 30] {
            let now = Instant::now();
            l.lost(now);
            assert_eq!(l.next(), Some(now + secs(wait)));
            assert_eq!(l.lost_text(now), format!("connection lost, the next try in {wait} s"));
            l.connected(fake_client());
        }
    }

    #[test]
    fn a_host_that_keeps_refusing_with_a_retryable_reason_is_tried_on_the_back_off_and_not_in_a_storm() {
        let mut l = Link::new("kim@pauli.tail1.ts.net");
        let t0 = Instant::now();
        l.trying_ts = true;
        let mut tried = vec![];
        for s in 0..=600u64 {
            let now = t0 + secs(s);
            if l.due(now) {
                tried.push(s);
                l.failed("refused by pauli: whois failed", now);
            }
        }
        let mut want = vec![0, 2, 6, 14, 30];
        want.extend((60..=600).step_by(30));
        assert_eq!(tried, want);
        assert_eq!(l.line().as_deref(), Some("refused by pauli: whois failed · retrying"));
    }

    #[test]
    fn a_host_that_denies_after_the_drop_stops_the_tries_until_enter() {
        let t0 = Instant::now();
        let mut l = up_link("kim@pauli.tail1.ts.net");
        l.lost(t0);
        assert_eq!(l.line().as_deref(), Some(LOST_LINE));
        l.failed("refused by pauli: not allowed", t0 + secs(1));
        assert!(matches!(l.state, State::Stopped(_)));
        assert_eq!(l.next(), None);
        for s in [1, 2, 60, 3600, 86_400] {
            assert!(!l.due(t0 + secs(s)), "{s} s after the refusal");
        }
        assert_eq!(l.line().as_deref(), Some("refused by pauli: not allowed · Enter to retry"));
        l.lost(t0 + secs(5));
        assert!(matches!(l.state, State::Stopped(_)), "a late drop report does not restart the tries");
        l.retry_now();
        assert!(l.due(Instant::now()) && l.tries == 0);
    }

    #[test]
    fn a_link_that_comes_back_starts_the_back_off_over_and_no_longer_says_it_reconnects() {
        let t0 = Instant::now();
        let mut l = up_link("kim@pauli.tail1.ts.net");
        l.lost(t0);
        for _ in 0..4 {
            l.failed("no answer from pauli on the tailnet (timed out)", t0);
        }
        assert_eq!(l.tries, 4);
        l.connected(fake_client());
        assert!(matches!(l.state, State::Up) && l.tries == 0 && l.line().is_none() && l.by_ts());
        l.lost(t0 + secs(100));
        assert_eq!(l.next(), Some(t0 + secs(101)));
    }

    #[test]
    fn a_link_that_hears_nothing_is_lost_after_forty_five_seconds_and_is_pinged_every_fifteen() {
        let mut l = up_link("kim@pauli.tail1.ts.net");
        let heard = l.client.as_ref().unwrap().heard();
        let pinged = l.pinged;
        assert!(!l.tick(heard + secs(1)));
        assert_eq!(l.pinged, pinged, "no ping before fifteen seconds");
        assert!(!l.tick(pinged + PING_EVERY));
        assert_eq!(l.pinged, pinged + PING_EVERY);
        assert!(!l.tick(heard + SILENT));
        assert!(l.tick(heard + SILENT + Duration::from_nanos(1)));
        l.lost(heard + SILENT);
        assert!(!l.tick(heard + secs(3600)), "a lost link is not reported again");
        assert_eq!(l.next(), Some(heard + SILENT + secs(1)));
    }

    #[cfg(windows)]
    mod on_a_console {
        use super::super::*;
        use std::path::{Path, PathBuf};
        use std::sync::mpsc::{channel, Receiver};

        use haetty_core::PtyOptions;
        use haetty_proto::paths::Endpoint;
        use haetty_testkit::fake;
        use windows_sys::Win32::Foundation::{CloseHandle, HANDLE, HWND, WAIT_OBJECT_0};
        use windows_sys::Win32::System::Threading::{
            GetCurrentProcess, GetProcessHandleCount, OpenProcess, WaitForSingleObject, PROCESS_SYNCHRONIZE,
        };

        #[link(name = "user32")]
        extern "system" {
            fn EnumWindows(each: unsafe extern "system" fn(HWND, isize) -> i32, told: isize) -> i32;
            fn GetWindowThreadProcessId(window: HWND, process: *mut u32) -> u32;
            fn IsWindowVisible(window: HWND) -> i32;
        }

        const ALONE: &str = "HAETTY_TEST_LINKS_ALONE";
        const BEFORE: &str = "The authenticity of host 'fake (10.9.8.7)' can't be established.";
        const QUESTION: &str = "me@fake's password for the vault";
        const SECRET: &str = "correct horse battery";
        const MARKER: &str = "typed-marker-7f3a91";

        fn question(n: usize) -> String {
            format!("{QUESTION} ({n}):")
        }

        struct Told {
            lines: Arc<Mutex<Vec<(u64, String, bool)>>>,
            outcome: Receiver<(u64, Connected)>,
        }

        impl Told {
            fn asked_within(&self, n: usize, seconds: u64) -> bool {
                let end = Instant::now() + Duration::from_secs(seconds);
                let asked =
                    || self.lines.lock().unwrap().iter().any(|(_, text, open)| *open && text.trim() == question(n));
                while !asked() {
                    if Instant::now() >= end {
                        return false;
                    }
                    std::thread::sleep(Duration::from_millis(5));
                }
                true
            }

            fn outcome_within(&self, seconds: u64) -> (u64, Connected) {
                self.outcome.recv_timeout(Duration::from_secs(seconds)).unwrap_or_else(|e| {
                    let alive = haetty_testkit::platform::started_by(std::process::id());
                    panic!("an outcome: {e} after {seconds} s; one of these may hold the attempt's pipes: {alive:?}")
                })
            }

            fn shown_on(&self, link: &mut Link) {
                if let Some((gen, text, open)) = self.lines.lock().unwrap().last().cloned() {
                    if gen == link.gen {
                        link.prompt = text;
                        link.open = open;
                    }
                }
            }
        }

        fn start(link: &mut Link, cmd: Command) -> Told {
            let lines = Arc::new(Mutex::new(Vec::new()));
            let (done, outcome) = channel();
            let told = lines.clone();
            link.start(
                cmd,
                move |gen, connected| {
                    let _ = done.send((gen, connected));
                },
                move |gen, text, open| told.lock().unwrap().push((gen, text, open)),
            );
            Told { lines, outcome }
        }

        fn hosts(dir: &Path) -> [PtyOptions; 2] {
            let own = PtyOptions { conpty_sideload: false, conpty_embedded: false, ..PtyOptions::default() };
            let shipped =
                PtyOptions { conpty_sideload: false, conpty_dir: Some(dir.join("conpty")), ..PtyOptions::default() };
            [own, shipped]
        }

        fn asking(exe: &Path, more: &[&str]) -> Command {
            let mut cmd = Command::new(exe);
            cmd.args(["--prompt", &format!("{QUESTION} ({{n}}): "), "--secret", SECRET]).args(more);
            cmd
        }

        fn typed(link: &Link, text: &str) {
            for key in text.chars() {
                let key = key.to_string();
                link.answer(&key_bytes(&key, Some(&key), false).expect("a key of text"));
            }
            link.answer(&key_bytes("enter", None, false).unwrap());
        }

        struct Program {
            pid: u32,
            process: HANDLE,
        }

        impl Program {
            fn of(link: &Link) -> Program {
                let end = Instant::now() + Duration::from_secs(20);
                loop {
                    let pid = link.attempt.held().as_ref().and_then(|stream| stream.child_pid());
                    if let Some(pid) = pid {
                        let process = unsafe { OpenProcess(PROCESS_SYNCHRONIZE, 0, pid) };
                        assert!(!process.is_null(), "the attempt's program {pid} runs");
                        return Program { pid, process };
                    }
                    assert!(Instant::now() < end, "the attempt started no program");
                    std::thread::sleep(Duration::from_millis(2));
                }
            }

            fn gone_within(&self, wait: Duration) -> bool {
                unsafe { WaitForSingleObject(self.process, wait.as_millis() as u32) == WAIT_OBJECT_0 }
            }
        }

        impl Drop for Program {
            fn drop(&mut self) {
                unsafe { CloseHandle(self.process) };
            }
        }

        fn daemon(dir: &Path) -> Endpoint {
            let endpoint = Endpoint(haetty_testkit::platform::endpoint_path(dir));
            drop(haetty_daemon::spawn(haetty_daemon::Config {
                endpoint: endpoint.clone(),
                state_dir: dir.join("state"),
                run_dir: dir.join("rt"),
                idle_exit: None,
                health_every: haetty_daemon::HEALTH_EVERY,
            }));
            let end = Instant::now() + Duration::from_secs(10);
            while Client::connect(&endpoint, Role::Observe, "test").is_err() {
                assert!(Instant::now() < end, "the daemon did not start");
                std::thread::sleep(Duration::from_millis(20));
            }
            endpoint
        }

        fn handles() -> u32 {
            let mut count = 0u32;
            assert_ne!(unsafe { GetProcessHandleCount(GetCurrentProcess(), &mut count) }, 0, "GetProcessHandleCount");
            count
        }

        fn windows_shown_and_none_for(program: &Program) -> usize {
            unsafe extern "system" fn each(window: HWND, told: isize) -> i32 {
                let owners = &mut *(told as *mut Vec<u32>);
                let mut owner = 0u32;
                if IsWindowVisible(window) != 0 && GetWindowThreadProcessId(window, &mut owner) != 0 {
                    owners.push(owner);
                }
                1
            }
            let mut owners: Vec<u32> = Vec::new();
            unsafe { EnumWindows(each, &mut owners as *mut Vec<u32> as isize) };
            let mut mine = vec![program.pid];
            for (pid, name) in haetty_testkit::platform::started_by(std::process::id()) {
                if ["conhost.exe", "openconsole.exe", "ssh.exe"].contains(&name.to_lowercase().as_str()) {
                    mine.push(pid);
                }
            }
            let shown: Vec<&u32> = owners.iter().filter(|owner| mine.contains(owner)).collect();
            assert!(shown.is_empty(), "a window of the attempt's program or of a console host is shown: {shown:?}");
            owners.len()
        }

        fn window_log() -> &'static Path {
            static LOG: std::sync::OnceLock<PathBuf> = std::sync::OnceLock::new();
            LOG.get_or_init(|| {
                let log = haetty_testkit::run_dir("link-window-log").join("window.log");
                let file = std::fs::File::create(&log).unwrap();
                let logger =
                    Box::leak(Box::new(crate::Logger { level: log::LevelFilter::Trace, file: Some(Mutex::new(file)) }));
                assert!(log::set_logger(logger).is_ok(), "no other test sets the process's logger");
                log::set_max_level(log::LevelFilter::Trace);
                log
            })
        }

        fn written_in(dir: &Path, host: &str) -> String {
            let mut written = std::fs::read_to_string(window_log()).unwrap();
            assert!(written.contains(&format!("remote {host}: ssh asks a question on the tab's line")), "{written}");
            written.push_str(&std::fs::read_to_string(dir.join("state").join("events.log")).unwrap_or_default());
            written
        }

        #[test]
        fn a_question_waits_on_the_line_and_the_typed_answer_logs_in() {
            let dir = haetty_testkit::run_dir("link-asks");
            let exe = dir.join("ssh.exe");
            fake::asking(&exe);
            window_log();
            let endpoint = daemon(&dir);
            let pipe = endpoint.0.to_string_lossy().trim_start_matches(r"\\.\pipe\").to_string();
            for (k, host) in hosts(&dir).into_iter().enumerate() {
                let mut link = Link::new("me@fake");
                link.console = host;
                let before = format!("{BEFORE}\\n");
                let told = start(
                    &mut link,
                    asking(&exe, &["--before", &before, "--pipe", &pipe, "--after", "Last login: never\\n"]),
                );
                assert_eq!(link.summary(), "connecting");
                assert!(told.asked_within(1, 30), "host {k}: the question reached the link: {:?}", told.lines);
                told.shown_on(&mut link);
                assert!(link.asks(), "host {k}");
                assert_eq!(link.line(), Some(format!("fake: {}", question(1))), "host {k}");
                assert_eq!(link.summary(), "ssh asks a question on the tab's line");
                log::info!("remote {}: {} (try {})", crate::hosts::short(&link.host), link.summary(), link.tries);
                let program = Program::of(&link);
                let found = fake::asking_found(&exe, program.pid).expect("the program wrote what it found");
                assert!(
                    found.starts_with(&format!("std=3,3,3 console={} window=", program.pid))
                        && !found.ends_with("window=visible"),
                    "host {k}: pipes as its standard handles, alone on a console that shows no window: {found}"
                );
                println!(
                    "host {k}: no window of the program or a console host among {} shown",
                    windows_shown_and_none_for(&program)
                );
                typed(&link, MARKER);
                assert!(told.asked_within(2, 30), "host {k}: a wrong answer shows the next question: {:?}", told.lines);
                told.shown_on(&mut link);
                assert!(link.asks() && link.line() == Some(format!("fake: {}", question(2))), "host {k}");
                assert!(told.outcome.try_recv().is_err(), "host {k}: and the attempt goes on");
                typed(&link, SECRET);
                let (gen, connected) = told.outcome_within(30);
                assert_eq!(gen, link.gen);
                let (client, sessions) = connected.0.unwrap_or_else(|e| panic!("host {k}: no login: {e}"));
                assert!(sessions.is_empty());
                link.connected(client);
                assert!(matches!(link.state, State::Up) && link.up().is_some() && link.line().is_none());
                let end = Instant::now() + Duration::from_secs(20);
                while !told.lines.lock().unwrap().iter().any(|(_, text, _)| text.contains("Last login")) {
                    assert!(Instant::now() < end, "host {k}: the console's later line was not told");
                    std::thread::sleep(Duration::from_millis(5));
                }
                told.shown_on(&mut link);
                assert!(!link.asks() && link.line().is_none(), "host {k}: what the console says later changes nothing");
                assert_eq!(link.summary(), "connected");
                assert!(link.up().unwrap().list_sessions().is_ok(), "host {k}: the connection works on");
                assert!(
                    !program.gone_within(Duration::from_millis(300)),
                    "host {k}: the program runs while the link is up"
                );
                drop(link);
                assert!(program.gone_within(Duration::from_secs(10)), "host {k}: the link's end ended its program");
            }
            let written = written_in(&dir, "fake");
            for kept in [QUESTION, "password for the vault", BEFORE, SECRET, MARKER] {
                assert!(!written.contains(kept), "neither a question nor an answer is written anywhere: {kept:?}");
            }
        }

        struct TestSshd {
            script: std::process::Child,
            says: Receiver<String>,
            named: Vec<(String, String)>,
        }

        impl TestSshd {
            fn start() -> Option<TestSshd> {
                use std::io::BufRead;
                use std::os::windows::process::CommandExt;
                const CREATE_NO_WINDOW: u32 = 0x0800_0000;
                let file = Path::new(env!("CARGO_MANIFEST_DIR")).join(r"..\..\scripts\e2e\windows\link-sshd.ps1");
                let mut starting = Command::new("pwsh");
                starting
                    .args(["-NoProfile", "-ExecutionPolicy", "Bypass", "-File"])
                    .arg(&file)
                    .stdin(Stdio::piped())
                    .stdout(Stdio::piped())
                    .stderr(Stdio::null())
                    .creation_flags(CREATE_NO_WINDOW);
                let mut script = match haetty_core::SpawnSerial::spawn_serial(&mut starting) {
                    Ok(script) => script,
                    Err(e) => {
                        println!("SKIP the real ssh.exe: no pwsh to start the test sshd with ({e})");
                        return None;
                    }
                };
                let (say, says) = channel();
                let out = std::io::BufReader::new(script.stdout.take().unwrap());
                std::thread::spawn(move || {
                    for line in out.lines().map_while(Result::ok) {
                        if say.send(line).is_err() {
                            break;
                        }
                    }
                });
                let mut sshd = TestSshd { script, says, named: vec![] };
                loop {
                    let line =
                        sshd.says.recv_timeout(Duration::from_secs(180)).expect("link-sshd.ps1 says READY or SKIP");
                    if let Some((name, value)) = line.strip_prefix("NAMED ").and_then(|l| l.split_once(' ')) {
                        sshd.named.push((name.into(), value.into()));
                    } else if line == "READY" {
                        return Some(sshd);
                    } else if line.starts_with("SKIP ") {
                        println!("{line}");
                        return None;
                    } else {
                        assert!(!line.starts_with("FAIL ") && !line.starts_with("TOTAL "), "the test sshd: {line}");
                    }
                }
            }

            fn named(&self, name: &str) -> Vec<&str> {
                self.named.iter().filter(|(n, _)| n == name).map(|(_, value)| value.as_str()).collect()
            }

            fn checked(mut self, connections: usize, logins: usize) -> Vec<String> {
                use std::io::Write;
                let mut input = self.script.stdin.take().unwrap();
                writeln!(input, "{connections} {logins}").unwrap();
                drop(input);
                let mut said = vec![];
                while let Ok(line) = self.says.recv_timeout(Duration::from_secs(120)) {
                    let last = line.starts_with("TOTAL ");
                    said.push(line);
                    if last {
                        break;
                    }
                }
                said
            }
        }

        impl Drop for TestSshd {
            fn drop(&mut self) {
                drop(self.script.stdin.take());
                let end = Instant::now() + Duration::from_secs(60);
                while matches!(self.script.try_wait(), Ok(None)) && Instant::now() < end {
                    std::thread::sleep(Duration::from_millis(100));
                }
            }
        }

        fn real_question(told: &Told, question: &str, told_before: usize, or_after: Option<Duration>) -> bool {
            let end = Instant::now() + or_after.unwrap_or(Duration::from_secs(60));
            loop {
                let lines = told.lines.lock().unwrap();
                if lines.iter().skip(told_before).any(|(_, text, open)| *open && text.starts_with(question)) {
                    return true;
                }
                drop(lines);
                if Instant::now() >= end {
                    return or_after.is_some();
                }
                std::thread::sleep(Duration::from_millis(5));
            }
        }

        #[test]
        fn the_real_ssh_s_questions_wait_on_the_line() {
            let Some(sshd) = TestSshd::start() else { return };
            let ([ssh], [host], [passphrase], [first, second]) = (
                &sshd.named("ssh")[..],
                &sshd.named("host")[..],
                &sshd.named("passphrase")[..],
                &sshd.named("config")[..],
            ) else {
                panic!("link-sshd.ps1 names one ssh, host and passphrase and two configs: {:?}", sshd.named)
            };
            let (ssh, host, passphrase, configs) =
                (ssh.to_string(), host.to_string(), passphrase.to_string(), [*first, *second].map(String::from));
            let dir = haetty_testkit::run_dir("link-real-ssh");
            let joins = dir.join("joins.exe");
            fake::asking(&joins);
            window_log();
            let endpoint = daemon(&dir);
            let pipe = endpoint.0.to_string_lossy().trim_start_matches(r"\\.\pipe\").to_string();
            let there = format!("'{}' --tries 0 --pipe {pipe}", joins.to_string_lossy().replace('\\', "/"));
            let command = |config: &str| {
                let mut cmd = Command::new(&ssh);
                cmd.args(["-F", config, "-T", "--", &host, &there]);
                for name in ["SSH_AUTH_SOCK", "SSH_AGENT_PID", "SSH_ASKPASS", "SSH_ASKPASS_REQUIRE", "DISPLAY"] {
                    cmd.env_remove(name);
                }
                cmd
            };
            let (host, passphrase) = (host.as_str(), passphrase.as_str());
            let again = Some(Duration::from_secs(5));
            for (k, console) in hosts(&dir).into_iter().enumerate() {
                let config = configs[k].as_str();
                let mut link = Link::new(host);
                link.console = console.clone();
                let told = start(&mut link, command(config));
                assert!(real_question(&told, "Are you sure you want to continue connecting", 0, None), "host {k}");
                told.shown_on(&mut link);
                assert!(
                    link.asks() && link.line().is_some_and(|l| l.contains("(yes/no")),
                    "host {k}: {:?}",
                    link.line()
                );
                log::info!("remote {}: {} (try {})", crate::hosts::short(&link.host), link.summary(), link.tries);
                let program = Program::of(&link);
                let shown = windows_shown_and_none_for(&program);
                println!("REAL host {k}: the host-key question waits on the line; no window of ssh.exe or a console host among the {shown} the desktop shows");
                typed(&link, "yes");
                assert!(real_question(&told, "Enter passphrase for key", 0, None), "host {k}");
                told.shown_on(&mut link);
                assert!(link.asks() && link.line().is_some_and(|l| l.contains("Enter passphrase for key")));
                println!("REAL host {k}: yes was taken, the passphrase question waits on the line");
                let told_before = told.lines.lock().unwrap().len();
                typed(&link, MARKER);
                assert!(real_question(&told, "Enter passphrase for key", told_before, again));
                assert!(told.outcome.try_recv().is_err(), "host {k}: a wrong passphrase ended the attempt");
                told.shown_on(&mut link);
                assert!(link.line().is_some_and(|l| l.contains("Enter passphrase for key")), "host {k}");
                println!("REAL host {k}: a wrong passphrase: the question waits again");
                typed(&link, passphrase);
                let (_, connected) = told.outcome_within(60);
                let (client, _) = connected.0.unwrap_or_else(|e| panic!("host {k}: no login: {e}"));
                link.connected(client);
                assert!(link.up().is_some_and(|c| c.list_sessions().is_ok()), "host {k}");
                println!("REAL host {k}: the typed passphrase logged in; the daemon behind the connection answers");
                drop(link);
                assert!(program.gone_within(Duration::from_secs(10)), "host {k}: the link's end ended ssh.exe");
                println!("REAL host {k}: the link's end ended ssh.exe");

                let mut link = Link::new(host);
                link.console = console;
                let told = start(&mut link, command(config));
                let mut told_before = 0;
                for wrong in 1..=3 {
                    let asked_again = again.filter(|_| wrong > 1);
                    assert!(real_question(&told, "Enter passphrase for key", told_before, asked_again), "host {k}");
                    told.shown_on(&mut link);
                    told_before = told.lines.lock().unwrap().len();
                    typed(&link, "not the passphrase");
                }
                let (_, connected) = told.outcome_within(60);
                let why = connected.0.err().expect("three wrong passphrases log in nowhere");
                assert!(why.contains("Permission denied"), "host {k}: ssh's last words are kept");
                link.failed(&why, Instant::now());
                assert!(matches!(&link.state, State::Stopped(w) if w == "the login was refused"), "host {k}");
                println!("REAL host {k}: three wrong passphrases: the login was refused, no retry by itself");
            }
            let written = written_in(&dir, crate::hosts::short(host));
            for kept in ["passphrase", "continue connecting", "authenticity", "fingerprint", passphrase, MARKER] {
                assert!(!written.contains(kept), "neither a question nor an answer is written anywhere: {kept:?}");
            }
            println!("REAL the window's log and the daemon's event log hold no question and no answer");
            let said = sshd.checked(4, 2);
            for line in &said {
                println!("REAL link-sshd.ps1: {line}");
            }
            assert!(
                !said.iter().any(|l| l.starts_with("FAIL ")) && said.last().is_some_and(|l| l.ends_with(", 0 failed")),
                "the test sshd's side: {said:?}"
            );
        }

        #[test]
        fn ctrl_c_ends_the_attempt_and_a_refused_login_stops_the_retries() {
            let dir = haetty_testkit::run_dir("link-refused");
            let exe = dir.join("ssh.exe");
            fake::asking(&exe);
            for (k, host) in hosts(&dir).into_iter().enumerate() {
                let mut link = Link::new("me@fake");
                link.console = host.clone();
                let told = start(&mut link, asking(&exe, &[]));
                assert!(told.asked_within(1, 30), "host {k}");
                told.shown_on(&mut link);
                let program = Program::of(&link);
                link.answer(&key_bytes("c", Some("c"), true).unwrap());
                assert!(program.gone_within(Duration::from_secs(10)), "host {k}: Ctrl+C ended the program");
                let (_, connected) = told.outcome_within(30);
                link.failed(&connected.0.err().expect("no login"), Instant::now());
                assert!(matches!(link.state, State::Lost { .. }), "host {k}: {:?}", link.state);
                assert_eq!(link.tries, 1, "host {k}: the next try comes by itself");

                let mut link = Link::new("me@fake");
                link.console = host;
                let told = start(&mut link, asking(&exe, &["--tries", "2"]));
                for asked in 1..=2 {
                    assert!(told.asked_within(asked, 30), "host {k}: question {asked}");
                    told.shown_on(&mut link);
                    typed(&link, "not it");
                }
                let (_, connected) = told.outcome_within(30);
                let why = connected.0.err().expect("no login");
                assert!(why.contains("Permission denied"), "host {k}: ssh's last words are kept: {why}");
                told.shown_on(&mut link);
                link.failed(&why, Instant::now());
                assert_eq!(link.line().as_deref(), Some("fake: the login was refused · Enter to retry"), "host {k}");
            }
            haetty_testkit::remove_dir_all(&dir);
        }

        #[test]
        fn an_attempt_given_up_while_it_asks_is_ended_at_once() {
            let dir = haetty_testkit::run_dir("link-given-up");
            let exe = dir.join("ssh.exe");
            fake::asking(&exe);
            for (k, host) in hosts(&dir).into_iter().enumerate() {
                let mut link = Link::new("me@fake");
                link.console = host;
                let told = start(&mut link, asking(&exe, &[]));
                assert!(told.asked_within(1, 30), "host {k}");
                let program = Program::of(&link);
                let given_up = Instant::now();
                link.retry_now();
                let returned = given_up.elapsed();
                assert!(program.gone_within(Duration::from_secs(10)), "host {k}: its program was ended");
                println!("host {k}: given up in {returned:?}, its program gone {:?} after that", given_up.elapsed());
                assert!(returned < Duration::from_millis(500), "host {k}: giving up does not wait: {returned:?}");
                assert!(matches!(link.state, State::Lost { .. }) && link.line().as_deref() == Some("fake: connecting"));
                let (gen, connected) = told.outcome_within(30);
                assert!(
                    gen != link.gen && connected.0.is_err(),
                    "host {k}: the old attempt's outcome is not this one's"
                );
            }
            haetty_testkit::remove_dir_all(&dir);
        }

        #[test]
        fn starts_and_gives_up_a_hundred_attempts() {
            let Some(dir) = std::env::var_os(ALONE).map(PathBuf::from) else { return };
            let exe = dir.join("ssh.exe");
            let me = std::process::id();
            let settled = |what: &str| {
                let end = Instant::now() + Duration::from_secs(60);
                loop {
                    let left = haetty_testkit::platform::started_by(me);
                    if left.is_empty() {
                        return;
                    }
                    assert!(Instant::now() < end, "{what}: left behind: {left:?}");
                    std::thread::sleep(Duration::from_millis(200));
                }
            };
            for (k, host) in hosts(&dir).into_iter().enumerate() {
                let attempt = |round: usize| {
                    let mut link = Link::new("me@fake");
                    link.console = host.clone();
                    let told = start(&mut link, asking(&exe, &[]));
                    match round % 4 {
                        0 => assert!(told.asked_within(1, 30), "host {k} round {round}"),
                        1 => {}
                        _ => std::thread::sleep(Duration::from_millis([1u64, 3, 6, 10, 15, 22, 30, 45, 70][round % 9])),
                    }
                    if round.is_multiple_of(2) {
                        link.retry_now();
                    }
                    drop(link);
                    told
                };
                drop(attempt(0));
                settled("the first attempt");
                let (handles_before, threads_before) = (handles(), haetty_testkit::platform::threads_of(me));
                let told: Vec<Told> = (0..100).map(attempt).collect();
                for t in &told {
                    assert!(
                        t.outcome.recv_timeout(Duration::from_secs(60)).is_ok_and(|(_, c)| c.0.is_err()),
                        "host {k}"
                    );
                }
                drop(told);
                settled("a hundred attempts");
                let end = Instant::now() + Duration::from_secs(30);
                let mut threads = haetty_testkit::platform::threads_of(me);
                while threads > threads_before && Instant::now() < end {
                    std::thread::sleep(Duration::from_millis(200));
                    threads = haetty_testkit::platform::threads_of(me);
                }
                let handles_after = handles();
                println!(
                    "host {k}: 100 attempts; handles {handles_before} before, {handles_after} after; threads \
                     {threads_before} before, {threads} after; no program and no console host left"
                );
                assert!(threads <= threads_before, "host {k}: threads {threads_before} before, {threads} after");
                assert!(handles_after <= handles_before + 8, "host {k}: handles {handles_before}, {handles_after}");
            }
        }

        #[test]
        fn a_hundred_attempts_started_and_given_up_leave_nothing() {
            let dir = haetty_testkit::run_dir("link-hundred");
            fake::asking(&dir.join("ssh.exe"));
            let name = "bridges::tests::on_a_console::starts_and_gives_up_a_hundred_attempts";
            let mut alone = Command::new(std::env::current_exe().unwrap());
            alone
                .args(["--exact", name, "--nocapture"])
                .env(ALONE, &dir)
                .stdin(Stdio::null())
                .stdout(Stdio::piped())
                .stderr(Stdio::piped());
            let started = haetty_core::SpawnSerial::spawn_serial(&mut alone).unwrap();
            let out = started.wait_with_output().unwrap();
            let said = format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
            assert!(out.status.success(), "{said}");
            let rows: Vec<&str> = said.lines().filter(|l| l.contains("100 attempts")).collect();
            for row in &rows {
                println!("{row}");
            }
            assert_eq!(rows.len(), 2, "{said}");
            haetty_testkit::remove_dir_all(&dir);
        }
    }
}
