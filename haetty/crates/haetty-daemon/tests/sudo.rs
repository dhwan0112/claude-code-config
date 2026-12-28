use std::path::{Path, PathBuf};
use std::sync::mpsc::{channel, Receiver};
use std::sync::Arc;
use std::time::{Duration, Instant};

use haetty_daemon::Config;
use haetty_proto::client::{SudoEvent, SudoPort, NO_SUDO_FIT, SUDO_OWN};
use haetty_proto::paths::Endpoint;
use haetty_proto::wire::{CreateSpec, Grid, Secret, SudoAsk, SudoOutcome, SudoStep};
use haetty_proto::{Client, RemoteSession, Role};
use haetty_testkit::platform::{os, shell};

const T: Duration = Duration::from_secs(30);
const WORD: &str = "kc2-daemon-command-word";
const FOLDER: &str = "/srv/kc2-daemon-folder";

fn start(name: &str) -> (PathBuf, Endpoint) {
    let dir = haetty_testkit::run_dir(&format!("sudo-{name}"));
    let ep = Endpoint(haetty_testkit::platform::endpoint_path(&dir));
    let cfg = Config {
        endpoint: ep.clone(),
        state_dir: dir.join("state"),
        run_dir: dir.join("rt"),
        idle_exit: Some(Duration::from_secs(60)),
        health_every: haetty_daemon::HEALTH_EVERY,
    };
    let _ = haetty_daemon::spawn(cfg);
    let end = Instant::now() + T;
    while Client::connect(&ep, Role::Observe, "probe").is_err() {
        assert!(Instant::now() < end, "daemon did not come up");
        std::thread::sleep(Duration::from_millis(20));
    }
    (dir, ep)
}

