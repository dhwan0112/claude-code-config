#![cfg(any(target_os = "linux", windows))]

mod common;

use std::path::Path;
use std::time::{Duration, Instant};

use common::*;
use haetty_proto::query::{Answer, ProcessRow, Query};
use haetty_proto::wire::{read_msg, write_msg, ClientMsg, DaemonMsg, EndSignal, Origin, Via, MAGIC, VERSION};
use haetty_proto::{Client, Role};

const ASK: Duration = Duration::from_secs(10);

fn tree_with_an_escaped_child(tag: &str) -> haetty_proto::wire::CreateSpec {
    #[cfg(target_os = "linux")]
    {
        spec("sh", &["-c", &format!("(setsid sleep 7{tag}1 >/dev/null 2>&1 &); sleep 7{tag}2 & wait")])
    }
    #[cfg(windows)]
    {
        spec("cmd.exe", &["/d", "/c", &format!("ping 127.0.0.1 -n 7{tag}2 >nul")])
    }
}

fn plain_child(tag: &str) -> haetty_proto::wire::CreateSpec {
    #[cfg(target_os = "linux")]
    {
        spec("sh", &["-c", &format!("sleep {tag} & wait")])
    }
    #[cfg(windows)]
    {
        spec("cmd.exe", &["/d", "/c", &format!("ping 127.0.0.1 -n {tag} >nul")])
    }
}

fn is_sleeper(r: &ProcessRow) -> bool {
    #[cfg(target_os = "linux")]
    {
        r.name == "sleep"
    }
    #[cfg(windows)]
    {
        r.name.eq_ignore_ascii_case("ping.exe")
    }
}

fn answer(c: &Client, session: &str) -> Answer {
    c.ask(Query::ListProcesses { session: session.into() }, ASK).unwrap()
}

fn rows_until(c: &Client, session: &str, ready: impl Fn(&[ProcessRow]) -> bool) -> (u32, Vec<ProcessRow>) {
    let end = Instant::now() + Duration::from_secs(15);
    loop {
        let Answer::Processes { top, rows, .. } = answer(c, session) else { panic!("not a process list") };
        if ready(&rows) || Instant::now() > end {
            return (top, rows);
        }
        std::thread::sleep(Duration::from_millis(50));
    }
}

fn sleeping(rows: &[ProcessRow], arg: &str) -> Option<ProcessRow> {
    rows.iter().find(|r| is_sleeper(r) && r.command.as_ref().is_some_and(|c| c.0.trim_end().ends_with(arg))).cloned()
}

fn has_session_children(rows: &[ProcessRow], tag: &str) -> bool {
    let inside = sleeping(rows, &format!("7{tag}2")).is_some();
    #[cfg(target_os = "linux")]
    {
        inside && sleeping(rows, &format!("7{tag}1")).is_some()
    }
    #[cfg(windows)]
    {
        inside
    }
}

fn bridged(ep: &haetty_proto::paths::Endpoint, role: Role) -> haetty_proto::transport::Stream {
    use haetty_proto::transport::{dial, Dial};
    let Dial::Connected(mut s) = dial(ep, Duration::from_secs(2)) else { panic!("no daemon") };
    let via = Via::Bridge { env: haetty_proto::wire::Secret(vec![]) };
    write_msg(&mut s, &ClientMsg::Hello { magic: MAGIC, version: VERSION, role, name: "test-bridge".into(), via })
        .unwrap();
    assert!(matches!(read_msg::<DaemonMsg>(&mut s).unwrap(), DaemonMsg::Welcome { .. }));
    s
}

fn asked_over(s: &mut haetty_proto::transport::Stream, session: &str) -> Answer {
    write_msg(s, &ClientMsg::Query { req: 9, query: Query::ListProcesses { session: session.into() } }).unwrap();
    loop {
        if let DaemonMsg::Answer { answer, .. } = read_msg::<DaemonMsg>(s).unwrap() {
            return answer;
        }
    }
}

fn gone(pid: u32) -> bool {
    let end = Instant::now() + Duration::from_secs(30);
    while alive(pid) && Instant::now() < end {
        std::thread::sleep(Duration::from_millis(50));
    }
    !alive(pid)
}

