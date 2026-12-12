//! Windows: remote tabs through a real sshd (design/14 §14.8–§14.9; `scripts/e2e/remote.sh`'s windowless part). The
//! remote is a second haetty instance on this machine behind the test sshd of `scripts\e2e\windows\sshd.ps1` (Git for
//! Windows' MSYS sshd on 127.0.0.1, a POSIX login shell); the link is the window's own [`Link`] with the command the
//! window makes ([`crate::remote::bridge_command`] through Windows' `ssh.exe` on a console without a window), and one
//! loop plays the window's part around it: the link's outcome and lines, an attached session's end on a lost
//! connection, the ping, the silence and the retries when they are due (`link_done`, `link_said`, the `Exited` branch,
//! `links_tick`).
//!
//! `scripts\e2e\windows\remote.ps1` owns the fixture and runs this test with the fixture's facts in
//! `HAETTY_TEST_REMOTE_*`; it does what the test asks for on its standard output (`CMD what`) and answers on the test's
//! standard input (`DONE what …`): dropping the connections, the listener down and up again, a connection frozen, the
//! host key changed and back, the login key refused and back. Each check the test passes is a `CHECK` line the script
//! counts. Without the fixture's facts: one SKIP line.

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use haetty_core::SessionEvent;
use haetty_proto::client::RemoteHandle;
use haetty_proto::paths::Endpoint;
use haetty_proto::wire::{CreateSpec, DaemonMsg, Grid, Origin, Role, SessionInfo, SessionState};
use haetty_proto::{Client, RemoteSession};

use super::{remote_spec, still_running, TabSpec};
use crate::bridges::{key_bytes, Connected, Link, State, LOST_LINE, PING_EVERY, SILENT};
use crate::config::{RemoteShell, SshHost};
use crate::tabsets::{self, SavedTab};

const SOON: Duration = Duration::from_secs(60);

struct Fixture {
    dir: PathBuf,
    host: String,
    locked: String,
    cmd_host: String,
    sid: String,
    passphrase: String,
    socket: Endpoint,
    bin: PathBuf,
    home: PathBuf,
    exe: PathBuf,
    log: PathBuf,
    ssh: PathBuf,
    replies: Receiver<String>,
}

impl Fixture {
    fn from_env() -> Option<Fixture> {
        let v = |k: &str| std::env::var_os(format!("HAETTY_TEST_REMOTE_{k}")).filter(|v| !v.is_empty());
        let p = |k: &str| v(k).map(PathBuf::from);
        let s = |k: &str| v(k).map(|x| x.to_string_lossy().into_owned());
        let (replies_to, replies) = channel();
        let f = Fixture {
            dir: p("DIR")?,
            host: s("HOST")?,
            locked: s("LOCKED")?,
            cmd_host: s("CMD_HOST")?,
            sid: s("SID")?,
            passphrase: s("PASSPHRASE")?,
            socket: Endpoint(p("SOCKET")?),
            bin: p("BIN")?,
            home: p("HOME")?,
            exe: p("EXE")?,
            log: p("LOG")?,
            ssh: p("SSH")?,
            replies,
        };
        std::thread::spawn(move || {
            for line in std::io::stdin().lines().map_while(Result::ok) {
                if replies_to.send(line).is_err() {
                    break;
                }
            }
        });
        Some(f)
    }

    /// Refuses unless every place the test writes or ssh reads lies in the test folder, and `ssh` on `PATH` is the one
    /// the script named.
    fn guard(&self) {
        let base = PathBuf::from(std::env::var_os("HAETTY_TEST_TMP").expect("HAETTY_TEST_TMP"));
        let config = crate::hosts::config_path().expect("an ssh config");
        let program_files = std::env::var_os("ProgramW6432").map(PathBuf::from).unwrap_or_default();
        for (what, p) in [
            ("the fixture", &self.dir),
            ("the remote bin", &self.bin),
            ("the remote home", &self.home),
            ("the ssh config", &config),
            ("ProgramW6432", &program_files),
        ] {
            assert!(p.starts_with(&base), "refusing: {what} {} is outside HAETTY_TEST_TMP", p.display());
        }
        let pipe = self.socket.0.to_string_lossy().to_lowercase();
        assert!(pipe.starts_with(r"\\.\pipe\haetty-test-"), "refusing: the remote's endpoint {pipe}");
        let first = std::env::split_paths(&std::env::var_os("PATH").unwrap_or_default())
            .map(|d| d.join("ssh.exe"))
            .find(|p| p.is_file())
            .expect("an ssh.exe on PATH");
        assert!(
            first.to_string_lossy().eq_ignore_ascii_case(&self.ssh.to_string_lossy()),
            "refusing: the ssh on PATH is {}, not {}",
            first.display(),
            self.ssh.display()
        );
    }

