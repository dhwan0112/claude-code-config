use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;

use haetty_proto::paths::Endpoint;
use haetty_proto::query::{Answer, Query};
use haetty_proto::wire::WireMessage;
use haetty_proto::{Client, Role};
use std::sync::mpsc::{channel, RecvTimeoutError};

use crate::msgcli;

const TICK: Duration = Duration::from_millis(250);
const ASK_WAIT: Duration = Duration::from_secs(8);
const REGISTER_EVERY: Duration = Duration::from_secs(3);
const REGISTER_TRIES: u32 = 30;

pub const HAND_OVER_WORST: Duration = Duration::from_secs(53);

pub struct Relay {
    stop: Arc<AtomicBool>,
    remote: Arc<Client>,
    own: String,
    registered: Arc<AtomicBool>,
}

fn taken(e: &std::io::Error) -> bool {
    e.to_string().contains(haetty_cc::msg::RELAY_TAKEN)
}

impl Relay {
    pub fn start(host: &str, remote: Arc<Client>, own: &str, ep: &Endpoint) -> Result<Relay, String> {
        let local = Client::connect(ep, Role::Control, "relay").map_err(|e| e.to_string())?;
        let (tx, rx) = channel::<(bool, WireMessage)>();
        let ltx = std::sync::Mutex::new(tx.clone());
        local.on_outgoing(move |m| {
            let _ = ltx.lock().unwrap_or_else(|p| p.into_inner()).send((true, m));
        });
        let rtx = std::sync::Mutex::new(tx);
        remote.on_outgoing(move |m| {
            let _ = rtx.lock().unwrap_or_else(|p| p.into_inner()).send((false, m));
        });
        let far_taken = match remote.relay(own, true) {
            Ok(()) => false,
            Err(e) if taken(&e) => true,
            Err(e) => return Err(format!("{host}: the far daemon refused the relay: {e}")),
        };
        let registered = Arc::new(AtomicBool::new(false));
        if !far_taken {
            if let Err(e) = local.relay(host, true) {
                let _ = remote.relay(own, false);
                return Err(format!("this daemon refused the relay of {host}: {e}"));
            }
            registered.store(true, Ordering::Relaxed);
        }
        let stop = Arc::new(AtomicBool::new(false));
        let (flag, far, host, own_name, done) =
            (stop.clone(), remote.clone(), host.to_string(), own.to_string(), registered.clone());
        std::thread::Builder::new()
            .name("haetty-relay".into())
            .spawn(move || {
                let mut tries = 0;
                while !done.load(Ordering::Relaxed) && !flag.load(Ordering::Relaxed) && tries < REGISTER_TRIES {
                    std::thread::sleep(REGISTER_EVERY);
                    tries += 1;
                    if far.relay(&own_name, true).is_ok() && local.relay(&host, true).is_ok() {
                        done.store(true, Ordering::Relaxed);
                    }
                }
                if !done.load(Ordering::Relaxed) {
                    return;
                }
                while !flag.load(Ordering::Relaxed) && !local.is_lost() && !far.is_lost() {
                    match rx.recv_timeout(TICK) {
                        Ok((true, m)) => {
                            let result = if still_queued(&local, m.id) {
                                hand_over(&far, &own_name, &host, &m)
                            } else {
                                continue;
                            };
                            let _ = local.relay_result(m.id, result);
                        }
                        Ok((false, m)) => {
                            let result = if still_queued(&far, m.id) {
                                hand_over(&local, &host, &own_name, &m)
                            } else {
                                continue;
                            };
                            let _ = far.relay_result(m.id, result);
                        }
                        Err(RecvTimeoutError::Timeout) => {}
                        Err(RecvTimeoutError::Disconnected) => break,
                    }
                }
                let _ = local.relay(&host, false);
            })
            .map_err(|e| e.to_string())?;
        Ok(Relay { stop, remote, own: own.to_string(), registered })
    }

    pub fn registered(&self) -> bool {
        self.registered.load(Ordering::Relaxed)
    }
}

impl Drop for Relay {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        let _ = self.remote.relay(&self.own, false);
    }
}

fn still_queued(owner: &Client, id: u64) -> bool {
    owner
        .messages(None)
        .map(|all| all.iter().any(|m| m.id == id && m.state == haetty_proto::wire::MessageState::Queued))
        .unwrap_or(false)
}

