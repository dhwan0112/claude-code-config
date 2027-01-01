use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::mpsc::{channel, Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

use haetty_proto::client::{
    RemoteSession, SUDO_HOST_NAME, SUDO_LINE_TAKEN, SUDO_NO_HOST, SUDO_WINDOWS_HOST, SUDO_WORDS,
};
use haetty_proto::paths::Endpoint;
use haetty_proto::transport::{dial, Dial, Stream};
use haetty_proto::wire::{
    read_msg, write_msg, ClientMsg, CreateSpec, DaemonMsg, Grid, Secret as Hidden, Via, MAGIC, VERSION,
};
use haetty_proto::{Client, Role};
use haetty_testkit::platform::{os, shell};

use super::line::tests::HERE;
use super::line::{Effect, Ended, Line, Seen, BY_ESC, FIRST_HOLD, NOT_CONFIRMED, NOT_OPENED};
use super::plan::tests::{texts, v};
use super::plan::{Plan, NO_ITEM};
use super::run::tests::{host_key, Fakes};
use super::run::WAITS;
use super::window::{self, Desk, In, KEY_MARGIN};
use crate::keychain::{Fake, FakeAnswer, Job, Label, Secret, Worker};
use crate::sudocli::{ask, Done, Sudo};

trait Unshown<A> {
    const NEVER: () = ();
}
impl<T: ?Sized> Unshown<()> for T {}
impl<T: ?Sized + std::fmt::Debug> Unshown<u8> for T {}
impl<T: ?Sized + std::fmt::Display> Unshown<u16> for T {}
const _: () = <Secret as Unshown<_>>::NEVER;

struct Made {
    value: Vec<u8>,
    word: String,
    output: String,
}

fn made() -> &'static Made {
    static MADE: OnceLock<Made> = OnceLock::new();
    MADE.get_or_init(|| {
        let mut bytes = [0u8; 24];
        ring::rand::SecureRandom::fill(&ring::rand::SystemRandom::new(), &mut bytes).expect("random bytes");
        let hex = |part: &[u8]| part.iter().map(|b| format!("{b:02x}")).collect::<String>();
        Made {
            value: format!("kc2-path-value-{}", hex(&bytes[..8])).into_bytes(),
            word: format!("kc2-path-word-{}", hex(&bytes[8..16])),
            output: format!("ran-as-asked-{}", hex(&bytes[16..])),
        }
    })
}

fn value() -> &'static [u8] {
    &made().value
}

fn word() -> &'static str {
    &made().word
}

fn output() -> &'static str {
    &made().output
}

fn this_program(file: &Path) -> bool {
    match (std::env::current_exe().and_then(|exe| exe.canonicalize()), file.canonicalize()) {
        (Ok(exe), Ok(file)) => exe == file,
        _ => false,
    }
}
const LONG: Duration = Duration::from_secs(60);
const GRANT_WAIT: Duration = Duration::from_secs(10);

type KeyMaker = Box<dyn Fn() -> Fake + Send>;

enum Tell {
    Desk(In),
    Seen(Seen),
    Later(Duration),
    Press { esc: bool },
    Ended(u64, Ended),
}

#[derive(Clone, Default, PartialEq, Debug)]
struct Shown {
    lines: Option<Vec<String>>,
    key_asked: u32,
}

struct Window {
    tx: Sender<Tell>,
    shown: Arc<Mutex<Shown>>,
    key: Arc<Mutex<KeyMaker>>,
}

impl Window {
    fn shown(&self) -> Shown {
        self.shown.lock().unwrap().clone()
    }

    fn wait(&self, what: &str, ready: impl Fn(&Shown) -> bool) -> Shown {
        haetty_testkit::wait_for(what, LONG, || Some(self.shown()).filter(|s| ready(s)))
    }

    fn says(&self, end: &str) -> Shown {
        self.wait(end, |s| s.lines.as_ref().is_some_and(|l| l[0].ends_with(end)))
    }

    fn key_asked(&self, times: u32) -> Shown {
        self.wait("the request to the key", |s| s.key_asked == times)
    }

    fn waits_out(&self) {
        let held = " · a new command · the key is asked in ";
        self.wait("the wait before the key", |s| s.lines.as_ref().is_some_and(|l| l[0].contains(held)));
        std::thread::sleep(Duration::from_millis(200));
        self.send(Tell::Later(Duration::from_secs(60)));
    }

    fn gone(&self) {
        self.send(Tell::Press { esc: false });
        self.wait("the line to go", |s| s.lines.is_none());
    }

    fn send(&self, t: Tell) {
        self.tx.send(t).unwrap();
    }

    fn key_will(&self, make: impl Fn() -> Fake + Send + 'static) {
        *self.key.lock().unwrap() = Box::new(make);
    }
}

struct Driver {
    desk: Desk,
    tx: Sender<Tell>,
    fakes: Arc<Fakes>,
    store: PathBuf,
    key: Arc<Mutex<KeyMaker>>,
    stop: Arc<AtomicBool>,
    grant: Option<Sender<Plan>>,
    key_asked: u32,
}

impl Driver {
    fn open(&mut self, id: u64, turn: u32, label: &str, left: Duration) {
        if self.desk.key_busy() {
            self.desk.unopened(id, turn);
            return;
        }
        let (grant, granted) = channel::<Plan>();
        self.grant = Some(grant);
        self.stop.store(false, Ordering::SeqCst);
        let (tell, fakes, stop) = (self.tx.clone(), self.fakes.clone(), self.stop.clone());
        let job = window::key_job(label, move |secret, host_key| {
            let _ = tell.send(Tell::Desk(In::Key { id, turn, given: true }));
            let Ok(plan) = granted.recv_timeout(GRANT_WAIT) else { return };
            let ended = fakes.go(&plan, host_key.as_ref(), secret, &stop, &WAITS);
            let _ = tell.send(Tell::Ended(id, ended));
        });
        let fake = (self.key.lock().unwrap())();
        let tell = self.tx.clone();
        let worker =
            Worker::start(job.expect("a label"), Box::new(fake), 0, self.store.clone(), left + KEY_MARGIN, move |o| {
                if o.result.is_err() {
                    let _ = tell.send(Tell::Desk(In::Key { id, turn, given: false }));
                }
            });
        self.desk.opening(turn, worker);
        self.key_asked += 1;
    }