fn sleeper() -> CreateSpec {
    let (program, args) = shell(os("sleep 60", "Start-Sleep 60"));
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

struct Window {
    client: Arc<Client>,
    port: SudoPort,
    events: Receiver<SudoEvent>,
    _tab: Option<RemoteSession>,
}

impl Window {
    fn showing(ep: &Endpoint, session: Option<&str>) -> Window {
        let client = Arc::new(Client::connect(ep, Role::Control, "window").unwrap());
        let (tx, events) = channel();
        client.on_sudo(move |e| {
            let _ = tx.send(e);
        });
        let tab = session.map(|s| client.attach(s, None).unwrap());
        assert!(client.sync(T));
        Window { port: client.sudo_port(), client, events, _tab: tab }
    }

    fn asked(&self) -> Box<SudoAsk> {
        match self.events.recv_timeout(T).expect("a request for this window") {
            SudoEvent::Ask(ask) => ask,
            SudoEvent::Gone { id } => panic!("request {id} went away before it came"),
            SudoEvent::Grant { id } => panic!("request {id} was granted before it came"),
        }
    }

    fn gone(&self) -> u64 {
        match self.events.recv_timeout(T).expect("word that a request went away") {
            SudoEvent::Gone { id } => id,
            SudoEvent::Grant { id } => panic!("request {id} was granted to a window that is out"),
            SudoEvent::Ask(ask) => panic!("another request came: {ask:?}"),
        }
    }

    fn granted(&self) -> u64 {
        match self.events.recv_timeout(T).expect("the grant of the run") {
            SudoEvent::Grant { id } => id,
            SudoEvent::Gone { id } => panic!("request {id} went away instead of being granted"),
            SudoEvent::Ask(ask) => panic!("another request came: {ask:?}"),
        }
    }

    fn says(&self, id: u64, step: SudoStep) {
        self.port.answer(id, step).unwrap();
        assert!(self.client.sync(T));
    }

    fn quiet(&self) -> bool {
        self.events.recv_timeout(Duration::from_millis(300)).is_err()
    }
}

fn asks(
    ep: &Endpoint,
    session: Option<&str>,
    host: Option<&str>,
    words: &[&str],
) -> (Arc<Client>, Receiver<SudoOutcome>) {
    let client = Arc::new(Client::connect(ep, Role::Control, "sudo").unwrap());
    let (tx, rx) = channel();
    let (c, session, host) = (client.clone(), session.map(str::to_owned), host.map(str::to_owned));
    let words: Vec<String> = words.iter().map(|w| w.to_string()).collect();
    std::thread::spawn(move || {
        if let Ok(outcome) = c.sudo(session.as_deref(), host.as_deref(), words, Some(FOLDER.into())) {
            let _ = tx.send(outcome);
        }
    });
    (client, rx)
}

fn answer_to(ep: &Endpoint, session: Option<&str>, host: Option<&str>, words: &[&str]) -> SudoOutcome {
    asks(ep, session, host, words).1.recv_timeout(T).expect("an answer")
}

fn waits(rx: &Receiver<SudoOutcome>) -> bool {
    rx.recv_timeout(Duration::from_millis(300)).is_err()
}

fn ran(code: i32, out: &str) -> SudoOutcome {
    SudoOutcome::Ran {
        code: Some(code),
        stdout: Secret(out.as_bytes().to_vec()),
        stderr: Secret(b"warn\n".to_vec()),
        cut: false,
    }
}

fn files(dir: &Path, out: &mut Vec<PathBuf>) {
    for e in std::fs::read_dir(dir).unwrap().flatten() {
        if e.path().is_dir() {
            files(&e.path(), out);
        } else {
            out.push(e.path());
        }
    }
}

fn logged(dir: &Path) -> Vec<Vec<String>> {
    let mut all = vec![];
    files(&dir.join("state"), &mut all);
    let mut lines = vec![];
    for file in all {
        let text = String::from_utf8_lossy(&std::fs::read(&file).unwrap()).into_owned();
        for forbidden in [WORD, FOLDER, "forged-output", "kc2-daemon-output"] {
            assert!(!text.contains(forbidden), "{} holds {forbidden}", file.display());
        }
        for line in text.lines().filter(|l| l.split('\t').nth(2) == Some("sudo_request")) {
            lines.push(line.split('\t').skip(3).map(str::to_owned).collect());
        }
    }
    lines
}

fn event(session: &str, host: &str, outcome: &str) -> Vec<String> {
    vec![session.to_string(), format!("host={host}"), format!("outcome={outcome}")]
}

fn pass(why: &str) -> SudoStep {
    SudoStep::Pass { reason: why.to_string() }
}

fn refusal(why: &str) -> SudoStep {
    SudoStep::Done(SudoOutcome::refused(why))
}

#[test]
fn a_request_goes_to_the_window_that_shows_its_tab_and_only_the_window_granted_the_run_tells_its_end() {
    let (dir, ep) = start("pass");
    let maker = Client::connect(&ep, Role::Control, "maker").unwrap();
    let session = maker.create(sleeper()).unwrap();
    let window = Window::showing(&ep, Some(&session));
    let elsewhere = Window::showing(&ep, None);

    let (_asker, answer) = asks(&ep, Some(&session), Some("tester@testhost"), &["echo", WORD, "two words"]);
    let ask = window.asked();
    assert_eq!(
        *ask,
        SudoAsk {
            id: ask.id,
            session: session.clone(),
            host: Secret(Some("tester@testhost".into())),
            words: Secret(vec!["echo".into(), WORD.into(), "two words".into()]),
            cwd: Secret(Some(FOLDER.into())),
        }
    );
    assert!(waits(&answer) && elsewhere.quiet(), "only the window that shows the tab is asked");

    for step in [SudoStep::Running, SudoStep::Done(ran(0, "forged-output")), pass("no"), refusal("no")] {
        elsewhere.says(ask.id, step.clone());
        maker.send(&haetty_proto::ClientMsg::SudoAnswer { id: ask.id, step }).unwrap();
    }
    assert!(
        maker.sync(T) && waits(&answer) && elsewhere.quiet(),
        "an answer from a client that was not asked is dropped"
    );

    let ends = [
        ran(0, "forged-output"),
        SudoOutcome::PasswordRefused,
        SudoOutcome::Interrupted,
        SudoOutcome::failed("testhost cannot be reached"),
    ];
    for end in ends {
        window.says(ask.id, SudoStep::Done(end));
    }
    assert!(waits(&answer) && window.quiet(), "the end of a run is not taken from a window that was not granted it");

    window.says(ask.id, SudoStep::Running);
    assert_eq!(window.granted(), ask.id);
    assert!(waits(&answer), "running is not an answer");
    window.says(ask.id, SudoStep::Running);
    window.says(ask.id, pass("no"));
    assert!(waits(&answer) && window.quiet(), "one grant for one request, and a granted window cannot pass it on");
    window.says(ask.id, SudoStep::Done(ran(3, "kc2-daemon-output\n")));
    assert_eq!(answer.recv_timeout(T).unwrap(), ran(3, "kc2-daemon-output\n"));
    window.says(ask.id, SudoStep::Done(SudoOutcome::PasswordRefused));
    assert!(window.quiet());

    let log = maker.session_log(&session).unwrap();
    let ours: Vec<_> = log.iter().filter(|e| e.kind == "sudo_request").map(|e| e.fields.clone()).collect();
    assert_eq!(ours, [vec![("host".to_string(), "testhost".to_string()), ("outcome".to_string(), "ran".to_string())]]);
    assert_eq!(logged(&dir), [event(&session, "testhost", "ran")], "the user name is not in the event");
    let _ = maker.close(&session);
}

#[test]
fn the_one_who_asks_cannot_answer_its_own_request_even_when_it_shows_the_tab() {
    let (dir, ep) = start("self");
    let maker = Client::connect(&ep, Role::Control, "maker").unwrap();
    let session = maker.create(sleeper()).unwrap();
    let window = Window::showing(&ep, Some(&session));

    let asker = Window::showing(&ep, Some(&session));
    let (tx, answer) = channel();
    let (c, s) = (asker.client.clone(), session.clone());
    std::thread::spawn(move || {
        let _ = tx.send(c.sudo(Some(&s), None, vec!["id".into()], None));
    });
    let ask = window.asked();
    assert!(asker.quiet(), "the one who asks is not shown its own request");
    asker.port.answer(ask.id, SudoStep::Running).unwrap();
    asker.port.answer(ask.id, SudoStep::Done(ran(0, "forged-output"))).unwrap();
    asker.port.answer(ask.id, pass("no")).unwrap();
    assert!(
        waits_any(&answer) && window.quiet() && asker.quiet(),
        "its own answer is dropped and it is granted nothing"
    );
    window.port.answer(ask.id, refusal("refused in the window")).unwrap();
    assert_eq!(answer.recv_timeout(T).unwrap().unwrap(), SudoOutcome::refused("refused in the window"));
    assert_eq!(logged(&dir), [event(&session, "", "refused")]);
    let _ = maker.close(&session);
}

fn waits_any<V>(rx: &Receiver<V>) -> bool {
    rx.recv_timeout(Duration::from_millis(300)).is_err()
}

#[test]
fn a_malformed_request_is_told_so_and_every_other_request_no_window_can_show_gets_the_one_sentence() {
    let (dir, ep) = start("refused");
    let maker = Client::connect(&ep, Role::Control, "maker").unwrap();
    let session = maker.create(sleeper()).unwrap();
    let unseen = maker.create(sleeper()).unwrap();
    let window = Window::showing(&ep, Some(&session));
    let refused = |s: Option<&str>, host: Option<&str>, words: &[&str]| match answer_to(&ep, s, host, words) {
        SudoOutcome::Refused { reason } => reason,
        other => panic!("not refused: {other:?}"),
    };
    let many: Vec<&str> = std::iter::repeat_n("w", 257).collect();
    let long = "x".repeat((64 << 10) + 1);
    let one = "the request cannot be confirmed in this window";
    assert_eq!(NO_SUDO_FIT, one);
    let reads = |reason: String, text: &str, cause: &str| assert_eq!(reason.as_bytes(), text.as_bytes(), "{cause}");
    let (no_command, too_long, bad_host) =
        ("no command was given", "the command is too long", "the host name is empty or too long");
    reads(refused(Some(&session), None, &[]), no_command, "no command");
    reads(refused(Some(&session), None, &["", WORD]), no_command, "an empty first word");
    reads(refused(Some(&session), None, &many), too_long, "too many words");
    reads(refused(Some(&session), None, &["echo", &long]), too_long, "too many bytes");
    reads(refused(Some(&session), Some(""), &["id"]), bad_host, "an empty host");
    reads(refused(Some(&session), Some(&"h".repeat(256)), &["id"]), bad_host, "a host that is too long");
    reads(refused(None, None, &[]), no_command, "the request's own form is said first, whatever else is wrong");
    reads(refused(None, Some("testhost"), &["id", WORD]), one, "no tab");
    reads(refused(Some("no-such-tab"), Some("testhost"), &["id"]), one, "a tab this daemon does not have");
    reads(refused(Some(&unseen), Some("test\u{1b}host"), &["id"]), one, "a tab no window shows");
    assert!(window.quiet(), "none of them reached a window");

    let passed = |reason: &str| {
        let (_asker, answer) = asks(&ep, Some(&session), Some("testhost"), &["id"]);
        let ask = window.asked();
        window.says(ask.id, pass(reason));
        match answer.recv_timeout(T).unwrap() {
            SudoOutcome::Refused { reason } => reason,
            other => panic!("not refused: {other:?}"),
        }
    };
    assert_eq!(
        SUDO_OWN,
        [
            "the command cannot be shown as it would run",
            "the host of the request is not a name haetty sudo takes",
            "haetty sudo starts from a window on Windows only, for now",
            "this machine has no system ssh",
            "another sudo request is waiting in this window",
            "sudo runs on Linux or a Mac; name a host with --host",
            "sudo runs on Linux or a Mac, and that host is set as a Windows host",
        ]
    );
    for own in SUDO_OWN {
        reads(passed(own), own, "a cause that is decided before the store is read");
    }
    for store in [
        one,
        "no sudo password is stored for testhost",
        "no host key is stored for testhost yet",
        "the password store has not been made",
        "this machine has no system ssh, and more",
        "sudo runs on Linux or a Mac, and testhost is set as a Windows host",
        "",
    ] {
        reads(passed(store), one, "whatever else a window says is not passed on");
    }

    let log = logged(&dir);
    assert_eq!(log.len(), 24);
    assert!(log.iter().all(|l| l.len() == 3 && l[2] == "outcome=refused"), "{log:?}");
    assert_eq!(
        log[7..10],
        [
            event("", "testhost", "refused"),
            event("no-such-tab", "testhost", "refused"),
            event(&unseen, "testhost", "refused")
        ]
    );
    for s in [&session, &unseen] {
        let _ = maker.close(s);
    }
}

#[test]
fn a_window_that_cannot_show_a_request_passes_it_on_and_a_person_s_refusal_ends_it_for_every_window() {
    let (dir, ep) = start("windows");
    let maker = Client::connect(&ep, Role::Control, "maker").unwrap();
    let session = maker.create(sleeper()).unwrap();

    let plain = Client::connect(&ep, Role::Control, "old-window").unwrap();
    let _tab = plain.attach(&session, None).unwrap();
    assert!(plain.sync(T));
    assert_eq!(answer_to(&ep, Some(&session), Some("testhost"), &["id"]), SudoOutcome::refused(NO_SUDO_FIT));

    let (first, second) = (Window::showing(&ep, Some(&session)), Window::showing(&ep, Some(&session)));
    let (_asker, answer) = asks(&ep, Some(&session), Some("testhost"), &["id", WORD]);
    let (a, b) = (first.asked(), second.asked());
    assert_eq!(a, b);
    assert!(waits(&answer), "the window without a line passed, and two others still show the request");
    first.says(a.id, pass("another sudo request is waiting in this window"));
    assert!(waits(&answer) && second.quiet(), "a window that passes leaves the request with the other window");
    first.says(a.id, SudoStep::Running);
    first.says(a.id, refusal("no"));
    assert!(waits(&answer) && first.quiet() && second.quiet(), "a window that passed has no say any more");
    second.says(a.id, pass(&format!("too long\n\u{1b}[2J{}", "x".repeat(400))));
    assert_eq!(
        answer.recv_timeout(T).unwrap(),
        SudoOutcome::refused(NO_SUDO_FIT),
        "the last pass ends the request with the one sentence, whatever reason a window gave"
    );

    let third = Window::showing(&ep, Some(&session));
    let (_asker, answer) = asks(&ep, Some(&session), Some("testhost"), &["id"]);
    let asked = [first.asked(), second.asked(), third.asked()];
    second.says(asked[0].id, SudoStep::Running);
    assert_eq!(second.granted(), asked[0].id);
    assert_eq!((first.gone(), third.gone()), (asked[0].id, asked[0].id), "the others take their lines away");
    first.says(asked[0].id, SudoStep::Done(ran(0, "forged-output")));
    third.says(asked[0].id, SudoStep::Running);
    assert!(waits(&answer) && third.quiet(), "only the window that was granted the run tells its end");
    second.says(asked[0].id, SudoStep::Done(SudoOutcome::PasswordRefused));
    assert_eq!(answer.recv_timeout(T).unwrap(), SudoOutcome::PasswordRefused);

    let (_asker, answer) = asks(&ep, Some(&session), Some("testhost"), &["id"]);
    let asked = [first.asked(), second.asked(), third.asked()];
    third.says(asked[0].id, refusal("refused in the window"));
    assert_eq!(answer.recv_timeout(T).unwrap(), SudoOutcome::refused("refused in the window"));
    assert_eq!((first.gone(), second.gone()), (asked[0].id, asked[0].id), "Esc in one window ends it in every window");
    assert!(third.quiet(), "the window that ended it is told nothing more");

    let (_asker, answer) = asks(&ep, Some(&session), Some("testhost"), &["id"]);
    let asked = [first.asked(), second.asked(), third.asked()];
    first.says(asked[0].id, SudoStep::Done(SudoOutcome::TimedOut));
    assert_eq!(answer.recv_timeout(T).unwrap(), SudoOutcome::TimedOut);
    assert_eq!((second.gone(), third.gone()), (asked[0].id, asked[0].id));

    assert_eq!(
        logged(&dir),
        [
            event(&session, "testhost", "refused"),
            event(&session, "testhost", "refused"),
            event(&session, "testhost", "password_refused"),
            event(&session, "testhost", "refused"),
            event(&session, "testhost", "timed_out"),
        ]
    );
    let _ = maker.close(&session);
}

#[test]
fn a_request_ends_when_the_one_who_asked_the_window_or_the_tab_goes_away_and_a_started_one_is_interrupted() {
    let (dir, ep) = start("gone");
    let maker = Client::connect(&ep, Role::Control, "maker").unwrap();
    let session = maker.create(sleeper()).unwrap();
    let window = Window::showing(&ep, Some(&session));

    let (asker, answer) = asks(&ep, Some(&session), Some("testhost"), &["id"]);
    let ask = window.asked();
    asker.disconnect();
    assert_eq!(window.gone(), ask.id);
    assert!(answer.recv_timeout(Duration::from_secs(5)).is_err(), "nobody is left to answer");

    let (asker, _answer) = asks(&ep, Some(&session), Some("testhost"), &["id"]);
    let ask = window.asked();
    window.says(ask.id, SudoStep::Running);
    assert_eq!(window.granted(), ask.id);
    asker.disconnect();
    assert_eq!(window.gone(), ask.id, "the window is told to stop a run nobody waits for");

    let leaving = Window::showing(&ep, Some(&session));
    let (_asker, answer) = asks(&ep, Some(&session), Some("testhost"), &["id"]);
    let (a, b) = (window.asked(), leaving.asked());
    assert_eq!(a.id, b.id);
    leaving.client.disconnect();
    assert!(waits(&answer) && window.quiet(), "one window is still there");
    window.client.disconnect();
    assert_eq!(answer.recv_timeout(T).unwrap(), SudoOutcome::refused(NO_SUDO_FIT));

    let window = Window::showing(&ep, Some(&session));
    let (_asker, answer) = asks(&ep, Some(&session), Some("testhost"), &["id"]);
    let ask = window.asked();
    window.says(ask.id, SudoStep::Running);
    assert_eq!(window.granted(), ask.id);
    window.client.disconnect();
    assert_eq!(answer.recv_timeout(T).unwrap(), SudoOutcome::Interrupted, "a run whose window went away");

    let window = Window::showing(&ep, Some(&session));
    let other = maker.create(sleeper()).unwrap();
    let beside = Window::showing(&ep, Some(&other));
    let (_asker, started) = asks(&ep, Some(&other), Some("testhost"), &["id"]);
    let run = beside.asked();
    beside.says(run.id, SudoStep::Running);
    assert_eq!(beside.granted(), run.id);
    maker.close(&other).unwrap();
    assert_eq!(started.recv_timeout(T).unwrap(), SudoOutcome::Interrupted, "a run whose tab closed");
    assert_eq!(beside.gone(), run.id);

    let (_asker, answer) = asks(&ep, Some(&session), Some("testhost"), &["id"]);
    let ask = window.asked();
    maker.close(&session).unwrap();
    assert_eq!(answer.recv_timeout(T).unwrap(), SudoOutcome::refused(NO_SUDO_FIT));
    assert_eq!(window.gone(), ask.id);

    let mut log = logged(&dir);
    log.sort();
    let mut expected = vec![
        event(&session, "testhost", "refused"),
        event(&session, "testhost", "interrupted"),
        event(&session, "testhost", "refused"),
        event(&session, "testhost", "interrupted"),
        event(&other, "testhost", "interrupted"),
        event(&session, "testhost", "refused"),
    ];
    expected.sort();
    assert_eq!(log, expected);
}
