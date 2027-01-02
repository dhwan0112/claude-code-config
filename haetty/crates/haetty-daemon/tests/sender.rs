#![cfg(unix)]

use std::path::{Path, PathBuf};
use std::time::Duration;

use haetty_daemon::Config;
use haetty_proto::paths::Endpoint;
use haetty_proto::wire::{
    ClientMsg, CreateSpec, Grid, MessageState, ProgramKind, ProgramState, Secret, SenderCheck, WireMessage,
};
use haetty_proto::{Client, Role};

const LONG: Duration = Duration::from_secs(30);
const DO: &str = "HAETTY_SENDER_TEST";
const SPEAKER: &str = "the_program_of_a_tab_speaks_to_the_daemon";

fn quoted(p: &Path) -> String {
    format!("'{}'", p.display())
}

struct Script(PathBuf);

impl Script {
    fn runs(&self, text: &str) {
        let part = self.0.with_extension("part");
        std::fs::write(&part, text).unwrap();
        std::fs::rename(&part, &self.0).unwrap();
    }
}

struct Bench {
    dir: PathBuf,
    ep: Endpoint,
    gui: Client,
}

fn bench(name: &str) -> Bench {
    let dir = haetty_testkit::run_dir(&format!("sender-{name}"));
    let ep = Endpoint(haetty_testkit::platform::endpoint_path(&dir));
    let _ = haetty_daemon::spawn(Config {
        endpoint: ep.clone(),
        state_dir: dir.join("state"),
        run_dir: dir.join("rt"),
        idle_exit: Some(Duration::from_secs(60)),
        health_every: haetty_daemon::HEALTH_EVERY,
    });
    let gui = haetty_testkit::wait_for("the daemon", LONG, || Client::connect(&ep, Role::Control, "gui").ok());
    Bench { dir, ep, gui }
}

impl Bench {
    fn tab(&self, script: &str) -> String {
        self.gui
            .create(CreateSpec {
                program: "/bin/sh".into(),
                args: vec!["-c".into(), script.into()],
                cwd: None,
                env: vec![],
                size: Grid { cols: 60, rows: 10, cell_width: 9, cell_height: 18 },
                scrollback_limit: 1000,
                default_fg: [200, 200, 200],
                default_bg: [20, 20, 20],
                palette: vec![],
                cursor_color: None,
                claude_integration: false,
                shell_integration: false,
                ide_integration: false,
                program_status: true,
                engine: String::new(),
            })
            .unwrap()
    }

    fn waiting_tab(&self, name: &str) -> (String, Script) {
        let script = Script(self.dir.join(name));
        let id = self.tab(&format!("until [ -f {0} ]; do sleep 0.05; done; . {0}", quoted(&script.0)));
        (id, script)
    }

    fn out(&self, n: u32) -> PathBuf {
        self.dir.join(format!("out{n}"))
    }

    fn speaker(&self, n: u32, what: &str) -> String {
        self.speaker_as(&std::env::current_exe().unwrap(), n, what)
    }

    fn speaker_as(&self, exe: &Path, n: u32, what: &str) -> String {
        format!(
            "{DO}={what} HAETTY_SENDER_SOCKET={} HAETTY_SENDER_OUT={} {} --exact {SPEAKER} --nocapture >/dev/null 2>&1",
            quoted(&self.ep.0),
            quoted(&self.out(n)),
            quoted(exe),
        )
    }

    fn said(&self, n: u32) -> String {
        haetty_testkit::wait_for("the program of the tab", LONG, || std::fs::read_to_string(self.out(n)).ok())
    }

    fn all(&self) -> Vec<WireMessage> {
        self.gui.messages(None).unwrap()
    }

    fn agy(&self, sid: &str) {
        let rep = Client::connect(&self.ep, Role::Report, "hook").unwrap();
        rep.send(&ClientMsg::Hook {
            session: Some(sid.into()),
            event: "agy:SessionStart".into(),
            json: Secret("{}".into()),
            ts_ms: 1,
            snapshot: None,
        })
        .unwrap();
        haetty_testkit::wait_until("the mark", LONG, || {
            self.gui.list_sessions().unwrap().iter().any(|s| {
                s.id == sid
                    && s.program_mark.is_some_and(|m| (m.program, m.state) == (ProgramKind::Agy, ProgramState::Waiting))
            })
        });
    }

    fn done(self) {
        for s in self.gui.list_sessions().unwrap() {
            self.gui.close(&s.id).unwrap();
        }
        assert!(self.gui.sync(Duration::from_secs(5)));
        haetty_testkit::remove_dir_all(&self.dir);
    }
}

const LEAVE: &str = "import os, sys, time
if os.fork():
    os._exit(0)
os.setsid()
up = os.getpid()
if os.fork():
    os._exit(0)
while os.getppid() == up:
    time.sleep(0.01)
os.execv('/bin/sh', ['sh', sys.argv[1]])
";