    fn act(&mut self, effects: Vec<Effect>) {
        for effect in effects {
            match effect {
                Effect::Open { id, turn, label, left } => self.open(id, turn, &label.0, left),
                Effect::Run { plan, .. } => {
                    if let Some(grant) = self.grant.take() {
                        let _ = grant.send(plan);
                    }
                }
                Effect::Stop => {
                    self.grant = None;
                    self.stop.store(true, Ordering::SeqCst);
                }
                Effect::Answer(..) | Effect::CancelOpen => {}
            }
        }
    }
}

fn drive(mut d: Driver, rx: Receiver<Tell>, shown: Arc<Mutex<Shown>>) {
    let (mut seen, mut skew) = (HERE, Duration::ZERO);
    loop {
        let now = Instant::now() + skew;
        let effects = match rx.recv_timeout(Duration::from_millis(20)) {
            Ok(Tell::Desk(input)) => {
                d.desk.handle(now, input, seen.focused && seen.shown, &|host| host == "winhost", &d.store, None)
            }
            Ok(Tell::Seen(s)) => {
                seen = s;
                vec![]
            }
            Ok(Tell::Later(more)) => {
                skew += more;
                vec![]
            }
            Ok(Tell::Press { esc }) => d.desk.key(esc).1,
            Ok(Tell::Ended(id, ended)) => d.desk.ended(id, ended),
            Err(RecvTimeoutError::Timeout) => d.desk.tick(now, seen).1,
            Err(RecvTimeoutError::Disconnected) => return,
        };
        d.act(effects);
        let lines = d.desk.rows(seen.focused, seen.cols).map(|rows| texts(&rows));
        *shown.lock().unwrap() = Shown { lines, key_asked: d.key_asked };
    }
}

struct Bench {
    ep: Endpoint,
    window: Window,
    control: Arc<Client>,
    session: String,
    _tab: RemoteSession,
    fakes: Arc<Fakes>,
    daemon: PathBuf,
}

fn sleeping() -> CreateSpec {
    let (program, args) = shell(os("sleep 120", "Start-Sleep 120"));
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

fn key() -> Fake {
    Fake::device(b"the bench's key")
}

fn stored(job: Job, store: &Path) {
    let (tx, rx) = channel();
    let _worker = Worker::start(job, Box::new(key()), 0, store.to_path_buf(), LONG, move |o| {
        let _ = tx.send(o.result);
    });
    assert!(rx.recv_timeout(LONG).expect("the store's worker").is_ok(), "the test store took the job");
}

fn bench(name: &str, mode: &str, kept: &[u8], line: Line) -> Bench {
    let Some(fakes) = Fakes::new(name, mode, value()) else {
        panic!("{name} did not run: the fake ssh and the fake sudo could not be set up here (see the SKIP line)");
    };
    let fakes = Arc::new(fakes);
    let store = haetty_testkit::check(&fakes.dir.join("keychain.txt")).to_path_buf();
    stored(Job::Make, &store);
    let label = Label::parse("sudo tester@testhost").expect("a label");
    stored(Job::Add { label, secret: Secret::new(kept.to_vec()), key: Some(fakes.key.clone()) }, &store);

    static BENCHES: AtomicUsize = AtomicUsize::new(0);
    let dir = haetty_testkit::run_dir(&format!("spd{}", BENCHES.fetch_add(1, Ordering::SeqCst)));
    let ep = Endpoint(haetty_testkit::platform::endpoint_path(&dir));
    let mut daemon = Some(haetty_daemon::spawn(haetty_daemon::Config {
        endpoint: ep.clone(),
        state_dir: dir.join("state"),
        run_dir: dir.join("rt"),
        idle_exit: Some(Duration::from_secs(120)),
        health_every: haetty_daemon::HEALTH_EVERY,
    }));
    let control = Arc::new(haetty_testkit::wait_for("the daemon", LONG, || {
        if daemon.as_ref().is_some_and(|d| d.is_finished()) {
            let end = daemon.take().map(std::thread::JoinHandle::join);
            panic!("the daemon ended before a window reached it at {}: {end:?}", ep.0.display());
        }
        Client::connect(&ep, Role::Control, "window").ok()
    }));
    let session = control.create(sleeping()).unwrap();
    let tab = control.attach(&session, None).unwrap();
    assert!(control.sync(LONG), "the daemon took the attach");
    let (tx, rx) = channel();
    let to_desk = tx.clone();
    window::asks_to(&control, None, move |input| {
        let _ = to_desk.send(Tell::Desk(input));
    });
    let shown = Arc::new(Mutex::new(Shown::default()));
    let fake_key: Arc<Mutex<KeyMaker>> = Arc::new(Mutex::new(Box::new(key)));
    let driver = Driver {
        desk: Desk::with(line),
        tx: tx.clone(),
        fakes: fakes.clone(),
        store,
        key: fake_key.clone(),
        stop: Arc::default(),
        grant: None,
        key_asked: 0,
    };
    let seen = shown.clone();
    std::thread::spawn(move || drive(driver, rx, seen));
    Bench { ep, window: Window { tx, shown, key: fake_key }, control, session, _tab: tab, fakes, daemon: dir }
}

impl Bench {
    fn asks_from(&self, session: Option<&str>, host: Option<&str>, words: &[&str]) -> Receiver<Done> {
        let (ep, session) = (self.ep.clone(), session.map(str::to_string));
        let cmd = Sudo { host: Hidden(host.map(str::to_string)), words: Hidden(v(words)) };
        let (tx, rx) = channel();
        std::thread::spawn(move || {
            let _ = tx.send(ask(&ep, &cmd, session.as_deref(), None));
        });
        rx
    }

    fn asks_and_stays(&self, host: &str, words: &[&str]) -> Stream {
        let Dial::Connected(mut s) = dial(&self.ep, LONG) else { panic!("no daemon") };
        let (name, via) = ("asker".to_string(), Via::Direct);
        write_msg(&mut s, &ClientMsg::Hello { magic: MAGIC, version: VERSION, role: Role::Control, name, via })
            .unwrap();
        assert!(matches!(read_msg::<DaemonMsg>(&mut s), Ok(DaemonMsg::Welcome { .. })), "the asker is let in");
        let request = ClientMsg::SudoRequest {
            req: 1,
            session: Some(self.session.clone()),
            host: Hidden(Some(host.to_string())),
            words: Hidden(v(words)),
            cwd: Hidden(None),
        };
        write_msg(&mut s, &request).unwrap();
        s
    }

    fn asks(&self, host: &str, words: &[&str]) -> Receiver<Done> {
        self.asks_from(Some(&self.session), Some(host), words)
    }

    fn refused_from(&self, session: Option<&str>, host: Option<&str>, words: &[&str]) -> String {
        let d = self.asks_from(session, host, words).recv_timeout(LONG).expect("an answer");
        assert_eq!((d.code, d.out), (1, vec![]));
        text(&d.err)
    }

    fn refused(&self, host: &str, words: &[&str]) -> String {
        self.refused_from(Some(&self.session), Some(host), words)
    }

    fn outcomes(&self) -> Vec<Vec<(String, String)>> {
        assert!(self.control.sync(LONG));
        let log = self.control.session_log(&self.session).unwrap();
        log.into_iter().filter(|e| e.kind == "sudo_request").map(|e| e.fields).collect()
    }

    fn ssh_ran(&self) -> bool {
        self.fakes.dir.join("targets").exists()
    }
}

fn pair(host: &str, outcome: &str) -> Vec<(String, String)> {
    vec![("host".into(), host.into()), ("outcome".into(), outcome.into())]
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).replace("\r\n", "\n")
}

