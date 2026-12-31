use std::collections::HashMap;
use std::io;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use crossbeam_channel::{unbounded, Receiver, Sender};
use haetty_core::{ColorSchemePref, GridSize, KeyInput, Mods, MouseInput, ScrollTo, SessionEvent, Snapshot};

use crate::paths::Endpoint;
use crate::transport::{dial, Dial, Stream};
use crate::wire::*;

#[derive(Debug)]
pub enum ConnectError {
    NotRunning,
    Refused(String),
    Io(io::Error),
    Remote(String),
}

impl std::fmt::Display for ConnectError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ConnectError::NotRunning => f.write_str("no daemon is running"),
            ConnectError::Refused(r) if r.starts_with("protocol version") => write!(
                f,
                "a haetty daemon of another version is running ({r}). It exits by itself 10 s after its last window closes; or end the `haetty daemon` process (its sessions end with it)"
            ),
            ConnectError::Refused(r) => write!(f, "daemon refused the connection: {r}"),
            ConnectError::Io(e) => write!(f, "daemon connection: {e}"),
            ConnectError::Remote(r) => f.write_str(r),
        }
    }
}

impl From<io::Error> for ConnectError {
    fn from(e: io::Error) -> Self {
        ConnectError::Io(e)
    }
}

pub const HELLO_LIMIT: Duration = Duration::from_secs(30);

pub fn hello_limit(role: Role) -> Option<Duration> {
    limit_for(role, HELLO_LIMIT)
}

fn limit_for(role: Role, limit: Duration) -> Option<Duration> {
    match role {
        Role::Report => None,
        Role::Control | Role::Observe | Role::Task | Role::View => Some(limit),
    }
}

const WAITING: u8 = 0;
const ANSWERED: u8 = 1;
const LATE: u8 = 2;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Asked {
    Here,
    ByBridge,
}

const THE_DAEMON_THERE: &str = "the daemon on that machine";
const THERE: &str = " on that machine";

fn no_answer(limit: Duration, daemon: Option<u32>, asked: Asked) -> io::Error {
    let (the_daemon, there) = match asked {
        Asked::Here => ("the daemon", ""),
        Asked::ByBridge => (THE_DAEMON_THERE, THERE),
    };
    let who = match (daemon, asked) {
        (Some(p), Asked::Here) => format!(" (process {p})"),
        (Some(p), Asked::ByBridge) => format!(" (its process there: {p}, which is no process of this machine)"),
        (None, _) => String::new(),
    };
    io::Error::new(
        io::ErrorKind::TimedOut,
        format!(
            "{the_daemon}{who} did not answer within {} s. Nothing was ended. Try again; if it stays like this, end that `haetty daemon` process{there} (its sessions end with it)",
            limit.as_secs_f32()
        ),
    )
}

pub fn name_machine(text: &str, host: &str) -> String {
    if host.is_empty() || !text.contains(THE_DAEMON_THERE) {
        return text.to_string();
    }
    text.replace(THERE, &format!(" on {host}"))
}

pub(crate) fn first_answer(
    stream: &mut Stream,
    limit: Option<Duration>,
    asked: Asked,
) -> Result<DaemonMsg, ConnectError> {
    let Some(limit) = limit else { return Ok(read_msg::<DaemonMsg>(stream)?) };
    use std::sync::atomic::{AtomicU8, Ordering::SeqCst};
    let daemon = stream.peer_pid();
    let state = Arc::new(AtomicU8::new(WAITING));
    let (answered, waits) = std::sync::mpsc::channel::<()>();
    let (end, seen) = (stream.try_clone()?, state.clone());
    let watcher = std::thread::Builder::new().name("haetty-hello-limit".into()).spawn(move || {
        let late = waits.recv_timeout(limit) == Err(std::sync::mpsc::RecvTimeoutError::Timeout);
        if late && seen.compare_exchange(WAITING, LATE, SeqCst, SeqCst).is_ok() {
            end.shutdown();
        }
    })?;
    let read = read_msg::<DaemonMsg>(stream);
    let in_time = state.compare_exchange(WAITING, ANSWERED, SeqCst, SeqCst).is_ok();
    drop(answered);
    let _ = watcher.join();
    if !in_time {
        return Err(ConnectError::Io(no_answer(limit, daemon, asked)));
    }
    Ok(read?)
}

struct Mirror {
    snap: Snapshot,
    claude: Option<Arc<ClaudeInfo>>,
    ide: Option<Arc<IdeProposal>>,
    program: Option<ProgramMark>,
    activity: Option<ProgramActivity>,
    woken: bool,
    tx: Sender<SessionEvent>,
}

pub(crate) struct Shared {
    pub(crate) desks: crate::deskclient::Desks,
    mirrors: Mutex<HashMap<SessionId, Mirror>>,
    writer: Mutex<Stream>,
    lost: std::sync::atomic::AtomicBool,
    heard: Mutex<Instant>,
    answers: Mutex<Option<AnswerFn>>,
    awaited: Mutex<Vec<u32>>,
    outgoing: Mutex<Option<OutgoingFn>>,
    view: bool,
}

type AnswerFn = Box<dyn Fn(u32, crate::query::Answer) + Send>;
type OutgoingFn = Box<dyn Fn(WireMessage) + Send>;

impl Shared {
    pub(crate) fn send(&self, msg: &ClientMsg) -> io::Result<()> {
        let mut w = self.writer.lock().unwrap_or_else(|p| p.into_inner());
        write_msg(&mut *w, msg)
    }
}

pub struct Client {
    shared: Arc<Shared>,
    replies: Receiver<DaemonMsg>,
    request: Mutex<u32>,
    pub daemon_pid: u32,
    pub role: Role,
}

impl Client {
    pub fn is_lost(&self) -> bool {
        self.shared.lost.load(std::sync::atomic::Ordering::SeqCst)
    }

    pub fn connect(ep: &Endpoint, role: Role, name: &str) -> Result<Client, ConnectError> {
        Client::connect_with(ep, role, name, Duration::from_secs(2))
    }

    pub fn connect_with(ep: &Endpoint, role: Role, name: &str, timeout: Duration) -> Result<Client, ConnectError> {
        Client::connect_within(ep, role, name, timeout, HELLO_LIMIT)
    }

    fn connect_within(
        ep: &Endpoint,
        role: Role,
        name: &str,
        timeout: Duration,
        limit: Duration,
    ) -> Result<Client, ConnectError> {
        let stream = match dial(ep, timeout) {
            Dial::Connected(s) => s,
            Dial::NotRunning => return Err(ConnectError::NotRunning),
            Dial::Failed(e) => return Err(ConnectError::Io(e)),
        };
        Client::greet(stream, role, name, limit_for(role, limit))
    }

    pub fn over(stream: Stream, role: Role, name: &str) -> Result<Client, ConnectError> {
        Client::greet(stream, role, name, None)
    }

    fn greet(mut stream: Stream, role: Role, name: &str, limit: Option<Duration>) -> Result<Client, ConnectError> {
        write_msg(
            &mut stream,
            &ClientMsg::Hello { magic: MAGIC, version: VERSION, role, name: name.into(), via: Via::Direct },
        )?;
        let daemon_pid = match first_answer(&mut stream, limit, Asked::Here)? {
            DaemonMsg::Welcome { daemon_pid, .. } => daemon_pid,
            DaemonMsg::Refused { reason } => return Err(ConnectError::Refused(reason)),
            _ => return Err(ConnectError::Refused("unexpected answer to Hello".into())),
        };
        let reader = stream.try_clone()?;
        let shared = Arc::new(Shared {
            mirrors: Mutex::new(HashMap::new()),
            writer: Mutex::new(stream),
            lost: std::sync::atomic::AtomicBool::new(false),
            heard: Mutex::new(Instant::now()),
            answers: Mutex::new(None),
            awaited: Mutex::new(Vec::new()),
            outgoing: Mutex::new(None),
            view: role == Role::View,
            desks: crate::deskclient::Desks::default(),
        });
        let (rtx, rrx) = unbounded();
        let sh = shared.clone();
        std::thread::Builder::new().name("haetty-client-reader".into()).spawn(move || reader_loop(reader, sh, rtx))?;
        Ok(Client { shared, replies: rrx, request: Mutex::new(0), daemon_pid, role })
    }

