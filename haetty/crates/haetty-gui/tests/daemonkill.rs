//! Windows: what a daemon that is killed leaves of its shell tabs, and what must stay as it was. The counterpart of
//! `scripts/e2e/daemon-kill-shells.sh` without a window: a real `haetty daemon` (started from
//! `common::proxy_layout`, so shell tabs get the claude proxy) runs a cmd tab, a Windows PowerShell tab and a Git
//! Bash tab; each starts a background program and `claude`, typed at its prompt, which goes through the proxy to a
//! fake real claude that starts a child of its own. The daemon is ended by its PID and nothing below it may stay:
//! the shells, their background programs, the proxied claudes, their children and the console hosts.
//!
//! The rows that stay (`docs/history/2026-12-04-pw3.md`, "A killed daemon"): a client that goes leaves the sessions
//! and their programs; a closed session ends what its console holds and leaves what left that console, also when the
//! daemon then exits by itself; a new daemon on the same pipe and state folder runs sessions again. One row changed
//! with the job: a program that asks to leave it (as the daemon of another instance does) is refused, starts inside
//! it and ends with a killed daemon.
#![cfg(windows)]

mod common;

use std::os::windows::process::CommandExt as _;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

use common::{alive, below, connect, processes, processes_matching, Proc};
use haetty_proto::paths::Endpoint;
use haetty_proto::wire::{CreateSpec, Grid, Origin};
use haetty_proto::Client;

const LEAVE_ENV: &str = "HAETTY_TEST_LEAVES_THE_JOB";

/// The test's daemon. When the test ends, however it ends, the daemon and everything below it are stopped by PID.
struct Daemon(Child);

impl Daemon {
    fn id(&self) -> u32 {
        self.0.id()
    }

    fn kill(&mut self) {
        self.0.kill().unwrap();
        let _ = self.0.wait();
    }
}

impl Drop for Daemon {
    fn drop(&mut self) {
        let tree = below(self.0.id(), &processes());
        let _ = self.0.kill();
        let _ = self.0.wait();
        stop(&still_running(&tree));
    }
}

fn start_daemon(dir: &Path, ep: &Endpoint) -> Daemon {
    let exe = dir.join("exe").join("haetty.exe");
    let mut c = Command::new(if exe.is_file() { exe } else { common::proxy_layout(dir) });
    c.arg("daemon")
        .env("HAETTY_INSTANCE", "dev")
        .env("HAETTY_SOCKET", &ep.0)
        .env("HAETTY_STATE_DIR", dir.join("state"))
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    for v in ["PROMPT_COMMAND", "HAETTY_PROXY_DIR", "HAETTY_CLAUDE_SETTINGS", "HAETTY_PROXIED", "HAETTY_SESSION_ID"] {
        c.env_remove(v);
    }
    Daemon(c.spawn().expect("start daemon"))
}

fn system_root() -> String {
    std::env::var("SystemRoot").unwrap_or_else(|_| r"C:\Windows".into())
}

fn home(dir: &Path, case: &str) -> PathBuf {
    let h = dir.join(case);
    for d in [r"AppData\Roaming", r"AppData\Local"] {
        std::fs::create_dir_all(h.join(d)).unwrap();
    }
    h
}

/// A fake real claude in the home's `.local\bin`: it notes how it was started, starts a child and waits.
fn fake_claude(h: &Path) {
    let q = |p: PathBuf| p.display().to_string().replace('\'', "''");
    haetty_testkit::fake::named(
        &h.join(".local").join("bin").join("claude.exe"),
        &format!(
            "$c = Start-Process ping.exe -ArgumentList '-n','600','127.0.0.2' -NoNewWindow -PassThru \
             -RedirectStandardOutput '{}'\n\
             [IO.File]::WriteAllText('{}', \"proxied=$env:HAETTY_PROXIED child=$($c.Id)\")\n\
             Start-Sleep 600\n",
            q(h.join("claude-child.txt")),
            q(h.join("claude-ready")),
        ),
    );
}