fn said(reason: &str) -> String {
    format!("haetty sudo: refused: {reason}\n")
}

fn failed(reason: &str) -> String {
    format!("haetty sudo: failed: {reason}\n")
}

#[cfg(unix)]
fn socket_or_fifo(e: &std::fs::DirEntry) -> bool {
    use std::os::unix::fs::FileTypeExt;
    e.file_type().is_ok_and(|t| t.is_socket() || t.is_fifo())
}

#[cfg(not(unix))]
fn socket_or_fifo(_: &std::fs::DirEntry) -> bool {
    false
}

fn files(dir: &Path, out: &mut Vec<PathBuf>, left_out: &mut Vec<PathBuf>) {
    for e in std::fs::read_dir(dir).unwrap().flatten() {
        let p = e.path();
        if p.is_dir() {
            files(&p, out, left_out);
        } else if socket_or_fifo(&e) {
            left_out.push(p);
        } else {
            out.push(p);
        }
    }
}

fn holding(all: &[PathBuf], needles: &[Vec<u8>]) -> Option<PathBuf> {
    let found = all.iter().find(|file| {
        let bytes = std::fs::read(file).unwrap();
        needles.iter().any(|needle| holds(&bytes, needle))
    });
    found.cloned()
}

fn base64(value: &[u8], last_two: &[u8; 2]) -> Vec<u8> {
    let mut letters = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789".to_vec();
    letters.extend_from_slice(last_two);
    let mut out = vec![];
    for chunk in value.chunks(3) {
        let bits = chunk.iter().fold(0u32, |bits, b| (bits << 8) | u32::from(*b)) << (8 * (3 - chunk.len()));
        for i in 0..=chunk.len() {
            out.push(letters[((bits >> (18 - 6 * i)) & 63) as usize]);
        }
    }
    out
}

fn holds(hay: &[u8], needle: &[u8]) -> bool {
    hay.windows(needle.len()).any(|w| w == needle)
}

fn forms(value: &[u8]) -> Vec<Vec<u8>> {
    let hex: String = value.iter().map(|b| format!("{b:02x}")).collect();
    let wide: Vec<u8> = value.iter().flat_map(|b| [*b, 0]).collect();
    vec![
        value.to_vec(),
        hex.to_uppercase().into_bytes(),
        hex.into_bytes(),
        wide,
        base64(value, b"+/"),
        base64(value, b"-_"),
    ]
}

