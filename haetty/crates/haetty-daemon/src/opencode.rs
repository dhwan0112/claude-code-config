use std::cell::Cell;
use std::io::{self, Read, Write};
use std::net::{IpAddr, Ipv4Addr, SocketAddr, TcpStream};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use crossbeam_channel::{Receiver, Sender};
use haetty_cc::Json;

use crate::procs::Proc;

pub const FRAME_CAP: usize = 64 * 1024;
pub const HEAD_CAP: usize = 16 * 1024;
pub const DEFAULT_PORT: u16 = if cfg!(windows) { 28894 } else { 49374 };
pub const PASSWORD_LINE: &str = "OpenCode's server wants its password; haetty sends none";
pub const PROGRAM_NAME: &str = "opencode";

const REREAD: Duration = Duration::from_secs(5);
const POLL: Duration = Duration::from_millis(100);
const CONNECT: Duration = Duration::from_secs(2);
const HEAD_WAIT: Duration = Duration::from_secs(10);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Settings {
    pub on: bool,
    pub port: u16,
}

impl Default for Settings {
    fn default() -> Settings {
        Settings { on: false, port: DEFAULT_PORT }
    }
}

pub type Provider = Box<dyn Fn() -> Settings + Send + 'static>;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Status {
    Off,
    Connected,
    Retrying,
    Password,
}

impl Status {
    pub fn text(self) -> &'static str {
        match self {
            Status::Off => "opencode events: off",
            Status::Connected => "opencode events: connected",
            Status::Retrying => "opencode events: not reachable, retrying",
            Status::Password => PASSWORD_LINE,
        }
    }
}

#[derive(Debug)]
pub enum Msg {
    Event(Json),
    Status(Status),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Timing {
    pub base: Duration,
    pub cap: Duration,
}

impl Default for Timing {
    fn default() -> Timing {
        Timing { base: Duration::from_secs(1), cap: Duration::from_secs(30) }
    }
}

impl Timing {
    pub fn backoff(&self, attempt: u32) -> Duration {
        self.base.saturating_mul(1u32 << attempt.min(16)).min(self.cap)
    }
}

pub fn address(port: u16) -> SocketAddr {
    SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), port)
}

