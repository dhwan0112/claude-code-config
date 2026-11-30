//! Messages between sessions (stage PT, DESIGN.md §8.6), end to end: a real daemon, the real `haetty hook` reporter,
//! fake `claude` programs that record every byte they read. Checked on the bytes that reach the program: nothing while
//! a permission question waits or before a turn ended, one whole paste and one Enter after, nothing after a cancel or
//! "Stop messages", an Observe client cannot send, and an ask is answered without a paste. Unix only (PW).
#![cfg(unix)]

mod common;

use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use haetty_daemon::Config;
use haetty_proto::paths::Endpoint;
use haetty_proto::wire::{ClaudeInfo, CreateSpec, Grid, MessageState, Origin};
use haetty_proto::{Client, RemoteSession, Role};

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

fn until(what: &str, ok: impl Fn() -> bool) {
    let end = Instant::now() + Duration::from_secs(5);
    while !ok() {
        assert!(Instant::now() < end, "{what}");
        std::thread::sleep(Duration::from_millis(10));
    }
}

fn claude_until(s: &RemoteSession, ok: impl Fn(&ClaudeInfo) -> bool) -> ClaudeInfo {
    let end = Instant::now() + Duration::from_secs(5);
    loop {
        if let Some(i) = s.handle.claude().filter(|i| ok(i)) {
            return (*i).clone();
        }
        assert!(Instant::now() < end, "Claude Code state did not arrive: {:?}", s.handle.claude());
        std::thread::sleep(Duration::from_millis(10));
    }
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
    std::fs::write(&exe, format!("#!/bin/sh\nexec python3 -I '{}' '{}'\n", script.display(), got.display())).unwrap();
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(&exe, std::fs::Permissions::from_mode(0o755)).unwrap();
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
    let end = Instant::now() + Duration::from_secs(5);
    let client = loop {
        match Client::connect(&ep, Role::Control, "messages-test") {
            Ok(c) => break c,
            Err(_) if Instant::now() < end => std::thread::sleep(Duration::from_millis(20)),
            Err(e) => panic!("daemon: {e}"),
        }
    };
    let a = fake(&client, &dir, "a");
    let b = fake(&client, &dir, "b");

    // 1. Before any turn: queued, nothing reaches the program.
    hook(&ep, &b.id, "SessionStart", &format!(r#"{{"session_id":"c-{}"}}"#, b.id));
    let m1 =
        client.send_message(Some(&a.id), "t1", Some(&b.id), false, "first\u{1b}[2~ line\nsecond").unwrap().unwrap();
    assert_eq!(state(&client, m1), MessageState::Queued);
    assert_eq!(settled(&b.got), "");
    let i = claude_until(&b.s, |i| i.messages.queued == 1);
    assert_eq!(i.messages.last_from, "t1", "the receiver sees who sent it");

    // 2. A turn with a permission question: still nothing, also after the person's answer, until the turn ends.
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
        "1\u{1b}[200~[haetty: message {m1} from t1; answer with: haetty send {} \"...\"]\nfirst[2~ line\nsecond\u{1b}[201~\r",
        a.id
    );
    let plain = |s: String| s.replace("\u{1b}[200~", "").replace("\u{1b}[201~", "").replace('\n', "\r");
    let end = Instant::now() + Duration::from_secs(5);
    while plain(read(&b.got)) != plain(want.clone()) {
        assert!(Instant::now() < end, "the message did not arrive whole: {:?}", read(&b.got));
        std::thread::sleep(Duration::from_millis(10));
    }
    assert_eq!(state(&client, m1), MessageState::Delivered);

    // 3. One message per turn: the second waits for the turn the first one starts.
    let m2 = client.send_message(None, "", Some(&b.id), false, "two").unwrap().unwrap();
    let m3 = client.send_message(None, "", Some(&b.id), false, "three").unwrap().unwrap();
    let after_m1 = settled(&b.got);
    assert!(!after_m1.contains("two"), "the previous message has not started a turn yet");
    hook(&ep, &b.id, "UserPromptSubmit", &format!(r#"{{"session_id":"c-{}"}}"#, b.id));
    turn_ends(&ep, &b, 2);
    until("the second message did not arrive", || read(&b.got).contains("]\rtwo"));
    assert_eq!(state(&client, m2), MessageState::Delivered);

    // 4. Cancel: a waiting message never arrives.
    assert_eq!(client.cancel_message(m3).unwrap(), Ok(m3));
    assert!(client.cancel_message(m3).unwrap().is_err(), "twice");
    hook(&ep, &b.id, "UserPromptSubmit", &format!(r#"{{"session_id":"c-{}"}}"#, b.id));
    turn_ends(&ep, &b, 3);
    assert!(!settled(&b.got).contains("three"), "a cancelled message never arrives");

    // 5. The person typed at the idle prompt: a message waits for the next turn.
    b.s.handle.write(Origin::Human, b"x".to_vec());
    let m4 = client.send_message(None, "", Some(&b.id), false, "four").unwrap().unwrap();
    assert!(!settled(&b.got).contains("four"), "not mixed into the person's line");
    hook(&ep, &b.id, "UserPromptSubmit", &format!(r#"{{"session_id":"c-{}"}}"#, b.id));
    turn_ends(&ep, &b, 4);
    until("the fourth message did not arrive", || read(&b.got).contains("]\rfour"));
    assert_eq!(state(&client, m4), MessageState::Delivered);

    // 6. Stop messages: the queue emptied and further messages refused, in one step.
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

    // 7. An Observe client cannot send, cancel or stop.
    let obs = Client::connect(&ep, Role::Observe, "messages-observer").unwrap();
    let r = obs.send_message(None, "", Some(&b.id), false, "seven");
    assert!(r.is_err(), "Observe: {r:?}");
    let r = obs.cancel_message(1);
    assert!(r.is_err(), "Observe: {r:?}");
    obs.disconnect();

    // 8. An ask: the question to the other tab, the answer to the asking command, no paste into the asker.
    hook(&ep, &a.id, "SessionStart", &format!(r#"{{"session_id":"c-{}"}}"#, a.id));
    hook(&ep, &a.id, "UserPromptSubmit", &format!(r#"{{"session_id":"c-{}"}}"#, a.id));
    claude_until(&a.s, |i| i.busy);
    let asker = Client::connect(&ep, Role::Control, "asker").unwrap();
    let q = asker.send_message(Some(&a.id), "t1", Some(&b.id), true, "Which branch?").unwrap().unwrap();
    until("the question did not reach b", || read(&b.got).contains("question"));
    assert!(read(&b.got).contains(&format!("[haetty: question {q} from t1, waiting for your answer")));
    let ans = client.send_message(Some(&b.id), "", Some(&a.id), false, "main").unwrap().unwrap();
    let m = client.messages(Some(&a.id)).unwrap();
    let qm = m.iter().find(|m| m.id == q).unwrap();
    assert_eq!((qm.state, qm.answer.as_ref().map(|t| t.0.as_str())), (MessageState::Answered, Some("main")));
    assert_eq!(state(&client, ans), MessageState::Answered);
    turn_ends(&ep, &a, 1);
    assert_eq!(settled(&a.got), "", "an answer is not pasted into the asker");

    // 9. The asking command goes: its open question is withdrawn.
    let q2 = asker.send_message(Some(&a.id), "", None, true, "for the person").unwrap().unwrap();
    assert_eq!(state(&client, q2), MessageState::Queued);
    asker.disconnect();
    until("the ask was not withdrawn", || state(&client, q2) == MessageState::Cancelled);
    let l = client.messages(Some(&a.id)).unwrap();
    assert!(l.iter().all(|m| m.state != MessageState::Queued));

    // The message code sends no Human input.
    for (name, src) in [
        ("haetty-cc/src/msg.rs", include_str!("../../haetty-cc/src/msg.rs")),
        ("haetty-daemon/src/messages.rs", include_str!("../../haetty-daemon/src/messages.rs")),
    ] {
        assert!(!src.contains("Origin::Human"), "{name} must not send Human input");
    }
    haetty_testkit::remove_dir_all(&dir);
}