#[test]
fn a_request_runs_only_after_the_key_s_answer_and_the_value_is_in_no_file_argument_or_environment() {
    let b = bench("sudo-path-ran", "normal", value(), Line::open());
    b.window.key_will(|| key().answering(FakeAnswer::WaitForCancel));
    let script = format!("echo {}; exit 4", output());
    let words = ["sh", "-c", script.as_str(), word()];
    let done = b.asks("testhost", &words);
    let shown = b.window.key_asked(1);
    let line = format!("sudo on testhost as tester: sh -c '{script}' {} · touch the key to run · Esc: refuse", word());
    assert_eq!(shown.lines, Some(vec![line.clone()]));
    for _ in 0..4 {
        b.window.send(Tell::Press { esc: false });
    }
    std::thread::sleep(Duration::from_millis(700));
    assert!(!b.ssh_ran() && done.try_recv().is_err(), "no key of the keyboard confirms, and nothing is answered");
    assert_eq!(b.outcomes(), Vec::<Vec<(String, String)>>::new());

    b.window.send(Tell::Seen(Seen { shown: false, ..HERE }));
    std::thread::sleep(Duration::from_millis(300));
    b.window.key_will(key);
    std::thread::sleep(Duration::from_millis(700));
    assert_eq!(b.window.shown().key_asked, 1, "a line that is not seen does not ask the key");
    assert!(!b.ssh_ran() && done.try_recv().is_err(), "taking the key's window back starts nothing");

    b.window.send(Tell::Seen(HERE));
    let d = done.recv_timeout(LONG).expect("an answer after the key's answer");
    assert_eq!(b.window.shown().key_asked, 2);
    assert_eq!((d.code, text(&d.out).as_str(), text(&d.err).as_str()), (4, format!("{}\n", output()).as_str(), ""));
    b.window.says("ran, exit 4");
    assert_eq!(b.fakes.lines("calls"), ["-k", "-S -v right", "-n -v yes", "-n -l yes", "-n run", "-k"]);
    assert_eq!(b.fakes.lines("targets"), ["tester@testhost"]);
    let args = b.fakes.lines("ssh.args");
    assert_eq!(args[..2], ["-F", "none"]);
    assert_eq!(args[36..43], ["-T", "-l", "tester", "-p", "22", "--", "testhost"]);
    assert_eq!(b.fakes.lines("pin.write"), [if cfg!(windows) { "blocked" } else { "written" }]);
    assert_eq!(std::fs::read_dir(b.fakes.pins()).unwrap().count(), 0, "the pin file is gone with the run");
    assert_eq!(b.outcomes(), [pair("testhost", "ran")]);

    let (mut all, mut left_out) = (vec![], vec![]);
    files(&b.fakes.dir, &mut all, &mut left_out);
    files(&b.daemon, &mut all, &mut left_out);
    let sockets: Vec<PathBuf> = if cfg!(unix) { vec![b.ep.0.clone()] } else { vec![] };
    assert_eq!(left_out, sockets, "nothing but the daemon's own socket is left out of the scan");
    assert_eq!(holding(&all, &forms(value())), None, "a file holds the value");
    let names: Vec<String> = all.iter().map(|p| p.file_name().unwrap().to_string_lossy().into_owned()).collect();
    for must in ["ssh.args", "ssh.env", "sudo.args", "sudo.env", "calls", "keychain.txt"] {
        assert!(names.iter().any(|n| n == must), "{must} was recorded: {names:?}");
    }
    let mut of_daemon = 0;
    for file in &all {
        let bytes = std::fs::read(file).unwrap();
        if file.starts_with(&b.daemon) {
            of_daemon += 1;
            assert!(!holds(&bytes, word().as_bytes()), "{} holds a word of the command", file.display());
            assert!(!holds(&bytes, output().as_bytes()), "{} holds the output", file.display());
            if !this_program(file) {
                assert!(!holds(&bytes, b"tester"), "{} holds the user name", file.display());
            }
        }
    }
    assert!(of_daemon > 0, "the daemon's files were read: {names:?}");
    #[cfg(unix)]
    assert!(all.iter().any(|file| this_program(file)), "the program the daemon links to was read as well: {names:?}");

    assert_eq!(base64(b"Man", b"+/"), b"TWFu");
    assert_eq!(base64(b"Ma", b"+/"), b"TWE");
    assert_eq!(base64(&[0xfb, 0xff], b"+/"), b"+/8");
    assert_eq!(base64(&[0xfb, 0xff], b"-_"), b"-_8");
    let planted = haetty_testkit::check(&b.fakes.dir.join("planted")).to_path_buf();
    for form in forms(value()) {
        std::fs::write(&planted, [b"before ".as_slice(), &form, b" after"].concat()).unwrap();
        let (mut again, mut none) = (vec![], vec![]);
        files(&b.fakes.dir, &mut again, &mut none);
        assert_eq!(holding(&again, &[form]), Some(planted.clone()), "the scan finds a planted form of the value");
    }
    std::fs::remove_file(&planted).unwrap();
    let _ = b.control.close(&b.session);
}

#[test]
fn esc_a_late_confirmation_an_unknown_host_a_refusing_key_and_a_wrong_value_each_end_as_their_outcome() {
    let b = bench("sudo-path-refused", "normal", b"kc2-path-not-the-value", Line::open());

    b.window.key_will(|| key().answering(FakeAnswer::WaitForCancel));
    let done = b.asks("testhost", &["id"]);
    b.window.key_asked(1);
    b.window.send(Tell::Press { esc: true });
    let d = done.recv_timeout(LONG).unwrap();
    assert_eq!((d.code, text(&d.err)), (1, said(BY_ESC)));
    b.window.says("refused");
    b.window.gone();

    assert_eq!(b.refused("elsewhere", &["id"]), said(NO_ITEM));
    assert_eq!(b.refused("root@testhost", &["id"]), said(NO_ITEM));
    assert_eq!(b.refused("testhost", &["echo", "a\u{202e}b"]), said(SUDO_WORDS));
    let row = b.window.says("the command cannot be shown as it would run");
    assert_eq!(row.lines, Some(vec![SUDO_WORDS.to_string()]), "the person reads why in one row");
    assert_eq!(row.key_asked, 1, "a request the window passes on asks no key");

    b.window.send(Tell::Seen(Seen { focused: false, ..HERE }));
    let done = b.asks("testhost", &["id"]);
    b.window.says("waiting for this window");
    std::thread::sleep(Duration::from_millis(800));
    assert_eq!(b.window.shown().key_asked, 1, "a window without focus does not ask the key");
    b.window.send(Tell::Later(Duration::from_secs(121)));
    let d = done.recv_timeout(LONG).unwrap();
    assert_eq!((d.code, text(&d.err)), (1, said("not confirmed in 2 minutes")));
    b.window.says("not confirmed in 2 minutes");
    b.window.send(Tell::Seen(HERE));
    b.window.gone();

    let refusing: [KeyMaker; 2] =
        [Box::new(|| key().answering(FakeAnswer::Refuse)), Box::new(|| Fake::device(b"another key"))];
    for (n, make) in refusing.into_iter().enumerate() {
        b.window.key_will(make);
        let done = b.asks("testhost", &["id"]);
        b.window.waits_out();
        let d = done.recv_timeout(LONG).unwrap();
        assert_eq!((d.code, text(&d.err)), (1, said(NOT_CONFIRMED)));
        assert_eq!(b.window.says("refused").key_asked, 2 + n as u32);
        b.window.gone();
    }
    assert!(!b.ssh_ran(), "no request started a program so far");

    b.window.key_will(key);
    let done = b.asks("testhost", &["sh", "-c", "echo must-not-run > ran.txt"]);
    b.window.waits_out();
    let d = done.recv_timeout(LONG).unwrap();
    assert_eq!((d.code, text(&d.err).as_str()), (1, "haetty sudo: the stored password was refused\n"));
    b.window.says("the stored password was refused");
    assert!(b.ssh_ran() && !b.fakes.dir.join("ran.txt").exists());
    assert_eq!(b.fakes.lines("calls"), ["-k", "-S -v wrong", "-S -v end of input", "-k"]);

    assert_eq!(
        b.outcomes(),
        [
            pair("testhost", "refused"),
            pair("elsewhere", "refused"),
            pair("testhost", "refused"),
            pair("testhost", "refused"),
            pair("testhost", "timed_out"),
            pair("testhost", "refused"),
            pair("testhost", "refused"),
            pair("testhost", "password_refused"),
        ]
    );
    let _ = b.control.close(&b.session);
}

