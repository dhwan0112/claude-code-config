mod corrections;
mod health;
mod ide;
mod log_file;
mod messages;
mod procs;
mod queries;
pub mod tailnet;

pub use messages::{HostPolicy, Policy};

use std::collections::{BTreeSet, HashMap};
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
    pub run_dir: PathBuf,
    pub idle_exit: Option<Duration>,
    pub health_every: Duration,
}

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

struct Outgoing {
    host: String,
    from: Option<SessionId>,
    from_name: String,
    to: Option<String>,
    ask: bool,
    text: String,
}

enum Ev {
    Hello(ClientId, Role, String, Via, Sender<DaemonMsg>),
    Msg(ClientId, ClientMsg),
    Gone(ClientId),
    Session(SessionId, SessionEvent),
    Ide(SessionId, ide::IdeEv),
}

const MAX_HELD: usize = 8;
const MAX_BY: usize = 64;

struct Held {
    spec: CreateSpec,
    by: String,
}

struct Launched {
    session: Session,
    claude: Option<Claude>,
    settings_file: Option<PathBuf>,
    proxy: bool,
    ide: Option<ide::Server>,
}

struct Slot(Option<Session>);

impl Slot {
    fn live(&self) -> Option<&Session> {
        self.0.as_ref()
    }
}

impl std::ops::Deref for Slot {
    type Target = Session;

    fn deref(&self) -> &Session {
        self.0.as_ref().expect("a held session has no program; Daemon::message stops its input")
    }
}

struct Sess {
    session: Slot,
    held: Option<Held>,
    info: SessionInfo,
    latest: Option<Arc<Snapshot>>,
    claude: Option<Claude>,
    settings_file: Option<PathBuf>,
    proxy: bool,
    launch_args: Vec<String>,
    ide: Option<ide::Server>,
    recent: std::collections::VecDeque<LogEvent>,
    lat: Latency,
    receive: bool,
    typed: bool,
    delivering: bool,
    depth: u8,
    arriving: u8,
    hook_mode: Option<String>,
    spawn_args: Vec<String>,
    signals: haetty_cc::correct::Signals,
    mark_turns: u32,
}

#[derive(Default)]
struct Latency {
    key_at: Option<Instant>,
    samples_us: Vec<u32>,
    over: u32,
    last_slow: Option<Instant>,
    last_summary: Option<Instant>,
}

const LATENCY_BUDGET: Duration = Duration::from_millis(16);
const KEY_WINDOW: Duration = Duration::from_secs(2);
const MAX_SAMPLES: usize = 20_000;
const SUMMARY_EVERY: Duration = Duration::from_secs(600);

impl Latency {
    fn start(&mut self, now: Instant) {
        if self.key_at.is_none_or(|t| now.saturating_duration_since(t) > KEY_WINDOW) {
            self.key_at = Some(now);
        }
    }

