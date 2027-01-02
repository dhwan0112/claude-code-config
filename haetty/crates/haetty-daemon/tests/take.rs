#![cfg(unix)]

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use haetty_cc::msg::Mode;
use haetty_daemon::{Config, HostPolicy};
use haetty_proto::paths::Endpoint;
use haetty_proto::transport::{dial, Dial, Stream};
use haetty_proto::wire::{
    read_msg, write_msg, ClientMsg, CreateSpec, DaemonMsg, Grid, MessageState, Origin, ProgramKind, ProgramState,
    Secret, SessionInfo, Via, MAGIC, VERSION,
};
use haetty_proto::{Client, RemoteSession, Role};

type Table = Arc<Mutex<HashMap<String, HostPolicy>>>;

const LONG: Duration = Duration::from_secs(30);
const ON: &str = "\x1b[?2004h";
const OFF: &str = "\x1b[?2004l";

fn says(state: &str) -> String {
    format!("\x1b]7501;state={state}:app=antigravity\x07")
}

fn until(what: &str, ok: impl FnMut() -> bool) {
    haetty_testkit::wait_until(what, LONG, ok);
}

struct Bench {
    dir: PathBuf,
    ep: Endpoint,
    gui: Client,
    table: Table,
}

fn bench(name: &str) -> Bench {
    let dir = haetty_testkit::run_dir(&format!("take-{name}"));
    let ep = Endpoint(haetty_testkit::platform::endpoint_path(&dir));
    let cfg = Config {
        endpoint: ep.clone(),
        state_dir: dir.join("state"),
        run_dir: dir.join("rt"),
        idle_exit: Some(Duration::from_secs(60)),
        health_every: haetty_daemon::HEALTH_EVERY,
    };
    let table: Table = Arc::new(Mutex::new(HashMap::new()));
    let rules = table.clone();
    let policy: haetty_daemon::Policy = Box::new(move |h| rules.lock().unwrap().get(h).copied().unwrap_or_default());
    let _ = haetty_daemon::spawn_full(cfg, None, Some(policy));
    let gui = haetty_testkit::wait_for("the daemon", LONG, || Client::connect(&ep, Role::Control, "gui").ok());
    Bench { dir, ep, gui, table }
}

impl Bench {
    fn spec(&self, program: String, args: Vec<String>) -> CreateSpec {
        CreateSpec {
            program,
            args,
            cwd: None,
            env: vec![],
            size: Grid { cols: 60, rows: 10, cell_width: 9, cell_height: 18 },
            scrollback_limit: 10_000,
            default_fg: [200, 200, 200],
            default_bg: [20, 20, 20],
            palette: vec![],
            cursor_color: None,
            claude_integration: false,
            shell_integration: false,
            ide_integration: false,
            program_status: true,
            engine: String::new(),
        }
    }