fn hand_over(to: &Client, as_host: &str, peer: &str, m: &WireMessage) -> Result<u64, String> {
    let fail = |why: String| format!("{peer}: {why}");
    let tab =
        m.remote.as_ref().map(|r| r.tab.clone()).ok_or_else(|| fail("not a message for another machine".into()))?;
    let target = target_session(to, &tab).map_err(fail)?;
    match to.relay_in(as_host, &sender_tab(m), &target, m.ask, m.depth, &m.text.0) {
        Ok(Ok(id)) => Ok(id),
        Ok(Err(why)) => Err(fail(format!("refused: {why}"))),
        Err(e) => Err(fail(format!("not confirmed: it may have arrived ({e})"))),
    }
}

pub fn sender_tab(m: &WireMessage) -> String {
    haetty_cc::msg::reply_tab(m.from.as_deref(), &m.from_name)
}

fn target_session(to: &Client, tab: &str) -> Result<String, String> {
    let list = to.list_sessions().map_err(|e| e.to_string())?;
    let tasks = match to.ask(Query::ListTasks, ASK_WAIT) {
        Ok(Answer::Tasks(v)) => v,
        _ => vec![],
    };
    msgcli::resolve(tab, &list, &tasks)
}

#[cfg(test)]
mod tests {
    use super::*;
    use haetty_proto::wire::{MessageState, Secret};

    fn m(from: Option<&str>, name: &str) -> WireMessage {
        WireMessage {
            id: 1,
            from: from.map(str::to_string),
            from_name: name.into(),
            to: None,
            ask: false,
            state: MessageState::Queued,
            at_ms: 0,
            text: Secret("x".into()),
            answer: None,
            depth: 1,
            remote: None,
            sender_check: None,
        }
    }

    #[test]
    fn the_reply_address_is_a_task_or_session_id_and_a_sessionless_send_has_none() {
        assert_eq!(sender_tab(&m(Some("s4"), "t3")), "t3");
        assert_eq!(sender_tab(&m(Some("s4"), "  ")), "s4");
        assert_eq!(sender_tab(&m(Some("s4"), "my task")), "s4");
        assert_eq!(sender_tab(&m(None, "")), "");
        assert_eq!(sender_tab(&m(None, "my task")), "");
    }

    #[test]
    fn the_command_line_waits_longer_than_the_worst_hand_over() {
        assert!(msgcli::RELAY_WAIT > HAND_OVER_WORST);
        let five = Duration::from_secs(5);
        let steps = five * 4 + ASK_WAIT;
        let behind_another_request = five * 5;
        assert!(HAND_OVER_WORST >= steps + behind_another_request);
    }

    #[test]
    fn the_relay_has_no_path_that_types_as_the_person() {
        let src = include_str!("relay.rs");
        let human = ["Origin::", "Human"].concat();
        assert!(!src.contains(&human), "the relay carries program input only");
        let only = haetty_testkit::source::product(src);
        for call in [".paste(", ".key(", ".write(", ".wheel(", ".mouse(", "ClientMsg::Key", "ClientMsg::Paste"] {
            assert!(!only.contains(call), "{call}");
        }
        for word in ["Role::Control", "relay_in", "relay_result", "on_outgoing"] {
            assert!(only.contains(word), "{word}");
        }
    }

    fn mute_far_end() -> Client {
        use haetty_proto::wire::{read_msg, write_msg, ClientMsg, DaemonMsg, SessionInfo, VERSION};
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        std::thread::spawn(move || {
            let Ok((mut s, _)) = listener.accept() else { return };
            let _ = read_msg::<ClientMsg>(&mut s);
            let _ = write_msg(&mut s, &DaemonMsg::Welcome { version: VERSION, daemon_pid: 1 });
            while let Ok(m) = read_msg::<ClientMsg>(&mut s) {
                let reply = match m {
                    ClientMsg::ListSessions => Some(DaemonMsg::Sessions(vec![SessionInfo::reduced("s1".into())])),
                    ClientMsg::Query { req, .. } => Some(DaemonMsg::Answer { req, answer: Answer::Tasks(vec![]) }),
                    ClientMsg::Sync => Some(DaemonMsg::Synced),
                    _ => None,
                };
                if let Some(r) = reply {
                    let _ = write_msg(&mut s, &r);
                }
            }
        });
        let tcp = std::net::TcpStream::connect(addr).unwrap();
        Client::over(haetty_proto::transport::Stream::tcp(tcp).unwrap(), Role::Control, "link").unwrap()
    }