fn tab(h: &Path, program: &str, args: &[&str], extra_path: &[String], shell_integration: bool) -> CreateSpec {
    let root = system_root();
    let mut path = vec![h.join(".local").join("bin").display().to_string()];
    path.extend(extra_path.iter().cloned());
    path.extend([format!(r"{root}\System32"), root.clone(), format!(r"{root}\System32\WindowsPowerShell\v1.0")]);
    let s = |p: PathBuf| p.to_string_lossy().into_owned();
    CreateSpec {
        program: program.into(),
        args: args.iter().map(|a| a.to_string()).collect(),
        cwd: Some(s(h.to_path_buf())),
        env: vec![
            ("HOME".into(), s(h.to_path_buf())),
            ("USERPROFILE".into(), s(h.to_path_buf())),
            ("APPDATA".into(), s(h.join(r"AppData\Roaming"))),
            ("LOCALAPPDATA".into(), s(h.join(r"AppData\Local"))),
            ("PATH".into(), path.join(";")),
            ("TERM".into(), "xterm-256color".into()),
        ],
        size: Grid { cols: 160, rows: 12, cell_width: 9, cell_height: 18 },
        scrollback_limit: 100_000,
        default_fg: [200, 200, 200],
        default_bg: [20, 20, 20],
        palette: vec![],
        cursor_color: None,
        claude_integration: true,
        shell_integration,
        ide_integration: false,
        program_status: false,
        engine: String::new(),
    }
}

/// Types `line` at the tab's prompt until `file`, which the line writes, is there: a shell that is still starting
/// drops what is typed.
fn type_until(client: &Client, id: &str, line: &str, file: &Path) {
    let s = client.attach(id, None).unwrap();
    let end = Instant::now() + Duration::from_secs(40);
    'typing: loop {
        s.handle.write(Origin::Human, format!("{line}\r").into_bytes());
        for _ in 0..40 {
            if file.exists() {
                break 'typing;
            }
            std::thread::sleep(Duration::from_millis(100));
        }
        assert!(Instant::now() < end, "{}: the tab did not run {line}", file.display());
    }
    let _ = client.detach(id);
}

fn type_line(client: &Client, id: &str, line: &str) {
    let s = client.attach(id, None).unwrap();
    s.handle.write(Origin::Human, format!("{line}\r").into_bytes());
    let _ = client.detach(id);
}

fn wait_file(path: &Path, seconds: u64) -> String {
    let end = Instant::now() + Duration::from_secs(seconds);
    loop {
        if let Ok(t) = std::fs::read_to_string(path) {
            if !t.trim().is_empty() {
                return t;
            }
        }
        assert!(Instant::now() < end, "{} was not written", path.display());
        std::thread::sleep(Duration::from_millis(50));
    }
}

fn still_running(of: &[Proc]) -> Vec<Proc> {
    let now = processes();
    of.iter().filter(|p| now.iter().any(|n| n.pid == p.pid && n.started == p.started)).cloned().collect()
}

fn wait_gone(of: &[Proc], seconds: u64) -> Vec<Proc> {
    let end = Instant::now() + Duration::from_secs(seconds);
    loop {
        let left = still_running(of);
        if left.is_empty() || Instant::now() >= end {
            return left;
        }
        std::thread::sleep(Duration::from_millis(200));
    }
}

fn stop(of: &[Proc]) {
    for p in of {
        let _ = Command::new("taskkill").args(["/PID", &p.pid.to_string(), "/F"]).output();
    }
}

fn stop_pid(pid: u32) {
    let _ = Command::new("taskkill").args(["/PID", &pid.to_string(), "/F"]).output();
}

fn count(tree: &[Proc], name: &str) -> usize {
    tree.iter().filter(|p| p.name.eq_ignore_ascii_case(name)).count()
}

fn names(of: &[Proc]) -> String {
    of.iter().map(|p| format!("{}:{}", p.name, p.pid)).collect::<Vec<_>>().join(" ")
}

