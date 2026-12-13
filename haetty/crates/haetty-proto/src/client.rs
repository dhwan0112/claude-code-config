//! A daemon client. [`RemoteSession`] has the shape of
//! `haetty_core::Session` — a handle with the same methods plus a
//! `Receiver<SessionEvent>` — so a frontend does not care whether the
//! session runs in-process or in the daemon (DESIGN.md §3.1, §3.6).
//!
//! Frames arrive on a reader thread and are applied to a mirror of the
//! screen; the first frame after the last `snapshot()` becomes a `Wakeup`.
//! `snapshot()` returns the mirror and asks the daemon for the next frame
//! (`NextFrame`), which is the backpressure.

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
    /// Through a bridge: what the remote side said, or why the connection ended before it answered.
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
    /// Claude Code state from the daemon (DESIGN.md §3.13).
    claude: Option<Arc<ClaudeInfo>>,
    /// The editor proposal waiting for the person (DESIGN.md §13.9).
    ide: Option<Arc<IdeProposal>>,
    /// A Wakeup was sent and `snapshot()` has not been called since.
    woken: bool,
    tx: Sender<SessionEvent>,
}

struct Shared {
    mirrors: Mutex<HashMap<SessionId, Mirror>>,
    writer: Mutex<Stream>,
    /// The daemon's connection broke (the daemon ended or crashed).
    lost: std::sync::atomic::AtomicBool,
    /// When the daemon last sent anything.
    heard: Mutex<Instant>,
    /// Where `Answer`s go once [`Client::on_answer`] set it; before that they wait among the replies.
    answers: Mutex<Option<AnswerFn>>,
    /// The `req`s [`Client::ask`] waits for: their answers go to it, not to `answers`.
    awaited: Mutex<Vec<u32>>,
}

type AnswerFn = Box<dyn Fn(u32, crate::query::Answer) + Send>;

impl Shared {
    fn send(&self, msg: &ClientMsg) -> io::Result<()> {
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
    /// Whether the connection to the daemon broke (set before the sessions'
    /// `Exited` events are sent).
    pub fn is_lost(&self) -> bool {
        self.shared.lost.load(std::sync::atomic::Ordering::SeqCst)
    }

    /// Connects and says hello. `NotRunning` when nobody listens.
    pub fn connect(ep: &Endpoint, role: Role, name: &str) -> Result<Client, ConnectError> {
        Client::connect_with(ep, role, name, Duration::from_secs(2))
    }

    /// [`Client::connect`] with a dial timeout (hooks use a short one).
    pub fn connect_with(ep: &Endpoint, role: Role, name: &str, timeout: Duration) -> Result<Client, ConnectError> {
        let stream = match dial(ep, timeout) {
            Dial::Connected(s) => s,
            Dial::NotRunning => return Err(ConnectError::NotRunning),
            Dial::Failed(e) => return Err(ConnectError::Io(e)),
        };
        Client::over(stream, role, name)
    }

    /// Says hello over a connection made elsewhere (a bridge's pipes).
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
        let reader = stream.try_clone()?;
        let shared = Arc::new(Shared {
            mirrors: Mutex::new(HashMap::new()),
            writer: Mutex::new(stream),
            lost: std::sync::atomic::AtomicBool::new(false),
            heard: Mutex::new(Instant::now()),
            answers: Mutex::new(None),
            awaited: Mutex::new(Vec::new()),
        });
        let (rtx, rrx) = unbounded();
        let sh = shared.clone();
        std::thread::Builder::new().name("haetty-client-reader".into()).spawn(move || reader_loop(reader, sh, rtx))?;
        Ok(Client { shared, replies: rrx, request: Mutex::new(0), daemon_pid, role })
    }

    /// When the daemon last sent anything (a frame, an event, a reply).
    pub fn heard(&self) -> Instant {
        *self.shared.heard.lock().unwrap_or_else(|p| p.into_inner())
    }

    /// Asks for the session list without waiting for it: its answer only shows the link is alive (design/14 §14.8,
    /// decision 4); the answers nobody waited for are dropped first.
    pub fn ping(&self) {
        while self.replies.try_recv().is_ok() {}
        let _ = self.send(&ClientMsg::ListSessions);
    }