    #[test]
    fn a_hand_over_with_no_answer_is_not_confirmed_and_says_it_may_have_arrived() {
        use haetty_proto::wire::RemoteMark;
        let far = mute_far_end();
        let mut msg = m(Some("s4"), "t3");
        msg.remote = Some(RemoteMark { host: "pauli".into(), tab: "s1".into(), out: true, note: String::new() });
        let e = hand_over(&far, "kramers", "pauli", &msg).unwrap_err();
        assert!(e.starts_with("pauli: not confirmed: it may have arrived"), "{e}");
        assert!(!msgcli::policy_refusal(&e), "an unconfirmed hand-over is not a refusal the ask may route around");
    }

    #[test]
    fn the_relay_looks_again_and_a_message_withdrawn_meanwhile_is_not_handed_over() {
        let dir = haetty_testkit::run_dir("relay-look");
        let near = daemon(&dir, "near", "pauli");
        let a = Client::connect(&near, Role::Control, "cli").unwrap();
        let holder = Client::connect(&near, Role::Control, "holder").unwrap();
        holder.relay("pauli", true).unwrap();
        let sa = session(&a);
        let id = a.send_remote(Some(&sa), "t1", "t3", "pauli", false, "x").unwrap().unwrap();
        assert!(still_queued(&holder, id));
        a.cancel_message(id).unwrap().unwrap();
        assert!(!still_queued(&holder, id), "withdrawn: the relay passes it by");
        assert!(!still_queued(&holder, id + 100), "an unknown one too");
        haetty_testkit::remove_dir_all(&dir);
    }

    fn daemon(dir: &std::path::Path, name: &str, peer: &'static str) -> Endpoint {
        use haetty_cc::msg::Mode;
        let sub = if cfg!(windows) {
            let test = dir.file_name().unwrap_or_default().to_string_lossy().into_owned();
            dir.join(format!("{test}-{name}"))
        } else {
            dir.join(name)
        };
        std::fs::create_dir_all(&sub).unwrap();
        let ep = Endpoint(haetty_testkit::platform::endpoint_path(&sub));
        let cfg = haetty_daemon::Config {
            endpoint: ep.clone(),
            state_dir: sub.join("state"),
            run_dir: sub.join("rt"),
            idle_exit: None,
            health_every: haetty_daemon::HEALTH_EVERY,
        };
        let policy: haetty_daemon::Policy = Box::new(move |h| haetty_daemon::HostPolicy {
            mode: if h == peer { Mode::Both } else { Mode::Off },
            bypass: false,
        });
        let _ = haetty_daemon::spawn_full(cfg, None, Some(policy));
        let end = std::time::Instant::now() + Duration::from_secs(5);
        while Client::connect(&ep, Role::Observe, "probe").is_err() {
            assert!(std::time::Instant::now() < end, "daemon did not come up");
            std::thread::sleep(Duration::from_millis(20));
        }
        ep
    }

    fn tab(c: &Client, program: String, args: Vec<String>, claude: bool) -> String {
        c.create(haetty_proto::wire::CreateSpec {
            program,
            args,
            cwd: None,
            env: vec![],
            size: haetty_proto::wire::Grid { cols: 40, rows: 8, cell_width: 9, cell_height: 18 },
            scrollback_limit: 100_000,
            default_fg: [200, 200, 200],
            default_bg: [20, 20, 20],
            palette: vec![],
            cursor_color: None,
            claude_integration: claude,
            shell_integration: false,
            ide_integration: false,
            program_status: false,
            engine: String::new(),
        })
        .unwrap()
    }

    fn session(c: &Client) -> String {
        let (program, args) =
            haetty_testkit::platform::shell(haetty_testkit::platform::os("sleep 30", "Start-Sleep 30"));
        tab(c, program, args, false)
    }

    fn claude_session(c: &Client, dir: &std::path::Path) -> String {
        let bin = dir.join("bin");
        std::fs::create_dir_all(&bin).unwrap();
        #[cfg(unix)]
        let exe = {
            let exe = bin.join("claude");
            haetty_testkit::executable_script(&exe, "#!/bin/sh\nexec sleep 30\n");
            exe
        };
        #[cfg(windows)]
        let exe = {
            let exe = bin.join("claude.exe");
            if !exe.is_file() {
                haetty_testkit::fake::named(&exe, "Start-Sleep 30\n");
            }
            exe
        };
        tab(c, exe.to_string_lossy().into_owned(), vec![], true)
    }

    fn until(what: &str, ok: impl Fn() -> bool) {
        let end = std::time::Instant::now() + Duration::from_secs(30);
        while !ok() {
            assert!(std::time::Instant::now() < end, "{what}");
            std::thread::sleep(Duration::from_millis(30));
        }
    }