#[test]
fn a_killed_daemon_leaves_nothing_of_its_shell_tabs() {
    let bash = haetty_testkit::fake::git_bash().expect("Git for Windows' bash is needed for this test");
    let git_usr = bash.ancestors().nth(2).unwrap().join("usr").join("bin").display().to_string();
    let dir = haetty_testkit::run_dir("daemonkill");
    let ep = common::endpoint(&dir, "daemonkill");
    let mut d = start_daemon(&dir, &ep);
    let client = connect(&ep, "kill-test");
    assert_eq!(client.daemon_pid, d.id());

    let ps = haetty_testkit::fake::powershell().to_string_lossy().into_owned();
    let tabs = [
        ("cmd", "cmd.exe".to_string(), vec![], "start /b ping -n 600 127.0.0.1 > bg.txt", false),
        (
            "powershell",
            ps,
            vec!["-NoLogo", "-NoProfile"],
            "Start-Process ping.exe -ArgumentList '-n','600','127.0.0.1' -NoNewWindow -RedirectStandardOutput bg.txt",
            false,
        ),
        ("gitbash", bash.to_string_lossy().into_owned(), vec![], "sleep 600 & cat /proc/$!/winpid > bg.txt", true),
    ];
    let mut homes = vec![];
    for (case, program, args, background, hooked) in &tabs {
        for at_the_prompt in [false, true] {
            let name = if at_the_prompt { format!("{case}-prompt") } else { case.to_string() };
            let h = home(&dir, &name);
            fake_claude(&h);
            let extra = if *case == "gitbash" { vec![git_usr.clone()] } else { vec![] };
            let id = client.create(tab(&h, program, args, &extra, *hooked)).unwrap();
            type_until(&client, &id, background, &h.join("bg.txt"));
            if !at_the_prompt {
                type_line(&client, &id, "claude");
                homes.push((name, h));
            }
        }
    }
    for (case, h) in &homes {
        let ready = wait_file(&h.join("claude-ready"), 40);
        assert!(ready.contains("proxied=1"), "{case}: claude typed in the tab went through the proxy: {ready}");
    }

    let table = processes();
    let mut tree = below(d.id(), &table);
    for case in ["gitbash", "gitbash-prompt"] {
        let text = wait_file(&dir.join(case).join("bg.txt"), 10);
        let job: u32 = text.trim().parse().expect("the bash job's Windows PID");
        if let Some(p) = table.iter().find(|p| p.pid == job) {
            if !tree.contains(p) {
                tree.push(p.clone());
            }
        }
    }
    let before = names(&tree);
    println!("daemon {} before the kill: {before}", d.id());
    assert!(count(&tree, "cmd.exe") >= 2 && count(&tree, "powershell.exe") >= 5, "the tabs' shells: {before}");
    assert!(
        count(&tree, "bash.exe") >= 2 && count(&tree, "sleep.exe") >= 2,
        "the Git Bash tabs and their jobs: {before}"
    );
    assert!(count(&tree, "ping.exe") >= 7, "four background programs and three claude children: {before}");
    assert!(count(&tree, "claude.exe") >= 6, "three proxies and three fake real claudes: {before}");
    let hosts = count(&tree, "OpenConsole.exe") + count(&tree, "conhost.exe");
    assert!(hosts >= 6, "a console host for each tab: {before}");

    let started = Instant::now();
    d.kill();
    let left = wait_gone(&tree, 10);
    println!(
        "after the kill ({:.1} s): {} of {} left: {}",
        started.elapsed().as_secs_f32(),
        left.len(),
        tree.len(),
        names(&left)
    );
    stop(&left);
    assert!(left.is_empty(), "left behind by the killed daemon: {} of {}: {}", left.len(), tree.len(), names(&left));

    let d2 = start_daemon(&dir, &ep);
    let c2 = connect(&ep, "kill-test-2");
    assert_eq!(c2.daemon_pid, d2.id());
    drop(d);
    let h = home(&dir, "again");
    let id = c2.create(tab(&h, "cmd.exe", &["/c", "ping -n 600 127.0.0.1 > nul"], &[], false)).unwrap();
    let again = c2.list_sessions().unwrap();
    assert!(again.iter().any(|s| s.id == id && s.pid.is_some_and(alive)), "a new daemon on the same pipe runs a tab");
    common::close_sessions(&c2);
    drop(d2);
    haetty_testkit::remove_dir_all(&dir);
}

