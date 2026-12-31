#![cfg(test)]

use std::path::Path;
use std::sync::{Mutex, MutexGuard};

use crossbeam_channel::RecvTimeoutError;

use super::*;

const GATE: Duration = Duration::from_secs(40);
const POLL: Duration = Duration::from_millis(5);

fn locked<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|p| p.into_inner())
}

struct Sink {
    to: Sender<Ev>,
    parked: Option<Vec<Ev>>,
}

pub(crate) struct Closed;

#[derive(Clone)]
pub(crate) struct Route(Arc<Mutex<Sink>>);

impl Route {
    fn new(to: Sender<Ev>) -> Route {
        Route(Arc::new(Mutex::new(Sink { to, parked: None })))
    }

    pub(crate) fn send(&self, ev: Ev) -> Result<(), Closed> {
        let mut sink = locked(&self.0);
        match sink.parked.as_mut() {
            Some(waiting) => {
                waiting.push(ev);
                Ok(())
            }
            None => sink.to.send(ev).map_err(|_| Closed),
        }
    }

    fn park(&self) -> bool {
        let mut sink = locked(&self.0);
        let free = sink.parked.is_none();
        if free {
            sink.parked = Some(Vec::new());
        }
        free
    }

    fn point(&self, to: Sender<Ev>) {
        let mut sink = locked(&self.0);
        sink.to = to;
        let waiting = sink.parked.take().unwrap_or_default();
        for ev in waiting {
            let _ = sink.to.send(ev);
        }
    }

    fn holds(&self, is: impl Fn(&Ev) -> bool) -> bool {
        locked(&self.0).parked.as_ref().is_some_and(|waiting| waiting.iter().any(is))
    }
}

static DOORS: Mutex<Vec<(PathBuf, Sender<Ev>)>> = Mutex::new(Vec::new());

pub(crate) struct Door(PathBuf);

impl Door {
    pub(crate) fn open(endpoint: &Path, tx: &Sender<Ev>) -> Door {
        let mut doors = locked(&DOORS);
        doors.retain(|(at, _)| at != endpoint);
        doors.push((endpoint.to_path_buf(), tx.clone()));
        Door(endpoint.to_path_buf())
    }
}

impl Drop for Door {
    fn drop(&mut self) {
        locked(&DOORS).retain(|(at, _)| *at != self.0);
    }
}

fn door(endpoint: &Endpoint) -> Option<Sender<Ev>> {
    locked(&DOORS).iter().find(|(at, _)| *at == endpoint.0).map(|(_, tx)| tx.clone())
}

pub(crate) struct Moved {
    id: SessionId,
    sess: Sess,
    route: Route,
}

pub(crate) type Parcel = Arc<Mutex<Option<Box<Moved>>>>;

struct Taken<'a> {
    slot: &'a mut Option<Box<Moved>>,
    moved: Option<Box<Moved>>,
}