#[test]
fn a_requester_that_leaves_and_asks_again_has_its_new_command_shown_and_the_key_waits_five_seconds() {
    let b = bench("sudo-path-replaced", "normal", value(), Line::open());
    b.window.key_will(|| key().answering(FakeAnswer::WaitForCancel));
    let asker = b.asks_and_stays("testhost", &["id"]);
    let first = b.window.key_asked(1);
    let harmless = "sudo on testhost as tester: id · touch the key to run · Esc: refuse";
    assert_eq!(first.lines, Some(vec![harmless.to_string()]));
    drop(asker);
    b.window.wait("the line to go with its requester", |s| s.lines.is_none());

    b.window.key_will(key);
    let done = b.asks("testhost", &["sh", "-c", "echo swapped; exit 3"]);
    let head = "sudo on testhost as tester: sh -c 'echo swapped; exit 3' · a new command · the key is asked in ";
    let counted = |s: &Shown| {
        let line = s.lines.as_ref()?.first()?;
        line.strip_prefix(head)?.strip_suffix(" s · Esc: refuse")?.parse::<u64>().ok()
    };
    b.window.wait("the new command on the line, and how long the key waits", |s| counted(s).is_some_and(|n| n >= 4));
    std::thread::sleep(Duration::from_millis(1_500));
    let later = b.window.shown();
    assert!(counted(&later).is_some_and(|n| (1..5).contains(&n)), "the line counts down: {:?}", later.lines);
    assert_eq!(later.key_asked, 1, "no key is asked while the wait runs");
    assert!(!b.ssh_ran() && done.try_recv().is_err(), "and nothing has started or been answered");

    b.window.send(Tell::Later(FIRST_HOLD));
    let d = done.recv_timeout(LONG).expect("an answer after the wait and the key's answer");
    assert_eq!(b.window.shown().key_asked, 2);
    assert_eq!((d.code, text(&d.out).as_str(), text(&d.err).as_str()), (3, "swapped\n", ""));
    b.window.says("ran, exit 3");
    b.window.gone();

    b.window.key_will(|| key().answering(FakeAnswer::WaitForCancel));
    let done = b.asks("testhost", &["id"]);
    let third = b.window.key_asked(3);
    assert_eq!(third.lines, Some(vec![harmless.to_string()]), "the person's touch ended the waiting");
    b.window.send(Tell::Press { esc: true });
    let d = done.recv_timeout(LONG).unwrap();
    assert_eq!((d.code, text(&d.err)), (1, said(BY_ESC)));
    assert_eq!(
        b.outcomes(),
        [pair("testhost", "refused"), pair("testhost", "ran"), pair("testhost", "refused")],
        "the request that went away, the one that ran, the one refused with Esc"
    );
    let _ = b.control.close(&b.session);
}

#[test]
fn a_shipped_window_asks_the_key_and_then_ends_the_request_without_starting_a_program() {
    let b = bench("sudo-path-closed", "normal", value(), Line::closed());
    let done = b.asks("testhost", &["sh", "-c", "echo must-not-run > ran.txt"]);
    let d = done.recv_timeout(LONG).expect("an answer after the key's answer");
    assert_eq!((d.code, text(&d.out), text(&d.err)), (1, String::new(), said(NOT_OPENED)));
    assert_eq!(NOT_OPENED, "the run is not opened yet");
    let shown = b.window.says("refused");
    assert_eq!(shown.key_asked, 1, "the key was asked, as on the approved line");
    std::thread::sleep(Duration::from_millis(500));
    assert!(!b.ssh_ran() && !b.fakes.dir.join("ran.txt").exists() && b.fakes.lines("calls").is_empty());
    assert_eq!(b.outcomes(), [pair("testhost", "refused")]);
    let _ = b.control.close(&b.session);
}

