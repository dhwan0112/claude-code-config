//! The haetty daemon (DESIGN.md §3.1, §3.6–3.8): owns the sessions, serves
//! frames and events to clients over the local socket, enforces roles.
//!
//! One thread owns all state and handles every event in order (connections,
//! client messages, session events); each client has a reader thread and a
//! writer thread, each session a thread forwarding its events. No lock is
//! held across a socket write.

mod corrections;
mod health;
mod ide;
mod log_file;
mod messages;
mod procs;
mod queries;
pub mod tailnet;

use std::collections::HashMap;
use std::io;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use crossbeam_channel::{unbounded, Receiver, Sender};
use haetty_cc::{settings, Claude, Json};
use haetty_core::{ColorSchemePref, CommandSpec, GridSize, Session, SessionConfig, SessionEvent, Snapshot};
use haetty_proto::paths::Endpoint;
use haetty_proto::product;
use haetty_proto::transport::{Listener, Stream};
use haetty_proto::wire::*;

pub use log_file::EventLog;

pub struct Config {
    pub endpoint: Endpoint,
    pub state_dir: PathBuf,
    /// Private directory for per-session files (Claude Code settings).
    pub run_dir: PathBuf,
    /// Exit after this long without sessions and clients (`None`: never).
    pub idle_exit: Option<Duration>,
    /// How often the `health` line is written ([`HEALTH_EVERY`]; tests use less).
    pub health_every: Duration,
}

/// The daemon's `health` line comes every hour (P1c).
pub const HEALTH_EVERY: Duration = health::EVERY;

impl Config {
    pub fn default_for_user() -> io::Result<Config> {
        let endpoint = Endpoint::default_for_user()?;
        let run_dir = instance_run_dir(&endpoint, haetty_proto::paths::private_dir()?);
        Ok(Config {
            endpoint,
            state_dir: haetty_proto::paths::state_dir(),
            run_dir,
            idle_exit: Some(Duration::from_secs(10)),
            health_every: HEALTH_EVERY,
        })
    }
}

/// The directory of a daemon's per-session files (the Claude Code settings it injects): the directory of its own
/// socket. A test or dev instance with its own socket keeps its files apart; the stable socket's directory is the
/// shared runtime directory, as before. Endpoints that are not socket paths (Windows pipes) keep `shared` (K3a: the
/// instance's files were written into `$XDG_RUNTIME_DIR/haetty/` whatever its socket was, kramers 2026-11-09).
pub fn instance_run_dir(endpoint: &Endpoint, shared: PathBuf) -> PathBuf {
    #[cfg(unix)]
    {
        if let Some(dir) = endpoint.0.parent().filter(|d| !d.as_os_str().is_empty()) {
            return dir.to_path_buf();
        }
    }
    let _ = endpoint;
    shared
}

type ClientId = u64;

enum Ev {
    Hello(ClientId, Role, String, Via, Sender<DaemonMsg>),
    Msg(ClientId, ClientMsg),
    Gone(ClientId),
    Session(SessionId, SessionEvent),
    Ide(SessionId, ide::IdeEv),
}

struct Sess {
    session: Session,
    info: SessionInfo,
    latest: Option<Arc<Snapshot>>,
    /// Claude Code state (a Claude Code tab with the integration). While it
    /// waits for a permission answer, only Human input is accepted.
    claude: Option<Claude>,
    /// The `--settings` file given to Claude Code; removed with the session (with the proxy's merged copies).
    settings_file: Option<PathBuf>,
    /// A shell tab with the `claude` proxy folder first on its `PATH` (stage PH, H1): a Claude Code started in it
    /// reports here and makes the tab a Claude Code tab until its `SessionEnd`.
    proxy: bool,
    /// The arguments the proxy's `claude` was started with, as kept for resuming it (stage PK's fix; version 21).
    launch_args: Vec<String>,
    /// The editor server (`ide-integration`; DESIGN.md §13.9): its lock file goes with it.
    ide: Option<ide::Server>,
    /// The session's latest event-log lines (`GetSessionLog`).
    recent: std::collections::VecDeque<LogEvent>,
    /// Key → screen latency (DESIGN.md §3.8, friction log).
    lat: Latency,
    /// Messages are delivered to this tab (stage PT); off: "Stop messages to this tab".
    receive: bool,
    /// The person typed at the idle prompt since its last prompt was sent: a message would join their line.
    typed: bool,
    /// A message was pasted and its turn has not started yet.
    delivering: bool,
    /// The hook events read for correction candidates (stage PL).
    signals: haetty_cc::correct::Signals,
    /// The turn count when the newest candidate was marked.
    mark_turns: u32,
}

/// Key → screen-update latency of a session: the time from a key (or
/// paste) arriving to the next change of the screen. Samples are summarised
/// in the event log; one over the budget is logged at most every 10 s.
#[derive(Default)]
struct Latency {
    key_at: Option<Instant>,
    samples_us: Vec<u32>,
    over: u32,
    last_slow: Option<Instant>,
    last_summary: Option<Instant>,
}

/// The key → screen budget (DESIGN.md §2.3, §3.4).
const LATENCY_BUDGET: Duration = Duration::from_millis(16);
const MAX_SAMPLES: usize = 20_000;
const SUMMARY_EVERY: Duration = Duration::from_secs(600);

impl Latency {
    /// A screen change: if a key waits for it, one sample; returns the
    /// latency when it is over budget and may be logged now.
    fn screen_changed(&mut self) -> Option<Duration> {
        let d = self.key_at.take()?.elapsed();
        if self.samples_us.len() < MAX_SAMPLES {
            self.samples_us.push(d.as_micros().min(u32::MAX as u128) as u32);
        }
        if d <= LATENCY_BUDGET {
            return None;
        }
        self.over += 1;
        let quiet = self.last_slow.is_none_or(|t| t.elapsed() >= Duration::from_secs(10));
        quiet.then(|| {
            self.last_slow = Some(Instant::now());
            d
        })
    }

    /// Summary fields (and resets the samples), or `None` without samples.
    fn summary(&mut self) -> Option<Vec<(&'static str, String)>> {
        if self.samples_us.is_empty() {
            return None;
        }
        let mut v = std::mem::take(&mut self.samples_us);
        v.sort_unstable();
        let q = |p: f64| v[((v.len() - 1) as f64 * p).round() as usize] as f64 / 1000.0;
        let out = vec![
            ("n", v.len().to_string()),
            ("p50_ms", format!("{:.2}", q(0.5))),
            ("p95_ms", format!("{:.2}", q(0.95))),
            ("max_ms", format!("{:.2}", q(1.0))),
            ("over_16ms", std::mem::take(&mut self.over).to_string()),
        ];
        self.last_summary = Some(Instant::now());
        Some(out)
    }
}

/// A key a person types or answers with (a press or a repeat of a key that is not a modifier on its own), a paste, or a
/// raw write, a mouse button press: input that can answer a permission dialog. Mouse motion, the wheel, focus and
/// resize are not input.
fn answers(m: &ClientMsg) -> bool {
    use haetty_core::{Key, KeyAction, MouseAction, MouseButton};
    match m {
        // A button press can pick a dialog option (the GUI forwards it while the program tracks the mouse). Motion,
        // releases and the wheel (its own message, or buttons 4 to 7) are not an answer (K1 follow-up, P1b).
        ClientMsg::Mouse { mouse, .. } => mouse.to_mouse_input().is_some_and(|mi| {
            mi.action == MouseAction::Press
                && mi.button.is_some_and(|b| {
                    !matches!(b, MouseButton::Four | MouseButton::Five | MouseButton::Six | MouseButton::Seven)
                })
        }),
        ClientMsg::Key { key, .. } => key.to_key_input().is_some_and(|k| {
            k.action != KeyAction::Release
                && !matches!(
                    k.key,
                    Key::ShiftLeft
                        | Key::ShiftRight
                        | Key::ControlLeft
                        | Key::ControlRight
                        | Key::AltLeft
                        | Key::AltRight
                        | Key::MetaLeft
                        | Key::MetaRight
                        | Key::CapsLock
                        | Key::NumLock
                )
        }),
        ClientMsg::Paste { .. } | ClientMsg::Write { .. } => true,
        _ => false,
    }
}

impl Sess {
    /// Program input is refused while a permission dialog is open or was answered and its turn has not ended.
    fn input_held(&self) -> bool {
        self.claude.as_ref().is_some_and(Claude::input_held)
    }

    /// A person's input reached the session: it may answer the dialog. True when the mark went (`Claude::human_input`).
    fn human_input(&mut self) -> bool {
        self.claude.as_mut().is_some_and(|c| c.human_input(now_ms()))
    }

    fn drop_settings_file(&mut self) {
        if let Some(p) = self.settings_file.take() {
            // The proxy's merged copies: `settings-<id>-p<pid>.json` beside it.
            if let (Some(dir), Some(stem)) = (p.parent(), p.file_stem().and_then(|s| s.to_str())) {
                let prefix = format!("{stem}-p");
                for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
                    if e.file_name().to_str().is_some_and(|n| n.starts_with(&prefix) && n.ends_with(".json")) {
                        let _ = std::fs::remove_file(e.path());
                    }
                }
            }
            let _ = std::fs::remove_file(p);
        }
    }
}

struct Sub {
    base: Option<Arc<Snapshot>>,
    wanted: bool,
}

struct Cli {
    role: Role,
    name: String,
    tx: Sender<DaemonMsg>,
    subs: HashMap<SessionId, Sub>,
    /// An observer that asked to follow the event log (`ReadEvents`).
    follows: bool,
    /// How the connection came (design/14 §14.5, §14.14): a remote one gets its sessions' environment from the
    /// remote side, never from the client.
    via: Via,
}

/// Binds the endpoint and serves until idle. `AddrInUse` means another
/// daemon already runs (the caller should exit quietly).
pub fn run(cfg: Config) -> io::Result<()> {
    run_with(cfg, None)
}