    fn fake(&self, args: &[&str]) -> Fake<'_> {
        let fake = self.fake_files();
        let args = args.iter().map(|a| a.to_string()).collect();
        self.opened(self.spec(fake.0.display().to_string(), args), fake.1)
    }

    fn opened(&self, spec: CreateSpec, got: PathBuf) -> Fake<'_> {
        let id = self.gui.create(spec).unwrap();
        let s = self.gui.attach(&id, None).unwrap();
        let up = got.with_extension("up");
        until("the fake agy to start", || up.exists());
        Fake { b: self, id, got, s, said: std::cell::Cell::new(0) }
    }

    fn fake_files(&self) -> (PathBuf, PathBuf) {
        let (script, got) = (self.dir.join("fake.py"), self.dir.join("agy.bin"));
        let py = "import os, select, sys, tty\n\
              got = sys.argv[1]\n\
              tty.setraw(0)\n\
              out = os.open(got, os.O_WRONLY | os.O_CREAT | os.O_APPEND, 0o600)\n\
              open(got[:-4] + '.up', 'w').write('ready')\n\
              n = 0\n\
              while True:\n\
              \x20   if select.select([0], [], [], 0.05)[0]:\n\
              \x20       b = os.read(0, 65536)\n\
              \x20       if not b:\n\
              \x20           break\n\
              \x20       os.write(out, b)\n\
              \x20   say = '%s.say%d' % (got, n)\n\
              \x20   if os.path.exists(say):\n\
              \x20       b = open(say, 'rb').read()\n\
              \x20       if b == b'quit':\n\
              \x20           break\n\
              \x20       os.write(1, b)\n\
              \x20       n += 1\n";
        std::fs::write(&script, py).unwrap();
        let exe = self.dir.join("bin/agy");
        std::fs::create_dir_all(exe.parent().unwrap()).unwrap();
        haetty_testkit::executable_script(
            &exe,
            format!("#!/bin/sh\npython3 -I '{}' '{}'\nexit 0\n", script.display(), got.display()),
        );
        (exe, got)
    }

    fn info(&self, id: &str) -> SessionInfo {
        self.gui.list_sessions().unwrap().into_iter().find(|s| s.id == id).unwrap()
    }

    fn state(&self, id: u64) -> MessageState {
        self.gui.messages(None).unwrap().into_iter().find(|m| m.id == id).unwrap().state
    }

    fn report(&self, session: &str, event: &str) {
        self.report_with(session, event, "{}");
    }

    fn report_with(&self, session: &str, event: &str, json: &str) {
        let rep = Client::connect(&self.ep, Role::Report, "hook").unwrap();
        rep.send(&ClientMsg::Hook {
            session: Some(session.to_string()),
            event: event.into(),
            json: Secret(json.into()),
            ts_ms: 1,
            snapshot: None,
        })
        .unwrap();
        assert!(rep.sync(Duration::from_secs(5)));
    }

    fn done(self) {
        for s in self.gui.list_sessions().unwrap() {
            self.gui.close(&s.id).unwrap();
        }
        assert!(self.gui.sync(Duration::from_secs(5)));
        haetty_testkit::remove_dir_all(&self.dir);
    }
}

struct Fake<'a> {
    b: &'a Bench,
    id: String,
    got: PathBuf,
    s: RemoteSession,
    said: std::cell::Cell<u32>,
}

impl Fake<'_> {
    fn prints(&self, text: &str) {
        let n = self.said.replace(self.said.get() + 1);
        let name = format!("{}.say{n}", self.got.display());
        let part = format!("{name}.part");
        std::fs::write(&part, text).unwrap();
        std::fs::rename(&part, &name).unwrap();
    }

    fn until_state(&self, want: ProgramState) {
        until(&format!("the mark {want:?}"), || {
            self.b.info(&self.id).program_mark.is_some_and(|m| (m.program, m.state) == (ProgramKind::Agy, want))
        });
    }

    fn until_bracketed(&self, on: bool) {
        until("the terminal's mode", || self.s.handle.snapshot().is_some_and(|s| s.modes.bracketed_paste == on));
    }

    fn got(&self) -> String {
        String::from_utf8(std::fs::read(&self.got).unwrap_or_default()).unwrap()
    }

    fn settled(&self) -> String {
        std::thread::sleep(Duration::from_millis(400));
        self.got()
    }

    fn take(&self, id: u64) -> Result<u64, String> {
        self.b.gui.take_message(&self.id, id).unwrap()
    }

    fn sent(&self, text: &str) -> u64 {
        self.b.gui.send_message(None, "", Some(&self.id), false, text).unwrap().unwrap()
    }
}

fn pasted(body: &str) -> String {
    format!("\x1b[200~{body}\x1b[201~")
}

fn from_outside(id: u64, text: &str) -> String {
    pasted(&format!(
        "[haetty: message {id} from a command outside haetty's tabs, sender not verified]\n{text}\n[haetty: end of message {id}]"
    ))
}

