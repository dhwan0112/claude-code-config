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

struct Mirror {
    snap: Snapshot,
    claude: Option<Arc<ClaudeInfo>>,
    ide: Option<Arc<IdeProposal>>,
    program: Option<ProgramMark>,
    activity: Option<ProgramActivity>,
    marks: MessageMarks,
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
    given_up: Mutex<Vec<u32>>,
    outgoing: Mutex<Option<OutgoingFn>>,
    sudo: Mutex<Option<SudoFn>>,
    view: bool,
}

type SudoFn = Box<dyn Fn(SudoEvent) + Send>;
type AnswerFn = Box<dyn Fn(u32, crate::query::Answer) + Send>;
type OutgoingFn = Box<dyn Fn(WireMessage) + Send>;

pub const CREATE_LIMIT: Duration = Duration::from_secs(10);
pub const GIVEN_UP_MAX: usize = 64;

fn creation(m: DaemonMsg, req: u32) -> Option<Result<SessionId, String>> {
    match m {
        DaemonMsg::Created { req: r, session } if r == req => Some(Ok(session)),
        DaemonMsg::CreateFailed { req: r, error } if r == req => Some(Err(error)),
        _ => None,
    }
}

impl Shared {
    pub(crate) fn send(&self, msg: &ClientMsg) -> io::Result<()> {
        let mut w = self.writer.lock().unwrap_or_else(|p| p.into_inner());
        write_msg(&mut *w, msg)
    }

    fn creation_answered(&self, answer: DaemonMsg, replies: &Sender<DaemonMsg>) {
        let (req, made) = match &answer {
            DaemonMsg::Created { req, session } => (*req, Some(session.clone())),
            DaemonMsg::CreateFailed { req, .. } => (*req, None),
            _ => return,
        };
        let mut gone = self.given_up.lock().unwrap_or_else(|p| p.into_inner());
        let Some(at) = gone.iter().position(|r| *r == req) else {
            let _ = replies.send(answer);
            return;
        };
        gone.remove(at);
        drop(gone);
        let Some(session) = made else { return };
        log::warn!("the daemon made session {session} after the wait for it had ended: closing it");
        if let Err(e) = self.send(&ClientMsg::Close { session }) {
            log::warn!("the late session could not be closed: {e}");
        }
    }
}