    fn ask(&self, what: &str) -> String {
        println!("CMD {what}");
        let end = Instant::now() + Duration::from_secs(120);
        loop {
            let left = end.saturating_duration_since(Instant::now());
            let line = self.replies.recv_timeout(left).unwrap_or_else(|_| panic!("remote.ps1 did not do {what}"));
            if let Some(rest) = line.strip_prefix(&format!("DONE {what}")) {
                return rest.trim().to_string();
            }
            assert!(!line.starts_with("FAILED "), "remote.ps1: {line}");
        }
    }

    fn connections(&self) -> usize {
        std::thread::sleep(Duration::from_millis(300));
        std::fs::read_to_string(&self.log).unwrap_or_default().matches("Connection from 127.0.0.1").count()
    }

    fn remote(&self) -> Client {
        Client::connect(&self.socket, Role::Control, "remote-side-check").expect("the remote daemon's own endpoint")
    }
}

fn check(what: &str) {
    println!("CHECK {what}");
}

/// A session as a remote tab creates it, with `program` and `args`.
fn tab_spec(program: &str, args: &[&str]) -> CreateSpec {
    CreateSpec {
        program: program.into(),
        args: args.iter().map(|a| a.to_string()).collect(),
        cwd: None,
        env: vec![],
        size: Grid { cols: 160, rows: 30, cell_width: 9, cell_height: 18 },
        scrollback_limit: 10_000,
        default_fg: [200, 200, 200],
        default_bg: [20, 20, 20],
        palette: vec![],
        cursor_color: None,
        claude_integration: true,
        shell_integration: true,
        ide_integration: false,
        program_status: false,
        engine: String::new(),
    }
}

/// What the window's `create_remote` makes of a remote tab's spec.
fn create_of(t: &TabSpec) -> CreateSpec {
    let args: Vec<&str> = t.args.iter().map(String::as_str).collect();
    CreateSpec { cwd: t.cwd.clone(), ..tab_spec(&t.program, &args) }
}

fn screen(s: &RemoteSession) -> String {
    s.handle.snapshot().map(|snap| snap.text()).unwrap_or_default()
}

fn typed(s: &RemoteSession, line: &str) {
    typed_on(&s.handle, line);
}

fn typed_on(h: &RemoteHandle, line: &str) {
    h.write(Origin::Human, format!("{line}\r").into_bytes());
}

fn wait_screen(s: &RemoteSession, needle: &str) -> String {
    let end = Instant::now() + SOON;
    loop {
        let text = screen(s);
        if text.contains(needle) {
            return text;
        }
        assert!(Instant::now() < end, "{needle:?} not on the screen: {text}");
        std::thread::sleep(Duration::from_millis(100));
    }
}

fn ticks(text: &str) -> u64 {
    text.split(|c: char| !c.is_ascii_alphanumeric() && c != '-')
        .filter_map(|w| w.strip_prefix("tick-"))
        .filter_map(|n| n.parse().ok())
        .max()
        .unwrap_or(0)
}

/// A tab of the host: its session id there and, while it shows that session, the attached session.
struct Tab {
    id: String,
    known: bool,
    session: Option<RemoteSession>,
    /// The session's handle while it was attached the last time.
    before: Option<RemoteHandle>,
}

/// The window's part around one host's [`Link`].
struct Window {
    link: Link,
    command: Box<dyn Fn() -> Command>,
    lines: Arc<Mutex<Vec<(u64, String, bool)>>>,
    read: usize,
    done: Sender<(u64, Connected)>,
    outcome: Receiver<(u64, Connected)>,
    attempts: usize,
    tabs: Vec<Tab>,
}

