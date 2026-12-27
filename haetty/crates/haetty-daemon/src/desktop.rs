#[cfg(target_os = "linux")]
mod dbus;
pub(crate) mod input;
#[cfg(target_os = "linux")]
mod pipewire;
#[cfg(target_os = "linux")]
mod portal;
mod source;
#[cfg(all(test, target_os = "linux"))]
pub(crate) mod testx;
#[cfg(target_os = "linux")]
mod x11;
#[cfg(target_os = "linux")]
pub(crate) mod xtest;

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use crossbeam_channel::{bounded, unbounded, Receiver, RecvTimeoutError, Sender, TryRecvError};
use haetty_desktop::input::InputState;
use haetty_desktop::tiles::{Encoder, Frame};
use haetty_proto::desktop::{CursorPos, DeskId, Opened, Rect, Source, Update};
use haetty_proto::wire::{ClientMsg, DaemonMsg, Role};

use self::source::{Captured, Source as FrameSource};
use crate::{now_ms, ClientId, Ev};

pub(crate) const MAX_DESKTOPS: usize = 2;
const FIRST_FRAME: Duration = Duration::from_secs(20);
const IDLE_POLL: Duration = Duration::from_millis(50);
const BACKLOG_POLL: Duration = Duration::from_millis(2);
const MAX_PENDING_DAMAGE: usize = 256;
const MAX_QUEUED_MESSAGES: usize = 16;
const CANCEL_PREFIX: &str = "req-";

type Made = Result<(Box<dyn FrameSource>, Source), String>;
pub(crate) type Factory = Arc<dyn Fn(Source) -> Made + Send + Sync>;

pub(crate) enum DeskEv {
    Opened { kind: &'static str, width: u16, height: u16 },
    Closed { reason: String, frames: u64, bytes: u64, duration_ms: u64, opened: bool },
}

enum Ctl {
    Credit(u64),
    Stop(String),
}

struct Desk {
    owner: ClientId,
    kind: Option<&'static str>,
    req: u64,
    ctl: Sender<Ctl>,
    thread: Option<std::thread::JoinHandle<()>>,
}

impl Drop for Desk {
    fn drop(&mut self) {
        let _ = self.ctl.send(Ctl::Stop("the daemon is ending".into()));
    }
}

pub(crate) struct Desks {
    map: HashMap<DeskId, Desk>,
    counter: u64,
    factory: Factory,
}

pub(crate) fn kind_name(k: Source) -> &'static str {
    match k {
        Source::Auto => "auto",
        Source::X11 => "x11",
        Source::Portal => "portal",
    }
}

#[cfg(target_os = "linux")]
fn wayland_socket_exists() -> bool {
    let Some(dir) = std::env::var_os("XDG_RUNTIME_DIR").map(PathBuf::from) else { return false };
    let Ok(rd) = std::fs::read_dir(dir) else { return false };
    rd.flatten().any(|e| {
        e.file_name().to_string_lossy().starts_with("wayland-")
            && !e.file_name().to_string_lossy().ends_with(".lock")
            && {
                use std::os::unix::fs::{FileTypeExt, MetadataExt};
                e.metadata().is_ok_and(|m| m.file_type().is_socket() && m.uid() == unsafe { libc::getuid() })
            }
    })
}

#[cfg(target_os = "linux")]
fn real_factory(state_dir: PathBuf) -> Factory {
    Arc::new(move |want| {
        let kind = match want {
            Source::Auto if wayland_socket_exists() => Source::Portal,
            Source::Auto => Source::X11,
            k => k,
        };
        let opened = match kind {
            Source::Portal => portal::open(&state_dir),
            _ => x11::open(haetty_proto::product::env("DESKTOP_DISPLAY").as_deref()),
        };
        opened.map(|s| (s, kind)).map_err(|e| e.to_string())
    })
}

#[cfg(not(target_os = "linux"))]
fn real_factory(state_dir: PathBuf) -> Factory {
    let _ = state_dir;
    Arc::new(|_| Err("desktops can be shown only from Linux machines".into()))
}

#[cfg(test)]
pub(crate) static TEST_FACTORIES: std::sync::Mutex<Vec<(PathBuf, Factory)>> = std::sync::Mutex::new(Vec::new());

fn factory_for(state_dir: &Path) -> Factory {
    #[cfg(test)]
    {
        let all = TEST_FACTORIES.lock().unwrap_or_else(|p| p.into_inner());
        if let Some((_, f)) = all.iter().find(|(d, _)| d == state_dir) {
            return f.clone();
        }
    }
    real_factory(state_dir.to_path_buf())
}

impl Desks {
    pub(crate) fn new(state_dir: &Path) -> Desks {
        Desks { map: HashMap::new(), counter: 0, factory: factory_for(state_dir) }
    }

    pub(crate) fn open(
        &mut self,
        owner: ClientId,
        role: Role,
        req: u64,
        want: Source,
        tx: Sender<DaemonMsg>,
        ev: Sender<Ev>,
    ) {
        let refuse = |reason: &str| {
            let _ = tx.send(DaemonMsg::DesktopOpened { req, opened: Opened::Refused { reason: reason.into() } });
        };
        if role != Role::Control {
            return refuse("only a Control client can show a desktop");
        }
        if self.map.len() >= MAX_DESKTOPS {
            return refuse("two desktops are open on this machine already");
        }
        self.counter += 1;
        let desk: DeskId = format!("d{:x}-{:x}", now_ms(), self.counter);
        let (ctl, rx) = unbounded();
        let run = Run {
            desk: desk.clone(),
            req,
            want,
            tx: tx.clone(),
            ev,
            ctl: rx,
            factory: self.factory.clone(),
            opened: std::cell::Cell::new(false),
        };
        match std::thread::Builder::new().name(format!("haetty-desk-{}", desk)).spawn(move || run.go()) {
            Ok(h) => {
                self.map.insert(desk, Desk { owner, kind: None, req, ctl, thread: Some(h) });
            }
            Err(e) => refuse(&format!("could not start the capture thread: {e}")),
        }
    }

