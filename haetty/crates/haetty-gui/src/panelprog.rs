use std::io;
use std::path::Path;
use std::sync::atomic::{AtomicU64, AtomicU8, Ordering};
use std::sync::Arc;
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use crossbeam_channel::{after, never, select, unbounded, Receiver, Sender};
use haetty_core::theme::Theme;
use haetty_core::{CommandSpec, GridSize, Session, SessionConfig, SessionEvent, SessionHandle, Snapshot};

use crate::panelview::{
    program_step, Confirmed, Draw, EndStep, Gate, ProgramCommand, ProgramStep, Situation, Visibility, END_STEPS,
};

const POLL: Duration = Duration::from_millis(50);
const TIMER_STEP: Duration = Duration::from_millis(16);
const SESSION_MARKERS: [&str; 6] = [
    "HAETTY_SESSION",
    haetty_proto::product::SESSION_ENV,
    haetty_cc::proxy::DIR_ENV,
    haetty_cc::proxy::SETTINGS_ENV,
    haetty_cc::proxy::PROXIED_ENV,
    haetty_cc::shell::POSIX_DIR_ENV,
];

pub const MIN_COLS: u16 = 4;

#[derive(Debug)]
pub enum Event {
    Frame(Box<Snapshot>),
    Ended(Option<u32>),
}

pub fn session_config(
    command: &ProgramCommand,
    home: &Path,
    theme: &Theme,
    cols: u16,
    rows: u16,
) -> Option<SessionConfig> {
    let (program, args) = command.words().split_first()?;
    let mut spec = CommandSpec::new(program).args(args).cwd(home);
    for key in SESSION_MARKERS {
        spec = spec.env_remove(key);
    }
    let mut cfg = SessionConfig::new(spec);
    cfg.terminal_env = true;
    cfg.scrollback_limit = 0;
    cfg.size = GridSize::new(cols, rows);
    cfg.apply_theme(theme);
    cfg.pty.end_grace = Some(end_grace(&END_STEPS));
    #[cfg(windows)]
    {
        cfg.pty.conpty_dir = Some(haetty_proto::paths::state_dir().join("conpty"));
    }
    Some(cfg)
}