/// The programs a tab starts while its daemon dies: each tab starts one background program after the other, all
/// with the number 611 on their command line, and the daemon is ended in the middle of it.
#[test]
fn a_daemon_killed_while_its_tabs_start_programs_leaves_nothing() {
    let started = || -> Vec<Proc> {
        let mut v = processes_matching(r"(-n 611 |sleep(\.exe.)? 611$)");
        v.retain(|p| p.name.eq_ignore_ascii_case("ping.exe") || p.name.eq_ignore_ascii_case("sleep.exe"));
        v
    };
    let bash = haetty_testkit::fake::git_bash().expect("Git for Windows' bash is needed for this test");
    let git_usr = bash.ancestors().nth(2).unwrap().join("usr").join("bin").display().to_string();
    let dir = haetty_testkit::run_dir("daemonstorm");
    let ep = common::endpoint(&dir, "daemonstorm");
    let mut d = start_daemon(&dir, &ep);
    let client = connect(&ep, "storm-test");
    let ps = haetty_testkit::fake::powershell().to_string_lossy().into_owned();
    let tabs = [
        ("cmd", "cmd.exe".to_string(), vec![], "echo up> up.txt", "for /l %i in (1,1,300) do @start /b ping -n 611 127.0.0.1 > nul", false),
        (
            "powershell",
            ps,
            vec!["-NoLogo", "-NoProfile"],
            "'up' > up.txt",
            "1..300 | ForEach-Object { Start-Process ping.exe -ArgumentList '-n 611 127.0.0.1' -NoNewWindow; Start-Sleep -Milliseconds 20 }",
            false,
        ),
        ("gitbash", bash.to_string_lossy().into_owned(), vec![], "echo up > up.txt", "for i in $(seq 300); do sleep 611 & done", true),
    ];
    for (case, program, args, probe, storm, hooked) in &tabs {
        let h = home(&dir, case);
        let extra = if *case == "gitbash" { vec![git_usr.clone()] } else { vec![] };
        let id = client.create(tab(&h, program, args, &extra, *hooked)).unwrap();
        type_until(&client, &id, probe, &h.join("up.txt"));
        type_line(&client, &id, storm);
    }
    let end = Instant::now() + Duration::from_secs(20);
    let mut before = started();
    while before.len() < 60 {
        assert!(Instant::now() < end, "the tabs started only {} programs", before.len());
        std::thread::sleep(Duration::from_millis(100));
        before = started();
    }
    let tree = below(d.id(), &processes());

    d.kill();
    std::thread::sleep(Duration::from_secs(8));
    let left = started();
    let hosts = wait_gone(&tree, 2);
    println!(
        "{} programs ran at the kill; 8 s later {} of the tabs' programs and {} of the daemon's tree run",
        before.len(),
        left.len(),
        hosts.len()
    );
    stop(&left);
    stop(&hosts);
    assert!(
        left.is_empty() && hosts.is_empty(),
        "left behind: {} programs ({}), {} of the tree ({})",
        left.len(),
        names(&left),
        hosts.len(),
        names(&hosts)
    );
    drop(d);
    haetty_testkit::remove_dir_all(&dir);
}