/// [`run`] with the tailnet listener's settings (stage TS): `settings` is asked every 30 s, so a change of the
/// config file reaches the running daemon. `None`: no listener, as [`run`].
pub fn run_with(cfg: Config, settings: Option<tailnet::Provider>) -> io::Result<()> {
    let listener = Listener::bind(&cfg.endpoint)?;
    std::fs::create_dir_all(&cfg.state_dir)?;
    let log = EventLog::open(&cfg.state_dir.join("events.log"))?;
    install_panic_log(cfg.state_dir.join("events.log"));
    // Settings files of sessions a killed daemon left behind (we are the
    // only daemon now: none of them is in use).
    if let Ok(rd) = std::fs::read_dir(&cfg.run_dir) {
        for e in rd.flatten() {
            let n = e.file_name().to_string_lossy().into_owned();
            if n.starts_with("settings-") && n.ends_with(".json") {
                let _ = std::fs::remove_file(e.path());
            }
        }
    }
    let (tx, rx) = unbounded::<Ev>();
    let atx = tx.clone();
    let ids = Arc::new(AtomicU64::new(1));
    let tailnet = settings.map(|s| tailnet::start(s, tx.clone(), ids.clone()));
    std::thread::Builder::new().name("haetty-accept".into()).spawn(move || loop {
        match listener.accept() {
            Ok(s) => {
                let id = ids.fetch_add(1, Ordering::Relaxed);
                let tx = atx.clone();
                let _ = std::thread::Builder::new()
                    .name(format!("haetty-client-{id}"))
                    .spawn(move || client_reader(id, s, tx, None));
            }
            Err(e) => {
                log::error!("accept: {e}");
                std::thread::sleep(Duration::from_millis(100));
            }
        }
    })?;
    log::info!("daemon {} listening on {}", std::process::id(), cfg.endpoint.0.display());
    let mut d = Daemon {
        sessions: HashMap::new(),
        clients: HashMap::new(),
        tx,
        log,
        events_path: cfg.state_dir.join("events.log"),
        conpty_dir: cfg.state_dir.join("conpty"),
        observed: HashMap::new(),
        counter: 0,
        proxy_dir: proxy_folder(&cfg.run_dir),
        zsh_dir: zsh_folder(&cfg.run_dir),
        run_dir: cfg.run_dir,
        health: health::Health::new(now_ms()),
        health_every: cfg.health_every,
        next_health: Instant::now() + cfg.health_every,
        book: messages::Book::default(),
        queries: queries::Pool::new(cfg.state_dir.clone()),
        ending: procs::Escalation::default(),
        tailnet,
    };
    d.event("daemon_start", "", &[("pid", &std::process::id().to_string())]);
    d.run(rx, cfg.idle_exit);
    let ids: Vec<SessionId> = d.sessions.keys().cloned().collect();
    for id in ids {
        if let Some(f) = d.sessions.get_mut(&id).and_then(|s| s.lat.summary()) {
            d.log_latency(&id, f);
        }
    }
    d.event("daemon_stop", "", &[]);
    Ok(())
}

/// A panic anywhere in the daemon goes to the event log as well (its own
/// line; the payload is a message from our code, not session text).
fn install_panic_log(path: PathBuf) {
    let previous = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let what = info
            .payload()
            .downcast_ref::<&str>()
            .map(|s| s.to_string())
            .or_else(|| info.payload().downcast_ref::<String>().cloned())
            .unwrap_or_default();
        let at = info.location().map(|l| format!("{}:{}", l.file(), l.line())).unwrap_or_default();
        let thread = std::thread::current().name().unwrap_or("?").to_string();
        if let Ok(mut l) = EventLog::open(&path) {
            l.write("panic", "", &[("what", &what), ("at", &at), ("thread", &thread)]);
        }
        previous(info);
    }));
}

/// Runs [`run`] on a thread (tests, embedding).
pub fn spawn(cfg: Config) -> std::thread::JoinHandle<io::Result<()>> {
    std::thread::spawn(move || run(cfg))
}

/// Runs [`run_with`] on a thread (tests, embedding).
pub fn spawn_with(cfg: Config, settings: Option<tailnet::Provider>) -> std::thread::JoinHandle<io::Result<()>> {
    std::thread::spawn(move || run_with(cfg, settings))
}

fn client_reader(id: ClientId, mut s: Stream, tx: Sender<Ev>, mut door: Option<tailnet::Door>) {
    let hello = read_hello(&mut s);
    if let Some(d) = door.as_mut() {
        d.settled();
    }
    let (role, name, via) = match (hello, &door) {
        (Ok(HelloRead::Hello { via: Via::Tailnet { .. }, .. }), None) => {
            let _ = write_msg(
                &mut s,
                &DaemonMsg::Refused { reason: "a client cannot choose to come through the tailnet".into() },
            );
            return;
        }
        (Ok(HelloRead::Hello { role, name, .. }), Some(d)) => (role, name, d.via()),
        (Ok(HelloRead::Hello { role, name, via }), None) => (role, name, via),
        (Ok(HelloRead::Version(version)), door) => {
            let reason = match door {
                Some(d) => {
                    d.refused("version");
                    haetty_proto::client::version_refusal()
                }
                None => format!("protocol version {version}, daemon speaks {VERSION}"),
            };
            let _ = write_msg(&mut s, &DaemonMsg::Refused { reason });
            return;
        }
        (_, door) => {
            if let Some(d) = door {
                d.refused("no hello");
            }
            let _ = write_msg(&mut s, &DaemonMsg::Refused { reason: "expected Hello".into() });
            return;
        }
    };
    if role == Role::Report && via.is_remote() {
        if let Some(d) = &door {
            d.refused("report");
        }
        let _ =
            write_msg(&mut s, &DaemonMsg::Refused { reason: format!("Report is not accepted through {}", via.way()) });
        return;
    }
    if role != Role::Observe && door.as_ref().is_some_and(tailnet::Door::observe_only) {
        if let Some(d) = &door {
            d.refused("observe only");
        }
        let _ = write_msg(
            &mut s,
            &DaemonMsg::Refused {
                reason: "this daemon carries Observe only on the tailnet (tailnet-listen = observe)".into(),
            },
        );
        return;
    }
    let Ok(mut w) = s.try_clone() else { return };
    if write_msg(&mut w, &DaemonMsg::Welcome { version: VERSION, daemon_pid: std::process::id() }).is_err() {
        return;
    }
    let (wtx, wrx) = unbounded::<DaemonMsg>();
    let _ = std::thread::Builder::new().name(format!("haetty-writer-{id}")).spawn(move || {
        for m in wrx {
            if write_msg(&mut w, &m).is_err() {
                w.shutdown();
                break;
            }
        }
    });
    if tx.send(Ev::Hello(id, role, name, via, wtx)).is_err() {
        return;
    }
    loop {
        match read_msg::<ClientMsg>(&mut s) {
            Ok(m) => {
                if tx.send(Ev::Msg(id, m)).is_err() {
                    return;
                }
            }
            Err(_) => {
                let _ = tx.send(Ev::Gone(id));
                return;
            }
        }
    }
}

/// The working folder of a session's program when the session names none (Linux: `/proc/PID/cwd`).
fn process_folder(pid: u32) -> Option<String> {
    if cfg!(target_os = "linux") {
        std::fs::read_link(format!("/proc/{pid}/cwd")).ok().map(|p| p.to_string_lossy().into_owned())
    } else {
        None
    }
}

fn now_ms() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_millis() as u64).unwrap_or(0)
}

struct Daemon {
    sessions: HashMap<SessionId, Sess>,
    clients: HashMap<ClientId, Cli>,
    tx: Sender<Ev>,
    log: EventLog,
    events_path: PathBuf,
    conpty_dir: PathBuf,
    /// Per session, the event-log ranges (`seq` from, to) during which the
    /// person allowed observing it (DESIGN.md §6.1): observe-only readers see
    /// a session's events only from those times — not what happened before it
    /// was allowed, after it was stopped, or in a daemon run before this one.
    observed: HashMap<SessionId, Vec<(u64, u64)>>,
    counter: u64,
    run_dir: PathBuf,
    /// `<run dir>/bin` with the `claude` proxy (stage PH, H1); `None` when it could not be made.
    proxy_dir: Option<PathBuf>,
    /// `<run dir>/zsh` with haetty's `.zshenv` (DESIGN.md §13.8); `None` when it could not be made, and on Windows.
    zsh_dir: Option<PathBuf>,
    /// The daemon's own counts (P1c): the hourly `health` line, `GetHealth`.
    health: health::Health,
    health_every: Duration,
    next_health: Instant,
    /// Messages between sessions (stage PT, DESIGN.md §8.6).
    book: messages::Book,
    /// The answers to `Query`, off the main loop (stage R3).
    queries: queries::Pool,
    ending: procs::Escalation,
    /// The tailnet listener's manager (stage TS); it stops when the daemon does.
    tailnet: Option<tailnet::Handle>,
}

impl Daemon {
    /// Waits for events only: the thread wakes for the next hourly `health` line and, while no session or client is
    /// left, for the idle exit (no polling tick; P1c).
    fn run(&mut self, rx: Receiver<Ev>, idle_exit: Option<Duration>) {
        let mut idle_since = Instant::now();
        loop {
            let busy = self.occupied();
            let mut wait = self.next_health.saturating_duration_since(Instant::now());
            if let (false, Some(d)) = (busy, idle_exit) {
                wait = wait.min(d.saturating_sub(idle_since.elapsed()));
            }
            match rx.recv_timeout(wait) {
                Ok(ev) => {
                    if busy {
                        idle_since = Instant::now(); // busy until this event
                    }
                    self.handle(ev)
                }
                Err(crossbeam_channel::RecvTimeoutError::Timeout) => {}
                Err(_) => return,
            }
            if Instant::now() >= self.next_health {
                self.health_line();
                self.next_health = Instant::now() + self.health_every;
            }
            if self.occupied() {
                idle_since = Instant::now();
            } else if idle_exit.is_some_and(|d| idle_since.elapsed() >= d) {
                log::info!("no sessions and no clients: exiting");
                return;
            }
        }
    }