impl Window {
    fn new(host: &str, set: SshHost) -> Window {
        let (done, outcome) = channel();
        let h = host.to_string();
        let command = Box::new(move || {
            let rc = crate::hosts::resolve(&h).is_some_and(|r| r.remote_command);
            crate::remote::bridge_command(&h, &set, false, rc).expect("a bridge command")
        });
        Window {
            link: Link::new(host),
            command,
            lines: Arc::new(Mutex::new(vec![])),
            read: 0,
            done,
            outcome,
            attempts: 0,
            tabs: vec![],
        }
    }

    fn connect(&mut self) {
        let done = self.done.clone();
        let lines = self.lines.clone();
        self.link.start(
            (self.command)(),
            move |gen, r| {
                let _ = done.send((gen, r));
            },
            move |gen, text, open| lines.lock().unwrap().push((gen, text, open)),
        );
        self.attempts += 1;
    }

    /// One turn of the window's loop; the remote daemon's sessions when the link came up in it.
    fn turn(&mut self) -> Option<Vec<SessionInfo>> {
        let now = Instant::now();
        let said: Vec<(u64, String, bool)> = self.lines.lock().unwrap()[self.read..].to_vec();
        self.read += said.len();
        for (gen, text, open) in said {
            if gen == self.link.gen {
                self.link.prompt = text;
                self.link.open = open;
            }
        }
        let mut up = None;
        while let Ok((gen, r)) = self.outcome.try_recv() {
            if gen != self.link.gen {
                continue;
            }
            match r.0 {
                Ok((client, live)) => {
                    self.link.connected(client);
                    up = Some(live);
                }
                Err(e) => self.link.failed(&e, now),
            }
        }
        let mut ended = false;
        for t in &self.tabs {
            if let Some(s) = &t.session {
                while let Ok(ev) = s.events.try_recv() {
                    ended |= matches!(ev, SessionEvent::Exited(_));
                }
            }
        }
        let gone = self.link.client.as_ref().is_none_or(|c| c.is_lost());
        if (ended && gone) || self.link.tick(now) {
            if matches!(self.link.state, State::Up) {
                self.link.lost(now);
            }
            for t in &mut self.tabs {
                if let Some(s) = t.session.take() {
                    t.before = Some(s.handle.clone());
                }
            }
        }
        let wanted = self.tabs.iter().any(|t| t.session.is_none());
        if self.link.due(now) && wanted {
            self.connect();
        }
        up
    }

    /// Turns the loop until `done` says so or `limit` is over; false then.
    fn until(&mut self, limit: Duration, mut done: impl FnMut(&mut Window, Option<Vec<SessionInfo>>) -> bool) -> bool {
        let end = Instant::now() + limit;
        while Instant::now() < end {
            let up = self.turn();
            if done(self, up) {
                return true;
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        false
    }

    fn up_within(&mut self, limit: Duration) -> Vec<SessionInfo> {
        let mut live = None;
        let came = self.until(limit, |_, up| {
            live = up;
            live.is_some()
        });
        assert!(
            came,
            "{}: not connected within {limit:?}: {:?} {:?}",
            self.link.host,
            self.link.state,
            self.link.line()
        );
        live.unwrap()
    }

    /// The window's `realize`: each tab without its session attaches its own again when it still runs there.
    fn realize(&mut self, live: &[SessionInfo]) -> Vec<bool> {
        let client = self.link.up().expect("up");
        let mut again = vec![];
        for t in &mut self.tabs {
            let running = still_running(t.known, &t.id, live);
            again.push(running);
            if running {
                t.session = Some(client.attach(&t.id, None).expect("attach"));
            }
        }
        again
    }

    fn client(&self) -> &Client {
        self.link.up().expect("the link is up")
    }
}

fn place(f: &Fixture) {
    let to = f.bin.join("haetty.exe");
    if std::fs::hard_link(&f.exe, &to).is_err() {
        std::fs::copy(&f.exe, &to).unwrap();
    }
}

fn session_of<'a>(live: &'a [SessionInfo], id: &str) -> Option<&'a SessionInfo> {
    live.iter().find(|s| s.id == id)
}