#[test]
fn a_gone_client_a_closed_tab_and_the_daemons_own_exit_keep_what_they_kept() {
    let dir = haetty_testkit::run_dir("daemonkeep");
    let ep = common::endpoint(&dir, "daemonkeep");
    let mut d = start_daemon(&dir, &ep);
    let ps = haetty_testkit::fake::powershell().to_string_lossy().into_owned();
    let h = home(&dir, "keep");

    let first = connect(&ep, "window-1");
    let stays = first.create(tab(&h, "cmd.exe", &["/c", "ping -n 600 127.0.0.1 > nul"], &[], false)).unwrap();
    let shell = first.list_sessions().unwrap()[0].pid.expect("the tab's program");
    let end = Instant::now() + Duration::from_secs(10);
    let ping = loop {
        if let Some(p) = common::children(shell).into_iter().next() {
            break p;
        }
        assert!(Instant::now() < end, "the tab's ping did not start");
        std::thread::sleep(Duration::from_millis(100));
    };
    first.disconnect();
    drop(first);
    std::thread::sleep(Duration::from_secs(2));

    let second = connect(&ep, "window-2");
    let list = second.list_sessions().unwrap();
    assert!(list.iter().any(|s| s.id == stays && s.pid == Some(shell)), "the window went, the session stays: {list:?}");
    assert!(alive(shell) && alive(ping), "and so do its programs");

    let note = h.join("left.txt");
    let script = format!(
        "$p = Start-Process ping.exe -ArgumentList '-n','600','127.0.0.3' -WindowStyle Hidden -PassThru; \
         [IO.File]::WriteAllText('{}', \"$($p.Id)\"); Start-Sleep 600",
        note.display().to_string().replace('\'', "''")
    );
    let leaves =
        second.create(tab(&h, &ps, &["-NoProfile", "-NonInteractive", "-Command", &script], &[], false)).unwrap();
    let left_the_tab: u32 = wait_file(&note, 30).trim().parse().unwrap();
    let its_shell = second.list_sessions().unwrap().iter().find(|s| s.id == leaves).and_then(|s| s.pid).unwrap();
    assert!(alive(left_the_tab) && alive(its_shell));

    second.close(&leaves).unwrap();
    second.close(&stays).unwrap();
    let end = Instant::now() + Duration::from_secs(10);
    while [its_shell, shell, ping].into_iter().any(alive) && Instant::now() < end {
        std::thread::sleep(Duration::from_millis(200));
    }
    let gone: Vec<u32> = [its_shell, shell, ping].into_iter().filter(|p| alive(*p)).collect();
    assert!(gone.is_empty(), "a closed tab ends its program and what its console holds: {gone:?}");
    assert!(alive(left_the_tab), "a program with a console of its own stays when its tab is closed");

    second.disconnect();
    drop(second);
    let end = Instant::now() + Duration::from_secs(30);
    while d.0.try_wait().unwrap().is_none() {
        assert!(Instant::now() < end, "the daemon did not exit by itself without sessions and clients");
        std::thread::sleep(Duration::from_millis(200));
    }
    std::thread::sleep(Duration::from_secs(1));
    let kept = alive(left_the_tab);
    stop_pid(left_the_tab);
    assert!(kept, "the daemon's own exit ends nothing that outlived its tab");
    haetty_testkit::remove_dir_all(&dir);
}

/// The other row that changed with the job: a program with a console of its own outlives its tab when the tab is
/// closed (the test above), but ends with a daemon that is killed while its tab is open.
#[test]
fn a_program_with_a_console_of_its_own_ends_with_a_daemon_killed_while_its_tab_is_open() {
    let dir = haetty_testkit::run_dir("daemonown");
    let ep = common::endpoint(&dir, "daemonown");
    let mut d = start_daemon(&dir, &ep);
    let client = connect(&ep, "own-console-test");
    let ps = haetty_testkit::fake::powershell().to_string_lossy().into_owned();
    let h = home(&dir, "own");
    let note = h.join("own.txt");
    let script = format!(
        "$p = Start-Process ping.exe -ArgumentList '-n','600','127.0.0.5' -WindowStyle Hidden -PassThru; \
         [IO.File]::WriteAllText('{}', \"$($p.Id)\"); Start-Sleep 600",
        note.display().to_string().replace('\'', "''")
    );
    client.create(tab(&h, &ps, &["-NoProfile", "-NonInteractive", "-Command", &script], &[], false)).unwrap();
    let own_console: u32 = wait_file(&note, 30).trim().parse().unwrap();
    assert!(alive(own_console));

    d.kill();
    let end = Instant::now() + Duration::from_secs(10);
    while alive(own_console) && Instant::now() < end {
        std::thread::sleep(Duration::from_millis(200));
    }
    let ended = !alive(own_console);
    stop_pid(own_console);
    assert!(ended, "it is in its tab's job and ends with the daemon");
    drop(d);
    haetty_testkit::remove_dir_all(&dir);
}