pub fn request(port: u16) -> String {
    format!("GET /api/event HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nAccept: text/event-stream\r\n\r\n")
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Frame {
    pub event: String,
    pub data: String,
    pub id: Option<String>,
}

#[derive(Default)]
pub struct FrameParser {
    line: Vec<u8>,
    seen: usize,
    skip_lf: bool,
    discard: bool,
    size: usize,
    event: String,
    data: String,
    has_data: bool,
    id: Option<String>,
    pub dropped: u32,
}

impl FrameParser {
    pub fn push(&mut self, bytes: &[u8]) -> Vec<Frame> {
        let mut out = vec![];
        for &b in bytes {
            match b {
                b'\n' if self.skip_lf => self.skip_lf = false,
                b'\n' | b'\r' => {
                    self.skip_lf = b == b'\r';
                    self.end_line(&mut out);
                }
                _ => {
                    self.skip_lf = false;
                    self.seen += 1;
                    if self.discard || self.size + self.line.len() >= FRAME_CAP {
                        self.start_discard();
                    } else {
                        self.line.push(b);
                    }
                }
            }
        }
        out
    }

    fn start_discard(&mut self) {
        self.discard = true;
        self.line.clear();
        self.event.clear();
        self.data.clear();
        self.has_data = false;
        self.size = 0;
    }

    fn end_line(&mut self, out: &mut Vec<Frame>) {
        let line = std::mem::take(&mut self.line);
        let blank = self.seen == 0;
        self.seen = 0;
        if blank {
            if self.discard {
                self.discard = false;
                self.dropped += 1;
            } else if self.has_data {
                let mut data = std::mem::take(&mut self.data);
                data.pop();
                let event = std::mem::take(&mut self.event);
                let event = if event.is_empty() { "message".to_string() } else { event };
                out.push(Frame { event, data, id: self.id.clone() });
            }
            self.event.clear();
            self.data.clear();
            self.has_data = false;
            self.size = 0;
            return;
        }
        if self.discard {
            return;
        }
        self.size += line.len() + 1;
        let text = String::from_utf8_lossy(&line);
        if text.starts_with(':') {
            return;
        }
        let (field, value) = match text.split_once(':') {
            Some((f, v)) => (f, v.strip_prefix(' ').unwrap_or(v)),
            None => (&*text, ""),
        };
        match field {
            "event" => self.event = value.to_string(),
            "data" => {
                self.data.push_str(value);
                self.data.push('\n');
                self.has_data = true;
            }
            "id" if !value.contains('\0') => self.id = Some(value.to_string()),
            _ => {}
        }
    }
}

#[derive(Debug, PartialEq, Eq)]
enum Chunk {
    Size,
    Data(usize),
    After,
    Trailer,
    Done,
}

pub struct Dechunker {
    state: Chunk,
    line: Vec<u8>,
}

impl Default for Dechunker {
    fn default() -> Dechunker {
        Dechunker { state: Chunk::Size, line: Vec::new() }
    }
}

impl Dechunker {
    pub fn finished(&self) -> bool {
        self.state == Chunk::Done
    }

    pub fn push(&mut self, bytes: &[u8], out: &mut Vec<u8>) -> Result<(), &'static str> {
        let mut i = 0;
        while i < bytes.len() {
            match self.state {
                Chunk::Done => return Ok(()),
                Chunk::Data(n) => {
                    let take = n.min(bytes.len() - i);
                    out.extend_from_slice(&bytes[i..i + take]);
                    i += take;
                    self.state = if take == n { Chunk::After } else { Chunk::Data(n - take) };
                }
                Chunk::After => {
                    match bytes[i] {
                        b'\n' => self.state = Chunk::Size,
                        b'\r' => {}
                        _ => return Err("chunk data is not followed by a line end"),
                    }
                    i += 1;
                }
                Chunk::Size | Chunk::Trailer => {
                    let b = bytes[i];
                    i += 1;
                    if b != b'\n' {
                        if self.line.len() >= 1024 {
                            return Err("a chunk header line is too long");
                        }
                        self.line.push(b);
                        continue;
                    }
                    let line = std::mem::take(&mut self.line);
                    let line = String::from_utf8_lossy(&line).trim().to_string();
                    if self.state == Chunk::Trailer {
                        if line.is_empty() {
                            self.state = Chunk::Done;
                        }
                        continue;
                    }
                    let digits = line.split(';').next().unwrap_or("").trim();
                    let n = usize::from_str_radix(digits, 16).map_err(|_| "a chunk size is not hexadecimal")?;
                    self.state = if n == 0 { Chunk::Trailer } else { Chunk::Data(n) };
                }
            }
        }
        Ok(())
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Head {
    pub status: u16,
    pub chunked: bool,
}

pub fn parse_head(text: &str) -> Option<Head> {
    let mut lines = text.split("\r\n");
    let first = lines.next()?;
    let mut words = first.split_whitespace();
    if !words.next()?.starts_with("HTTP/1.") {
        return None;
    }
    let status = words.next()?.parse().ok()?;
    let chunked = lines.any(|l| {
        l.split_once(':').is_some_and(|(k, v)| {
            k.trim().eq_ignore_ascii_case("transfer-encoding") && v.to_ascii_lowercase().contains("chunked")
        })
    });
    Some(Head { status, chunked })
}

#[derive(Debug, PartialEq, Eq)]
pub enum Outcome {
    Password,
    Dropped { connected: bool },
    Stopped,
}

fn timed_out(e: &io::Error) -> bool {
    matches!(e.kind(), io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut)
}

fn envelope(frame: &Frame) -> Option<Json> {
    let mut json = Json::parse(&frame.data).ok()?;
    if !matches!(json, Json::Obj(_)) {
        return None;
    }
    if json.get("type").and_then(Json::str).is_none() && !frame.event.is_empty() && frame.event != "message" {
        json.set("type", haetty_cc::json::s(frame.event.clone()));
    }
    Some(json)
}

fn connect_and_read(port: u16, stop: &AtomicBool, send: &dyn Fn(Msg) -> bool) -> Outcome {
    let dropped = |connected| Outcome::Dropped { connected };
    let Ok(mut tcp) = TcpStream::connect_timeout(&address(port), CONNECT) else { return dropped(false) };
    let _ = tcp.set_read_timeout(Some(POLL));
    let _ = tcp.set_write_timeout(Some(CONNECT));
    if tcp.write_all(request(port).as_bytes()).is_err() {
        return dropped(false);
    }
    let mut buf = [0u8; 4096];
    let mut head_bytes: Vec<u8> = Vec::new();
    let began = Instant::now();
    let (head, rest) = loop {
        if stop.load(Ordering::Relaxed) {
            return Outcome::Stopped;
        }
        if let Some(at) = head_bytes.windows(4).position(|w| w == b"\r\n\r\n") {
            let text = String::from_utf8_lossy(&head_bytes[..at]).into_owned();
            let Some(head) = parse_head(&text) else { return dropped(false) };
            break (head, head_bytes[at + 4..].to_vec());
        }
        if head_bytes.len() > HEAD_CAP || began.elapsed() > HEAD_WAIT {
            return dropped(false);
        }
        match tcp.read(&mut buf) {
            Ok(0) => return dropped(false),
            Ok(n) => head_bytes.extend_from_slice(&buf[..n]),
            Err(e) if timed_out(&e) || e.kind() == io::ErrorKind::Interrupted => {}
            Err(_) => return dropped(false),
        }
    };
    if head.status == 401 {
        return Outcome::Password;
    }
    if head.status != 200 {
        return dropped(false);
    }
    if !send(Msg::Status(Status::Connected)) {
        return Outcome::Stopped;
    }
    let mut parser = FrameParser::default();
    let mut dechunk = Dechunker::default();
    let mut pending = rest;
    loop {
        if !pending.is_empty() {
            let mut body = Vec::new();
            if head.chunked {
                if dechunk.push(&pending, &mut body).is_err() {
                    return dropped(true);
                }
            } else {
                body = std::mem::take(&mut pending);
            }
            pending.clear();
            for frame in parser.push(&body) {
                if let Some(json) = envelope(&frame) {
                    if !send(Msg::Event(json)) {
                        return Outcome::Stopped;
                    }
                }
            }
            if head.chunked && dechunk.finished() {
                return dropped(true);
            }
        }
        if stop.load(Ordering::Relaxed) {
            return Outcome::Stopped;
        }
        match tcp.read(&mut buf) {
            Ok(0) => return dropped(true),
            Ok(n) => pending.extend_from_slice(&buf[..n]),
            Err(e) if timed_out(&e) || e.kind() == io::ErrorKind::Interrupted => {}
            Err(_) => return dropped(true),
        }
    }
}

fn nap(total: Duration, stop: &AtomicBool) {
    let end = Instant::now() + total;
    while Instant::now() < end && !stop.load(Ordering::Relaxed) {
        std::thread::sleep(POLL.min(end.saturating_duration_since(Instant::now())));
    }
}

pub fn run_client(port: u16, stop: &AtomicBool, timing: Timing, send: &dyn Fn(Msg) -> bool) -> Outcome {
    let last: Cell<Option<Status>> = Cell::new(None);
    let relay = |m: Msg| -> bool {
        match m {
            Msg::Status(s) if last.get() == Some(s) => true,
            Msg::Status(s) => {
                last.set(Some(s));
                send(Msg::Status(s))
            }
            other => send(other),
        }
    };
    let mut attempt = 0u32;
    loop {
        if stop.load(Ordering::Relaxed) {
            return Outcome::Stopped;
        }
        match connect_and_read(port, stop, &relay) {
            Outcome::Password => {
                relay(Msg::Status(Status::Password));
                return Outcome::Password;
            }
            Outcome::Stopped => return Outcome::Stopped,
            Outcome::Dropped { connected } => {
                if connected {
                    attempt = 0;
                }
                if !relay(Msg::Status(Status::Retrying)) {
                    return Outcome::Stopped;
                }
                nap(timing.backoff(attempt), stop);
                attempt = attempt.saturating_add(1);
            }
        }
    }
}

pub(crate) struct Candidate<'a> {
    pub(crate) id: &'a str,
    pub(crate) cwd: &'a str,
    pub(crate) procs: &'a [Proc],
}

fn normal(path: &str) -> String {
    let p = path.replace('\\', "/");
    let p = p.trim_end_matches('/').to_string();
    if cfg!(windows) {
        p.to_lowercase()
    } else {
        p
    }
}

pub fn same_folder(a: &str, b: &str) -> bool {
    !a.is_empty() && !b.is_empty() && normal(a) == normal(b)
}

pub(crate) fn runs_opencode(procs: &[Proc]) -> bool {
    procs.iter().any(|p| {
        let name = p.name.to_ascii_lowercase();
        !p.left && name.strip_suffix(".exe").unwrap_or(&name) == PROGRAM_NAME
    })
}

pub(crate) fn pick<'a>(directory: &str, candidates: &[Candidate<'a>]) -> Option<&'a str> {
    let mut found = candidates.iter().filter(|c| same_folder(c.cwd, directory) && runs_opencode(c.procs));
    let first = found.next()?;
    match found.next() {
        Some(_) => None,
        None => Some(first.id),
    }
}

