use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use haetty_cc::msg::Mode;
use haetty_daemon::{Config, HostPolicy};
use haetty_proto::paths::Endpoint;
use haetty_proto::wire::{ClientMsg, CreateSpec, Grid, MessageState, Secret, WireMessage};
use haetty_proto::{Client, Role};
use haetty_testkit::platform::{os, shell};

type Table = Arc<Mutex<HashMap<String, HostPolicy>>>;

fn tmp(name: &str) -> PathBuf {
    haetty_testkit::run_dir(&format!("relay-{name}"))
}

fn start(dir: &Path, table: &Table) -> Endpoint {
    let ep = Endpoint(haetty_testkit::platform::endpoint_path(dir));
    let cfg = Config {
        endpoint: ep.clone(),
        state_dir: dir.join("state"),
        run_dir: dir.join("rt"),
        idle_exit: Some(Duration::from_secs(30)),
        health_every: haetty_daemon::HEALTH_EVERY,
    };
    let t = table.clone();
    let policy: haetty_daemon::Policy = Box::new(move |h| t.lock().unwrap().get(h).copied().unwrap_or_default());
    let _ = haetty_daemon::spawn_full(cfg, None, Some(policy));
    let end = Instant::now() + Duration::from_secs(30);
    while Client::connect(&ep, Role::Observe, "probe").is_err() {
        assert!(Instant::now() < end, "daemon did not come up");
        std::thread::sleep(Duration::from_millis(20));
    }
    ep
}

fn table(pairs: &[(&str, Mode, bool)]) -> Table {
    Arc::new(Mutex::new(pairs.iter().map(|(h, m, b)| (h.to_string(), HostPolicy { mode: *m, bypass: *b })).collect()))
}