    /// Sessions, clients, or a tailnet listener that is set (on or observe): the daemon does not exit when idle.
    fn occupied(&self) -> bool {
        !self.sessions.is_empty()
            || !self.clients.is_empty()
            || self.tailnet.as_ref().is_some_and(tailnet::Handle::wanted)
    }

    fn health_sample(&self) -> HealthSample {
        health::sample(self.sessions.len() as u32, self.clients.len() as u32)
    }

    /// The hourly `health` line, and a `health_warning` line when threads or descriptors kept growing at the same
    /// sessions and clients (health::RISES_TO_WARN hours in a row).
    fn health_line(&mut self) {
        let s = self.health_sample();
        let opt = |v: Option<u64>| v.map_or_else(|| "?".to_string(), |v| v.to_string());
        let fields = [
            ("threads", opt(s.threads.map(u64::from))),
            ("fds", opt(s.fds.map(u64::from))),
            ("anon_kb", opt(s.anon_kb)),
            ("sessions", s.sessions.to_string()),
            ("clients", s.clients.to_string()),
        ];
        let refs: Vec<(&str, &str)> = fields.iter().map(|(k, v)| (*k, v.as_str())).collect();
        self.event("health", "", &refs);
        if let Some(hours) = self.health.hourly(s) {
            let h = hours.to_string();
            let mut w = refs.clone();
            w.push(("hours_rising", &h));
            log::warn!("threads or descriptors grew {h} hours in a row at the same sessions and clients");
            self.event("health_warning", "", &w);
        }
    }

    fn new_id(&mut self) -> SessionId {
        self.counter += 1;
        format!("{:x}-{:x}", now_ms(), self.counter)
    }

    /// Writes an event to the log and hands it to following observers when
    /// they may see it.
    fn event(&mut self, kind: &str, session: &str, fields: &[(&str, &str)]) {
        let e = self.log.write(kind, session, fields);
        // The sidebar's Log section reads a session's latest lines (stage PH, H2): kept in memory, the log is the store.
        if let Some(s) = self.sessions.get_mut(session) {
            if s.recent.len() >= RECENT {
                s.recent.pop_front();
            }
            s.recent.push_back(e.clone());
        }
        if !self.visible(&e) {
            return;
        }
        for c in self.clients.values().filter(|c| c.follows && c.role == Role::Observe) {
            let _ = c.tx.send(DaemonMsg::Events { events: vec![e.clone()], cursor: e.seq });
        }
    }

    /// Whether observe-only readers may see `e`: an event of a session,
    /// written while that session was observable.
    fn visible(&self, e: &LogEvent) -> bool {
        self.observed.get(&e.session).is_some_and(|r| r.iter().any(|&(a, b)| (a..=b).contains(&e.seq)))
    }

    fn set_observable(&mut self, session: SessionId, on: bool) {
        let Some(s) = self.sessions.get_mut(&session) else { return };
        if s.info.observable == on {
            return;
        }
        s.info.observable = on;
        if on {
            // From the "observe on" line itself.
            self.observed.entry(session.clone()).or_default().push((self.log.seq() + 1, u64::MAX));
            self.event("observe", &session, &[("on", "1")]);
        } else {
            self.event("observe", &session, &[("on", "0")]);
            let last = self.log.seq();
            if let Some(r) = self.observed.get_mut(&session).and_then(|v| v.last_mut()) {
                r.1 = last;
            }
        }
    }

    fn read_events(&mut self, c: ClientId, cursor: u64, follow: bool) {
        let (all, last) = EventLog::events_after(&self.events_path, cursor).unwrap_or((vec![], cursor));
        let events: Vec<LogEvent> = all.into_iter().filter(|e| self.visible(e)).collect();
        self.reply(c, DaemonMsg::Events { events, cursor: last.max(cursor) });
        if follow {
            if let Some(cl) = self.clients.get_mut(&c) {
                cl.follows = true;
            }
        }
    }

    /// An observable session's screen text and state; anything else is denied.
    fn screen(&mut self, c: ClientId, session: SessionId) {
        let Some(s) = self.sessions.get_mut(&session) else {
            self.reply(c, DaemonMsg::NoSession { session });
            return;
        };
        if !s.info.observable {
            self.denied(c, &format!("GetScreen: session {session} is not observable"));
            return;
        }
        if s.latest.is_none() {
            s.latest = s.session.handle.snapshot().map(Arc::new);
        }
        let snap = s.latest.clone().unwrap_or_default();
        let claude = s.claude.as_ref().map(|cl| ObservedClaude {
            attention: cl.info.attention,
            busy: cl.info.busy,
            turns: cl.info.turns,
            name: cl.info.name.clone(),
            model: cl.info.model.clone(),
            report_status: cl.info.report.as_ref().map(|r| r.status.clone()),
        });
        let view = ScreenView {
            id: session,
            program: s.info.program.clone(),
            title: s.info.title.clone(),
            cwd: s.info.cwd.clone(),
            state: s.info.state,
            cols: snap.cols,
            rows: snap.rows,
            text: Secret(snap.text()),
            cursor: snap.cursor.map(|k| (k.x, k.y)),
            claude,
        };
        self.reply(c, DaemonMsg::Screen(Box::new(view)));
    }

    fn reply(&self, c: ClientId, m: DaemonMsg) {
        if let Some(cl) = self.clients.get(&c) {
            let _ = cl.tx.send(m);
        }
    }

    fn handle(&mut self, ev: Ev) {
        match ev {
            Ev::Hello(id, role, name, via, tx) => {
                match &via {
                    Via::Direct => log::info!("client {id} ({name}) connected as {role:?}"),
                    Via::Bridge { .. } => log::info!("client {id} ({name}) connected as {role:?} through a bridge"),
                    Via::Tailnet { node } => {
                        log::info!("client {id} ({name}) connected as {role:?} through the tailnet ({node})")
                    }
                }
                self.clients.insert(id, Cli { role, name, tx, subs: HashMap::new(), follows: false, via });
            }
            Ev::Gone(id) => {
                if let Some(c) = self.clients.remove(&id) {
                    log::info!("client {id} ({}) gone", c.name);
                }
                for ask in self.book.asks_of_client(id) {
                    let _ = self.cancel_message(ask, "asker_gone");
                }
            }
            Ev::Msg(id, m) => self.message(id, m),
            Ev::Session(sid, e) => self.session_event(sid, e),
            Ev::Ide(sid, e) => self.ide_event(sid, e),
        }
    }

    /// Something from a session's editor connection: a proposal to show, or proposals Claude Code closed.
    fn ide_event(&mut self, sid: SessionId, e: ide::IdeEv) {
        let Some(srv) = self.sessions.get_mut(&sid).and_then(|s| s.ide.as_mut()) else { return };
        let changed = match e {
            ide::IdeEv::Open { conn, rpc, path, new_text, tab } => {
                let shown = srv.open(conn, rpc, path, new_text, tab);
                self.event("ide_proposal", &sid, &[("shown", if shown { "yes" } else { "no" })]);
                shown
            }
            other => srv.close(&other),
        };
        if changed {
            self.push_ide(&sid, None);
        }
    }

    /// Tells the session's Control subscribers (or only client `to`) which proposal waits.
    fn push_ide(&self, sid: &str, to: Option<ClientId>) {
        let Some(srv) = self.sessions.get(sid).and_then(|s| s.ide.as_ref()) else { return };
        let proposal = srv.current().map(Box::new);
        for (id, c) in &self.clients {
            if c.role == Role::Control && c.subs.contains_key(sid) && to.is_none_or(|t| t == *id) {
                let _ = c.tx.send(DaemonMsg::Ide { session: sid.to_string(), proposal: proposal.clone() });
            }
        }
    }

    fn session_event(&mut self, sid: SessionId, e: SessionEvent) {
        match &e {
            SessionEvent::Wakeup => {
                let Some(s) = self.sessions.get_mut(&sid) else { return };
                let mut slow = None;
                if let Some(snap) = s.session.handle.snapshot() {
                    s.info.title.clone_from(&snap.title);
                    if !snap.pwd.is_empty() {
                        s.info.cwd.clone_from(&snap.pwd);
                    }
                    if s.latest.as_ref().is_none_or(|l| l.seq != snap.seq) {
                        slow = s.lat.screen_changed();
                    }
                    s.latest = Some(Arc::new(snap));
                }
                let summary =
                    s.lat.last_summary.is_none_or(|t| t.elapsed() >= SUMMARY_EVERY) && s.lat.samples_us.len() >= 1000;
                let summary = if summary { s.lat.summary() } else { None };
                self.push_frames(&sid);
                if let Some(d) = slow {
                    let ms = format!("{:.1}", d.as_secs_f64() * 1000.0);
                    self.event("slow_input", &sid, &[("key_to_screen_ms", &ms), ("budget_ms", "16")]);
                }
                if let Some(f) = summary {
                    self.log_latency(&sid, f);
                }
                return;
            }
            SessionEvent::Exited(st) => {
                let (mut summary, mut had_ide) = (None, false);
                if let Some(s) = self.sessions.get_mut(&sid) {
                    s.info.state = SessionState::Exited { code: st.code };
                    s.drop_settings_file();
                    had_ide = s.ide.take().is_some();
                    summary = s.lat.summary();
                }
                if had_ide {
                    for c in self.clients.values().filter(|c| c.subs.contains_key(&sid)) {
                        let _ = c.tx.send(DaemonMsg::Ide { session: sid.clone(), proposal: None });
                    }
                }
                if let Some(f) = summary {
                    self.log_latency(&sid, f);
                }
                let code = st.code.map(|c| c.to_string()).unwrap_or_default();
                self.event("session_exited", &sid, &[("code", &code)]);
            }
            SessionEvent::Title(t) => {
                if let Some(s) = self.sessions.get_mut(&sid) {
                    s.info.title.clone_from(t);
                }
            }
            SessionEvent::Error(e) => {
                let what = e.clone();
                self.event("error", &sid, &[("what", &what)]);
            }
            _ => {}
        }
        if let Some(we) = event_to_wire(&e) {
            for c in self.clients.values() {
                if c.subs.contains_key(&sid) {
                    let _ = c.tx.send(DaemonMsg::Event { session: sid.clone(), event: we.clone() });
                }
            }
        }
    }