    /// Speaks to a remote daemon through `cmd`'s standard input and output (`ssh … HOST haetty bridge`, design/14
    /// §14.4); see [`Spawned`]. The child is ended by its PID when the client goes.
    pub fn connect_command(cmd: std::process::Command, role: Role, name: &str) -> Result<Client, ConnectError> {
        let sp = Spawned::start(cmd)?;
        let stream = sp.stream.try_clone()?;
        Client::over(stream, role, name).map_err(|e| sp.why(e))
    }

    /// Connects, starting a detached daemon (`<exe> daemon`) when none runs.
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

    /// Waits for the reply `pick` accepts; other replies are dropped.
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

    /// Every `Answer` from now on goes to `f` (called on the reader thread), with the `req` [`Client::query`] gave.
    pub fn on_answer(&self, f: impl Fn(u32, crate::query::Answer) + Send + 'static) {
        *self.shared.answers.lock().unwrap_or_else(|p| p.into_inner()) = Some(Box::new(f));
    }

    /// Asks a read-only question (stage R3) without waiting: its `req`; the answer comes to [`Client::on_answer`].
    pub fn query(&self, query: crate::query::Query) -> io::Result<u32> {
        let mut g = self.request.lock().unwrap_or_else(|p| p.into_inner());
        *g = g.wrapping_add(1);
        let req = *g;
        self.send(&ClientMsg::Query { req, query })?;
        Ok(req)
    }

    /// Asks a read-only question and waits for its answer (before [`Client::on_answer`]; tests and the command line).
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

    /// Ends a process of a session (stage TM): the signal the daemon sent, or why it sent none (a role or an origin it refuses is `PermissionDenied`).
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

    /// Waits until the daemon has handled everything sent before.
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

    /// The session's last edit, before and after (the diff view).
    pub fn get_edit(&self, id: &str) -> io::Result<Option<Box<EditView>>> {
        self.get_edit_by(id, None)
    }

    /// One edit of a session by its tool call id (stage PL), or the last when `edit` is `None`.
    pub fn get_edit_by(&self, id: &str, edit: Option<&str>) -> io::Result<Option<Box<EditView>>> {
        let _g = self.request.lock().unwrap_or_else(|p| p.into_inner());
        self.send(&ClientMsg::GetEdit { session: id.to_owned(), id: edit.map(str::to_string) })?;
        self.wait_reply(Duration::from_secs(5), |m| match m {
            DaemonMsg::Edit { session, edit } if session == id => Some(edit),
            _ => None,
        })
    }

    /// A handle that can send friction reports from anywhere (a panic hook):
    /// it never blocks on a busy connection.
    pub fn reporter(&self) -> Reporter {
        Reporter(self.shared.clone())
    }

    /// Allows or stops observe-only readers for a session (Control only;
    /// DESIGN.md §6.1).
    pub fn set_observable(&self, id: &str, on: bool) -> io::Result<()> {
        self.send(&ClientMsg::SetObservable { session: id.to_owned(), on })
    }

    pub fn clear_attention(&self, id: &str) -> io::Result<()> {
        self.send(&ClientMsg::ClearAttention { session: id.to_owned() })
    }

    /// The daemon's own resource counts, now and the largest since it started (protocol 12).
    pub fn health(&self) -> io::Result<DaemonHealth> {
        let _g = self.request.lock().unwrap_or_else(|p| p.into_inner());
        self.send(&ClientMsg::GetHealth)?;
        self.wait_reply(Duration::from_secs(5), |m| match m {
            DaemonMsg::Health(h) => Some(h),
            _ => None,
        })
    }

    /// A session's Claude Code state with its agent table (stage PH; an observe-only client: observable sessions).
    pub fn claude_state(&self, session: &str) -> io::Result<ClaudeInfo> {
        let _g = self.request.lock().unwrap_or_else(|p| p.into_inner());
        self.send(&ClientMsg::GetClaude { session: session.to_string() })?;
        self.wait_reply(Duration::from_secs(5), |m| match m {
            DaemonMsg::ClaudeState { session: s, info } if s == session => Some(*info),
            _ => None,
        })
    }

