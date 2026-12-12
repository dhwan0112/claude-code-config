//! Remote-daemon tabs' connections (design/14 §14.8, stage R2): one `ssh HOST haetty bridge` per host, shared by the
//! host's tabs; back-off while the window is open; refusals that will not change stop the retries; a silent drop is
//! seen by a query every 15 s that is not answered within 45 s (decision 4). On Unix ssh gets a terminal of its own as
//! its controlling terminal: a password, OTP or host-key question waits on the tab's line, and only the keys the
//! person types there reach it (decision 20). haetty neither keeps nor logs what goes through that terminal.

use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use haetty_proto::client::Spawned;
use haetty_proto::wire::SessionInfo;
use haetty_proto::{Client, Role};

pub const LOST_LINE: &str = "connection lost · reconnecting";
pub const PING_EVERY: Duration = Duration::from_secs(15);
pub const SILENT: Duration = Duration::from_secs(45);
const STEPS: [u64; 6] = [1, 2, 4, 8, 16, 30];

pub fn backoff(tries: u32) -> Duration {
    Duration::from_secs(STEPS[(tries as usize).min(STEPS.len() - 1)])
}

/// What the link thread hands back: the client and the remote daemon's sessions, or why not.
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

/// Whether a failed connection is worth another try by itself: a changed host key, a refused login and a remote
/// haetty that will not speak with this one stay as they are until the person acts.
pub fn verdict(text: &str) -> Verdict {
    let t = text.trim();
    let named = [
        ("Host key verification failed", "the host key is not the known one"),
        ("REMOTE HOST IDENTIFICATION HAS CHANGED", "the host key changed"),
        ("Permission denied", "the login was refused"),
        ("Too many authentication failures", "the login was refused"),
    ];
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
    pub client: Option<Client>,
    pub state: State,
    pub tries: u32,
    /// ssh's last line on its terminal while connecting; shown, never logged.
    pub prompt: String,
    /// That line is still open: ssh waits for an answer on it.
    pub open: bool,
    pub gen: u64,
    pub pinged: Instant,
    /// Whether the link was up once: a later loss is "connection lost".
    pub was_up: bool,
    tty: Option<Tty>,
    pid: Arc<AtomicU32>,
}

impl Link {
    pub fn new(host: &str) -> Link {
        Link {
            host: host.to_string(),
            client: None,
            state: State::Lost { next: Instant::now() },
            tries: 0,
            prompt: String::new(),
            open: false,
            gen: 0,
            pinged: Instant::now(),
            was_up: false,
            tty: None,
            pid: Arc::new(AtomicU32::new(0)),
        }
    }

    pub fn up(&self) -> Option<&Client> {
        if matches!(self.state, State::Up) {
            self.client.as_ref()
        } else {
            None
        }
    }

    /// The line a tab of this host shows while it has no session.
    pub fn line(&self) -> Option<String> {
        let h = crate::hosts::short(&self.host);
        match &self.state {
            State::Up => None,
            State::Connecting if !self.prompt.trim().is_empty() => Some(format!("{h}: {}", self.prompt.trim())),
            State::Lost { .. } | State::Connecting if self.was_up => Some(LOST_LINE.into()),
            State::Lost { .. } | State::Connecting => Some(format!("{h}: connecting")),
            State::Stopped(why) if self.versions_differ() => {
                Some(format!("{h}: {why} · Enter: haetty remote install {}", self.host))
            }
            State::Stopped(why) => Some(format!("{h}: {why} · Enter to retry")),
        }
    }

    /// Stopped because the remote haetty is another version (design/14 §14.8): Enter offers `haetty remote install`.
    pub fn versions_differ(&self) -> bool {
        matches!(&self.state, State::Stopped(w) if w.starts_with("remote haetty "))
    }