    pub(crate) fn next(&self, owner: ClientId, desk: &str, seq: u64) {
        if let Some(d) = self.map.get(desk).filter(|d| d.owner == owner) {
            let _ = d.ctl.send(Ctl::Credit(seq));
        }
    }

    pub(crate) fn close(&self, owner: ClientId, desk: &str) {
        let wanted = match desk.strip_prefix(CANCEL_PREFIX) {
            Some(n) => n.parse::<u64>().ok().map(|req| self.map.values().find(|d| d.owner == owner && d.req == req)),
            None => Some(self.map.get(desk).filter(|d| d.owner == owner)),
        };
        if let Some(Some(d)) = wanted {
            let _ = d.ctl.send(Ctl::Stop("closed by the window".into()));
        }
    }

    pub(crate) fn gone(&self, owner: ClientId) {
        for d in self.map.values().filter(|d| d.owner == owner) {
            let _ = d.ctl.send(Ctl::Stop("the window is gone".into()));
        }
    }

    pub(crate) fn opened(&mut self, desk: &str, kind: &'static str) {
        if let Some(d) = self.map.get_mut(desk) {
            d.kind = Some(kind);
        }
    }

    pub(crate) fn kind_of(&self, owner: ClientId, desk: &str) -> Option<&'static str> {
        self.map.get(desk).filter(|d| d.owner == owner).and_then(|d| d.kind)
    }

    pub(crate) fn ended(&mut self, desk: &str) {
        if let Some(mut d) = self.map.remove(desk) {
            if let Some(h) = d.thread.take() {
                let _ = h.join();
            }
        }
    }

    #[cfg(test)]
    pub(crate) fn count(&self) -> usize {
        self.map.len()
    }
}

struct Run {
    desk: DeskId,
    req: u64,
    want: Source,
    tx: Sender<DaemonMsg>,
    ev: Sender<Ev>,
    ctl: Receiver<Ctl>,
    factory: Factory,
    opened: std::cell::Cell<bool>,
}

fn union(a: Option<Vec<Rect>>, b: Option<Vec<Rect>>) -> Option<Vec<Rect>> {
    let (mut a, b) = (a?, b?);
    a.extend(b);
    (a.len() <= MAX_PENDING_DAMAGE).then_some(a)
}

struct Pend {
    damage: Option<Vec<Rect>>,
    cursor: Option<CursorPos>,
    stamp_ms: u64,
}

impl Pend {
    fn of(c: &Captured) -> Pend {
        Pend { damage: c.damage.clone(), cursor: c.cursor.clone(), stamp_ms: c.stamp_ms }
    }

    fn merged(self, c: &Captured) -> Pend {
        Pend { damage: union(self.damage, c.damage.clone()), cursor: c.cursor.clone(), stamp_ms: c.stamp_ms }
    }
}

impl Run {
    fn go(self) {
        let started = Instant::now();
        let (mut frames, mut bytes) = (0u64, 0u64);
        let reason = self.serve(&mut frames, &mut bytes);
        let duration_ms = started.elapsed().as_millis() as u64;
        if self.opened.get() {
            let _ = self.tx.send(DaemonMsg::DesktopClosed { desk: self.desk.clone(), reason: reason.clone() });
        }
        let _ = self.ev.send(Ev::Desktop(
            self.desk.clone(),
            DeskEv::Closed { reason, frames, bytes, duration_ms, opened: self.opened.get() },
        ));
    }

    fn refuse(&self, reason: String) -> String {
        let _ = self.tx.send(DaemonMsg::DesktopOpened { req: self.req, opened: Opened::Refused { reason } });
        String::new()
    }

    fn stop_requested(&self) -> Option<String> {
        loop {
            match self.ctl.try_recv() {
                Ok(Ctl::Stop(r)) => return Some(r),
                Ok(Ctl::Credit(_)) => {}
                Err(TryRecvError::Empty) => return None,
                Err(TryRecvError::Disconnected) => return Some("the daemon is ending".into()),
            }
        }
    }

    fn open_source(&self) -> Result<Made, String> {
        let (rtx, rrx) = bounded(1);
        let (factory, want) = (self.factory.clone(), self.want);
        let spawned = std::thread::Builder::new().name(format!("haetty-open-{}", self.desk)).spawn(move || {
            let _ = rtx.send(factory(want));
        });
        if let Err(e) = spawned {
            return Ok(Err(format!("could not start the opener: {e}")));
        }
        loop {
            if let Some(r) = self.stop_requested() {
                return Err(r);
            }
            match rrx.recv_timeout(IDLE_POLL) {
                Ok(v) => return Ok(v),
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => return Ok(Err("the screen could not be opened".into())),
            }
        }
    }