#[test]
fn the_program_of_a_tab_speaks_to_the_daemon() {
    let Ok(what) = std::env::var(DO) else { return };
    let ep = Endpoint(std::env::var_os("HAETTY_SENDER_SOCKET").unwrap().into());
    let out = PathBuf::from(std::env::var_os("HAETTY_SENDER_OUT").unwrap());
    let c = Client::connect(&ep, Role::Control, "speaker").unwrap();
    let w: Vec<&str> = what.split('/').collect();
    let result = match w[..] {
        ["send", from, to] => c.send_message(Some(from).filter(|f| !f.is_empty()), "t9", Some(to), false, "words"),
        ["far", from] => c.send_remote(Some(from), "t9", "t1", "pauli", false, "words"),
        ["take", sid, id] => c.take_message(sid, id.parse().unwrap()),
        _ => panic!("{what}"),
    };
    let part = out.with_extension("part");
    std::fs::write(&part, format!("{:?}", result.unwrap())).unwrap();
    std::fs::rename(&part, &out).unwrap();
}

#[test]
fn a_command_speaks_for_its_own_tab_only() {
    let b = bench("names");
    let to = b.tab("sleep 60");
    b.agy(&to);
    let go = b.dir.join("go");
    let (from, script) = b.waiting_tab("from");
    script.runs(&format!(
        "{}\n{}\n{}\n{}\n( ( until [ -f {} ]; do sleep 0.05; done; {} ) & )\nsleep 60\n",
        b.speaker(1, &format!("send/{from}/{to}")),
        b.speaker(2, &format!("send/{to}/{to}")),
        b.speaker(3, &format!("send//{to}")),
        b.speaker(4, &format!("far/{to}")),
        quoted(&go),
        b.speaker(5, &format!("send/{to}/{to}")),
    ));

    assert!(b.said(1).starts_with("Ok("), "{}", b.said(1));
    for n in [2, 4] {
        let said = b.said(n);
        assert!(said.contains(&format!("runs in session {from}, not in session {to}")), "{n}: {said}");
    }
    assert!(b.said(3).starts_with("Ok("), "{}", b.said(3));
    std::fs::write(&go, "").unwrap();
    assert!(b.said(5).starts_with("Ok("), "left the tab, so it belongs to none: {}", b.said(5));
    let outside = b.gui.send_message(Some(&from), "t9", Some(&to), false, "words").unwrap().unwrap();

    let all: Vec<_> = b.all().into_iter().map(|m| (m.from, m.sender_check)).collect();
    let not = Some(SenderCheck::NotVerified);
    assert_eq!(
        all,
        [
            (Some(from.clone()), Some(SenderCheck::Verified)),
            (None, not),
            (Some(to.clone()), not),
            (Some(from.clone()), not)
        ]
    );
    assert!(b.all().iter().any(|m| m.id == outside));
    b.done();
}

#[test]
fn a_program_in_a_tab_cannot_take_a_message_for_the_person() {
    let b = bench("take");
    let (to, script) = b.waiting_tab("to");
    b.agy(&to);
    let id = b.gui.send_message(None, "", Some(&to), false, "for the person").unwrap().unwrap();
    let take = b.speaker(1, &format!("take/{to}/{id}"));
    script.runs(&format!("{take}\nsleep 60\n"));
    let said = b.said(1);
    assert!(said.contains(&format!("comes from session {to}")) && said.contains("haetty window"), "{said}");
    assert_eq!(b.all()[0].state, MessageState::Queued);
    let e = b.gui.take_message(&to, id).unwrap().unwrap_err();
    assert!(
        e == format!("agy does not run in session {to} any more; nothing was pasted")
            || e == format!("no program that takes messages runs in session {to} now"),
        "haetty itself outside the tabs gets as far as the tab's own state: {e}"
    );
    b.done();
}

#[test]
fn another_program_that_left_its_tab_cannot_take_a_message_and_sends_as_not_verified() {
    let b = bench("left");
    let to = b.tab("sleep 60");
    b.agy(&to);
    let id = b.gui.send_message(None, "", Some(&to), false, "for the person").unwrap().unwrap();
    let (_, script) = b.waiting_tab("from");
    let (other, leave, left) = (b.dir.join("other"), b.dir.join("leave.py"), b.dir.join("left"));
    std::fs::write(&leave, LEAVE).unwrap();
    let take = b.speaker_as(&other, 1, &format!("take/{to}/{id}"));
    let send = b.speaker_as(&other, 2, &format!("send/{to}/{to}"));
    std::fs::write(&left, format!("{take}\n{send}\n")).unwrap();
    script.runs(&format!(
        "cp {} {}\npython3 -I {} {}\nsleep 60\n",
        quoted(&std::env::current_exe().unwrap()),
        quoted(&other),
        quoted(&leave),
        quoted(&left),
    ));
    let said = b.said(1);
    assert!(said.contains("does not come from haetty itself"), "{said}");
    assert!(b.said(2).starts_with("Ok("), "{}", b.said(2));
    let all: Vec<_> = b.all().into_iter().map(|m| (m.from, m.sender_check, m.state)).collect();
    let not = Some(SenderCheck::NotVerified);
    assert_eq!(all, [(None, not, MessageState::Queued), (Some(to), not, MessageState::Queued)]);
    b.done();
}