    pub fn open_desktop(
        &self,
        source: crate::desktop::Source,
        wake: Arc<dyn Fn() + Send + Sync>,
    ) -> Result<crate::deskclient::Desktop, String> {
        let role = if self.shared.view { Role::View } else { self.role };
        self.shared.desks.open(&self.shared, role, source, wake)
    }

    pub fn heard(&self) -> Instant {
        *self.shared.heard.lock().unwrap_or_else(|p| p.into_inner())
    }

    pub fn ping(&self) {
        if let Ok(_g) = self.request.try_lock() {
            while self.replies.try_recv().is_ok() {}
        }
        let _ = self.send(&ClientMsg::ListSessions);
    }

    pub fn connect_command(cmd: std::process::Command, role: Role, name: &str) -> Result<Client, ConnectError> {
        let sp = Spawned::start(cmd)?;
        let stream = sp.stream.try_clone()?;
        Client::over(stream, role, name).map_err(|e| sp.why(e))
    }

    pub fn connect_or_spawn(ep: &Endpoint, role: Role, name: &str) -> Result<Client, ConnectError> {
        match Client::connect(ep, role, name) {
            Err(ConnectError::NotRunning) => {}
            other => return other,
        }
        spawn_daemon()?;
        let end = Instant::now() + Duration::from_secs(3);
        loop {
            match Client::connect(ep, role, name) {
                Err(ConnectError::NotRunning) if Instant::now() < end => std::thread::sleep(Duration::from_millis(20)),
                other => return other,
            }
        }
    }

    pub fn send(&self, msg: &ClientMsg) -> io::Result<()> {
        self.shared.send(msg)
    }

    fn wait_reply<T>(&self, timeout: Duration, mut pick: impl FnMut(DaemonMsg) -> Option<T>) -> io::Result<T> {
        let end = Instant::now() + timeout;
        loop {
            let left = end.saturating_duration_since(Instant::now());
            match self.replies.recv_timeout(left) {
                Ok(DaemonMsg::Denied { what }) => {
                    return Err(io::Error::new(io::ErrorKind::PermissionDenied, format!("denied: {what}")))
                }
                Ok(m) => {
                    if let Some(t) = pick(m) {
                        return Ok(t);
                    }
                }
                Err(_) => return Err(io::Error::new(io::ErrorKind::TimedOut, "no answer from the daemon")),
            }
        }
    }

    pub fn on_answer(&self, f: impl Fn(u32, crate::query::Answer) + Send + 'static) {
        *self.shared.answers.lock().unwrap_or_else(|p| p.into_inner()) = Some(Box::new(f));
    }

    pub fn query(&self, query: crate::query::Query) -> io::Result<u32> {
        let mut g = self.request.lock().unwrap_or_else(|p| p.into_inner());
        *g = g.wrapping_add(1);
        let req = *g;
        self.send(&ClientMsg::Query { req, query })?;
        Ok(req)
    }

    pub fn ask(&self, query: crate::query::Query, timeout: Duration) -> io::Result<crate::query::Answer> {
        let mut g = self.request.lock().unwrap_or_else(|p| p.into_inner());
        *g = g.wrapping_add(1);
        let req = *g;
        self.shared.awaited.lock().unwrap_or_else(|p| p.into_inner()).push(req);
        let r = self.send(&ClientMsg::Query { req, query }).and_then(|()| {
            self.wait_reply(timeout, |m| match m {
                DaemonMsg::Answer { req: r, answer } if r == req => Some(answer),
                _ => None,
            })
        });
        self.shared.awaited.lock().unwrap_or_else(|p| p.into_inner()).retain(|r| *r != req);
        r
    }

    pub fn end_process(
        &self,
        session: &str,
        origin: crate::wire::Origin,
        pid: u32,
        start: u64,
    ) -> io::Result<Result<crate::wire::EndSignal, String>> {
        let mut g = self.request.lock().unwrap_or_else(|p| p.into_inner());
        *g = g.wrapping_add(1);
        let req = *g;
        self.send(&ClientMsg::EndProcess { req, session: session.to_owned(), origin, pid, start })?;
        self.wait_reply(Duration::from_secs(5), |m| match m {
            DaemonMsg::ProcessEnd { req: r, result } if r == req => Some(result),
            _ => None,
        })
    }

    pub fn sync(&self, timeout: Duration) -> bool {
        let _g = self.request.lock().unwrap_or_else(|p| p.into_inner());
        self.send(&ClientMsg::Sync).is_ok()
            && self
                .wait_reply(timeout, |m| match m {
                    DaemonMsg::Synced => Some(()),
                    _ => None,
                })
                .is_ok()
    }

    pub fn get_edit(&self, id: &str) -> io::Result<Option<Box<EditView>>> {
        self.get_edit_by(id, None)
    }

    pub fn get_edit_by(&self, id: &str, edit: Option<&str>) -> io::Result<Option<Box<EditView>>> {
        let _g = self.request.lock().unwrap_or_else(|p| p.into_inner());
        self.send(&ClientMsg::GetEdit { session: id.to_owned(), id: edit.map(str::to_string) })?;
        self.wait_reply(Duration::from_secs(5), |m| match m {
            DaemonMsg::Edit { session, edit } if session == id => Some(edit),
            _ => None,
        })
    }

    pub fn reporter(&self) -> Reporter {
        Reporter(self.shared.clone())
    }

    pub fn set_observable(&self, id: &str, on: bool) -> io::Result<()> {
        self.send(&ClientMsg::SetObservable { session: id.to_owned(), on })
    }

    pub fn clear_attention(&self, id: &str) -> io::Result<()> {
        self.send(&ClientMsg::ClearAttention { session: id.to_owned() })
    }

    pub fn health(&self) -> io::Result<DaemonHealth> {
        let _g = self.request.lock().unwrap_or_else(|p| p.into_inner());
        self.send(&ClientMsg::GetHealth)?;
        self.wait_reply(Duration::from_secs(5), |m| match m {
            DaemonMsg::Health(h) => Some(h),
            _ => None,
        })
    }

    pub fn claude_state(&self, session: &str) -> io::Result<ClaudeInfo> {
        let _g = self.request.lock().unwrap_or_else(|p| p.into_inner());
        self.send(&ClientMsg::GetClaude { session: session.to_string() })?;
        self.wait_reply(Duration::from_secs(5), |m| match m {
            DaemonMsg::ClaudeState { session: s, info } if s == session => Some(*info),
            _ => None,
        })
    }

    pub fn session_log(&self, session: &str) -> io::Result<Vec<LogEvent>> {
        let _g = self.request.lock().unwrap_or_else(|p| p.into_inner());
        self.send(&ClientMsg::GetSessionLog { session: session.to_string() })?;
        self.wait_reply(Duration::from_secs(5), |m| match m {
            DaemonMsg::SessionLog { session: s, events } if s == session => Some(events),
            _ => None,
        })
    }