pub struct Client {
    shared: Arc<Shared>,
    replies: Receiver<DaemonMsg>,
    request: Mutex<()>,
    number: std::sync::atomic::AtomicU32,
    syncs: Mutex<u32>,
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
        let stream = match dial(ep, timeout) {
            Dial::Connected(s) => s,
            Dial::NotRunning => return Err(ConnectError::NotRunning),
            Dial::Failed(e) => return Err(ConnectError::Io(e)),
        };
        Client::over(stream, role, name)
    }

    pub fn over(mut stream: Stream, role: Role, name: &str) -> Result<Client, ConnectError> {
        write_msg(
            &mut stream,
            &ClientMsg::Hello { magic: MAGIC, version: VERSION, role, name: name.into(), via: Via::Direct },
        )?;
        let daemon_pid = match read_msg::<DaemonMsg>(&mut stream)? {
            DaemonMsg::Welcome { daemon_pid, .. } => daemon_pid,
            DaemonMsg::Refused { reason } => return Err(ConnectError::Refused(reason)),
            _ => return Err(ConnectError::Refused("unexpected answer to Hello".into())),
        };
        let _ = stream.set_read_timeout(None);
        let reader = stream.try_clone()?;
        let shared = Arc::new(Shared {
            mirrors: Mutex::new(HashMap::new()),
            writer: Mutex::new(stream),
            lost: std::sync::atomic::AtomicBool::new(false),
            heard: Mutex::new(Instant::now()),
            answers: Mutex::new(None),
            awaited: Mutex::new(Vec::new()),
            given_up: Mutex::new(Vec::new()),
            outgoing: Mutex::new(None),
            sudo: Mutex::new(None),
            view: role == Role::View,
            desks: crate::deskclient::Desks::default(),
        });
        let (rtx, rrx) = unbounded();
        let sh = shared.clone();
        std::thread::Builder::new().name("haetty-client-reader".into()).spawn(move || reader_loop(reader, sh, rtx))?;
        Ok(Client {
            shared,
            replies: rrx,
            request: Mutex::new(()),
            number: Default::default(),
            syncs: Default::default(),
            daemon_pid,
            role,
        })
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
            while let Ok(m) = self.replies.try_recv() {
                self.took(&m);
            }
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
        if matches!(msg, ClientMsg::Sync) {
            *self.syncs() += 1;
        }
        self.shared.send(msg)
    }

    fn next_number(&self) -> u32 {
        self.number.fetch_add(1, std::sync::atomic::Ordering::Relaxed).wrapping_add(1)
    }

    fn syncs(&self) -> std::sync::MutexGuard<'_, u32> {
        self.syncs.lock().unwrap_or_else(|p| p.into_inner())
    }

    fn took(&self, m: &DaemonMsg) {
        if matches!(m, DaemonMsg::Synced) {
            let mut n = self.syncs();
            *n = n.saturating_sub(1);
        }
    }

    fn nothing_late(&self) -> bool {
        *self.syncs() == 0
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
                    self.took(&m);
                    if let Some(t) = pick(m) {
                        return Ok(t);
                    }
                    if left.is_zero() {
                        return Err(io::Error::new(io::ErrorKind::TimedOut, "only other answers from the daemon"));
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
        let req = self.next_number();
        self.send(&ClientMsg::Query { req, query })?;
        Ok(req)
    }

    pub fn ask(&self, query: crate::query::Query, timeout: Duration) -> io::Result<crate::query::Answer> {
        let _g = self.request.lock().unwrap_or_else(|p| p.into_inner());
        let req = self.next_number();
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
        let _g = self.request.lock().unwrap_or_else(|p| p.into_inner());
        let req = self.next_number();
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
                    DaemonMsg::Synced if self.nothing_late() => Some(()),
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
        self.rows_within(session, from, count, Duration::from_secs(10))
    }

    pub fn rows_within(
        &self,
        session: &str,
        from: u64,
        count: u32,
        timeout: Duration,
    ) -> io::Result<haetty_core::TextRows> {
        let _g = self.request.lock().unwrap_or_else(|p| p.into_inner());
        self.send(&ClientMsg::Sync)?;
        self.send(&ClientMsg::GetRows { session: session.to_string(), from, count })?;
        self.wait_reply(timeout, |m| match m {
            _ if !self.nothing_late() => None,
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
        let _g = self.request.lock().unwrap_or_else(|p| p.into_inner());
        let req = self.next_number();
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
            DaemonMsg::Synced if self.nothing_late() => Some(()),
            _ => None,
        })
    }

    pub fn on_outgoing(&self, f: impl Fn(WireMessage) + Send + 'static) {
        *self.shared.outgoing.lock().unwrap_or_else(|p| p.into_inner()) = Some(Box::new(f));
    }

    pub fn on_sudo(&self, f: impl Fn(SudoEvent) + Send + 'static) {
        *self.shared.sudo.lock().unwrap_or_else(|p| p.into_inner()) = Some(Box::new(f));
    }

    pub fn sudo_port(&self) -> SudoPort {
        SudoPort(self.shared.clone())
    }

    pub fn sudo(
        &self,
        session: Option<&str>,
        host: Option<&str>,
        words: Vec<String>,
        cwd: Option<String>,
    ) -> io::Result<SudoOutcome> {
        let _g = self.request.lock().unwrap_or_else(|p| p.into_inner());
        let req = self.next_number();
        self.send(&ClientMsg::SudoRequest {
            req,
            session: session.map(str::to_owned),
            host: Secret(host.map(str::to_owned)),
            words: Secret(words),
            cwd: Secret(cwd),
        })?;
        loop {
            match self.replies.recv() {
                Ok(DaemonMsg::SudoResult { req: r, outcome }) if r == req => return Ok(outcome),
                Ok(DaemonMsg::Denied { what }) => {
                    return Err(io::Error::new(io::ErrorKind::PermissionDenied, format!("denied: {what}")))
                }
                Ok(_) => {}
                Err(_) => return Err(io::Error::new(io::ErrorKind::BrokenPipe, "lost the connection to the daemon")),
            }
        }
    }

    pub fn take_message(&self, session: &str, id: u64) -> io::Result<Result<u64, String>> {
        let _g = self.request.lock().unwrap_or_else(|p| p.into_inner());
        let req = self.next_number();
        self.send(&ClientMsg::TakeMessage { req, session: session.to_owned(), id })?;
        self.message_result(req)
    }

    pub fn cancel_message(&self, id: u64) -> io::Result<Result<u64, String>> {
        let _g = self.request.lock().unwrap_or_else(|p| p.into_inner());
        let req = self.next_number();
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
        let _g = self.request.lock().unwrap_or_else(|p| p.into_inner());
        let req = self.next_number();
        self.send(&ClientMsg::Create { req, spec })?;
        self.created(req, CREATE_LIMIT)
    }

    fn created(&self, req: u32, limit: Duration) -> io::Result<SessionId> {
        match self.wait_reply(limit, |m| creation(m, req)) {
            Ok(answer) => answer.map_err(io::Error::other),
            Err(e) => match self.gave_up(req) {
                Some(answer) => answer.map_err(io::Error::other),
                None => Err(e),
            },
        }
    }

    fn gave_up(&self, req: u32) -> Option<Result<SessionId, String>> {
        let mut gone = self.shared.given_up.lock().unwrap_or_else(|p| p.into_inner());
        while let Ok(m) = self.replies.try_recv() {
            if let Some(answer) = creation(m, req) {
                return Some(answer);
            }
        }
        if gone.len() >= GIVEN_UP_MAX {
            gone.remove(0);
        }
        gone.push(req);
        None
    }

    pub fn create_held(&self, spec: CreateSpec, by: &str) -> io::Result<SessionId> {
        let _g = self.request.lock().unwrap_or_else(|p| p.into_inner());
        let req = self.next_number();
        self.send(&ClientMsg::CreateHeld { req, spec, by: by.to_owned() })?;
        self.created(req, CREATE_LIMIT)
    }

    pub fn start_held(&self, session: &str, origin: crate::wire::Origin) -> io::Result<()> {
        let _g = self.request.lock().unwrap_or_else(|p| p.into_inner());
        self.send(&ClientMsg::StartHeld { session: session.to_owned(), origin })?;
        self.send(&ClientMsg::Sync)?;
        self.wait_reply(Duration::from_secs(10), |m| match m {
            DaemonMsg::Synced if self.nothing_late() => Some(()),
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
                marks: MessageMarks::default(),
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
        self.replies.recv_timeout(timeout).ok().inspect(|m| self.took(m))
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
            DaemonMsg::MessageMarks { session, marks } => {
                let mut ms = sh.mirrors.lock().unwrap_or_else(|p| p.into_inner());
                if let Some(m) = ms.get_mut(&session) {
                    m.marks = marks;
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
            DaemonMsg::SudoAsk(ask) => {
                let f = sh.sudo.lock().unwrap_or_else(|p| p.into_inner());
                match f.as_ref() {
                    Some(f) => f(SudoEvent::Ask(ask)),
                    None => {
                        let step = SudoStep::Pass { reason: NO_SUDO_FIT.to_string() };
                        let _ = sh.send(&ClientMsg::SudoAnswer { id: ask.id, step });
                    }
                }
            }
            DaemonMsg::SudoGone { id } => {
                let f = sh.sudo.lock().unwrap_or_else(|p| p.into_inner());
                if let Some(f) = f.as_ref() {
                    f(SudoEvent::Gone { id });
                }
            }
            DaemonMsg::SudoGrant { id } => {
                let f = sh.sudo.lock().unwrap_or_else(|p| p.into_inner());
                if let Some(f) = f.as_ref() {
                    f(SudoEvent::Grant { id });
                }
            }
            answer @ (DaemonMsg::Created { .. } | DaemonMsg::CreateFailed { .. }) => {
                sh.creation_answered(answer, &replies);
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

pub const NO_SUDO_FIT: &str = "the request cannot be confirmed in this window";
pub const SUDO_WORDS: &str = "the command cannot be shown as it would run";
pub const SUDO_HOST_NAME: &str = "the host of the request is not a name haetty sudo takes";
pub const SUDO_NOT_WINDOWS: &str = "haetty sudo starts from a window on Windows only, for now";
pub const SUDO_NO_SSH: &str = "this machine has no system ssh";
pub const SUDO_LINE_TAKEN: &str = "another sudo request is waiting in this window";
pub const SUDO_NO_HOST: &str = "sudo runs on Linux or a Mac; name a host with --host";
pub const SUDO_WINDOWS_HOST: &str = "sudo runs on Linux or a Mac, and that host is set as a Windows host";
pub const SUDO_OWN: [&str; 7] =
    [SUDO_WORDS, SUDO_HOST_NAME, SUDO_NOT_WINDOWS, SUDO_NO_SSH, SUDO_LINE_TAKEN, SUDO_NO_HOST, SUDO_WINDOWS_HOST];

#[derive(Debug)]
pub enum SudoEvent {
    Ask(Box<SudoAsk>),
    Gone { id: u64 },
    Grant { id: u64 },
}

#[derive(Clone)]
pub struct SudoPort(Arc<Shared>);

impl SudoPort {
    pub fn answer(&self, id: u64, step: SudoStep) -> io::Result<()> {
        self.0.send(&ClientMsg::SudoAnswer { id, step })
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
            given_up: Mutex::new(Vec::new()),
            outgoing: Mutex::new(None),
            sudo: Mutex::new(None),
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

    pub fn message_marks(&self) -> MessageMarks {
        let ms = self.shared.mirrors.lock().unwrap_or_else(|p| p.into_inner());
        ms.get(&self.id).map(|m| m.marks.clone()).unwrap_or_default()
    }

    pub fn seed_message_marks(&self, marks: MessageMarks) {
        if let Some(m) = self.shared.mirrors.lock().unwrap_or_else(|p| p.into_inner()).get_mut(&self.id) {
            m.marks = marks;
        }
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

#[cfg(all(test, windows))]
mod daemon_and_the_starters_job {
    use std::ffi::c_void;
    use std::io::Write as _;
    use std::os::windows::io::AsRawHandle;
    use std::path::{Path, PathBuf};
    use std::process::{Child, Command, Stdio};
    use std::time::Duration;
    use windows_sys::Win32::Foundation::{CloseHandle, WAIT_OBJECT_0};
    use windows_sys::Win32::System::Threading::{
        OpenProcess, QueryFullProcessImageNameW, TerminateProcess, WaitForSingleObject,
        PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_SYNCHRONIZE, PROCESS_TERMINATE,
    };

    type Handle = *mut c_void;

    const STAND_IN: &str = "HAETTY_TEST_DAEMON_FROM_A_JOB";
    const STAYS_MS: &str = "180000";
    const EXTENDED_LIMITS: i32 = 9;
    const BREAKAWAY_OK: u32 = 0x0800;
    const KILL_ON_JOB_CLOSE: u32 = 0x2000;

    #[repr(C)]
    #[derive(Default)]
    struct Limits {
        times: [i64; 2],
        flags: u32,
        working_set: [usize; 2],
        active_processes: u32,
        affinity: usize,
        classes: [u32; 2],
        io_counters: [u64; 6],
        memory: [usize; 4],
    }

    #[link(name = "kernel32")]
    extern "system" {
        fn CreateJobObjectW(security: *const c_void, name: *const u16) -> Handle;
        fn SetInformationJobObject(job: Handle, class: i32, info: *const c_void, len: u32) -> i32;
        fn AssignProcessToJobObject(job: Handle, process: Handle) -> i32;
        fn IsProcessInJob(process: Handle, job: Handle, inside: *mut i32) -> i32;
    }

    struct Job(Handle);

    impl Job {
        fn with(flags: u32) -> Job {
            let limits = Limits { flags, ..Default::default() };
            let len = std::mem::size_of::<Limits>() as u32;
            // SAFETY: `limits` has the layout and length Windows expects for this class and outlives the call.
            unsafe {
                let job = Job(CreateJobObjectW(std::ptr::null(), std::ptr::null()));
                assert!(!job.0.is_null(), "CreateJobObjectW: {}", std::io::Error::last_os_error());
                let set = SetInformationJobObject(job.0, EXTENDED_LIMITS, (&raw const limits).cast(), len);
                assert_ne!(set, 0, "SetInformationJobObject: {}", std::io::Error::last_os_error());
                job
            }
        }

        fn take(&self, program: &Child) {
            // SAFETY: both handles are open, held by `self` and `program`.
            let taken = unsafe { AssignProcessToJobObject(self.0, program.as_raw_handle()) };
            assert_ne!(taken, 0, "AssignProcessToJobObject: {}", std::io::Error::last_os_error());
        }

        fn holds(&self, process: &StandIn) -> bool {
            let mut inside = 0;
            // SAFETY: both handles are open and `inside` outlives the call.
            let asked = unsafe { IsProcessInJob(process.0 .0, self.0, &mut inside) };
            assert_ne!(asked, 0, "IsProcessInJob: {}", std::io::Error::last_os_error());
            inside != 0
        }
    }

    impl Drop for Job {
        fn drop(&mut self) {
            // SAFETY: the handle is this value's own and is closed once.
            unsafe { CloseHandle(self.0) };
        }
    }

    struct Opened(Handle);

    impl Opened {
        fn of(pid: u32) -> Opened {
            let rights = PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_SYNCHRONIZE | PROCESS_TERMINATE;
            // SAFETY: a plain Win32 call; the handle it returns is checked below.
            let process = unsafe { OpenProcess(rights, 0, pid) };
            assert!(!process.is_null(), "OpenProcess {pid}: {}", std::io::Error::last_os_error());
            Opened(process)
        }

        fn program(&self) -> PathBuf {
            let mut name = vec![0u16; 32768];
            let mut len = name.len() as u32;
            // SAFETY: the handle is open; `name` and its length `len` outlive the call.
            let asked = unsafe { QueryFullProcessImageNameW(self.0, 0, name.as_mut_ptr(), &mut len) };
            assert_ne!(asked, 0, "QueryFullProcessImageNameW: {}", std::io::Error::last_os_error());
            PathBuf::from(String::from_utf16_lossy(&name[..len as usize]))
        }
    }

    impl Drop for Opened {
        fn drop(&mut self) {
            // SAFETY: the handle is this value's own and is closed once.
            unsafe { CloseHandle(self.0) };
        }
    }

    struct StandIn(Opened);

    impl StandIn {
        fn found(exe: &Path, pid: u32) -> StandIn {
            let process = Opened::of(pid);
            let (program, ours) = (std::fs::canonicalize(process.program()).ok(), std::fs::canonicalize(exe).unwrap());
            assert_eq!(program, Some(ours), "process {pid} is the stand-in, not another program");
            StandIn(process)
        }

        fn ended_within(&self, limit: Duration) -> bool {
            // SAFETY: the handle is open.
            unsafe { WaitForSingleObject(self.0 .0, limit.as_millis() as u32) == WAIT_OBJECT_0 }
        }
    }

    impl Drop for StandIn {
        fn drop(&mut self) {
            // SAFETY: the handle is open; it was checked to be the stand-in's before this value was made.
            unsafe { TerminateProcess(self.0 .0, 9) };
        }
    }

    struct Starter(Child);

    impl Starter {
        fn goes_on(&mut self) {
            self.0.stdin.as_mut().unwrap().write_all(b"\n").unwrap();
        }
    }

    impl Drop for Starter {
        fn drop(&mut self) {
            let _ = self.0.kill();
            let _ = self.0.wait();
        }
    }

    #[test]
    fn starts_the_stand_in_when_told() {
        let Some(exe) = std::env::var_os(STAND_IN) else { return };
        let mut line = String::new();
        std::io::stdin().read_line(&mut line).unwrap();
        super::start_daemon(super::daemon_command(Path::new(&exe))).unwrap();
        std::io::stdin().read_line(&mut line).unwrap();
    }

    struct Seen {
        in_the_job: bool,
        ended_with_it: bool,
    }

    fn a_daemon_started_from_a_job_that_closes(folder: &Path, flags: u32, wait: Duration) -> Seen {
        let exe = folder.join("haetty.exe");
        haetty_testkit::fake::recording(&exe);
        let job = Job::with(flags);
        let starter = Command::new(std::env::current_exe().unwrap())
            .args(["--exact", "client::daemon_and_the_starters_job::starts_the_stand_in_when_told"])
            .env(STAND_IN, &exe)
            .env(haetty_testkit::fake::STAY_MS, STAYS_MS)
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .unwrap();
        let mut starter = Starter(starter);
        job.take(&starter.0);
        starter.goes_on();
        let daemon = haetty_testkit::wait_for("the stand-in for a daemon", Duration::from_secs(60), || {
            let started = haetty_testkit::platform::started_by(starter.0.id());
            started.iter().find(|(_, name)| name == "haetty.exe").map(|(pid, _)| StandIn::found(&exe, *pid))
        });
        let in_the_job = job.holds(&daemon);
        starter.goes_on();
        haetty_testkit::wait_until("the end of its starter", Duration::from_secs(60), || {
            starter.0.try_wait().unwrap().is_some_and(|code| code.success())
        });
        assert!(!daemon.ended_within(Duration::from_millis(500)), "it runs on when only its starter has ended");
        drop(job);
        Seen { in_the_job, ended_with_it: daemon.ended_within(wait) }
    }

    #[test]
    fn a_daemon_leaves_a_job_that_allows_it_and_outlives_that_job() {
        let dir = haetty_testkit::run_dir("daemon-leaves-job");
        let allowed = KILL_ON_JOB_CLOSE | BREAKAWAY_OK;
        let seen = a_daemon_started_from_a_job_that_closes(&dir.join("allowed"), allowed, Duration::from_secs(3));
        assert!(!seen.in_the_job, "a job that allows leaving, as an ssh login's: the daemon is not in it");
        assert!(!seen.ended_with_it, "and it lives on when that job is closed");

        let refused =
            a_daemon_started_from_a_job_that_closes(&dir.join("refused"), KILL_ON_JOB_CLOSE, Duration::from_secs(30));
        assert!(refused.in_the_job, "a job that refuses leaving: the daemon is started inside it");
        assert!(refused.ended_with_it, "and ends when that job is closed");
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

fn remote_refusal(reason: &str) -> String {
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
mod late_answers {
    use super::*;

    fn host(serve: impl FnOnce(std::net::TcpStream) + Send + 'static) -> Client {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let to = listener.local_addr().unwrap();
        std::thread::spawn(move || {
            let (mut s, _) = listener.accept().unwrap();
            let _: ClientMsg = read_msg(&mut s).unwrap();
            write_msg(&mut s, &DaemonMsg::Welcome { version: VERSION, daemon_pid: 1 }).unwrap();
            serve(s);
        });
        let s = std::net::TcpStream::connect(to).unwrap();
        Client::over(Stream::pipes(s.try_clone().unwrap(), s), Role::Control, "t").unwrap()
    }

    #[test]
    fn other_messages_without_an_end_do_not_keep_a_question_past_its_time() {
        let c = host(|mut s| while write_msg(&mut s, &DaemonMsg::Sessions(vec![])).is_ok() {});
        let asked = Instant::now();
        let r = c.wait_reply(Duration::from_millis(200), |_| {
            assert!(asked.elapsed() < Duration::from_secs(5), "still asking after 5 s");
            std::thread::sleep(Duration::from_millis(1));
            None::<()>
        });
        assert_eq!(r.unwrap_err().kind(), io::ErrorKind::TimedOut);
        c.disconnect();
    }

    #[test]
    fn a_question_that_only_sends_does_not_wait_for_one_that_waits() {
        let (heard, asked) = std::sync::mpsc::channel();
        let c = host(move |mut s| {
            while let Ok(m) = read_msg::<ClientMsg>(&mut s) {
                let _ = heard.send(m);
            }
        });
        std::thread::scope(|on| {
            let waiting = on.spawn(|| c.list_sessions());
            let first = asked.recv_timeout(Duration::from_secs(10)).unwrap();
            assert!(matches!(first, ClientMsg::ListSessions), "the other thread waits now");
            let start = Instant::now();
            let a = c.query(crate::query::Query::ListTasks).unwrap();
            let b = c.query(crate::query::Query::ListTasks).unwrap();
            let took = start.elapsed();
            assert!(took < Duration::from_secs(2), "the question waited {took:?} for another one's answer");
            assert_ne!(a, b);
            for want in [a, b] {
                let got = asked.recv_timeout(Duration::from_secs(10)).unwrap();
                assert!(matches!(got, ClientMsg::Query { req, .. } if req == want), "whole and in order");
            }
            assert!(waiting.join().unwrap().is_err(), "the silent host never answered");
        });
    }

    #[test]
    fn questions_from_many_threads_arrive_whole_and_each_with_its_own_number() {
        let (heard, asked) = std::sync::mpsc::channel();
        let c = host(move |mut s| {
            while let Ok(ClientMsg::Query { req, .. }) = read_msg::<ClientMsg>(&mut s) {
                let _ = heard.send(req);
            }
        });
        std::thread::scope(|on| {
            for _ in 0..4 {
                on.spawn(|| {
                    for _ in 0..200 {
                        c.query(crate::query::Query::ListTasks).unwrap();
                    }
                });
            }
        });
        let mut got: Vec<u32> = (0..800).map(|_| asked.recv_timeout(Duration::from_secs(10)).unwrap()).collect();
        got.sort_unstable();
        assert_eq!(got, (1..=800).collect::<Vec<u32>>());
    }

    fn waits_for_its_own_answer_after_a_late_one(call: impl FnOnce(&Client) -> bool) {
        let c = host(|mut s| {
            let mut n = 0;
            while let Ok(m) = read_msg::<ClientMsg>(&mut s) {
                if matches!(m, ClientMsg::Sync) {
                    std::thread::sleep(Duration::from_millis(if n < 2 { 600 } else { 0 }));
                    n += 1;
                    if write_msg(&mut s, &DaemonMsg::Synced).is_err() {
                        break;
                    }
                }
            }
        });
        assert!(!c.sync(Duration::from_millis(100)), "the first one gives up");
        std::thread::sleep(Duration::from_millis(700));
        let asked = Instant::now();
        assert!(call(&c), "it gets its own answer");
        assert!(asked.elapsed() > Duration::from_millis(300), "the first one's answer was taken for this one's");
        assert!(c.sync(Duration::from_secs(10)), "nothing is left over");
    }

    #[test]
    fn a_sync_does_not_take_the_late_answer_of_an_earlier_one() {
        waits_for_its_own_answer_after_a_late_one(|c| c.sync(Duration::from_secs(10)));
    }

    #[test]
    fn a_confirmed_message_does_not_take_the_late_answer_of_an_earlier_sync() {
        waits_for_its_own_answer_after_a_late_one(|c| c.relay_result(1, Ok(1)).is_ok());
    }

    #[test]
    fn starting_a_held_tab_does_not_take_the_late_answer_of_an_earlier_sync() {
        waits_for_its_own_answer_after_a_late_one(|c| c.start_held("s1", crate::wire::Origin::Human).is_ok());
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
    fn a_shared_tcp_link_keeps_no_read_limit_after_the_welcome() {
        let limit = Duration::from_secs(1);
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let sock = Arc::new(std::net::TcpStream::connect(l.local_addr().unwrap()).unwrap());
        sock.set_read_timeout(Some(limit)).unwrap();
        let daemon = std::thread::spawn(move || {
            let (mut s, _) = l.accept().unwrap();
            let _: ClientMsg = read_msg(&mut s).unwrap();
            write_msg(&mut s, &DaemonMsg::Welcome { version: VERSION, daemon_pid: 1 }).unwrap();
            let asked: ClientMsg = read_msg(&mut s).unwrap();
            assert!(matches!(asked, ClientMsg::ListSessions));
            std::thread::sleep(limit * 2);
            let _ = write_msg(&mut s, &DaemonMsg::Sessions(vec![]));
            let _ = s.read(&mut [0u8; 64]);
        });
        let client = Client::over(Stream::tcp_shared(sock.clone()), Role::Control, "t").unwrap();
        assert_eq!(sock.read_timeout().unwrap(), None);
        assert_eq!(client.list_sessions().map(|l| l.len()).map_err(|e| e.to_string()), Ok(0));
        drop(client);
        daemon.join().unwrap();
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
mod late_created {
    use super::*;
    use crate::transport::Listener;
    use std::sync::mpsc::{channel, Receiver as Seen, Sender as Tell};

    const SOON: Duration = Duration::from_secs(30);
    const SHORT: Duration = Duration::from_millis(300);

    fn endpoint(name: &str) -> Endpoint {
        #[cfg(windows)]
        return Endpoint(format!(r"\\.\pipe\haetty-test-late-{name}-{}", std::process::id()).into());
        #[cfg(unix)]
        return Endpoint(
            std::env::var_os("HAETTY_TEST_TMP")
                .map(std::path::PathBuf::from)
                .unwrap_or_else(std::env::temp_dir)
                .join(format!("lc-{name}-{}", std::process::id()))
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

    fn spec() -> CreateSpec {
        CreateSpec {
            program: "p".into(),
            args: Vec::new(),
            cwd: None,
            env: Vec::new(),
            size: Grid { cols: 80, rows: 24, cell_width: 8, cell_height: 16 },
            scrollback_limit: 0,
            default_fg: [0; 3],
            default_bg: [0; 3],
            palette: Vec::new(),
            cursor_color: None,
            claude_integration: false,
            shell_integration: false,
            ide_integration: false,
            engine: String::new(),
            program_status: false,
        }
    }

    fn daemon(name: &str) -> (Endpoint, Client, Tell<DaemonMsg>, Seen<ClientMsg>) {
        let ep = endpoint(name);
        let listener = Listener::bind(&ep).unwrap();
        let (say, said) = channel::<DaemonMsg>();
        let (saw, seen) = channel::<ClientMsg>();
        std::thread::spawn(move || {
            let mut s = listener.accept().unwrap();
            let _: ClientMsg = read_msg(&mut s).unwrap();
            write_msg(&mut s, &DaemonMsg::Welcome { version: VERSION, daemon_pid: 1 }).unwrap();
            let mut w = s.try_clone().unwrap();
            std::thread::spawn(move || {
                while let Ok(m) = said.recv() {
                    if write_msg(&mut w, &m).is_err() {
                        break;
                    }
                }
            });
            while let Ok(m) = read_msg::<ClientMsg>(&mut s) {
                if saw.send(m).is_err() {
                    break;
                }
            }
        });
        let client = Client::connect_with(&ep, Role::Control, "t", Duration::from_secs(5)).unwrap();
        (ep, client, say, seen)
    }

    fn asked(seen: &Seen<ClientMsg>) -> u32 {
        match seen.recv_timeout(SOON) {
            Ok(ClientMsg::Create { req, .. } | ClientMsg::CreateHeld { req, .. }) => req,
            other => panic!("{other:?}"),
        }
    }

    fn request(client: &Client) -> u32 {
        client.next_number()
    }

    #[test]
    fn a_session_the_daemon_makes_after_the_wait_ended_is_closed_and_not_handed_on() {
        let (ep, client, say, seen) = daemon("late");
        let req = request(&client);
        client.send(&ClientMsg::Create { req, spec: spec() }).unwrap();
        assert_eq!(asked(&seen), req);
        let gave = client.created(req, SHORT);
        say.send(DaemonMsg::Created { req, session: "late-1".into() }).unwrap();
        let after = seen.recv_timeout(SOON);
        let handed = client.next_reply(SHORT);
        client.set_receive("mark", true).unwrap();
        let then = seen.recv_timeout(SOON);
        say.send(DaemonMsg::Created { req, session: "again".into() }).unwrap();
        let second = client.next_reply(SOON);
        tidy(&ep);
        assert_eq!(gave.map_err(|e| e.kind()), Err(io::ErrorKind::TimedOut));
        assert_eq!(after, Ok(ClientMsg::Close { session: "late-1".into() }));
        assert!(handed.is_none(), "{handed:?}");
        assert!(matches!(then, Ok(ClientMsg::SetReceive { .. })), "{then:?}");
        assert_eq!(second, Some(DaemonMsg::Created { req, session: "again".into() }), "a number is closed for once");
    }

    #[test]
    fn a_session_made_in_time_is_returned_and_stays() {
        let (ep, client, say, seen) = daemon("in-time");
        let answer = std::thread::spawn(move || {
            let req = asked(&seen);
            say.send(DaemonMsg::Created { req, session: "s1".into() }).unwrap();
            let next = seen.recv_timeout(SOON);
            (say, next)
        });
        let made = client.create(spec());
        client.set_receive("mark", true).unwrap();
        let (_say, next) = answer.join().unwrap();
        tidy(&ep);
        assert_eq!(made.map_err(|e| e.to_string()), Ok("s1".to_string()));
        assert!(matches!(next, Ok(ClientMsg::SetReceive { .. })), "{next:?}");
    }

    #[test]
    fn a_creation_that_failed_late_closes_nothing_and_is_forgotten() {
        let (ep, client, say, seen) = daemon("failed");
        let req = request(&client);
        assert!(client.gave_up(req).is_none());
        say.send(DaemonMsg::CreateFailed { req, error: "no".into() }).unwrap();
        client.set_receive("mark", true).unwrap();
        let next = seen.recv_timeout(SOON);
        let handed = client.next_reply(SHORT);
        let left = client.shared.given_up.lock().unwrap().clone();
        tidy(&ep);
        assert!(matches!(next, Ok(ClientMsg::SetReceive { .. })), "{next:?}");
        assert!(handed.is_none(), "{handed:?}");
        assert!(left.is_empty(), "{left:?}");
    }

    #[test]
    fn an_answer_that_came_between_the_end_of_the_wait_and_the_note_is_the_answer() {
        let (ep, client, say, seen) = daemon("between");
        let req = request(&client);
        say.send(DaemonMsg::Synced).unwrap();
        say.send(DaemonMsg::Created { req, session: "just".into() }).unwrap();
        let end = Instant::now() + SOON;
        while client.replies.len() < 2 && Instant::now() < end {
            std::thread::sleep(Duration::from_millis(10));
        }
        let got = client.gave_up(req);
        let left = client.shared.given_up.lock().unwrap().clone();
        client.set_receive("mark", true).unwrap();
        let next = seen.recv_timeout(SOON);
        tidy(&ep);
        assert_eq!(got, Some(Ok("just".to_string())));
        assert!(left.is_empty(), "{left:?}");
        assert!(matches!(next, Ok(ClientMsg::SetReceive { .. })), "{next:?}");
    }

    #[test]
    fn only_the_newest_numbers_are_remembered() {
        let (ep, client, say, seen) = daemon("many");
        let first = request(&client);
        assert!(client.gave_up(first).is_none());
        let mut last = first;
        for _ in 0..GIVEN_UP_MAX {
            last = request(&client);
            assert!(client.gave_up(last).is_none());
        }
        let held = client.shared.given_up.lock().unwrap().len();
        say.send(DaemonMsg::Created { req: first, session: "oldest".into() }).unwrap();
        let handed = client.next_reply(SOON);
        say.send(DaemonMsg::Created { req: last, session: "newest".into() }).unwrap();
        let closed = seen.recv_timeout(SOON);
        tidy(&ep);
        assert_eq!(held, GIVEN_UP_MAX);
        assert_eq!(handed, Some(DaemonMsg::Created { req: first, session: "oldest".into() }));
        assert_eq!(closed, Ok(ClientMsg::Close { session: "newest".into() }));
    }

    #[test]
    fn both_ways_to_make_a_session_wait_through_the_same_function() {
        let whole = include_str!("client.rs");
        let code = &whole[..whole.find("#[cfg(test)]").unwrap()];
        assert_eq!(code.matches("self.created(req, CREATE_LIMIT)").count(), 2);
        assert_eq!(code.matches("DaemonMsg::Created { req: r, session } if r == req").count(), 1);
        assert_eq!(code.matches("self.wait_reply(limit, |m| creation(m, req))").count(), 1);
        assert_eq!(CREATE_LIMIT, Duration::from_secs(10));
    }
}