#[test]
fn a_child_that_left_the_tree_is_listed_by_the_marker_and_flagged_and_other_sessions_are_not_mixed_in() {
    let dir = haetty_testkit::run_dir("procs-list");
    let ep = endpoint(&dir, "procs-list");
    let d = daemon(&dir, &ep);
    let c = connect(&ep, "test-control");
    let a = c.create(tree_with_an_escaped_child("1")).unwrap();
    let b = c.create(tree_with_an_escaped_child("2")).unwrap();
    let top_a = c.list_sessions().unwrap().iter().find(|s| s.id == a).and_then(|s| s.pid).unwrap();

    let (top, rows) = rows_until(&c, &a, |r| has_session_children(r, "1"));
    assert_eq!(top, top_a);
    let inside = sleeping(&rows, "712").expect("the child in the tree");
    assert!(!inside.left, "{inside:?}");
    #[cfg(target_os = "linux")]
    {
        let left = sleeping(&rows, "711").expect("the child that left is found by the marker");
        assert!(left.left, "{left:?}");
    }
    assert!(rows.iter().any(|r| r.pid == top_a && !r.left), "the session's first program is a row");
    assert!(rows.iter().all(|r| r.pid != d.id()), "the daemon is never listed");
    assert!(sleeping(&rows, "721").is_none() && sleeping(&rows, "722").is_none(), "another session's: {rows:?}");
    assert!(inside.start > 0);

    let (_, rows_b) = rows_until(&c, &b, |r| has_session_children(r, "2"));
    assert!(sleeping(&rows_b, "711").is_none() && sleeping(&rows_b, "712").is_none(), "{rows_b:?}");
    haetty_testkit::remove_dir_all(&dir);
}

#[test]
fn observe_gets_only_observable_sessions_and_no_command_line_and_a_bridge_changes_nothing_for_it() {
    let dir = haetty_testkit::run_dir("procs-observe");
    let ep = endpoint(&dir, "procs-observe");
    let _d = daemon(&dir, &ep);
    let c = connect(&ep, "test-control");
    let hidden = c.create(tree_with_an_escaped_child("3")).unwrap();
    let shown = c.create(tree_with_an_escaped_child("4")).unwrap();
    c.set_observable(&shown, true).unwrap();
    assert!(c.sync(Duration::from_secs(5)));
    rows_until(&c, &hidden, |r| sleeping(r, "732").is_some());
    let (_, full) = rows_until(&c, &shown, |r| has_session_children(r, "4"));
    assert!(full.iter().any(|r| r.command.is_some()), "Control reads command lines");

    let o = Client::connect(&ep, Role::Observe, "test-observer").unwrap();
    match answer(&o, &hidden) {
        Answer::Refused { why, .. } => assert_eq!(why, "not observable"),
        other => panic!("{other:?}"),
    }
    let Answer::Processes { rows, .. } = answer(&o, &shown) else { panic!("an observable session is answered") };
    #[cfg(target_os = "linux")]
    assert!(rows.iter().any(|r| r.name == "sleep" && r.left), "the escaped child is listed for Observe too");
    #[cfg(windows)]
    assert!(rows.iter().any(is_sleeper), "the session's child is listed for Observe too: {rows:?}");
    assert!(rows.iter().all(|r| r.command.is_none()), "Observe gets no command line");

    let mut remote_observe = bridged(&ep, Role::Observe);
    assert!(matches!(asked_over(&mut remote_observe, &hidden), Answer::Refused { .. }));
    let Answer::Processes { rows, .. } = asked_over(&mut remote_observe, &shown) else { panic!() };
    assert!(!rows.is_empty() && rows.iter().all(|r| r.command.is_none()), "no command line over a bridge for Observe");

    let mut remote_control = bridged(&ep, Role::Control);
    let Answer::Processes { rows, .. } = asked_over(&mut remote_control, &shown) else { panic!() };
    assert!(rows.iter().any(|r| r.command.is_some()), "the person's own window over a bridge reads them");
    haetty_testkit::remove_dir_all(&dir);
}