    pub fn patches(&self, session: &str) -> io::Result<(u64, Vec<crate::wire::WirePatch>)> {
        let _g = self.request.lock().unwrap_or_else(|p| p.into_inner());
        self.send(&ClientMsg::GetPatches { session: session.to_string() })?;
        self.wait_reply(Duration::from_secs(5), |m| match m {
            DaemonMsg::Patches { session: s, gen, patches } if s == session => Some(Ok((gen, patches.0))),
            DaemonMsg::NoSession { session: s } if s == session => {
                Some(Err(io::Error::new(io::ErrorKind::NotFound, format!("no session {s}"))))
            }
            DaemonMsg::Denied { what } => Some(Err(io::Error::new(io::ErrorKind::PermissionDenied, what))),
            _ => None,
        })?
    }

    pub fn rows(&self, session: &str, from: u64, count: u32) -> io::Result<haetty_core::TextRows> {
        let _g = self.request.lock().unwrap_or_else(|p| p.into_inner());
        self.send(&ClientMsg::GetRows { session: session.to_string(), from, count })?;
        self.wait_reply(Duration::from_secs(10), |m| match m {
            DaemonMsg::Rows { session: s, rows } if s == session => Some(Ok(crate::wire::wire_to_rows(rows.0))),
            DaemonMsg::NoSession { session: s } if s == session => {
                Some(Err(io::Error::new(io::ErrorKind::NotFound, format!("no session {s}"))))
            }
            _ => None,
        })?
    }

    pub fn send_message(
        &self,
        from: Option<&str>,
        from_name: &str,
        to: Option<&str>,
        ask: bool,
        text: &str,
    ) -> io::Result<Result<u64, String>> {
        self.post(Post { from, from_name, to, ask, text, host: None, depth: 0 })
    }

    pub fn send_remote(
        &self,
        from: Option<&str>,
        from_name: &str,
        to: &str,
        host: &str,
        ask: bool,
        text: &str,
    ) -> io::Result<Result<u64, String>> {
        self.post(Post { from, from_name, to: Some(to), ask, text, host: Some(host), depth: 0 })
    }

    fn post(&self, p: Post) -> io::Result<Result<u64, String>> {
        let mut g = self.request.lock().unwrap_or_else(|p| p.into_inner());
        *g += 1;
        let req = *g;
        self.send(&ClientMsg::SendMessage {
            req,
            from: p.from.map(str::to_owned),
            from_name: p.from_name.to_owned(),
            to: p.to.map(str::to_owned),
            ask: p.ask,
            text: crate::wire::Secret(p.text.to_owned()),
            host: p.host.map(str::to_owned),
            depth: p.depth,
        })?;
        self.message_result(req)
    }

    pub fn relay_in(
        &self,
        host: &str,
        tab: &str,
        to: &str,
        ask: bool,
        depth: u8,
        text: &str,
    ) -> io::Result<Result<u64, String>> {
        self.post(Post { from: None, from_name: tab, to: Some(to), ask, text, host: Some(host), depth })
    }

    pub fn relay(&self, host: &str, on: bool) -> io::Result<()> {
        if !on {
            return self.send(&ClientMsg::Relay { host: host.to_owned(), on });
        }
        self.confirmed(&ClientMsg::Relay { host: host.to_owned(), on })
    }

    pub fn relay_result(&self, id: u64, result: Result<u64, String>) -> io::Result<()> {
        self.confirmed(&ClientMsg::RelayResult { id, result })
    }

    fn confirmed(&self, msg: &ClientMsg) -> io::Result<()> {
        let _g = self.request.lock().unwrap_or_else(|p| p.into_inner());
        self.send(msg)?;
        self.send(&ClientMsg::Sync)?;
        self.wait_reply(Duration::from_secs(5), |m| match m {
            DaemonMsg::Synced => Some(()),
            _ => None,
        })
    }

    pub fn on_outgoing(&self, f: impl Fn(WireMessage) + Send + 'static) {
        *self.shared.outgoing.lock().unwrap_or_else(|p| p.into_inner()) = Some(Box::new(f));
    }

    pub fn cancel_message(&self, id: u64) -> io::Result<Result<u64, String>> {
        let mut g = self.request.lock().unwrap_or_else(|p| p.into_inner());
        *g += 1;
        let req = *g;
        self.send(&ClientMsg::CancelMessage { req, id })?;
        self.message_result(req)
    }

    fn message_result(&self, req: u32) -> io::Result<Result<u64, String>> {
        self.wait_reply(Duration::from_secs(5), |m| match m {
            DaemonMsg::MessageResult { req: r, result } if r == req => Some(result),
            _ => None,
        })
    }

    pub fn messages(&self, session: Option<&str>) -> io::Result<Vec<crate::wire::WireMessage>> {
        let _g = self.request.lock().unwrap_or_else(|p| p.into_inner());
        let want = session.map(str::to_owned);
        self.send(&ClientMsg::GetMessages { session: want.clone() })?;
        self.wait_reply(Duration::from_secs(5), |m| match m {
            DaemonMsg::Messages { session: s, messages } if s == want => Some(messages),
            _ => None,
        })
    }

    pub fn set_receive(&self, session: &str, on: bool) -> io::Result<()> {
        self.send(&ClientMsg::SetReceive { session: Some(session.to_owned()), host: None, on })
    }

    pub fn set_receive_host(&self, host: &str, on: bool) -> io::Result<()> {
        self.send(&ClientMsg::SetReceive { session: None, host: Some(host.to_owned()), on })
    }

    pub fn list_sessions(&self) -> io::Result<Vec<SessionInfo>> {
        let _g = self.request.lock().unwrap_or_else(|p| p.into_inner());
        self.send(&ClientMsg::ListSessions)?;
        self.wait_reply(Duration::from_secs(5), |m| match m {
            DaemonMsg::Sessions(v) => Some(v),
            _ => None,
        })
    }

    pub fn create(&self, spec: CreateSpec) -> io::Result<SessionId> {
        let mut g = self.request.lock().unwrap_or_else(|p| p.into_inner());
        *g += 1;
        let req = *g;
        self.send(&ClientMsg::Create { req, spec })?;
        self.wait_reply(Duration::from_secs(10), |m| match m {
            DaemonMsg::Created { req: r, session } if r == req => Some(Ok(session)),
            DaemonMsg::CreateFailed { req: r, error } if r == req => Some(Err(error)),
            _ => None,
        })?
        .map_err(io::Error::other)
    }

    pub fn create_held(&self, spec: CreateSpec, by: &str) -> io::Result<SessionId> {
        let mut g = self.request.lock().unwrap_or_else(|p| p.into_inner());
        *g += 1;
        let req = *g;
        self.send(&ClientMsg::CreateHeld { req, spec, by: by.to_owned() })?;
        self.wait_reply(Duration::from_secs(10), |m| match m {
            DaemonMsg::Created { req: r, session } if r == req => Some(Ok(session)),
            DaemonMsg::CreateFailed { req: r, error } if r == req => Some(Err(error)),
            _ => None,
        })?
        .map_err(io::Error::other)
    }

    pub fn start_held(&self, session: &str, origin: crate::wire::Origin) -> io::Result<()> {
        let _g = self.request.lock().unwrap_or_else(|p| p.into_inner());
        self.send(&ClientMsg::StartHeld { session: session.to_owned(), origin })?;
        self.send(&ClientMsg::Sync)?;
        self.wait_reply(Duration::from_secs(10), |m| match m {
            DaemonMsg::Synced => Some(()),
            _ => None,
        })
    }

