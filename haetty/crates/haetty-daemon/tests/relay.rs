use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use haetty_cc::msg::Mode;
use haetty_daemon::{Config, HostPolicy};
use haetty_proto::paths::Endpoint;
use haetty_proto::wire::{ClientMsg, CreateSpec, Grid, MessageState, WireMessage};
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
    let end = Instant::now() + Duration::from_secs(5);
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
    let got = rx.recv_timeout(Duration::from_secs(5)).unwrap();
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
    rx.recv_timeout(Duration::from_secs(5)).unwrap();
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
    rx.recv_timeout(Duration::from_secs(5)).unwrap();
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
    rx.recv_timeout(Duration::from_secs(5)).unwrap();
    rel.relay_result(id, Ok(2)).unwrap();
    assert!(rel.sync(Duration::from_secs(5)));
    assert_eq!(state_of(&cli, id).state, MessageState::Delivered, "asked, waiting for the answer");
    rel.disconnect();
    let end = Instant::now() + Duration::from_secs(5);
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

#[test]
fn a_send_with_no_session_counts_as_the_deepest_chain_and_a_session_adds_one() {
    let dir = tmp("nodepth");
    let ep = start(&dir, &table(&[("pauli", Mode::Both, false)]));
    let (_rel, rx) = relay(&ep, "pauli");
    let cli = Client::connect(&ep, Role::Control, "send").unwrap();
    let sid = cli.create(sleeper()).unwrap();
    cli.send_remote(None, "", "t3", "pauli", false, "from a shell outside any session").unwrap().unwrap();
    assert_eq!(rx.recv_timeout(Duration::from_secs(5)).unwrap().depth, 3, "the daemon cannot tell whose shell it is");
    cli.send_remote(Some(&sid), "", "t3", "pauli", false, "from a session").unwrap().unwrap();
    assert_eq!(rx.recv_timeout(Duration::from_secs(5)).unwrap().depth, 1);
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
    assert!(rx1.recv_timeout(Duration::from_secs(5)).is_ok(), "the first registrant still gets it");
    assert!(rx2.recv_timeout(Duration::from_millis(300)).is_err(), "and the second never sees the text");
    first.relay("pauli", false).unwrap();
    assert!(first.sync(Duration::from_secs(5)));
    assert!(second.relay("pauli", true).is_ok(), "a name that was let go can be taken");
}