    fn serve(&self, frames: &mut u64, bytes: &mut u64) -> String {
        let (mut src, kind) = match self.open_source() {
            Err(stopped) => return stopped,
            Ok(Err(e)) => return self.refuse(e),
            Ok(Ok(v)) => v,
        };
        let first_by = Instant::now() + FIRST_FRAME;
        let (first, first_width, first_height) = loop {
            if let Some(r) = self.stop_requested() {
                return r;
            }
            match src.wait(IDLE_POLL) {
                Ok(Some(c)) => break (Pend::of(c), c.width, c.height),
                Ok(None) if Instant::now() < first_by => {}
                Ok(None) => return self.refuse("the screen gave no picture".into()),
                Err(e) => return self.refuse(e.to_string()),
            }
        };
        let (Ok(width), Ok(height)) = (u16::try_from(first_width), u16::try_from(first_height)) else {
            return self.refuse("the screen is larger than 65535 pixels".into());
        };
        let opened = Opened::Ready { desk: self.desk.clone(), width, height, kind };
        self.opened.set(true);
        let _ = self.tx.send(DaemonMsg::DesktopOpened { req: self.req, opened });
        let _ = self.ev.send(Ev::Desktop(self.desk.clone(), DeskEv::Opened { kind: kind_name(kind), width, height }));

        let mut enc = Encoder::new();
        let (mut seq, mut credit) = (0u64, true);
        let mut pend = Some(first);
        loop {
            match self.ctl.try_recv() {
                Ok(Ctl::Stop(r)) => return r,
                Ok(Ctl::Credit(s)) => {
                    if s == seq && !credit {
                        credit = true;
                    }
                    continue;
                }
                Err(TryRecvError::Disconnected) => return "the daemon is ending".into(),
                Err(TryRecvError::Empty) => {}
            }
            let room = self.tx.len() <= MAX_QUEUED_MESSAGES;
            if credit && room {
                if let Some(p) = pend.take() {
                    let sent = match src.current() {
                        Some(f) => self.emit(&mut enc, &mut seq, f, &p, frames, bytes),
                        None => Ok(false),
                    };
                    match sent {
                        Ok(sent) => credit = !sent,
                        Err(r) => return r,
                    }
                    continue;
                }
            }
            let poll = if room && pend.is_some() { BACKLOG_POLL } else { IDLE_POLL };
            match src.wait(poll) {
                Ok(Some(c)) if credit && room => match self.emit(&mut enc, &mut seq, c, &Pend::of(c), frames, bytes) {
                    Ok(sent) => credit = !sent,
                    Err(r) => return r,
                },
                Ok(Some(c)) => {
                    pend = Some(match pend.take() {
                        None => Pend::of(c),
                        Some(p) => p.merged(c),
                    });
                }
                Ok(None) => {}
                Err(e) => return e.to_string(),
            }
        }
    }

    fn emit(
        &self,
        enc: &mut Encoder,
        seq: &mut u64,
        frame: &Captured,
        pend: &Pend,
        frames: &mut u64,
        bytes: &mut u64,
    ) -> Result<bool, String> {
        let (Ok(width), Ok(height)) = (u16::try_from(frame.width), u16::try_from(frame.height)) else {
            return Ok(false);
        };
        let picture = Frame { width, height, stride: frame.stride, bgrx: &frame.data };
        let updates =
            enc.encode(&self.desk, *seq + 1, pend.stamp_ms, picture, pend.damage.as_deref(), pend.cursor.clone());
        if updates.is_empty() {
            return Ok(false);
        }
        *seq += 1;
        *frames += 1;
        for u in updates {
            *bytes += update_size(&u);
            if self.tx.send(DaemonMsg::DesktopUpdate(u)).is_err() {
                return Err("the window is gone".into());
            }
        }
        Ok(true)
    }
}

fn update_size(u: &Update) -> u64 {
    use haetty_proto::desktop::Op;
    u.ops
        .iter()
        .map(|o| match o {
            Op::Tile { data, .. } => data.0.len() as u64 + 12,
            _ => 12,
        })
        .sum::<u64>()
        + 32
}

pub(crate) struct DeskInput {
    pub(crate) gate: input::Gate<input::Display>,
    setting: input::SettingFile,
}

#[cfg(test)]
pub(crate) static TEST_INPUT: std::sync::Mutex<Vec<(PathBuf, PathBuf, String)>> = std::sync::Mutex::new(Vec::new());

impl DeskInput {
    pub(crate) fn new(state_dir: &Path) -> DeskInput {
        #[cfg(test)]
        let (config, display) = {
            let mut config = haetty_proto::paths::config_dir().join("config");
            let mut display = haetty_proto::product::env("DESKTOP_DISPLAY");
            let all = TEST_INPUT.lock().unwrap_or_else(|p| p.into_inner());
            if let Some((_, c, d)) = all.iter().find(|(s, _, _)| s == state_dir) {
                config = c.clone();
                display = Some(d.clone());
            }
            (config, display)
        };
        #[cfg(not(test))]
        let (config, display) = {
            let _ = state_dir;
            (haetty_proto::paths::config_dir().join("config"), haetty_proto::product::env("DESKTOP_DISPLAY"))
        };
        DeskInput { gate: input::Gate::new(input::Display::new(display)), setting: input::SettingFile::new(config) }
    }
}

impl crate::Daemon {
    pub(crate) fn desktop_input(&mut self, c: ClientId, m: ClientMsg) {
        let Some(role) = self.clients.get(&c).map(|cl| cl.role) else { return };
        let msg = match m {
            ClientMsg::DesktopInput(a) => input::Msg::Arm(a),
            ClientMsg::DesktopKey(k) => input::Msg::Key(k),
            ClientMsg::DesktopPointer(p) => input::Msg::Pointer(p),
            ClientMsg::DesktopButton(b) => input::Msg::Button(b),
            ClientMsg::DesktopWheel(w) => input::Msg::Wheel(w),
            _ => return,
        };
        let desk = msg.desk().to_string();
        let arming = matches!(&msg, input::Msg::Arm(a) if a.on);
        if arming {
            match self.desktops.kind_of(c, &desk) {
                Some("x11") => {}
                Some(_) => return self.input_state(c, &desk, InputState::refused("input works on X11 desktops only")),
                None => return self.input_state(c, &desk, InputState::refused("this desktop is not open")),
            }
        }
        let now = Instant::now();
        let setting_on = self.desk_input.setting.on(now, arming);
        let held = self.any_session_input_held();
        let hold = move || held;
        let ctx = input::Ctx { client: c, role, setting_on, hold: &hold, now };
        let verdict = self.desk_input.gate.handle(&ctx, &msg);
        match verdict {
            input::Verdict::Done | input::Verdict::Dropped => {}
            input::Verdict::Granted => self.input_state(c, &desk, InputState::Granted),
            input::Verdict::Denied(what) => self.denied(c, what),
            input::Verdict::Refused(why) => self.input_refused(c, &desk, why),
        }
        if matches!(&msg, input::Msg::Arm(a) if !a.on) {
            self.flush_input_counts();
        }
    }