    pub fn attach(&self, id: &str, pid: Option<u32>) -> io::Result<RemoteSession> {
        let (tx, rx) = unbounded();
        self.shared.mirrors.lock().unwrap_or_else(|p| p.into_inner()).insert(
            id.to_owned(),
            Mirror {
                snap: Snapshot::default(),
                claude: None,
                ide: None,
                program: None,
                activity: None,
                woken: false,
                tx,
            },
        );
        self.send(&ClientMsg::Attach { session: id.to_owned() })?;
        Ok(RemoteSession {
            id: id.to_owned(),
            handle: RemoteHandle { id: id.to_owned(), shared: self.shared.clone(), pid },
            events: rx,
        })
    }

    pub fn detach(&self, id: &str) -> io::Result<()> {
        self.shared.mirrors.lock().unwrap_or_else(|p| p.into_inner()).remove(id);
        self.send(&ClientMsg::Detach { session: id.to_owned() })
    }

    pub fn disconnect(&self) {
        let mut w = self.shared.writer.lock().unwrap_or_else(|p| p.into_inner());
        w.shutdown();
        let ended = Stream::pipes(io::empty(), io::sink());
        ended.shutdown();
        *w = ended;
    }

    pub fn next_reply(&self, timeout: Duration) -> Option<DaemonMsg> {
        self.replies.recv_timeout(timeout).ok()
    }

    pub fn close(&self, id: &str) -> io::Result<()> {
        self.send(&ClientMsg::Close { session: id.to_owned() })
    }
}

impl Drop for Client {
    fn drop(&mut self) {
        self.disconnect();
    }
}

fn reader_loop(mut r: Stream, sh: Arc<Shared>, replies: Sender<DaemonMsg>) {
    loop {
        let msg = match read_msg::<DaemonMsg>(&mut r) {
            Ok(m) => {
                *sh.heard.lock().unwrap_or_else(|p| p.into_inner()) = Instant::now();
                m
            }
            Err(e) => {
                log::info!("daemon connection closed: {e}");
                sh.lost.store(true, std::sync::atomic::Ordering::SeqCst);
                let mut ms = sh.mirrors.lock().unwrap_or_else(|p| p.into_inner());
                for m in ms.values() {
                    let _ = m.tx.send(SessionEvent::Error("lost the connection to the daemon".into()));
                    let _ = m.tx.send(SessionEvent::Exited(haetty_core::ExitStatus { code: None, signal: None }));
                }
                ms.clear();
                drop(ms);
                sh.desks.lost();
                return;
            }
        };
        match msg {
            DaemonMsg::Frame(f) => {
                let mut ms = sh.mirrors.lock().unwrap_or_else(|p| p.into_inner());
                if let Some(m) = ms.get_mut(&f.session) {
                    apply_frame(&mut m.snap, &f);
                    if !m.woken {
                        m.woken = true;
                        let _ = m.tx.send(SessionEvent::Wakeup);
                    }
                }
            }
            DaemonMsg::Claude { session, info } => {
                let mut ms = sh.mirrors.lock().unwrap_or_else(|p| p.into_inner());
                if let Some(m) = ms.get_mut(&session) {
                    m.claude = (!info.ended).then(|| Arc::from(info));
                    if !m.woken {
                        m.woken = true;
                        let _ = m.tx.send(SessionEvent::Wakeup);
                    }
                }
            }
            DaemonMsg::Program { session, mark } => {
                let mut ms = sh.mirrors.lock().unwrap_or_else(|p| p.into_inner());
                if let Some(m) = ms.get_mut(&session) {
                    m.program = mark;
                    if mark.is_none() {
                        m.activity = None;
                    }
                    if !m.woken {
                        m.woken = true;
                        let _ = m.tx.send(SessionEvent::Wakeup);
                    }
                }
            }
            DaemonMsg::ProgramActivity { session, model, mode, commands, files } => {
                let mut ms = sh.mirrors.lock().unwrap_or_else(|p| p.into_inner());
                if let Some(m) = ms.get_mut(&session) {
                    let a = ProgramActivity { model, mode, commands: commands.0, files: files.0 };
                    m.activity = (!a.is_empty()).then_some(a);
                    if !m.woken {
                        m.woken = true;
                        let _ = m.tx.send(SessionEvent::Wakeup);
                    }
                }
            }
            DaemonMsg::Ide { session, proposal } => {
                let mut ms = sh.mirrors.lock().unwrap_or_else(|p| p.into_inner());
                if let Some(m) = ms.get_mut(&session) {
                    m.ide = proposal.map(Arc::from);
                    if !m.woken {
                        m.woken = true;
                        let _ = m.tx.send(SessionEvent::Wakeup);
                    }
                }
            }
            DaemonMsg::Event { session, event } => {
                let ms = sh.mirrors.lock().unwrap_or_else(|p| p.into_inner());
                if let Some(m) = ms.get(&session) {
                    let _ = m.tx.send(wire_to_event(event));
                }
            }
            DaemonMsg::NoSession { session } => {
                let ms = sh.mirrors.lock().unwrap_or_else(|p| p.into_inner());
                if let Some(m) = ms.get(&session) {
                    let _ = m.tx.send(SessionEvent::Error(format!("session {session} is gone")));
                    let _ = m.tx.send(SessionEvent::Exited(haetty_core::ExitStatus { code: None, signal: None }));
                }
                let _ = replies.send(DaemonMsg::NoSession { session });
            }
            DaemonMsg::DesktopOpened { req, opened } => sh.desks.opened(req, opened),
            DaemonMsg::DesktopUpdate(u) => sh.desks.update(u),
            DaemonMsg::DesktopClosed { desk, reason } => sh.desks.closed(&desk, reason),
            DaemonMsg::DesktopInputState { desk, state } => sh.desks.input_state(&desk, state),
            DaemonMsg::Outgoing(m) => {
                let f = sh.outgoing.lock().unwrap_or_else(|p| p.into_inner());
                if let Some(f) = f.as_ref() {
                    f(*m);
                }
            }
            DaemonMsg::Answer { req, answer } => {
                let awaited = sh.awaited.lock().unwrap_or_else(|p| p.into_inner()).contains(&req);
                let f = sh.answers.lock().unwrap_or_else(|p| p.into_inner());
                match f.as_ref().filter(|_| !awaited) {
                    Some(f) => f(req, answer),
                    None => {
                        let _ = replies.send(DaemonMsg::Answer { req, answer });
                    }
                }
            }
            other => {
                if let DaemonMsg::Denied { what } = &other {
                    log::warn!("daemon denied: {what}");
                }
                let _ = replies.send(other);
            }
        }
    }
}

#[derive(Clone)]
pub struct Reporter(Arc<Shared>);

impl Reporter {
    pub fn friction(&self, kind: &str, fields: &[(&str, String)]) {
        let msg = ClientMsg::Friction {
            kind: kind.into(),
            fields: fields.iter().map(|(k, v)| (k.to_string(), v.clone())).collect(),
        };
        if let Ok(mut w) = self.0.writer.try_lock() {
            let _ = write_msg(&mut *w, &msg);
        }
    }
}

pub struct RemoteSession {
    pub id: SessionId,
    pub handle: RemoteHandle,
    pub events: Receiver<SessionEvent>,
}

impl RemoteSession {
    pub fn unreachable(id: &str) -> RemoteSession {
        let shared = Arc::new(Shared {
            mirrors: Mutex::new(HashMap::new()),
            writer: Mutex::new(Stream::pipes(io::empty(), io::sink())),
            lost: std::sync::atomic::AtomicBool::new(true),
            heard: Mutex::new(Instant::now()),
            answers: Mutex::new(None),
            awaited: Mutex::new(Vec::new()),
            outgoing: Mutex::new(None),
            view: false,
            desks: crate::deskclient::Desks::default(),
        });
        let (_, events) = unbounded();
        RemoteSession { id: id.to_owned(), handle: RemoteHandle { id: id.to_owned(), shared, pid: None }, events }
    }
}