    /// A session's recent event-log lines, oldest first (stage PH, the sidebar's Log section).
    pub fn session_log(&self, session: &str) -> io::Result<Vec<LogEvent>> {
        let _g = self.request.lock().unwrap_or_else(|p| p.into_inner());
        self.send(&ClientMsg::GetSessionLog { session: session.to_string() })?;
        self.wait_reply(Duration::from_secs(5), |m| match m {
            DaemonMsg::SessionLog { session: s, events } if s == session => Some(events),
            _ => None,
        })
    }

    /// The session's recent edits as Claude Code shows them and the generation they belong to (version 20).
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

    /// Up to `count` rows' text from the session row `from` on, the scrollback included (version 19).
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

    /// Queues a message (stage PT): its id, or why the daemon did not take it.
    pub fn send_message(
        &self,
        from: Option<&str>,
        from_name: &str,
        to: Option<&str>,
        ask: bool,
        text: &str,
    ) -> io::Result<Result<u64, String>> {
        let mut g = self.request.lock().unwrap_or_else(|p| p.into_inner());
        *g += 1;
        let req = *g;
        self.send(&ClientMsg::SendMessage {
            req,
            from: from.map(str::to_owned),
            from_name: from_name.to_owned(),
            to: to.map(str::to_owned),
            ask,
            text: crate::wire::Secret(text.to_owned()),
        })?;
        self.message_result(req)
    }

    /// Withdraws a message that was not delivered yet.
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

    /// Messages to or from `session` (all with `None`), oldest first.
    pub fn messages(&self, session: Option<&str>) -> io::Result<Vec<crate::wire::WireMessage>> {
        let _g = self.request.lock().unwrap_or_else(|p| p.into_inner());
        let want = session.map(str::to_owned);
        self.send(&ClientMsg::GetMessages { session: want.clone() })?;
        self.wait_reply(Duration::from_secs(5), |m| match m {
            DaemonMsg::Messages { session: s, messages } if s == want => Some(messages),
            _ => None,
        })
    }