#[test]
fn a_refusal_before_the_touch_reads_the_same_byte_for_byte_unless_it_is_one_of_the_six_causes() {
    let b = bench("sudo-path-generic", "normal", value(), Line::open());
    let store = b.fakes.dir.join("keychain.txt");
    let open = Label::parse("sudo tester@openhost").expect("a label");
    crate::keychain::add_open_at(&store, &mut key(), open, Secret::new(value().to_vec()));
    let other = Label::parse("sudo a@two").expect("a label");
    stored(Job::Add { label: other, secret: Secret::new(value().to_vec()), key: Some(host_key(2)) }, &store);
    let third = Label::parse("sudo b@two").expect("a label");
    stored(Job::Add { label: third, secret: Secret::new(value().to_vec()), key: Some(host_key(2)) }, &store);
    let before = std::fs::read(&store).unwrap();

    let one = "haetty sudo: refused: the request cannot be confirmed in this window\n";
    assert_eq!(said(NO_ITEM), one);
    let same = |cause: &str, got: String| assert_eq!(got.as_bytes(), one.as_bytes(), "{cause}");
    let reads = |cause: &str, got: String, own: &str| assert_eq!(got.as_bytes(), said(own).as_bytes(), "{cause}");
    let tab = Some(b.session.as_str());
    let in_the_store = [
        ("no item for the host", "nowhere", "no sudo password is stored for nowhere"),
        ("another user", "root@testhost", "no sudo password is stored for root on testhost"),
        ("two users and none named", "two", "more than one sudo user is stored for two; name one with --host USER@two"),
        ("a user no item names", "c@two", "no sudo password is stored for c on two"),
        ("another port", "testhost:2222", "no sudo password is stored for testhost:2222"),
        ("no host key", "openhost", "no host key is stored for openhost yet"),
        ("no host key, the user named", "tester@openhost", "no host key is stored for openhost yet"),
    ];
    let row = |cause: &str, text: &str| {
        let shown = b.window.wait(cause, |s| s.lines.as_ref().is_some_and(|l| l[0] == text));
        assert_eq!((shown.lines.map(|l| l.len()), shown.key_asked), (Some(1), 0), "one row and no key: {cause}");
    };
    for (cause, host, shows) in in_the_store {
        same(cause, b.refused(host, &["id"]));
        row(cause, shows);
    }
    same("no tab", b.refused_from(None, Some("testhost"), &["id"]));
    same("a tab the daemon does not have", b.refused_from(Some("no-such-tab"), Some("testhost"), &["id"]));
    row("what no window was asked changes no row", "no host key is stored for openhost yet");

    let name = "the host of the request is not a name haetty sudo takes";
    let malformed =
        [("not a host name", "a,b"), ("not a port", "testhost:0"), ("an option of ssh", "-oProxyCommand=id")];
    for (cause, host) in malformed {
        reads(cause, b.refused(host, &["id"]), name);
        reads(cause, b.refused(&format!("tester@{host}"), &["id"]), name);
        row(cause, name);
    }
    let words = "the command cannot be shown as it would run";
    reads("a word that cannot be shown", b.refused("testhost", &["echo", "a\u{202e}b"]), words);
    reads("the same for a host nothing is stored for", b.refused("nowhere", &["echo", "a\u{202e}b"]), words);
    row("a word that cannot be shown", words);
    reads("no command", b.refused_from(tab, Some("testhost"), &[""]), "no command was given");
    reads("an empty host", b.refused_from(tab, Some(""), &["id"]), "the host name is empty or too long");
    assert_eq!((SUDO_WORDS, SUDO_HOST_NAME), (words, name));
    let no_host = "sudo runs on Linux or a Mac; name a host with --host";
    let windows_host = "sudo runs on Linux or a Mac, and that host is set as a Windows host";
    row("the daemon's own refusals change no row", words);
    reads("no host from a tab of this machine", b.refused_from(tab, None, &["id"]), no_host);
    row("no host from a tab of this machine", no_host);
    reads("a host that is set as a Windows host", b.refused("winhost", &["id"]), windows_host);
    reads("the same with a user", b.refused("tester@winhost", &["id"]), windows_host);
    assert_eq!((SUDO_NO_HOST, SUDO_WINDOWS_HOST), (no_host, windows_host));
    row(
        "the row names the host, the requester's sentence does not",
        "sudo runs on Linux or a Mac, and winhost is set as a Windows host",
    );

    b.window.send(Tell::Seen(Seen { cols: 30, ..HERE }));
    std::thread::sleep(Duration::from_millis(100));
    let long = ["echo", "a command that a window of thirty columns cannot show whole"];
    same("too long to show", b.refused("testhost", &long));
    assert_eq!(b.window.shown().lines, None, "a row that does not fit thirty columns is not drawn cut");
    b.window.send(Tell::Seen(HERE));
    row("too long to show", "the command is too long to show");

    b.window.key_will(|| key().answering(FakeAnswer::WaitForCancel));
    let waiting = b.asks("testhost", &["id"]);
    b.window.key_asked(1);
    let taken = "another sudo request is waiting in this window";
    reads("the line is taken by another request", b.refused("testhost", &["id"]), taken);
    reads("and it reads the same for a host nothing is stored for", b.refused("nowhere", &["id"]), taken);
    assert_eq!(SUDO_LINE_TAKEN, taken);
    b.window.send(Tell::Press { esc: true });
    let d = waiting.recv_timeout(LONG).unwrap();
    assert_eq!((d.code, text(&d.err)), (1, said(BY_ESC)), "the person's own refusal is the other sentence");
    b.window.says("refused");
    b.window.gone();

    assert_eq!(b.window.shown().key_asked, 1, "only the request that fits asked the key");
    assert!(!b.ssh_ran(), "no request started a program");
    assert!(std::fs::read(&store).unwrap() == before, "a refused request changes nothing in the store");
    let ends: Vec<String> = b.outcomes().into_iter().map(|f| f[1].1.clone()).collect();
    assert_eq!(ends, vec!["refused"; in_the_store.len() + 2 * malformed.len() + 11], "one event each in this tab");
    let _ = b.control.close(&b.session);
}