#[test]
fn a_program_that_asks_to_leave_the_job_stays_in_it_and_ends_with_a_killed_daemon() {
    let dir = haetty_testkit::run_dir("daemonleave");
    let ep = common::endpoint(&dir, "daemonleave");
    let mut d = start_daemon(&dir, &ep);
    let client = connect(&ep, "leave-test");
    let h = home(&dir, "leave");
    let note = h.join("left.txt");
    let me = std::env::current_exe().unwrap().to_string_lossy().into_owned();
    let mut spec = tab(
        &h,
        &me,
        &["--exact", "starts_a_program_outside_the_job", "--nocapture", "--test-threads", "1"],
        &[],
        false,
    );
    spec.env.push((LEAVE_ENV.into(), note.to_string_lossy().into_owned()));
    spec.claude_integration = false;
    client.create(spec).unwrap();
    let text = wait_file(&note, 30);
    println!("the program that asks to leave: {}", text.trim());
    let pid = text.split_whitespace().next().and_then(|w| w.parse::<u32>().ok());
    let inside = pid.unwrap_or_else(|| panic!("the program was not started: {text}"));
    assert!(text.contains("inside the job"), "leaving the session's job is refused: {text}");
    assert!(alive(inside));

    d.kill();
    let end = Instant::now() + Duration::from_secs(10);
    while alive(inside) && Instant::now() < end {
        std::thread::sleep(Duration::from_millis(200));
    }
    let ended = !alive(inside);
    stop_pid(inside);
    assert!(ended, "started the way `spawn_daemon` starts a daemon, it ends with the tab's daemon: {text}");
    drop(d);
    haetty_testkit::remove_dir_all(&dir);
}

/// Run by the test above as a tab's program (`LEAVE_ENV` names the file for its answer); alone it does nothing.
/// The flags and the second try are `haetty_proto::client::spawn_daemon`'s.
#[test]
fn starts_a_program_outside_the_job() {
    let Some(note) = std::env::var_os(LEAVE_ENV) else { return };
    const DETACHED_PROCESS: u32 = 0x0000_0008;
    const CREATE_NEW_PROCESS_GROUP: u32 = 0x0000_0200;
    const CREATE_BREAKAWAY_FROM_JOB: u32 = 0x0100_0000;
    let mut c = Command::new("ping.exe");
    c.args(["-n", "600", "127.0.0.4"]).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
    c.creation_flags(DETACHED_PROCESS | CREATE_NEW_PROCESS_GROUP | CREATE_BREAKAWAY_FROM_JOB);
    let answer = match c.spawn() {
        Ok(p) => format!("{} left the job", p.id()),
        Err(e) if e.raw_os_error() == Some(5) => {
            c.creation_flags(DETACHED_PROCESS | CREATE_NEW_PROCESS_GROUP);
            match c.spawn() {
                Ok(p) => format!("{} inside the job (leaving it was refused)", p.id()),
                Err(e) => format!("not started: {e}"),
            }
        }
        Err(e) => format!("not started: {e}"),
    };
    std::fs::write(note, answer).unwrap();
    std::thread::sleep(Duration::from_secs(600));
}