    /// Sends each waiting subscriber of `sid` the frame from its baseline to
    /// the newest snapshot.
    fn push_frames(&mut self, sid: &str) {
        let Some(latest) = self.sessions.get(sid).and_then(|s| s.latest.clone()) else { return };
        for c in self.clients.values_mut() {
            if let Some(sub) = c.subs.get_mut(sid) {
                if sub.wanted && sub.base.as_ref().is_none_or(|b| b.seq != latest.seq) {
                    let f = frame_between(sid, sub.base.as_deref(), &latest);
                    let _ = c.tx.send(DaemonMsg::Frame(f));
                    sub.base = Some(latest.clone());
                    sub.wanted = false;
                }
            }
        }
    }

    fn denied(&self, c: ClientId, what: &str) {
        log::warn!("client {c}: denied {what}");
        self.reply(c, DaemonMsg::Denied { what: what.into() });
    }

    fn message(&mut self, c: ClientId, m: ClientMsg) {
        let Some(role) = self.clients.get(&c).map(|cl| cl.role) else { return };
        // Role check (DESIGN.md §3.7).
        let allowed = match (&m, role) {
            (ClientMsg::Hello { .. }, _) => false,
            // Hook and status-line reports only from Report clients (the
            // `haetty hook` / `haetty statusline` processes).
            (ClientMsg::Hook { .. } | ClientMsg::StatusLine { .. } | ClientMsg::ClaudeArgs { .. }, Role::Report) => true,
            (ClientMsg::Hook { .. } | ClientMsg::StatusLine { .. } | ClientMsg::ClaudeArgs { .. }, _) => false,
            (ClientMsg::Sync, _) => true,
            (_, Role::Report) => false,
            // Observe-only readers' requests (DESIGN.md §6.1): Observe alone —
            // and the daemon serves only sessions the person made observable.
            (ClientMsg::ReadEvents { .. } | ClientMsg::GetScreen { .. }, Role::Observe) => true,
            (ClientMsg::ReadEvents { .. } | ClientMsg::GetScreen { .. }, _) => false,
            (
                ClientMsg::ListSessions
                | ClientMsg::GetHealth
                // Read-only, on ListSessions' line (stage PH, approved); an observe-only client: observable sessions.
                | ClientMsg::GetClaude { .. }
                | ClientMsg::GetSessionLog { .. }
                // A selection's rows (stage PX, approved): on GetClaude's line.
                | ClientMsg::GetRows { .. }
                // The inline diff's edits (stage PD, PQ's rule for read-only queries): on GetClaude's line.
                | ClientMsg::GetPatches { .. }
                | ClientMsg::Query { .. }
                | ClientMsg::GetMessages { .. }
                | ClientMsg::Attach { .. }
                | ClientMsg::Detach { .. }
                | ClientMsg::NextFrame { .. },
                _,
            ) => true,
            (_, Role::Observe) => false,
            // Everything else, SetTheme and SetObservable included, is
            // Control's alone.
            (_, Role::Control) => true,
        };
        if !allowed {
            self.denied(c, &format!("{} as {role:?}", msg_name(&m)));
            return;
        }
        match m {
            ClientMsg::Hello { .. } => {}
            ClientMsg::ListSessions => {
                let reduce = self.clients.get(&c).is_some_and(|cl| cl.role == Role::Observe && cl.via.is_remote());
                let mut v: Vec<SessionInfo> = self
                    .sessions
                    .iter()
                    .map(|(id, s)| {
                        let mut i = s.info.clone();
                        i.attached = self
                            .clients
                            .values()
                            .filter(|c| c.role == Role::Control && c.subs.contains_key(id))
                            .count() as u32;
                        i.scrollback =
                            s.latest.as_ref().map_or(0, |l| l.scrollbar.total.saturating_sub(l.scrollbar.len));
                        if let Some(cl) = &s.claude {
                            i.claude_session.clone_from(&cl.info.claude_session);
                            i.attention = cl.info.attention;
                            i.busy = cl.info.busy;
                            i.turns = cl.info.turns;
                            i.background = cl.info.background;
                            i.report.clone_from(&cl.info.report);
                        }
                        i.messages = self.book.marks(id, s.receive);
                        if reduce && !i.observable {
                            return SessionInfo::reduced(i.id);
                        }
                        i
                    })
                    .collect();
                v.sort_by(|a, b| a.created_ms.cmp(&b.created_ms).then(a.id.cmp(&b.id)));
                self.reply(c, DaemonMsg::Sessions(v));
            }
            ClientMsg::Create { req, mut spec } => {
                if let Some(cl) = self.clients.get(&c).filter(|cl| cl.via.is_remote()) {
                    spec.env = match &cl.via {
                        Via::Bridge { env } => env.0.clone(),
                        _ => haetty_proto::bridge::environment(),
                    };
                }
                self.create(c, req, spec)
            }
            ClientMsg::Attach { session } => {
                let Some(s) = self.sessions.get_mut(&session) else {
                    self.reply(c, DaemonMsg::NoSession { session });
                    return;
                };
                if s.latest.is_none() {
                    s.latest = s.session.handle.snapshot().map(Arc::new);
                }
                let claude = s.claude.as_ref().map(|cl| Box::new(cl.info.clone()));
                if let Some(cl) = self.clients.get_mut(&c) {
                    cl.subs.insert(session.clone(), Sub { base: None, wanted: true });
                }
                self.push_frames(&session);
                self.push_ide(&session, Some(c));
                if let Some(info) = claude {
                    self.reply(c, DaemonMsg::Claude { session, info });
                }
            }
            ClientMsg::Detach { session } => {
                if let Some(cl) = self.clients.get_mut(&c) {
                    cl.subs.remove(&session);
                }
            }
            ClientMsg::NextFrame { session } => {
                if let Some(sub) = self.clients.get_mut(&c).and_then(|cl| cl.subs.get_mut(&session)) {
                    sub.wanted = true;
                }
                self.push_frames(&session);
            }
            ClientMsg::Close { session } => {
                for id in self.book.waiting_for(&session) {
                    let _ = self.cancel_message(id, "closed");
                }
                if let Some(mut s) = self.sessions.remove(&session) {
                    s.drop_settings_file();
                    if let Some(f) = s.lat.summary() {
                        self.log_latency(&session, f);
                    }
                    self.event("session_closed", &session, &[]);
                    self.queries.forget(&session);
                    for cl in self.clients.values_mut() {
                        if cl.subs.remove(&session).is_some() {
                            let _ = cl.tx.send(DaemonMsg::NoSession { session: session.clone() });
                        }
                    }
                }
            }
            ClientMsg::Hook { session, event, json, ts_ms, snapshot } => {
                let before = session.as_deref().and_then(|sid| self.turn_of(sid));
                self.claude_report(session.clone(), |cl, j| cl.hook(&event, j, ts_ms, snapshot), &json.0, &event);
                if let Some(sid) = session {
                    self.after_report(&sid, before);
                    self.corrections(&sid, &event, &json.0, ts_ms);
                }
            }
            ClientMsg::ClaudeArgs { session, args } => {
                let Some(s) = self.sessions.get_mut(&session).filter(|s| s.proxy) else { return };
                s.launch_args = args.0;
                if let Some(cl) = s.claude.as_mut() {
                    cl.info.launch_args = Secret(s.launch_args.clone());
                    self.push_claude(&session);
                }
            }
            ClientMsg::StatusLine { session, json, ts_ms } => {
                let before = session.as_deref().and_then(|sid| self.turn_of(sid));
                self.claude_report(session.clone(), |cl, j| cl.statusline(j, ts_ms), &json.0, "statusline");
                if let Some(sid) = session {
                    self.after_report(&sid, before);
                }
            }
            ClientMsg::ClearAttention { session } => {
                if self.sessions.get_mut(&session).and_then(|s| s.claude.as_mut()).is_some_and(Claude::clear_wait) {
                    self.push_claude(&session);
                }
            }
            ClientMsg::GetEdit { session, id } => {
                let edit = self
                    .sessions
                    .get(&session)
                    .and_then(|s| s.claude.as_ref())
                    .and_then(|cl| match &id {
                        Some(id) => cl.edit_by(id),
                        None => cl.last_edit(),
                    })
                    .map(Box::new);
                self.reply(c, DaemonMsg::Edit { session, edit });
            }
            ClientMsg::Sync => self.reply(c, DaemonMsg::Synced),
            ClientMsg::GetHealth => {
                let now = self.health_sample();
                let h = self.health.report(now);
                self.reply(c, DaemonMsg::Health(h));
            }
            ClientMsg::GetClaude { session }
            | ClientMsg::GetSessionLog { session }
            | ClientMsg::GetRows { session, .. }
            | ClientMsg::GetPatches { session }
                if role == Role::Observe && !self.sessions.get(&session).is_some_and(|s| s.info.observable) =>
            {
                self.denied(c, "not observable")
            }
            ClientMsg::GetMessages { session }
                if role == Role::Observe
                    && !session.as_ref().and_then(|s| self.sessions.get(s)).is_some_and(|s| s.info.observable) =>
            {
                self.denied(c, "not observable")
            }
            ClientMsg::GetMessages { session } => {
                let messages = self.book.list(session.as_deref());
                self.reply(c, DaemonMsg::Messages { session, messages });
            }
            ClientMsg::SendMessage { req, from, from_name, to, ask, text } => {
                let result = self.send_message(c, messages::New { from, from_name, to, ask, text: text.0 });
                self.reply(c, DaemonMsg::MessageResult { req, result });
            }
            ClientMsg::CancelMessage { req, id } => {
                let result = match self.book.get(id).map(|m| m.state) {
                    None => Err(format!("no message {id}")),
                    Some(_) => self.cancel_message(id, "cancel").map(|_| id),
                };
                self.reply(c, DaemonMsg::MessageResult { req, result });
            }
            ClientMsg::SetReceive { session, on } => self.set_receive(&session, on),
            ClientMsg::Query { req, query } => self.query(c, role, req, query),
            ClientMsg::EndProcess { req, session, origin, pid, start } => {
                self.end_process(c, req, session, origin, pid, start)
            }
            ClientMsg::GetClaude { session } => {
                let info = self.sessions.get(&session).and_then(|s| s.claude.as_ref()).map(|cl| cl.info.clone());
                match info {
                    Some(i) => self.reply(c, DaemonMsg::ClaudeState { session, info: Box::new(i) }),
                    None => self.denied(c, "no Claude Code in that session"),
                }
            }
            ClientMsg::GetSessionLog { session } => {
                let events =
                    self.sessions.get(&session).map(|s| s.recent.iter().cloned().collect()).unwrap_or_default();
                self.reply(c, DaemonMsg::SessionLog { session, events });
            }
            ClientMsg::GetRows { session, from, count } => match self.sessions.get(&session) {
                Some(s) => {
                    let rows = s.session.handle.rows(from, count.min(MAX_ROWS)).unwrap_or_default();
                    self.reply(c, DaemonMsg::Rows { session, rows: Secret(haetty_proto::wire::rows_to_wire(&rows)) });
                }
                None => self.reply(c, DaemonMsg::NoSession { session }),
            },
            ClientMsg::GetPatches { session } => match self.sessions.get(&session) {
                Some(s) => {
                    let (gen, patches) = s.claude.as_ref().map(Claude::patches).unwrap_or_default();
                    self.reply(c, DaemonMsg::Patches { session, gen, patches: Secret(patches) });
                }
                None => self.reply(c, DaemonMsg::NoSession { session }),
            },
            ClientMsg::SetObservable { session, on } => self.set_observable(session, on),
            ClientMsg::ReadEvents { cursor, follow } => self.read_events(c, cursor, follow),
            ClientMsg::GetScreen { session } => self.screen(c, session),
            ClientMsg::Friction { kind, fields } => {
                // Kinds and field names from the GUI: short, printable.
                let clean = |s: &str| s.chars().filter(|c| !c.is_control()).take(200).collect::<String>();
                let kind = format!("gui_{}", clean(&kind));
                let f: Vec<(String, String)> = fields.iter().take(8).map(|(k, v)| (clean(k), clean(v))).collect();
                let refs: Vec<(&str, &str)> = f.iter().map(|(k, v)| (k.as_str(), v.as_str())).collect();
                self.event(&kind, "", &refs);
            }
            ClientMsg::IdeAnswer { session, origin, id, accept } => self.ide_answer(c, session, origin, id, accept),
            input => self.input(c, input),
        }
    }