    fn screen_changed(&mut self, now: Instant) -> Option<Duration> {
        let d = now.saturating_duration_since(self.key_at.take()?);
        if d > KEY_WINDOW {
            return None;
        }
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

fn starts_clock(m: &ClientMsg) -> bool {
    match m {
        ClientMsg::Key { .. } => answers(m),
        ClientMsg::Paste { .. } => true,
        _ => false,
    }
}

fn answers(m: &ClientMsg) -> bool {
    use haetty_core::{Key, KeyAction, MouseAction, MouseButton};
    match m {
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
    fn snapshot(&self) -> Option<Snapshot> {
        self.session.live().and_then(|l| l.handle.snapshot())
    }

    fn input_held(&self) -> bool {
        self.claude.as_ref().is_some_and(Claude::input_held)
    }

    fn bypass(&self) -> bool {
        let args = if self.launch_args.is_empty() { &self.spawn_args } else { &self.launch_args };
        haetty_cc::msg::bypass(self.hook_mode.as_deref(), args)
    }

    fn human_input(&mut self) -> bool {
        self.claude.as_mut().is_some_and(|c| c.human_input(now_ms()))
    }

    fn drop_settings_file(&mut self) {
        if let Some(p) = self.settings_file.take() {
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
    follows: bool,
    via: Via,
}

pub fn run(cfg: Config) -> io::Result<()> {
    run_with(cfg, None)
}

pub fn run_with(cfg: Config, settings: Option<tailnet::Provider>) -> io::Result<()> {
    run_full(cfg, settings, None)
}

pub fn run_full(cfg: Config, settings: Option<tailnet::Provider>, policy: Option<Policy>) -> io::Result<()> {
    let listener = Listener::bind(&cfg.endpoint)?;
    std::fs::create_dir_all(&cfg.state_dir)?;
    let log = EventLog::open(&cfg.state_dir.join("events.log"))?;
    install_panic_log(cfg.state_dir.join("events.log"));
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
        policy,
        relays: Vec::new(),
        stops: messages::load_stops(&cfg.state_dir.join(messages::STOPS_FILE)),
        stops_path: cfg.state_dir.join(messages::STOPS_FILE),
        hourly: messages::load_hours(&cfg.state_dir.join(messages::HOURS_FILE), now_ms()),
        hours_path: cfg.state_dir.join(messages::HOURS_FILE),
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

pub fn spawn(cfg: Config) -> std::thread::JoinHandle<io::Result<()>> {
    std::thread::spawn(move || run(cfg))
}

pub fn spawn_with(cfg: Config, settings: Option<tailnet::Provider>) -> std::thread::JoinHandle<io::Result<()>> {
    std::thread::spawn(move || run_with(cfg, settings))
}

pub fn spawn_full(
    cfg: Config,
    settings: Option<tailnet::Provider>,
    policy: Option<Policy>,
) -> std::thread::JoinHandle<io::Result<()>> {
    std::thread::spawn(move || run_full(cfg, settings, policy))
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
    if matches!(role, Role::Report | Role::Task) && via.is_remote() {
        if let Some(d) = &door {
            d.refused("report");
        }
        let _ = write_msg(
            &mut s,
            &DaemonMsg::Refused { reason: format!("{role:?} is not accepted through {}", via.way()) },
        );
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
    observed: HashMap<SessionId, Vec<(u64, u64)>>,
    counter: u64,
    run_dir: PathBuf,
    proxy_dir: Option<PathBuf>,
    zsh_dir: Option<PathBuf>,
    health: health::Health,
    health_every: Duration,
    next_health: Instant,
    book: messages::Book,
    queries: queries::Pool,
    ending: procs::Escalation,
    tailnet: Option<tailnet::Handle>,
    policy: Option<Policy>,
    relays: Vec<(String, ClientId)>,
    stops: BTreeSet<String>,
    stops_path: PathBuf,
    hourly: messages::Hours,
    hours_path: PathBuf,
}

impl Daemon {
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
                        idle_since = Instant::now();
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

    fn occupied(&self) -> bool {
        !self.sessions.is_empty()
            || !self.clients.is_empty()
            || self.tailnet.as_ref().is_some_and(tailnet::Handle::wanted)
    }

    fn health_sample(&self) -> HealthSample {
        health::sample(self.sessions.len() as u32, self.clients.len() as u32)
    }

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

    fn event(&mut self, kind: &str, session: &str, fields: &[(&str, &str)]) {
        let e = self.log.write(kind, session, fields);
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
            s.latest = s.snapshot().map(Arc::new);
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
                self.relay_gone(id);
            }
            Ev::Msg(id, m) => self.message(id, m),
            Ev::Session(sid, e) => self.session_event(sid, e),
            Ev::Ide(sid, e) => self.ide_event(sid, e),
        }
    }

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
                if let Some(snap) = s.snapshot() {
                    s.info.title.clone_from(&snap.title);
                    if !snap.pwd.is_empty() {
                        s.info.cwd.clone_from(&snap.pwd);
                    }
                    if s.latest.as_ref().is_none_or(|l| l.seq != snap.seq) {
                        slow = s.lat.screen_changed(Instant::now());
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
        let allowed = match (&m, role) {
            (ClientMsg::Hello { .. }, _) => false,
            (ClientMsg::Hook { .. } | ClientMsg::StatusLine { .. } | ClientMsg::ClaudeArgs { .. }, Role::Report) => {
                true
            }
            (ClientMsg::Hook { .. } | ClientMsg::StatusLine { .. } | ClientMsg::ClaudeArgs { .. }, _) => false,
            (ClientMsg::Sync, _) => true,
            (_, Role::Report) => false,
            (ClientMsg::CreateHeld { .. }, Role::Task) => true,
            (_, Role::Task) => false,
            (ClientMsg::ReadEvents { .. } | ClientMsg::GetScreen { .. }, Role::Observe) => true,
            (ClientMsg::ReadEvents { .. } | ClientMsg::GetScreen { .. }, _) => false,
            (
                ClientMsg::ListSessions
                | ClientMsg::GetHealth
                | ClientMsg::GetClaude { .. }
                | ClientMsg::GetSessionLog { .. }
                | ClientMsg::GetRows { .. }
                | ClientMsg::GetPatches { .. }
                | ClientMsg::Query { .. }
                | ClientMsg::GetMessages { .. }
                | ClientMsg::Attach { .. }
                | ClientMsg::Detach { .. }
                | ClientMsg::NextFrame { .. },
                _,
            ) => true,
            (_, Role::Observe) => false,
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
            ClientMsg::CreateHeld { req, mut spec, by } => {
                if self.clients.get(&c).is_some_and(|cl| cl.role == Role::Task) {
                    spec.env = haetty_proto::bridge::environment();
                }
                self.create_held(c, req, spec, by)
            }
            ClientMsg::StartHeld { session, origin } => self.start_held(c, session, origin),
            ClientMsg::Attach { session } => {
                let Some(s) = self.sessions.get_mut(&session) else {
                    self.reply(c, DaemonMsg::NoSession { session });
                    return;
                };
                if s.latest.is_none() {
                    s.latest = s.snapshot().map(Arc::new);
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
            ClientMsg::Close { session } => self.drop_session(&session),
            ClientMsg::Hook { session, event, json, ts_ms, snapshot } => {
                if let Some(sid) = session.as_deref() {
                    self.note_mode(sid, &json.0);
                }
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
            ClientMsg::SendMessage { req, from, from_name, to, ask, text, host, depth } => {
                let result = match host {
                    None => self.send_message(
                        c,
                        messages::New { from, from_name, to, ask, text: text.0, depth: 0, remote: None },
                    ),
                    Some(h) if self.is_relay(c, &h) => self.receive_remote(&h, from_name, to, ask, depth, text.0),
                    Some(_) if depth != 0 => {
                        Err("a message that claims a depth comes only from the relay of its host".to_string())
                    }
                    Some(h) => self.send_out(c, Outgoing { host: h, from, from_name, to, ask, text: text.0 }),
                };
                self.reply(c, DaemonMsg::MessageResult { req, result });
            }
            ClientMsg::Relay { host, on } => self.set_relay(c, host, on),
            ClientMsg::RelayResult { id, result } => self.relay_result(c, id, result),
            ClientMsg::CancelMessage { req, id } => {
                let result = match self.book.get(id).map(|m| m.state) {
                    None => Err(format!("no message {id}")),
                    Some(_) => self.cancel_message(id, "cancel").map(|_| id),
                };
                self.reply(c, DaemonMsg::MessageResult { req, result });
            }
            ClientMsg::SetReceive { session: Some(session), host: None, on } => self.set_receive(&session, on),
            ClientMsg::SetReceive { session: None, host: Some(_), .. }
                if self.clients.get(&c).is_some_and(|cl| cl.via.is_remote()) =>
            {
                self.denied(c, "SetReceive of a host from another machine")
            }
            ClientMsg::SetReceive { session: None, host: Some(host), on } => self.set_receive_host(&host, on),
            ClientMsg::SetReceive { .. } => self.denied(c, "SetReceive names a session or a host, not both"),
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
                    let rows =
                        s.session.live().and_then(|l| l.handle.rows(from, count.min(MAX_ROWS))).unwrap_or_default();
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
                let clean = |s: &str| s.chars().filter(|c| !c.is_control()).take(200).collect::<String>();
                let kind = format!("gui_{}", clean(&kind));
                let f: Vec<(String, String)> = fields.iter().take(8).map(|(k, v)| (clean(k), clean(v))).collect();
                let refs: Vec<(&str, &str)> = f.iter().map(|(k, v)| (k.as_str(), v.as_str())).collect();
                self.event(&kind, "", &refs);
            }
            ClientMsg::IdeAnswer { session, origin, id, accept } => self.ide_answer(c, session, origin, id, accept),
            input => {
                let held = held_target(&input)
                    .filter(|id| self.sessions.get(*id).is_some_and(|s| s.held.is_some() || s.session.live().is_none()))
                    .map(str::to_owned);
                match held {
                    Some(id) => self.held_input(c, &id, input),
                    None => self.input(c, input),
                }
            }
        }
    }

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
        if starts_clock(&m) {
            s.lat.start(Instant::now());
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

    fn claude_report(
        &mut self,
        session: Option<SessionId>,
        apply: impl FnOnce(&mut Claude, &Json) -> bool,
        json: &str,
        what: &str,
    ) {
        let Some(sid) = session else { return };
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

    fn after_report(&mut self, sid: &str, before: Option<(bool, u32)>) {
        let now = self.turn_of(sid);
        if let (Some(s), Some((busy, turns))) = (self.sessions.get_mut(sid), now) {
            let (was_busy, was_turns) = before.unwrap_or((false, 0));
            if busy && !was_busy {
                if s.delivering {
                    s.depth = s.arriving;
                } else if s.typed {
                    s.depth = 0;
                }
                s.typed = false;
                s.delivering = false;
            }
            if turns > was_turns {
                s.delivering = false;
            }
        }
        self.deliver(sid);
    }

    fn send_message(&mut self, c: ClientId, mut n: messages::New) -> Result<u64, String> {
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
        n.depth =
            haetty_cc::msg::sent_depth(from.as_deref().and_then(|f| self.sessions.get(f)).map(|s| s.depth), false);
        let depth = n.depth;
        let added = self.book.add(n, Some(c), now_ms())?;
        let id = match added {
            messages::Added::Queued(id) | messages::Added::Answered { id, .. } => id,
        };
        if let messages::Added::Answered { ask, .. } = added {
            self.raise_asker_depth(ask, depth);
        }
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

    fn policy_of(&self, host: &str) -> HostPolicy {
        self.policy.as_ref().map(|p| p(host)).unwrap_or_default()
    }

    fn is_relay(&self, c: ClientId, host: &str) -> bool {
        self.relays.iter().any(|(h, id)| *id == c && h == host)
    }

    fn set_relay(&mut self, c: ClientId, host: String, on: bool) {
        if !haetty_cc::msg::valid_name(&host) {
            self.denied(c, "Relay names a host with letters, digits and . _ @ - only");
            return;
        }
        let was = self.is_relay(c, &host);
        if on && !was {
            if self.relays.iter().any(|(h, _)| *h == host) {
                log::warn!("relay {host}: a second client asked to relay a host that is relayed; refused");
                self.event("relay_refused", "", &[("host", &host), ("why", "taken")]);
                self.denied(c, haetty_cc::msg::RELAY_TAKEN);
                return;
            }
            if self.relays.iter().any(|(_, id)| *id == c) {
                log::warn!("relay {host}: a client that relays another host asked for a second; refused");
                self.event("relay_refused", "", &[("host", &host), ("why", "one_name")]);
                self.denied(c, "a client relays one host");
                return;
            }
            self.relays.push((host.clone(), c));
            self.event("relay", "", &[("host", &host), ("on", "1")]);
        } else if !on && was {
            self.relays.retain(|(h, id)| !(*id == c && *h == host));
            self.event("relay", "", &[("host", &host), ("on", "0")]);
            self.relay_lost(&host);
        }
    }

    fn relay_gone(&mut self, c: ClientId) {
        let hosts: Vec<String> = self.relays.iter().filter(|(_, id)| *id == c).map(|(h, _)| h.clone()).collect();
        self.relays.retain(|(_, id)| *id != c);
        for h in hosts {
            self.event("relay", "", &[("host", &h), ("on", "0")]);
            self.relay_lost(&h);
        }
    }

    fn relay_lost(&mut self, host: &str) {
        if self.relays.iter().any(|(h, _)| h == host) {
            return;
        }
        let why = haetty_cc::msg::link_dropped(host);
        for m in self.book.lose_host(host, &why) {
            let ids = m.id.to_string();
            for sid in m.from.iter() {
                self.event("message_cancelled", sid, &[("id", &ids), ("why", "link_dropped")]);
                self.marks_changed(sid);
            }
        }
    }

    fn raise_asker_depth(&mut self, ask: u64, arriving: u8) {
        let asker = self.book.get(ask).and_then(|m| m.from.clone());
        if let Some(s) = asker.and_then(|a| self.sessions.get_mut(&a)) {
            s.depth = s.depth.max(arriving);
        }
    }

    fn send_out(&mut self, c: ClientId, out: Outgoing) -> Result<u64, String> {
        let Outgoing { host, from, from_name, to, ask, text } = out;
        let tab = to.filter(|t| !t.is_empty()).ok_or_else(|| format!("name a tab after {host}:"))?;
        if text.trim().is_empty() {
            return Err("the message is empty".into());
        }
        if text.len() > haetty_cc::msg::MAX_TEXT {
            return Err(format!("the message is longer than {} KiB", haetty_cc::msg::MAX_TEXT >> 10));
        }
        if let Some(f) = from.as_deref().filter(|f| !self.sessions.contains_key(*f)) {
            return Err(format!("no session {f}"));
        }
        if !self.policy_of(&host).mode.sends() {
            return Err(format!("messages to {host} are off here (ssh-host.{host}.messages = send or both)"));
        }
        let Some(&(_, relay)) = self.relays.iter().find(|(h, _)| *h == host) else {
            return Err(format!("{host}: not connected (no window holds its link)"));
        };
        let depth =
            haetty_cc::msg::sent_depth(from.as_deref().and_then(|f| self.sessions.get(f)).map(|s| s.depth), true);
        let bytes = text.len().to_string();
        let mark = haetty_proto::wire::RemoteMark { host: host.clone(), tab, out: true, note: String::new() };
        let n = messages::New { from: from.clone(), from_name, to: None, ask, text, depth, remote: Some(mark) };
        let messages::Added::Queued(id) = self.book.add(n, Some(c), now_ms())? else {
            return Err("an outgoing message cannot answer".into());
        };
        let ids = id.to_string();
        let kind = if ask { "ask" } else { "message" };
        if let Some(f) = &from {
            self.event("message_sent", f, &[("id", &ids), ("to_host", &host), ("kind", kind), ("bytes", &bytes)]);
            self.marks_changed(f);
        }
        let out = self.book.get(id).cloned();
        let sent = out
            .zip(self.clients.get(&relay))
            .is_some_and(|(m, cl)| cl.tx.send(DaemonMsg::Outgoing(Box::new(m))).is_ok());
        if !sent {
            let _ = self.book.relayed(id, &host, Err(format!("{host}: not connected (no window holds its link)")));
        }
        Ok(id)
    }

    fn relay_result(&mut self, c: ClientId, id: u64, result: Result<u64, String>) {
        let Some(host) = self.book.get(id).and_then(|m| m.remote.as_ref()).map(|r| r.host.clone()) else {
            self.denied(c, "RelayResult for a message that is not outgoing");
            return;
        };
        if !self.is_relay(c, &host) {
            self.denied(c, "RelayResult from a client that does not relay that host");
            return;
        }
        let ok = result.is_ok();
        let Ok(m) = self.book.relayed(id, &host, result) else { return };
        let ids = id.to_string();
        for sid in m.from.iter() {
            self.event("message_relayed", sid, &[("id", &ids), ("host", &host), ("ok", if ok { "1" } else { "0" })]);
            self.marks_changed(sid);
        }
    }

    fn note_mode(&mut self, sid: &str, json: &str) {
        if !json.contains("\"permission_mode\"") {
            return;
        }
        let Some(mode) = haetty_cc::msg::permission_mode(json) else { return };
        if let Some(s) = self.sessions.get_mut(sid).filter(|s| s.hook_mode.as_deref() != Some(mode.as_str())) {
            s.hook_mode = Some(mode);
        }
    }

    fn remote_refusal(&self, host: &str, sid: &str) -> Result<(), (&'static str, String)> {
        let policy = self.policy_of(host);
        if !policy.mode.receives() {
            return Err((
                "off",
                format!("messages from {host} are off here (ssh-host.{host}.messages = receive or both)"),
            ));
        }
        if self.stops.contains(host) {
            return Err(("stopped", format!("messages from {host} are stopped here")));
        }
        let Some(s) = self.sessions.get(sid) else { return Err(("gone", format!("no session {sid}"))) };
        if !s.receive {
            return Err(("tab_stopped", format!("session {sid} does not receive messages")));
        }
        if s.bypass() && !policy.bypass {
            return Err((
                "bypass",
                format!(
                    "session {sid} runs without permission questions; messages from {host} reach it only with \
                     ssh-host.{host}.messages-bypass = yes"
                ),
            ));
        }
        Ok(())
    }

    fn receive_remote(
        &mut self,
        host: &str,
        tab: String,
        to: Option<String>,
        _ask: bool,
        depth: u8,
        text: String,
    ) -> Result<u64, String> {
        let to = to.filter(|t| !t.is_empty()).ok_or_else(|| "name a tab to receive the message".to_string())?;
        self.remote_refusal(host, &to).map_err(|(_, why)| why)?;
        let text = haetty_cc::msg::remote_text(&text)?;
        let depth = haetty_cc::msg::arrival_depth(depth)?;
        if let Err(wait_ms) =
            self.hourly.entry(host.to_string()).or_default().admit(now_ms(), haetty_cc::msg::REMOTE_PER_HOUR)
        {
            return Err(format!(
                "more than {} messages from {host} in an hour; the next is taken in {} min",
                haetty_cc::msg::REMOTE_PER_HOUR,
                wait_ms.div_ceil(60_000)
            ));
        }
        messages::save_hours(&self.hours_path, &self.hourly);
        let tab = if haetty_cc::msg::usable_tab(&tab) { tab } else { String::new() };
        let label = haetty_cc::msg::remote_label(host, &tab);
        let bytes = text.len();
        let mark = haetty_proto::wire::RemoteMark { host: host.to_string(), tab, out: false, note: String::new() };
        let n = messages::New {
            from: None,
            from_name: label.clone(),
            to: Some(to.clone()),
            ask: false,
            text,
            depth,
            remote: Some(mark),
        };
        let added = self.book.add(n, None, now_ms())?;
        let id = match added {
            messages::Added::Queued(id) | messages::Added::Answered { id, .. } => id,
        };
        if let messages::Added::Answered { ask, .. } = added {
            self.raise_asker_depth(ask, depth);
        }
        let (ids, bytes, depth_s) = (id.to_string(), bytes.to_string(), depth.to_string());
        match added {
            messages::Added::Answered { ask, .. } => {
                let a = ask.to_string();
                self.event(
                    "message_answered",
                    &to,
                    &[("id", &ids), ("ask", &a), ("from", &label), ("bytes", &bytes), ("depth", &depth_s)],
                );
            }
            messages::Added::Queued(_) => self.event(
                "message_queued",
                &to,
                &[("id", &ids), ("from", &label), ("kind", "remote"), ("bytes", &bytes), ("depth", &depth_s)],
            ),
        }
        self.marks_changed(&to);
        self.deliver(&to);
        Ok(id)
    }

    fn set_receive_host(&mut self, host: &str, on: bool) {
        if !haetty_cc::msg::valid_name(host) {
            return;
        }
        let changed = if on { self.stops.remove(host) } else { self.stops.insert(host.to_string()) };
        if !changed {
            return;
        }
        if on {
            if self.hourly.remove(host).is_some() {
                messages::save_hours(&self.hours_path, &self.hourly);
            }
        } else {
            for id in self.book.queued_from(host) {
                let _ = self.cancel_message(id, "stopped");
            }
        }
        messages::save_stops(&self.stops_path, &self.stops);
        self.event("messages_host", "", &[("host", host), ("on", if on { "1" } else { "0" })]);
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

    fn deliver(&mut self, sid: &str) {
        loop {
            let Some(s) = self.sessions.get(sid) else { return };
            if !s.receive || s.input_held() || s.held.is_some() || s.session.live().is_none() {
                return;
            }
            let Some(m) = self.book.next_for(sid) else { return };
            if let Some(host) = m.remote.as_ref().filter(|r| !r.out).map(|r| r.host.clone()) {
                if let Err((key, _)) = self.remote_refusal(&host, sid) {
                    let id = m.id;
                    let _ = self.cancel_message(id, key);
                    continue;
                }
            }
            let Some(m) = self.book.next_for(sid) else { return };
            let to_self = m.from.as_deref() == Some(sid);
            if haetty_cc::msg::deliverable(s.claude.as_ref().map(|c| &c.info), s.delivering, s.typed, to_self).is_err()
            {
                return;
            }
            let (id, text, depth) = (m.id, haetty_cc::msg::delivery_text(m), m.depth);
            let remote = m.remote.as_ref().filter(|r| !r.out).map(|_| {
                (
                    haetty_cc::msg::sender(m),
                    haetty_cc::msg::size_label(haetty_cc::msg::clean(m.text.0.trim_end()).len()),
                )
            });
            let Some(s) = self.sessions.get_mut(sid) else { return };
            s.arriving = depth;
            s.session.handle.paste(text);
            s.session.handle.write(b"\r".to_vec());
            s.delivering = true;
            self.book.delivered(id);
            let ids = id.to_string();
            match remote {
                Some((from, size)) => self.event(
                    "message_delivered",
                    sid,
                    &[("id", &ids), ("from", &from), ("size", &size), ("depth", &depth.to_string())],
                ),
                None => self.event("message_delivered", sid, &[("id", &ids)]),
            }
            self.marks_changed(sid);
            return;
        }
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
        Some((settings::ours_first(&path, rest), path))
    }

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

    fn launch(&mut self, id: &str, spec: &CreateSpec, announce: bool) -> Result<Launched, String> {
        let claude = self.claude_args(id, spec);
        let proxy = if claude.is_none() { self.proxy_env(id, spec) } else { None };
        let args = claude.as_ref().map_or(&spec.args, |(a, _)| a);
        let ide = self.ide_server(id, spec, claude.is_some() || proxy.is_some());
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
        cmd = cmd.env(product::SESSION_ENV, id);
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
                let events = session.events.clone();
                let tx = self.tx.clone();
                let sid = id.to_string();
                let _ = std::thread::Builder::new().name(format!("haetty-sess-{id}")).spawn(move || {
                    for e in events {
                        if tx.send(Ev::Session(sid.clone(), e)).is_err() {
                            return;
                        }
                    }
                });
                if announce {
                    self.event(
                        "session_created",
                        id,
                        &[("program", &spec.program), ("cwd", spec.cwd.as_deref().unwrap_or_default())],
                    );
                }
                log::info!("session {id}: {} (pid {:?}) in {:?}", spec.program, session.handle.pid(), spec.cwd);
                let is_proxy = proxy.is_some();
                if let Some(srv) = &ide {
                    self.event("ide_server", id, &[("port", &srv.port.to_string())]);
                }
                let (claude, settings_file) = match (claude, proxy) {
                    (Some((_, p)), _) => (Some(Claude::default()), Some(p)),
                    (None, Some((_, p))) => (None, Some(p)),
                    (None, None) => (None, None),
                };
                Ok(Launched { session, claude, settings_file, proxy: is_proxy, ide })
            }
            Err(e) => {
                for p in [claude.map(|(_, p)| p), proxy.map(|(_, p)| p)].into_iter().flatten() {
                    let _ = std::fs::remove_file(p);
                }
                self.event("error", id, &[("what", "create failed"), ("program", &spec.program)]);
                Err(format!("cannot start {:?}: {e}", spec.program))
            }
        }
    }

    fn new_sess(slot: Slot, info: SessionInfo, spec: &CreateSpec) -> Sess {
        Sess {
            session: slot,
            held: None,
            info,
            latest: None,
            claude: None,
            settings_file: None,
            proxy: false,
            launch_args: vec![],
            ide: None,
            recent: Default::default(),
            lat: Latency::default(),
            receive: true,
            typed: false,
            delivering: false,
            depth: 0,
            arriving: 0,
            hook_mode: None,
            spawn_args: spec.args.clone(),
            signals: Default::default(),
            mark_turns: 0,
        }
    }

    fn new_info(id: &str, spec: &CreateSpec, state: SessionState, pid: Option<u32>, pty: String) -> SessionInfo {
        SessionInfo {
            id: id.to_string(),
            program: spec.program.clone(),
            title: String::new(),
            cwd: spec.cwd.clone().unwrap_or_default(),
            state,
            created_ms: now_ms(),
            pid,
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
            pty,
        }
    }

    fn inherited_depth(&self, spec: &CreateSpec) -> u8 {
        spec.env
            .iter()
            .find(|(k, _)| k == haetty_cc::msg::COORDINATOR_ENV)
            .and_then(|(_, v)| self.sessions.get(v))
            .map_or(0, |s| s.depth)
    }

    fn create(&mut self, c: ClientId, req: u32, spec: CreateSpec) {
        let id = self.new_id();
        let depth = self.inherited_depth(&spec);
        match self.launch(&id, &spec, true) {
            Ok(l) => {
                let info = Self::new_info(
                    &id,
                    &spec,
                    SessionState::Running,
                    l.session.handle.pid(),
                    l.session.handle.backend().to_string(),
                );
                let mut sess = Self::new_sess(Slot(Some(l.session)), info, &spec);
                sess.depth = depth;
                sess.claude = l.claude;
                sess.settings_file = l.settings_file;
                sess.proxy = l.proxy;
                sess.ide = l.ide;
                self.sessions.insert(id.clone(), sess);
                let now = self.health_sample();
                self.health.seen(&now);
                self.reply(c, DaemonMsg::Created { req, session: id });
            }
            Err(error) => self.reply(c, DaemonMsg::CreateFailed { req, error }),
        }
    }

    fn create_held(&mut self, c: ClientId, req: u32, spec: CreateSpec, by: String) {
        let by: String = by.chars().filter(|ch| !ch.is_control()).take(MAX_BY).collect();
        let waiting = self.sessions.values().filter(|s| s.held.is_some()).count();
        if waiting >= MAX_HELD {
            let error = format!("{waiting} sessions already wait to be started");
            self.reply(c, DaemonMsg::CreateFailed { req, error });
            return;
        }
        let id = self.new_id();
        let info = Self::new_info(&id, &spec, SessionState::Held, None, String::new());
        let mut sess = Self::new_sess(Slot(None), info, &spec);
        sess.depth = self.inherited_depth(&spec);
        sess.held = Some(Held { spec: spec.clone(), by: by.clone() });
        self.sessions.insert(id.clone(), sess);
        self.event(
            "session_created",
            &id,
            &[("program", &spec.program), ("cwd", spec.cwd.as_deref().unwrap_or_default())],
        );
        self.event("session_held", &id, &[("by", &by)]);
        let now = self.health_sample();
        self.health.seen(&now);
        self.reply(c, DaemonMsg::Created { req, session: id });
    }

    fn drop_session(&mut self, session: &str) {
        for id in self.book.waiting_for(session) {
            let _ = self.cancel_message(id, "closed");
        }
        if let Some(mut s) = self.sessions.remove(session) {
            s.drop_settings_file();
            if let Some(f) = s.lat.summary() {
                self.log_latency(session, f);
            }
            self.event("session_closed", session, &[]);
            self.queries.forget(session);
            for cl in self.clients.values_mut() {
                if cl.subs.remove(session).is_some() {
                    let _ = cl.tx.send(DaemonMsg::NoSession { session: session.to_string() });
                }
            }
        }
    }

    fn held_input(&mut self, c: ClientId, session: &str, m: ClientMsg) {
        match m {
            ClientMsg::Key { .. } | ClientMsg::Paste { .. } | ClientMsg::Write { .. } => {
                self.denied(c, &format!("{} to a session that has not been started", msg_name(&m)))
            }
            ClientMsg::Resize { size, .. } => {
                if let Some(s) = self.sessions.get_mut(session) {
                    s.info.cols = size.cols;
                    s.info.rows = size.rows;
                    if let Some(h) = s.held.as_mut() {
                        h.spec.size = size;
                    }
                }
            }
            _ => {}
        }
    }

    fn start_held(&mut self, c: ClientId, session: SessionId, origin: Origin) {
        if origin != Origin::Human {
            self.denied(c, "StartHeld from a program");
            return;
        }
        let Some(s) = self.sessions.get_mut(&session) else {
            self.reply(c, DaemonMsg::NoSession { session });
            return;
        };
        let Some(held) = s.held.take() else {
            self.denied(c, "StartHeld: the session is not held");
            return;
        };
        let spec = held.spec;
        match self.launch(&session, &spec, false) {
            Ok(l) => {
                let Some(s) = self.sessions.get_mut(&session) else { return };
                s.info.state = SessionState::Running;
                s.info.pid = l.session.handle.pid();
                s.info.pty = l.session.handle.backend().to_string();
                s.session = Slot(Some(l.session));
                s.claude = l.claude;
                s.settings_file = l.settings_file;
                s.proxy = l.proxy;
                s.ide = l.ide;
                self.event("held_started", &session, &[("by", &held.by)]);
            }
            Err(error) => {
                self.event("held_start_failed", &session, &[("by", &held.by)]);
                self.drop_session(&session);
                self.denied(c, &format!("StartHeld: {error}"));
            }
        }
    }
}

fn held_target(m: &ClientMsg) -> Option<&str> {
    match m {
        ClientMsg::Key { session, .. }
        | ClientMsg::Mouse { session, .. }
        | ClientMsg::Wheel { session, .. }
        | ClientMsg::Paste { session, .. }
        | ClientMsg::Write { session, .. }
        | ClientMsg::Focus { session, .. }
        | ClientMsg::Resize { session, .. }
        | ClientMsg::Scroll { session, .. }
        | ClientMsg::SetColorScheme { session, .. }
        | ClientMsg::SetTheme { session, .. } => Some(session),
        _ => None,
    }
}

fn msg_name(m: &ClientMsg) -> &'static str {
    match m {
        ClientMsg::Hello { .. } => "Hello",
        ClientMsg::ListSessions => "ListSessions",
        ClientMsg::Create { .. } => "Create",
        ClientMsg::CreateHeld { .. } => "CreateHeld",
        ClientMsg::StartHeld { .. } => "StartHeld",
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
        ClientMsg::Relay { .. } => "Relay",
        ClientMsg::RelayResult { .. } => "RelayResult",
        ClientMsg::Query { .. } => "Query",
        ClientMsg::EndProcess { .. } => "EndProcess",
    }
}

const MAX_ROWS: u32 = 2000;

const RECENT: usize = 64;

type Line = (&'static str, Vec<(&'static str, String)>);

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

#[cfg(test)]
mod latency_tests {
    use super::*;
    use haetty_core::{Key, KeyAction, KeyInput};

    fn key(key: Key, action: KeyAction) -> ClientMsg {
        let mut k = KeyInput::press(key);
        k.action = action;
        ClientMsg::Key { session: "s".into(), origin: Origin::Human, key: WireKey::from(&k) }
    }

    fn ms(n: u64) -> Duration {
        Duration::from_millis(n)
    }

    #[test]
    fn a_key_release_or_a_modifier_never_starts_the_clock() {
        assert!(starts_clock(&key(Key::A, KeyAction::Press)));
        assert!(starts_clock(&key(Key::A, KeyAction::Repeat)));
        assert!(!starts_clock(&key(Key::A, KeyAction::Release)));
        assert!(!starts_clock(&key(Key::ShiftLeft, KeyAction::Press)));
        assert!(!starts_clock(&key(Key::ControlLeft, KeyAction::Press)));
        let paste = ClientMsg::Paste { session: "s".into(), origin: Origin::Human, text: Secret("x".into()) };
        assert!(starts_clock(&paste));
    }

    #[test]
    fn a_sample_is_the_key_to_the_next_screen_change() {
        let (mut l, t0) = (Latency::default(), Instant::now());
        l.start(t0);
        assert_eq!(l.screen_changed(t0 + ms(40)), Some(ms(40)));
        assert_eq!((l.samples_us.clone(), l.over), (vec![40_000], 1));
        l.start(t0 + ms(100));
        assert_eq!(l.screen_changed(t0 + ms(105)), None);
        assert_eq!((l.samples_us.len(), l.over), (2, 1));
    }

    #[test]
    fn a_clock_nothing_answered_is_neither_logged_nor_counted() {
        let (mut l, t0) = (Latency::default(), Instant::now());
        l.start(t0);
        assert_eq!(l.screen_changed(t0 + ms(16_674)), None);
        assert!(l.samples_us.is_empty(), "no sample");
        assert_eq!(l.over, 0);
        assert!(l.key_at.is_none(), "the clock is spent");
    }

    #[test]
    fn a_key_after_an_unanswered_one_is_measured_from_itself() {
        let (mut l, t0) = (Latency::default(), Instant::now());
        l.start(t0);
        l.start(t0 + ms(30_000));
        assert_eq!(l.screen_changed(t0 + ms(30_002)), None);
        assert_eq!(l.samples_us, vec![2_000]);
        assert_eq!(l.over, 0);
    }

    #[test]
    fn the_first_of_two_quick_keys_keeps_the_clock() {
        let (mut l, t0) = (Latency::default(), Instant::now());
        l.start(t0);
        l.start(t0 + ms(500));
        assert_eq!(l.screen_changed(t0 + ms(520)), Some(ms(520)));
    }
}