pub struct Handle {
    status: Arc<Mutex<Status>>,
    _stop: Sender<()>,
}

impl Handle {
    pub fn status(&self) -> Status {
        *self.status.lock().unwrap_or_else(|p| p.into_inner())
    }
}

pub type Sink = Arc<dyn Fn(Msg) -> bool + Send + Sync + 'static>;

pub fn start(provider: Provider, sink: Sink) -> Handle {
    start_timed(provider, sink, Timing::default(), REREAD)
}

pub fn start_timed(provider: Provider, sink: Sink, timing: Timing, reread: Duration) -> Handle {
    let status = Arc::new(Mutex::new(Status::Off));
    let (stop, gone) = crossbeam_channel::bounded::<()>(0);
    let shared = status.clone();
    let _ = std::thread::Builder::new()
        .name("haetty-opencode".into())
        .spawn(move || manage(provider, sink, shared, gone, timing, reread));
    Handle { status, _stop: stop }
}

struct Running {
    port: u16,
    stop: Arc<AtomicBool>,
    thread: JoinHandle<Outcome>,
}

impl Running {
    fn end(self) -> Option<Outcome> {
        self.stop.store(true, Ordering::Relaxed);
        self.thread.join().ok()
    }
}

fn manage(
    provider: Provider,
    sink: Sink,
    status: Arc<Mutex<Status>>,
    gone: Receiver<()>,
    timing: Timing,
    reread: Duration,
) {
    let set = |s: Status| *status.lock().unwrap_or_else(|p| p.into_inner()) = s;
    let mut running: Option<Running> = None;
    let mut halted = false;
    loop {
        let settings = provider();
        if running.as_ref().is_some_and(|r| r.thread.is_finished())
            && running.take().and_then(Running::end) == Some(Outcome::Password)
        {
            halted = true;
        }
        let want = settings.on && !halted;
        if running.as_ref().is_some_and(|r| !want || r.port != settings.port) {
            if let Some(r) = running.take() {
                r.end();
            }
        }
        if want && running.is_none() {
            let stop = Arc::new(AtomicBool::new(false));
            let (flag, out, shared) = (stop.clone(), sink.clone(), status.clone());
            let port = settings.port;
            let spawned = std::thread::Builder::new().name("haetty-opencode-sse".into()).spawn(move || {
                let send = |m: Msg| -> bool {
                    if let Msg::Status(s) = &m {
                        *shared.lock().unwrap_or_else(|p| p.into_inner()) = *s;
                    }
                    out(m)
                };
                run_client(port, &flag, timing, &send)
            });
            if let Ok(thread) = spawned {
                running = Some(Running { port, stop, thread });
            }
        }
        if !settings.on && !halted {
            set(Status::Off);
        }
        if !matches!(gone.recv_timeout(reread), Err(crossbeam_channel::RecvTimeoutError::Timeout)) {
            break;
        }
    }
    if let Some(r) = running.take() {
        r.end();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{BufRead, BufReader};
    use std::net::TcpListener;
    use std::sync::mpsc;

    fn frames(chunks: &[&[u8]]) -> Vec<Frame> {
        let mut p = FrameParser::default();
        chunks.iter().flat_map(|c| p.push(c)).collect()
    }

    #[test]
    fn a_frame_has_event_data_and_id() {
        let f = frames(&[b"event: session.idle\ndata: {\"a\":1}\nid: 7\n\n"]);
        assert_eq!(f, [Frame { event: "session.idle".into(), data: "{\"a\":1}".into(), id: Some("7".into()) }]);
    }

    #[test]
    fn multi_line_data_is_joined_with_newlines() {
        let f = frames(&[b"data: a\ndata: b\ndata\n\n"]);
        assert_eq!(f[0].data, "a\nb\n");
        assert_eq!(f[0].event, "message");
    }

    #[test]
    fn comments_unknown_fields_and_empty_frames_are_skipped() {
        let f = frames(&[b": keep-alive\n\nretry: 5\n\nfoo: bar\ndata: x\n\n\n\n"]);
        assert_eq!(f.len(), 1);
        assert_eq!(f[0].data, "x");
    }

    #[test]
    fn crlf_cr_and_lf_all_end_a_line_even_across_reads() {
        let f = frames(&[b"event: a\r\ndata: 1\r\n\r\nevent: b\rdata: 2\r\r", b"event: c\r", b"\ndata: 3\n\n"]);
        let got: Vec<(&str, &str)> = f.iter().map(|f| (f.event.as_str(), f.data.as_str())).collect();
        assert_eq!(got, [("a", "1"), ("b", "2"), ("c", "3")]);
    }

    #[test]
    fn a_frame_split_into_single_bytes_parses() {
        let text = b"event: e\ndata: {\"k\":\"v\"}\n\n";
        let mut p = FrameParser::default();
        let mut got = vec![];
        for b in text {
            got.extend(p.push(&[*b]));
        }
        assert_eq!(got.len(), 1);
        assert_eq!(got[0].data, "{\"k\":\"v\"}");
    }

    #[test]
    fn a_value_keeps_one_space_less_than_it_has() {
        let f = frames(&[b"data:  two\ndata:none\n\n"]);
        assert_eq!(f[0].data, " two\nnone");
    }

    #[test]
    fn a_frame_over_the_cap_is_dropped_and_the_next_one_parses() {
        let mut p = FrameParser::default();
        let mut big = b"data: ".to_vec();
        big.extend(std::iter::repeat_n(b'x', FRAME_CAP + 10));
        big.extend_from_slice(b"\n\n");
        assert!(p.push(&big).is_empty());
        assert_eq!(p.dropped, 1);
        let f = p.push(b"data: ok\n\n");
        assert_eq!(f.len(), 1);
        assert_eq!(f[0].data, "ok");
    }

    #[test]
    fn many_lines_summing_over_the_cap_are_dropped() {
        let mut p = FrameParser::default();
        let mut out = vec![];
        for _ in 0..(FRAME_CAP / 100 + 5) {
            let mut line = b"data: ".to_vec();
            line.extend(std::iter::repeat_n(b'y', 94));
            line.push(b'\n');
            out.extend(p.push(&line));
        }
        out.extend(p.push(b"\n"));
        assert!(out.is_empty());
        assert_eq!(p.dropped, 1);
    }

    #[test]
    fn a_frame_just_under_the_cap_is_kept() {
        let mut p = FrameParser::default();
        let mut text = b"data: ".to_vec();
        text.extend(std::iter::repeat_n(b'z', FRAME_CAP - 100));
        text.extend_from_slice(b"\n\n");
        let f = p.push(&text);
        assert_eq!(f.len(), 1);
        assert_eq!(p.dropped, 0);
    }

    #[test]
    fn invalid_utf8_does_not_panic() {
        let f = frames(&[b"data: \xff\xfe\n\n"]);
        assert_eq!(f.len(), 1);
    }

    fn dechunk(parts: &[&[u8]]) -> (Result<(), &'static str>, Vec<u8>, bool) {
        let mut d = Dechunker::default();
        let mut out = vec![];
        let mut res = Ok(());
        for p in parts {
            res = res.and(d.push(p, &mut out));
        }
        (res, out, d.finished())
    }

    #[test]
    fn chunks_are_decoded_across_reads_and_extensions() {
        let (r, out, done) = dechunk(&[b"5\r\nhel", b"lo\r\n", b"6;x=1\r\n wor", b"ld\r\n0\r\n", b"\r\n"]);
        assert!(r.is_ok() && done);
        assert_eq!(out, b"hello world");
    }

    #[test]
    fn a_bad_chunk_size_or_missing_line_end_is_an_error() {
        assert!(dechunk(&[b"zz\r\n"]).0.is_err());
        assert!(dechunk(&[b"2\r\nabXX"]).0.is_err());
        let (_, out, done) = dechunk(&[b"3\r\nabc\r\n"]);
        assert_eq!(out, b"abc");
        assert!(!done);
    }

    #[test]
    fn the_head_gives_status_and_chunking() {
        let h = parse_head("HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nTransfer-Encoding: chunked").unwrap();
        assert_eq!(h, Head { status: 200, chunked: true });
        assert_eq!(parse_head("HTTP/1.1 401 Unauthorized\r\nContent-Length: 0").unwrap().status, 401);
        assert!(!parse_head("HTTP/1.0 200 OK").unwrap().chunked);
        assert_eq!(parse_head("garbage"), None);
        assert_eq!(parse_head("HTTP/1.1 abc"), None);
        assert_eq!(parse_head(""), None);
    }

    #[test]
    fn the_request_has_only_a_host_and_an_accept_and_no_authorization() {
        let r = request(49374);
        assert_eq!(r, "GET /api/event HTTP/1.1\r\nHost: 127.0.0.1:49374\r\nAccept: text/event-stream\r\n\r\n");
        assert!(!r.to_ascii_lowercase().contains("authorization"));
    }

    #[test]
    fn the_address_is_always_ipv4_loopback() {
        for port in [1u16, 80, 28894, 49374, 65535] {
            let a = address(port);
            assert_eq!(a.ip(), IpAddr::V4(Ipv4Addr::LOCALHOST));
            assert_eq!(a.port(), port);
        }
        assert_eq!(Settings::default(), Settings { on: false, port: DEFAULT_PORT });
        assert_eq!(DEFAULT_PORT, if cfg!(windows) { 28894 } else { 49374 });
    }

    #[test]
    fn the_backoff_doubles_and_stops_at_the_cap() {
        let t = Timing::default();
        let secs: Vec<u64> = (0..8).map(|a| t.backoff(a).as_secs()).collect();
        assert_eq!(secs, [1, 2, 4, 8, 16, 30, 30, 30]);
        assert_eq!(t.backoff(u32::MAX), Duration::from_secs(30));
    }

    fn proc(name: &str, left: bool) -> Proc {
        Proc { pid: 1, ppid: 0, start: 0, name: name.into(), command: None, cpu_ms: 0, rss_kb: 0, left }
    }

    #[test]
    fn exactly_one_session_running_opencode_in_the_folder_is_picked() {
        let oc = [proc("zsh", false), proc("opencode", false)];
        let sh = [proc("zsh", false)];
        let c = |id, cwd, procs| Candidate { id, cwd, procs };
        let one = [c("a", "/w/p", &oc), c("b", "/w/p", &sh), c("d", "/w/q", &oc)];
        assert_eq!(pick("/w/p", &one), Some("a"));
        assert_eq!(pick("/w/q", &one), Some("d"));
        assert_eq!(pick("/w/none", &one), None);
        let two = [c("a", "/w/p", &oc), c("b", "/w/p/", &oc)];
        assert_eq!(pick("/w/p", &two), None);
        assert_eq!(pick("/w/p", &[]), None);
    }

    #[test]
    fn a_left_process_a_similar_name_or_an_empty_folder_never_matches() {
        let gone = [proc("opencode", true)];
        let other = [proc("opencode-helper", false), proc("xopencode", false)];
        let exe = [proc("OpenCode.EXE", false)];
        let c = |id, cwd, procs| Candidate { id, cwd, procs };
        assert_eq!(pick("/w", &[c("a", "/w", &gone)]), None);
        assert_eq!(pick("/w", &[c("a", "/w", &other)]), None);
        assert_eq!(pick("/w", &[c("a", "/w", &exe)]), Some("a"));
        assert_eq!(pick("", &[c("a", "", &exe)]), None);
        assert!(same_folder("/a/b/", "/a/b"));
        assert!(!same_folder("/a/b", "/a/bc"));
    }

    fn serve_once(l: &TcpListener, reply: &[u8]) -> Vec<u8> {
        let (mut s, _) = l.accept().unwrap();
        let mut r = BufReader::new(s.try_clone().unwrap());
        let mut got = Vec::new();
        loop {
            let mut line = String::new();
            if r.read_line(&mut line).unwrap() == 0 {
                break;
            }
            got.extend_from_slice(line.as_bytes());
            if line == "\r\n" {
                break;
            }
        }
        s.write_all(reply).unwrap();
        s.flush().unwrap();
        got
    }

    fn chunk(text: &str) -> Vec<u8> {
        format!("{:x}\r\n{text}\r\n", text.len()).into_bytes()
    }

    fn event_text(kind: &str, session: &str) -> String {
        format!(
            "event: {kind}\ndata: {{\"id\":\"e\",\"type\":\"{kind}\",\"location\":{{\"directory\":\"/w\"}},\"data\":{{\"sessionID\":\"{session}\"}}}}\n\n"
        )
    }

    fn quick() -> Timing {
        Timing { base: Duration::from_millis(10), cap: Duration::from_millis(40) }
    }

    fn collect(rx: &mpsc::Receiver<Msg>, n: usize) -> Vec<Msg> {
        (0..n).map(|_| rx.recv_timeout(Duration::from_secs(10)).expect("a message")).collect()
    }

    fn type_of(m: &Msg) -> String {
        match m {
            Msg::Event(j) => j.get("type").and_then(Json::str).unwrap_or("?").to_string(),
            Msg::Status(s) => format!("{s:?}"),
        }
    }

    #[test]
    fn events_from_a_chunked_stream_arrive_in_order_and_the_request_carries_no_credentials() {
        let l = TcpListener::bind(address(0)).unwrap();
        let port = l.local_addr().unwrap().port();
        let (tx, rx) = mpsc::channel::<Msg>();
        let stop = Arc::new(AtomicBool::new(false));
        let flag = stop.clone();
        let client = std::thread::spawn(move || {
            let send = move |m: Msg| tx.send(m).is_ok();
            run_client(port, &flag, quick(), &send)
        });
        let mut reply =
            b"HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nTransfer-Encoding: chunked\r\n\r\n".to_vec();
        reply.extend(chunk(": hello\n\n"));
        let first = event_text("session.status", "s1");
        let (a, b) = first.split_at(20);
        reply.extend(chunk(a));
        reply.extend(chunk(b));
        reply.extend(chunk(&event_text("permission.asked", "s1")));
        reply.extend(chunk(&event_text("session.idle", "s1")));
        let request = serve_once(&l, &reply);
        let got = collect(&rx, 4);
        assert_eq!(
            got.iter().map(type_of).collect::<Vec<_>>(),
            ["Connected", "session.status", "permission.asked", "session.idle"]
        );
        stop.store(true, Ordering::Relaxed);
        assert_eq!(client.join().unwrap(), Outcome::Stopped);
        assert_eq!(request, request_bytes(port));
        assert!(!String::from_utf8_lossy(&request).to_ascii_lowercase().contains("authorization"));
    }

    fn request_bytes(port: u16) -> Vec<u8> {
        format!("GET /api/event HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nAccept: text/event-stream\r\n\r\n").into_bytes()
    }

    #[test]
    fn a_401_stops_the_client_after_one_request_without_any_authorization() {
        let l = TcpListener::bind(address(0)).unwrap();
        let port = l.local_addr().unwrap().port();
        let (tx, rx) = mpsc::channel::<Msg>();
        let stop = Arc::new(AtomicBool::new(false));
        let flag = stop.clone();
        let client = std::thread::spawn(move || {
            let send = move |m: Msg| tx.send(m).is_ok();
            run_client(port, &flag, quick(), &send)
        });
        let request = serve_once(
            &l,
            b"HTTP/1.1 401 Unauthorized\r\nWWW-Authenticate: Basic realm=\"x\"\r\nContent-Length: 0\r\n\r\n",
        );
        assert_eq!(client.join().unwrap(), Outcome::Password);
        let got = collect(&rx, 1);
        assert!(matches!(got[0], Msg::Status(Status::Password)));
        assert_eq!(Status::Password.text(), "OpenCode's server wants its password; haetty sends none");
        assert!(rx.try_recv().is_err());
        assert_eq!(request, request_bytes(port));
        assert!(!String::from_utf8_lossy(&request).to_ascii_lowercase().contains("authorization"));
        l.set_nonblocking(true).unwrap();
        std::thread::sleep(Duration::from_millis(150));
        assert!(l.accept().is_err(), "no second connection after a 401");
    }

    #[test]
    fn a_dropped_stream_is_reconnected_with_backoff_and_events_continue() {
        let l = TcpListener::bind(address(0)).unwrap();
        let port = l.local_addr().unwrap().port();
        let (tx, rx) = mpsc::channel::<Msg>();
        let stop = Arc::new(AtomicBool::new(false));
        let flag = stop.clone();
        let client = std::thread::spawn(move || {
            let send = move |m: Msg| tx.send(m).is_ok();
            run_client(port, &flag, quick(), &send)
        });
        serve_once(&l, b"HTTP/1.1 503 Unavailable\r\nContent-Length: 0\r\n\r\n");
        let mut body = b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n".to_vec();
        body.extend(chunk(&event_text("session.idle", "s")));
        body.extend(b"0\r\n\r\n");
        serve_once(&l, &body);
        let mut again = b"HTTP/1.1 200 OK\r\n\r\n".to_vec();
        again.extend(event_text("form.created", "s").into_bytes());
        serve_once(&l, &again);
        let got = collect(&rx, 5);
        assert_eq!(
            got.iter().map(type_of).collect::<Vec<_>>(),
            ["Retrying", "Connected", "session.idle", "Retrying", "Connected"]
        );
        let more = collect(&rx, 1);
        assert_eq!(type_of(&more[0]), "form.created");
        stop.store(true, Ordering::Relaxed);
        assert_eq!(client.join().unwrap(), Outcome::Stopped);
    }

    #[test]
    fn an_unreachable_port_retries_without_a_stream_and_stops_on_request() {
        let l = TcpListener::bind(address(0)).unwrap();
        let port = l.local_addr().unwrap().port();
        drop(l);
        let (tx, rx) = mpsc::channel::<Msg>();
        let stop = Arc::new(AtomicBool::new(false));
        let flag = stop.clone();
        let client = std::thread::spawn(move || {
            let send = move |m: Msg| tx.send(m).is_ok();
            run_client(port, &flag, quick(), &send)
        });
        let got = collect(&rx, 1);
        assert!(matches!(got[0], Msg::Status(Status::Retrying)));
        stop.store(true, Ordering::Relaxed);
        assert_eq!(client.join().unwrap(), Outcome::Stopped);
    }

    #[test]
    fn a_frame_without_json_or_without_a_type_is_handled() {
        let f = Frame { event: "session.idle".into(), data: "{\"data\":{\"sessionID\":\"s\"}}".into(), id: None };
        let j = envelope(&f).unwrap();
        assert_eq!(j.get("type").and_then(Json::str), Some("session.idle"));
        let typed = Frame { event: "other".into(), data: "{\"type\":\"form.created\"}".into(), id: None };
        assert_eq!(envelope(&typed).unwrap().get("type").and_then(Json::str), Some("form.created"));
        for bad in ["not json", "[1]", "3", ""] {
            assert!(envelope(&Frame { event: "x".into(), data: bad.into(), id: None }).is_none(), "{bad}");
        }
    }

    fn manager_rig(settings: Arc<Mutex<Settings>>) -> (Handle, mpsc::Receiver<Msg>) {
        let (tx, rx) = mpsc::channel::<Msg>();
        let tx = Mutex::new(tx);
        let sink: Sink = Arc::new(move |m| tx.lock().map(|t| t.send(m).is_ok()).unwrap_or(false));
        let provider: Provider = Box::new(move || *settings.lock().unwrap());
        (start_timed(provider, sink, quick(), Duration::from_millis(20)), rx)
    }

    #[test]
    fn nothing_connects_while_the_setting_is_off_and_it_follows_the_setting() {
        let l = TcpListener::bind(address(0)).unwrap();
        l.set_nonblocking(true).unwrap();
        let port = l.local_addr().unwrap().port();
        let settings = Arc::new(Mutex::new(Settings { on: false, port }));
        let (handle, rx) = manager_rig(settings.clone());
        std::thread::sleep(Duration::from_millis(200));
        assert!(l.accept().is_err(), "off connects to nothing");
        assert_eq!(handle.status(), Status::Off);
        l.set_nonblocking(false).unwrap();
        settings.lock().unwrap().on = true;
        let mut reply = b"HTTP/1.1 200 OK\r\n\r\n".to_vec();
        reply.extend(event_text("session.idle", "s").into_bytes());
        serve_once(&l, &reply);
        let got = collect(&rx, 2);
        assert_eq!(got.iter().map(type_of).collect::<Vec<_>>(), ["Connected", "session.idle"]);
        assert_ne!(handle.status(), Status::Off);
    }

    #[test]
    fn after_a_401_the_manager_does_not_connect_again_until_the_next_start() {
        let l = TcpListener::bind(address(0)).unwrap();
        let port = l.local_addr().unwrap().port();
        let settings = Arc::new(Mutex::new(Settings { on: true, port }));
        let (handle, rx) = manager_rig(settings.clone());
        serve_once(&l, b"HTTP/1.1 401 Unauthorized\r\nContent-Length: 0\r\n\r\n");
        let got = collect(&rx, 1);
        assert!(matches!(got[0], Msg::Status(Status::Password)));
        assert_eq!(handle.status(), Status::Password);
        {
            let mut s = settings.lock().unwrap();
            s.on = false;
        }
        std::thread::sleep(Duration::from_millis(100));
        settings.lock().unwrap().on = true;
        l.set_nonblocking(true).unwrap();
        std::thread::sleep(Duration::from_millis(300));
        assert!(l.accept().is_err(), "halted until the daemon restarts");
        assert_eq!(handle.status(), Status::Password);
    }
}