impl<'a> Taken<'a> {
    fn of(slot: &'a mut Option<Box<Moved>>) -> Taken<'a> {
        let moved = slot.take();
        Taken { slot, moved }
    }
}

impl Drop for Taken<'_> {
    fn drop(&mut self) {
        if let Some(back) = self.moved.take() {
            *self.slot = Some(back);
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Fault {
    AfterPark,
    AfterDetach,
    ReceiverRefuses,
    ReceiverSilent,
    ReceiverLate,
    ReceiverPanics,
    ReplyLost,
    ReplyLate,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Why {
    NoSession,
    Held,
    Ended,
    Editor,
    Proxied,
    Messages,
    Delivering,
    Underway,
    Oneself,
    GaveUp,
    DoorShut,
    ReceiverRefused,
    ReceiverGone,
    TimedOut,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Outcome {
    Moved,
    Taken,
    Unknown,
    Kept(Why),
}

impl Outcome {
    pub(crate) fn word(self) -> &'static str {
        match self {
            Outcome::Moved => "moved",
            Outcome::Taken => "taken, not confirmed",
            Outcome::Unknown => "lost or unknown",
            Outcome::Kept(Why::NoSession) => "no such session",
            Outcome::Kept(_) => "kept",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Answer {
    Adopted,
    Refused,
    Gone,
}

pub(crate) enum Note {
    Said(Answer),
    Paused(Route),
}

pub(crate) struct Ask {
    session: SessionId,
    to: Sender<Ev>,
    wait: Duration,
    stop: Option<Receiver<()>>,
    fault: Option<Fault>,
    gate: Option<Receiver<()>>,
    witness: Option<Sender<Note>>,
    done: Sender<Outcome>,
}

pub(crate) struct Offer {
    id: SessionId,
    parcel: Parcel,
    fault: Option<Fault>,
    gate: Option<Receiver<()>>,
    witness: Option<Sender<Note>>,
    reply: Sender<Answer>,
}

pub(crate) enum Step {
    Ask(Box<Ask>),
    Go(Box<Ask>),
    Adopt(Box<Offer>),
}

fn held_at(gate: &Option<Receiver<()>>) {
    if let Some(g) = gate {
        let _ = g.recv_timeout(GATE);
    }
}

fn heard(answer: &Receiver<Answer>, stop: &Option<Receiver<()>>, wait: Duration) -> Result<Answer, RecvTimeoutError> {
    let end = Instant::now() + wait;
    loop {
        match answer.recv_timeout(POLL) {
            Err(RecvTimeoutError::Timeout) => {
                let told = stop.as_ref().is_some_and(|s| s.try_recv().is_ok());
                if told || Instant::now() >= end {
                    return Err(RecvTimeoutError::Timeout);
                }
            }
            other => return other,
        }
    }
}

fn refusal(s: &Sess) -> Option<Why> {
    if s.proxy {
        Some(Why::Proxied)
    } else if s.ide.is_some() {
        Some(Why::Editor)
    } else if s.delivering {
        Some(Why::Delivering)
    } else if s.held.is_some() || s.session.live().is_none() {
        Some(Why::Held)
    } else if !matches!(s.info.state, SessionState::Running) {
        Some(Why::Ended)
    } else {
        None
    }
}

impl Daemon {
    pub(crate) fn routed(&mut self, id: &str, to: Sender<Ev>) -> Route {
        let route = Route::new(to);
        self.routes.insert(id.to_string(), route.clone());
        route
    }

    pub(crate) fn hand_over(&mut self, step: Step) {
        match step {
            Step::Ask(ask) => self.park_for(ask),
            Step::Go(ask) => {
                let outcome = self.give(&ask);
                let _ = ask.done.send(outcome);
            }
            Step::Adopt(offer) => self.adopt(*offer),
        }
    }

    fn movable(&self, id: &str) -> Result<(), Why> {
        let Some(s) = self.sessions.get(id) else { return Err(Why::NoSession) };
        if let Some(why) = refusal(s) {
            return Err(why);
        }
        let in_book = self
            .book
            .list(Some(id))
            .iter()
            .any(|m| m.state == MessageState::Queued || (m.ask && m.state == MessageState::Delivered));
        if in_book {
            return Err(Why::Messages);
        }
        Ok(())
    }

    fn park_for(&mut self, ask: Box<Ask>) {
        if ask.to.same_channel(&self.tx) {
            let _ = ask.done.send(Outcome::Kept(Why::Oneself));
            return;
        }
        let ready = self.movable(&ask.session).and_then(|()| self.routes.get(&ask.session).ok_or(Why::NoSession));
        let refused = match ready {
            Ok(route) if route.park() => None,
            Ok(_) => Some(Why::Underway),
            Err(why) => Some(why),
        };
        match refused {
            Some(why) => {
                let _ = ask.done.send(Outcome::Kept(why));
            }
            None => {
                let _ = self.tx.send(Ev::HandOver(Step::Go(ask)));
            }
        }
    }

    fn resume(&mut self, id: &str) {
        if let Some(route) = self.routes.get(id) {
            route.point(self.tx.clone());
        }
    }

    fn give(&mut self, ask: &Ask) -> Outcome {
        let id = ask.session.as_str();
        if let Err(why) = self.movable(id) {
            self.resume(id);
            return Outcome::Kept(why);
        }
        if ask.fault == Some(Fault::AfterPark) {
            self.resume(id);
            return Outcome::Kept(Why::GaveUp);
        }
        let Some(route) = self.routes.remove(id) else { return Outcome::Kept(Why::NoSession) };
        let Some(sess) = self.sessions.remove(id) else { return Outcome::Kept(Why::NoSession) };
        let parcel: Parcel = Arc::new(Mutex::new(Some(Box::new(Moved { id: id.to_string(), sess, route }))));
        let outcome = if ask.fault == Some(Fault::AfterDetach) {
            self.settle(&parcel, Why::GaveUp, Outcome::Unknown)
        } else {
            let (reply, answer) = unbounded();
            let offer = Offer {
                id: id.to_string(),
                parcel: parcel.clone(),
                fault: ask.fault,
                gate: ask.gate.clone(),
                witness: ask.witness.clone(),
                reply,
            };
            if ask.to.send(Ev::HandOver(Step::Adopt(Box::new(offer)))).is_err() {
                self.settle(&parcel, Why::DoorShut, Outcome::Unknown)
            } else {
                match heard(&answer, &ask.stop, ask.wait) {
                    Ok(Answer::Adopted) => Outcome::Moved,
                    Ok(Answer::Refused | Answer::Gone) => self.settle(&parcel, Why::ReceiverRefused, Outcome::Unknown),
                    Err(RecvTimeoutError::Timeout) => self.settle(&parcel, Why::TimedOut, Outcome::Taken),
                    Err(RecvTimeoutError::Disconnected) => self.settle(&parcel, Why::ReceiverGone, Outcome::Unknown),
                }
            }
        };
        if !matches!(outcome, Outcome::Kept(_)) {
            self.forget(id, outcome);
        }
        outcome
    }

    fn settle(&mut self, parcel: &Parcel, kept: Why, taken: Outcome) -> Outcome {
        let back = locked(parcel).take();
        match back {
            Some(moved) => {
                let Moved { id, sess, route } = *moved;
                self.sessions.insert(id.clone(), sess);
                route.point(self.tx.clone());
                self.routes.insert(id, route);
                Outcome::Kept(kept)
            }
            None => taken,
        }
    }

    fn forget(&mut self, id: &str, outcome: Outcome) {
        for cl in self.clients.values_mut() {
            if cl.subs.remove(id).is_some() {
                let _ = cl.tx.send(DaemonMsg::NoSession { session: id.to_string() });
            }
        }
        self.queries.forget(id);
        self.event("session_handed_over", id, &[("result", outcome.word())]);
        let last = self.log.seq();
        if let Some(open) = self.observed.get_mut(id).and_then(|v| v.last_mut()).filter(|r| r.1 == u64::MAX) {
            open.1 = last;
        }
        let now = self.health_sample();
        self.health.seen(&now);
    }

    fn enter(&mut self, id: &str, parcel: &Parcel, fail: bool) -> Option<Route> {
        let key = id.to_string();
        self.sessions.reserve(1);
        self.routes.reserve(1);
        let mut slot = locked(parcel);
        let mut hold = Taken::of(&mut slot);
        if fail {
            panic!("handover test: the receiver fails after the take");
        }
        let moved = hold.moved.take()?;
        let Moved { sess, route, .. } = *moved;
        self.sessions.insert(key, sess);
        Some(route)
    }

    fn adopt(&mut self, offer: Offer) {
        let Offer { id, parcel, fault, gate, witness, reply } = offer;
        let note = |n: Note| {
            if let Some(w) = &witness {
                let _ = w.send(n);
            }
        };
        if self.sessions.contains_key(&id) || fault == Some(Fault::ReceiverRefuses) {
            note(Note::Said(Answer::Refused));
            let _ = reply.send(Answer::Refused);
            return;
        }
        if fault == Some(Fault::ReceiverSilent) {
            return;
        }
        if fault == Some(Fault::ReceiverLate) {
            let waiting = locked(&parcel).as_ref().map(|m| m.route.clone());
            if let Some(route) = waiting {
                note(Note::Paused(route));
            }
            held_at(&gate);
        }
        let Some(route) = self.enter(&id, &parcel, fault == Some(Fault::ReceiverPanics)) else {
            note(Note::Said(Answer::Gone));
            let _ = reply.send(Answer::Gone);
            return;
        };
        route.point(self.tx.clone());
        self.routes.insert(id.clone(), route);
        let mut observable = false;
        if let Some(s) = self.sessions.get_mut(&id) {
            s.recent.clear();
            observable = s.info.observable;
        }
        if observable {
            let from = self.log.seq() + 1;
            self.observed.entry(id.clone()).or_default().push((from, u64::MAX));
        }
        self.event("session_adopted", &id, &[]);
        let now = self.health_sample();
        self.health.seen(&now);
        note(Note::Said(Answer::Adopted));
        if fault == Some(Fault::ReplyLost) {
            return;
        }
        if fault == Some(Fault::ReplyLate) {
            held_at(&gate);
        }
        let _ = reply.send(Answer::Adopted);
    }
}

mod tests {
    use std::sync::atomic::AtomicBool;

    use haetty_core::KeyInput;
    use haetty_proto::{Client, RemoteSession};
    use haetty_testkit::platform::{os, shell};
    use haetty_testkit::{wait_for, wait_until};

    use super::*;

    const LIMIT: Duration = Duration::from_secs(30);
    const WAIT: Duration = Duration::from_secs(45);

    struct Running {
        dir: PathBuf,
        ep: Endpoint,
        thread: std::thread::JoinHandle<io::Result<()>>,
        probe: Client,
    }

    fn start(name: &str, idle: Duration) -> Running {
        let dir = haetty_testkit::run_dir(&format!("handover-{name}"));
        let ep = Endpoint(haetty_testkit::platform::endpoint_path(&dir));
        let cfg = Config {
            endpoint: ep.clone(),
            state_dir: dir.join("state"),
            run_dir: dir.join("rt"),
            idle_exit: Some(idle),
            health_every: HEALTH_EVERY,
        };
        let thread = spawn(cfg);
        let probe = wait_for("the daemon to answer", LIMIT, || Client::connect(&ep, Role::Observe, "probe").ok());
        Running { dir, ep, thread, probe }
    }

    fn spec(script: &str) -> CreateSpec {
        let (program, args) = shell(script);
        CreateSpec {
            program,
            args,
            cwd: None,
            env: vec![],
            size: Grid { cols: 40, rows: 8, cell_width: 9, cell_height: 18 },
            scrollback_limit: 1_000_000,
            default_fg: [200, 200, 200],
            default_bg: [20, 20, 20],
            palette: vec![],
            cursor_color: None,
            claude_integration: false,
            shell_integration: false,
            ide_integration: false,
            program_status: false,
            engine: String::new(),
        }
    }

    fn sleeping() -> CreateSpec {
        spec(os("sleep 30", "Start-Sleep 30"))
    }

    fn ending_on_a_file(dir: &Path) -> (CreateSpec, PathBuf) {
        let go = dir.join("go");
        let mut sp = spec(os(
            "echo READY; while [ ! -e \"$GO\" ]; do sleep 0.05; done; echo DURING; exit 7",
            "'READY'; while (-not (Test-Path -LiteralPath $env:GO)) { Start-Sleep -Milliseconds 50 }; 'DURING'; exit 7",
        ));
        sp.env = vec![("GO".into(), go.to_string_lossy().into_owned())];
        (sp, go)
    }

    fn echoing_claude(dir: &Path) -> CreateSpec {
        let bin = dir.join("bin");
        std::fs::create_dir_all(&bin).unwrap();
        #[cfg(unix)]
        let fake = {
            let fake = bin.join("claude");
            haetty_testkit::executable_script(&fake, "#!/bin/sh\necho READY\nexec cat\n");
            fake
        };
        #[cfg(windows)]
        let fake = {
            let fake = bin.join("claude.exe");
            haetty_testkit::fake::named(&fake, "'READY'\nwhile ($null -ne ($l = [Console]::ReadLine())) { $l }\n");
            fake
        };
        let mut sp = spec("");
        sp.program = fake.to_string_lossy().into_owned();
        sp.args = vec![];
        sp.claude_integration = true;
        sp
    }

    struct Seat {
        gui: Client,
        view: RemoteSession,
        log: PathBuf,
    }

    fn log_of(d: &Running) -> PathBuf {
        d.dir.join("state").join("events.log")
    }

    fn seat(d: &Running, id: &str) -> Seat {
        let gui = Client::connect(&d.ep, Role::Control, "gui").unwrap();
        let view = gui.attach(id, None).unwrap();
        Seat { gui, view, log: log_of(d) }
    }

    #[derive(Default)]
    struct Screen {
        seq: u64,
        cols: u16,
        rows: Vec<String>,
    }

    impl Screen {
        fn shows(&self, text: &str) -> bool {
            self.rows.iter().any(|row| row.contains(text))
        }
    }

    impl Seat {
        fn screen(&self) -> Screen {
            let _ = self.view.events.recv_timeout(Duration::from_millis(50));
            self.view
                .handle
                .snapshot()
                .map(|sn| Screen { seq: sn.seq, cols: sn.cols, rows: (0..sn.rows).map(|y| sn.row_text(y)).collect() })
                .unwrap_or_default()
        }

        fn rows(&self) -> Vec<String> {
            self.screen().rows
        }

        fn wait_shows(&self, text: &str) {
            self.wait_shows_for(text, LIMIT);
        }

        fn wait_shows_for(&self, text: &str, limit: Duration) {
            let started = Instant::now();
            let mut last = self.screen();
            let mut frames = 0;
            while !last.shows(text) {
                assert!(
                    started.elapsed() < limit,
                    "timed out after {limit:?} waiting for {text} on the screen: {}",
                    self.facts(&last, frames)
                );
                let next = self.screen();
                frames += u32::from(next.seq != last.seq);
                last = next;
            }
            eprintln!("waited {} ms for {text} on the screen", started.elapsed().as_millis());
        }

        fn facts(&self, last: &Screen, frames: u32) -> String {
            let id = self.view.id.as_str();
            let state = self.gui.list_sessions().ok().and_then(|v| v.into_iter().find(|i| i.id == id)).map(|i| i.state);
            let log = std::fs::read_to_string(&self.log);
            let errors: Vec<&str> =
                log.iter().flat_map(|l| l.lines()).filter(|l| l.split('\t').nth(2) == Some("error")).collect();
            format!(
                "session {state:?}; {frames} new frames after the first look, the last {} columns wide; \
                 {} of {} rows not blank; READY shown: {}; events.log read: {}, errors in it: {}, failed writes to the \
                 program: {}, dropped inputs: {}",
                last.cols,
                last.rows.iter().filter(|r| !r.trim().is_empty()).count(),
                last.rows.len(),
                last.shows("READY"),
                log.is_ok(),
                errors.len(),
                errors.iter().filter(|l| l.contains("what=pty write")).count(),
                errors.iter().filter(|l| l.contains("what=input dropped")).count(),
            )
        }

        fn wait_state(&self, what: &str, ok: impl Fn(&ClaudeInfo) -> bool) {
            let id = self.view.id.clone();
            wait_until(what, LIMIT, || self.gui.claude_state(&id).is_ok_and(|i| ok(&i)));
        }

        fn refused(&self, what: &str) {
            wait_until(&format!("the refusal of a program's {what}"), LIMIT, || {
                matches!(
                    self.gui.next_reply(Duration::from_millis(100)),
                    Some(DaemonMsg::Denied { what: w }) if w.starts_with(what)
                )
            });
        }

        fn program_write_is_denied(&self, text: &str) {
            self.view.handle.write(Origin::Program, text);
            self.refused("Write");
        }

        fn nothing_refused_came_before(&self, marker: &str) {
            self.wait_shows(marker);
            let rows = self.rows();
            let reached = rows
                .iter()
                .filter(|row| (row.contains("robot-") && !row.contains(marker)) || row.trim_start().starts_with('x'))
                .count();
            assert_eq!(reached, 0, "rows of {} that show a refused write, paste or key", rows.len());
        }

        fn nothing_refused_reached_the_program(&self) {
            self.view.handle.write(Origin::Human, "human-end\n");
            self.nothing_refused_came_before("human-end");
        }

        fn frames_arrive(&self, cols: u16) {
            self.view.handle.resize(GridSize::new(cols, 8));
            wait_until("a frame of the new size", LIMIT, || {
                let _ = self.view.events.recv_timeout(Duration::from_millis(50));
                self.view.handle.snapshot().is_some_and(|sn| sn.cols == cols)
            });
        }
    }

    fn report(rep: &Client, id: &str, event: &str, json: &str, ts_ms: u64) {
        rep.send(&ClientMsg::Hook {
            session: Some(id.to_string()),
            event: event.into(),
            json: Secret(json.into()),
            ts_ms,
            snapshot: None,
        })
        .unwrap();
        assert!(rep.sync(LIMIT));
    }

    fn reporter(ep: &Endpoint) -> Client {
        Client::connect(ep, Role::Report, "hook").unwrap()
    }

    fn asking_is(i: &ClaudeInfo) -> bool {
        i.attention == Attention::Ask && i.asking
    }

    fn asking(d: &Running) -> (SessionId, Seat) {
        let gui = Client::connect(&d.ep, Role::Control, "gui").unwrap();
        let id = gui.create(echoing_claude(&d.dir)).unwrap();
        let view = gui.attach(&id, None).unwrap();
        let seat = Seat { gui, view, log: log_of(d) };
        seat.wait_shows("READY");
        report(&reporter(&d.ep), &id, "PermissionRequest", r#"{"tool_name":"Bash"}"#, 10);
        seat.wait_state("the question", asking_is);
        (id, seat)
    }

    fn has(ep: &Endpoint, id: &str) -> Option<bool> {
        let c = Client::connect(ep, Role::Control, "who").ok()?;
        c.list_sessions().ok().map(|v| v.iter().any(|i| i.id == id))
    }

    fn answers_no_session(ep: &Endpoint, id: &str) -> bool {
        let c = Client::connect(ep, Role::Control, "who").unwrap();
        c.patches(id).is_err_and(|e| e.kind() == io::ErrorKind::NotFound)
    }

    fn only_in(owner: &Running, other: &Running, id: &str) {
        assert_eq!((has(&owner.ep, id), has(&other.ep, id)), (Some(true), Some(false)));
        assert!(answers_no_session(&other.ep, id));
    }

    struct Moving {
        done: Receiver<Outcome>,
        witness: Receiver<Note>,
        release: Sender<()>,
        give_up: Sender<()>,
    }

    impl Moving {
        fn outcome(&self) -> Outcome {
            self.done.recv_timeout(LIMIT).expect("the giver reports an outcome")
        }

        fn receiver_said(&self) -> Option<Answer> {
            loop {
                match self.witness.recv_timeout(LIMIT) {
                    Ok(Note::Said(answer)) => return Some(answer),
                    Ok(Note::Paused(_)) => {}
                    Err(_) => return None,
                }
            }
        }

        fn paused(&self) -> Route {
            match self.witness.recv_timeout(LIMIT) {
                Ok(Note::Paused(route)) => route,
                _ => panic!("the receiver did not pause before its take"),
            }
        }
    }

    fn start_move(from: &Running, to: Sender<Ev>, id: &str, fault: Option<Fault>) -> Moving {
        let (done_tx, done) = unbounded();
        let (witness_tx, witness) = unbounded();
        let (release, gate) = unbounded();
        let (give_up, stop) = unbounded();
        let ask = Ask {
            session: id.to_string(),
            to,
            wait: WAIT,
            stop: Some(stop),
            fault,
            gate: Some(gate),
            witness: Some(witness_tx),
            done: done_tx,
        };
        let into = door(&from.ep).expect("the giver runs");
        assert!(into.send(Ev::HandOver(Step::Ask(Box::new(ask)))).is_ok());
        Moving { done, witness, release, give_up }
    }

    fn door_of(d: &Running) -> Sender<Ev> {
        door(&d.ep).expect("a running daemon has a door")
    }

    struct Seen {
        wrong: Vec<String>,
        giver: [u32; 2],
        receiver: [u32; 2],
    }

    struct Watch {
        stop: Arc<AtomicBool>,
        thread: std::thread::JoinHandle<Seen>,
    }

    fn watch(giver: &Running, receiver: &Running, id: &str) -> Watch {
        let stop = Arc::new(AtomicBool::new(false));
        let (began_tx, began) = unbounded();
        let (flag, g, r, id) = (stop.clone(), giver.ep.clone(), receiver.ep.clone(), id.to_string());
        let thread = std::thread::spawn(move || {
            let lists = |c: &Option<Client>| -> Option<bool> {
                c.as_ref()?.list_sessions().ok().map(|v| v.iter().any(|i| i.id == id))
            };
            let at_g = Client::connect(&g, Role::Control, "watch").ok();
            let at_r = Client::connect(&r, Role::Control, "watch").ok();
            let mut seen = Seen { wrong: Vec::new(), giver: [0; 2], receiver: [0; 2] };
            loop {
                let last = flag.load(Ordering::Relaxed);
                let (r1, g1, r2) = (lists(&at_r), lists(&at_g), lists(&at_r));
                for had in [r1, r2].into_iter().flatten() {
                    seen.receiver[usize::from(had)] += 1;
                }
                if let Some(had) = g1 {
                    seen.giver[usize::from(had)] += 1;
                }
                if r1 == Some(true) && g1 == Some(true) {
                    seen.wrong.push("the receiver had it and the giver, asked later, had it too".to_string());
                }
                if g1 == Some(false) && r2 == Some(false) {
                    seen.wrong
                        .push("the giver did not have it and the receiver, asked later, did not either".to_string());
                }
                let _ = began_tx.send(());
                if last {
                    return seen;
                }
                std::thread::sleep(Duration::from_millis(5));
            }
        });
        began.recv_timeout(LIMIT).expect("the watcher asked both daemons once before the move");
        Watch { stop, thread }
    }

    impl Watch {
        fn saw_one_owner_through_the_move(self) {
            self.stop.store(true, Ordering::Relaxed);
            let seen = self.thread.join().expect("the watcher ran");
            assert_eq!(seen.wrong, Vec::<String>::new());
            assert!(
                seen.giver[1] > 0 && seen.receiver[0] > 0,
                "answers before the move: giver {:?}, receiver {:?}",
                seen.giver,
                seen.receiver
            );
            assert!(
                seen.receiver[1] > 0 && seen.giver[0] > 0,
                "answers after the move: giver {:?}, receiver {:?}",
                seen.giver,
                seen.receiver
            );
        }
    }

    fn gone(rx: &Receiver<Ev>) -> Vec<ClientId> {
        rx.try_iter()
            .map(|ev| match ev {
                Ev::Gone(n) => n,
                _ => 0,
            })
            .collect()
    }

    fn clean(dirs: &[&Running]) {
        for d in dirs {
            haetty_testkit::remove_dir_all(&d.dir);
        }
    }

    #[test]
    fn each_early_exit_before_the_take_says_kept_and_a_clean_move_after_them_says_moved() {
        let (g, r) = (start("before-g", LIMIT), start("before-r", LIMIT));
        let (id, at_g) = asking(&g);
        let watcher = watch(&g, &r, &id);
        let mut cols = 41;
        let mut still_with_the_giver = |what: &str, outcome: Outcome, why: Why| {
            assert_eq!(outcome, Outcome::Kept(why), "{what}");
            assert_eq!(outcome.word(), "kept", "{what}");
            only_in(&g, &r, &id);
            at_g.wait_state(what, asking_is);
            at_g.program_write_is_denied(&format!("robot-{cols}\n"));
            at_g.frames_arrive(cols);
            cols += 1;
        };
        let injected = [
            (Fault::AfterPark, Why::GaveUp),
            (Fault::AfterDetach, Why::GaveUp),
            (Fault::ReceiverRefuses, Why::ReceiverRefused),
            (Fault::ReceiverSilent, Why::ReceiverGone),
        ];
        for (fault, why) in injected {
            let m = start_move(&g, door_of(&r), &id, Some(fault));
            still_with_the_giver(&format!("the question after {fault:?}"), m.outcome(), why);
        }
        let (shut, nobody) = unbounded::<Ev>();
        drop(nobody);
        let m = start_move(&g, shut, &id, None);
        still_with_the_giver("the question after a shut door", m.outcome(), Why::DoorShut);

        let m = start_move(&g, door_of(&r), &id, Some(Fault::ReceiverLate));
        drop(m.paused());
        assert!(m.give_up.send(()).is_ok());
        let outcome = m.outcome();
        assert!(m.release.send(()).is_ok());
        assert_eq!(m.receiver_said(), Some(Answer::Gone), "the late receiver finds the parcel empty");
        still_with_the_giver("the question after a late receiver", outcome, Why::TimedOut);

        let m = start_move(&g, door_of(&r), &id, None);
        let outcome = m.outcome();
        assert_eq!(outcome, Outcome::Moved);
        assert_eq!(outcome.word(), "moved");
        assert_eq!(m.receiver_said(), Some(Answer::Adopted));
        only_in(&r, &g, &id);
        let at_r = seat(&r, &id);
        at_r.wait_state("the question in the receiver", asking_is);
        at_r.program_write_is_denied("robot-moved\n");
        at_r.frames_arrive(60);
        at_r.nothing_refused_reached_the_program();
        watcher.saw_one_owner_through_the_move();
        clean(&[&g, &r]);
    }

    #[test]
    fn a_lost_reply_leaves_the_session_with_the_receiver_and_the_giver_says_lost_or_unknown() {
        let (g, r) = (start("lost-g", LIMIT), start("lost-r", LIMIT));
        let (id, _at_g) = asking(&g);
        let watcher = watch(&g, &r, &id);
        let m = start_move(&g, door_of(&r), &id, Some(Fault::ReplyLost));
        let outcome = m.outcome();
        assert_eq!(outcome, Outcome::Unknown);
        assert_eq!(outcome.word(), "lost or unknown");
        assert_eq!(m.receiver_said(), Some(Answer::Adopted));
        only_in(&r, &g, &id);
        let at_r = seat(&r, &id);
        at_r.wait_state("the question in the receiver", asking_is);
        at_r.program_write_is_denied("robot-lost\n");
        at_r.frames_arrive(50);
        at_r.nothing_refused_reached_the_program();
        watcher.saw_one_owner_through_the_move();
        clean(&[&g, &r]);
    }

    #[test]
    fn a_late_reply_leaves_the_session_with_the_receiver_and_the_giver_says_taken_not_confirmed() {
        let (g, r) = (start("late-g", LIMIT), start("late-r", LIMIT));
        let (id, _at_g) = asking(&g);
        let watcher = watch(&g, &r, &id);
        let m = start_move(&g, door_of(&r), &id, Some(Fault::ReplyLate));
        assert_eq!(m.receiver_said(), Some(Answer::Adopted), "the receiver has it and holds its reply");
        assert!(m.give_up.send(()).is_ok());
        let outcome = m.outcome();
        assert_eq!(outcome, Outcome::Taken);
        assert_eq!(outcome.word(), "taken, not confirmed");
        assert!(m.release.send(()).is_ok());
        only_in(&r, &g, &id);
        let at_r = seat(&r, &id);
        at_r.wait_state("the question in the receiver", asking_is);
        at_r.program_write_is_denied("robot-late\n");
        at_r.frames_arrive(50);
        at_r.nothing_refused_reached_the_program();
        watcher.saw_one_owner_through_the_move();
        clean(&[&g, &r]);
    }

    #[test]
    fn a_receiver_that_fails_after_the_take_gives_the_session_back_and_the_giver_says_kept() {
        let (g, r) = (start("panic-g", LIMIT), start("panic-r", LIMIT));
        let (id, at_g) = asking(&g);
        let m = start_move(&g, door_of(&r), &id, Some(Fault::ReceiverPanics));
        let outcome = m.outcome();
        assert_eq!(outcome, Outcome::Kept(Why::ReceiverGone));
        assert_eq!(outcome.word(), "kept");
        wait_until("the receiver's thread to end", LIMIT, || r.thread.is_finished());
        assert!(r.thread.join().is_err(), "the receiver's loop panicked");
        assert!(door(&r.ep).is_none());
        assert_eq!(has(&g.ep, &id), Some(true), "the giver has it again");
        at_g.wait_state("the question after the receiver failed", asking_is);
        at_g.program_write_is_denied("robot-kept\n");
        at_g.frames_arrive(44);

        let next = start("panic-next", LIMIT);
        let m = start_move(&g, door_of(&next), &id, None);
        assert_eq!(m.outcome(), Outcome::Moved, "the session can still be handed to a receiver that works");
        only_in(&next, &g, &id);
        seat(&next, &id).nothing_refused_reached_the_program();
        haetty_testkit::remove_dir_all(&g.dir);
        haetty_testkit::remove_dir_all(&r.dir);
        haetty_testkit::remove_dir_all(&next.dir);
    }

    #[test]
    fn a_moved_session_outlives_its_giver_and_its_settings_file_ends_with_it() {
        let (g, r) = (start("exit-g", Duration::from_secs(2)), start("exit-r", LIMIT));
        let (id, at_g) = asking(&g);
        let settings = g.dir.join("rt").join(format!("settings-{id}.json"));
        assert!(settings.is_file());
        let m = start_move(&g, door_of(&r), &id, None);
        assert_eq!(m.outcome(), Outcome::Moved);
        drop(at_g);
        drop(g.probe);
        wait_until("the idle giver to end", LIMIT, || g.thread.is_finished());
        assert!(g.thread.join().is_ok_and(|ended| ended.is_ok()));
        assert!(settings.is_file(), "the giver's end leaves the moved session's settings file");
        let at_r = seat(&r, &id);
        at_r.wait_state("the question after the giver ended", asking_is);
        at_r.frames_arrive(50);
        at_r.gui.close(&id).unwrap();
        assert!(at_r.gui.sync(LIMIT));
        wait_until("the settings file to go with the session", LIMIT, || !settings.exists());
        haetty_testkit::remove_dir_all(&g.dir);
        haetty_testkit::remove_dir_all(&r.dir);
    }

    #[test]
    fn a_question_keeps_waiting_through_the_move_and_only_the_person_answers_it() {
        let (g, r) = (start("wait-g", LIMIT), start("wait-r", LIMIT));
        let (id, at_g) = asking(&g);
        at_g.program_write_is_denied("robot-before\n");
        let m = start_move(&g, door_of(&r), &id, None);
        assert_eq!(m.outcome(), Outcome::Moved);
        only_in(&r, &g, &id);

        let at_r = seat(&r, &id);
        let hooks = reporter(&r.ep);
        at_r.wait_state("the question in the receiver", asking_is);
        at_r.program_write_is_denied("robot-write\n");
        at_r.view.handle.paste(Origin::Program, "robot-paste\n");
        at_r.refused("Paste");
        at_r.view.handle.key(Origin::Program, KeyInput::parse("x").unwrap());
        at_r.refused("Key");

        report(&hooks, &id, "Stop", "{}", 5);
        at_r.wait_state("the question after a turn end older than it", asking_is);

        at_r.view.handle.write(Origin::Human, "human-answer\n");
        at_r.wait_shows("human-answer");
        at_r.wait_state("the answered question", |i| i.attention == Attention::None && i.asking);
        at_r.program_write_is_denied("robot-held\n");

        report(&hooks, &id, "Stop", "{}", 30);
        at_r.wait_state("the turn's end", |i| i.attention == Attention::Wait && !i.asking);
        at_r.view.handle.write(Origin::Program, "robot-after\n");
        at_r.nothing_refused_came_before("robot-after");

        report(&reporter(&g.ep), &id, "PermissionRequest", r#"{"tool_name":"Bash"}"#, 99);
        assert_eq!(has(&g.ep, &id), Some(false));
        let after = at_r.gui.claude_state(&id).unwrap();
        assert!(
            after.attention == Attention::Wait && !after.asking,
            "a question reported to the giver after the move is lost: the receiver holds nothing"
        );
        clean(&[&g, &r]);
    }

    #[test]
    fn an_answered_question_keeps_program_input_out_after_the_move_until_the_turn_ends() {
        let (g, r) = (start("answered-g", LIMIT), start("answered-r", LIMIT));
        let (id, at_g) = asking(&g);
        at_g.view.handle.write(Origin::Human, "human-answer\n");
        at_g.wait_shows("human-answer");
        at_g.wait_state("the answered question", |i| i.attention == Attention::None && i.asking);
        let m = start_move(&g, door_of(&r), &id, None);
        assert_eq!(m.outcome(), Outcome::Moved);

        let at_r = seat(&r, &id);
        at_r.wait_state("the answered question in the receiver", |i| i.attention == Attention::None && i.asking);
        at_r.program_write_is_denied("robot-held\n");
        report(&reporter(&r.ep), &id, "Stop", "{}", 30);
        at_r.wait_state("the turn's end", |i| i.attention == Attention::Wait && !i.asking);
        at_r.view.handle.write(Origin::Program, "robot-after\n");
        at_r.nothing_refused_came_before("robot-after");
        clean(&[&g, &r]);
    }

    #[test]
    fn an_exit_that_happens_while_the_route_is_parked_reaches_the_receiver() {
        let (g, r) = (start("during-g", LIMIT), start("during-r", LIMIT));
        let (sp, go) = ending_on_a_file(&g.dir);
        let gui = Client::connect(&g.ep, Role::Control, "gui").unwrap();
        let id = gui.create(sp).unwrap();
        let view = gui.attach(&id, None).unwrap();
        let at_g = Seat { gui, view, log: log_of(&g) };
        at_g.wait_shows("READY");

        let m = start_move(&g, door_of(&r), &id, Some(Fault::ReceiverLate));
        let route = m.paused();
        std::fs::write(&go, "").unwrap();
        wait_until("the program's end to wait in the parked route", LIMIT, || {
            route.holds(|ev| matches!(ev, Ev::Session(_, SessionEvent::Exited(_))))
        });
        assert!(m.release.send(()).is_ok());
        assert_eq!(m.outcome(), Outcome::Moved);
        assert_eq!(has(&g.ep, &id), Some(false));
        let who = Client::connect(&r.ep, Role::Control, "who").unwrap();
        wait_until("the receiver to record the exit that waited", LIMIT, || {
            who.list_sessions()
                .is_ok_and(|v| v.iter().any(|i| i.id == id && i.state == SessionState::Exited { code: Some(7) }))
        });
        clean(&[&g, &r]);
    }

    #[test]
    fn what_stage_one_does_not_move_is_refused_and_stays() {
        let (g, r) = (start("refused-g", LIMIT), start("refused-r", LIMIT));
        let m = start_move(&g, door_of(&r), "no-such-session", None);
        let outcome = m.outcome();
        assert_eq!(outcome, Outcome::Kept(Why::NoSession));
        assert_eq!(outcome.word(), "no such session");

        let gui = Client::connect(&g.ep, Role::Control, "gui").unwrap();
        let held = gui.create_held(sleeping(), "test").unwrap();
        let m = start_move(&g, door_of(&r), &held, None);
        assert_eq!(m.outcome(), Outcome::Kept(Why::Held));
        only_in(&g, &r, &held);

        let ended = gui.create(spec(os("exit 3", "exit 3"))).unwrap();
        wait_until("the program to end", LIMIT, || {
            gui.list_sessions()
                .is_ok_and(|v| v.iter().any(|i| i.id == ended && matches!(i.state, SessionState::Exited { .. })))
        });
        let m = start_move(&g, door_of(&r), &ended, None);
        assert_eq!(m.outcome(), Outcome::Kept(Why::Ended));
        only_in(&g, &r, &ended);

        let (id, at_g) = asking(&g);
        let sent = at_g.gui.send_message(None, "person", Some(&id), false, "are you there").unwrap();
        assert!(sent.is_ok(), "{sent:?}");
        let m = start_move(&g, door_of(&r), &id, None);
        assert_eq!(m.outcome(), Outcome::Kept(Why::Messages));
        only_in(&g, &r, &id);
        at_g.wait_state("the question after the refusal", asking_is);
        clean(&[&g, &r]);
    }

    #[test]
    fn a_hand_over_to_the_giver_itself_is_refused_at_once_and_leaves_nothing_parked() {
        let (g, r) = (start("oneself-g", LIMIT), start("oneself-r", LIMIT));
        let (id, at_g) = asking(&g);
        let began = Instant::now();
        let m = start_move(&g, door_of(&g), &id, None);
        let outcome = m.outcome();
        assert_eq!(outcome, Outcome::Kept(Why::Oneself));
        assert_eq!(outcome.word(), "kept");
        assert!(began.elapsed() < WAIT, "refused before the wait for a receiver could end");
        only_in(&g, &r, &id);
        at_g.wait_state("the question after the refusal", asking_is);
        at_g.frames_arrive(47);
        let m = start_move(&g, door_of(&r), &id, None);
        assert_eq!(m.outcome(), Outcome::Moved, "the refused ask left nothing parked");
        only_in(&r, &g, &id);
        clean(&[&g, &r]);
    }

    #[test]
    fn a_second_ask_for_a_session_already_being_handed_over_is_refused_and_leaves_nothing_parked() {
        let (g, r) = (start("underway-g", LIMIT), start("underway-r", LIMIT));
        let (first, at_g) = asking(&g);
        let second = at_g.gui.create(sleeping()).unwrap();
        let busy = start_move(&g, door_of(&r), &first, Some(Fault::ReplyLate));
        assert_eq!(busy.receiver_said(), Some(Answer::Adopted), "the giver now waits inside its loop");
        let one = start_move(&g, door_of(&r), &second, Some(Fault::AfterPark));
        let two = start_move(&g, door_of(&r), &second, None);
        assert!(busy.release.send(()).is_ok());
        assert_eq!(busy.outcome(), Outcome::Moved);
        assert_eq!(two.outcome(), Outcome::Kept(Why::Underway));
        assert_eq!(one.outcome(), Outcome::Kept(Why::GaveUp));
        only_in(&g, &r, &second);
        let m = start_move(&g, door_of(&r), &second, None);
        assert_eq!(m.outcome(), Outcome::Moved, "the refused ask left nothing parked");
        only_in(&r, &g, &second);
        clean(&[&g, &r]);
    }

    #[test]
    fn a_proxied_session_an_editor_server_and_a_delivery_are_each_refused_by_their_flag() {
        let dir = haetty_testkit::run_dir("handover-flags");
        let sp = sleeping();
        let made = || {
            let info = Daemon::new_info("flags-1", &sp, SessionState::Running, None, String::new());
            Daemon::new_sess(Slot(None), info, &sp)
        };
        assert_eq!(refusal(&made()), Some(Why::Held), "a session value without a program");
        let mut proxied = made();
        proxied.proxy = true;
        assert_eq!(refusal(&proxied), Some(Why::Proxied));
        let mut typing = made();
        typing.delivering = true;
        assert_eq!(refusal(&typing), Some(Why::Delivering));
        let (tx, _rx) = unbounded::<Ev>();
        let server = ide::Server::start(&"flags-1".to_string(), &dir.join("ide"), tx);
        let mut edited = made();
        edited.ide = Some(server.expect("an editor server with its lock file in the test folder"));
        assert_eq!(refusal(&edited), Some(Why::Editor));
        drop(edited);
        haetty_testkit::remove_dir_all(&dir);
    }

    #[test]
    fn a_parked_route_keeps_events_in_order_for_the_one_it_is_pointed_at() {
        let (first, at_first) = unbounded::<Ev>();
        let (second, at_second) = unbounded::<Ev>();
        let route = Route::new(first);
        assert!(route.send(Ev::Gone(1)).is_ok());
        assert!(route.park() && !route.park(), "a second park is refused");
        assert!(route.send(Ev::Gone(2)).is_ok());
        assert!(route.send(Ev::Gone(3)).is_ok());
        assert_eq!(gone(&at_first), [1], "a parked event waits");
        assert!(route.holds(|ev| matches!(ev, Ev::Gone(3))));
        route.point(second);
        assert!(route.send(Ev::Gone(4)).is_ok());
        assert!(gone(&at_first).is_empty());
        assert_eq!(gone(&at_second), [2, 3, 4]);
        drop(at_second);
        assert!(route.send(Ev::Gone(5)).is_err(), "the forwarder ends when nobody reads");
    }

    #[test]
    fn a_door_goes_with_its_daemon_and_a_kept_sender_does_not_keep_the_daemon() {
        let d = start("door", Duration::from_secs(2));
        let kept = door_of(&d);
        drop(d.probe);
        wait_until("the idle daemon to end", LIMIT, || d.thread.is_finished());
        assert!(d.thread.join().is_ok_and(|ended| ended.is_ok()));
        assert!(door(&d.ep).is_none(), "the entry went with the daemon");
        assert!(kept.send(Ev::Gone(1)).is_err(), "nothing reads a kept sender");
        haetty_testkit::remove_dir_all(&d.dir);
    }

    fn sources(dir: &Path, out: &mut Vec<(PathBuf, String)>) {
        for entry in std::fs::read_dir(dir).into_iter().flatten().flatten() {
            let path = entry.path();
            if path.is_dir() {
                sources(&path, out);
            } else if path.extension().is_some_and(|x| x == "rs") {
                if let Ok(text) = std::fs::read_to_string(&path) {
                    out.push((path, text));
                }
            }
        }
    }

    #[test]
    fn the_hand_over_exists_in_test_builds_only_and_no_message_leads_to_it() {
        let own = include_str!("handover.rs");
        assert_eq!(own.lines().next(), Some("#![cfg(test)]"), "the whole file is test-only, by its first line");

        let lib = include_str!("lib.rs");
        let lines: Vec<&str> = lib.lines().collect();
        let names = ["handover", "HandOver", "hand_over", "routes", "routed"];
        let mut gated = 0;
        for (n, line) in lines.iter().enumerate() {
            if names.iter().any(|w| line.contains(w)) {
                let above = n.checked_sub(1).map(|p| lines[p].trim());
                assert_eq!(above, Some("#[cfg(test)]"), "lib.rs:{}: {line}", n + 1);
                gated += 1;
            }
        }
        assert_eq!(gated, 8, "every test-only line of lib.rs was seen");

        let protocol =
            [("roles.rs", include_str!("roles.rs")), ("wire.rs", include_str!("../../haetty-proto/src/wire.rs"))];
        for (name, text) in protocol {
            let low = text.to_lowercase();
            assert!(low.len() > 1000, "{name} was read");
            assert!(!low.contains("handover") && !low.contains("hand_over"), "{name} names the hand-over");
        }

        let crates = Path::new(env!("CARGO_MANIFEST_DIR")).parent().expect("the folder of the crates");
        let mut all = Vec::new();
        sources(crates, &mut all);
        let own_file = Path::new("haetty-daemon").join("src").join("handover.rs");
        let lib_file = Path::new("haetty-daemon").join("src").join("lib.rs");
        let state_file = Path::new("haetty-cc").join("src").join("state.rs");
        assert!(all.len() > 50, "{} source files read under {}", all.len(), crates.display());
        assert!(all.iter().any(|(p, _)| p.ends_with(&own_file)) && all.iter().any(|(p, _)| p.ends_with(&state_file)));
        for (path, text) in &all {
            if path.ends_with(&own_file) {
                continue;
            }
            if !path.ends_with(&state_file) {
                assert!(!text.contains("export_state") && !text.contains("import_state"), "{}", path.display());
            }
            let included = text.lines().any(|l| {
                let by_module = l.contains("mod ") && !path.ends_with(&lib_file);
                l.to_lowercase().contains("handover") && (l.contains("#[path") || l.contains("include!") || by_module)
            });
            assert!(!included, "{} includes the hand-over", path.display());
        }
    }
}