#[test]
fn a_message_reaches_an_agent_tab_only_by_the_persons_act_whole_once_and_without_enter() {
    let b = bench("whole");
    let f = b.fake(&[]);
    f.prints(&format!("{ON}{}", says("idle")));
    f.until_state(ProgramState::Waiting);
    f.until_bracketed(true);
    f.s.handle.write(Origin::Human, b"half a line".to_vec());
    until("the typed text", || f.got() == "half a line");

    let sender = b.gui.create(b.spec("/bin/sleep".into(), vec!["60".into()])).unwrap();
    let text = "first\r\nsecond \u{1b}[201~ end\n";
    let one = b.gui.send_message(Some(&sender), "t3", Some(&f.id), false, text).unwrap().unwrap();
    let two = f.sent("the next one");
    until("the marks of an attached window", || f.s.handle.message_marks().queued == 2);
    assert_eq!(f.s.handle.message_marks(), b.info(&f.id).messages);
    for state in ["working", "idle", "done"] {
        f.prints(&says(state));
    }
    f.until_state(ProgramState::Done);
    assert_eq!(f.settled(), "half a line", "no byte before the act, whatever the program reports");
    assert_eq!((b.state(one), b.state(two)), (MessageState::Queued, MessageState::Queued));

    assert_eq!(f.take(one), Ok(one));
    let paste = pasted(&format!(
        "[haetty: message {one} from t3, sender not verified, not typed by the person; no way to answer from this tab]\n\
         first\nsecond [201~ end\n[haetty: end of message {one}]"
    ));
    until("the paste", || f.got().len() >= "half a line".len() + paste.len());
    assert_eq!(f.settled(), format!("half a line{paste}"), "one bracketed piece after the typed text, no Enter");
    assert_eq!(b.state(one), MessageState::Delivered);
    until("one fewer", || f.s.handle.message_marks().queued == 1);

    assert_eq!(f.take(one), Err(format!("message {one} does not wait any more")));
    assert!(f.take(999).unwrap_err().starts_with("no message 999 waits"));
    assert!(b.gui.take_message(&sender, two).unwrap().is_err(), "a message of another tab");
    assert_eq!(f.settled(), format!("half a line{paste}"), "nothing twice and nothing by mistake");
    assert_eq!(f.take(two), Ok(two));
    until("the second", || f.got().ends_with(&from_outside(two, "the next one")));
    until("an empty queue", || f.s.handle.message_marks().queued == 0);
    let log = std::fs::read_to_string(b.dir.join("state/events.log")).unwrap();
    assert_eq!(log.lines().filter(|l| l.contains("message_delivered") && l.contains("by=outside_tabs")).count(), 2);
    assert!(!log.contains("second") && !log.contains("the next one"), "the log never holds the text");
    b.done();
}

#[test]
fn nothing_is_pasted_while_the_program_asks_even_when_a_later_hook_says_it_works() {
    let b = bench("asks");
    let f = b.fake(&[]);
    f.prints(&format!("{ON}{}", says("blocked")));
    f.until_state(ProgramState::Asking);
    f.until_bracketed(true);
    let id = f.sent("go on");
    let asks = Err("agy asks a question; nothing is pasted now".to_string());
    assert_eq!(f.take(id), asks);
    b.report(&f.id, "agy:PreInvocation");
    f.until_state(ProgramState::Working);
    assert_eq!(f.take(id), asks, "the hook does not close the question the line reported");
    assert_eq!((f.settled().as_str(), b.state(id)), ("", MessageState::Queued));
    f.prints(&says("idle"));
    f.until_state(ProgramState::Waiting);
    assert_eq!(f.take(id), Ok(id));
    until("the paste", || f.got() == from_outside(id, "go on"));
    b.done();
}

#[test]
fn nothing_is_pasted_without_bracketed_paste() {
    let b = bench("mode");
    let f = b.fake(&[]);
    f.prints(&format!("{ON}{}", says("idle")));
    f.until_state(ProgramState::Waiting);
    f.until_bracketed(true);
    f.prints(OFF);
    f.until_bracketed(false);
    let id = f.sent("two\nlines");
    let e = f.take(id).unwrap_err();
    assert!(e.contains("bracketed paste is off") && e.ends_with("nothing was pasted"), "{e}");
    assert_eq!((f.settled().as_str(), b.state(id)), ("", MessageState::Queued));
    f.prints(ON);
    f.until_bracketed(true);
    assert_eq!(f.take(id), Ok(id));
    until("the paste", || f.got() == from_outside(id, "two\nlines"));
    b.done();
}