    fn input_state(&self, c: ClientId, desk: &str, state: InputState) {
        self.reply(c, DaemonMsg::DesktopInputState { desk: desk.to_string(), state });
    }

    fn input_refused(&mut self, c: ClientId, desk: &str, why: input::Refusal) {
        if let Some(what) = why.denied() {
            self.denied(c, what);
        }
        self.input_state(c, desk, InputState::refused(why.reason()));
        self.event("desktop_input_refused", "", &[("reason", why.reason())]);
        self.flush_input_counts();
    }

    pub(crate) fn flush_input_counts(&mut self) {
        let (events, refused, dropped) = self.desk_input.gate.take_counts();
        if events + refused + dropped > 0 {
            let (e, r, d) = (events.to_string(), refused.to_string(), dropped.to_string());
            self.event("desktop_input", "", &[("events", &e), ("refused", &r), ("dropped", &d)]);
        }
    }

    pub(crate) fn desktop_hold_check(&mut self) {
        if !self.desk_input.gate.any_armed() {
            return;
        }
        let held = self.any_session_input_held();
        let hold = move || held;
        for n in self.desk_input.gate.hold_changed(&hold) {
            self.input_refused(n.client, &n.desk, n.refusal);
        }
        let setting_on = self.desk_input.setting.on(Instant::now(), false);
        for n in self.desk_input.gate.setting_changed(setting_on) {
            self.input_refused(n.client, &n.desk, n.refusal);
        }
    }

    pub(crate) fn desktop_input_gone(&mut self, c: ClientId) {
        self.desk_input.gate.client_gone(c);
        self.flush_input_counts();
    }

    pub(crate) fn desktop_open(&mut self, c: ClientId, req: u64, want: Source) {
        let Some(cl) = self.clients.get(&c) else { return };
        let (role, tx) = (cl.role, cl.tx.clone());
        self.desktops.open(c, role, req, want, tx, self.tx.clone());
    }

    pub(crate) fn desktop_next(&mut self, c: ClientId, desk: &str, seq: u64) {
        self.desktops.next(c, desk, seq);
    }

    pub(crate) fn desktop_close(&mut self, c: ClientId, desk: &str) {
        self.desktops.close(c, desk);
    }