#[derive(Clone)]
pub struct RemoteHandle {
    id: SessionId,
    shared: Arc<Shared>,
    pid: Option<u32>,
}

impl RemoteHandle {
    fn send(&self, msg: ClientMsg) {
        if let Err(e) = self.shared.send(&msg) {
            log::debug!("send to daemon: {e}");
        }
    }
    fn input(&self, msg: ClientMsg) {
        if !self.shared.view {
            self.send(msg);
        }
    }
    pub fn id(&self) -> &str {
        &self.id
    }
    pub fn backend(&self) -> &str {
        "daemon"
    }
    pub fn pid(&self) -> Option<u32> {
        self.pid
    }
    pub fn write(&self, origin: Origin, bytes: impl Into<Vec<u8>>) {
        self.input(ClientMsg::Write { session: self.id.clone(), origin, bytes: Secret(bytes.into()) });
    }
    pub fn key(&self, origin: Origin, k: KeyInput) {
        self.input(ClientMsg::Key { session: self.id.clone(), origin, key: WireKey::from(&k) });
    }
    pub fn mouse(&self, origin: Origin, m: MouseInput) {
        self.input(ClientMsg::Mouse { session: self.id.clone(), origin, mouse: WireMouse::from(&m) });
    }
    pub fn wheel(&self, origin: Origin, lines: i32, col: u16, row: u16, mods: Mods) {
        self.input(ClientMsg::Wheel { session: self.id.clone(), origin, lines, col, row, mods: mods.bits() });
    }
    pub fn paste(&self, origin: Origin, text: impl Into<String>) {
        self.input(ClientMsg::Paste { session: self.id.clone(), origin, text: Secret(text.into()) });
    }
    pub fn focus(&self, focused: bool) {
        self.input(ClientMsg::Focus { session: self.id.clone(), focused });
    }
    pub fn resize(&self, size: GridSize) {
        self.input(ClientMsg::Resize { session: self.id.clone(), size: size.into() });
    }
    pub fn scroll(&self, to: ScrollTo) {
        self.input(ClientMsg::Scroll { session: self.id.clone(), to: to.into() });
    }
    pub fn set_color_scheme(&self, s: ColorSchemePref) {
        let scheme = match s {
            ColorSchemePref::Dark => 0,
            ColorSchemePref::Light => 1,
            ColorSchemePref::Unknown => 2,
        };
        self.input(ClientMsg::SetColorScheme { session: self.id.clone(), scheme });
    }
    pub fn set_colors(&self, c: haetty_core::TermColors) {
        self.input(ClientMsg::SetTheme { session: self.id.clone(), colors: c.into() });
    }
    pub fn claude(&self) -> Option<Arc<ClaudeInfo>> {
        self.shared.mirrors.lock().unwrap_or_else(|p| p.into_inner()).get(&self.id)?.claude.clone()
    }

    pub fn program_mark(&self) -> Option<ProgramMark> {
        self.shared.mirrors.lock().unwrap_or_else(|p| p.into_inner()).get(&self.id)?.program
    }

    pub fn program_activity(&self) -> Option<ProgramActivity> {
        self.shared.mirrors.lock().unwrap_or_else(|p| p.into_inner()).get(&self.id)?.activity.clone()
    }

    pub fn seed_program_mark(&self, mark: Option<ProgramMark>) {
        if let Some(m) = self.shared.mirrors.lock().unwrap_or_else(|p| p.into_inner()).get_mut(&self.id) {
            m.program = mark;
        }
    }

    pub fn ide(&self) -> Option<Arc<IdeProposal>> {
        self.shared.mirrors.lock().unwrap_or_else(|p| p.into_inner()).get(&self.id)?.ide.clone()
    }

    pub fn ide_answer(&self, origin: Origin, id: u64, accept: bool) {
        self.input(ClientMsg::IdeAnswer { session: self.id.clone(), origin, id, accept });
    }

    pub fn snapshot(&self) -> Option<Snapshot> {
        let snap = {
            let mut ms = self.shared.mirrors.lock().unwrap_or_else(|p| p.into_inner());
            let m = ms.get_mut(&self.id)?;
            m.woken = false;
            m.snap.clone()
        };
        self.send(ClientMsg::NextFrame { session: self.id.clone() });
        Some(snap)
    }
}

#[cfg(windows)]
pub fn keep_standard_handles() {
    #[link(name = "kernel32")]
    extern "system" {
        fn GetStdHandle(which: u32) -> *mut core::ffi::c_void;
        fn SetHandleInformation(handle: *mut core::ffi::c_void, mask: u32, flags: u32) -> i32;
    }
    const HANDLE_FLAG_INHERIT: u32 = 1;
    for which in [-10i32 as u32, -11i32 as u32, -12i32 as u32] {
        // SAFETY: plain Win32 calls on this process's own standard handles; one that is missing or closed is refused.
        unsafe {
            let handle = GetStdHandle(which);
            if !handle.is_null() && handle as isize != -1 {
                SetHandleInformation(handle, HANDLE_FLAG_INHERIT, 0);
            }
        }
    }
}

pub fn spawn_daemon() -> io::Result<()> {
    start_daemon(daemon_command(&crate::product::exe_path()))
}

fn daemon_command(exe: &std::path::Path) -> std::process::Command {
    let mut cmd = std::process::Command::new(exe);
    cmd.arg("daemon")
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null());
    cmd
}

fn start_daemon(mut cmd: std::process::Command) -> io::Result<()> {
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        // SAFETY: setsid is async-signal-safe; called between fork and exec.
        unsafe {
            cmd.pre_exec(|| {
                if libc::setsid() == -1 {
                    return Err(io::Error::last_os_error());
                }
                Ok(())
            });
        }
        let child = cmd.spawn()?;
        std::thread::spawn(move || {
            let mut child = child;
            let _ = child.wait();
        });
        Ok(())
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const DETACHED_PROCESS: u32 = 0x0000_0008;
        const CREATE_NEW_PROCESS_GROUP: u32 = 0x0000_0200;
        const CREATE_BREAKAWAY_FROM_JOB: u32 = 0x0100_0000;
        cmd.creation_flags(DETACHED_PROCESS | CREATE_NEW_PROCESS_GROUP | CREATE_BREAKAWAY_FROM_JOB);
        keep_standard_handles();
        match haetty_core::SpawnSerial::spawn_serial(&mut cmd) {
            Ok(_) => Ok(()),
            Err(e) if e.raw_os_error() == Some(5) => {
                log::warn!("daemon: job does not allow breakaway; starting it inside the job");
                cmd.creation_flags(DETACHED_PROCESS | CREATE_NEW_PROCESS_GROUP);
                haetty_core::SpawnSerial::spawn_serial(&mut cmd).map(|_| ())
            }
            Err(e) => Err(e),
        }
    }
}

#[cfg(test)]
mod daemon_start {
    use std::path::{Path, PathBuf};
    use std::time::{Duration, Instant};

    const STAND_IN: &str = "HAETTY_TEST_DAEMON_STAND_IN";

    #[cfg(unix)]
    fn stand_in(folder: &Path) -> PathBuf {
        let exe = folder.join("haetty");
        let script =
            format!("#!/bin/sh\nprintf '%s' \"$*\" > '{0}.started'\nsleep 4\n: > '{0}.ended'\n", exe.display());
        haetty_testkit::executable_script(&exe, script);
        exe
    }