    /// What the main loop knows of a session for a query: its folder, its Claude Code and the files it edited.
    fn seen(&self, id: &str) -> Option<queries::Seen> {
        let s = self.sessions.get(id)?;
        let claude = s.claude.as_ref();
        Some(queries::Seen {
            id: id.to_string(),
            folder: Some(haetty_proto::paths::osc7_folder(&s.info.cwd))
                .filter(|f| !f.is_empty())
                .or_else(|| s.info.pid.and_then(process_folder))
                .unwrap_or_default(),
            claude_session: claude.map(|c| c.info.claude_session.clone()).unwrap_or_default(),
            edited: claude.map(|c| c.patches().1.into_iter().map(|p| p.path).collect()).unwrap_or_default(),
            pid: s.info.pid,
        })
    }

    /// A read-only question about this machine's files (stage R3): an observe-only client gets answers only for
    /// observable sessions, and its lists only what those sessions own; the work runs on the query threads.
    fn query(&mut self, c: ClientId, role: Role, req: u32, query: haetty_proto::query::Query) {
        let Some(reply) = self.clients.get(&c).map(|cl| cl.tx.clone()) else { return };
        let refuse = |why: &str| {
            let answer = haetty_proto::query::Answer::Refused { query: query.clone(), why: why.into() };
            let _ = reply.send(DaemonMsg::Answer { req, answer });
        };
        let observe = role == Role::Observe;
        let session = match query.session() {
            Some(id) => match self.sessions.get(id) {
                None => return refuse("no session"),
                Some(s) if observe && !s.info.observable => {
                    log::warn!("client {c}: denied Query {} as Observe", query.name());
                    return refuse("not observable");
                }
                Some(_) => self.seen(id),
            },
            None => None,
        };
        let visible = observe.then(|| {
            let ids: Vec<SessionId> =
                self.sessions.iter().filter(|(_, s)| s.info.observable).map(|(id, _)| id.clone()).collect();
            ids.iter().filter_map(|id| self.seen(id)).collect()
        });
        let commands = role == Role::Control;
        self.queries.ask(queries::Job { req, query, session, visible, commands, reply });
    }

    /// Ends one process of a session (protected area, TM-1): Control with `Origin::Human` only. The daemon reads the
    /// process again: its start time must be the one asked for and it must belong to the session's tree or carry its
    /// marker; the daemon itself and the session's first program are never a target. The first request for a
    /// process sends the polite signal, a second within five seconds the forced one.
    fn end_process(&mut self, c: ClientId, req: u32, session: SessionId, origin: Origin, pid: u32, start: u64) {
        if origin != Origin::Human {
            self.denied(c, "EndProcess from a program");
            return;
        }
        let result = match self.sessions.get(&session).map(|s| s.info.pid) {
            None => Err("no such session".to_string()),
            Some(None) => Err("the session has no program".to_string()),
            Some(Some(root)) => procs::check(root, &session, pid, start, std::process::id()).and_then(|()| {
                let sig = self.ending.next(pid, start, Instant::now());
                procs::signal(pid, start, sig)
            }),
        };
        let reason = match &result {
            Ok(procs::Sig::Term) => "term",
            Ok(procs::Sig::Kill) => "kill",
            Err(_) => "refused",
        };
        self.event("process_end", &session, &[("pid", &pid.to_string()), ("result", reason)]);
        let result = result.map(|sig| match sig {
            procs::Sig::Term => EndSignal::Term,
            procs::Sig::Kill => EndSignal::Kill,
        });
        self.reply(c, DaemonMsg::ProcessEnd { req, result });
    }

    /// The person's accept or reject of an editor proposal (protected area, approved: stage P3, "accept and reject
    /// only by the person's keys"): only `Human`, never while it came from a program; it counts as the person's input.
    fn ide_answer(&mut self, c: ClientId, session: SessionId, origin: Origin, id: u64, accept: bool) {
        if origin != Origin::Human {
            self.denied(c, "IdeAnswer from a program");
            return;
        }
        let Some(s) = self.sessions.get_mut(&session) else {
            self.reply(c, DaemonMsg::NoSession { session });
            return;
        };
        if !s.ide.as_mut().is_some_and(|srv| srv.answer(id, accept)) {
            self.push_ide(&session, Some(c));
            return;
        }
        let mark_went = s.human_input();
        self.event("ide_answer", &session, &[("answer", if accept { "accept" } else { "reject" })]);
        if mark_went {
            self.event("attention", &session, &[("event", "person_input"), ("attention", "None")]);
            self.push_claude(&session);
        }
        self.push_ide(&session, None);
    }

    fn input(&mut self, c: ClientId, m: ClientMsg) {
        let (session, origin) = match &m {
            ClientMsg::Key { session, origin, .. }
            | ClientMsg::Mouse { session, origin, .. }
            | ClientMsg::Wheel { session, origin, .. }
            | ClientMsg::Paste { session, origin, .. }
            | ClientMsg::Write { session, origin, .. } => (session.clone(), Some(*origin)),
            ClientMsg::Focus { session, .. }
            | ClientMsg::Resize { session, .. }
            | ClientMsg::Scroll { session, .. }
            | ClientMsg::SetColorScheme { session, .. }
            | ClientMsg::SetTheme { session, .. } => (session.clone(), None),
            _ => return,
        };
        // A person's typing may answer a permission dialog: the mark goes at once, and the subscribers hear of it (K1).
        if origin == Some(Origin::Human) && answers(&m) {
            if let Some(s) = self.sessions.get_mut(&session).filter(|s| s.claude.as_ref().is_some_and(|c| !c.info.busy))
            {
                s.typed = true;
            }
        }
        if origin == Some(Origin::Human)
            && answers(&m)
            && self.sessions.get_mut(&session).is_some_and(|s| s.human_input())
        {
            self.event("attention", &session, &[("event", "person_input"), ("attention", "None")]);
            self.push_claude(&session);
        }
        let Some(s) = self.sessions.get_mut(&session) else {
            self.reply(c, DaemonMsg::NoSession { session });
            return;
        };
        if matches!(m, ClientMsg::Key { .. } | ClientMsg::Paste { .. }) && s.lat.key_at.is_none() {
            s.lat.key_at = Some(Instant::now());
        }
        if s.input_held() && origin.is_some_and(|o| o != Origin::Human) {
            let what = format!(
                "{} from a program while a permission dialog is open or was answered and its turn has not ended",
                msg_name(&m)
            );
            self.denied(c, &what);
            return;
        }
        let h = &s.session.handle;
        match m {
            ClientMsg::Key { key, .. } => {
                if let Some(k) = key.to_key_input() {
                    h.key(k)
                }
            }
            ClientMsg::Mouse { mouse, .. } => {
                if let Some(mi) = mouse.to_mouse_input() {
                    h.mouse(mi)
                }
            }
            ClientMsg::Wheel { lines, col, row, mods, .. } => {
                h.wheel(lines, col, row, haetty_core::Mods::from_bits_truncate(mods))
            }
            ClientMsg::Paste { text, .. } => h.paste(text.0),
            ClientMsg::Write { bytes, .. } => h.write(bytes.0),
            ClientMsg::Focus { focused, .. } => h.focus(focused),
            ClientMsg::Resize { size, .. } => {
                s.info.cols = size.cols;
                s.info.rows = size.rows;
                h.resize(size.into());
            }
            ClientMsg::Scroll { to, .. } => h.scroll(to.into()),
            ClientMsg::SetColorScheme { scheme, .. } => h.set_color_scheme(match scheme {
                0 => ColorSchemePref::Dark,
                1 => ColorSchemePref::Light,
                _ => ColorSchemePref::Unknown,
            }),
            ClientMsg::SetTheme { colors, .. } => h.set_colors(colors.into()),
            _ => {}
        }
    }