    pub(crate) fn desktop_event(&mut self, desk: &str, e: DeskEv) {
        match e {
            DeskEv::Opened { kind, width, height } => {
                self.desktops.opened(desk, kind);
                let (w, h) = (width.to_string(), height.to_string());
                self.event("desktop_opened", "", &[("desk", desk), ("kind", kind), ("width", &w), ("height", &h)]);
            }
            DeskEv::Closed { reason, frames, bytes, duration_ms, opened } => {
                self.desktops.ended(desk);
                self.desk_input.gate.close_desk(desk);
                self.flush_input_counts();
                if opened {
                    let (f, b, d) = (frames.to_string(), bytes.to_string(), duration_ms.to_string());
                    self.event(
                        "desktop_closed",
                        "",
                        &[("desk", desk), ("reason", &reason), ("frames", &f), ("bytes", &b), ("duration_ms", &d)],
                    );
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use haetty_proto::desktop::Op;
    use haetty_proto::wire::{read_msg, write_msg, ClientMsg, Role as R, Via, MAGIC, VERSION};
    use haetty_proto::Client;
    use std::sync::atomic::{AtomicU64, Ordering};

    struct Fake {
        frame: Captured,
        n: u8,
        limit: Option<u8>,
    }

    impl Fake {
        fn boxed(limit: Option<u8>) -> Box<dyn FrameSource> {
            let frame = Captured {
                width: 128,
                height: 64,
                stride: 512,
                data: vec![0; 512 * 64],
                damage: None,
                cursor: None,
                stamp_ms: 0,
            };
            Box::new(Fake { frame, n: 0, limit })
        }
    }

    impl FrameSource for Fake {
        fn wait(&mut self, timeout: Duration) -> std::io::Result<Option<&Captured>> {
            std::thread::sleep(timeout.min(Duration::from_millis(3)));
            if self.limit.is_some_and(|l| self.n >= l) {
                return Err(std::io::Error::other("the fake screen ended"));
            }
            self.n = self.n.wrapping_add(1);
            let n = self.n;
            for px in self.frame.data.chunks_mut(4) {
                px.copy_from_slice(&[n, n, n, 0]);
            }
            self.frame.stamp_ms = now_ms();
            Ok(Some(&self.frame))
        }

        fn current(&self) -> Option<&Captured> {
            Some(&self.frame)
        }
    }

    fn fake_factory(limit: Option<u8>) -> Factory {
        Arc::new(move |k| Ok((Fake::boxed(limit), if k == Source::Auto { Source::X11 } else { k })))
    }

    fn desks(limit: Option<u8>) -> Desks {
        Desks { map: HashMap::new(), counter: 0, factory: fake_factory(limit) }
    }

    fn next_msg(rx: &Receiver<DaemonMsg>) -> Option<DaemonMsg> {
        rx.recv_timeout(Duration::from_secs(5)).ok()
    }

    fn opened_desk(rx: &Receiver<DaemonMsg>) -> DeskId {
        match next_msg(rx) {
            Some(DaemonMsg::DesktopOpened { opened: Opened::Ready { desk, width, height, .. }, .. }) => {
                assert_eq!((width, height), (128, 64));
                desk
            }
            other => panic!("expected an opened desktop, got {other:?}"),
        }
    }

    fn update(rx: &Receiver<DaemonMsg>) -> Update {
        match next_msg(rx) {
            Some(DaemonMsg::DesktopUpdate(u)) => u,
            other => panic!("expected an update, got {other:?}"),
        }
    }

    #[test]
    fn a_frame_is_sent_only_while_the_window_holds_a_credit_and_only_the_last_seq_gives_one() {
        let mut d = desks(None);
        let (tx, rx) = unbounded();
        let (ev, _evr) = unbounded();
        d.open(1, R::Control, 7, Source::X11, tx, ev);
        let desk = opened_desk(&rx);
        let first = update(&rx);
        assert_eq!((first.seq, first.reset), (1, true));
        assert!(rx.recv_timeout(Duration::from_millis(300)).is_err(), "no second picture without a credit");
        d.next(1, &desk, 5);
        d.next(2, &desk, 1);
        assert!(rx.recv_timeout(Duration::from_millis(300)).is_err(), "a wrong seq or another client gives none");
        d.next(1, &desk, 1);
        let second = update(&rx);
        assert_eq!((second.seq, second.reset), (2, false));
        assert!(second.ops.iter().all(|o| matches!(o, Op::Fill { .. } | Op::Tile { .. } | Op::Copy { .. })));
        d.next(1, &desk, 2);
        d.next(1, &desk, 2);
        assert_eq!(update(&rx).seq, 3);
        assert!(rx.recv_timeout(Duration::from_millis(300)).is_err(), "a credit is not kept twice");
        d.close(1, &desk);
    }

    #[test]
    fn at_most_two_desktops_are_open_and_only_a_control_client_may_open() {
        let mut d = desks(None);
        let (ev, _evr) = unbounded();
        let mut rxs = Vec::new();
        for owner in 1..=2 {
            let (tx, rx) = unbounded();
            d.open(owner, R::Control, 1, Source::X11, tx, ev.clone());
            opened_desk(&rx);
            rxs.push(rx);
        }
        let (tx, rx) = unbounded();
        d.open(3, R::Control, 9, Source::X11, tx, ev.clone());
        match next_msg(&rx) {
            Some(DaemonMsg::DesktopOpened { req: 9, opened: Opened::Refused { reason } }) => {
                assert_eq!(reason, "two desktops are open on this machine already")
            }
            other => panic!("{other:?}"),
        }
        for role in [R::Observe, R::View, R::Report, R::Task] {
            let (tx, rx) = unbounded();
            d.open(4, role, 2, Source::X11, tx, ev.clone());
            assert!(matches!(next_msg(&rx), Some(DaemonMsg::DesktopOpened { opened: Opened::Refused { .. }, .. })));
        }
        assert_eq!(d.count(), 2);
        d.gone(1);
        d.gone(2);
    }

    #[test]
    fn a_desktop_closes_when_its_client_is_gone_and_the_thread_is_joined() {
        let mut d = desks(None);
        let (tx, rx) = unbounded();
        let (ev, evr) = unbounded();
        d.open(1, R::Control, 1, Source::X11, tx, ev);
        let desk = opened_desk(&rx);
        let _ = update(&rx);
        d.gone(1);
        loop {
            match next_msg(&rx) {
                Some(DaemonMsg::DesktopClosed { desk: closed, reason }) => {
                    assert_eq!((closed, reason.as_str()), (desk.clone(), "the window is gone"));
                    break;
                }
                Some(DaemonMsg::DesktopUpdate(_)) => {}
                other => panic!("{other:?}"),
            }
        }
        let mut seen_closed = false;
        while let Ok(Ev::Desktop(id, e)) = evr.recv_timeout(Duration::from_secs(5)) {
            if let DeskEv::Closed { frames, opened, .. } = e {
                assert_eq!((id.as_str(), frames, opened), (desk.as_str(), 1, true));
                seen_closed = true;
                break;
            }
        }
        assert!(seen_closed);
        d.ended(&desk);
        assert_eq!(d.count(), 0);
    }

    #[test]
    fn a_source_that_fails_ends_the_desktop_with_its_reason_and_one_that_cannot_open_is_refused() {
        let mut d = desks(Some(1));
        let (tx, rx) = unbounded();
        let (ev, _evr) = unbounded();
        d.open(1, R::Control, 1, Source::X11, tx, ev.clone());
        opened_desk(&rx);
        loop {
            match next_msg(&rx) {
                Some(DaemonMsg::DesktopClosed { reason, .. }) => {
                    assert_eq!(reason, "the fake screen ended");
                    break;
                }
                Some(DaemonMsg::DesktopUpdate(_)) => {}
                other => panic!("{other:?}"),
            }
        }
        let mut d =
            Desks { map: HashMap::new(), counter: 0, factory: Arc::new(|_| Err("no display here".to_string())) };
        let (tx, rx) = unbounded();
        d.open(1, R::Control, 4, Source::Auto, tx, ev);
        assert!(matches!(
            next_msg(&rx),
            Some(DaemonMsg::DesktopOpened { req: 4, opened: Opened::Refused { reason } }) if reason == "no display here"
        ));
        assert!(rx.recv_timeout(Duration::from_millis(300)).is_err(), "a refusal is not followed by a close");
    }

    #[test]
    fn a_window_that_stops_reading_cannot_make_the_daemon_queue_pictures_without_bound() {
        let mut d = desks(None);
        let (tx, rx) = unbounded();
        let (ev, _evr) = unbounded();
        d.open(1, R::Control, 7, Source::X11, tx, ev);
        let desk = opened_desk(&rx);
        for _ in 0..40 {
            for s in 1..=200 {
                d.next(1, &desk, s);
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        assert!(rx.len() <= MAX_QUEUED_MESSAGES + 8, "{} messages are queued", rx.len());
        d.close(1, &desk);
    }

    #[test]
    fn a_desktop_closed_while_it_is_still_opening_ends_at_once_and_sends_nothing() {
        let (release, wait) = bounded::<()>(1);
        let factory: Factory = Arc::new(move |_| {
            let _ = wait.recv();
            Err("late".to_string())
        });
        let mut d = Desks { map: HashMap::new(), counter: 0, factory };
        let (tx, rx) = unbounded();
        let (ev, evr) = unbounded();
        d.open(1, R::Control, 7, Source::Portal, tx, ev);
        d.close(2, "req-7");
        d.close(1, "req-8");
        d.close(1, "req-x");
        assert!(evr.recv_timeout(Duration::from_millis(300)).is_err(), "only the owner's own request cancels");
        d.close(1, "req-7");
        match evr.recv_timeout(Duration::from_secs(5)) {
            Ok(Ev::Desktop(id, DeskEv::Closed { opened, reason, .. })) => {
                assert!(!opened);
                assert_eq!(reason, "closed by the window");
                d.ended(&id);
            }
            _ => panic!("the opening desktop did not end"),
        }
        assert_eq!(d.count(), 0);
        drop(release);
        assert!(rx.recv_timeout(Duration::from_millis(300)).is_err(), "nothing is sent for a cancelled open");
    }

    static CASE: AtomicU64 = AtomicU64::new(0);

    fn start(name: &str) -> (haetty_proto::paths::Endpoint, std::path::PathBuf) {
        let dir = haetty_testkit::run_dir(&format!("desktop-{name}-{}", CASE.fetch_add(1, Ordering::SeqCst)));
        let ep = haetty_proto::paths::Endpoint(haetty_testkit::platform::endpoint_path(&dir));
        let state = dir.join("state");
        TEST_FACTORIES.lock().unwrap_or_else(|p| p.into_inner()).push((state.clone(), fake_factory(None)));
        let cfg = crate::Config {
            endpoint: ep.clone(),
            state_dir: state,
            run_dir: dir.join("rt"),
            idle_exit: Some(Duration::from_secs(1)),
            health_every: crate::HEALTH_EVERY,
        };
        crate::spawn(cfg);
        let end = Instant::now() + Duration::from_secs(30);
        while Client::connect(&ep, R::Observe, "probe").is_err() {
            assert!(Instant::now() < end, "daemon did not come up");
            std::thread::sleep(Duration::from_millis(20));
        }
        (ep, dir)
    }

    #[test]
    fn a_control_client_gets_the_picture_and_an_observe_client_gets_denied_and_nothing_of_it() {
        let (ep, dir) = start("flow");
        let control = Client::connect(&ep, R::Control, "ctl").unwrap();
        let (wtx, wrx) = unbounded();
        let desktop = control
            .open_desktop(
                Source::Auto,
                Arc::new(move || {
                    let _ = wtx.send(());
                }),
            )
            .unwrap();

        let mut raw = haetty_proto::transport::dial(&ep, Duration::from_secs(5));
        let haetty_proto::transport::Dial::Connected(stream) = &mut raw else { panic!("no connection") };
        write_msg(
            stream,
            &ClientMsg::Hello {
                magic: MAGIC,
                version: VERSION,
                role: R::Observe,
                name: "obs".into(),
                via: Via::Direct,
            },
        )
        .unwrap();
        assert!(matches!(read_msg::<DaemonMsg>(stream).unwrap(), DaemonMsg::Welcome { .. }));
        let mut reader = stream.try_clone().unwrap();
        let (mtx, mrx) = unbounded();
        std::thread::spawn(move || {
            while let Ok(m) = read_msg::<DaemonMsg>(&mut reader) {
                if mtx.send(m).is_err() {
                    break;
                }
            }
        });
        for m in [
            ClientMsg::DesktopOpen { req: 3, source: Source::X11 },
            ClientMsg::DesktopNext { desk: "d".into(), seq: 1 },
            ClientMsg::DesktopClose { desk: "d".into() },
        ] {
            write_msg(stream, &m).unwrap();
        }

        let end = Instant::now() + Duration::from_secs(10);
        let mut taken = 0;
        let mut denied = 0;
        let mut others = Vec::new();
        while Instant::now() < end && (taken < 5 || denied < 3) {
            if wrx.recv_timeout(Duration::from_millis(20)).is_ok() {
                if let Some(t) = desktop.take() {
                    desktop.with_canvas(|c| assert_eq!((c.width, c.height), (128, 64)));
                    assert!(t.seq > taken);
                    taken = t.seq;
                    desktop.drawn(t.seq);
                }
            }
            while let Ok(m) = mrx.try_recv() {
                match m {
                    DaemonMsg::Denied { what } => {
                        assert!(what.starts_with("Desktop"), "{what}");
                        denied += 1;
                    }
                    other => others.push(other),
                }
            }
        }
        assert!(taken >= 5, "the control client drew {taken} pictures");
        assert_eq!(denied, 3, "each of the three messages is denied for Observe");
        assert!(
            others.iter().all(|m| !matches!(
                m,
                DaemonMsg::DesktopOpened { .. } | DaemonMsg::DesktopUpdate(_) | DaemonMsg::DesktopClosed { .. }
            )),
            "{others:?}"
        );
        assert_eq!(desktop.state(), haetty_proto::DesktopState::Open);
        drop(desktop);
        drop(control);
        haetty_testkit::remove_dir_all(&dir);
    }

    #[test]
    fn a_view_client_never_opens_a_desktop() {
        let (ep, dir) = start("view");
        let obs = Client::connect(&ep, R::Observe, "obs").unwrap();
        assert!(obs.open_desktop(Source::Auto, Arc::new(|| {})).is_err());
        drop(obs);
        haetty_testkit::remove_dir_all(&dir);
    }

    #[test]
    fn an_arm_for_a_desktop_that_is_not_open_is_refused() {
        let (ep, dir) = start("noarm");
        let mut raw = haetty_proto::transport::dial(&ep, Duration::from_secs(5));
        let haetty_proto::transport::Dial::Connected(stream) = &mut raw else { panic!("no connection") };
        let hello =
            ClientMsg::Hello { magic: MAGIC, version: VERSION, role: R::Control, name: "ctl".into(), via: Via::Direct };
        write_msg(stream, &hello).unwrap();
        assert!(matches!(read_msg::<DaemonMsg>(stream).unwrap(), DaemonMsg::Welcome { .. }));
        let arm = haetty_desktop::input::Arm { desk: "d9".into(), on: true };
        write_msg(stream, &ClientMsg::DesktopInput(arm)).unwrap();
        let state = loop {
            match read_msg::<DaemonMsg>(stream).unwrap() {
                DaemonMsg::DesktopInputState { desk, state } => break (desk, state),
                _ => continue,
            }
        };
        assert_eq!(state.0, "d9");
        assert!(
            matches!(&state.1, haetty_desktop::input::InputState::Refused { reason } if reason == "this desktop is not open"),
            "an arm with no open desktop must be refused"
        );
        haetty_testkit::remove_dir_all(&dir);
    }

    #[cfg(not(target_os = "linux"))]
    #[test]
    fn a_machine_without_linux_opens_no_desktop_so_no_input_can_be_armed() {
        let factory = real_factory(std::path::PathBuf::new());
        for want in [Source::Auto, Source::X11, Source::Portal] {
            match factory(want) {
                Ok(_) => panic!("a desktop opened off Linux for {want:?}"),
                Err(e) => assert_eq!(e, "desktops can be shown only from Linux machines"),
            }
        }
    }

    #[cfg(target_os = "linux")]
    mod x11_input {
        use super::*;
        use crate::desktop::testx::{Client as Watch, Seen, Server};
        use haetty_desktop::input::{Arm, Button as PadButton, Key, Pointer, Wheel};
        use haetty_proto::wire::{CreateSpec, Grid, Secret};
        use haetty_proto::DesktopState;

        fn start_input(name: &str, display: &str, config: &str) -> (haetty_proto::paths::Endpoint, std::path::PathBuf) {
            let dir = haetty_testkit::run_dir(&format!("desktop-{name}-{}", CASE.fetch_add(1, Ordering::SeqCst)));
            let ep = haetty_proto::paths::Endpoint(haetty_testkit::platform::endpoint_path(&dir));
            let state = dir.join("state");
            let file = dir.join("config");
            std::fs::write(&file, config).unwrap();
            TEST_FACTORIES.lock().unwrap_or_else(|p| p.into_inner()).push((state.clone(), fake_factory(None)));
            TEST_INPUT.lock().unwrap_or_else(|p| p.into_inner()).push((state.clone(), file, display.to_string()));
            crate::spawn(crate::Config {
                endpoint: ep.clone(),
                state_dir: state,
                run_dir: dir.join("rt"),
                idle_exit: Some(Duration::from_secs(1)),
                health_every: crate::HEALTH_EVERY,
            });
            let end = Instant::now() + Duration::from_secs(30);
            while Client::connect(&ep, R::Observe, "probe").is_err() {
                assert!(Instant::now() < end, "daemon did not come up");
                std::thread::sleep(Duration::from_millis(20));
            }
            (ep, dir)
        }

        fn open_desk(c: &Client) -> haetty_proto::Desktop {
            let desktop = c.open_desktop(Source::X11, Arc::new(|| {})).unwrap();
            let end = Instant::now() + Duration::from_secs(10);
            while desktop.state() != DesktopState::Open {
                assert!(Instant::now() < end, "the desktop did not open");
                std::thread::sleep(Duration::from_millis(10));
            }
            desktop
        }

        fn answer(d: &haetty_proto::Desktop) -> InputState {
            let end = Instant::now() + Duration::from_secs(5);
            loop {
                if let Some(s) = d.take_input_state() {
                    return s;
                }
                assert!(Instant::now() < end, "no answer about the input");
                std::thread::sleep(Duration::from_millis(10));
            }
        }

        fn denied(c: &Client) -> String {
            let end = Instant::now() + Duration::from_secs(5);
            while Instant::now() < end {
                if let Some(DaemonMsg::Denied { what }) = c.next_reply(Duration::from_millis(100)) {
                    return what;
                }
            }
            panic!("no Denied");
        }

        fn arm(d: &haetty_proto::Desktop, on: bool) {
            assert!(d.send_input(ClientMsg::DesktopInput(Arm { desk: d.id().unwrap(), on })));
        }

        fn key(d: &haetty_proto::Desktop, keysym: u32, code: u16, down: bool) {
            assert!(d.send_input(ClientMsg::DesktopKey(Key { desk: d.id().unwrap(), keysym, code, down })));
        }

        #[test]
        fn a_window_types_and_points_through_the_daemon_into_a_private_xvfb_and_nothing_stays_down() {
            let Some(x) = Server::start("128x64x24") else {
                eprintln!("skipped: Xvfb is not installed");
                return;
            };
            let watch = Watch::new(&x.display);
            let (ep, _dir) = start_input("typing", &x.display, "font-size = 12\ndesktop-input = on\n");
            let control = Client::connect(&ep, R::Control, "ctl").unwrap();
            let desk = open_desk(&control);
            let id = desk.id().unwrap();

            key(&desk, 0x61, 30, true);
            assert!(denied(&control).contains("not on for this desk"), "no key before the arm");
            assert!(watch.seen(0).is_empty());

            arm(&desk, true);
            assert_eq!(answer(&desk), InputState::Granted);
            key(&desk, 0x61, 30, true);
            key(&desk, 0x61, 30, false);
            assert_eq!(
                watch.seen(2),
                vec![Seen::Key { keycode: 38, down: true, state: 0 }, Seen::Key { keycode: 38, down: false, state: 0 }]
            );
            assert!(desk.send_input(ClientMsg::DesktopPointer(Pointer {
                desk: id.clone(),
                x: 10,
                y: 20,
                w: 128,
                h: 64
            })));
            watch.expect_pointer((10, 20));
            assert!(desk.send_input(ClientMsg::DesktopPointer(Pointer {
                desk: id.clone(),
                x: 50,
                y: 50,
                w: 1536,
                h: 864
            })));
            std::thread::sleep(Duration::from_millis(200));
            assert_eq!(watch.pointer(), (10, 20), "a position for another picture size moves nothing");
            assert!(desk.send_input(ClientMsg::DesktopButton(PadButton { desk: id.clone(), button: 1, down: true })));
            assert!(desk.send_input(ClientMsg::DesktopButton(PadButton { desk: id.clone(), button: 1, down: false })));
            assert!(desk.send_input(ClientMsg::DesktopWheel(Wheel { desk: id.clone(), dx: 0, dy: 120 })));
            assert_eq!(
                watch.seen(4),
                vec![
                    Seen::Button { button: 1, down: true },
                    Seen::Button { button: 1, down: false },
                    Seen::Button { button: 4, down: true },
                    Seen::Button { button: 4, down: false },
                ]
            );

            key(&desk, 0xffe3, 29, true);
            key(&desk, 0x63, 46, true);
            assert_eq!(watch.seen(2).len(), 2);
            assert!(watch.down() >= 2);
            arm(&desk, false);
            assert_eq!(watch.seen(2).len(), 2, "both keys are released at the disarm");
            assert_eq!(watch.down(), 0);
            key(&desk, 0x61, 30, true);
            assert!(denied(&control).contains("not on for this desk"));

            let observer = Client::connect(&ep, R::Observe, "obs").unwrap();
            observer
                .send(&ClientMsg::DesktopKey(Key { desk: id.clone(), keysym: 0x61, code: 30, down: true }))
                .unwrap();
            observer.send(&ClientMsg::DesktopInput(Arm { desk: id, on: true })).unwrap();
            assert!(denied(&observer).starts_with("DesktopKey"));
            assert!(denied(&observer).starts_with("DesktopInput"));
            assert!(watch.seen(0).is_empty());
        }

        #[test]
        fn the_machines_setting_off_or_a_desktop_that_is_not_x11_gives_no_input() {
            let Some(x) = Server::start("128x64x24") else {
                eprintln!("skipped: Xvfb is not installed");
                return;
            };
            let watch = Watch::new(&x.display);
            let (ep, dir) = start_input("setting", &x.display, "desktop-input = off\n");
            let control = Client::connect(&ep, R::Control, "ctl").unwrap();
            let desk = open_desk(&control);
            arm(&desk, true);
            assert_eq!(answer(&desk), InputState::refused("desktop-input is off on this machine"));
            std::fs::write(dir.join("config"), "desktop-input = on\n").unwrap();
            arm(&desk, true);
            assert_eq!(answer(&desk), InputState::Granted, "an arm request reads the file again");
            key(&desk, 0x61, 30, true);
            assert_eq!(watch.seen(1).len(), 1);
            std::fs::write(dir.join("config"), "desktop-input = off  \n").unwrap();
            std::thread::sleep(Duration::from_millis(2100));
            key(&desk, 0x61, 30, false);
            assert_eq!(answer(&desk), InputState::refused("desktop-input is off on this machine"));
            let seen = watch.seen(1);
            assert_eq!(seen.last(), Some(&Seen::Key { keycode: 38, down: false, state: 0 }), "the held key is let go");
            assert_eq!(watch.down(), 0);
        }

        fn sleeping_claude() -> CreateSpec {
            let (program, args) =
                haetty_testkit::platform::shell(haetty_testkit::platform::os("sleep 30", "Start-Sleep 30"));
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
                claude_integration: true,
                shell_integration: false,
                ide_integration: false,
                program_status: false,
                engine: String::new(),
            }
        }

        #[test]
        fn a_session_that_asks_or_works_refuses_input_releases_keys_and_nothing_re_arms_it() {
            let Some(x) = Server::start("128x64x24") else {
                eprintln!("skipped: Xvfb is not installed");
                return;
            };
            let watch = Watch::new(&x.display);
            let (ep, _dir) = start_input("hold", &x.display, "desktop-input = on\n");
            let control = Client::connect(&ep, R::Control, "ctl").unwrap();
            let session = control.create(sleeping_claude()).unwrap();
            let rep = Client::connect(&ep, R::Report, "hook").unwrap();
            let hook = |event: &str, json: &str, ts: u64| {
                rep.send(&ClientMsg::Hook {
                    session: Some(session.clone()),
                    event: event.into(),
                    json: Secret(json.into()),
                    ts_ms: ts,
                    snapshot: None,
                })
                .unwrap();
                assert!(rep.sync(Duration::from_secs(5)));
            };
            let desk = open_desk(&control);

            hook("UserPromptSubmit", "{}", 10);
            arm(&desk, true);
            assert_eq!(answer(&desk), InputState::refused("a session is working here"));
            assert!(denied(&control).contains("Claude is working"));
            hook("Stop", "{}", 11);
            arm(&desk, true);
            assert_eq!(answer(&desk), InputState::Granted);

            key(&desk, 0x61, 30, true);
            assert_eq!(watch.seen(1).len(), 1);
            hook("PermissionRequest", r#"{"tool_name":"Bash"}"#, 20);
            assert_eq!(answer(&desk), InputState::refused("a session asks here"));
            assert_eq!(watch.seen(1), vec![Seen::Key { keycode: 38, down: false, state: 0 }], "released at once");
            assert!(denied(&control).starts_with("desktop key while a permission dialog is open"));
            key(&desk, 0x62, 56, true);
            assert!(denied(&control).contains("not on for this desk"));
            assert!(watch.seen(0).is_empty(), "nothing reached the display while the question was open");

            hook("Stop", "{}", 40);
            key(&desk, 0x62, 56, true);
            assert!(denied(&control).contains("not on for this desk"), "the end of the turn arms nothing");
            assert!(watch.seen(0).is_empty());
            arm(&desk, true);
            assert_eq!(answer(&desk), InputState::Granted);
            key(&desk, 0x62, 56, true);
            assert_eq!(watch.seen(1).len(), 1);
        }
    }
}
