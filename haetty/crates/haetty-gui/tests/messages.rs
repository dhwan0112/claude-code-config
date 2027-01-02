mod common;

use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use haetty_daemon::Config;
use haetty_proto::paths::Endpoint;
use haetty_proto::wire::{ClaudeInfo, CreateSpec, Grid, MessageState, Origin};
use haetty_proto::{Client, RemoteSession, Role};

const UNCHECKED: &str = if cfg!(windows) { "another session" } else { "sender not verified" };
const UNCHECKED_SELF: &str = if cfg!(windows) {
    "from this tab itself, sent by a command run in it]"
} else {
    "from a command that names this tab as its own, sender not verified]"
};

fn hook(ep: &Endpoint, session: &str, event: &str, json: &str) {
    let mut c = Command::new(common::bin())
        .args(["hook", event])
        .env("HAETTY_SOCKET", &ep.0)
        .env("HAETTY_SESSION_ID", session)
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    c.stdin.take().unwrap().write_all(json.as_bytes()).unwrap();
    assert!(c.wait().unwrap().success());
}

fn read(p: &Path) -> String {
    std::fs::read_to_string(p).unwrap_or_default()
}

fn settled(p: &Path) -> String {
    std::thread::sleep(Duration::from_millis(300));
    read(p)
}

fn until(what: &str, ok: impl FnMut() -> bool) {
    haetty_testkit::wait_until(what, Duration::from_secs(30), ok);
}

fn claude_until(s: &RemoteSession, ok: impl Fn(&ClaudeInfo) -> bool) -> ClaudeInfo {
    haetty_testkit::wait_for("Claude Code's state to arrive", Duration::from_secs(30), || {
        s.handle.claude().filter(|i| ok(i)).map(|i| (*i).clone())
    })
}

struct Fake {
    id: String,
    got: PathBuf,
    s: RemoteSession,
}

fn fake(client: &Client, dir: &Path, name: &str) -> Fake {
    let bin = dir.join(name);
    std::fs::create_dir_all(&bin).unwrap();
    let got = dir.join(format!("{name}.bin"));
    #[cfg(unix)]
    let exe = {
        let py = "import os, sys, tty\n\
              tty.setraw(0)\n\
              out = os.open(sys.argv[1], os.O_WRONLY | os.O_CREAT | os.O_APPEND, 0o600)\n\
              open(sys.argv[1] + '.up', 'w').write('ready')\n\
              while True:\n\
              \x20   b = os.read(0, 4096)\n\
              \x20   if not b:\n\
              \x20       break\n\
              \x20   os.write(out, b)\n";
        let script = dir.join("fake.py");
        std::fs::write(&script, py).unwrap();
        let exe = bin.join("claude");
        haetty_testkit::executable_script(
            &exe,
            format!("#!/bin/sh\nexec python3 -I '{}' '{}'\n", script.display(), got.display()),
        );
        exe
    };
    #[cfg(windows)]
    let exe = {
        let exe = bin.join("claude.exe");
        let g = got.display().to_string().replace('\'', "''");
        haetty_testkit::fake::named(
            &exe,
            &format!(
                "[IO.File]::WriteAllText('{g}.up', 'ready')\n\
                 while ($true) {{ $k = [Console]::ReadKey($true); [IO.File]::AppendAllText('{g}', [string]$k.KeyChar) }}\n"
            ),
        );
        exe
    };
    let id = client
        .create(CreateSpec {
            program: exe.to_string_lossy().into_owned(),
            args: vec![],
            cwd: None,
            env: vec![],
            size: Grid { cols: 60, rows: 10, cell_width: 9, cell_height: 18 },
            scrollback_limit: 10_000,
            default_fg: [200, 200, 200],
            default_bg: [20, 20, 20],
            palette: vec![],
            cursor_color: None,
            claude_integration: true,
            shell_integration: false,
            ide_integration: false,
            program_status: false,
            engine: String::new(),
        })
        .unwrap();
    let s = client.attach(&id, None).unwrap();
    let up = dir.join(format!("{name}.bin.up"));
    until("the fake claude did not start", || up.exists());
    std::thread::sleep(Duration::from_millis(300));
    Fake { id, got, s }
}