    /// The state for the log: never the question's words.
    pub fn summary(&self) -> &'static str {
        match &self.state {
            State::Up => "connected",
            State::Connecting if self.open => "ssh asks a question on the tab's line",
            State::Connecting => "connecting",
            State::Lost { .. } => "waiting to retry",
            State::Stopped(_) => "stopped until Enter",
        }
    }

    /// ssh waits for an answer on its terminal.
    pub fn asks(&self) -> bool {
        matches!(self.state, State::Connecting) && self.tty.is_some() && self.open
    }

    pub fn answer(&self, bytes: &[u8]) {
        if let Some(t) = &self.tty {
            t.write(bytes);
        }
    }

    /// The link's client saw the end or stayed silent: its tabs wait for the next try.
    pub fn lost(&mut self, now: Instant) {
        self.client = None;
        self.drop_attempt();
        if !matches!(self.state, State::Stopped(_)) {
            self.state = State::Lost { next: now + backoff(self.tries) };
        }
    }

    pub fn failed(&mut self, why: &str, now: Instant) {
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
        self.client = Some(client);
        self.state = State::Up;
        self.tries = 0;
        self.was_up = true;
        self.prompt.clear();
        self.open = false;
        self.tty = None;
        self.pinged = Instant::now();
    }

    /// Enter on a tab of this host: the next try at once, an attempt that still waits ended first.
    pub fn retry_now(&mut self) {
        self.drop_attempt();
        self.tries = 0;
        self.state = State::Lost { next: Instant::now() };
    }

    /// Ends an attempt that has not connected (its ssh, by its PID) and forgets its terminal.
    fn drop_attempt(&mut self) {
        self.gen += 1;
        self.prompt.clear();
        self.open = false;
        self.tty = None;
        let pid = self.pid.swap(0, Ordering::SeqCst);
        if pid != 0 && self.client.is_none() {
            end_pid(pid);
        }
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

    /// Starts `cmd` (`ssh … HOST haetty bridge`) off the UI thread; `done` gets the outcome, `said` each new line
    /// ssh writes on its terminal, both with this attempt's number.
    pub fn start(
        &mut self,
        cmd: Command,
        done: impl FnOnce(u64, Connected) + Send + 'static,
        said: impl Fn(u64, String, bool) + Send + 'static,
    ) {
        self.drop_attempt();
        self.state = State::Connecting;
        let gen = self.gen;
        let Prepared { cmd, stderr, tty } = with_tty(cmd, gen, said);
        self.tty = tty;
        self.pid = Arc::new(AtomicU32::new(0));
        let pid = self.pid.clone();
        let spawned = std::thread::Builder::new().name("haetty-link".into()).spawn(move || {
            let r = connect(cmd, stderr, &pid);
            done(gen, Connected(r));
        });
        if let Err(e) = spawned {
            self.failed(&e.to_string(), Instant::now());
        }
    }

    /// The ping of a link that is up, and whether it stayed silent too long (then it counts as lost).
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

fn connect(cmd: Command, stderr: Option<Stdio>, pid: &AtomicU32) -> Result<(Client, Vec<SessionInfo>), String> {
    let sp = Spawned::start_with(cmd, stderr).map_err(|e| format!("ssh: {e}"))?;
    pid.store(sp.stream.child_pid().unwrap_or(0), Ordering::SeqCst);
    let stream = sp.stream.try_clone().map_err(|e| e.to_string())?;
    let client = Client::over(stream, Role::Control, "gui").map_err(|e| sp.why(e).to_string())?;
    let live = client.list_sessions().map_err(|e| e.to_string())?;
    Ok((client, live))
}

#[cfg(unix)]
fn end_pid(pid: u32) {
    if let Ok(p) = i32::try_from(pid) {
        unsafe {
            libc::kill(p, libc::SIGTERM);
        }
    }
}

#[cfg(not(unix))]
fn end_pid(_pid: u32) {}

#[cfg(unix)]
struct Tty(std::fs::File);

#[cfg(unix)]
impl Tty {
    fn write(&self, bytes: &[u8]) {
        use std::io::Write;
        let _ = (&self.0).write_all(bytes);
    }
}

/// A command ready to start, with what stands at ssh's standard error and controlling terminal.
struct Prepared {
    cmd: Command,
    stderr: Option<Stdio>,
    tty: Option<Tty>,
}

/// `cmd` with a new terminal as its controlling terminal and standard error, without a display (ssh would ask
/// through `ssh-askpass` instead of its terminal, and forward X11): the terminal's other side is read by a thread of
/// its own that reports ssh's last line. Without a terminal, `cmd` as it is.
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

#[cfg(not(unix))]
struct Tty;

#[cfg(not(unix))]
impl Tty {
    fn write(&self, _bytes: &[u8]) {}
}

#[cfg(not(unix))]
fn with_tty(cmd: Command, _gen: u64, _said: impl Fn(u64, String, bool) + Send + 'static) -> Prepared {
    Prepared { cmd, stderr: None, tty: None }
}

/// The last line of a terminal's output as plain text (escape sequences and control characters left out): the open
/// line while it has text (a question waits there), else the last finished one.
#[cfg(unix)]
#[derive(Default)]
pub struct Line {
    done: String,
    open: String,
    esc: u8,
}

#[cfg(unix)]
impl Line {
    /// Takes more output; true when the line shown changed.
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

    /// The last line has not ended: a program waits on it.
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

/// What a key sends to ssh's terminal while it asks: text, Enter, Backspace, Ctrl+C, Ctrl+D and Ctrl+U.
pub fn key_bytes(key: &str, text: Option<&str>, ctrl: bool) -> Option<Vec<u8>> {
    match key {
        "enter" if !ctrl => Some(b"\r".to_vec()),
        "backspace" if !ctrl => Some(vec![0x7f]),
        "c" | "d" | "u" if ctrl => Some(vec![key.as_bytes()[0] - b'a' + 1]),
        _ if ctrl => None,
        _ => text.filter(|t| !t.is_empty() && !t.chars().any(char::is_control)).map(|t| t.as_bytes().to_vec()),
    }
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
    fn refusals_that_will_not_change_stop_the_retries() {
        assert_eq!(verdict("Host key verification failed."), Verdict::Stop("the host key is not the known one".into()));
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

    #[cfg(unix)]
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

    #[test]
    fn keys_for_ssh_s_question() {
        assert_eq!(key_bytes("enter", None, false), Some(b"\r".to_vec()));
        assert_eq!(key_bytes("c", Some("c"), true), Some(vec![3]));
        assert_eq!(key_bytes("a", Some("a"), false), Some(b"a".to_vec()));
        assert_eq!(key_bytes("v", Some("v"), true), None);
        assert_eq!(key_bytes("f1", None, false), None);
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
        assert_eq!(l.line().as_deref(), Some("pauli: the host key is not the known one · Enter to retry"));
        assert!(!l.due(Instant::now() + Duration::from_secs(3600)));
        l.retry_now();
        assert!(l.due(Instant::now()));
        l.failed("Connection refused", Instant::now());
        assert_eq!(l.tries, 1);
        assert!(!l.due(Instant::now()));
        assert!(l.due(Instant::now() + Duration::from_secs(2)));
    }
}