    #[test]
    fn a_second_window_for_a_held_name_is_not_registered_and_takes_it_when_it_is_let_go() {
        let dir = haetty_testkit::run_dir("relay-twice");
        let near = daemon(&dir, "near", "pauli");
        let far = daemon(&dir, "far", "kramers");
        let one = Arc::new(Client::connect(&far, Role::Control, "gui1").unwrap());
        let two = Arc::new(Client::connect(&far, Role::Control, "gui2").unwrap());
        let first = Relay::start("pauli", one, "kramers", &near).unwrap();
        assert!(first.registered());
        let second = Relay::start("pauli", two, "kramers", &near).unwrap();
        assert!(!second.registered(), "the first registrant keeps the name");
        drop(first);
        let end = std::time::Instant::now() + Duration::from_secs(30);
        while !second.registered() {
            assert!(std::time::Instant::now() < end, "the second never took the freed name");
            std::thread::sleep(Duration::from_millis(100));
        }
        let bad = Client::connect(&far, Role::Control, "gui3").unwrap();
        let e = bad.relay("-bad name", true).unwrap_err();
        assert!(e.to_string().contains("letters, digits"), "{e}");
        assert!(bad.list_sessions().is_ok(), "a refusal is not left for the next request to find");
        haetty_testkit::remove_dir_all(&dir);
    }

    #[test]
    fn a_window_carries_messages_both_ways_through_its_one_link_and_stops_when_it_goes() {
        use haetty_proto::wire::MessageState;
        let dir = haetty_testkit::run_dir("relay-two");
        let near = daemon(&dir, "near", "pauli");
        let far = daemon(&dir, "far", "kramers");
        let a = Client::connect(&near, Role::Control, "cli").unwrap();
        let link = Arc::new(Client::connect(&far, Role::Control, "gui").unwrap());
        let b = Client::connect(&far, Role::Control, "cli").unwrap();
        let (sa, sb) = (claude_session(&a, &dir), claude_session(&b, &dir));
        let none = a.send_remote(Some(&sa), "t1", &sb, "pauli", false, "too early").unwrap().unwrap_err();
        assert_eq!(none, "pauli: not connected (no window holds its link)");

        let relay = Relay::start("pauli", link.clone(), "kramers", &near).unwrap();
        let end = std::time::Instant::now() + Duration::from_secs(5);
        let id = loop {
            match a.send_remote(Some(&sa), "t1", &sb, "pauli", false, "hello far").unwrap() {
                Ok(id) => break id,
                Err(_) if std::time::Instant::now() < end => std::thread::sleep(Duration::from_millis(30)),
                Err(e) => panic!("{e}"),
            }
        };
        until("sent", || a.messages(None).unwrap().iter().any(|m| m.id == id && m.state == MessageState::Delivered));
        let got = b.messages(Some(&sb)).unwrap();
        let m = got.iter().find(|m| m.text.0 == "hello far").expect("queued at the far daemon");
        assert_eq!((m.from_name.as_str(), m.depth, m.state), ("kramers:t1", 1, MessageState::Queued));

        let back = b.send_remote(Some(&sb), "", &sa, "kramers", false, "hello near").unwrap().unwrap();
        until("sent back", || {
            b.messages(None).unwrap().iter().any(|m| m.id == back && m.state == MessageState::Delivered)
        });
        let got = a.messages(Some(&sa)).unwrap();
        assert!(got.iter().any(|m| m.text.0 == "hello near" && m.from_name == format!("pauli:{sb}")));

        let e = a.send_remote(Some(&sa), "t1", "nobody", "pauli", false, "x").unwrap().unwrap();
        until("refused", || {
            a.messages(None).unwrap().iter().any(|m| {
                m.id == e
                    && m.state == MessageState::Cancelled
                    && m.remote.as_ref().is_some_and(|r| r.note.starts_with("pauli: "))
            })
        });
        let shell = session(&b);
        let refused = a.send_remote(Some(&sa), "t1", &shell, "pauli", false, "x").unwrap().unwrap();
        let want = format!("pauli: refused: no Claude Code runs in session {shell} now");
        until("the far tab's refusal", || {
            a.messages(None).unwrap().iter().any(|m| {
                m.id == refused
                    && m.state == MessageState::Cancelled
                    && m.remote.as_ref().is_some_and(|r| r.note == want)
            })
        });
        drop(relay);
        until("withdrawn", || a.send_remote(Some(&sa), "t1", &sb, "pauli", false, "late").unwrap().is_err());
        haetty_testkit::remove_dir_all(&dir);
    }
}