    #[cfg(windows)]
    fn stand_in(folder: &Path) -> PathBuf {
        let exe = folder.join("haetty.exe");
        haetty_testkit::fake::recording(&exe);
        exe
    }

    #[cfg(unix)]
    fn arguments(exe: &Path) -> Vec<String> {
        vec![std::fs::read_to_string(format!("{}.started", exe.display())).unwrap()]
    }

    #[cfg(windows)]
    fn arguments(exe: &Path) -> Vec<String> {
        haetty_testkit::fake::started(exe).unwrap().1
    }

    #[test]
    fn starts_the_stand_in_for_a_daemon() {
        let Some(exe) = std::env::var_os(STAND_IN) else { return };
        super::start_daemon(super::daemon_command(Path::new(&exe))).unwrap();
    }

    #[test]
    fn the_reader_of_the_command_that_starts_the_daemon_does_not_wait_for_the_daemon() {
        use std::io::Read as _;
        use std::process::Stdio;
        let dir = haetty_testkit::run_dir("daemon-start");
        let folder = dir.join("새 폴더 a");
        std::fs::create_dir_all(&folder).unwrap();
        let exe = stand_in(&folder);
        let ended = PathBuf::from(format!("{}.ended", exe.display()));
        let mut starter = std::process::Command::new(std::env::current_exe().unwrap())
            .args(["--exact", "client::daemon_start::starts_the_stand_in_for_a_daemon", "--nocapture"])
            .env(STAND_IN, &exe)
            .env("HAETTY_FAKE_STAY_MS", "4000")
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .unwrap();
        let mut out = String::new();
        starter.stdout.take().unwrap().read_to_string(&mut out).unwrap();
        let daemon_still_runs = !ended.exists();
        assert!(starter.wait().unwrap().success(), "{out}");
        let end = Instant::now() + Duration::from_secs(30);
        while !ended.exists() {
            assert!(Instant::now() < end, "the stand-in did not run: {out}");
            std::thread::sleep(Duration::from_millis(50));
        }
        assert!(daemon_still_runs, "the command's output ended only when the daemon did");
        assert_eq!(arguments(&exe), ["daemon"]);
        haetty_testkit::remove_dir_all(&dir);
    }
}

struct Post<'a> {
    from: Option<&'a str>,
    from_name: &'a str,
    to: Option<&'a str>,
    ask: bool,
    text: &'a str,
    host: Option<&'a str>,
    depth: u8,
}

pub struct Spawned {
    pub stream: Stream,
    said: Option<Arc<Mutex<Vec<u8>>>>,
}

impl Spawned {
    pub fn start(cmd: std::process::Command) -> io::Result<Spawned> {
        Spawned::start_with(cmd, None)
    }

    pub fn start_with(mut cmd: std::process::Command, stderr: Option<std::process::Stdio>) -> io::Result<Spawned> {
        use std::process::Stdio;
        let keep = stderr.is_none();
        let mut child = haetty_core::SpawnSerial::spawn_serial(
            cmd.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(stderr.unwrap_or_else(Stdio::piped)),
        )?;
        let said = Arc::new(Mutex::new(Vec::<u8>::new()));
        if let Some(err) = child.stderr.take() {
            tail(err, said.clone())?;
        }
        Ok(Spawned { stream: Stream::child(child)?, said: keep.then_some(said) })
    }

    pub fn over(stream: Stream, stderr: impl io::Read + Send + 'static) -> io::Result<Spawned> {
        let said = Arc::new(Mutex::new(Vec::<u8>::new()));
        tail(stderr, said.clone())?;
        Ok(Spawned { stream, said: Some(said) })
    }

    pub fn why(&self, e: ConnectError) -> ConnectError {
        if let ConnectError::Refused(r) = e {
            return ConnectError::Remote(remote_refusal(&r));
        }
        let Some(said) = &self.said else { return ConnectError::Remote(format!("{NO_ANSWER}: {e}")) };
        let end = Instant::now() + Duration::from_secs(2);
        loop {
            let text = String::from_utf8_lossy(&said.lock().unwrap_or_else(|p| p.into_inner())).into_owned();
            if let Some(last) = text.lines().map(str::trim).rfind(|l| !l.is_empty()) {
                return ConnectError::Remote(format!("{last} ({NO_ANSWER})"));
            }
            if Instant::now() > end {
                return ConnectError::Remote(format!("{NO_ANSWER}: {e}"));
            }
            std::thread::sleep(Duration::from_millis(20));
        }
    }
}

fn tail(mut err: impl io::Read + Send + 'static, said: Arc<Mutex<Vec<u8>>>) -> io::Result<()> {
    std::thread::Builder::new().name("haetty-bridge-stderr".into()).spawn(move || {
        let mut buf = [0u8; 1024];
        while let Ok(n @ 1..) = io::Read::read(&mut err, &mut buf) {
            let mut v = said.lock().unwrap_or_else(|p| p.into_inner());
            v.extend_from_slice(&buf[..n]);
            let cut = v.len().saturating_sub(4096);
            v.drain(..cut);
        }
    })?;
    Ok(())
}

const NO_ANSWER: &str = "the remote ended without answering; a haetty older than 0.8.0 has no `haetty bridge`";

pub fn version_refusal() -> String {
    format!("remote haetty {} (protocol {VERSION})", env!("CARGO_PKG_VERSION"))
}

pub(crate) fn remote_refusal(reason: &str) -> String {
    if reason.starts_with("remote haetty ") {
        format!("{reason}, here {}", &version_refusal()["remote ".len()..])
    } else {
        format!("remote: {reason}")
    }
}

#[cfg(test)]
mod refusal_text {
    use super::ConnectError;

    #[test]
    fn a_remote_of_another_version_is_named_with_both_versions() {
        let here = super::version_refusal();
        let t = super::remote_refusal("remote haetty 0.7.1 (protocol 24)");
        assert_eq!(t, format!("remote haetty 0.7.1 (protocol 24), here {}", &here[7..]));
        assert!(t.ends_with(&format!("(protocol {})", super::VERSION)), "{t}");
        assert_eq!(
            super::remote_refusal("Report is not accepted through a bridge"),
            "remote: Report is not accepted through a bridge"
        );
    }

    #[test]
    fn a_command_started_elsewhere_fails_in_the_last_line_of_its_standard_error() {
        let stream = crate::transport::Stream::pipes(std::io::empty(), std::io::sink());
        let said =
            "Warning: Permanently added 'h' to the list of known hosts.\r\nme@h: Permission denied (publickey).\r\n";
        let sp = super::Spawned::over(stream, said.as_bytes()).unwrap();
        let why = sp.why(ConnectError::Io(std::io::ErrorKind::UnexpectedEof.into())).to_string();
        assert!(why.starts_with("me@h: Permission denied (publickey). (the remote ended without answering"), "{why}");
        let refused = sp.why(ConnectError::Refused("remote haetty 0.7.1 (protocol 24)".into())).to_string();
        assert!(refused.starts_with("remote haetty 0.7.1 (protocol 24), here "), "{refused}");
    }

    #[test]
    fn another_versions_daemon_is_named_in_plain_words() {
        let t = ConnectError::Refused("protocol version 24, daemon speaks 23".into()).to_string();
        assert!(t.starts_with("a haetty daemon of another version is running (protocol version 24, daemon speaks 23)."));
        assert!(!t.contains("  "), "{t}");
    }
}

#[cfg(test)]
mod disconnect {
    use super::*;
    use crate::transport::Listener;
    use std::io::Read;