fn sleeper() -> CreateSpec {
    let (program, args) = shell(os("sleep 30", "Start-Sleep 30"));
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

fn relay(ep: &Endpoint, host: &str) -> (Client, crossbeam_channel::Receiver<WireMessage>) {
    let c = Client::connect(ep, Role::Control, "relay").unwrap();
    let (tx, rx) = crossbeam_channel::unbounded();
    c.on_outgoing(move |m| {
        let _ = tx.send(m);
    });
    c.relay(host, true).unwrap();
    assert!(c.sync(Duration::from_secs(5)));
    (c, rx)
}

fn state_of(c: &Client, id: u64) -> WireMessage {
    c.messages(None).unwrap().into_iter().find(|m| m.id == id).unwrap()
}

#[test]
fn a_message_to_a_host_nobody_relays_fails_at_once_and_a_pair_that_is_off_is_refused() {
    let dir = tmp("none");
    let ep = start(&dir, &table(&[("pauli", Mode::Both, false), ("dirac", Mode::Receive, false)]));
    let cli = Client::connect(&ep, Role::Control, "send").unwrap();
    let e = cli.send_remote(None, "", "t3", "pauli", false, "hi").unwrap().unwrap_err();
    assert_eq!(e, "pauli: not connected (no window holds its link)");
    let e = cli.send_remote(None, "", "t3", "dirac", false, "hi").unwrap().unwrap_err();
    assert!(e.contains("off here") && e.contains("ssh-host.dirac.messages"), "{e}");
    let e = cli.send_remote(None, "", "t3", "unlisted", false, "hi").unwrap().unwrap_err();
    assert!(e.contains("off here"), "a host the file does not list is off: {e}");
    assert!(cli.send_remote(None, "", "", "pauli", false, "hi").unwrap().is_err(), "a tab is needed");
    assert!(cli.messages(None).unwrap().is_empty(), "nothing was stored");
}

#[test]
fn the_relay_gets_an_outgoing_message_once_and_its_result_ends_it() {
    let dir = tmp("out");
    let ep = start(&dir, &table(&[("pauli", Mode::Both, false)]));
    let (rel, rx) = relay(&ep, "pauli");
    let cli = Client::connect(&ep, Role::Control, "send").unwrap();
    let sid = cli.create(sleeper()).unwrap();
    let id = cli.send_remote(Some(&sid), "t5", "t3", "pauli", false, "hello there").unwrap().unwrap();
    let got = rx.recv_timeout(Duration::from_secs(30)).unwrap();
    assert_eq!((got.id, got.depth, got.from_name.as_str()), (id, 1, "t5"));
    let r = got.remote.clone().unwrap();
    assert_eq!((r.host.as_str(), r.tab.as_str(), r.out), ("pauli", "t3", true));
    assert_eq!(got.text.0, "hello there");
    assert!(rx.recv_timeout(Duration::from_millis(300)).is_err(), "handed over once");
    assert_eq!(state_of(&cli, id).state, MessageState::Queued, "waits for the relay's word");
    rel.relay_result(id, Ok(4)).unwrap();
    assert!(rel.sync(Duration::from_secs(5)));
    assert_eq!(state_of(&cli, id).state, MessageState::Delivered);

    let id2 = cli.send_remote(None, "", "t3", "pauli", false, "second").unwrap().unwrap();
    rx.recv_timeout(Duration::from_secs(30)).unwrap();
    rel.relay_result(id2, Err("pauli: refused: it is off there".into())).unwrap();
    assert!(rel.sync(Duration::from_secs(5)));
    let m = state_of(&cli, id2);
    assert_eq!(m.state, MessageState::Cancelled);
    assert_eq!(m.remote.unwrap().note, "pauli: refused: it is off there");
}

#[test]
fn only_the_relay_of_a_host_reports_a_result_for_it() {
    let dir = tmp("who");
    let ep = start(&dir, &table(&[("pauli", Mode::Both, false), ("dirac", Mode::Both, false)]));
    let (_rel, rx) = relay(&ep, "pauli");
    let (other, _rx2) = relay(&ep, "dirac");
    let cli = Client::connect(&ep, Role::Control, "send").unwrap();
    let id = cli.send_remote(None, "", "t3", "pauli", false, "x").unwrap().unwrap();
    rx.recv_timeout(Duration::from_secs(30)).unwrap();
    let e = other.relay_result(id, Ok(1)).unwrap_err();
    assert!(e.to_string().contains("does not relay that host"), "{e}");
    let e = cli.relay_result(id, Ok(1)).unwrap_err();
    assert!(e.to_string().contains("does not relay that host"), "{e}");
    assert!(cli.messages(None).is_ok(), "the refusal was the answer to its own request, not to the next one");
    assert!(other.messages(None).is_ok());
    assert_eq!(state_of(&cli, id).state, MessageState::Queued, "neither of them could end it");
}

#[test]
fn a_dropped_link_withdraws_an_open_ask_with_its_reason() {
    let dir = tmp("drop");
    let ep = start(&dir, &table(&[("pauli", Mode::Both, false)]));
    let (rel, rx) = relay(&ep, "pauli");
    let cli = Client::connect(&ep, Role::Control, "ask").unwrap();
    let sid = cli.create(sleeper()).unwrap();
    let id = cli.send_remote(Some(&sid), "", "t3", "pauli", true, "which branch?").unwrap().unwrap();
    rx.recv_timeout(Duration::from_secs(30)).unwrap();
    rel.relay_result(id, Ok(2)).unwrap();
    assert!(rel.sync(Duration::from_secs(5)));
    assert_eq!(state_of(&cli, id).state, MessageState::Delivered, "asked, waiting for the answer");
    rel.disconnect();
    let end = Instant::now() + Duration::from_secs(30);
    while state_of(&cli, id).state != MessageState::Cancelled {
        assert!(Instant::now() < end, "the ask was not withdrawn");
        std::thread::sleep(Duration::from_millis(20));
    }
    assert_eq!(state_of(&cli, id).remote.unwrap().note, "the link to pauli dropped");
    let again = cli.send_remote(Some(&sid), "", "t3", "pauli", true, "again?").unwrap().unwrap_err();
    assert_eq!(again, "pauli: not connected (no window holds its link)");
}

#[test]
fn a_set_receive_names_a_session_or_a_host() {
    let dir = tmp("setrx");
    let ep = start(&dir, &table(&[]));
    let cli = Client::connect(&ep, Role::Control, "gui").unwrap();
    cli.send(&ClientMsg::SetReceive { session: Some("s1".into()), host: Some("pauli".into()), on: false }).unwrap();
    assert!(cli.messages(None).is_err(), "both at once is refused");
    cli.set_receive_host("pauli", false).unwrap();
    assert!(cli.sync(Duration::from_secs(5)));
    let kept = std::fs::read_to_string(dir.join("state").join("message-stops")).unwrap();
    assert_eq!(kept, "pauli\n");
    cli.set_receive_host("pauli", true).unwrap();
    assert!(cli.sync(Duration::from_secs(5)));
    assert_eq!(std::fs::read_to_string(dir.join("state").join("message-stops")).unwrap(), "");
}

fn fake_claude(dir: &Path, args: &[&str]) -> CreateSpec {
    let bin = dir.join("bin");
    std::fs::create_dir_all(&bin).unwrap();
    #[cfg(unix)]
    let exe = {
        let exe = bin.join("claude");
        haetty_testkit::executable_script(&exe, "#!/bin/sh\nexec sleep 60\n");
        exe
    };
    #[cfg(windows)]
    let exe = {
        let exe = bin.join("claude.exe");
        if !exe.is_file() {
            haetty_testkit::fake::named(&exe, "Start-Sleep 60\n");
        }
        exe
    };
    let mut sp = sleeper();
    sp.program = exe.to_string_lossy().into_owned();
    sp.args = args.iter().map(|a| a.to_string()).collect();
    sp.claude_integration = true;
    sp
}

fn hook(rep: &Client, id: &str, event: &str, json: &str) {
    rep.send(&ClientMsg::Hook {
        session: Some(id.to_string()),
        event: event.into(),
        json: Secret(json.into()),
        ts_ms: 1,
        snapshot: None,
    })
    .unwrap();
    assert!(rep.sync(Duration::from_secs(5)));
}

fn until_state(c: &Client, id: u64, want: MessageState) {
    let end = Instant::now() + Duration::from_secs(30);
    while state_of(c, id).state != want {
        assert!(Instant::now() < end, "message {id} is {:?}, not {want:?}", state_of(c, id).state);
        std::thread::sleep(Duration::from_millis(20));
    }
}

#[test]
fn a_message_from_a_relay_is_taken_only_for_a_pair_that_allows_it() {
    let dir = tmp("in");
    let ep = start(&dir, &table(&[("kramers", Mode::Receive, false)]));
    let gui = Client::connect(&ep, Role::Control, "gui").unwrap();
    let x = gui.create(fake_claude(&dir, &[])).unwrap();
    let (k, _rx) = relay(&ep, "kramers");
    let (d, _rx2) = relay(&ep, "dirac");
    let id = k.relay_in("kramers", "t3", &x, false, 1, "hello").unwrap().unwrap();
    let m = state_of(&gui, id);
    assert_eq!((m.state, m.from, m.from_name.as_str(), m.depth), (MessageState::Queued, None, "kramers:t3", 1));
    let mark = m.remote.unwrap();
    assert_eq!((mark.host.as_str(), mark.tab.as_str(), mark.out), ("kramers", "t3", false));
    let e = d.relay_in("dirac", "t3", &x, false, 1, "hello").unwrap().unwrap_err();
    assert!(e.contains("off here") && e.contains("ssh-host.dirac.messages"), "a name the file does not list: {e}");
    let before = gui.messages(None).unwrap().len();
    let plain = Client::connect(&ep, Role::Control, "cli").unwrap();
    let e = plain.relay_in("kramers", "t3", &x, false, 1, "forged").unwrap().unwrap_err();
    assert!(e.contains("claims a depth") && e.contains("only from the relay"), "a depth is the relay's to claim: {e}");
    let e = plain.send_remote(None, "t3", &x, "kramers", false, "forged").unwrap().unwrap_err();
    assert!(e.contains("off here") && e.contains("send or both"), "not a relay: it is an outgoing request: {e}");
    assert_eq!(gui.messages(None).unwrap().len(), before, "nothing was queued");
    let e = k.relay_in("kramers", "t3", "nope", false, 1, "x").unwrap().unwrap_err();
    assert_eq!(e, "no session nope");
    gui.set_receive(&x, false).unwrap();
    assert!(gui.sync(Duration::from_secs(5)));
    let e = k.relay_in("kramers", "t3", &x, false, 1, "x").unwrap().unwrap_err();
    assert!(e.contains("does not receive"), "the receiving tab stopped receiving: {e}");
}

#[test]
fn size_depth_and_the_hour_are_the_receivers_to_judge() {
    let dir = tmp("limits");
    let ep = start(&dir, &table(&[("kramers", Mode::Both, false)]));
    let gui = Client::connect(&ep, Role::Control, "gui").unwrap();
    let x = gui.create(fake_claude(&dir, &[])).unwrap();
    let (k, _rx) = relay(&ep, "kramers");
    let send = |depth: u8, text: &str| k.relay_in("kramers", "t3", &x, false, depth, text).unwrap();
    assert!(send(1, &"x".repeat(16 << 10)).is_ok());
    assert!(send(1, &"x".repeat((16 << 10) + 1)).unwrap_err().contains("16 KiB"));
    assert!(
        send(1, &format!("{}{}", "x".repeat(16 << 10), "\u{1b}".repeat(4000))).is_ok(),
        "control characters do not count"
    );
    let e = send(4, "deep").unwrap_err();
    assert!(e.contains("4 machines deep") && e.contains("3 is the limit"), "{e}");
    let id3 = send(3, "three").unwrap();
    assert_eq!(state_of(&gui, id3).depth, 3);
    let id0 = send(0, "zero").unwrap();
    assert_eq!(state_of(&gui, id0).depth, 1, "a message that crossed a machine is at least depth 1");
    assert!(send(1, "   ").is_err(), "empty");
    let taken = gui.messages(None).unwrap().len();
    for k2 in taken..30 {
        assert!(send(1, "n").is_ok(), "{k2}");
    }
    let e = send(1, "one too many").unwrap_err();
    assert!(e.contains("more than 30 messages from kramers in an hour"), "{e}");
    assert_eq!(gui.messages(None).unwrap().len(), 30, "a refused message is not stored");
}

#[test]
fn stopping_a_host_empties_its_queue_and_is_kept_across_a_restart() {
    let dir = tmp("stop");
    let t = table(&[("kramers", Mode::Both, false), ("dirac", Mode::Both, false)]);
    let ep = start(&dir, &t);
    let gui = Client::connect(&ep, Role::Control, "gui").unwrap();
    let x = gui.create(fake_claude(&dir, &[])).unwrap();
    let y = gui.create(fake_claude(&dir, &[])).unwrap();
    let (k, _a) = relay(&ep, "kramers");
    let (d, _b) = relay(&ep, "dirac");
    let from_k: Vec<u64> =
        [&x, &y].iter().map(|s| k.relay_in("kramers", "t3", s, false, 1, "k").unwrap().unwrap()).collect();
    let from_d = d.relay_in("dirac", "t1", &x, false, 1, "d").unwrap().unwrap();
    gui.set_receive_host("kramers", false).unwrap();
    assert!(gui.sync(Duration::from_secs(5)));
    for id in &from_k {
        assert_eq!(state_of(&gui, *id).state, MessageState::Cancelled, "withdrawn in every tab");
    }
    assert_eq!(state_of(&gui, from_d).state, MessageState::Queued, "another host is not touched");
    let e = k.relay_in("kramers", "t3", &x, false, 1, "again").unwrap().unwrap_err();
    assert!(e.contains("are stopped here"), "{e}");
    assert_eq!(std::fs::read_to_string(dir.join("state").join("message-stops")).unwrap(), "kramers\n");
    gui.set_receive_host("kramers", true).unwrap();
    assert!(gui.sync(Duration::from_secs(5)));
    assert!(k.relay_in("kramers", "t3", &x, false, 1, "back").unwrap().is_ok());

    let dir2 = tmp("stop-restart");
    std::fs::create_dir_all(dir2.join("state")).unwrap();
    std::fs::write(dir2.join("state").join("message-stops"), "kramers\n").unwrap();
    let ep2 = start(&dir2, &t);
    let gui2 = Client::connect(&ep2, Role::Control, "gui").unwrap();
    let z = gui2.create(fake_claude(&dir2, &[])).unwrap();
    let (k2, _c) = relay(&ep2, "kramers");
    let e = k2.relay_in("kramers", "t3", &z, false, 1, "x").unwrap().unwrap_err();
    assert!(e.contains("are stopped here"), "a new daemon reads the stop flag it was left: {e}");
}

#[test]
fn a_session_without_permission_questions_takes_remote_messages_only_by_the_pairs_leave() {
    let dir = tmp("bypass");
    let strict = table(&[("kramers", Mode::Both, false)]);
    let ep = start(&dir, &strict);
    let gui = Client::connect(&ep, Role::Control, "gui").unwrap();
    let rep = Client::connect(&ep, Role::Report, "hook").unwrap();
    let launched = gui.create(fake_claude(&dir, &["--dangerously-skip-permissions"])).unwrap();
    let plain = gui.create(fake_claude(&dir, &[])).unwrap();
    let (k, _rx) = relay(&ep, "kramers");
    let send = |to: &str| k.relay_in("kramers", "t3", to, false, 1, "hi").unwrap();
    let e = send(&launched).unwrap_err();
    assert!(e.contains("without permission questions") && e.contains("ssh-host.kramers.messages-bypass = yes"), "{e}");
    assert!(send(&plain).is_ok(), "a session that asks questions takes it");
    hook(&rep, &plain, "UserPromptSubmit", r#"{"permission_mode":"bypassPermissions"}"#);
    assert!(send(&plain).unwrap_err().contains("without permission questions"), "the mode the hook reports now");
    hook(&rep, &launched, "UserPromptSubmit", r#"{"permission_mode":"default"}"#);
    assert!(send(&launched).is_ok(), "the hook's mode wins over the launch flags: the person switched it");
    hook(&rep, &plain, "UserPromptSubmit", r#"{"permission_mode":"auto"}"#);
    assert!(send(&plain).is_ok(), "auto still asks");

    hook(&rep, &plain, "UserPromptSubmit", r#"{"permission_mode":"default"}"#);
    let queued = send(&plain).unwrap();
    assert_eq!(state_of(&gui, queued).state, MessageState::Queued, "the turn runs");
    hook(&rep, &plain, "Stop", r#"{"permission_mode":"bypassPermissions"}"#);
    until_state(&gui, queued, MessageState::Cancelled);
}

#[test]
fn a_message_to_a_session_that_asks_waits_and_is_not_refused() {
    let dir = tmp("asking");
    let ep = start(&dir, &table(&[("kramers", Mode::Both, true)]));
    let gui = Client::connect(&ep, Role::Control, "gui").unwrap();
    let rep = Client::connect(&ep, Role::Report, "hook").unwrap();
    let x = gui.create(fake_claude(&dir, &[])).unwrap();
    let (k, _rx) = relay(&ep, "kramers");
    hook(&rep, &x, "UserPromptSubmit", r#"{"permission_mode":"default"}"#);
    hook(&rep, &x, "PermissionRequest", r#"{"tool_name":"Bash","permission_mode":"default"}"#);
    let id = k.relay_in("kramers", "t3", &x, false, 1, "while you ask").unwrap().unwrap();
    std::thread::sleep(Duration::from_millis(300));
    assert_eq!(state_of(&gui, id).state, MessageState::Queued, "held, as a local message is");
    hook(&rep, &x, "PostToolUse", r#"{"tool_name":"Bash"}"#);
    assert_eq!(state_of(&gui, id).state, MessageState::Queued, "still in the turn");
    hook(&rep, &x, "Stop", "{}");
    until_state(&gui, id, MessageState::Delivered);
}

#[test]
fn a_message_is_never_typed_into_a_session_that_runs_agy() {
    let dir = tmp("agy");
    let ep = start(&dir, &table(&[("kramers", Mode::Both, true)]));
    let gui = Client::connect(&ep, Role::Control, "gui").unwrap();
    let rep = Client::connect(&ep, Role::Report, "hook").unwrap();
    let x = gui.create(fake_claude(&dir, &[])).unwrap();
    let (k, _rx) = relay(&ep, "kramers");
    hook(&rep, &x, "UserPromptSubmit", r#"{"haetty_agy":true,"session_id":"a-1"}"#);
    hook(&rep, &x, "Stop", r#"{"haetty_agy":true,"session_id":"a-1"}"#);
    let id = k.relay_in("kramers", "t3", &x, false, 1, "while agy is idle").unwrap().unwrap();
    std::thread::sleep(Duration::from_millis(300));
    assert_eq!(state_of(&gui, id).state, MessageState::Queued, "an idle agy is not an idle Claude Code");
    let refused = gui.send_message(None, "me", Some(&x), false, "hello").unwrap().unwrap_err();
    assert!(refused.contains("runs agy"), "{refused}");
    hook(&rep, &x, "UserPromptSubmit", "{}");
    hook(&rep, &x, "Stop", "{}");
    until_state(&gui, id, MessageState::Delivered);
}

fn bridged(ep: &Endpoint) -> haetty_proto::transport::Stream {
    use haetty_proto::transport::{dial, Dial};
    use haetty_proto::wire::{read_msg, write_msg, DaemonMsg, Via, MAGIC, VERSION};
    let Dial::Connected(mut s) = dial(ep, Duration::from_secs(2)) else { panic!("no daemon") };
    let via = Via::Bridge { env: Secret(vec![]) };
    let hello = ClientMsg::Hello { magic: MAGIC, version: VERSION, role: Role::Control, name: "far-gui".into(), via };
    write_msg(&mut s, &hello).unwrap();
    assert!(matches!(read_msg::<DaemonMsg>(&mut s).unwrap(), DaemonMsg::Welcome { .. }));
    s
}

fn refused_through(s: &mut haetty_proto::transport::Stream, m: ClientMsg) -> Option<String> {
    use haetty_proto::wire::{read_msg, write_msg, DaemonMsg};
    write_msg(s, &m).unwrap();
    write_msg(s, &ClientMsg::Sync).unwrap();
    let mut why = None;
    loop {
        match read_msg::<DaemonMsg>(s).unwrap() {
            DaemonMsg::Denied { what } => why = Some(what),
            DaemonMsg::Synced => return why,
            _ => {}
        }
    }
}

fn make_ready(rep: &Client, id: &str) {
    hook(rep, id, "UserPromptSubmit", r#"{"permission_mode":"default"}"#);
    hook(rep, id, "Stop", r#"{"permission_mode":"default"}"#);
}

#[test]
fn a_send_with_no_session_counts_as_the_deepest_chain_and_a_session_adds_one() {
    let dir = tmp("nodepth");
    let ep = start(&dir, &table(&[("pauli", Mode::Both, false)]));
    let (_rel, rx) = relay(&ep, "pauli");
    let cli = Client::connect(&ep, Role::Control, "send").unwrap();
    let sid = cli.create(sleeper()).unwrap();
    cli.send_remote(None, "", "t3", "pauli", false, "from a shell outside any session").unwrap().unwrap();
    assert_eq!(rx.recv_timeout(Duration::from_secs(30)).unwrap().depth, 3, "the daemon cannot tell whose shell it is");
    cli.send_remote(Some(&sid), "", "t3", "pauli", false, "from a session").unwrap().unwrap();
    assert_eq!(rx.recv_timeout(Duration::from_secs(30)).unwrap().depth, 1);
}

#[test]
fn a_session_made_by_a_session_and_an_asker_that_is_answered_keep_the_depth() {
    let dir = tmp("inherit");
    let ep = start(&dir, &table(&[("kramers", Mode::Both, false), ("pauli", Mode::Both, false)]));
    let gui = Client::connect(&ep, Role::Control, "gui").unwrap();
    let rep = Client::connect(&ep, Role::Report, "hook").unwrap();
    let (k, _rxk) = relay(&ep, "kramers");
    let (_p, rxp) = relay(&ep, "pauli");
    let deep = gui.create(fake_claude(&dir, &[])).unwrap();
    make_ready(&rep, &deep);
    let id = k.relay_in("kramers", "t3", &deep, false, 2, "deep").unwrap().unwrap();
    until_state(&gui, id, MessageState::Delivered);
    hook(&rep, &deep, "UserPromptSubmit", r#"{"permission_mode":"default"}"#);
    gui.send_remote(Some(&deep), "", "t3", "pauli", false, "onward").unwrap().unwrap();
    assert_eq!(
        rxp.recv_timeout(Duration::from_secs(30)).unwrap().depth,
        3,
        "the turn a message started is at its depth"
    );

    let mut child = fake_claude(&dir, &[]);
    child.env = vec![("HAETTY_COORDINATOR".into(), deep.clone())];
    let child = gui.create(child).unwrap();
    gui.send_remote(Some(&child), "", "t3", "pauli", false, "from the child").unwrap().unwrap();
    assert_eq!(rxp.recv_timeout(Duration::from_secs(30)).unwrap().depth, 3, "a session made by a session inherits it");
    let mut far = fake_claude(&dir, &[]);
    far.env = vec![("HAETTY_COORDINATOR".into(), "kramers:s9".into())];
    let far = gui.create(far).unwrap();
    gui.send_remote(Some(&far), "", "t3", "pauli", false, "from a worker made over there").unwrap().unwrap();
    assert_eq!(
        rxp.recv_timeout(Duration::from_secs(30)).unwrap().depth,
        1,
        "a coordinator on another machine is no session here"
    );

    let asker = gui.create(sleeper()).unwrap();
    gui.send_message(Some(&asker), "", None, true, "which one?").unwrap().unwrap();
    gui.send_message(Some(&deep), "", Some(&asker), false, "this one").unwrap().unwrap();
    gui.send_remote(Some(&asker), "", "t3", "pauli", false, "after the answer").unwrap().unwrap();
    assert_eq!(
        rxp.recv_timeout(Duration::from_secs(30)).unwrap().depth,
        3,
        "an answer from a depth 2 session raises the asker to it"
    );
}

#[test]
fn a_host_is_relayed_by_one_client_and_a_client_relays_one_host() {
    let dir = tmp("names");
    let ep = start(&dir, &table(&[("pauli", Mode::Both, false), ("dirac", Mode::Both, false)]));
    let (first, rx1) = relay(&ep, "pauli");
    let second = Client::connect(&ep, Role::Control, "second").unwrap();
    let rx2 = {
        let (tx, rx) = crossbeam_channel::unbounded();
        second.on_outgoing(move |m| {
            let _ = tx.send(m);
        });
        rx
    };
    let e = second.relay("pauli", true).unwrap_err();
    assert!(e.to_string().contains(haetty_cc::msg::RELAY_TAKEN), "{e}");
    let e = first.relay("dirac", true).unwrap_err();
    assert!(e.to_string().contains("a client relays one host"), "{e}");
    let cli = Client::connect(&ep, Role::Control, "send").unwrap();
    cli.send_remote(None, "", "t3", "pauli", false, "private").unwrap().unwrap();
    assert!(rx1.recv_timeout(Duration::from_secs(30)).is_ok(), "the first registrant still gets it");
    assert!(rx2.recv_timeout(Duration::from_millis(300)).is_err(), "and the second never sees the text");
    first.relay("pauli", false).unwrap();
    assert!(first.sync(Duration::from_secs(5)));
    assert!(second.relay("pauli", true).is_ok(), "a name that was let go can be taken");
}

#[test]
fn a_far_window_cannot_lift_its_own_stop_or_clear_its_own_count() {
    let dir = tmp("far-stop");
    let ep = start(&dir, &table(&[("kramers", Mode::Both, false)]));
    let gui = Client::connect(&ep, Role::Control, "gui").unwrap();
    let x = gui.create(fake_claude(&dir, &[])).unwrap();
    let (k, _rx) = relay(&ep, "kramers");
    gui.set_receive_host("kramers", false).unwrap();
    assert!(gui.sync(Duration::from_secs(5)));
    let mut far = bridged(&ep);
    let why =
        refused_through(&mut far, ClientMsg::SetReceive { session: None, host: Some("kramers".into()), on: true });
    assert!(why.is_some_and(|w| w.contains("SetReceive of a host from another machine")));
    let e = k.relay_in("kramers", "t3", &x, false, 1, "again").unwrap().unwrap_err();
    assert!(e.contains("are stopped here"), "still stopped: {e}");
}

#[test]
fn the_hour_survives_a_restart_of_the_daemon() {
    let dir = tmp("hours");
    let t = table(&[("kramers", Mode::Both, false)]);
    {
        let ep = start(&dir, &t);
        let gui = Client::connect(&ep, Role::Control, "gui").unwrap();
        let x = gui.create(fake_claude(&dir, &[])).unwrap();
        let (k, _rx) = relay(&ep, "kramers");
        for n in 0..30 {
            assert!(k.relay_in("kramers", "t3", &x, false, 1, "n").unwrap().is_ok(), "{n}");
        }
    }
    let kept = std::fs::read_to_string(dir.join("state").join("message-hours")).unwrap();
    assert!(kept.starts_with("kramers ") && kept.split_whitespace().count() == 31, "{kept}");
    let dir2 = tmp("hours-again");
    std::fs::create_dir_all(dir2.join("state")).unwrap();
    std::fs::copy(dir.join("state").join("message-hours"), dir2.join("state").join("message-hours")).unwrap();
    let ep2 = start(&dir2, &t);
    let gui2 = Client::connect(&ep2, Role::Control, "gui").unwrap();
    let z = gui2.create(fake_claude(&dir2, &[])).unwrap();
    let (k2, _rx2) = relay(&ep2, "kramers");
    let e = k2.relay_in("kramers", "t3", &z, false, 1, "31st").unwrap().unwrap_err();
    assert!(
        e.contains("more than 30 messages from kramers in an hour"),
        "a new daemon counts what the old one took: {e}"
    );
}