#[test]
fn a_host_that_shows_another_key_after_the_touch_gets_no_value_and_both_sides_are_told() {
    let b = bench("sudo-path-other-key", "normal", value(), Line::open());
    b.fakes.serves(&host_key(0x66));
    let other_key = "the host key of testhost is not the stored one";
    assert_eq!(b.refused("testhost", &["sh", "-c", "echo must-not-run > ran.txt"]), failed(other_key));
    let shown = b.window.says(other_key);
    assert_eq!(shown.key_asked, 1, "this is known only after the key's answer");
    assert!(b.ssh_ran() && b.fakes.lines("calls").is_empty() && !b.fakes.dir.join("ran.txt").exists());
    assert!(!b.fakes.holds(value()), "the value was written nowhere");
    assert_eq!(b.outcomes(), [pair("testhost", "failed")]);
    b.window.gone();

    b.fakes.serves(&b.fakes.key);
    let done = b.asks("testhost", &["echo", "ran"]);
    let d = done.recv_timeout(LONG).expect("an answer");
    assert_eq!((d.code, text(&d.out).as_str()), (0, "ran\n"), "with the stored key the same request runs");
    let _ = b.control.close(&b.session);
}

fn source(rel: &str) -> String {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join(rel);
    std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display())).replace("\r\n", "\n")
}

fn shipped(text: &str) -> &str {
    const GATE: &str = "\n#[cfg(test)]\n";
    let mut from = 0;
    while let Some(i) = text[from..].find(GATE) {
        let at = from + i;
        let next = text[at + GATE.len()..].lines().next().unwrap_or_default();
        if next.contains("mod ") && next.ends_with('{') {
            return &text[..at];
        }
        from = at + GATE.len();
    }
    text
}

fn gated_item<'a>(text: &'a str, opening: &str) -> &'a str {
    let gate = format!("    #[cfg(test)]\n    {opening}");
    assert_eq!(text.matches(opening).count(), 1, "{opening}");
    let at = text.find(&gate).unwrap_or_else(|| panic!("{opening} is not for tests only"));
    let len = text[at..].find("\n    }\n").expect("the end of the item");
    &text[at..at + len]
}

