mod common;

use std::time::{Duration, Instant, SystemTime};

use common::{connect, daemon, endpoint, held_children, spec};
use haetty_testkit::held::Held;

#[cfg(unix)]
fn session(dir: &std::path::Path) -> (String, Vec<String>, std::path::PathBuf) {
    let gpid = dir.join("grandchild.pid");
    let script = format!("sleep 600 & echo $! > '{}'; wait", gpid.display());
    ("sh".into(), vec!["-c".into(), script], gpid)
}

#[cfg(windows)]
fn session(dir: &std::path::Path) -> (String, Vec<String>, std::path::PathBuf) {
    ("cmd.exe".into(), vec!["/c".into(), "ping -n 600 127.0.0.1 > nul".into()], dir.join("unused"))
}

fn grandchild(child: u32, _gpid: &std::path::Path) -> Held {
    let end = Instant::now() + Duration::from_secs(10);
    loop {
        #[cfg(unix)]
        if let Ok(s) = std::fs::read_to_string(_gpid) {
            if s.ends_with('\n') {
                return Held::of(s.trim().parse().unwrap(), SystemTime::now()).unwrap();
            }
        }
        #[cfg(windows)]
        if let Some(p) = held_children(child).into_iter().next() {
            return p;
        }
        let _ = child;
        assert!(Instant::now() < end, "the grandchild did not start");
        std::thread::sleep(Duration::from_millis(50));
    }
}

#[test]
fn a_killed_daemon_is_noticed_and_leaves_no_orphans() {
    let dir = haetty_testkit::run_dir("daemoncrash");
    let ep = endpoint(&dir, "daemoncrash");
    let mut d = daemon(&dir, &ep);
    let client = connect(&ep, "crash-test");
    assert_eq!(client.daemon_pid, d.id());
    let (prog, args, gpid) = session(&dir);
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    let id = client.create(spec(&prog, &args)).unwrap();
    let s = client.attach(&id, None).unwrap();
    let asked = SystemTime::now();
    let child = client.list_sessions().unwrap()[0].pid.expect("child pid");
    let child = Held::of(child, asked).expect("the child runs");
    let grandchild = grandchild(child.pid(), &gpid);
    assert!(child.runs() && grandchild.runs());
    assert!(!client.is_lost());
    let started = held_children(d.id());

    d.kill().unwrap();
    let _ = d.wait();

    let end = Instant::now() + Duration::from_secs(30);
    let mut exited = false;
    while !exited {
        assert!(Instant::now() < end, "no Exited after the daemon died");
        if let Ok(haetty_core::SessionEvent::Exited(_)) = s.events.recv_timeout(Duration::from_millis(100)) {
            exited = true;
        }
    }
    assert!(client.is_lost(), "the client knows the daemon is gone");
    let end = Instant::now() + Duration::from_secs(30);
    let left =
        || -> Vec<u32> { started.iter().chain([&child, &grandchild]).filter(|p| p.runs()).map(Held::pid).collect() };
    while !left().is_empty() {
        let (child, grandchild) = (child.pid(), grandchild.pid());
        assert!(Instant::now() < end, "orphans still running: {:?} (child {child}, grandchild {grandchild})", left());
        std::thread::sleep(Duration::from_millis(100));
    }
    haetty_testkit::remove_dir_all(&dir);
}