    fn endpoint() -> Endpoint {
        #[cfg(windows)]
        return Endpoint(format!(r"\\.\pipe\haetty-test-disconnect-{}", std::process::id()).into());
        #[cfg(unix)]
        return Endpoint(
            std::env::var_os("HAETTY_TEST_TMP")
                .map(std::path::PathBuf::from)
                .unwrap_or_else(std::env::temp_dir)
                .join(format!("dc{}", std::process::id()))
                .join("s"),
        );
    }

    #[test]
    fn disconnect_alone_ends_the_connection_for_the_daemon_and_later_sends_fail() {
        let ep = endpoint();
        let listener = Listener::bind(&ep).unwrap();
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let mut s = listener.accept().unwrap();
            let _: ClientMsg = read_msg(&mut s).unwrap();
            write_msg(&mut s, &DaemonMsg::Welcome { version: VERSION, daemon_pid: 1 }).unwrap();
            let mut b = [0u8; 64];
            let _ = tx.send(s.read(&mut b).ok());
        });
        let client = Client::connect_with(&ep, Role::Control, "t", Duration::from_secs(5)).unwrap();
        client.disconnect();
        let seen = rx.recv_timeout(Duration::from_secs(30));
        let later = client.close("x");
        #[cfg(unix)]
        if let Some(dir) = ep.0.parent() {
            let _ = std::fs::remove_dir_all(dir);
        }
        assert_eq!(seen, Ok(Some(0)), "the daemon did not see the client go");
        assert!(later.is_err());
    }
}

#[cfg(test)]
mod hello {
    use super::*;
    use crate::transport::Listener;
    use std::io::Read;
    use std::sync::mpsc::channel;

    const WELCOME: DaemonMsg = DaemonMsg::Welcome { version: VERSION, daemon_pid: 7 };
    const SOON: Duration = Duration::from_secs(10);

    fn endpoint(name: &str) -> Endpoint {
        #[cfg(windows)]
        return Endpoint(format!(r"\\.\pipe\haetty-test-hello-{name}-{}", std::process::id()).into());
        #[cfg(unix)]
        return Endpoint(
            std::env::var_os("HAETTY_TEST_TMP")
                .map(std::path::PathBuf::from)
                .unwrap_or_else(std::env::temp_dir)
                .join(format!("hl{name}{}", std::process::id()))
                .join("s"),
        );
    }

    fn tidy(ep: &Endpoint) {
        #[cfg(unix)]
        if let Some(dir) = ep.0.parent() {
            let _ = std::fs::remove_dir_all(dir);
        }
        #[cfg(windows)]
        let _ = ep;
    }

    fn serve(name: &str, daemon: impl FnOnce(Stream) + Send + 'static) -> Endpoint {
        let ep = endpoint(name);
        let listener = Listener::bind(&ep).unwrap();
        std::thread::spawn(move || {
            let mut s = listener.accept().unwrap();
            let _: ClientMsg = read_msg(&mut s).unwrap();
            daemon(s);
        });
        ep
    }