#[test]
fn end_process_is_the_person_s_alone_and_the_daemon_checks_the_process_again() {
    let dir = haetty_testkit::run_dir("procs-end-refused");
    let ep = endpoint(&dir, "procs-end-refused");
    let d = daemon(&dir, &ep);
    let c = connect(&ep, "test-control");
    let a = c.create(tree_with_an_escaped_child("5")).unwrap();
    let b = c.create(tree_with_an_escaped_child("6")).unwrap();
    let (top, rows) = rows_until(&c, &a, |r| has_session_children(r, "5"));
    let (_, rows_b) = rows_until(&c, &b, |r| sleeping(r, "762").is_some());
    let own = sleeping(&rows, "752").unwrap();
    let other = sleeping(&rows_b, "762").unwrap();
    let top_row = rows.iter().find(|r| r.pid == top).unwrap().clone();
    let refused = |r: std::io::Result<Result<EndSignal, String>>| match r {
        Ok(r) => r.unwrap_err(),
        Err(e) => e.to_string(),
    };

    let why = refused(c.end_process(&a, Origin::Program, own.pid, own.start));
    assert!(why.starts_with("denied: EndProcess from a program"), "{why}");
    assert!(alive(own.pid));

    let why = refused(c.end_process(&a, Origin::Human, top, top_row.start));
    assert!(why.contains("own program"), "{why}");
    let why = refused(c.end_process(&a, Origin::Human, d.id(), 1));
    assert!(why.contains("daemon"), "{why}");
    let why = refused(c.end_process(&a, Origin::Human, other.pid, other.start));
    assert!(why.contains("not a process of this session"), "{why}");
    let why = refused(c.end_process(&a, Origin::Human, std::process::id(), 1));
    assert!(why.contains("another process") || why.contains("not a process"), "{why}");
    let why = refused(c.end_process(&a, Origin::Human, own.pid, own.start + 1));
    assert!(why.contains("another process"), "a reused pid has another start time: {why}");
    let why = refused(c.end_process(&a, Origin::Human, 0, 0));
    assert!(why.contains("not a process id"), "{why}");
    let why = refused(c.end_process("no-such", Origin::Human, own.pid, own.start));
    assert!(why.contains("no such session"), "{why}");
    for p in [own.pid, other.pid, top, d.id()] {
        assert!(alive(p), "{p} was not touched");
    }

    let o = Client::connect(&ep, Role::Observe, "test-observer").unwrap();
    let why = refused(o.end_process(&a, Origin::Human, own.pid, own.start));
    assert!(why.starts_with("denied: EndProcess as Observe"), "{why}");
    let mut remote_observe = bridged(&ep, Role::Observe);
    write_msg(
        &mut remote_observe,
        &ClientMsg::EndProcess { req: 1, session: a.clone(), origin: Origin::Human, pid: own.pid, start: own.start },
    )
    .unwrap();
    write_msg(&mut remote_observe, &ClientMsg::Sync).unwrap();
    let mut denied = false;
    loop {
        match read_msg::<DaemonMsg>(&mut remote_observe).unwrap() {
            DaemonMsg::Denied { .. } => denied = true,
            DaemonMsg::ProcessEnd { .. } => panic!("an observer ended a process"),
            DaemonMsg::Synced => break,
            _ => {}
        }
    }
    assert!(denied && alive(own.pid));

    let log = std::fs::read_to_string(dir.join("state").join("events.log")).unwrap_or_default();
    assert!(
        !log.contains("sleep 75") && !log.contains("sh -c") && !log.contains("-n 75") && !log.contains("ping 127"),
        "no command line in the event log:\n{log}"
    );
    haetty_testkit::remove_dir_all(&dir);
}

#[cfg(target_os = "linux")]
fn ignoring_term(flag: &Path) -> haetty_proto::wire::CreateSpec {
    let script = format!("trap '' TERM; : > '{}'; while :; do sleep 1; done", flag.display());
    spec("sh", &["-c", &format!("sh -c \"{}\" & wait", script.replace('"', "\\\""))])
}