fn end_grace(steps: &[EndStep]) -> Duration {
    steps.iter().map(|s| if let EndStep::Wait(d) = s { *d } else { Duration::ZERO }).sum()
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Sig {
    Term,
    Kill,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Target {
    pid: u32,
    start: Option<u64>,
}

#[cfg(target_os = "linux")]
pub(crate) fn start_of(pid: u32) -> Option<u64> {
    parse_start(&std::fs::read_to_string(format!("/proc/{pid}/stat")).ok()?)
}

#[cfg(target_os = "linux")]
fn parse_start(stat: &str) -> Option<u64> {
    let rest = &stat[stat.rfind(')')? + 1..];
    let mut fields = rest.split_whitespace();
    let state = fields.next()?;
    if matches!(state, "Z" | "X") {
        return None;
    }
    fields.nth(18)?.parse().ok()
}

#[cfg(not(target_os = "linux"))]
pub(crate) fn start_of(_: u32) -> Option<u64> {
    None
}

impl Target {
    fn of(pid: u32) -> Target {
        Target { pid, start: start_of(pid) }
    }

    fn alive(&self) -> bool {
        self.start.is_some() && start_of(self.pid) == self.start
    }

    #[cfg(unix)]
    fn signal(&self, sig: Sig) {
        if !self.alive() {
            return;
        }
        let n = if sig == Sig::Kill { libc::SIGKILL } else { libc::SIGTERM };
        let pid = self.pid as libc::pid_t;
        let leads = unsafe { libc::getpgid(pid) } == pid;
        unsafe { libc::kill(if leads { -pid } else { pid }, n) };
    }

    #[cfg(not(unix))]
    fn signal(&self, _: Sig) {}
}

fn end_session(mut session: Option<Session>, target: Target, steps: &[EndStep]) {
    for step in steps {
        match step {
            EndStep::Hangup => drop(session.take()),
            EndStep::Wait(d) => {
                let until = Instant::now() + *d;
                while target.alive() && Instant::now() < until {
                    thread::sleep(POLL);
                }
            }
            EndStep::Terminate => target.signal(Sig::Term),
            EndStep::Kill => target.signal(Sig::Kill),
        }
    }
    drop(session);
}

enum Ctl {
    Wake,
    Stop,
}

struct Forward {
    session: Session,
    run: u64,
    fps: u32,
    vis: Arc<AtomicU8>,
    ctl: Receiver<Ctl>,
    frames: Arc<AtomicU64>,
    steps: Vec<EndStep>,
    target: Target,
}

fn until(left: Duration) -> Option<Receiver<Instant>> {
    if !cfg!(windows) {
        return Some(after(left));
    }
    match left.checked_sub(TIMER_STEP) {
        Some(coarse) if !coarse.is_zero() => Some(after(coarse)),
        _ => {
            thread::sleep(left);
            None
        }
    }
}

fn forward(f: Forward, send: impl Fn(u64, Event)) {
    let Forward { session, run, fps, vis, ctl, frames, steps, target } = f;
    let mut gate = Gate::new(fps);
    let mut pending = false;
    loop {
        let wait = if pending {
            match gate.ask(Instant::now(), Visibility::from_bits(vis.load(Ordering::Relaxed))) {
                Draw::Now => {
                    pending = false;
                    if let Some(snap) = session.handle.snapshot() {
                        frames.fetch_add(1, Ordering::Relaxed);
                        send(run, Event::Frame(Box::new(snap)));
                    }
                    continue;
                }
                Draw::At(t) => match until(t.saturating_duration_since(Instant::now())) {
                    Some(wait) => wait,
                    None => continue,
                },
                Draw::Stopped => never(),
            }
        } else {
            never()
        };
        select! {
            recv(session.events) -> ev => match ev {
                Ok(SessionEvent::Wakeup) => pending = true,
                Ok(SessionEvent::Exited(status)) => {
                    send(run, Event::Ended(status.code));
                    pending = true;
                }
                Ok(_) => {}
                Err(_) => break,
            },
            recv(ctl) -> msg => match msg {
                Ok(Ctl::Wake) => {}
                Ok(Ctl::Stop) | Err(_) => break,
            },
            recv(wait) -> _ => {}
        }
    }
    end_session(Some(session), target, &steps);
}

pub struct Program {
    pub run: u64,
    pub view: String,
    pub command: ProgramCommand,
    pid: u32,
    size: (u16, u16),
    handle: SessionHandle,
    ctl: Sender<Ctl>,
    vis: Arc<AtomicU8>,
    frames: Arc<AtomicU64>,
    thread: Option<JoinHandle<()>>,
}

pub struct Start<'a> {
    pub run: u64,
    pub view: &'a str,
    pub command: &'a ProgramCommand,
    pub fps: u32,
    pub config: SessionConfig,
    pub visibility: Visibility,
}

impl Program {
    pub fn start(s: Start, send: impl Fn(u64, Event) + Send + 'static) -> io::Result<Program> {
        Program::start_with(s, END_STEPS.to_vec(), send)
    }

    fn start_with(s: Start, steps: Vec<EndStep>, send: impl Fn(u64, Event) + Send + 'static) -> io::Result<Program> {
        let size = (s.config.size.cols, s.config.size.rows);
        let session = Session::spawn(s.config)?;
        let pid = session.handle.pid().ok_or_else(|| io::Error::other("no process id"))?;
        let handle = session.handle.clone();
        let (ctl, ctl_rx) = unbounded();
        let vis = Arc::new(AtomicU8::new(s.visibility.bits()));
        let frames = Arc::new(AtomicU64::new(0));
        let f = Forward {
            session,
            run: s.run,
            fps: s.fps,
            vis: vis.clone(),
            ctl: ctl_rx,
            frames: frames.clone(),
            steps,
            target: Target::of(pid),
        };
        let thread = thread::Builder::new().name("haetty-panel-program".into()).spawn(move || forward(f, send))?;
        Ok(Program {
            run: s.run,
            view: s.view.to_string(),
            command: s.command.clone(),
            pid,
            size,
            handle,
            ctl,
            vis,
            frames,
            thread: Some(thread),
        })
    }

    pub fn pid(&self) -> u32 {
        self.pid
    }

    pub fn frames(&self) -> u64 {
        self.frames.load(Ordering::Relaxed)
    }

    pub fn show(&self, v: Visibility) {
        if self.vis.swap(v.bits(), Ordering::Relaxed) != v.bits() {
            let _ = self.ctl.send(Ctl::Wake);
        }
    }

    pub fn resize(&mut self, cols: u16, rows: u16) {
        if self.size != (cols, rows) {
            self.size = (cols, rows);
            self.handle.resize(GridSize::new(cols, rows));
        }
    }

    pub fn end(mut self) {
        let _ = self.ctl.send(Ctl::Stop);
        self.thread.take();
    }
}

impl Drop for Program {
    fn drop(&mut self) {
        if let Some(t) = self.thread.take() {
            let _ = self.ctl.send(Ctl::Stop);
            let _ = t.join();
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Chosen {
    Same,
    NewCommand,
    OtherView,
    NotAProgram,
    Removed,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Facts {
    pub panel_on: bool,
    pub sidebar_shown: bool,
    pub chosen: Chosen,
    pub open: bool,
    pub docked: bool,
    pub placed: bool,
    pub covered: bool,
    pub minimised: bool,
    pub occluded: bool,
}

impl Facts {
    pub fn situation(&self) -> Situation {
        match self.chosen {
            _ if !self.panel_on => Situation::PanelOff,
            Chosen::Removed => Situation::ViewRemoved,
            Chosen::NotAProgram => Situation::KindChanged,
            Chosen::OtherView => Situation::ViewSwitchedAway,
            _ if !self.sidebar_shown => Situation::SidebarHiddenByPerson,
            _ if !self.open => Situation::Folded,
            Chosen::NewCommand => Situation::CommandChanged,
            _ if !self.docked => Situation::SidebarUndockedByWidth,
            _ if !self.placed => Situation::Squeezed,
            _ if self.covered => Situation::Covered,
            _ if self.minimised => Situation::Minimised,
            _ if self.occluded => Situation::Occluded,
            _ => Situation::Resumed,
        }
    }

    pub fn visibility(&self) -> Visibility {
        Visibility {
            placed: self.docked && self.placed,
            folded: !self.open,
            covered: self.covered,
            sidebar_hidden: !self.sidebar_shown,
            minimised: self.minimised,
            occluded: self.occluded,
        }
    }

    pub fn wanted(&self) -> bool {
        self.panel_on && self.sidebar_shown && self.open && self.docked && self.placed
    }
}

pub fn step(facts: &Facts, running: bool, confirmed: bool) -> ProgramStep {
    if running {
        program_step(facts.situation(), true, confirmed)
    } else if facts.wanted() {
        program_step(Situation::Shown, false, confirmed)
    } else {
        ProgramStep::Nothing
    }
}

pub const ENDED_LINE: &str = "Enter to run again";
pub const FAILED_LINE: &str = "could not start · Enter to try again";

pub fn ended_text(code: Option<u32>) -> String {
    match code {
        Some(c) => format!("ended (code {c}) · {ENDED_LINE}"),
        None => format!("ended · {ENDED_LINE}"),
    }
}

pub fn ask_text(command: &ProgramCommand) -> String {
    format!("run: {} · Enter", command.shown())
}

pub fn held_text(command: &ProgramCommand) -> String {
    format!("config changed · Enter runs: {}", command.shown())
}

#[derive(Default)]
pub struct ProgState {
    pub confirmed: Confirmed,
    pub run: Option<Program>,
    pub screen: Option<Box<Snapshot>>,
    pub ended: Option<Option<u32>>,
    pub failed: bool,
    pub held: bool,
    next: u64,
}

impl ProgState {
    pub fn new(confirmed: Confirmed) -> ProgState {
        ProgState { confirmed, ..ProgState::default() }
    }

    pub fn next_run(&mut self) -> u64 {
        self.next += 1;
        self.next
    }

    pub fn clear(&mut self) {
        self.screen = None;
        self.ended = None;
        self.failed = false;
        self.held = false;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::panelview::{parse, Content, UserFile};
    use haetty_core::CHILD_MARKERS;

    fn command(text: &str) -> ProgramCommand {
        let file = UserFile::of(&[("panel-view.t.kind", "program"), ("panel-view.t.command", text)]);
        match parse(&file).get("t").map(|v| v.content.clone()) {
            Some(Content::Program { command, .. }) => command,
            other => panic!("{other:?}"),
        }
    }

    fn shown() -> Facts {
        Facts {
            panel_on: true,
            sidebar_shown: true,
            chosen: Chosen::Same,
            open: true,
            docked: true,
            placed: true,
            covered: false,
            minimised: false,
            occluded: false,
        }
    }

    #[test]
    fn the_spawn_spec_runs_in_the_home_folder_with_a_terminal_environment_and_no_scrollback() {
        let home = std::env::temp_dir();
        let cfg = session_config(&command("sh -c \"echo hi\""), &home, &Theme::default(), 30, 9).unwrap();
        assert!(cfg.terminal_env);
        assert_eq!(cfg.scrollback_limit, 0);
        assert_eq!((cfg.size.cols, cfg.size.rows), (30, 9));
        assert_eq!(cfg.command.program, "sh");
        assert_eq!(cfg.command.args, ["-c", "echo hi"]);
        assert_eq!(cfg.command.cwd.as_deref(), Some(home.as_path()));
        assert_eq!(
            cfg.pty.end_grace,
            Some(Duration::from_secs(4)),
            "the waits of the end steps, for the Windows console"
        );
        assert_eq!(end_grace(&[EndStep::Hangup, EndStep::Kill]), Duration::ZERO);
    }

    #[test]
    fn the_spawn_spec_removes_the_session_the_proxy_and_every_child_marker() {
        let cfg = session_config(&command("prog"), Path::new("."), &Theme::default(), 30, 9).unwrap();
        for name in SESSION_MARKERS {
            assert!(cfg.command.env.iter().any(|(k, v)| k == name && v.is_none()), "{name} is not removed");
        }
        for name in ["HAETTY_SESSION", "HAETTY_SESSION_ID", "HAETTY_PROXIED", "HAETTY_PROXY_DIR"] {
            assert!(SESSION_MARKERS.contains(&name), "{name}");
        }
        assert!(cfg.terminal_env, "Session::spawn removes CHILD_MARKERS only then");
        assert!(CHILD_MARKERS.contains(&"CLAUDECODE"));
        assert!(cfg.command.env.iter().all(|(_, v)| v.is_none()));
    }

    #[test]
    fn a_claude_command_never_reaches_a_spawn_spec() {
        let read = |commands: &[&str]| {
            let mut lines = vec![("panel-view.t.kind", "program")];
            lines.extend(commands.iter().map(|c| ("panel-view.t.command", *c)));
            parse(&UserFile::of(&lines))
        };
        assert!(read(&["pattern"]).get("t").unwrap().content.program().is_some());
        for text in ["claude", "/usr/bin/claude --resume", "env FOO=1 claude", "env -u X claude"] {
            for commands in [&[text][..], &["pattern", text], &[text, "pattern"]] {
                let registry = read(commands);
                let bad = registry.mistakes();
                assert!(registry.get("t").unwrap().content.program().is_none(), "{commands:?}");
                assert!(
                    bad.iter().any(|e| matches!(e, crate::panelview::PanelViewError::ClaudeCommand { .. })),
                    "{commands:?}: {bad:?}"
                );
            }
        }
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn a_stat_line_gives_the_start_time_and_a_zombie_gives_none() {
        let line =
            "123 (a b) c)) S 77 123 123 0 -1 4194560 100 0 0 0 7 5 0 0 20 0 1 0 98765 1000 25 18446744073709551615";
        assert_eq!(parse_start(line), Some(98765));
        assert_eq!(parse_start(&line.replace(") S ", ") Z ")), None);
        assert_eq!(parse_start("1 (x) S 2"), None);
        assert_eq!(parse_start(""), None);
    }

    #[test]
    fn the_lifecycle_follows_the_table_for_every_situation() {
        let on = shown();
        let cases = [
            (Facts { panel_on: false, ..on }, Situation::PanelOff),
            (Facts { chosen: Chosen::Removed, ..on }, Situation::ViewRemoved),
            (Facts { chosen: Chosen::NotAProgram, ..on }, Situation::KindChanged),
            (Facts { chosen: Chosen::OtherView, ..on }, Situation::ViewSwitchedAway),
            (Facts { sidebar_shown: false, ..on }, Situation::SidebarHiddenByPerson),
            (Facts { open: false, ..on }, Situation::Folded),
            (Facts { chosen: Chosen::NewCommand, ..on }, Situation::CommandChanged),
            (Facts { docked: false, ..on }, Situation::SidebarUndockedByWidth),
            (Facts { placed: false, ..on }, Situation::Squeezed),
            (Facts { covered: true, ..on }, Situation::Covered),
            (Facts { minimised: true, ..on }, Situation::Minimised),
            (Facts { occluded: true, ..on }, Situation::Occluded),
            (on, Situation::Resumed),
        ];
        for (facts, want) in cases {
            assert_eq!(facts.situation(), want, "{facts:?}");
        }
    }

    #[test]
    fn a_running_program_ends_only_on_the_persons_choices_and_keeps_running_when_hidden() {
        let on = shown();
        let ends = [
            Facts { chosen: Chosen::OtherView, ..on },
            Facts { chosen: Chosen::Removed, ..on },
            Facts { chosen: Chosen::NotAProgram, ..on },
            Facts { open: false, ..on },
            Facts { sidebar_shown: false, ..on },
            Facts { panel_on: false, ..on },
        ];
        for f in ends {
            assert_eq!(step(&f, true, true), ProgramStep::End, "{f:?}");
        }
        let keeps = [
            Facts { docked: false, ..on },
            Facts { placed: false, ..on },
            Facts { covered: true, ..on },
            Facts { minimised: true, ..on },
            Facts { occluded: true, ..on },
        ];
        for f in keeps {
            assert_eq!(step(&f, true, true), ProgramStep::StopDrawing, "{f:?}");
            assert!(f.visibility().hidden(), "{f:?}");
        }
        assert_eq!(step(&on, true, true), ProgramStep::ResumeDrawing);
        assert!(!on.visibility().hidden());
        assert_eq!(step(&Facts { chosen: Chosen::NewCommand, ..on }, true, true), ProgramStep::HoldNewCommand);
    }

    #[test]
    fn a_stopped_program_starts_only_confirmed_and_only_where_the_panel_is_shown() {
        let on = shown();
        assert_eq!(step(&on, false, true), ProgramStep::Start);
        assert_eq!(step(&on, false, false), ProgramStep::AskFirst);
        for f in [
            Facts { open: false, ..on },
            Facts { sidebar_shown: false, ..on },
            Facts { docked: false, ..on },
            Facts { placed: false, ..on },
            Facts { panel_on: false, ..on },
        ] {
            assert_eq!(step(&f, false, true), ProgramStep::Nothing, "{f:?}");
        }
    }

    #[test]
    fn the_confirm_hold_asks_again_for_a_changed_command_and_the_lines_show_the_exact_text() {
        let a = command("pattern --a");
        let b = command("pattern --b");
        let mut confirmed = Confirmed::default();
        confirmed.person_confirmed(&a);
        let on = shown();
        assert_eq!(step(&on, false, confirmed.has(&a)), ProgramStep::Start);
        assert_eq!(step(&on, false, confirmed.has(&b)), ProgramStep::AskFirst);
        assert_eq!(
            step(&Facts { chosen: Chosen::NewCommand, ..on }, true, confirmed.has(&b)),
            ProgramStep::HoldNewCommand
        );
        assert_eq!(ask_text(&b), "run: pattern --b · Enter");
        assert_eq!(held_text(&b), "config changed · Enter runs: pattern --b");
        assert_eq!(ended_text(Some(3)), "ended (code 3) · Enter to run again");
        assert_eq!(ended_text(None), "ended · Enter to run again");
    }

    #[cfg(windows)]
    #[test]
    fn the_wait_for_the_next_frame_ends_within_a_few_milliseconds() {
        const FRAME: Duration = Duration::from_micros(33_334);
        let events = never::<()>();
        let next_frame = || {
            let due = Instant::now() + FRAME;
            while let Some(left) = due.checked_duration_since(Instant::now()).filter(|d| !d.is_zero()) {
                if let Some(wait) = until(left) {
                    select! {
                        recv(events) -> _ => {}
                        recv(wait) -> _ => {}
                    }
                }
            }
            due.elapsed()
        };
        let plain_sleep = || {
            let due = Instant::now() + FRAME;
            thread::sleep(FRAME);
            due.elapsed()
        };
        let mut seen = vec![];
        for _ in 0..5 {
            let (mut waits, mut sleeps): (Vec<_>, Vec<_>) = (0..31).map(|_| (next_frame(), plain_sleep())).unzip();
            waits.sort();
            sleeps.sort();
            if waits[7] < sleeps[7] + Duration::from_millis(8) {
                return;
            }
            seen.push((waits[7], sleeps[7]));
        }
        panic!("three of four waits were later than the first, with a plain sleep than the second: {seen:?}");
    }

    #[cfg(target_os = "linux")]
    mod process {
        use super::*;
        use std::sync::mpsc;
        use std::thread;
        use std::time::{Duration, Instant};

        fn quick() -> Vec<EndStep> {
            vec![
                EndStep::Hangup,
                EndStep::Wait(Duration::from_millis(300)),
                EndStep::Terminate,
                EndStep::Wait(Duration::from_millis(300)),
                EndStep::Kill,
            ]
        }

        fn start_sh(script: &str, tx: mpsc::Sender<Event>) -> Program {
            let cmd = command(&format!("sh -c '{script}'"));
            let config = session_config(&cmd, Path::new("/"), &Theme::default(), 20, 4).unwrap();
            let start = Start {
                run: 1,
                view: "t",
                command: &cmd,
                fps: 30,
                config,
                visibility: Visibility { placed: true, ..Default::default() },
            };
            Program::start_with(start, quick(), move |_, e| {
                let _ = tx.send(e);
            })
            .unwrap()
        }

        fn gone(pid: u32, within: Duration) -> bool {
            let t0 = Instant::now();
            while t0.elapsed() < within {
                if std::fs::metadata(format!("/proc/{pid}")).is_err() {
                    return true;
                }
                thread::sleep(Duration::from_millis(20));
            }
            false
        }

        #[test]
        fn a_program_ignoring_hangup_and_terminate_is_killed_by_its_pid_and_group() {
            let (tx, _rx) = mpsc::channel();
            let p = start_sh("trap \"\" HUP TERM; sleep 60 & while :; do sleep 1; done", tx);
            let pid = p.pid();
            let target = Target::of(pid);
            assert!(target.alive());
            thread::sleep(Duration::from_millis(300));
            drop(p);
            assert!(gone(pid, Duration::from_secs(10)), "pid {pid} still there");
        }

        #[test]
        fn a_program_that_obeys_hangup_ends_at_once_and_a_dead_pid_is_never_signalled() {
            let (tx, _rx) = mpsc::channel();
            let p = start_sh("sleep 60", tx);
            let pid = p.pid();
            let target = Target::of(pid);
            p.end();
            assert!(gone(pid, Duration::from_secs(5)));
            assert!(!target.alive());
            let wrong = Target { pid: std::process::id(), start: target.start };
            assert!(!wrong.alive(), "another process with the same id and another start time is not the program");
        }

        #[test]
        fn frames_arrive_and_a_hidden_program_takes_none_and_its_exit_is_reported() {
            let (tx, rx) = mpsc::channel();
            let p = start_sh("printf hello; sleep 1; printf bye; sleep 1", tx);
            let mut text = String::new();
            let t0 = Instant::now();
            while !text.contains("hello") && t0.elapsed() < Duration::from_secs(10) {
                if let Ok(Event::Frame(s)) = rx.recv_timeout(Duration::from_millis(200)) {
                    text = s.row_text(0);
                }
            }
            assert!(text.contains("hello"), "{text:?}");
            assert!(p.frames() >= 1);
            p.show(Visibility::default());
            thread::sleep(Duration::from_millis(100));
            while rx.try_recv().is_ok() {}
            let n = p.frames();
            let mut code = None;
            let t0 = Instant::now();
            while code.is_none() && t0.elapsed() < Duration::from_secs(10) {
                if let Ok(Event::Ended(c)) = rx.recv_timeout(Duration::from_millis(200)) {
                    code = Some(c);
                }
            }
            assert_eq!(code, Some(Some(0)));
            assert_eq!(p.frames(), n, "a hidden program takes no snapshot, not even for its exit");
            p.show(Visibility { placed: true, ..Default::default() });
            let t0 = Instant::now();
            while p.frames() == n && t0.elapsed() < Duration::from_secs(5) {
                thread::sleep(Duration::from_millis(20));
            }
            assert!(p.frames() > n, "shown again, the last screen is taken once");
        }
    }
}