    /// A hook or status-line report for a session: update its Claude Code
    /// state and tell the subscribers when something shown changed. The
    /// payload is never logged; the event log gets the event name and the
    /// resulting attention only.
    fn claude_report(
        &mut self,
        session: Option<SessionId>,
        apply: impl FnOnce(&mut Claude, &Json) -> bool,
        json: &str,
        what: &str,
    ) {
        let Some(sid) = session else { return };
        // A Claude Code started through the proxy in a shell tab: the tab is a Claude Code tab from its first report.
        if let Some(s) = self.sessions.get_mut(&sid).filter(|s| s.proxy && s.claude.is_none()) {
            let mut cl = Claude::default();
            cl.info.via_proxy = true;
            cl.info.launch_args = Secret(s.launch_args.clone());
            s.claude = Some(cl);
            self.event("claude_started", &sid, &[("via", "proxy")]);
        }
        let Some(cl) = self.sessions.get_mut(&sid).and_then(|s| s.claude.as_mut()) else {
            log::debug!("{what} for session {sid}, which has no Claude Code integration");
            return;
        };
        let j = match Json::parse(json) {
            Ok(j) => j,
            Err(e) => {
                log::warn!("{what} for {sid}: payload is not JSON ({} bytes): {e}", json.len());
                return;
            }
        };
        let attention = cl.info.attention;
        let line = log_line(what, &j, &cl.info);
        let changed = apply(cl, &j);
        // The proxied Claude Code ended: the tab is a shell tab again (its subscribers get `ended` once).
        let ended = what == "SessionEnd" && cl.info.via_proxy;
        if ended {
            cl.info.ended = true;
        } else if !changed {
            return;
        }
        let now = cl.info.attention;
        if let Some((kind, f)) = line {
            let refs: Vec<(&str, &str)> = f.iter().map(|(k, v)| (*k, v.as_str())).collect();
            self.event(kind, &sid, &refs);
        }
        if now != attention {
            self.event("attention", &sid, &[("event", what), ("attention", &format!("{now:?}"))]);
        }
        self.push_claude(&sid);
        if ended {
            if let Some(s) = self.sessions.get_mut(&sid) {
                s.claude = None;
                s.info.claude_session.clear();
            }
            self.event("claude_ended", &sid, &[("via", "proxy")]);
        }
    }

    fn turn_of(&self, sid: &str) -> Option<(bool, u32)> {
        self.sessions.get(sid).and_then(|s| s.claude.as_ref()).map(|c| (c.info.busy, c.info.turns))
    }

    /// After a hook or status line: a prompt that started a turn empties the person's typed mark and ends a delivery;
    /// then the next message goes if the session is ready.
    fn after_report(&mut self, sid: &str, before: Option<(bool, u32)>) {
        let now = self.turn_of(sid);
        if let (Some(s), Some((busy, turns))) = (self.sessions.get_mut(sid), now) {
            let (was_busy, was_turns) = before.unwrap_or((false, 0));
            if busy && !was_busy {
                s.typed = false;
                s.delivering = false;
            }
            if turns > was_turns {
                s.delivering = false;
            }
        }
        self.deliver(sid);
    }

    fn send_message(&mut self, c: ClientId, n: messages::New) -> Result<u64, String> {
        if n.text.trim().is_empty() {
            return Err("the message is empty".into());
        }
        if n.text.len() > haetty_cc::msg::MAX_TEXT {
            return Err(format!("the message is longer than {} KiB", haetty_cc::msg::MAX_TEXT >> 10));
        }
        for sid in n.from.iter().chain(n.to.iter()) {
            if !self.sessions.contains_key(sid) {
                return Err(format!("no session {sid}"));
            }
        }
        if let Some(to) = n.to.as_deref() {
            if !self.sessions.get(to).is_some_and(|s| s.receive) {
                return Err(format!("session {to} does not receive messages"));
            }
        }
        let (from, to, ask, bytes) = (n.from.clone(), n.to.clone(), n.ask, n.text.len().to_string());
        let added = self.book.add(n, Some(c), now_ms())?;
        let id = match added {
            messages::Added::Queued(id) | messages::Added::Answered { id, .. } => id,
        };
        let ids = id.to_string();
        let from_s = from.clone().unwrap_or_else(|| "person".into());
        let to_s = to.clone().unwrap_or_else(|| "person".into());
        let kind = if ask { "ask" } else { "message" };
        let fields = [("id", ids.as_str()), ("from", from_s.as_str()), ("to", to_s.as_str()), ("kind", kind)];
        if let Some(f) = &from {
            self.event("message_sent", f, &fields);
        }
        match (&to, added) {
            (Some(t), messages::Added::Answered { ask, .. }) => {
                let a = ask.to_string();
                self.event("message_answered", t, &[("id", &ids), ("ask", &a), ("from", &from_s), ("bytes", &bytes)]);
            }
            (Some(t), _) => {
                self.event("message_queued", t, &[("id", &ids), ("from", &from_s), ("kind", kind), ("bytes", &bytes)])
            }
            (None, _) => {}
        }
        for sid in from.iter().chain(to.iter()) {
            self.marks_changed(sid);
        }
        if let Some(t) = to {
            self.deliver(&t);
        }
        Ok(id)
    }

    fn cancel_message(&mut self, id: u64, why: &str) -> Result<(), String> {
        let m = self.book.cancel(id)?;
        let ids = id.to_string();
        for sid in m.to.iter().chain(m.from.iter()) {
            self.event("message_cancelled", sid, &[("id", &ids), ("why", why)]);
            self.marks_changed(sid);
        }
        Ok(())
    }

    /// "Stop messages to this tab": the queue emptied and further messages refused, in one step; or receive again.
    fn set_receive(&mut self, sid: &str, on: bool) {
        let Some(s) = self.sessions.get_mut(sid) else { return };
        if s.receive == on {
            return;
        }
        s.receive = on;
        if !on {
            for id in self.book.queue_of(sid) {
                let _ = self.cancel_message(id, "stopped");
            }
        }
        self.event("messages_receive", sid, &[("on", if on { "1" } else { "0" })]);
        self.marks_changed(sid);
    }

    fn marks_changed(&mut self, sid: &str) {
        let Some(s) = self.sessions.get_mut(sid) else { return };
        let marks = self.book.marks(sid, s.receive);
        if let Some(cl) = s.claude.as_mut() {
            if cl.info.messages != marks {
                cl.info.messages = marks;
                self.push_claude(sid);
            }
        }
    }

    /// Delivers the session's next message (DESIGN.md §8.4, §8.6): only as program input, one paste and one Enter,
    /// only when its turn has ended and no permission question is open or answered within the turn.
    fn deliver(&mut self, sid: &str) {
        let Some(s) = self.sessions.get(sid) else { return };
        if !s.receive || s.input_held() {
            return;
        }
        let Some(m) = self.book.next_for(sid) else { return };
        let to_self = m.from.as_deref() == Some(sid);
        if haetty_cc::msg::deliverable(s.claude.as_ref().map(|c| &c.info), s.delivering, s.typed, to_self).is_err() {
            return;
        }
        let (id, text) = (m.id, haetty_cc::msg::delivery_text(m));
        let Some(s) = self.sessions.get_mut(sid) else { return };
        s.session.handle.paste(text);
        s.session.handle.write(b"\r".to_vec());
        s.delivering = true;
        self.book.delivered(id);
        self.event("message_delivered", sid, &[("id", &id.to_string())]);
        self.marks_changed(sid);
    }