#[test]
fn a_second_request_within_five_seconds_kills_what_ignored_the_first_and_a_plain_child_ends_at_once() {
    let dir = haetty_testkit::run_dir("procs-end");
    let ep = endpoint(&dir, "procs-end");
    let _d = daemon(&dir, &ep);
    let c = connect(&ep, "test-control");
    let plain = c.create(plain_child("781")).unwrap();

    #[cfg(target_os = "linux")]
    {
        let flag = dir.join("trapped");
        let stubborn = c.create(ignoring_term(&flag)).unwrap();
        let end = Instant::now() + Duration::from_secs(30);
        while !flag.exists() && Instant::now() < end {
            std::thread::sleep(Duration::from_millis(20));
        }
        assert!(flag.exists(), "the child has set its trap");
        let (top, rows) = rows_until(&c, &stubborn, |r| r.iter().filter(|r| r.name == "sh").count() >= 2);
        let inner = rows.iter().find(|r| r.ppid == top && r.name == "sh").expect("the inner shell").clone();

        assert_eq!(c.end_process(&stubborn, Origin::Human, inner.pid, inner.start).unwrap(), Ok(EndSignal::Term));
        std::thread::sleep(Duration::from_millis(500));
        assert!(alive(inner.pid), "it ignores SIGTERM");
        assert_eq!(c.end_process(&stubborn, Origin::Human, inner.pid, inner.start).unwrap(), Ok(EndSignal::Kill));
        assert!(gone(inner.pid), "SIGKILL ends it");
    }

    let (_, rows) = rows_until(&c, &plain, |r| sleeping(r, "781").is_some());
    let sleeper = sleeping(&rows, "781").unwrap();
    let want_sig = if cfg!(windows) { EndSignal::Kill } else { EndSignal::Term };
    assert_eq!(c.end_process(&plain, Origin::Human, sleeper.pid, sleeper.start).unwrap(), Ok(want_sig));
    assert!(gone(sleeper.pid), "ending a plain child stops it");
    let again = c.end_process(&plain, Origin::Human, sleeper.pid, sleeper.start).unwrap();
    assert!(again.is_err(), "a process that is gone is not signalled: {again:?}");

    let log = std::fs::read_to_string(dir.join("state").join("events.log")).unwrap_or_default();
    assert!(log.contains("process_end") && log.contains("result=kill"), "{log}");
    #[cfg(target_os = "linux")]
    assert!(log.contains("result=term"), "{log}");
    haetty_testkit::remove_dir_all(&dir);
}

fn ps(dir: &Path, ep: &haetty_proto::paths::Endpoint, args: &[&str]) -> (Option<i32>, String, String) {
    let mut cmd = std::process::Command::new(bin());
    cmd.arg("ps")
        .args(args)
        .env("HAETTY_INSTANCE", "dev")
        .env("HAETTY_SOCKET", &ep.0)
        .env("HAETTY_STATE_DIR", dir.join("state"))
        .stdin(std::process::Stdio::null());
    #[cfg(unix)]
    cmd.env("XDG_RUNTIME_DIR", dir.join("rt"));
    let o = cmd.output().unwrap();
    (o.status.code(), String::from_utf8_lossy(&o.stdout).into_owned(), String::from_utf8_lossy(&o.stderr).into_owned())
}

#[test]
fn haetty_ps_prints_every_running_session_or_the_named_one_and_marks_what_left() {
    let dir = haetty_testkit::run_dir("procs-cli");
    let ep = endpoint(&dir, "procs-cli");
    let _d = daemon(&dir, &ep);
    let c = connect(&ep, "test-control");
    let a = c.create(tree_with_an_escaped_child("0")).unwrap();
    let b = c.create(tree_with_an_escaped_child("6")).unwrap();
    rows_until(&c, &a, |r| has_session_children(r, "0"));
    rows_until(&c, &b, |r| has_session_children(r, "6"));

    let (code, out, err) = ps(&dir, &ep, &[a.as_str()]);
    assert_eq!((code, err.as_str()), (Some(0), ""), "{out}");
    #[cfg(target_os = "linux")]
    {
        assert!(out.contains("* sleep 701") && out.contains("sleep 702") && !out.contains("sleep 76"), "{out}");
        assert!(out.contains("(the session's program)") && out.contains("left the session's process tree"), "{out}");
    }
    #[cfg(windows)]
    {
        assert!(out.contains("-n 702") && !out.contains("-n 762"), "{out}");
        assert!(out.contains("(the session's program)"), "{out}");
    }

    let (code, out, _) = ps(&dir, &ep, &["--json"]);
    assert_eq!(code, Some(0));
    let j = haetty_cc::json::Json::parse(&out).unwrap();
    let sessions = j.get("sessions").and_then(haetty_cc::json::Json::arr).unwrap();
    assert_eq!(sessions.len(), 2, "{out}");
    #[cfg(target_os = "linux")]
    assert!(out.contains(r#""command":"sleep 761""#) && out.contains(r#""left":true"#), "{out}");
    #[cfg(windows)]
    assert!(out.contains("-n 762") && out.contains(r#""left":false"#), "{out}");

    let (code, _, err) = ps(&dir, &ep, &["no-such-session"]);
    assert_eq!(code, Some(1));
    assert!(err.starts_with("haetty ps: no session no-such-session"), "{err}");
    let (code, _, err) = ps(&dir, &ep, &["--json", "x", "y"]);
    assert_eq!(code, Some(2));
    assert!(err.starts_with("usage: haetty ps"), "{err}");
    haetty_testkit::remove_dir_all(&dir);
}