#[test]
fn no_shipped_code_path_starts_a_program_for_a_sudo_request_and_nothing_but_the_key_s_answer_confirms_one() {
    let root = source("src/sudo/mod.rs");
    for name in ["run", "path"] {
        assert_eq!(root.matches(&format!("mod {name};")).count(), 1, "{name}");
        assert!(
            root.contains(&format!("#[cfg(test)]\nmod {name};"))
                || root.contains(&format!("#[cfg(test)]\npub mod {name};"))
        );
    }
    assert!(!root.contains("#[path") && !root.contains("cfg(feature") && !root.contains("cfg(debug_assertions"));

    let src = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut all = vec![];
    files(&src, &mut all, &mut vec![]);
    let test_only = [src.join("sudo").join("run.rs"), src.join("sudo").join("path.rs")];
    let name = |f: &Path| f.strip_prefix(&src).unwrap().to_string_lossy().replace('\\', "/");
    let (mut confirms, mut key_answers, mut desks, mut read) = (vec![], vec![], vec![], 0);
    for file in all.iter().filter(|f| f.extension().is_some_and(|e| e == "rs") && !test_only.contains(f)) {
        let text = std::fs::read_to_string(file).unwrap().replace("\r\n", "\n");
        let live = shipped(&text);
        read += 1;
        assert!(!live.contains("sudo::run") && !live.contains("sudo::path"), "{} names the runner", name(file));
        assert!(!(live.contains("sudo/") && live.contains("#[path")), "{} takes a sudo file by path", name(file));
        for (found, token) in [
            (&mut confirms, "SudoStep::Running"),
            (&mut key_answers, "In::Key { id, turn, given:"),
            (&mut desks, "Desk::with("),
        ] {
            found.extend(std::iter::repeat_n(name(file), live.matches(token).count()));
        }
    }
    assert!(read > 50, "the sources were read: {read}");
    assert_eq!(confirms, ["sudo/line.rs"], "one place asks the daemon for a run");
    assert_eq!(key_answers, ["app_sudo.rs"], "one place makes the key's answer for the line");
    assert_eq!(desks, ["sudo/window.rs"], "a shipped window's line is the one that Default makes");

    let line = source("src/sudo/line.rs");
    let live = shipped(&line);
    let open = gated_item(live, "pub fn open() -> Line {");
    assert_eq!(live.matches("run_open: true").count(), 1);
    assert!(open.contains("run_open: true"), "only a test makes a line whose run is open");
    let ended = gated_item(live, "pub fn ended(");
    assert_eq!(live.matches("run::").count(), 0, "the line does not name the runner");
    assert!(live.contains("#[cfg(test)]\n#[derive(Debug, PartialEq, Eq)]\npub enum Ended {"));
    assert_eq!(live.matches("Ended").count(), 1 + ended.matches("Ended").count(), "a run's end exists for tests only");
    assert!(live.contains("if given && run_open {\n            c.stage = Stage::Granting;\n            return vec![Effect::Answer(id, SudoStep::Running)];"));
    assert!(live.contains("#[cfg(test)]\n        plan: Plan,"), "a shipped run effect does not carry the command");

    let desk = source("src/sudo/window.rs");
    let desk = shipped(&desk);
    assert!(desk.contains("impl Default for Desk {\n    fn default() -> Desk {\n        Desk::with(Line::closed())"));
    let desk_ended = gated_item(desk, "pub fn ended(");
    assert_eq!(desk.matches("run::").count(), 0);
    assert_eq!(desk.matches("Ended").count(), desk_ended.matches("Ended").count());

    let glue = source("src/app_sudo.rs");
    assert_eq!(glue, shipped(&glue), "the adapter has no test part that could differ from what ships");
    assert_eq!(glue.matches("Run").count(), 1);
    assert!(glue.contains("Effect::Run { id, .. } => self.sudo.desk.not_run(id),"), "a run effect is refused");
    assert!(
        glue.contains("window::key_job(&label.0, |value, key| drop((value, key)))"),
        "the value and the host's key are dropped where the store hands them over"
    );
    assert_eq!(glue.matches("scan").count(), 0, "the adapter starts no program of the system");
    assert_eq!(desk.matches("scan::").count(), 2, "the desk only asks whether the system ssh is there");
    assert!(desk.contains("if !cfg!(windows) {\n        Some(Unfit::NotWindows)\n    } else if scan::program(scan::SSH).is_none() {\n        Some(Unfit::NoSsh)"));
    assert!(
        glue.contains("In::Key { id, turn, given: o.result.is_ok() }"),
        "the key's answer comes from the store's worker"
    );
    assert!(glue.contains("#[derive(Default)]\npub(super) struct SudoState {"));

    let plan = source("src/sudo/plan.rs");
    for (file, text) in [("line", live), ("plan", shipped(&plan)), ("mod", shipped(&root))] {
        assert!(!text.contains("scan"), "the shipped {file} names the scan");
    }
    let panel = source("src/app_keychain.rs");
    let mut scans = vec![];
    let asks_a_host = format!("scan::{}(", "scan");
    for file in all.iter().filter(|f| f.extension().is_some_and(|e| e == "rs") && !test_only.contains(f)) {
        let text = std::fs::read_to_string(file).unwrap().replace("\r\n", "\n");
        scans.extend(std::iter::repeat_n(name(file), shipped(&text).matches(&asks_a_host).count()));
    }
    assert_eq!(scans, ["app_keychain.rs"], "only the settings panel asks a host for its key");
    assert_eq!(shipped(&panel).matches("KcCmd::Scan").count(), 1, "and only on the person's key in the panel");
    for (file, text) in
        [("line", live), ("window", desk), ("plan", shipped(&plan)), ("mod", shipped(&root)), ("glue", &glue)]
    {
        for never in ["Command", "process::", "spawn", "env::", "env!", "var(", "Fake", "args("] {
            assert!(!text.contains(never), "the shipped {file} names {never}");
        }
    }

    let keychain = source("src/keychain/mod.rs");
    assert!(keychain.contains("#[cfg(test)]\npub use auth::{Fake, FakeAnswer};"));
    assert_eq!(keychain.matches("Fake").count(), 2);

    let client = source("../haetty-proto/src/client.rs");
    let client = shipped(&client);
    assert_eq!(client.matches("ClientMsg::SudoAnswer").count(), 2, "the port's answer and the pass without a line");
    assert_eq!(client.matches("SudoStep::").count(), 1);
    assert_eq!(client.matches("SudoStep::Pass { reason: NO_SUDO_FIT.to_string() }").count(), 1);
    let daemon = source("../haetty-daemon/src/sudo.rs");
    let daemon = shipped(&daemon);
    assert!(!daemon.contains("env") && !daemon.contains("SudoAnswer") && !daemon.contains("Command"));
    assert_eq!(daemon.matches("SudoOutcome::Ran").count(), 1, "the daemon only passes a run's end on");
    assert_eq!(
        (daemon.matches("SudoOutcome::refused(").count(), daemon.matches("SudoOutcome::refused(NO_FIT)").count()),
        (5, 3),
        "three ends give the one sentence outright, and two choose between it and a cause's own"
    );
    assert!(daemon.contains("const NO_FIT: &str = haetty_proto::client::NO_SUDO_FIT;"));
    assert!(daemon.contains("if let Some(why) = malformed.or(unplaced.then_some(NO_FIT)) {"));
    assert!(daemon.contains("SudoOutcome::refused(self.own.filter(|_| !self.plain).unwrap_or(NO_FIT))"));
    assert!(
        daemon.contains("match haetty_proto::client::SUDO_OWN.iter().find(|own| **own == reason) {"),
        "the reason of a pass is passed on only when it is one of the six causes' sentences, byte for byte"
    );
    assert_eq!(daemon.matches("reason").count(), 12, "and it is read in no other place");
    assert_eq!(daemon.matches("clipped(").count(), 3, "a window's own sentence is passed on only from its last answer");
    assert_eq!(live.matches("SudoStep::Pass").count(), 1, "the line passes through one function");
    assert!(live.contains("Effect::Answer(id, SudoStep::Pass { reason: reason.to_string() })"));
    assert_eq!(live.matches("pass(").count(), 4);
    for call in ["pass(ask.id, SUDO_LINE_TAKEN)", "pass(ask.id, why.says())", "pass(id, NO_ITEM)"] {
        assert!(live.contains(call), "{call}");
    }
    let plan = source("src/sudo/plan.rs");
    let says = &plan[plan.find("    pub fn says(self) -> &'static str {").expect("what a cause says")..];
    let says = &says[..says.find("\n    }\n").expect("the end of the item")];
    assert_eq!(says.matches("=> ").count(), 7, "six sentences of a cause's own, and one arm for the rest");
    assert_eq!(live.matches(".shows(").count(), 1, "what the row says is made in one place, beside the pass");
    assert_eq!(live.matches(".notice").count(), 1, "and it is read in one place");
    assert!(live.contains("return self.noted.as_ref().and_then(|n| n.notice.rows(cols));"), "by the row");
    assert!(plan.contains("\n\npub struct Notice {\n    full: String,\n    bare: Option<String>,\n}"));
    assert!(!plan.contains("]\npub struct Notice"), "the row's sentence can be printed nowhere else");
    assert!(daemon.contains(
        "SudoStep::Done(\n                SudoOutcome::Ran { .. }\n                | SudoOutcome::PasswordRefused\n                | SudoOutcome::Interrupted\n                | SudoOutcome::Failed { .. },\n            ) if runs != Some(c) => {}"
    ));
}
