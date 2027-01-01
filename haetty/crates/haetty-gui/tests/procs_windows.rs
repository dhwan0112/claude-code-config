#![cfg(windows)]

mod common;

use std::path::Path;
use std::time::{Duration, Instant};

use common::*;
use haetty_proto::query::{Answer, ProcessRow, Query};
use haetty_proto::wire::{read_msg, write_msg, ClientMsg, DaemonMsg, EndSignal, Origin, Via, MAGIC, VERSION};
use haetty_proto::{Client, Role};
use haetty_testkit::held::Held;

const ASK: Duration = Duration::from_secs(10);

fn pinging(count: u32) -> haetty_proto::wire::CreateSpec {
    spec("cmd.exe", &["/d", "/c", &format!("ping -n {count} 127.0.0.1 > nul")])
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

fn ping_of(rows: &[ProcessRow], count: u32) -> Option<ProcessRow> {
    let arg = format!("-n {count} ");
    rows.iter()
        .find(|r| r.name.eq_ignore_ascii_case("ping.exe") && r.command.as_ref().is_some_and(|c| c.0.contains(&arg)))
        .cloned()
}

fn any_ping(rows: &[ProcessRow]) -> Option<ProcessRow> {
    rows.iter().find(|r| r.name.eq_ignore_ascii_case("ping.exe")).cloned()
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

fn held(row: &ProcessRow) -> Held {
    Held::started_at(row.pid, row.start).expect("the listed program runs")
}

fn events(dir: &Path) -> String {
    std::fs::read_to_string(dir.join("state").join("events.log")).unwrap_or_default()
}

#[test]
fn the_job_s_processes_are_listed_with_their_command_lines_and_other_sessions_are_not_mixed_in() {
    let dir = haetty_testkit::run_dir("procs-win-list");
    let ep = endpoint(&dir, "procs-win-list");
    let d = daemon(&dir, &ep);
    let c = connect(&ep, "test-control");
    let a = c.create(pinging(4711)).unwrap();
    let b = c.create(pinging(4721)).unwrap();
    let top_a = c.list_sessions().unwrap().iter().find(|s| s.id == a).and_then(|s| s.pid).unwrap();

    let (top, rows) = rows_until(&c, &a, |r| ping_of(r, 4711).is_some());
    assert_eq!(top, top_a);
    let child = ping_of(&rows, 4711).expect("the ping in the session's job, with its command line");
    assert!(!child.left, "{child:?}");
    assert!(child.command.as_ref().is_some_and(|c| c.0.contains("127.0.0.1")), "{child:?}");
    let first = rows.iter().find(|r| r.pid == top_a).expect("the session's first program is a row");
    assert!(first.name.eq_ignore_ascii_case("cmd.exe") && !first.left, "{first:?}");
    assert!(first.command.as_ref().is_some_and(|c| c.0.contains("ping -n 4711")), "{first:?}");
    assert!(rows.iter().all(|r| r.pid != d.id()), "the daemon is never listed");
    assert!(ping_of(&rows, 4721).is_none(), "another session's: {rows:?}");
    assert!(child.start > 0);

    let (_, rows_b) = rows_until(&c, &b, |r| ping_of(r, 4721).is_some());
    assert!(ping_of(&rows_b, 4711).is_none(), "{rows_b:?}");
    assert!(rows_b.iter().all(|r| !r.left), "nothing leaves a job on Windows: {rows_b:?}");
    haetty_testkit::remove_dir_all(&dir);
}

#[test]
fn a_command_line_longer_than_the_first_read_is_read_again_and_cut_at_4096_characters() {
    let dir = haetty_testkit::run_dir("procs-win-long");
    let ep = endpoint(&dir, "procs-win-long");
    let _d = daemon(&dir, &ep);
    let c = connect(&ep, "test-control");
    let tail = "a".repeat(6000);
    let line = format!("ping -n 4731 127.0.0.1 > nul & rem {tail}");
    let s = c.create(spec("cmd.exe", &["/d", "/c", &line])).unwrap();
    let (top, rows) = rows_until(&c, &s, |r| any_ping(r).is_some());
    let first = rows.iter().find(|r| r.pid == top).expect("the session's program");
    let command = first.command.as_ref().expect("its command line").0.clone();
    assert_eq!(command.chars().count(), 4096, "{}", &command[..80]);
    assert!(command.contains("ping -n 4731") && command.ends_with("aaaa"), "{}", &command[..80]);
    haetty_testkit::remove_dir_all(&dir);
}

#[test]
fn observe_gets_only_observable_sessions_and_no_command_line_and_a_bridge_changes_nothing_for_it() {
    let dir = haetty_testkit::run_dir("procs-win-observe");
    let ep = endpoint(&dir, "procs-win-observe");
    let _d = daemon(&dir, &ep);
    let c = connect(&ep, "test-control");
    let hidden = c.create(pinging(4732)).unwrap();
    let shown = c.create(pinging(4742)).unwrap();
    c.set_observable(&shown, true).unwrap();
    assert!(c.sync(Duration::from_secs(5)));
    rows_until(&c, &hidden, |r| ping_of(r, 4732).is_some());
    let (_, full) = rows_until(&c, &shown, |r| ping_of(r, 4742).is_some());
    assert!(full.iter().all(|r| r.command.is_some()), "Control reads every command line: {full:?}");

    let o = Client::connect(&ep, Role::Observe, "test-observer").unwrap();
    match answer(&o, &hidden) {
        Answer::Refused { why, .. } => assert_eq!(why, "not observable"),
        other => panic!("{other:?}"),
    }
    let Answer::Processes { rows, .. } = answer(&o, &shown) else { panic!("an observable session is answered") };
    assert!(any_ping(&rows).is_some(), "the child is listed for Observe too: {rows:?}");
    assert!(rows.iter().all(|r| r.command.is_none()), "Observe gets no command line");

    let mut remote_observe = bridged(&ep, Role::Observe);
    assert!(matches!(asked_over(&mut remote_observe, &hidden), Answer::Refused { .. }));
    let Answer::Processes { rows, .. } = asked_over(&mut remote_observe, &shown) else { panic!() };
    assert!(!rows.is_empty() && rows.iter().all(|r| r.command.is_none()), "no command line over a bridge for Observe");

    let mut remote_control = bridged(&ep, Role::Control);
    let Answer::Processes { rows, .. } = asked_over(&mut remote_control, &shown) else { panic!() };
    assert!(ping_of(&rows, 4742).is_some(), "the person's own window over a bridge reads them: {rows:?}");
    haetty_testkit::remove_dir_all(&dir);
}

#[test]
fn end_process_is_the_person_s_alone_and_the_daemon_checks_the_process_again() {
    let dir = haetty_testkit::run_dir("procs-win-refused");
    let ep = endpoint(&dir, "procs-win-refused");
    let d = daemon(&dir, &ep);
    let c = connect(&ep, "test-control");
    let a = c.create(pinging(4751)).unwrap();
    let b = c.create(pinging(4761)).unwrap();
    let (top, rows) = rows_until(&c, &a, |r| ping_of(r, 4751).is_some());
    let (_, rows_b) = rows_until(&c, &b, |r| ping_of(r, 4761).is_some());
    let own = ping_of(&rows, 4751).unwrap();
    let other = ping_of(&rows_b, 4761).unwrap();
    let top_row = rows.iter().find(|r| r.pid == top).unwrap().clone();
    let (held_own, held_other, held_top) = (held(&own), held(&other), held(&top_row));
    let refused = |r: std::io::Result<Result<EndSignal, String>>| match r {
        Ok(r) => r.unwrap_err(),
        Err(e) => e.to_string(),
    };

    let why = refused(c.end_process(&a, Origin::Program, own.pid, own.start));
    assert!(why.starts_with("denied: EndProcess from a program"), "{why}");
    assert!(held_own.runs());

    let why = refused(c.end_process(&a, Origin::Human, top, top_row.start));
    assert!(why.contains("own program"), "{why}");
    let why = refused(c.end_process(&a, Origin::Human, d.id(), 1));
    assert!(why.contains("daemon"), "{why}");
    let why = refused(c.end_process(&a, Origin::Human, other.pid, other.start));
    assert!(why.contains("not a process of this session"), "{why}");
    let why = refused(c.end_process(&a, Origin::Human, std::process::id(), 1));
    assert!(why.contains("not a process of this session"), "{why}");
    let why = refused(c.end_process(&a, Origin::Human, own.pid, own.start + 1));
    assert!(why.contains("another process"), "a reused pid has another start time: {why}");
    let why = refused(c.end_process(&a, Origin::Human, 0, 0));
    assert!(why.contains("not a process id"), "{why}");
    let why = refused(c.end_process("no-such", Origin::Human, own.pid, own.start));
    assert!(why.contains("no such session"), "{why}");
    for p in [&held_own, &held_other, &held_top] {
        assert!(p.runs(), "{} was not touched", p.pid());
    }
    assert!(alive(d.id()), "the daemon was not touched");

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
    assert!(denied && held_own.runs());

    let log = events(&dir);
    assert!(!log.contains("ping") && !log.contains("127.0.0.1"), "no command line in the event log:\n{log}");
    haetty_testkit::remove_dir_all(&dir);
}

#[test]
fn a_child_is_ended_at_once_and_a_process_that_is_gone_is_not_ended_again() {
    let dir = haetty_testkit::run_dir("procs-win-end");
    let ep = endpoint(&dir, "procs-win-end");
    let _d = daemon(&dir, &ep);
    let c = connect(&ep, "test-control");
    let s = c.create(pinging(4781)).unwrap();
    let (top, rows) = rows_until(&c, &s, |r| ping_of(r, 4781).is_some());
    let child = ping_of(&rows, 4781).unwrap();
    let (held_child, held_top) = (held(&child), held(rows.iter().find(|r| r.pid == top).unwrap()));

    assert_eq!(c.end_process(&s, Origin::Human, child.pid, child.start).unwrap(), Ok(EndSignal::Kill));
    assert!(held_child.ended_within(Duration::from_secs(30)), "TerminateProcess ends it");
    let again = c.end_process(&s, Origin::Human, child.pid, child.start).unwrap();
    assert!(again.is_err(), "a process that is gone is not ended: {again:?}");
    assert!(held_top.ended_within(Duration::from_secs(30)), "cmd ends after its ping");

    let log = events(&dir);
    assert!(log.contains("process_end") && log.contains("result=kill") && log.contains("result=refused"), "{log}");
    assert!(!log.contains("ping") && !log.contains("127.0.0.1"), "no command line in the event log:\n{log}");
    haetty_testkit::remove_dir_all(&dir);
}

fn ps(dir: &Path, ep: &haetty_proto::paths::Endpoint, args: &[&str]) -> (Option<i32>, String, String) {
    let o = std::process::Command::new(bin())
        .arg("ps")
        .args(args)
        .env("HAETTY_INSTANCE", "dev")
        .env("HAETTY_SOCKET", &ep.0)
        .env("HAETTY_STATE_DIR", dir.join("state"))
        .stdin(std::process::Stdio::null())
        .output()
        .unwrap();
    (o.status.code(), String::from_utf8_lossy(&o.stdout).into_owned(), String::from_utf8_lossy(&o.stderr).into_owned())
}

#[test]
fn haetty_ps_prints_every_running_session_or_the_named_one_with_command_lines() {
    let dir = haetty_testkit::run_dir("procs-win-cli");
    let ep = endpoint(&dir, "procs-win-cli");
    let _d = daemon(&dir, &ep);
    let c = connect(&ep, "test-control");
    let a = c.create(pinging(4701)).unwrap();
    let b = c.create(pinging(4766)).unwrap();
    rows_until(&c, &a, |r| ping_of(r, 4701).is_some());
    rows_until(&c, &b, |r| ping_of(r, 4766).is_some());

    let (code, out, err) = ps(&dir, &ep, &[a.as_str()]);
    assert_eq!((code, err.as_str()), (Some(0), ""), "{out}");
    assert!(out.contains("-n 4701 127.0.0.1") && !out.contains("4766"), "{out}");
    assert!(out.contains("(the session's program)") && !out.contains("left the session's process tree"), "{out}");

    let (code, out, _) = ps(&dir, &ep, &["--json"]);
    assert_eq!(code, Some(0));
    let j = haetty_cc::json::Json::parse(&out).unwrap();
    let sessions = j.get("sessions").and_then(haetty_cc::json::Json::arr).unwrap();
    assert_eq!(sessions.len(), 2, "{out}");
    assert!(out.contains("-n 4766 127.0.0.1") && !out.contains(r#""left":true"#), "{out}");

    let (code, _, err) = ps(&dir, &ep, &["no-such-session"]);
    assert_eq!(code, Some(1));
    assert!(err.starts_with("haetty ps: no session no-such-session"), "{err}");
    let (code, _, err) = ps(&dir, &ep, &["--json", "x", "y"]);
    assert_eq!(code, Some(2));
    assert!(err.starts_with("usage: haetty ps"), "{err}");
    haetty_testkit::remove_dir_all(&dir);
}