    /// "Stop messages to this tab" (`false`) or receive again (`true`).
    pub fn set_receive(&self, session: &str, on: bool) -> io::Result<()> {
        self.send(&ClientMsg::SetReceive { session: session.to_owned(), on })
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

    /// Subscribes to a session: a full frame follows, then changes.
    pub fn attach(&self, id: &str, pid: Option<u32>) -> io::Result<RemoteSession> {
        let (tx, rx) = unbounded();
        self.shared
            .mirrors
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .insert(id.to_owned(), Mirror { snap: Snapshot::default(), claude: None, ide: None, woken: false, tx });
        self.send(&ClientMsg::Attach { session: id.to_owned() })?;
        Ok(RemoteSession {
            id: id.to_owned(),
            handle: RemoteHandle { id: id.to_owned(), shared: self.shared.clone(), pid },
            events: rx,
        })
    }

    /// Stops receiving frames and events for a session.
    pub fn detach(&self, id: &str) -> io::Result<()> {
        self.shared.mirrors.lock().unwrap_or_else(|p| p.into_inner()).remove(id);
        self.send(&ClientMsg::Detach { session: id.to_owned() })
    }

    /// Drops the connection at once, as if the process had died.
    pub fn disconnect(&self) {
        self.shared.writer.lock().unwrap_or_else(|p| p.into_inner()).shutdown();
    }

    /// The next reply that is not a frame or a session event (tests, CLI).
    pub fn next_reply(&self, timeout: Duration) -> Option<DaemonMsg> {
        self.replies.recv_timeout(timeout).ok()
    }

    pub fn close(&self, id: &str) -> io::Result<()> {
        self.send(&ClientMsg::Close { session: id.to_owned() })
    }
}

/// Dropping the client closes the connection (the reader thread holds a
/// clone of the stream, so it would otherwise stay open).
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
                    // A proxied Claude Code ended: the tab is a shell tab again (stage PH, H1).
                    m.claude = (!info.ended).then(|| Arc::from(info));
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

/// See [`Client::reporter`].
#[derive(Clone)]
pub struct Reporter(Arc<Shared>);

impl Reporter {
    /// Sends a friction report unless the connection is in use right now.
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

/// A session in the daemon, shaped like `haetty_core::Session`.
pub struct RemoteSession {
    pub id: SessionId,
    pub handle: RemoteHandle,
    pub events: Receiver<SessionEvent>,
}

impl RemoteSession {
    /// A session that cannot be reached now (a remote tab before its connection): no frame or event comes, and
    /// input goes nowhere, never kept for later.
    pub fn unreachable(id: &str) -> RemoteSession {
        let shared = Arc::new(Shared {
            mirrors: Mutex::new(HashMap::new()),
            writer: Mutex::new(Stream::pipes(io::empty(), io::sink())),
            lost: std::sync::atomic::AtomicBool::new(true),
            heard: Mutex::new(Instant::now()),
            answers: Mutex::new(None),
            awaited: Mutex::new(Vec::new()),
        });
        let (_, events) = unbounded();
        RemoteSession { id: id.to_owned(), handle: RemoteHandle { id: id.to_owned(), shared, pid: None }, events }
    }
}

/// Same methods as `haetty_core::SessionHandle`, except that every input
/// method takes its [`Origin`] (DESIGN.md §3.7): `Human` only for what a
/// person typed or clicked (OS input events), `Program` for input haetty or a
/// script made up (palette actions, restored tabs, automation). There is no
/// default: the caller has to say which.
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
        self.send(ClientMsg::Write { session: self.id.clone(), origin, bytes: Secret(bytes.into()) });
    }
    pub fn key(&self, origin: Origin, k: KeyInput) {
        self.send(ClientMsg::Key { session: self.id.clone(), origin, key: WireKey::from(&k) });
    }
    pub fn mouse(&self, origin: Origin, m: MouseInput) {
        self.send(ClientMsg::Mouse { session: self.id.clone(), origin, mouse: WireMouse::from(&m) });
    }
    pub fn wheel(&self, origin: Origin, lines: i32, col: u16, row: u16, mods: Mods) {
        self.send(ClientMsg::Wheel { session: self.id.clone(), origin, lines, col, row, mods: mods.bits() });
    }
    pub fn paste(&self, origin: Origin, text: impl Into<String>) {
        self.send(ClientMsg::Paste { session: self.id.clone(), origin, text: Secret(text.into()) });
    }
    pub fn focus(&self, focused: bool) {
        self.send(ClientMsg::Focus { session: self.id.clone(), focused });
    }
    pub fn resize(&self, size: GridSize) {
        self.send(ClientMsg::Resize { session: self.id.clone(), size: size.into() });
    }
    pub fn scroll(&self, to: ScrollTo) {
        self.send(ClientMsg::Scroll { session: self.id.clone(), to: to.into() });
    }
    pub fn set_color_scheme(&self, s: ColorSchemePref) {
        let scheme = match s {
            ColorSchemePref::Dark => 0,
            ColorSchemePref::Light => 1,
            ColorSchemePref::Unknown => 2,
        };
        self.send(ClientMsg::SetColorScheme { session: self.id.clone(), scheme });
    }
    /// New theme colours for this running session (Control clients only).
    pub fn set_colors(&self, c: haetty_core::TermColors) {
        self.send(ClientMsg::SetTheme { session: self.id.clone(), colors: c.into() });
    }
    /// The Claude Code state of the session, if it runs Claude Code with
    /// the integration (a change comes as a `Wakeup`, like a frame).
    pub fn claude(&self) -> Option<Arc<ClaudeInfo>> {
        self.shared.mirrors.lock().unwrap_or_else(|p| p.into_inner()).get(&self.id)?.claude.clone()
    }

    /// The editor proposal waiting for the person's answer (a change comes as a `Wakeup`).
    pub fn ide(&self) -> Option<Arc<IdeProposal>> {
        self.shared.mirrors.lock().unwrap_or_else(|p| p.into_inner()).get(&self.id)?.ide.clone()
    }

    /// Answers an editor proposal; the daemon takes it only from a person (`Origin::Human`).
    pub fn ide_answer(&self, origin: Origin, id: u64, accept: bool) {
        self.send(ClientMsg::IdeAnswer { session: self.id.clone(), origin, id, accept });
    }