    fn dialed(ep: &Endpoint) -> Stream {
        match dial(ep, Duration::from_secs(5)) {
            Dial::Connected(s) => s,
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn a_daemon_that_never_answers_ends_the_wait_at_the_limit_and_sees_the_client_go() {
        const LIMIT: Duration = Duration::from_millis(600);
        let (saw, seen) = channel();
        let ep = serve("silent", move |mut s| {
            let mut b = [0u8; 64];
            let _ = saw.send(s.read(&mut b).ok());
        });
        let stream = dialed(&ep);
        let (done, waits) = channel();
        std::thread::spawn(move || {
            let _ = done.send(Client::greet(stream, Role::Control, "t", Some(LIMIT)).map(|_| ()));
        });
        assert!(waits.recv_timeout(LIMIT / 2).is_err(), "the wait ended before the limit");
        let ended = waits.recv_timeout(SOON).expect("the wait for the answer has no end");
        let daemon_saw = seen.recv_timeout(SOON);
        tidy(&ep);
        let Err(ConnectError::Io(e)) = ended else { panic!("{ended:?}") };
        assert_eq!(e.kind(), io::ErrorKind::TimedOut, "{e}");
        let text = ConnectError::Io(e).to_string();
        assert!(text.contains("did not answer within 0.6 s. Nothing was ended."), "{text}");
        #[cfg(any(windows, target_os = "linux"))]
        assert!(text.contains(&format!("the daemon (process {})", std::process::id())), "{text}");
        assert!(
            matches!(daemon_saw, Ok(None | Some(0))),
            "the daemon's end still holds the connection: {daemon_saw:?}"
        );
    }

    #[test]
    fn an_answer_in_time_leaves_a_connection_that_still_works_after_the_limit() {
        const LIMIT: Duration = Duration::from_secs(2);
        let (got, gets) = channel();
        let ep = serve("answers", move |mut s| {
            write_msg(&mut s, &WELCOME).unwrap();
            let _ = got.send(read_msg::<ClientMsg>(&mut s).ok());
        });
        let client = Client::greet(dialed(&ep), Role::Control, "t", Some(LIMIT)).unwrap();
        std::thread::sleep(LIMIT + Duration::from_millis(500));
        let sent = client.send(&ClientMsg::ListSessions);
        let arrived = gets.recv_timeout(SOON);
        tidy(&ep);
        assert_eq!(client.daemon_pid, 7);
        assert!(sent.is_ok(), "{sent:?}");
        assert_eq!(arrived, Ok(Some(ClientMsg::ListSessions)));
    }

    #[test]
    fn an_answered_greeting_keeps_nothing_that_holds_the_connection_open() {
        let silent_after_welcome = |name: &str| {
            let (saw, seen) = channel();
            let ep = serve(name, move |mut s| {
                write_msg(&mut s, &WELCOME).unwrap();
                let mut b = [0u8; 64];
                let _ = saw.send(s.read(&mut b).ok());
            });
            (ep, seen)
        };
        let (ep, seen) = silent_after_welcome("observer");
        let began = Instant::now();
        drop(crate::ObserverClient::connect(&ep, "t").unwrap());
        let observer = seen.recv_timeout(SOON);
        tidy(&ep);
        let (ep, seen) = silent_after_welcome("task");
        drop(crate::TaskClient::connect(&ep, "t").unwrap());
        let task = seen.recv_timeout(SOON);
        tidy(&ep);
        assert!(SOON * 2 < HELLO_LIMIT);
        assert!(began.elapsed() < HELLO_LIMIT, "{:?}", began.elapsed());
        assert_eq!(observer, Ok(Some(0)), "the observer's connection stayed open for the daemon");
        assert_eq!(task, Ok(Some(0)), "the task client's connection stayed open for the daemon");
    }

    #[test]
    fn an_answer_that_comes_at_the_limit_is_a_working_connection_or_a_timeout() {
        const LIMIT: Duration = Duration::from_millis(40);
        let mut ends = (0, 0);
        for i in 0..24 {
            let (got, gets) = channel();
            let ep = serve(&format!("edge{i}"), move |mut s| {
                std::thread::sleep(LIMIT);
                let _ = write_msg(&mut s, &WELCOME);
                let _ = got.send(read_msg::<ClientMsg>(&mut s).is_ok());
            });
            let greeted = Client::greet(dialed(&ep), Role::Control, "t", Some(LIMIT));
            let sent = greeted.as_ref().ok().map(|c| c.send(&ClientMsg::ListSessions).is_ok());
            let arrived = gets.recv_timeout(SOON);
            tidy(&ep);
            match greeted {
                Ok(_) => {
                    assert_eq!(
                        (sent, arrived),
                        (Some(true), Ok(true)),
                        "round {i}: a connection that was shut was handed out"
                    );
                    ends.0 += 1;
                }
                Err(ConnectError::Io(e)) if e.kind() == io::ErrorKind::TimedOut => {
                    assert_eq!(arrived, Ok(false), "round {i}: the daemon's end stayed open after the timeout");
                    ends.1 += 1;
                }
                Err(e) => panic!("round {i}: {e}"),
            }
        }
        assert_eq!(ends.0 + ends.1, 24, "{ends:?}");
    }

    struct Late(Duration, io::Cursor<Vec<u8>>);

    impl Read for Late {
        fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
            std::thread::sleep(std::mem::take(&mut self.0));
            self.1.read(buf)
        }
    }

    #[test]
    fn a_bridge_s_message_says_that_the_process_is_one_of_its_own_machine() {
        let limit = Duration::from_secs(30);
        let here = no_answer(limit, Some(1234), Asked::Here).to_string();
        assert_eq!(
            here,
            "the daemon (process 1234) did not answer within 30 s. Nothing was ended. Try again; if it stays like \
             this, end that `haetty daemon` process (its sessions end with it)"
        );
        assert_eq!(name_machine(&here, "pauli"), here, "a message about this machine's daemon is left as it is");
        let there = no_answer(limit, Some(1234), Asked::ByBridge).to_string();
        assert_eq!(
            there,
            "the daemon on that machine (its process there: 1234, which is no process of this machine) did not \
             answer within 30 s. Nothing was ended. Try again; if it stays like this, end that `haetty daemon` \
             process on that machine (its sessions end with it)"
        );
        let shown = name_machine(&remote_refusal(&there), "pauli");
        assert_eq!(
            shown,
            "remote: the daemon on pauli (its process there: 1234, which is no process of this machine) did not \
             answer within 30 s. Nothing was ended. Try again; if it stays like this, end that `haetty daemon` \
             process on pauli (its sessions end with it)"
        );
        assert_eq!(name_machine(&there, ""), there, "no name known: the words as the bridge sent them");
        let unknown = no_answer(limit, None, Asked::ByBridge).to_string();
        assert!(unknown.starts_with("the daemon on that machine did not answer within 30 s."), "{unknown}");
        assert!(unknown.ends_with("end that `haetty daemon` process on that machine (its sessions end with it)"));
        let other = "the lessons of pauli are shown only: change them on that machine";
        assert_eq!(name_machine(other, "pauli"), other, "only this message is reworded");
    }

    #[test]
    fn an_answer_read_after_the_limit_is_a_timeout_although_the_read_succeeded() {
        const LIMIT: Duration = Duration::from_millis(200);
        let mut welcome = Vec::new();
        write_msg(&mut welcome, &WELCOME).unwrap();
        let mut stream = Stream::pipes(Late(LIMIT * 3, io::Cursor::new(welcome)), io::sink());
        let began = Instant::now();
        let answer = first_answer(&mut stream, Some(LIMIT), Asked::Here);
        assert!(began.elapsed() >= LIMIT * 3, "the read was not what ended the wait");
        let Err(ConnectError::Io(e)) = answer else { panic!("{answer:?}") };
        assert_eq!(e.kind(), io::ErrorKind::TimedOut, "{e}");
    }

    #[test]
    fn every_role_but_report_has_the_limit() {
        for role in [Role::Control, Role::Observe, Role::Task, Role::View] {
            assert_eq!(hello_limit(role), Some(HELLO_LIMIT), "{role:?}");
        }
        assert_eq!(hello_limit(Role::Report), None);
        assert_eq!(HELLO_LIMIT, Duration::from_secs(30));
    }

    #[test]
    fn with_the_same_short_limit_a_control_client_ends_and_a_report_client_waits_on() {
        const LIMIT: Duration = Duration::from_millis(600);
        let silent = |name: &str| {
            let (release, held) = channel::<()>();
            let ep = serve(name, move |s| {
                let _ = held.recv();
                drop(s);
            });
            (ep, release)
        };
        let connect = |ep: &Endpoint, role: Role| {
            let (done, waits) = channel();
            let at = ep.clone();
            std::thread::spawn(move || {
                let dialed = Client::connect_within(&at, role, "t", Duration::from_millis(50), LIMIT);
                let _ = done.send(dialed.map(|_| ()));
            });
            waits
        };
        let (control_at, control_release) = silent("rule-control");
        let (report_at, report_release) = silent("rule-report");
        let control = connect(&control_at, Role::Control);
        let report = connect(&report_at, Role::Report);
        let control_end = control.recv_timeout(SOON);
        let report_early = report.recv_timeout(LIMIT * 3);
        let _ = control_release.send(());
        report_release.send(()).unwrap();
        let report_end = report.recv_timeout(SOON);
        tidy(&control_at);
        tidy(&report_at);
        let Ok(Err(ConnectError::Io(e))) = control_end else { panic!("{control_end:?}") };
        assert_eq!(e.kind(), io::ErrorKind::TimedOut, "{e}");
        assert!(report_early.is_err(), "a Report client's wait ended by itself: {report_early:?}");
        let Ok(Err(ConnectError::Io(e))) = report_end else { panic!("{report_end:?}") };
        assert_ne!(e.kind(), io::ErrorKind::TimedOut, "{e}");
    }

    #[test]
    fn without_a_limit_the_answer_is_read_as_before_and_the_hooks_are_the_only_callers_without_one() {
        let whole = include_str!("client.rs");
        let code = &whole[..whole.find("#[cfg(test)]").unwrap()];
        let body = &code[code.find("pub(crate) fn first_answer").unwrap()..];
        let body = &body[..body.find("\n}\n").unwrap()];
        let plain = body.find("let Some(limit) = limit else { return Ok(read_msg::<DaemonMsg>(stream)?) };").unwrap();
        for later in ["peer_pid", "try_clone", "thread::Builder", "shutdown"] {
            assert_eq!(body.matches(later).count(), 1, "{later}");
            assert!(body.find(later).unwrap() > plain, "{later} comes before the return for a wait without a limit");
        }
        assert_eq!(code.matches("first_answer(&mut stream, limit, Asked::Here)?").count(), 1);
        assert_eq!(code.matches("Client::greet(stream, role, name, limit_for(role, limit))").count(), 1);
        assert_eq!(code.matches("Client::connect_within(ep, role, name, timeout, HELLO_LIMIT)").count(), 1);
        assert_eq!(code.matches("connect_within(").count(), 2);
        assert_eq!(code.matches("Client::greet(stream, role, name, None)").count(), 1);
        assert_eq!(code.matches("Client::greet(").count(), 2);
        let observer = include_str!("observer.rs");
        assert_eq!(observer.matches("ObserverClient::greet(stream, name, hello_limit(Role::Observe))").count(), 1);
        assert_eq!(observer.matches("ObserverClient::greet(stream, name, None)").count(), 1);
        assert_eq!(observer.matches("read_msg::<DaemonMsg>(").count(), 2);
        let task = include_str!("taskclient.rs");
        assert_eq!(task.matches("TaskClient::greet(stream, name, hello_limit(Role::Task))").count(), 1);
        assert_eq!(task.matches("TaskClient::greet(stream, name, None)").count(), 1);
        assert_eq!(task.matches("read_msg::<DaemonMsg>(").count(), 1);
        let hook = include_str!("../../haetty-cc/src/report.rs");
        assert_eq!(hook.matches("Client::").count(), 1);
        assert!(hook.contains(r#"Client::connect_with(&ep, Role::Report, "hook", DIAL)"#));
        let proxy = include_str!("../../haetty-cc/src/proxy.rs");
        assert_eq!(proxy.matches("Client::").count(), 1);
        assert!(proxy.contains(r#"Client::connect_with(&ep, Role::Report, "claude-proxy", dial)"#));
    }
}