#[test]
fn remote_tabs_through_the_test_sshd() {
    let Some(f) = Fixture::from_env() else {
        println!("SKIP remote_tabs_through_the_test_sshd: no test sshd (scripts\\e2e\\windows\\remote.ps1 runs it)");
        return;
    };
    f.guard();
    place(&f);
    let daemon = SshHost { daemon: true, ..SshHost::default() };
    println!("INFO ssh: {}", f.ssh.display());

    let mut w = Window::new(&f.host, daemon.clone());
    w.tabs.push(Tab { id: String::new(), known: false, session: None, before: None });
    w.connect();
    let live = w.up_within(SOON);
    let remote_pid = w.client().daemon_pid;
    let before = live.len();
    assert!(remote_pid != std::process::id());
    check(&format!(
        "the window's link to {} (ssh-host daemon = yes) connected through {}: the remote daemon (pid {remote_pid}), {before} session(s)",
        f.host,
        f.ssh.display()
    ));

    let posix = remote_spec(&daemon, false);
    match w.client().create(create_of(&posix)) {
        Err(e) => println!(
            "MEASURED a remote tab's own program ({} {:?}) on this Windows remote: Create refused: {e}",
            posix.program, posix.args
        ),
        Ok(id) => {
            let s = w.client().attach(&id, None).unwrap();
            let end = Instant::now() + Duration::from_secs(5);
            let mut exited = None;
            while exited.is_none() && Instant::now() < end {
                if let Ok(SessionEvent::Exited(x)) = s.events.recv_timeout(Duration::from_millis(100)) {
                    exited = Some(x);
                }
            }
            println!(
                "MEASURED a remote tab's own program ({} {:?}) on this Windows remote: session {id}, ended within 5 s: {exited:?}, screen: {:?}",
                posix.program,
                posix.args,
                screen(&s).trim()
            );
            let _ = w.client().close(&id);
        }
    }

    let place = f.home.join("my proj");
    std::fs::create_dir_all(&place).unwrap();
    let windows = SshHost { shell: RemoteShell::Cmd, dir: place.display().to_string(), ..daemon.clone() };
    let spec = remote_spec(&windows, false);
    let id = w.client().create(create_of(&spec)).expect("a cmd.exe session on the remote");
    let shell = w.client().attach(&id, None).unwrap();
    w.tabs[0] = Tab { id: id.clone(), known: true, session: None, before: None };
    wait_screen(&shell, ">");
    typed(&shell, "echo T=%TERM_PROGRAM% H=%USERPROFILE% L=%HAETTY_TEST_REMOTE_LOCAL_ONLY%");
    let home = f.home.display().to_string();
    wait_screen(&shell, &format!("T=haetty H={home} L=%HAETTY_TEST_REMOTE_LOCAL_ONLY%"));
    typed(&shell, "echo D=%CD%");
    let end = Instant::now() + SOON;
    let folder = loop {
        let text = screen(&shell);
        if let Some(l) = text.lines().map(str::trim).find(|l| l.starts_with("D=") && !l.contains('%')) {
            break l["D=".len()..].to_string();
        }
        assert!(Instant::now() < end, "no folder on the screen: {text}");
        std::thread::sleep(Duration::from_millis(100));
    };
    assert_eq!(Path::new(&folder), place.as_path(), "the tab starts in ssh-host.NAME.dir on the remote side");
    check(&format!(
        "a remote tab of a host with ssh-host.NAME.shell = cmd ({} {:?}): typed keys reach it, its screen comes back; its environment is the remote login's (USERPROFILE the remote home, no variable of this side), its folder ssh-host.NAME.dir on the remote side ({})",
        spec.program,
        spec.args,
        folder.replace(&home, "<remote home>")
    ));
    w.tabs[0].session = Some(shell);

    let ps = remote_spec(&SshHost { shell: RemoteShell::PowerShell, ..windows.clone() }, false);
    let ps_id = w.client().create(create_of(&ps)).expect("a PowerShell session on the remote");
    let ps_tab = w.client().attach(&ps_id, None).unwrap();
    wait_screen(&ps_tab, "PS ");
    typed(&ps_tab, "'P=' + $env:TERM_PROGRAM + ' D=' + (Get-Location).Path");
    wait_screen(&ps_tab, &format!("P=haetty D={}", place.display()));
    let run = SshHost { command: "echo c-ran-%TERM_PROGRAM%& ping -n 30 127.0.0.1 >nul".into(), ..windows.clone() };
    let c = remote_spec(&run, true);
    let c_id = w.client().create(create_of(&c)).expect("the host's command on the remote");
    wait_screen(&w.client().attach(&c_id, None).unwrap(), "c-ran-haetty");
    check(&format!(
        "ssh-host.NAME.shell = powershell: {} {:?} starts in the folder; `c` with ssh-host.NAME.command on a cmd host: {} {:?} runs it there",
        ps.program, ps.args, c.program, c.args
    ));
    for gone in [ps_id, c_id] {
        let _ = w.client().close(&gone);
    }

    let ticker = w
        .client()
        .create(tab_spec(
            "cmd.exe",
            &["/d", "/c", "for /L %i in (1,1,100000) do @(echo tick-%i& ping -n 2 127.0.0.1 >nul)"],
        ))
        .unwrap();
    let attached = w.client().attach(&ticker, None).unwrap();
    w.tabs.push(Tab { id: ticker.clone(), known: true, session: Some(attached), before: None });
    wait_screen(w.tabs[1].session.as_ref().unwrap(), "tick-2");
    let rc = f.remote();
    let watched = rc.attach(&ticker, None).unwrap();
    let remote_program = session_of(&rc.list_sessions().unwrap(), &ticker).and_then(|s| s.pid).expect("its pid");

    let dropped = f.ask("drop");
    assert!(
        w.until(SOON, |w, _| matches!(w.link.state, State::Lost { .. })),
        "the drop was not seen: {:?}",
        w.link.state
    );
    assert_eq!(w.link.line().as_deref(), Some(LOST_LINE));
    check(&format!("the drop ({dropped}): the link is lost, its line `{LOST_LINE}`"));
    let t1 = ticks(&screen(&watched));
    let attempts = w.attempts;
    let old = w.tabs[0].before.clone().expect("the shell tab's session before the drop");
    typed_on(&old, &format!("echo marker-during-drop> \"{}\"", f.home.join("typed-during-drop.txt").display()));
    w.until(Duration::from_secs(4), |_, _| false);
    let t2 = ticks(&screen(&watched));
    let still = session_of(&rc.list_sessions().unwrap(), &ticker).map(|s| (s.state, s.pid));
    assert!(t2 > t1 && still == Some((SessionState::Running, Some(remote_program))), "{t1} {t2} {still:?}");
    check(&format!("during the drop the remote session and its program (pid {remote_program}) keep running: tick-{t1} then tick-{t2}, seen on the remote daemon itself"));
    let marker = f.home.join("typed-during-drop.txt");
    let retried = w.attempts - attempts;
    assert!(retried >= 1, "no retry while the listener was down");
    let up = f.ask("up");
    let live = w.up_within(SOON);
    let again = w.realize(&live);
    assert_eq!(again, [true, true], "both tabs found their sessions again");
    let shell = w.tabs[0].session.as_ref().unwrap();
    let text = wait_screen(shell, "T=haetty");
    assert!(!text.contains("marker-during-drop") && !marker.exists(), "a key typed during the drop arrived: {text}");
    typed(shell, "set /a 40000+2");
    wait_screen(shell, "40002");
    let n = w.client().list_sessions().unwrap().len();
    check(&format!("the listener back on the same port ({up}): the link came back by itself after {retried} retries, to the same sessions ({n} there, none new); the screen still holds its rows; the keys typed during the drop never arrived; typing works again"));

    let frozen = f.ask("freeze");
    let since = Instant::now();
    let mut heard = since;
    let silent = w.until(SILENT + PING_EVERY + Duration::from_secs(10), |w, _| {
        if let Some(c) = w.link.up() {
            heard = c.heard();
        }
        matches!(w.link.state, State::Lost { .. })
    });
    let (took, quiet) = (since.elapsed(), heard.elapsed());
    assert!(
        silent && quiet >= SILENT && took < SILENT + PING_EVERY + Duration::from_secs(5),
        "{silent} {took:?} {quiet:?}"
    );
    check(&format!(
        "a silent drop (the connection's sshd suspended, not closed: {frozen}): seen as lost {} s after the freeze, {} s after the last frame heard (the limit: {} s)",
        took.as_secs_f32().round(),
        quiet.as_secs_f32().round(),
        SILENT.as_secs()
    ));
    let ended = f.ask("thaw-end");
    let live = w.up_within(SOON);
    assert_eq!(w.realize(&live), [true, true]);
    check(&format!("after it ({ended}) the link came back to the same sessions"));

    let refusals: [(&str, &str, &str); 3] = [
        ("hostkey", "hostkey-back", "host key"),
        ("unauth", "auth", "login was refused"),
        ("old-haetty", "new-haetty", "(protocol "),
    ];
    for (make, undo, said) in refusals {
        if make == "old-haetty" {
            old_haetty(&f, true);
            f.ask("kick");
        } else {
            f.ask(make);
        }
        let stopped = w.until(SOON, |w, _| matches!(w.link.state, State::Stopped(_)));
        let line = w.link.line().unwrap_or_default();
        assert!(
            stopped && line.contains(said) && line.ends_with("· Enter to retry"),
            "{make}: {:?} {line}",
            w.link.state
        );
        let (a0, c0) = (w.attempts, f.connections());
        w.until(Duration::from_secs(20), |_, _| false);
        let c1 = f.connections();
        assert!(
            w.attempts == a0 && c1 == c0,
            "{make}: retried by itself: {a0} -> {} attempts, {c0} -> {c1} connections",
            w.attempts
        );
        if make == "old-haetty" {
            old_haetty(&f, false);
        } else {
            f.ask(undo);
        }
        w.link.retry_now();
        w.connect();
        let live = w.up_within(SOON);
        assert_eq!(w.realize(&live), [true, true]);
        check(&format!("{make}: the line says `{line}`, no retry by itself in 20 s (no new connection in the listener's log), Enter (retry_now) connects again"));
    }

    let mut p = Window::new(&f.locked, daemon.clone());
    p.tabs.push(Tab { id: String::new(), known: false, session: None, before: None });
    p.connect();
    assert!(p.until(SOON, |p, _| p.link.asks() && p.link.prompt.contains("passphrase")), "{:?}", p.link.line());
    let asked = p.link.line().unwrap_or_default();
    for key in f.passphrase.chars() {
        let key = key.to_string();
        p.link.answer(&key_bytes(&key, Some(&key), false).unwrap());
    }
    p.link.answer(&key_bytes("enter", None, false).unwrap());
    p.up_within(SOON);
    assert_eq!(p.client().daemon_pid, remote_pid);
    check(&format!("{}: ssh's passphrase question waits on the tab's line ({}), the typed answer logs in to the same remote daemon", f.locked, asked.replace(&f.dir.display().to_string(), "<fixture>")));
    drop(p);

    let on_cmd = SshHost { shell: RemoteShell::Cmd, dir: place.display().to_string(), ..daemon.clone() };
    let mut c = Window::new(&f.cmd_host, on_cmd.clone());
    c.tabs.push(Tab { id: String::new(), known: false, session: None, before: None });
    c.connect();
    c.up_within(SOON);
    assert_eq!(c.client().daemon_pid, remote_pid);
    let spec = remote_spec(&on_cmd, false);
    let cmd_id = c.client().create(create_of(&spec)).expect("a remote tab of a cmd host");
    let tab = c.client().attach(&cmd_id, None).unwrap();
    wait_screen(&tab, &format!("{}>", place.display()));
    typed(&tab, "echo W=%TERM_PROGRAM%");
    wait_screen(&tab, "W=haetty");
    let words = crate::remote::bridge_command(&f.cmd_host, &on_cmd, false, false).unwrap();
    let words = words.get_args().last().unwrap().to_string_lossy().into_owned();
    check(&format!(
        "{} (ssh-host.NAME.shell = cmd; its login runs the command with cmd.exe): the bridge's cmd words ({words}) start haetty bridge there, the same remote daemon answers, and its remote tab ({} {:?}) starts in ssh-host.NAME.dir",
        f.cmd_host, spec.program, spec.args
    ));
    let _ = c.client().close(&cmd_id);

    let spec = remote_spec(&on_cmd, true);
    let claude_id = c.client().create(create_of(&spec)).expect("a remote tab running the host's command");
    let claude_tab = c.client().attach(&claude_id, None).unwrap();
    wait_screen(&claude_tab, "fake claude on the remote");
    let end = Instant::now() + SOON;
    let heard = loop {
        let heard = claude_tab.handle.claude().map(|c| c.claude_session.clone()).unwrap_or_default();
        if heard == f.sid || Instant::now() > end {
            break heard;
        }
        std::thread::sleep(Duration::from_millis(100));
    };
    let there = session_of(&f.remote().list_sessions().unwrap(), &claude_id)
        .map(|s| s.claude_session.clone())
        .unwrap_or_default();
    assert_eq!((heard.as_str(), there.as_str()), (f.sid.as_str(), f.sid.as_str()));
    check(&format!(
        "`c` on {} ({} {:?}): claude there is the remote daemon's proxy, which starts the remote's claude.cmd (a fake in Windows PowerShell); its `haetty hook` reports reach the remote daemon, which has the conversation, and the link's attached session hears it",
        f.cmd_host, spec.program, spec.args
    ));
    let _ = c.client().close(&claude_id);
    drop((tab, claude_tab, c));

    let saved: Vec<SavedTab> = w
        .tabs
        .iter()
        .enumerate()
        .map(|(i, t)| SavedTab {
            name: ["remote-shell", "remote-ticker"][i].into(),
            program: "cmd.exe".into(),
            active: i == 0,
            host: f.host.clone(),
            remote_id: t.id.clone(),
            ..SavedTab::default()
        })
        .collect();
    let sets = tabsets::dir();
    let base = PathBuf::from(std::env::var_os("HAETTY_TEST_TMP").unwrap());
    assert!(sets.starts_with(&base), "refusing: the tab sets' folder {} is outside HAETTY_TEST_TMP", sets.display());
    tabsets::save(&sets, "last", &saved).unwrap();
    let written = std::fs::read_to_string(tabsets::path(&sets, "last")).unwrap();
    for l in written.lines() {
        println!("TABSET {l}");
    }
    let ids = |c: &Client| c.list_sessions().unwrap().into_iter().map(|s| s.id).collect::<HashSet<String>>();
    let there = ids(&f.remote());
    drop(w);
    let restored = tabsets::load(&sets, "last").unwrap();
    let mut again = Window::new(&f.host, daemon.clone());
    for t in &restored {
        assert_eq!(t.host, f.host);
        again.tabs.push(Tab { id: t.remote_id.clone(), known: !t.remote_id.is_empty(), session: None, before: None });
    }
    again.connect();
    let live = again.up_within(SOON);
    assert_eq!(again.realize(&live), [true, true]);
    let now = ids(again.client());
    assert!(now.is_subset(&there), "a session started anew: {now:?} after the reattach, {there:?} before");
    let running = again.client().list_sessions().unwrap();
    for t in &again.tabs {
        assert!(session_of(&running, &t.id).is_some_and(|s| s.state == SessionState::Running), "{}", t.id);
    }
    wait_screen(again.tabs[0].session.as_ref().unwrap(), "T=haetty");
    check(&format!("the tab set file keeps host and remote session id ({} tabs, rows made by this test); a window started again reattaches both by itself to their running sessions, none started anew (no session id there that was not there before)", restored.len()));

    let c0 = f.connections();
    let no = SshHost::default();
    let refused = crate::remote::bridge_command("test-n", &no, false, false).err().unwrap_or_default();
    let args = crate::hosts::connect_args("test-n", &no, false, false);
    assert!(refused.contains("haetty starts nothing there") && !args.iter().any(|a| a.contains("bridge")));
    assert_eq!(f.connections(), c0);
    check(&format!(
        "a host without daemon = yes: no bridge command ({refused}); its ssh tab's arguments carry no bridge: {args:?}"
    ));

    for t in &again.tabs {
        let _ = again.client().close(&t.id);
    }
    drop((watched, rc));
}

/// A remote haetty of another protocol in the remote home's `.local\bin` (where the bridge's words look first): it
/// answers every `Hello` with the refusal such a haetty's bridge sends.
fn old_haetty(f: &Fixture, on: bool) {
    let bin = f.home.join(".local").join("bin");
    let script = bin.join("haetty");
    if !on {
        std::fs::remove_file(&script).unwrap();
        return;
    }
    std::fs::create_dir_all(&bin).unwrap();
    let reason = format!("remote haetty 0.7.9 (protocol {})", haetty_proto::wire::VERSION - 1);
    let mut frame = vec![];
    haetty_proto::wire::write_msg(&mut frame, &DaemonMsg::Refused { reason }).unwrap();
    std::fs::write(bin.join("refused.bin"), frame).unwrap();
    std::fs::write(&script, "#!/bin/sh\ncat \"$(dirname \"$0\")/refused.bin\"\nexec cat > /dev/null\n").unwrap();
}