fn turn_ends(ep: &Endpoint, f: &Fake, n: u32) {
    hook(ep, &f.id, "Stop", &format!(r#"{{"session_id":"c-{}","last_assistant_message":"ok"}}"#, f.id));
    claude_until(&f.s, |i| i.turns == n && !i.busy);
}

fn state(c: &Client, id: u64) -> MessageState {
    c.messages(None).unwrap().into_iter().find(|m| m.id == id).map(|m| m.state).unwrap()
}

#[test]
fn messages_arrive_whole_after_the_turn_and_never_during_a_question() {
    let dir = haetty_testkit::run_dir("messages");
    let ep = common::endpoint(&dir, "messages");
    let _d = haetty_daemon::spawn(Config {
        endpoint: ep.clone(),
        state_dir: dir.join("state"),
        run_dir: dir.join("rt"),
        idle_exit: None,
        health_every: haetty_daemon::HEALTH_EVERY,
    });
    let end = Instant::now() + Duration::from_secs(30);
    let client = loop {
        match Client::connect(&ep, Role::Control, "messages-test") {
            Ok(c) => break c,
            Err(_) if Instant::now() < end => std::thread::sleep(Duration::from_millis(20)),
            Err(e) => panic!("daemon: {e}"),
        }
    };
    let a = fake(&client, &dir, "a");
    let b = fake(&client, &dir, "b");

    hook(&ep, &b.id, "SessionStart", &format!(r#"{{"session_id":"c-{}"}}"#, b.id));
    let m1 =
        client.send_message(Some(&a.id), "t1", Some(&b.id), false, "first\u{1b}[2~ line\nsecond").unwrap().unwrap();
    assert_eq!(state(&client, m1), MessageState::Queued);
    assert_eq!(settled(&b.got), "");
    let i = claude_until(&b.s, |i| i.messages.queued == 1);
    assert_eq!(i.messages.last_from, "t1", "the receiver sees who sent it");

    hook(&ep, &b.id, "UserPromptSubmit", &format!(r#"{{"session_id":"c-{}"}}"#, b.id));
    hook(&ep, &b.id, "PermissionRequest", &format!(r#"{{"session_id":"c-{}","tool_name":"Bash"}}"#, b.id));
    claude_until(&b.s, |i| i.asking);
    assert_eq!(settled(&b.got), "", "0 bytes during a permission question");
    b.s.handle.write(Origin::Human, b"1".to_vec());
    until("the person's answer did not arrive", || read(&b.got) == "1");
    hook(&ep, &b.id, "PostToolUse", &format!(r#"{{"session_id":"c-{}","tool_name":"Bash"}}"#, b.id));
    assert_eq!(settled(&b.got), "1", "the answer ends no turn: still held");
    turn_ends(&ep, &b, 1);
    let want = format!(
        "1\u{1b}[200~[haetty: message {m1} from t1, {UNCHECKED}, not typed by the person; answer with: \
         haetty send {} \"...\"]\nfirst[2~ line\nsecond\n[haetty: end of message {m1}]\u{1b}[201~\r",
        a.id
    );
    let plain = |s: String| s.replace("\u{1b}[200~", "").replace("\u{1b}[201~", "").replace('\n', "\r");
    until("the message to arrive whole", || plain(read(&b.got)) == plain(want.clone()));
    assert_eq!(state(&client, m1), MessageState::Delivered);

    let m2 = client.send_message(None, "", Some(&b.id), false, "two").unwrap().unwrap();
    let m3 = client.send_message(None, "", Some(&b.id), false, "three").unwrap().unwrap();
    let after_m1 = settled(&b.got);
    assert!(!after_m1.contains("two"), "the previous message has not started a turn yet");
    hook(&ep, &b.id, "UserPromptSubmit", &format!(r#"{{"session_id":"c-{}"}}"#, b.id));
    turn_ends(&ep, &b, 2);
    until("the second message did not arrive", || read(&b.got).contains("]\rtwo"));
    assert_eq!(state(&client, m2), MessageState::Delivered);

    assert_eq!(client.cancel_message(m3).unwrap(), Ok(m3));
    assert!(client.cancel_message(m3).unwrap().is_err(), "twice");
    hook(&ep, &b.id, "UserPromptSubmit", &format!(r#"{{"session_id":"c-{}"}}"#, b.id));
    turn_ends(&ep, &b, 3);
    assert!(!settled(&b.got).contains("three"), "a cancelled message never arrives");

    b.s.handle.write(Origin::Human, b"x".to_vec());
    let m4 = client.send_message(None, "", Some(&b.id), false, "four").unwrap().unwrap();
    assert!(!settled(&b.got).contains("four"), "not mixed into the person's line");
    hook(&ep, &b.id, "UserPromptSubmit", &format!(r#"{{"session_id":"c-{}"}}"#, b.id));
    turn_ends(&ep, &b, 4);
    until("the fourth message did not arrive", || read(&b.got).contains("]\rfour"));
    assert_eq!(state(&client, m4), MessageState::Delivered);

    hook(&ep, &b.id, "UserPromptSubmit", &format!(r#"{{"session_id":"c-{}"}}"#, b.id));
    let m5 = client.send_message(None, "", Some(&b.id), false, "five").unwrap().unwrap();
    client.set_receive(&b.id, false).unwrap();
    claude_until(&b.s, |i| !i.messages.receive && i.messages.queued == 0);
    assert_eq!(state(&client, m5), MessageState::Cancelled);
    assert!(client.send_message(None, "", Some(&b.id), false, "six").unwrap().is_err(), "refused");
    turn_ends(&ep, &b, 5);
    assert!(!settled(&b.got).contains("five"));
    client.set_receive(&b.id, true).unwrap();
    claude_until(&b.s, |i| i.messages.receive);

    let obs = Client::connect(&ep, Role::Observe, "messages-observer").unwrap();
    let r = obs.send_message(None, "", Some(&b.id), false, "seven");
    assert!(r.is_err(), "Observe: {r:?}");
    let r = obs.cancel_message(1);
    assert!(r.is_err(), "Observe: {r:?}");
    obs.disconnect();

    hook(&ep, &a.id, "SessionStart", &format!(r#"{{"session_id":"c-{}"}}"#, a.id));
    hook(&ep, &a.id, "UserPromptSubmit", &format!(r#"{{"session_id":"c-{}"}}"#, a.id));
    claude_until(&a.s, |i| i.busy);
    let asker = Client::connect(&ep, Role::Control, "asker").unwrap();
    let q = asker.send_message(Some(&a.id), "t1", Some(&b.id), true, "Which branch?").unwrap().unwrap();
    let asked = format!("[haetty: question {q} from t1, {UNCHECKED}, not typed by the person, waiting for your answer");
    until("the question did not reach b whole", || read(&b.got).contains(&asked));
    let ans = client.send_message(Some(&b.id), "", Some(&a.id), false, "main").unwrap().unwrap();
    let m = client.messages(Some(&a.id)).unwrap();
    let qm = m.iter().find(|m| m.id == q).unwrap();
    assert_eq!((qm.state, qm.answer.as_ref().map(|t| t.0.as_str())), (MessageState::Answered, Some("main")));
    assert_eq!(state(&client, ans), MessageState::Answered);
    turn_ends(&ep, &a, 1);
    assert_eq!(settled(&a.got), "", "an answer is not pasted into the asker");

    let q2 = asker.send_message(Some(&a.id), "", None, true, "for the person").unwrap().unwrap();
    assert_eq!(state(&client, q2), MessageState::Queued);
    drop(asker);
    until("the ask was not withdrawn", || state(&client, q2) == MessageState::Cancelled);
    let l = client.messages(Some(&a.id)).unwrap();
    assert!(l.iter().all(|m| m.state != MessageState::Queued));

    for (name, src) in [
        ("haetty-cc/src/msg.rs", include_str!("../../haetty-cc/src/msg.rs")),
        ("haetty-daemon/src/messages.rs", include_str!("../../haetty-daemon/src/messages.rs")),
        ("haetty-gui/src/msgcli.rs", include_str!("../src/msgcli.rs")),
        ("haetty-gui/src/relay.rs", include_str!("../src/relay.rs")),
        ("haetty-gui/src/hostrun.rs", include_str!("../src/hostrun.rs")),
        ("haetty-gui/src/coord.rs", include_str!("../src/coord.rs")),
        ("haetty-gui/src/wait.rs", include_str!("../src/wait.rs")),
        ("haetty-gui/src/remote.rs", include_str!("../src/remote.rs")),
        ("haetty-gui/src/remote_install.rs", include_str!("../src/remote_install.rs")),
    ] {
        assert!(!src.contains("Origin::Human"), "{name} must not send Human input");
    }
    haetty_testkit::remove_dir_all(&dir);
}

#[test]
fn a_remote_message_waits_through_a_question_and_arrives_whole_with_haettys_header() {
    let dir = haetty_testkit::run_dir("messages-remote");
    let ep = common::endpoint(&dir, "messages-remote");
    let policy: haetty_daemon::Policy = Box::new(|h| haetty_daemon::HostPolicy {
        mode: if h == "kramers" { haetty_cc::msg::Mode::Receive } else { haetty_cc::msg::Mode::Off },
        bypass: false,
    });
    let _d = haetty_daemon::spawn_full(
        Config {
            endpoint: ep.clone(),
            state_dir: dir.join("state"),
            run_dir: dir.join("rt"),
            idle_exit: None,
            health_every: haetty_daemon::HEALTH_EVERY,
        },
        None,
        Some(policy),
    );
    let end = Instant::now() + Duration::from_secs(30);
    let client = loop {
        match Client::connect(&ep, Role::Control, "messages-remote-test") {
            Ok(c) => break c,
            Err(_) if Instant::now() < end => std::thread::sleep(Duration::from_millis(20)),
            Err(e) => panic!("daemon: {e}"),
        }
    };
    let b = fake(&client, &dir, "b");
    let relay = Client::connect(&ep, Role::Control, "relay").unwrap();
    relay.relay("kramers", true).unwrap();
    assert!(relay.sync(Duration::from_secs(5)));

    hook(&ep, &b.id, "SessionStart", &format!(r#"{{"session_id":"c-{}"}}"#, b.id));
    hook(&ep, &b.id, "UserPromptSubmit", &format!(r#"{{"session_id":"c-{}","permission_mode":"default"}}"#, b.id));
    hook(&ep, &b.id, "PermissionRequest", &format!(r#"{{"session_id":"c-{}","tool_name":"Bash"}}"#, b.id));
    claude_until(&b.s, |i| i.asking);
    let body = format!("go\u{1b}[2~ on\n{}", "y".repeat(2100));
    let m = relay.relay_in("kramers", "t3", &b.id, false, 1, &body).unwrap().unwrap();
    assert_eq!(state(&client, m), MessageState::Queued, "held while it asks, not refused");
    assert_eq!(settled(&b.got), "", "0 bytes while the permission question is open");
    b.s.handle.write(Origin::Human, b"1".to_vec());
    until("the person's answer did not arrive", || read(&b.got) == "1");
    assert_eq!(settled(&b.got), "1", "no message is ever the answer");
    hook(&ep, &b.id, "PostToolUse", &format!(r#"{{"session_id":"c-{}","tool_name":"Bash"}}"#, b.id));
    assert_eq!(settled(&b.got), "1");
    turn_ends(&ep, &b, 1);
    let want = format!(
        "1[haetty: message from kramers:t3, 2.1 KiB, reply with haetty send kramers:t3]\ngo[2~ on\n{}\r",
        "y".repeat(2100)
    );
    let plain = |s: String| s.replace("\u{1b}[200~", "").replace("\u{1b}[201~", "").replace('\n', "\r");
    until("the remote message to arrive whole", || plain(read(&b.got)) == plain(want.clone()));
    assert_eq!(state(&client, m), MessageState::Delivered);
    let log = client.session_log(&b.id).unwrap();
    let line = log.iter().find(|e| e.kind == "message_delivered").unwrap();
    let field = |k: &str| line.fields.iter().find(|(a, _)| a == k).map(|(_, v)| v.as_str());
    assert_eq!((field("from"), field("size"), field("depth")), (Some("kramers:t3"), Some("2.1 KiB"), Some("1")));
    assert!(!line.fields.iter().any(|(_, v)| v.contains("yyyy")), "the log never holds the content");
    haetty_testkit::remove_dir_all(&dir);
}

#[test]
fn the_command_line_sends_and_asks_across_machines_and_says_why_it_failed() {
    let dir = haetty_testkit::run_dir("messages-cli");
    let ep = common::endpoint(&dir, "messages-cli");
    let policy: haetty_daemon::Policy = Box::new(|h| haetty_daemon::HostPolicy {
        mode: if h == "pauli" { haetty_cc::msg::Mode::Both } else { haetty_cc::msg::Mode::Off },
        bypass: false,
    });
    let _d = haetty_daemon::spawn_full(
        Config {
            endpoint: ep.clone(),
            state_dir: dir.join("state"),
            run_dir: dir.join("rt"),
            idle_exit: None,
            health_every: haetty_daemon::HEALTH_EVERY,
        },
        None,
        Some(policy),
    );
    let end = Instant::now() + Duration::from_secs(30);
    let client = loop {
        match Client::connect(&ep, Role::Control, "messages-cli-test") {
            Ok(c) => break c,
            Err(_) if Instant::now() < end => std::thread::sleep(Duration::from_millis(20)),
            Err(e) => panic!("daemon: {e}"),
        }
    };
    let a = fake(&client, &dir, "a");
    let send = |args: &[&str]| {
        let mut c = Command::new(common::bin());
        c.arg("send").args(args);
        in_tab(&mut c, &ep, &dir, Some(&a.id));
        ran(&mut c)
    };
    let (code, _, err) = send(&["pauli:t3", "hi"]);
    assert_eq!((code, err.as_str()), (Some(1), "haetty send: pauli: not connected (no window holds its link)"));
    let (code, _, err) = send(&["dirac:t3", "hi"]);
    assert_eq!(code, Some(1));
    assert!(err.contains("off here") && err.contains("ssh-host.dirac.messages"), "{err}");

    let relay = Client::connect(&ep, Role::Control, "relay").unwrap();
    let (tx, rx) = std::sync::mpsc::channel();
    let tx = std::sync::Mutex::new(tx);
    relay.on_outgoing(move |m| {
        let _ = tx.lock().unwrap().send(m);
    });
    relay.relay("pauli", true).unwrap();
    assert!(relay.sync(Duration::from_secs(5)));
    let answer = |ok: Result<u64, String>| {
        let m = rx.recv_timeout(Duration::from_secs(30)).unwrap();
        assert_eq!(m.remote.as_ref().map(|r| (r.host.as_str(), r.tab.as_str())), Some(("pauli", "t3")));
        relay.relay_result(m.id, ok).unwrap();
        m
    };
    let mut c = Command::new(common::bin());
    c.args(["send", "pauli:t3", "hello over there"]);
    in_tab(&mut c, &ep, &dir, Some(&a.id));
    let h = std::thread::spawn(move || ran(&mut c));
    let m = answer(Ok(5));
    assert_eq!((m.text.0.as_str(), m.depth, m.from.as_deref()), ("hello over there", 1, Some(a.id.as_str())));
    let (code, out, _) = h.join().unwrap();
    assert_eq!(code, Some(0));
    assert!(
        out.contains("accepted by pauli for t3") && out.contains("may still be refused or withdrawn there"),
        "success here is not delivery there: {out}"
    );

    let mut c = Command::new(common::bin());
    c.args(["send", "pauli:t3", "never mind"]);
    in_tab(&mut c, &ep, &dir, Some(&a.id));
    let h = std::thread::spawn(move || ran(&mut c));
    let waiting = rx.recv_timeout(Duration::from_secs(30)).unwrap();
    let mut cancel = Command::new(common::bin());
    cancel.args(["send", "--cancel", &waiting.id.to_string()]);
    in_tab(&mut cancel, &ep, &dir, Some(&a.id));
    let (code, out, _) = ran(&mut cancel);
    assert_eq!(code, Some(0));
    assert!(out.contains("withdrawn here; if the window had begun to hand it over, it arrives anyway"), "{out}");
    let (code, _, err) = h.join().unwrap();
    assert_eq!((code, err.as_str()), (Some(1), "haetty send: withdrawn"));

    let mut c = Command::new(common::bin());
    c.args(["send", "pauli:t3", "again"]);
    in_tab(&mut c, &ep, &dir, Some(&a.id));
    let h = std::thread::spawn(move || ran(&mut c));
    answer(Err("pauli: refused: messages from kramers are off here".into()));
    let (code, _, err) = h.join().unwrap();
    assert_eq!((code, err.as_str()), (Some(1), "haetty send: pauli: refused: messages from kramers are off here"));

    let mut c = Command::new(common::bin());
    c.args(["ask", "--timeout", "2", "Which branch?"]);
    in_tab(&mut c, &ep, &dir, Some(&a.id));
    c.env("HAETTY_COORDINATOR", "dirac:s9");
    let (code, out, err) = ran(&mut c);
    assert_eq!(code, Some(124), "{out} {err}");
    assert!(err.contains("are off here") && err.contains("asking the person here instead"), "{err}");
    assert!(
        err.contains("no answer within 2 s"),
        "it asked the person, as before the messages between machines: {err}"
    );
    let mut c = Command::new(common::bin());
    c.args(["ask", "--to", "dirac:t3", "--timeout", "2", "Which branch?"]);
    in_tab(&mut c, &ep, &dir, Some(&a.id));
    let (code, _, err) = ran(&mut c);
    assert_eq!(code, Some(1), "a named machine is not routed around: {err}");

    let mut c = Command::new(common::bin());
    c.args(["ask", "--to", "pauli:t3", "--timeout", "30", "Which branch?"]);
    in_tab(&mut c, &ep, &dir, Some(&a.id));
    let h = std::thread::spawn(move || ran(&mut c));
    answer(Ok(6));
    std::thread::sleep(Duration::from_millis(500));
    relay.disconnect();
    let (code, _, err) = h.join().unwrap();
    assert_eq!((code, err.as_str()), (Some(124), "haetty ask: the link to pauli dropped"));
    haetty_testkit::remove_dir_all(&dir);
}

#[test]
fn the_command_line_says_at_once_that_no_claude_code_is_there_and_why_a_message_waits() {
    let dir = haetty_testkit::run_dir("messages-refused");
    let ep = common::endpoint(&dir, "messages-refused");
    let _d = haetty_daemon::spawn(Config {
        endpoint: ep.clone(),
        state_dir: dir.join("state"),
        run_dir: dir.join("rt"),
        idle_exit: None,
        health_every: haetty_daemon::HEALTH_EVERY,
    });
    let client = haetty_testkit::wait_for("the daemon", Duration::from_secs(30), || {
        Client::connect(&ep, Role::Control, "messages-refused-test").ok()
    });
    let a = fake(&client, &dir, "a");
    let (program, args) = haetty_testkit::platform::shell(haetty_testkit::platform::os("sleep 60", "Start-Sleep 60"));
    let shell = client
        .create(CreateSpec {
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
            program_status: false,
            engine: String::new(),
        })
        .unwrap();
    let run = |args: &[&str], coordinator: Option<&str>| {
        let mut c = Command::new(common::bin());
        c.args(args);
        in_tab(&mut c, &ep, &dir, Some(&a.id));
        if let Some(s) = coordinator {
            c.env("HAETTY_COORDINATOR", s);
        }
        ran(&mut c)
    };
    let none = format!("no Claude Code runs in session {shell} now");
    let (code, _, err) = run(&["send", &shell, "hi"], None);
    assert_eq!((code, err), (Some(1), format!("haetty send: {none}")));
    let (code, _, err) = run(&["ask", "--to", &shell, "--timeout", "30", "Which?"], None);
    assert_eq!((code, err), (Some(1), format!("haetty ask: {none}")), "a named tab is not routed around");
    let (code, _, err) = run(&["ask", "--timeout", "2", "Which?"], Some(&shell));
    assert_eq!(code, Some(124), "{err}");
    assert!(err.contains(&format!("{none}; asking the person here instead")), "{err}");
    assert!(err.contains("no answer within 2 s"), "{err}");

    let (code, out, _) = run(&["send", &a.id, "later"], None);
    assert_eq!(code, Some(0), "{out}");
    let listed = |want: &str| {
        let (_, out, _) = run(&["send", "--list"], None);
        assert!(out.contains(": later\n") && out.contains(&format!("  not delivered yet: {want}")), "{want}: {out}");
        let (_, out, _) = run(&["send", "--list", "--json"], None);
        assert!(out.contains(r#""reason":""#) && out.contains(want), "{want}: {out}");
    };
    listed("no turn has ended there yet");
    let id = client.messages(None).unwrap().into_iter().find(|m| m.text.0 == "later").unwrap().id.to_string();
    let (code, out, _) = run(&["send", "--show", &id], None);
    assert_eq!(code, Some(0));
    assert!(out.contains(&format!("to: session {}", a.id)) && out.contains("state: queued"), "{out}");
    assert!(!out.contains("later"), "never the text: {out}");
    let (code, _, err) = run(&["send", "--show", "999"], None);
    assert_eq!((code, err.as_str()), (Some(1), "haetty send: no message 999"));
    hook(&ep, &a.id, "UserPromptSubmit", &format!(r#"{{"session_id":"c-{}"}}"#, a.id));
    claude_until(&a.s, |i| i.busy);
    listed("it is in a turn");
    hook(&ep, &a.id, "PermissionRequest", &format!(r#"{{"session_id":"c-{}","tool_name":"Bash"}}"#, a.id));
    claude_until(&a.s, |i| i.asking);
    listed("it asks a permission question, or asked one in this turn");
    turn_ends(&ep, &a, 1);
    until("the tab's message to itself", || read(&a.got).contains(UNCHECKED_SELF));
    hook(&ep, &a.id, "UserPromptSubmit", &format!(r#"{{"session_id":"c-{}"}}"#, a.id));
    claude_until(&a.s, |i| i.busy);
    let mut c = Command::new(common::bin());
    c.args(["send", &a.id, "no session named"]);
    in_tab(&mut c, &ep, &dir, None);
    assert_eq!(ran(&mut c).0, Some(0));
    turn_ends(&ep, &a, 2);
    until("the message of a command that names no session", || read(&a.got).contains("no session named"));
    let got = settled(&a.got);
    assert!(got.contains("from a command outside haetty's tabs, sender not verified]"), "{got}");
    assert!(!got.contains("the person"), "haetty vouches for nobody: {got}");
    haetty_testkit::remove_dir_all(&dir);
}

fn in_tab(c: &mut Command, ep: &Endpoint, dir: &Path, session: Option<&str>) {
    c.env("HAETTY_INSTANCE", "dev")
        .env("HAETTY_SOCKET", &ep.0)
        .env("HAETTY_STATE_DIR", dir.join("st 상태"))
        .env("HAETTY_CONFIG_DIR", dir.join("cfg"))
        .env_remove("HAETTY_SESSION_ID")
        .env_remove("HAETTY_COORDINATOR")
        .current_dir(dir)
        .stdin(Stdio::null());
    if let Some(s) = session {
        c.env("HAETTY_SESSION_ID", s);
    }
}

fn ran(c: &mut Command) -> (Option<i32>, String, String) {
    let o = c.output().unwrap();
    let text = |b: &[u8]| String::from_utf8_lossy(b).trim().to_string();
    (o.status.code(), text(&o.stdout), text(&o.stderr))
}

fn handoff(ep: &Endpoint, dir: &Path, session: Option<&str>, args: &[&str]) -> (Option<i32>, String, String) {
    let mut c = Command::new(common::bin());
    c.arg("handoff").args(args);
    in_tab(&mut c, ep, dir, session);
    ran(&mut c)
}

fn worker(dir: &Path, up: &Path) -> PathBuf {
    let bin = dir.join("w 폴더");
    std::fs::create_dir_all(&bin).unwrap();
    #[cfg(unix)]
    {
        let exe = bin.join("claude");
        let script =
            format!("#!/bin/sh\nprintf '%s' \"${{HAETTY_COORDINATOR-}}\" > '{}'\nexec sleep 60\n", up.display());
        haetty_testkit::executable_script(&exe, script);
        exe
    }
    #[cfg(windows)]
    {
        let exe = bin.join("claude.exe");
        haetty_testkit::fake::named(
            &exe,
            &format!(
                "[IO.File]::WriteAllText('{}', $env:HAETTY_COORDINATOR)\n\
                 while ($true) {{ Start-Sleep 1 }}\n",
                up.display()
            ),
        );
        exe
    }
}

fn record(task: &str, key: &str) -> Option<String> {
    task.lines().find_map(|l| l.strip_prefix(key)?.strip_prefix('=')).map(|v| v.replace("\\\\", "\\"))
}

#[test]
fn a_hand_over_names_its_summary_and_records_the_new_session() {
    let dir = haetty_testkit::run_dir("handoff");
    let ep = common::endpoint(&dir, "handoff");
    let _d = haetty_daemon::spawn(Config {
        endpoint: ep.clone(),
        state_dir: dir.join("state"),
        run_dir: dir.join("rt"),
        idle_exit: None,
        health_every: haetty_daemon::HEALTH_EVERY,
    });
    let client = common::connect(&ep, "handoff-test");
    let state = dir.join("st 상태");
    let up = dir.join("worker.up");
    let program = worker(&dir, &up);
    std::fs::create_dir_all(dir.join("cfg")).unwrap();
    std::fs::write(dir.join("cfg").join("config"), format!("worker-command = \"{}\" --verbose\n", program.display()))
        .unwrap();
    let a = fake(&client, &dir, "a");
    let made = || {
        let tasks = std::fs::read_dir(state.join("tasks")).map_or(0, |d| d.count());
        (client.list_sessions().unwrap().len(), tasks)
    };

    let (code, out, err) = handoff(&ep, &dir, Some(&a.id), &["--to", "elsewhere"]);
    assert!(
        code == Some(2)
            && format!("{out}{err}").starts_with("usage: haetty handoff [--to new-tab|new-window|worktree]"),
        "{code:?} {out}{err}"
    );
    let (code, _, err) = handoff(&ep, &dir, None, &["--to", "new-window"]);
    assert_eq!((code, err.as_str()), (Some(1), "haetty handoff: run it in a haetty tab"));
    let (code, _, err) = handoff(&ep, &dir, Some("s-none"), &["--to", "new-window"]);
    assert_eq!(
        (code, err.as_str()),
        (Some(1), "haetty handoff: run it in a haetty tab"),
        "a session of another daemon"
    );
    let nobody = common::endpoint(&dir.join("nobody"), "handoff-nobody");
    let (code, _, err) = handoff(&nobody, &dir, Some(&a.id), &["--to", "new-window"]);
    assert_eq!((code, err.as_str()), (Some(1), "haetty handoff: no haetty daemon runs"));

    let (code, out, err) = handoff(&ep, &dir, Some(&a.id), &["--to", "new-window", "--model", "haiku"]);
    assert_eq!(code, Some(0), "{out}{err}");
    let shown = out
        .split_once("this session writes the hand-over summary to ")
        .and_then(|(_, r)| r.split_once(" when its turn ends, then starts the new session"))
        .map(|(p, _)| p.to_string())
        .unwrap_or_else(|| panic!("{out}"));
    let summary = PathBuf::from(&shown);
    assert_eq!(summary.parent(), Some(state.join("handoffs").as_path()));
    let name = summary.file_name().unwrap().to_string_lossy().into_owned();
    assert!(name.starts_with(&format!("{}-", a.id)) && name.ends_with(".md"), "{name}");
    let word = format!("\"{}\"", if cfg!(windows) { shown.replace('\\', "/") } else { shown.clone() });
    let line = format!("haetty handoff --summary {word} --to new-window --model haiku");
    let mine = client.messages(Some(&a.id)).unwrap();
    let request = mine.iter().find(|m| m.text.0.contains("haetty handoff --summary")).expect("the request");
    assert_eq!((request.from.as_deref(), request.to.as_deref()), (Some(a.id.as_str()), Some(a.id.as_str())));
    assert_eq!(request.text.0.lines().last(), Some(line.as_str()));
    assert!(request.text.0.contains(&format!("to the file {word} with four parts")), "{}", request.text.0);
    assert_eq!(request.state, MessageState::Queued, "no turn has ended yet");

    #[cfg(windows)]
    match haetty_testkit::fake::git_bash() {
        Some(bash) => {
            let exe = common::bin().display().to_string().replace('\\', "/");
            let script = dir.join("request.sh");
            std::fs::write(&script, format!("{}\n", line.replacen("haetty", &format!("\"{exe}\""), 1))).unwrap();
            let mut c = Command::new(bash);
            c.arg(&script);
            in_tab(&mut c, &ep, &dir, Some(&a.id));
            let (code, _, err) = ran(&mut c);
            let refused = format!("haetty handoff: {}: ", shown.replace('\\', "/"));
            assert!(
                code == Some(1) && err.starts_with(&refused),
                "Git Bash, before the summary is written: {code:?} {err}"
            );
        }
        None => println!("no Git Bash here: the request's command line was not read by a shell"),
    }

    let missing = summary.to_string_lossy().into_owned();
    let (code, _, err) = handoff(&ep, &dir, Some(&a.id), &["--summary", &missing, "--to", "new-window"]);
    assert!(code == Some(1) && err.starts_with(&format!("haetty handoff: {missing}: ")), "{code:?} {err}");
    std::fs::write(&summary, " \r\n\r\n").unwrap();
    let (code, _, err) = handoff(&ep, &dir, Some(&a.id), &["--summary", &missing, "--to", "new-window"]);
    assert_eq!((code, err), (Some(1), format!("haetty handoff: {missing} is empty")));
    assert_eq!(made(), (1, 0), "a refused hand-over makes no session and no task");

    hook(&ep, &a.id, "SessionStart", &format!(r#"{{"session_id":"c-{}"}}"#, a.id));
    hook(&ep, &a.id, "UserPromptSubmit", &format!(r#"{{"session_id":"c-{}"}}"#, a.id));
    turn_ends(&ep, &a, 1);
    until("the request did not reach its own tab", || read(&a.got).contains(" --to new-window --model haiku"));

    let text = "# 파서 옮기기 handover\r\n\r\n한 일: lexer.\r\n남은 일: the CRLF tests.\r\n";
    std::fs::write(&summary, text).unwrap();
    let given = word.trim_matches('"');
    let (code, out, err) =
        handoff(&ep, &dir, Some(&a.id), &["--summary", given, "--to", "new-tab", "--model", "haiku"]);
    assert_eq!(code, Some(0), "{out}{err}");
    let copy = state.join("handoffs").join("t1.md");
    let list = client.list_sessions().unwrap();
    let new = list.iter().find(|s| s.id != a.id).expect("the new session");
    assert_eq!(
        out,
        format!(
            "t1: session {} detached (open it from the sidebar's Workers or \"Attach detached sessions\"); summary {}; \
             its report: haetty wait worker t1",
            new.id,
            copy.display()
        )
    );
    assert_eq!(std::fs::read_to_string(&copy).unwrap(), text);
    let task = std::fs::read_to_string(state.join("tasks").join("t1.task")).unwrap();
    assert_eq!(record(&task, "session"), Some(new.id.clone()), "{task}");
    assert_eq!(record(&task, "parent"), Some(a.id.clone()), "{task}");
    assert_eq!(record(&task, "briefing"), Some(copy.to_string_lossy().into_owned()), "{task}");
    assert_eq!(record(&task, "title").as_deref(), Some("handoff: 파서 옮기기 handover"), "{task}");
    assert_eq!(record(&task, "model").as_deref(), Some("haiku"), "{task}");
    assert_eq!(record(&task, "worktree").as_deref(), Some(""), "{task}");
    assert_eq!(
        (new.program.as_str(), new.attached),
        (program.to_string_lossy().as_ref(), 0),
        "detached: a window attaches it"
    );
    let (flags, prompt) = new.args.split_at(new.args.len() - 1);
    assert_eq!(flags, ["--verbose", "--model", "haiku"]);
    let head = format!(
        "haetty handoff t1: you continue the work of session {}. Its hand-over summary (also in {}):\n\n{}\n\n",
        a.id,
        copy.display(),
        text.trim_end()
    );
    assert!(prompt[0].starts_with(&head), "{}", prompt[0]);
    until("the new session's program did not get its coordinating session", || read(&up) == a.id);
    assert_eq!(made(), (2, 1));

    common::close_sessions(&client);
    haetty_testkit::remove_dir_all(&dir);
}

#[test]
fn the_command_line_says_that_the_person_at_an_agent_tab_takes_the_message() {
    let dir = haetty_testkit::run_dir("messages-agent");
    let ep = common::endpoint(&dir, "messages-agent");
    let _d = haetty_daemon::spawn(Config {
        endpoint: ep.clone(),
        state_dir: dir.join("state"),
        run_dir: dir.join("rt"),
        idle_exit: None,
        health_every: haetty_daemon::HEALTH_EVERY,
    });
    let client = haetty_testkit::wait_for("the daemon", Duration::from_secs(30), || {
        Client::connect(&ep, Role::Control, "messages-agent-test").ok()
    });
    let a = fake(&client, &dir, "a");
    #[cfg(unix)]
    let exe = {
        let exe = dir.join("agy");
        haetty_testkit::executable_script(&exe, "#!/bin/sh\nsleep 60\n");
        exe
    };
    #[cfg(windows)]
    let exe = {
        let exe = dir.join("agy.exe");
        haetty_testkit::fake::named(&exe, "Start-Sleep -Seconds 60\n");
        exe
    };
    let agy = client
        .create(CreateSpec {
            program: exe.to_string_lossy().into_owned(),
            args: vec![],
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
            program_status: false,
            engine: String::new(),
        })
        .unwrap();
    let rep = Client::connect(&ep, Role::Report, "hook").unwrap();
    rep.send(&haetty_proto::ClientMsg::Hook {
        session: Some(agy.clone()),
        event: "agy:PreInvocation".into(),
        json: haetty_proto::wire::Secret("{}".into()),
        ts_ms: 1,
        snapshot: None,
    })
    .unwrap();
    until("agy's mark", || client.list_sessions().unwrap().iter().any(|s| s.id == agy && s.program_mark.is_some()));
    let run = |args: &[&str]| {
        let mut c = Command::new(common::bin());
        c.args(args);
        in_tab(&mut c, &ep, &dir, Some(&a.id));
        ran(&mut c)
    };
    let why = "agy runs there; the person at that tab takes it (palette: Take the waiting message)";
    let (code, out, err) = run(&["send", &agy, "look again"]);
    assert_eq!(code, Some(0), "{err}");
    assert!(out.contains(&format!("waits in {agy}: {why} (withdraw: ")), "{out}");
    let (_, out, _) = run(&["send", "--list"]);
    assert!(out.contains(&format!("  not delivered yet: {why}")), "{out}");
    let (code, _, err) = run(&["ask", "--to", &agy, "--timeout", "1", "Which?"]);
    assert_eq!(code, Some(124), "{err}");
    assert!(err.contains(&format!("haetty ask: {why}; waiting up to 1 s")), "{err}");
    for id in [a.id.clone(), agy] {
        client.close(&id).unwrap();
    }
    assert!(client.sync(Duration::from_secs(5)));
    haetty_testkit::remove_dir_all(&dir);
}