    fn log_latency(&mut self, sid: &str, f: Vec<(&'static str, String)>) {
        let refs: Vec<(&str, &str)> = f.iter().map(|(k, v)| (*k, v.as_str())).collect();
        self.event("latency", sid, &refs);
    }

    fn push_claude(&self, sid: &str) {
        let Some(info) = self.sessions.get(sid).and_then(|s| s.claude.as_ref()).map(|c| &c.info) else { return };
        for c in self.clients.values() {
            if c.subs.contains_key(sid) {
                let _ = c.tx.send(DaemonMsg::Claude { session: sid.to_string(), info: Box::new(info.clone()) });
            }
        }
    }

    /// Claude Code with the integration: its arguments with haetty's
    /// `--settings` file (merged with the user's own `--settings`).
    fn claude_args(&self, id: &str, spec: &CreateSpec) -> Option<(Vec<String>, PathBuf)> {
        if !spec.claude_integration || !settings::is_claude(&spec.program) {
            return None;
        }
        let (rest, user) = settings::split_user_settings(&spec.args);
        let user = user.and_then(|v| {
            settings::load_user(&v, spec.cwd.as_deref().map(std::path::Path::new))
                .map_err(|e| log::warn!("session {id}: {e}; haetty's settings only"))
                .ok()
        });
        let exe_path = hook_exe(id)?;
        let exe = exe_path.to_string_lossy().into_owned();
        let statusline_exe = settings::shell_safe_exe(&exe_path);
        let (merged, warnings) = settings::merge(settings::ours(&exe, &statusline_exe), user);
        for w in warnings {
            log::warn!("session {id}: {w}");
        }
        let path = self.run_dir.join(format!("settings-{id}.json"));
        if let Err(e) = write_private(&path, merged.to_string().as_bytes()) {
            log::error!("session {id}: {}: {e}", path.display());
            return None;
        }
        let mut args = rest;
        args.push("--settings".into());
        args.push(path.to_string_lossy().into_owned());
        Some((args, path))
    }

    /// A shell tab with the integration: the `claude` proxy folder first on `PATH` and the session's settings file,
    /// the same hooks and status line a Claude Code tab gets (protected area, approved: stage PH, H1). A zsh started
    /// without arguments also gets haetty's startup folder, whose prompt hook keeps the proxy folder first after the
    /// person's own startup files (protected area, approved: stage PI, I1).
    fn proxy_env(&self, id: &str, spec: &CreateSpec) -> Option<(Vec<(String, String)>, PathBuf)> {
        let dir = self.proxy_dir.as_ref()?;
        if !spec.claude_integration || settings::is_claude(&spec.program) {
            return None;
        }
        let exe_path = hook_exe(id)?;
        let exe = exe_path.to_string_lossy().into_owned();
        let (ours, _) = settings::merge(settings::ours(&exe, &settings::shell_safe_exe(&exe_path)), None);
        let path = self.run_dir.join(format!("settings-{id}.json"));
        if let Err(e) = write_private(&path, ours.to_string().as_bytes()) {
            log::error!("session {id}: {}: {e}", path.display());
            return None;
        }
        let base = spec_path(&spec.env, cfg!(windows)).map(std::ffi::OsString::from);
        let base = base.or_else(|| std::env::var_os("PATH")).unwrap_or_default();
        let mut parts = vec![dir.clone()];
        parts.extend(std::env::split_paths(&base).filter(|p| p != dir));
        let joined = std::env::join_paths(parts).ok()?.to_string_lossy().into_owned();
        let mut env = vec![
            ("PATH".to_string(), joined),
            (haetty_cc::proxy::DIR_ENV.to_string(), dir.to_string_lossy().into_owned()),
            (haetty_cc::proxy::SETTINGS_ENV.to_string(), path.to_string_lossy().into_owned()),
        ];
        let own = |k: &str| {
            spec.env
                .iter()
                .find(|(n, _)| n == k)
                .map(|(_, v)| std::ffi::OsString::from(v))
                .or_else(|| std::env::var_os(k))
        };
        let hooked = spec.shell_integration && spec.args.is_empty();
        if let Some(z) = self.zsh_dir.as_ref().filter(|_| hooked && haetty_cc::shell::is_zsh(&spec.program)) {
            env.extend(haetty_cc::shell::zsh_env(z, own("ZDOTDIR")));
        } else if hooked && haetty_cc::shell::is_bash(&spec.program) {
            env.extend(haetty_cc::shell::bash_env(own("PROMPT_COMMAND").as_deref().and_then(|v| v.to_str())));
            if let Some(p) = haetty_cc::shell::msys_path(dir).filter(|_| cfg!(windows)) {
                env.push((haetty_cc::shell::POSIX_DIR_ENV.to_string(), p));
            }
        }
        Some((env, path))
    }

    /// The editor server of a Claude Code tab or a shell tab with the proxy, when `ide-integration` is on (protected
    /// area, approved: stage P3, the IDE prototype). Its lock file goes to the Claude Code config folder the session
    /// will use. Any failure: no server, the hook-based diff as before.
    fn ide_server(&self, id: &str, spec: &CreateSpec, integrated: bool) -> Option<ide::Server> {
        if !spec.ide_integration || !integrated {
            return None;
        }
        let own = |k: &str| {
            spec.env
                .iter()
                .find(|(n, _)| n == k)
                .map(|(_, v)| std::ffi::OsString::from(v))
                .or_else(|| std::env::var_os(k))
        };
        let home = own(if cfg!(windows) { "USERPROFILE" } else { "HOME" }).map(PathBuf::from);
        let dir = haetty_cc::ide::lock_dir(own("CLAUDE_CONFIG_DIR").as_deref(), home.as_deref())?;
        match ide::Server::start(&id.to_string(), &dir, self.tx.clone()) {
            Ok(s) => {
                log::info!("session {id}: editor server on 127.0.0.1:{}", s.port);
                Some(s)
            }
            Err(e) => {
                log::warn!("session {id}: no editor server: {e}");
                None
            }
        }
    }

    fn create(&mut self, c: ClientId, req: u32, spec: CreateSpec) {
        let id = self.new_id();
        let claude = self.claude_args(&id, &spec);
        let proxy = if claude.is_none() { self.proxy_env(&id, &spec) } else { None };
        let args = claude.as_ref().map_or(&spec.args, |(a, _)| a);
        let ide = self.ide_server(&id, &spec, claude.is_some() || proxy.is_some());
        let mut cmd = CommandSpec::new(&spec.program).args(args);
        if let Some(cwd) = &spec.cwd {
            cmd = cmd.cwd(cwd);
        }
        for (k, v) in &spec.env {
            cmd = cmd.env(k, v);
        }
        for (k, v) in proxy.iter().flat_map(|(e, _)| e) {
            cmd = cmd.env(k, v);
        }
        if let Some(srv) = &ide {
            let name = if claude.is_some() { haetty_cc::ide::SSE_PORT_ENV } else { haetty_cc::ide::PORT_ENV };
            cmd = cmd.env(name, srv.port.to_string());
        }
        cmd = cmd.env(product::SESSION_ENV, &id);
        // Hooks of this session must reach this instance's daemon.
        cmd = cmd.env(product::INSTANCE_ENV, product::instance());
        let mut cfg = SessionConfig::new(cmd);
        cfg.size = GridSize::from(spec.size);
        cfg.pty.conpty_dir = Some(self.conpty_dir.clone());
        cfg.scrollback_limit = spec.scrollback_limit as usize;
        cfg.program_status = spec.program_status;
        cfg.default_fg = from_rgb(spec.default_fg);
        cfg.default_bg = from_rgb(spec.default_bg);
        if let Ok(p) = <[[u8; 3]; 16]>::try_from(spec.palette.as_slice()) {
            cfg.palette = Some(p.map(from_rgb));
        }
        cfg.cursor_color = spec.cursor_color.map(from_rgb);
        if let Some(e) = haetty_core::vt::EngineKind::parse(&spec.engine) {
            cfg.engine = e;
        }
        match Session::spawn(cfg) {
            Ok(session) => {
                let info = SessionInfo {
                    id: id.clone(),
                    program: spec.program.clone(),
                    title: String::new(),
                    cwd: spec.cwd.clone().unwrap_or_default(),
                    state: SessionState::Running,
                    created_ms: now_ms(),
                    pid: session.handle.pid(),
                    cols: spec.size.cols,
                    rows: spec.size.rows,
                    args: spec.args.clone(),
                    attached: 0,
                    claude_session: String::new(),
                    attention: Attention::None,
                    busy: false,
                    turns: 0,
                    background: 0,
                    report: None,
                    observable: false,
                    scrollback: 0,
                    messages: MessageMarks::default(),
                    pty: session.handle.backend().to_string(),
                };
                let events = session.events.clone();
                let tx = self.tx.clone();
                let sid = id.clone();
                let _ = std::thread::Builder::new().name(format!("haetty-sess-{id}")).spawn(move || {
                    for e in events {
                        if tx.send(Ev::Session(sid.clone(), e)).is_err() {
                            return;
                        }
                    }
                });
                self.event("session_created", &id, &[("program", &spec.program), ("cwd", &info.cwd)]);
                log::info!("session {id}: {} (pid {:?}) in {:?}", spec.program, info.pid, spec.cwd);
                let is_proxy = proxy.is_some();
                if let Some(srv) = &ide {
                    self.event("ide_server", &id, &[("port", &srv.port.to_string())]);
                }
                let (claude, settings_file) = match (claude, proxy) {
                    (Some((_, p)), _) => (Some(Claude::default()), Some(p)),
                    (None, Some((_, p))) => (None, Some(p)),
                    (None, None) => (None, None),
                };
                self.sessions.insert(
                    id.clone(),
                    Sess {
                        session,
                        info,
                        latest: None,
                        claude,
                        settings_file,
                        proxy: is_proxy,
                        launch_args: vec![],
                        ide,
                        recent: Default::default(),
                        lat: Latency::default(),
                        receive: true,
                        typed: false,
                        delivering: false,
                        signals: Default::default(),
                        mark_turns: 0,
                    },
                );
                // A session's threads and descriptors are there now: the largest counts follow them.
                let now = self.health_sample();
                self.health.seen(&now);
                self.reply(c, DaemonMsg::Created { req, session: id });
            }
            Err(e) => {
                for p in [claude.map(|(_, p)| p), proxy.map(|(_, p)| p)].into_iter().flatten() {
                    let _ = std::fs::remove_file(p);
                }
                self.event("error", &id, &[("what", "create failed"), ("program", &spec.program)]);
                self.reply(c, DaemonMsg::CreateFailed { req, error: format!("cannot start {:?}: {e}", spec.program) })
            }
        }
    }
}

fn msg_name(m: &ClientMsg) -> &'static str {
    match m {
        ClientMsg::Hello { .. } => "Hello",
        ClientMsg::ListSessions => "ListSessions",
        ClientMsg::Create { .. } => "Create",
        ClientMsg::Attach { .. } => "Attach",
        ClientMsg::Detach { .. } => "Detach",
        ClientMsg::NextFrame { .. } => "NextFrame",
        ClientMsg::Key { .. } => "Key",
        ClientMsg::Mouse { .. } => "Mouse",
        ClientMsg::Wheel { .. } => "Wheel",
        ClientMsg::Paste { .. } => "Paste",
        ClientMsg::Write { .. } => "Write",
        ClientMsg::Focus { .. } => "Focus",
        ClientMsg::Resize { .. } => "Resize",
        ClientMsg::Scroll { .. } => "Scroll",
        ClientMsg::SetColorScheme { .. } => "SetColorScheme",
        ClientMsg::SetTheme { .. } => "SetTheme",
        ClientMsg::Close { .. } => "Close",
        ClientMsg::Hook { .. } => "Hook",
        ClientMsg::StatusLine { .. } => "StatusLine",
        ClientMsg::ClearAttention { .. } => "ClearAttention",
        ClientMsg::GetEdit { .. } => "GetEdit",
        ClientMsg::Sync => "Sync",
        ClientMsg::Friction { .. } => "Friction",
        ClientMsg::SetObservable { .. } => "SetObservable",
        ClientMsg::ReadEvents { .. } => "ReadEvents",
        ClientMsg::GetScreen { .. } => "GetScreen",
        ClientMsg::GetHealth => "GetHealth",
        ClientMsg::GetClaude { .. } => "GetClaude",
        ClientMsg::GetSessionLog { .. } => "GetSessionLog",
        ClientMsg::GetRows { .. } => "GetRows",
        ClientMsg::GetPatches { .. } => "GetPatches",
        ClientMsg::ClaudeArgs { .. } => "ClaudeArgs",
        ClientMsg::IdeAnswer { .. } => "IdeAnswer",
        ClientMsg::SendMessage { .. } => "SendMessage",
        ClientMsg::CancelMessage { .. } => "CancelMessage",
        ClientMsg::GetMessages { .. } => "GetMessages",
        ClientMsg::SetReceive { .. } => "SetReceive",
        ClientMsg::Query { .. } => "Query",
        ClientMsg::EndProcess { .. } => "EndProcess",
    }
}

