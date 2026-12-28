mod common;

use std::io::ErrorKind;
use std::time::{Duration, Instant};

use common::*;
use haetty_proto::wire::{ClientMsg, DaemonMsg, LogEvent, Origin, Secret};
use haetty_proto::{Client, ObserverClient, Role};

fn marked(marker: &str, input: &std::path::Path) -> haetty_proto::wire::CreateSpec {
    #[cfg(unix)]
    {
        spec("sh", &["-c", &format!("echo {marker}; cat > '{}'", input.display())])
    }
    #[cfg(windows)]
    {
        let f = input.display().to_string().replace('\'', "''");
        let s = format!(
            "[IO.File]::WriteAllText('{f}', ''); Write-Output '{marker}'; \
             while ($true) {{ $k = [Console]::ReadKey($true); [IO.File]::AppendAllText('{f}', [string]$k.KeyChar) }}"
        );
        let ps = haetty_testkit::fake::powershell().to_string_lossy().into_owned();
        spec(&ps, &["-NoProfile", "-NonInteractive", "-Command", &s])
    }
}

fn wait_screen(o: &mut ObserverClient, id: &str, needle: &str) -> String {
    let end = Instant::now() + Duration::from_secs(10);
    loop {
        let v = o.screen(id).expect("screen of an observable session");
        if v.text.0.contains(needle) || Instant::now() > end {
            return v.text.0;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
}

fn cli(dir: &std::path::Path, ep: &haetty_proto::paths::Endpoint) -> std::process::Command {
    let mut c = std::process::Command::new(bin());
    c.env("HAETTY_INSTANCE", "dev").env("HAETTY_SOCKET", &ep.0).env("HAETTY_STATE_DIR", dir.join("state"));
    #[cfg(unix)]
    c.env("XDG_RUNTIME_DIR", dir.join("rt"));
    c.stdin(std::process::Stdio::null());
    c
}

fn kinds(ev: &[LogEvent]) -> Vec<String> {
    ev.iter()
        .map(|e| {
            format!(
                "{}:{}:{}",
                e.session,
                e.kind,
                e.fields.iter().map(|(k, v)| format!("{k}={v}")).collect::<Vec<_>>().join(",")
            )
        })
        .collect()
}

#[test]
fn observe_only_interface() {
    let dir = haetty_testkit::run_dir("observe");
    let ep = endpoint(&dir, "observe");
    let mut d = daemon(&dir, &ep);
    let c = connect(&ep, "test-control");
    let a_in = dir.join("a-input.txt");
    let b_in = dir.join("b-input.txt");
    let a = c.create(marked("hidden-a", &a_in)).unwrap();
    let b = c.create(marked("shown-b", &b_in)).unwrap();
    c.set_observable(&b, true).unwrap();
    assert!(c.sync(Duration::from_secs(5)));
    haetty_testkit::wait_until("both programs to open their input files", Duration::from_secs(30), || {
        a_in.exists() && b_in.exists()
    });

    let mut o = ObserverClient::connect(&ep, "test-observer").unwrap();
    let e = o.screen(&a).unwrap_err();
    assert_eq!(e.kind(), ErrorKind::PermissionDenied, "{e}");
    assert!(wait_screen(&mut o, &b, "shown-b").contains("shown-b"));
    let v = o.screen(&b).unwrap();
    assert_eq!((v.id.as_str(), v.claude.is_none()), (b.as_str(), true));
    let list = o.sessions().unwrap();
    let flag = |id: &str| list.iter().find(|s| s.id == id).map(|s| s.observable);
    assert_eq!((flag(&a), flag(&b)), (Some(false), Some(true)));

    let out = cli(&dir, &ep).args(["screen", "--json", &a]).output().unwrap();
    assert_eq!(out.status.code(), Some(3), "{out:?}");
    assert!(String::from_utf8_lossy(&out.stderr).contains("is not observable"), "{out:?}");
    let out = cli(&dir, &ep).args(["screen", "--json", &b]).output().unwrap();
    let j = String::from_utf8_lossy(&out.stdout).into_owned();
    assert!(out.status.success() && j.contains(&format!(r#"{{"id":"{b}""#)) && j.contains("shown-b"), "{out:?}");
    assert!(j.contains(r#""state":"running""#) && j.contains(r#""claude":null"#), "{j}");
    let out = cli(&dir, &ep).args(["events", "--json"]).output().unwrap();
    let lines: Vec<String> = String::from_utf8_lossy(&out.stdout).lines().map(str::to_string).collect();
    assert!(out.status.success() && !lines.is_empty(), "{out:?}");
    assert!(lines.iter().all(|l| l.contains(&format!(r#""session":"{b}""#))), "{lines:?}");
    assert!(
        lines[0].contains(r#""kind":"observe","session":"#) && lines[0].contains(r#""fields":{"on":"1"}"#),
        "{lines:?}"
    );

    let (ev, cursor) = o.events(0).unwrap();
    assert!(!ev.is_empty() && ev.iter().all(|e| e.session == b), "{:?}", kinds(&ev));
    assert_eq!(kinds(&ev[..1]), [format!("{b}:observe:on=1")], "B's creation came before it was allowed");
    assert!(cursor >= ev.last().unwrap().seq);

    let raw = Client::connect(&ep, Role::Observe, "test-raw-observer").unwrap();
    let tries = [
        ClientMsg::Paste { session: b.clone(), origin: Origin::Human, text: Secret("typed-by-observer\n".into()) },
        ClientMsg::Write { session: b.clone(), origin: Origin::Human, bytes: Secret(b"written\n".to_vec()) },
        ClientMsg::Close { session: b.clone() },
        ClientMsg::SetObservable { session: a.clone(), on: true },
    ];
    for m in &tries {
        raw.send(m).unwrap();
        match raw.next_reply(Duration::from_secs(5)) {
            Some(DaemonMsg::Denied { what }) => assert!(what.contains("as Observe"), "{what}"),
            other => panic!("{m:?}: expected Denied, got {other:?}"),
        }
    }
    c.send(&ClientMsg::GetScreen { session: b.clone() }).unwrap();
    assert!(matches!(c.next_reply(Duration::from_secs(5)), Some(DaemonMsg::Denied { .. })));
    std::thread::sleep(Duration::from_millis(500));
    assert_eq!(std::fs::read_to_string(&b_in).unwrap(), "", "nothing reached the program");
    assert!(o.screen(&a).is_err(), "A is still not observable");

    let (tx, rx) = std::sync::mpsc::channel();
    let ep2 = ep.clone();
    let follower = std::thread::spawn(move || {
        let mut f = ObserverClient::connect(&ep2, "test-follower").unwrap();
        f.follow(cursor, |e| {
            tx.send(e.clone()).unwrap();
            !(e.kind == "observe" && e.fields.iter().any(|(k, v)| k == "on" && v == "1"))
        })
    });
    let mut fcli = cli(&dir, &ep)
        .args(["events", "--follow", "--json", "--since", &cursor.to_string()])
        .stdout(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    let stdout = fcli.stdout.take().unwrap();
    let (ltx, lrx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        use std::io::BufRead;
        for l in std::io::BufReader::new(stdout).lines().map_while(Result::ok) {
            let _ = ltx.send(l);
        }
    });
    std::thread::sleep(Duration::from_millis(500));
    c.set_observable(&b, false).unwrap();
    c.close(&a).unwrap();
    c.close(&b).unwrap();
    let dd = c.create(marked("shown-d", &dir.join("d-input.txt"))).unwrap();
    c.set_observable(&dd, true).unwrap();
    follower.join().unwrap().unwrap();
    let got: Vec<LogEvent> = rx.try_iter().collect();
    assert_eq!(kinds(&got), [format!("{b}:observe:on=0"), format!("{dd}:observe:on=1")]);
    let mut followed = vec![];
    let end = Instant::now() + Duration::from_secs(30);
    while followed.len() < 2 && Instant::now() < end {
        if let Ok(l) = lrx.recv_timeout(Duration::from_millis(200)) {
            followed.push(l);
        }
    }
    fcli.kill().unwrap();
    fcli.wait().unwrap();
    assert_eq!(followed.len(), 2, "{followed:?}");
    assert!(followed[0].contains(&format!(r#""session":"{b}","fields":{{"on":"0"}}"#)), "{followed:?}");
    assert!(followed[1].contains(&format!(r#""session":"{dd}","fields":{{"on":"1"}}"#)), "{followed:?}");

    let (after, cursor2) = o.events(cursor).unwrap();
    assert_eq!(kinds(&after), kinds(&got));
    assert!(o.events(cursor2).unwrap().0.is_empty());

    drop(o);
    drop(raw);
    drop(c);
    d.kill().unwrap();
    d.wait().unwrap();
    let mut d2 = daemon(&dir, &ep);
    let c2 = connect(&ep, "test-control-2");
    let e2 = c2.create(marked("shown-e", &dir.join("e-input.txt"))).unwrap();
    c2.set_observable(&e2, true).unwrap();
    assert!(c2.sync(Duration::from_secs(5)));
    let mut o2 = ObserverClient::connect(&ep, "test-observer-2").unwrap();
    let (all, _) = o2.events(0).unwrap();
    assert!(all.iter().all(|e| e.session == e2), "only the new run's allowed session: {:?}", kinds(&all));
    let (since, _) = o2.events(cursor2).unwrap();
    assert!(since.iter().all(|e| e.seq > cursor2 && e.session == e2) && !since.is_empty(), "{:?}", kinds(&since));
    assert!(wait_screen(&mut o2, &e2, "shown-e").contains("shown-e"));
    drop(o2);
    drop(c2);
    d2.kill().unwrap();
    d2.wait().unwrap();
    haetty_testkit::remove_dir_all(&dir);
}

#[test]
fn an_observer_sees_a_hidden_session_only_as_its_id() {
    let dir = haetty_testkit::run_dir("observe-list");
    let ep = endpoint(&dir, "observe-list");
    let mut d = daemon(&dir, &ep);
    let c = connect(&ep, "test-control");
    let folder = dir.join("hidden folder");
    std::fs::create_dir_all(&folder).unwrap();
    let mut s = marked("hidden-arguments", &dir.join("a-input.txt"));
    s.cwd = Some(folder.to_string_lossy().into_owned());
    let hidden = c.create(s).unwrap();
    let shown = c.create(marked("shown", &dir.join("b-input.txt"))).unwrap();
    c.set_observable(&shown, true).unwrap();
    assert!(c.sync(Duration::from_secs(5)));

    let mut o = ObserverClient::connect(&ep, "test-observer").unwrap();
    assert_eq!(o.screen(&hidden).unwrap_err().kind(), ErrorKind::PermissionDenied);
    let list = o.sessions().unwrap();
    let ids: Vec<&str> = list.iter().map(|s| s.id.as_str()).collect();
    assert!(ids.contains(&hidden.as_str()) && ids.contains(&shown.as_str()), "{ids:?}");
    let h = list.iter().find(|s| s.id == hidden).unwrap();
    assert!(!h.observable);
    assert!(h.program.is_empty() && h.args.is_empty() && h.cwd.is_empty() && h.title.is_empty(), "{h:?}");
    assert!(h.pty.is_empty() && h.pid.is_none() && h.claude_session.is_empty() && h.report.is_none(), "{h:?}");
    assert!(!format!("{list:?}").contains("hidden"), "nothing of the hidden session but its id: {list:?}");
    let v = list.iter().find(|s| s.id == shown).unwrap();
    assert!(v.observable && !v.program.is_empty() && v.args.iter().any(|a| a.contains("shown")), "{v:?}");
    let seen: Vec<String> = o.observable_sessions().unwrap().into_iter().map(|s| s.id).collect();
    assert_eq!(seen, std::slice::from_ref(&shown));

    let full = c.list_sessions().unwrap();
    let h = full.iter().find(|s| s.id == hidden).unwrap();
    assert!(h.args.iter().any(|a| a.contains("hidden-arguments")) && h.cwd.contains("hidden folder"), "{h:?}");
    let local = Client::connect(&ep, Role::Observe, "status").unwrap();
    let h2 = local.list_sessions().unwrap().into_iter().find(|s| s.id == hidden).unwrap();
    assert!(h2.cwd.contains("hidden folder"), "the local commands keep the whole list: {h2:?}");

    drop(local);
    drop(o);
    common::close_sessions(&c);
    d.kill().unwrap();
    d.wait().unwrap();
    haetty_testkit::remove_dir_all(&dir);
}

fn bridged(
    ep: &haetty_proto::paths::Endpoint,
    role: Role,
    env: &[(&str, &str)],
) -> (haetty_proto::transport::Stream, DaemonMsg) {
    use haetty_proto::transport::{dial, Dial};
    use haetty_proto::wire::{read_msg, write_msg, Via, MAGIC, VERSION};
    let Dial::Connected(mut s) = dial(ep, Duration::from_secs(2)) else { panic!("no daemon") };
    let env = env.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect();
    let via = Via::Bridge { env: Secret(env) };
    write_msg(&mut s, &ClientMsg::Hello { magic: MAGIC, version: VERSION, role, name: "test-bridge".into(), via })
        .unwrap();
    let answer = read_msg::<DaemonMsg>(&mut s).unwrap();
    (s, answer)
}

fn next<T>(s: &mut haetty_proto::transport::Stream, mut pick: impl FnMut(DaemonMsg) -> Option<T>) -> T {
    loop {
        if let Some(t) = pick(haetty_proto::wire::read_msg::<DaemonMsg>(s).unwrap()) {
            return t;
        }
    }
}

#[test]
fn a_bridged_observer_sees_hidden_sessions_as_ids_and_a_bridged_session_gets_the_bridge_s_environment() {
    use haetty_proto::wire::write_msg;
    let dir = haetty_testkit::run_dir("observe-bridge");
    let ep = endpoint(&dir, "observe-bridge");
    let _d = daemon(&dir, &ep);
    let c = connect(&ep, "test-control");
    let folder = dir.join("hidden folder");
    std::fs::create_dir_all(&folder).unwrap();
    let mut s = marked("hidden-arguments", &dir.join("a-input.txt"));
    s.cwd = Some(folder.to_string_lossy().into_owned());
    let hidden = c.create(s).unwrap();
    let shown = c.create(marked("shown", &dir.join("b-input.txt"))).unwrap();
    c.set_observable(&shown, true).unwrap();
    assert!(c.sync(Duration::from_secs(5)));

    let (mut o, answer) = bridged(&ep, Role::Observe, &[]);
    assert!(matches!(answer, DaemonMsg::Welcome { .. }), "{answer:?}");
    write_msg(&mut o, &ClientMsg::ListSessions).unwrap();
    let list = next(&mut o, |m| if let DaemonMsg::Sessions(v) = m { Some(v) } else { None });
    let h = list.iter().find(|s| s.id == hidden).expect("the hidden session's id is listed");
    assert!(!h.observable && h.program.is_empty() && h.cwd.is_empty() && h.args.is_empty() && h.pid.is_none(), "{h:?}");
    assert!(!format!("{list:?}").contains("hidden"), "a bridged observer gets nothing of a hidden session but its id");
    let v = list.iter().find(|s| s.id == shown).unwrap();
    assert!(v.observable && v.args.iter().any(|a| a.contains("shown")), "{v:?}");
    for (req, query) in [
        (1, haetty_proto::query::Query::GetToolset { session: hidden.clone() }),
        (2, haetty_proto::query::Query::GetLessons { session: hidden.clone(), known: 0 }),
    ] {
        write_msg(&mut o, &ClientMsg::Query { req, query }).unwrap();
        let why = next(&mut o, |m| match m {
            DaemonMsg::Answer { req: r, answer: haetty_proto::query::Answer::Refused { why, .. } } if r == req => {
                Some(why)
            }
            DaemonMsg::Answer { answer, .. } => {
                panic!("a bridged observer was answered about a hidden session: {answer:?}")
            }
            _ => None,
        });
        assert_eq!(why, "not observable");
    }
    write_msg(&mut o, &ClientMsg::Query { req: 3, query: haetty_proto::query::Query::ListTasks }).unwrap();
    let tasks = next(&mut o, |m| match m {
        DaemonMsg::Answer { req: 3, answer: haetty_proto::query::Answer::Tasks(v) } => Some(v),
        _ => None,
    });
    assert!(tasks.is_empty(), "{tasks:?}");
    let local = Client::connect(&ep, Role::Observe, "status").unwrap();
    let h2 = local.list_sessions().unwrap().into_iter().find(|s| s.id == hidden).unwrap();
    assert!(h2.cwd.contains("hidden folder"), "a local Observe connection keeps the whole list: {h2:?}");

    let (_r, answer) = bridged(&ep, Role::Report, &[]);
    assert!(
        matches!(&answer, DaemonMsg::Refused { reason } if reason.contains("bridge")),
        "Report is never accepted through a bridge: {answer:?}"
    );

    {
        let out = dir.join("env.txt");
        #[cfg(unix)]
        let (path, mut spec) = (
            "/usr/bin:/bin".to_string(),
            spec(
                "sh",
                &["-c", &format!("echo \"L=${{HAETTY_TEST_LOCAL_ONLY:-none}} B=${{HAETTY_TEST_BRIDGE_ONLY:-none}}\" > '{}'; sleep 30", out.display())],
            ),
        );
        #[cfg(windows)]
        let (path, mut spec) = {
            assert!(!out.to_string_lossy().contains(' '), "{}", out.display());
            let line = format!(
                "set L=none& set B=none& (if defined HAETTY_TEST_LOCAL_ONLY set L=!HAETTY_TEST_LOCAL_ONLY!)& \
                 (if defined HAETTY_TEST_BRIDGE_ONLY set B=!HAETTY_TEST_BRIDGE_ONLY!)& echo L=!L! B=!B!>{}& \
                 ping -n 30 127.0.0.1 >nul",
                out.display()
            );
            (std::env::var("PATH").unwrap_or_default(), spec("cmd.exe", &["/d", "/v:on", "/c", &line]))
        };
        let (mut b, answer) =
            bridged(&ep, Role::Control, &[("HAETTY_TEST_BRIDGE_ONLY", "remote"), ("PATH", path.as_str())]);
        assert!(matches!(answer, DaemonMsg::Welcome { .. }), "{answer:?}");
        spec.env = vec![("HAETTY_TEST_LOCAL_ONLY".into(), "local".into())];
        write_msg(&mut b, &ClientMsg::Create { req: 7, spec }).unwrap();
        let id = next(&mut b, |m| match m {
            DaemonMsg::Created { req: 7, session } => Some(session),
            DaemonMsg::CreateFailed { error, .. } => panic!("{error}"),
            _ => None,
        });
        let end = Instant::now() + Duration::from_secs(30);
        while !std::fs::read_to_string(&out).is_ok_and(|t| t.ends_with('\n')) && Instant::now() < end {
            std::thread::sleep(Duration::from_millis(50));
        }
        assert_eq!(
            std::fs::read_to_string(&out).unwrap().trim(),
            "L=none B=remote",
            "a session made through a bridge has the bridge's environment, never the client's"
        );
        let _ = c.close(&id);
    }

    drop(local);
    drop(o);
    common::close_sessions(&c);
    haetty_testkit::remove_dir_all(&dir);
}

#[test]
fn a_task_connection_lists_nothing_and_an_observer_creates_and_starts_nothing() {
    let dir = haetty_testkit::run_dir("observe-task");
    let ep = endpoint(&dir, "observe-task");
    let mut d = daemon(&dir, &ep);
    let c = connect(&ep, "test-control");
    let hidden = c.create(marked("hidden-task-view", &dir.join("a-input.txt"))).unwrap();
    assert!(c.sync(Duration::from_secs(5)));

    let t = Client::connect(&ep, Role::Task, "bot").unwrap();
    assert_eq!(t.list_sessions().unwrap_err().kind(), ErrorKind::PermissionDenied, "a task connection lists nothing");
    assert!(!hidden.is_empty());

    let o = Client::connect(&ep, Role::Observe, "watch").unwrap();
    let held = c.create_held(marked("held-task", &dir.join("b-input.txt")), "bot").unwrap();
    for m in [
        ClientMsg::CreateHeld { req: 9, spec: marked("x", &dir.join("c.txt")), by: "bot".into() },
        ClientMsg::StartHeld { session: held.clone(), origin: Origin::Human },
    ] {
        o.send(&m).unwrap();
        assert!(matches!(o.next_reply(Duration::from_secs(3)), Some(DaemonMsg::Denied { .. })), "{m:?}");
    }
    assert!(!dir.join("b-input.txt").exists(), "the held program never ran");
    drop(t);
    common::close_sessions(&c);
    d.kill().unwrap();
    d.wait().unwrap();
    haetty_testkit::remove_dir_all(&dir);
}