    /// The mirrored screen; asks the daemon for the next frame.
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

/// Windows hands a new process every inheritable handle of its parent, whatever standard streams it is given, and
/// the standard streams this process was started with are inheritable: a process started to outlive this one (the
/// daemon, a new window) would hold the pipe a caller reads this process's output from, and the caller would wait
/// for it to end. This takes the inherit flag off this process's own three standard handles; a child given
/// `Stdio::inherit()` still gets them (the standard library hands on a copy).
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

/// Starts `<this exe> daemon` detached: Linux in a new session with stdio on
/// /dev/null; Windows without a console, out of the caller's job object
/// when the job allows it, and without the caller's own standard handles (DESIGN.md §3.1).
pub fn spawn_daemon() -> io::Result<()> {
    start_daemon(daemon_command(&crate::product::exe_path()))
}

/// How `exe` is started as the daemon.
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
        // A thread reaps the daemon when it ends: a killed daemon used to stay a zombie of the window that started it
        // until that window exited (kramers 2026-11-09).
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
        match cmd.spawn() {
            Ok(_) => Ok(()),
            Err(e) if e.raw_os_error() == Some(5) => {
                // The caller's job object forbids breakaway: the daemon will
                // end with that job (e.g. when a launching terminal closes).
                log::warn!("daemon: job does not allow breakaway; starting it inside the job");
                cmd.creation_flags(DETACHED_PROCESS | CREATE_NEW_PROCESS_GROUP);
                cmd.spawn().map(|_| ())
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
        use std::os::unix::fs::PermissionsExt;
        let exe = folder.join("haetty");
        let script =
            format!("#!/bin/sh\nprintf '%s' \"$*\" > '{0}.started'\nsleep 4\n: > '{0}.ended'\n", exe.display());
        std::fs::write(&exe, script).unwrap();
        std::fs::set_permissions(&exe, std::fs::Permissions::from_mode(0o755)).unwrap();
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

    /// Run alone by `the_reader_of_the_command_that_starts_the_daemon_does_not_wait_for_the_daemon`, in a process
    /// whose output that test reads: it starts the stand-in the way `spawn_daemon` starts the daemon.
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

/// A started bridge command (`ssh … HOST haetty bridge`) and the tail of its standard error.
pub struct Spawned {
    pub stream: Stream,
    said: Option<Arc<Mutex<Vec<u8>>>>,
}

impl Spawned {
    pub fn start(cmd: std::process::Command) -> io::Result<Spawned> {
        Spawned::start_with(cmd, None)
    }

    /// As [`Spawned::start`], with standard error where `stderr` says (a terminal for ssh's questions) and not kept.
    pub fn start_with(mut cmd: std::process::Command, stderr: Option<std::process::Stdio>) -> io::Result<Spawned> {
        use std::process::Stdio;
        let keep = stderr.is_none();
        let mut child =
            cmd.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(stderr.unwrap_or_else(Stdio::piped)).spawn()?;
        let said = Arc::new(Mutex::new(Vec::<u8>::new()));
        if let Some(err) = child.stderr.take() {
            tail(err, said.clone())?;
        }
        Ok(Spawned { stream: Stream::child(child)?, said: keep.then_some(said) })
    }

    /// A bridge command that somebody else started (Windows: the PTY layer, on a console of its own, where ssh asks
    /// its questions): the protocol goes over `stream`, and `stderr` is the command's standard error, kept as
    /// [`Spawned::start`] keeps it.
    pub fn over(stream: Stream, stderr: impl io::Read + Send + 'static) -> io::Result<Spawned> {
        let said = Arc::new(Mutex::new(Vec::<u8>::new()));
        tail(stderr, said.clone())?;
        Ok(Spawned { stream, said: Some(said) })
    }

    /// A failed `Hello` in the remote's words: its refusal, or, when the command ended before answering, its last
    /// line on standard error (ssh's own message).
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

/// Keeps the last 4096 bytes a bridge command writes on its standard error `err` in `said`, on a thread of its own.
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

/// What the bridge answers a `Hello` of another protocol version with (design/14 §14.8).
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