/// Writes a file only this user can read (Unix mode 0600; on Windows the
/// directory is in the user's profile).
/// Rows one `GetRows` answers at most (a longer selection asks again).
const MAX_ROWS: u32 = 2000;

/// Lines kept per session for `GetSessionLog`.
const RECENT: usize = 64;

type Line = (&'static str, Vec<(&'static str, String)>);

/// The event-log line a hook report adds (stage PH, H2: the sidebar's Log section): agents starting and ending, a
/// file edited (its name only), a permission question, a turn's end, a compaction. Derived fields only: never a
/// prompt, a command or file contents.
fn log_line(what: &str, j: &Json, info: &haetty_proto::wire::ClaudeInfo) -> Option<Line> {
    let s = |path: &[&str]| j.at(path).and_then(Json::str).unwrap_or_default().to_string();
    let agent = || {
        let t = s(&["agent_type"]);
        if t.is_empty() {
            "main".to_string()
        } else {
            t
        }
    };
    let id8 = || s(&["agent_id"]).chars().take(8).collect::<String>();
    match what {
        "SubagentStart" if !s(&["agent_type"]).is_empty() => {
            Some(("agent_start", vec![("agent", agent()), ("id", id8())]))
        }
        "SubagentStop" if info.workers.iter().any(|w| w.id == s(&["agent_id"])) => {
            Some(("agent_end", vec![("agent", agent()), ("id", id8())]))
        }
        "PostToolUse" if haetty_cc::edit::is_edit_tool(&s(&["tool_name"])) => {
            Some(("edit", vec![("agent", agent()), ("file", haetty_cc::agents::target(j.get("tool_input")))]))
        }
        "PermissionRequest" => Some(("ask", vec![("agent", agent()), ("tool", s(&["tool_name"]))])),
        "Stop" => Some(("turn_end", vec![])),
        "StopFailure" => Some(("turn_failed", vec![])),
        "SessionStart" if s(&["source"]) == "compact" => Some(("compact", vec![])),
        _ => None,
    }
}

fn hook_exe(id: &str) -> Option<PathBuf> {
    let p = product::exe_path();
    if product::exe_gone(&p) {
        log::warn!("session {id}: {} is gone; the session starts without haetty's integration", p.display());
        return None;
    }
    Some(p)
}

/// `<run dir>/bin` holding `claude`: on Unix a link to this executable, on Windows `claude.cmd` calling
/// `haetty-headless claude-proxy` and `haetty.cmd` calling this executable (stage PH, H1; PW: not made without
/// `haetty-headless.exe`). Remade at each daemon start (the executable may have moved). On Unix also
/// `haetty`, a link to this executable, so a tab's `haetty` is the build that runs it (protected area, approved
/// 2026-11-19: P2).
fn proxy_folder(run_dir: &std::path::Path) -> Option<PathBuf> {
    let dir = run_dir.join("bin");
    let made = (|| -> io::Result<()> {
        std::fs::create_dir_all(&dir)?;
        let exe = product::exe_path();
        #[cfg(unix)]
        {
            for name in ["claude", product::EXE] {
                let link = dir.join(name);
                let _ = std::fs::remove_file(&link);
                std::os::unix::fs::symlink(&exe, &link)?;
            }
        }
        #[cfg(windows)]
        {
            for stale in ["claude.cmd", "haetty.cmd", "claude", product::EXE] {
                let _ = std::fs::remove_file(dir.join(stale));
            }
            let console = exe.with_file_name(haetty_cc::proxy::WINDOWS_CONSOLE_EXE);
            if !console.is_file() {
                for stale in ["claude.exe", "haetty.exe", haetty_cc::proxy::WINDOWS_TARGET_FILE] {
                    let _ = std::fs::remove_file(dir.join(stale));
                }
                return Err(io::Error::new(io::ErrorKind::NotFound, format!("{} is missing", console.display())));
            }
            std::fs::write(dir.join(haetty_cc::proxy::WINDOWS_TARGET_FILE), exe.display().to_string())?;
            for name in ["claude.exe", "haetty.exe"] {
                place_console(&console, &dir.join(name), |a, b| std::fs::hard_link(a, b))?;
            }
        }
        Ok(())
    })();
    match made {
        Ok(()) => Some(dir),
        Err(e) => {
            log::warn!("claude proxy folder {}: {e}", dir.display());
            None
        }
    }
}

/// Windows: `dst` becomes the console program `src`, a hard link where the volume allows one, else a copy. A `dst`
/// with the same bytes stays (a proxied claude of an earlier daemon may be running it, and a running file cannot be
/// removed); a different one in use stays too, with a warning.
#[cfg(any(windows, test))]
fn place_console(
    src: &std::path::Path,
    dst: &std::path::Path,
    link: impl Fn(&std::path::Path, &std::path::Path) -> io::Result<()>,
) -> io::Result<()> {
    if dst.is_file() {
        if std::fs::read(dst).ok() == std::fs::read(src).ok() {
            return Ok(());
        }
        if let Err(e) = std::fs::remove_file(dst) {
            log::warn!("{}: kept, cannot be replaced: {e}", dst.display());
            return Ok(());
        }
    }
    if let Err(e) = link(src, dst) {
        log::info!("{}: no hard link ({e}): a copy", dst.display());
        std::fs::copy(src, dst)?;
    }
    Ok(())
}

fn zsh_folder(run_dir: &std::path::Path) -> Option<PathBuf> {
    if cfg!(windows) {
        return None;
    }
    haetty_cc::shell::write_zsh(run_dir)
        .map_err(|e| log::warn!("zsh startup folder in {}: {e}", run_dir.display()))
        .ok()
}

/// A tab's own `PATH` among the variables its spec carries: on Windows by the name in any case (cmd, PowerShell and
/// Explorer hand their children `Path`), elsewhere by its exact bytes.
fn spec_path(env: &[(String, String)], windows: bool) -> Option<&str> {
    let named = |k: &str| if windows { k.eq_ignore_ascii_case("PATH") } else { k == "PATH" };
    env.iter().find(|(k, _)| named(k)).map(|(_, v)| v.as_str())
}

fn write_private(path: &std::path::Path, bytes: &[u8]) -> io::Result<()> {
    use std::io::Write;
    let mut o = std::fs::OpenOptions::new();
    o.write(true).create(true).truncate(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        o.mode(0o600);
    }
    o.open(path)?.write_all(bytes)?;
    #[cfg(windows)]
    if let Err(e) = haetty_proto::transport::owner_only(path) {
        log::warn!("{}: not made private to this user: {e}", path.display());
    }
    Ok(())
}

#[cfg(test)]
mod proxy_folder_tests {
    use super::*;

    #[test]
    fn a_tab_s_own_path_is_found_by_its_name_in_any_case_on_windows_only() {
        let env = |k: &str| vec![("HOME".to_string(), "/h".to_string()), (k.to_string(), "/own".to_string())];
        for name in ["Path", "path", "PATH"] {
            assert_eq!(spec_path(&env(name), true), Some("/own"), "{name} on Windows");
        }
        assert_eq!(spec_path(&env("PATH"), false), Some("/own"));
        assert_eq!(spec_path(&env("Path"), false), None, "elsewhere `Path` is another variable");
        assert_eq!(spec_path(&env("PATHX"), true), None);
    }

    #[test]
    fn the_console_program_is_linked_or_copied_and_a_same_one_stays() {
        let dir = haetty_testkit::run_dir("proxy-console");
        let (src, dst) = (dir.join("haetty-headless.exe"), dir.join("claude.exe"));
        std::fs::write(&src, b"console program v2").unwrap();
        place_console(&src, &dst, |_, _| Err(io::Error::other("no hard links on this volume"))).unwrap();
        assert_eq!(std::fs::read(&dst).unwrap(), b"console program v2", "a copy when no link can be made");
        std::fs::write(&dst, b"console program v1").unwrap();
        place_console(&src, &dst, |a, b| std::fs::hard_link(a, b)).unwrap();
        assert_eq!(std::fs::read(&dst).unwrap(), b"console program v2", "an older one is replaced");
        place_console(&src, &dst, |_, _| panic!("a file with the same bytes is not made again")).unwrap();
        haetty_testkit::remove_dir_all(&dir);
    }
}
