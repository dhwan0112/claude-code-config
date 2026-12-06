//! Instances (DESIGN.md §3.9): a stable and a `HAETTY_INSTANCE=dev` daemon
//! (the real `haetty` binary) run at the same time without touching each
//! other — separate sockets, state directories, sessions; ending one leaves
//! the other serving. On Windows the two daemons are two instances named
//! after this test process instead: the pipes of the stable instance and of
//! `dev` carry only the user's SID, so they are the person's own wherever the
//! folders point. Their names are compared here and never opened.

use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

use haetty_proto::paths::Endpoint;
use haetty_proto::wire::{CreateSpec, Grid};
use haetty_proto::{Client, Role};
use haetty_testkit::platform::{os, shell};

const BIN: &str = env!("CARGO_BIN_EXE_haetty");

struct Daemon(Child);

impl Drop for Daemon {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn daemon(instance: &str) -> Daemon {
    let mut c = Command::new(BIN);
    c.arg("daemon").stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
    if !instance.is_empty() {
        c.env("HAETTY_INSTANCE", instance);
    }
    Daemon(c.spawn().expect("start daemon"))
}

fn connect(ep: &Endpoint) -> Client {
    let end = Instant::now() + Duration::from_secs(10);
    loop {
        match Client::connect(ep, Role::Control, "test") {
            Ok(c) => return c,
            Err(e) => {
                assert!(Instant::now() < end, "daemon at {} did not come up: {e}", ep.0.display());
                std::thread::sleep(Duration::from_millis(30));
            }
        }
    }
}

fn spec() -> CreateSpec {
    let (program, args) =
        shell(os("echo instance=[$HAETTY_INSTANCE]; sleep 30", "\"instance=[$env:HAETTY_INSTANCE]\"; Start-Sleep 30"));
    CreateSpec {
        program,
        args,
        cwd: None,
        env: vec![],
        size: Grid { cols: 40, rows: 6, cell_width: 9, cell_height: 18 },
        scrollback_limit: 100_000,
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

fn screen_has(c: &Client, id: &str, text: &str) -> bool {
    let s = c.attach(id, None).unwrap();
    let end = Instant::now() + Duration::from_secs(10);
    while Instant::now() < end {
        let _ = s.events.recv_timeout(Duration::from_millis(100));
        if let Some(snap) = s.handle.snapshot() {
            if (0..snap.rows).any(|y| snap.row_text(y).contains(text)) {
                return true;
            }
        }
    }
    false
}

fn events(dir: &Path) -> String {
    std::fs::read_to_string(dir.join("events.log")).unwrap_or_default()
}

/// The two instances whose daemons run: the stable one and `dev`; on Windows two of this test process (module doc).
fn pair() -> [String; 2] {
    if cfg!(windows) {
        let pid = std::process::id();
        [format!("t{pid}a"), format!("t{pid}b")]
    } else {
        [String::new(), "dev".to_string()]
    }
}

/// Where `instance` listens and keeps its state, after checking every name it goes by against the folders under
/// `tmp`; nothing is opened. Its config folder is its own too: the settings panel writes only `config_dir()/config`.
fn names(tmp: &Path, instance: &str) -> (Endpoint, PathBuf) {
    if !instance.is_empty() {
        std::env::set_var("HAETTY_INSTANCE", instance);
    }
    let ep = Endpoint::default_for_user().unwrap();
    let (state, cfg) = (haetty_proto::paths::state_dir(), haetty_proto::paths::config_dir());
    let (title, app) = (haetty_proto::product::title_prefix(), haetty_proto::product::app_id());
    std::env::remove_var("HAETTY_INSTANCE");
    let (dir, mark, id) = if instance.is_empty() {
        ("haetty".to_string(), String::new(), "io.github.dhwan0112.haetty".to_string())
    } else {
        (format!("haetty-{instance}"), format!("[{instance}] "), format!("io.github.dhwan0112.haetty.{instance}"))
    };
    assert_eq!((state.clone(), cfg.clone()), (tmp.join("state").join(&dir), tmp.join("config").join(&dir)));
    #[cfg(unix)]
    assert_eq!(ep.0, tmp.join("rt").join(&dir).join("daemon.sock"));
    #[cfg(windows)]
    assert!(ep.0.to_string_lossy().starts_with(&format!(r"\\.\pipe\{dir}-S-1-")), "{}", ep.0.display());
    assert_eq!((title, app), (mark, id));
    haetty_testkit::check(&state);
    haetty_testkit::check(&cfg);
    (ep, state)
}

#[test]
fn stable_and_dev_instances_do_not_interfere() {
    // First, before HOME is pointed elsewhere: the guard takes the real home now.
    let tmp: PathBuf = haetty_testkit::run_dir("instances");
    // SAFETY of the env changes: this test binary has this one test; the
    // daemons inherit the same environment.
    for v in ["HAETTY_SOCKET", "HAETTY_STATE_DIR", "HAETTY_CONFIG_DIR", "HAETTY_INSTANCE", "HAETTY_LOG_FILE"] {
        std::env::remove_var(v);
    }
    #[cfg(unix)]
    {
        std::fs::create_dir_all(tmp.join("rt")).unwrap();
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(tmp.join("rt"), std::fs::Permissions::from_mode(0o700)).unwrap();
        std::env::set_var("XDG_RUNTIME_DIR", tmp.join("rt"));
        std::env::set_var("XDG_STATE_HOME", tmp.join("state"));
        std::env::set_var("XDG_CONFIG_HOME", tmp.join("config"));
        std::env::set_var("HOME", &tmp);
    }
    #[cfg(windows)]
    {
        std::env::set_var("LOCALAPPDATA", tmp.join("state"));
        std::env::set_var("APPDATA", tmp.join("config"));
        std::env::set_var("USERPROFILE", &tmp);
    }

    #[cfg(windows)]
    for known in ["", "dev"] {
        names(&tmp, known);
    }
    let [one, two] = pair();
    let (first_ep, first_state) = names(&tmp, &one);
    let (second_ep, second_state) = names(&tmp, &two);

    let first_d = daemon(&one);
    let second_d = daemon(&two);
    let first = connect(&first_ep);
    let second = connect(&second_ep);
    assert_ne!(first.daemon_pid, second.daemon_pid, "two daemons");
    let a = first.create(spec()).unwrap();
    let b = second.create(spec()).unwrap();
    // Each daemon has only its own session; children know their instance.
    let ids = |c: &Client| c.list_sessions().unwrap().into_iter().map(|s| s.id).collect::<Vec<_>>();
    assert_eq!(ids(&first), vec![a.clone()]);
    assert_eq!(ids(&second), vec![b.clone()]);
    assert!(screen_has(&first, &a, &format!("instance=[{one}]")));
    assert!(screen_has(&second, &b, &format!("instance=[{two}]")));
    // `status` follows HAETTY_INSTANCE.
    let out = Command::new(BIN).args(["status", "--json"]).env("HAETTY_INSTANCE", &two).output().unwrap();
    let json = String::from_utf8_lossy(&out.stdout);
    assert!(json.contains(&b) && !json.contains(&a), "{json}");
    // Separate event logs.
    let (e1, e2) = (events(&first_state), events(&second_state));
    assert!(e1.contains(&a) && !e1.contains(&b), "the first instance's log: {e1}");
    assert!(e2.contains(&b) && !e2.contains(&a), "the second instance's log: {e2}");
    drop(second_d);
    std::thread::sleep(Duration::from_millis(200));
    assert_eq!(ids(&first), vec![a.clone()]);
    first.close(&a).unwrap();
    assert!(first.sync(Duration::from_secs(5)));
    drop(first_d);
    haetty_testkit::remove_dir_all(&tmp);
}