#[test]
fn nothing_is_pasted_into_the_shell_that_is_left_when_the_program_ended() {
    let b = bench("ended");
    let (exe, got) = b.fake_files();
    let after = b.dir.join("after.bin");
    let over = b.dir.join("over");
    let script = format!(
        "'{}'; printf '\\033[?2004h'; stty raw -echo; : > '{}'; cat > '{}'",
        exe.display(),
        over.display(),
        after.display()
    );
    let (program, args) = haetty_testkit::platform::shell(&script);
    let f = b.opened(b.spec(program, args), got);
    f.prints(&format!("{ON}{}", says("idle")));
    f.until_state(ProgramState::Waiting);
    let id = f.sent("rm the build folder");
    f.prints("quit");
    until("the shell after it", || over.exists());
    let e = f.take(id).unwrap_err();
    assert!(e.contains("does not run in session") || e.starts_with("no program that takes messages runs"), "{e}");
    until("the mark to go", || b.info(&f.id).program_mark.is_none());
    assert!(f.take(id).unwrap_err().starts_with("no program that takes messages runs"));
    let again = b.gui.send_message(None, "", Some(&f.id), false, "x").unwrap().unwrap_err();
    assert!(again.starts_with("no Claude Code runs in session"), "a shell is refused again: {again}");
    std::thread::sleep(Duration::from_millis(400));
    assert_eq!(std::fs::read(&after).unwrap_or_default(), b"", "the shell got nothing");
    assert_eq!(b.state(id), MessageState::Queued);
    b.done();
}

fn hello(ep: &Endpoint, role: Role, via: Via) -> Stream {
    let end = Instant::now() + LONG;
    loop {
        if let Dial::Connected(mut s) = dial(ep, Duration::from_secs(5)) {
            write_msg(&mut s, &ClientMsg::Hello { magic: MAGIC, version: VERSION, role, name: "t".into(), via })
                .unwrap();
            let welcome: DaemonMsg = read_msg(&mut s).unwrap();
            assert!(matches!(welcome, DaemonMsg::Welcome { .. }), "{welcome:?}");
            return s;
        }
        assert!(Instant::now() < end, "no connection to the daemon");
        std::thread::sleep(Duration::from_millis(20));
    }
}

#[test]
fn observing_reporting_task_and_remote_clients_cannot_take_a_message() {
    let b = bench("roles");
    let f = b.fake(&[]);
    f.prints(&format!("{ON}{}", says("idle")));
    f.until_state(ProgramState::Waiting);
    f.until_bracketed(true);
    b.gui.set_observable(&f.id, true).unwrap();
    let id = f.sent("for the person here");
    let take = ClientMsg::TakeMessage { req: 9, session: f.id.clone(), id };
    for role in [Role::Observe, Role::Report, Role::Task] {
        let mut s = hello(&b.ep, role, Via::Direct);
        write_msg(&mut s, &take).unwrap();
        let said: DaemonMsg = read_msg(&mut s).unwrap();
        assert!(
            matches!(&said, DaemonMsg::Denied { what } if what.starts_with("TakeMessage as ")),
            "{role:?}: {said:?}"
        );
    }
    let mut far = hello(&b.ep, Role::Control, Via::Bridge { env: Secret(vec![]) });
    write_msg(&mut far, &take).unwrap();
    let said: DaemonMsg = read_msg(&mut far).unwrap();
    assert!(
        matches!(&said, DaemonMsg::MessageResult { req: 9, result: Err(e) } if e.contains("only on the machine")),
        "{said:?}"
    );
    assert_eq!((f.settled().as_str(), b.state(id)), ("", MessageState::Queued));
    assert_eq!(f.take(id), Ok(id));
    b.done();
}

#[test]
fn a_message_from_another_machine_waits_for_the_person_and_its_pair_is_looked_at_again_on_taking() {
    let b = bench("far");
    let on = HostPolicy { mode: Mode::Receive, bypass: false };
    b.table.lock().unwrap().insert("kramers".into(), on);
    let relay = Client::connect(&b.ep, Role::Control, "relay").unwrap();
    relay.relay("kramers", true).unwrap();
    let f = b.fake(&["--dangerously-skip-permissions"]);
    f.prints(&format!("{ON}{}", says("idle")));
    f.until_state(ProgramState::Waiting);
    f.until_bracketed(true);
    let one = relay.relay_in("kramers", "t3", &f.id, false, 1, "from afar").unwrap().unwrap();
    let two = relay.relay_in("kramers", "t3", &f.id, false, 1, "and another").unwrap().unwrap();
    assert_eq!(f.settled(), "");
    assert_eq!(f.take(one), Ok(one));
    let want = pasted("[haetty: message from kramers:t3, 9 B, reply with haetty send kramers:t3]\nfrom afar");
    until("the paste", || f.got() == want);
    b.table.lock().unwrap().insert("kramers".into(), HostPolicy { mode: Mode::Off, bypass: false });
    assert!(f.take(two).unwrap_err().contains("are off here"));
    assert_eq!((f.settled(), b.state(two)), (want, MessageState::Cancelled));
    b.done();
}

#[test]
fn claude_code_that_starts_in_an_agent_tab_brings_the_rule_on_bypass_back() {
    let b = bench("bypass");
    let pair = |bypass| HostPolicy { mode: Mode::Receive, bypass };
    b.table.lock().unwrap().insert("kramers".into(), pair(false));
    let relay = Client::connect(&b.ep, Role::Control, "relay").unwrap();
    relay.relay("kramers", true).unwrap();
    let arrives = |bypass: bool| {
        b.table.lock().unwrap().insert("kramers".into(), pair(false));
        let (exe, got) = b.fake_files();
        let _ = std::fs::remove_file(&got);
        let _ = std::fs::remove_file(got.with_extension("up"));
        let mut spec = b.spec(exe.display().to_string(), vec![]);
        spec.claude_integration = true;
        let f = b.opened(spec, got);
        b.report(&f.id, "agy:SessionStart");
        f.until_state(ProgramState::Waiting);
        let id = relay.relay_in("kramers", "t3", &f.id, false, 1, "from afar").unwrap().unwrap();
        assert_eq!((f.settled().as_str(), b.state(id)), ("", MessageState::Queued));
        b.table.lock().unwrap().insert("kramers".into(), pair(bypass));
        let mode = r#"{"session_id":"c","permission_mode":"bypassPermissions"}"#;
        for event in ["SessionStart", "UserPromptSubmit", "Stop"] {
            b.report_with(&f.id, event, mode);
        }
        (b.state(id), f.settled())
    };
    let (state, got) = arrives(false);
    assert_eq!((state, got.as_str()), (MessageState::Cancelled, ""));
    let (state, got) = arrives(true);
    assert_eq!(state, MessageState::Delivered, "the same tab gets it where the pair allows bypass");
    assert!(got.contains("from afar"), "{got}");
    b.done();
}

#[test]
fn a_question_taken_by_the_person_is_answered_from_that_tab() {
    let b = bench("ask");
    let f = b.fake(&[]);
    f.prints(&format!("{ON}{}", says("idle")));
    f.until_state(ProgramState::Waiting);
    f.until_bracketed(true);
    let asker = b.gui.create(b.spec("/bin/sleep".into(), vec!["60".into()])).unwrap();
    let ask = b.gui.send_message(Some(&asker), "t1", Some(&f.id), true, "Which branch?").unwrap().unwrap();
    assert_eq!(b.state(ask), MessageState::Queued);
    assert_eq!(f.take(ask), Ok(ask));
    assert_eq!(b.state(ask), MessageState::Delivered);
    b.gui.send_message(Some(&f.id), "", Some(&asker), false, "main").unwrap().unwrap();
    let all = b.gui.messages(None).unwrap();
    let q = all.iter().find(|m| m.id == ask).unwrap();
    assert_eq!((q.state, q.answer.as_ref().map(|a| a.0.as_str())), (MessageState::Answered, Some("main")));
    b.done();
}
