//! Shared by the integration tests that run a real `haetty daemon` process on
//! Linux and Windows (T5): the binary, an endpoint, the daemon, and process
//! queries (alive, threads, children) without extra dependencies — `/proc`
//! on Linux, PowerShell / `tasklist` on Windows.
#![allow(dead_code)]

use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

use haetty_proto::paths::Endpoint;
use haetty_proto::wire::{CreateSpec, Grid};
use haetty_proto::{Client, Role};

/// The `haetty` binary: `HAETTY_TEST_BIN` when set (a Windows test
/// executable built in WSL carries a Linux path in `CARGO_BIN_EXE_haetty`),
/// else the one cargo built.
pub fn bin() -> PathBuf {
    std::env::var_os("HAETTY_TEST_BIN").map_or_else(|| PathBuf::from(env!("CARGO_BIN_EXE_haetty")), PathBuf::from)
}

/// Windows: a folder `dir\exe` holding the test's `haetty.exe` and, beside it, `haetty-headless.exe`, so a daemon
/// started from it makes the claude proxy folder of shell tabs (it does only with `haetty-headless.exe` beside its
/// executable). A test build has no `haetty-headless.exe` there: both are hard links (or copies) of the debug
/// `haetty.exe`, a console program that runs the same `haetty_cc::proxy::main` when started as `claude`. Returns the
/// `haetty.exe` to start.
#[cfg(windows)]
pub fn proxy_layout(dir: &Path) -> PathBuf {
    let exe_dir = dir.join("exe");
    std::fs::create_dir_all(&exe_dir).unwrap();
    for name in ["haetty.exe", "haetty-headless.exe"] {
        let to = exe_dir.join(name);
        if std::fs::hard_link(bin(), &to).is_err() {
            std::fs::copy(bin(), &to).unwrap();
        }
    }
    exe_dir.join("haetty.exe")
}

/// `CreateProcess`: a console program started without a window.
#[cfg(windows)]
pub const CREATE_NO_WINDOW: u32 = 0x0800_0000;

/// The PE subsystem of a windowed program, as the release `haetty.exe` is one (a console program has 3).
#[cfg(windows)]
pub const WINDOWED: u16 = 2;

#[cfg(windows)]
fn subsystem_offset(head: &[u8]) -> usize {
    u32::from_le_bytes(head[0x3c..0x40].try_into().unwrap()) as usize + 24 + 68
}

/// The PE subsystem of `exe`.
#[cfg(windows)]
pub fn subsystem(exe: &Path) -> u16 {
    use std::io::Read as _;
    let mut head = [0u8; 1024];
    std::fs::File::open(exe)
        .and_then(|mut f| f.read_exact(&mut head))
        .unwrap_or_else(|e| panic!("{}: {e}", exe.display()));
    let at = subsystem_offset(&head);
    u16::from_le_bytes(head[at..at + 2].try_into().unwrap())
}

/// `to` as a hard link of `from` (a copy where the volume allows no link); its folder is made.
#[cfg(windows)]
pub fn linked(from: &Path, to: &Path) -> PathBuf {
    std::fs::create_dir_all(haetty_testkit::check(to.parent().unwrap())).unwrap();
    if std::fs::hard_link(from, haetty_testkit::check(to)).is_err() {
        std::fs::copy(from, to).unwrap();
    }
    to.to_path_buf()
}

/// The program under test at `to` as Windows starts the release build: a windowed program, which gets no console of
/// its own. A test build is a console program, so this is a link to one copy per test run of it with the subsystem
/// field set to 2 (the same code); a windowed build under test (`HAETTY_TEST_BIN`) is linked as it is.
#[cfg(windows)]
pub fn windowed_at(to: &Path) -> PathBuf {
    use std::io::{Read as _, Seek as _, SeekFrom, Write as _};
    static COPY: std::sync::OnceLock<PathBuf> = std::sync::OnceLock::new();
    let built = bin();
    if subsystem(&built) == WINDOWED {
        return linked(&built, to);
    }
    let copy = COPY.get_or_init(|| {
        let copy = haetty_testkit::root().join("windowed-build").join("haetty.exe");
        std::fs::create_dir_all(haetty_testkit::check(copy.parent().unwrap())).unwrap();
        std::fs::copy(&built, haetty_testkit::check(&copy)).unwrap();
        let mut f = std::fs::OpenOptions::new().read(true).write(true).open(&copy).unwrap();
        let mut head = [0u8; 1024];
        f.read_exact(&mut head).unwrap();
        f.seek(SeekFrom::Start(subsystem_offset(&head) as u64)).unwrap();
        f.write_all(&WINDOWED.to_le_bytes()).unwrap();
        drop(f);
        assert_eq!(subsystem(&copy), WINDOWED);
        copy
    });
    linked(copy, to)
}

/// Waits for `child` to end; after `within` it is stopped (by its handle) and `None` is returned.
pub fn ended(child: &mut Child, within: Duration) -> Option<i32> {
    let end = Instant::now() + within;
    loop {
        match child.try_wait() {
            Ok(Some(st)) => return Some(st.code().unwrap_or(-1)),
            Ok(None) if Instant::now() < end => std::thread::sleep(Duration::from_millis(50)),
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                return None;
            }
        }
    }
}

/// A private endpoint: a socket in `dir/rt` (0700) on Unix, a named pipe on
/// Windows.
pub fn endpoint(dir: &Path, name: &str) -> Endpoint {
    #[cfg(unix)]
    {
        let _ = name;
        use std::os::unix::fs::PermissionsExt;
        let rt = dir.join("rt");
        std::fs::create_dir_all(&rt).unwrap();
        std::fs::set_permissions(&rt, std::fs::Permissions::from_mode(0o700)).unwrap();
        Endpoint(rt.join("d.sock"))
    }
    #[cfg(windows)]
    {
        // The daemon writes Claude Code settings files into dir/rt.
        std::fs::create_dir_all(dir.join("rt")).unwrap();
        Endpoint(format!(r"\\.\pipe\haetty-test-{name}-{}", std::process::id()).into())
    }
}

/// A test's `haetty daemon` process. When the test ends, also by a failed assertion, a daemon still running is ended
/// with its sessions: one left behind keeps its sessions' programs, and on Windows the handles the test run's output
/// goes to, so that run never ends (PW4's record, "For kramers" 10).
pub struct TestDaemon {
    child: Child,
    ep: Endpoint,
}

impl std::ops::Deref for TestDaemon {
    type Target = Child;
    fn deref(&self) -> &Child {
        &self.child
    }
}

impl std::ops::DerefMut for TestDaemon {
    fn deref_mut(&mut self) -> &mut Child {
        &mut self.child
    }
}

impl Drop for TestDaemon {
    fn drop(&mut self) {
        if matches!(self.child.try_wait(), Ok(None)) {
            if let Ok(c) = Client::connect(&self.ep, Role::Control, "test-end") {
                close_sessions(&c);
            }
            let _ = self.child.kill();
        }
        let _ = self.child.wait();
    }
}

/// `haetty daemon` as a dev instance on `ep`, its state in `dir/state`.
pub fn daemon(dir: &Path, ep: &Endpoint) -> TestDaemon {
    daemon_env(dir, ep, &[], &[])
}

/// [`daemon`] without the variables `remove` and with `set`.
pub fn daemon_env(dir: &Path, ep: &Endpoint, remove: &[&str], set: &[(&str, &std::ffi::OsStr)]) -> TestDaemon {
    let mut c = Command::new(bin());
    for k in remove {
        c.env_remove(k);
    }
    for (k, v) in set {
        c.env(k, v);
    }
    c.arg("daemon")
        .env("HAETTY_INSTANCE", "dev")
        .env("HAETTY_SOCKET", &ep.0)
        .env("HAETTY_STATE_DIR", dir.join("state"))
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    #[cfg(unix)]
    c.env("XDG_RUNTIME_DIR", dir.join("rt"));
    TestDaemon { child: c.spawn().expect("start daemon"), ep: ep.clone() }
}

/// Closes every session of the daemon and waits until it has none and their programs, with everything those
/// started, have ended. A test that kills its daemon calls this first: on Windows a session's programs and their
/// console host stay behind when their daemon is killed (a Git Bash tab's bash, a script a fake claude runs), and a
/// session leaves the daemon's list before its console is closed.
pub fn close_sessions(client: &Client) {
    let sessions = client.list_sessions().unwrap_or_default();
    let mut programs: Vec<u32> = sessions.iter().filter_map(|s| s.pid).collect();
    let mut seen = 0;
    while seen < programs.len() {
        let started = children(programs[seen]);
        programs.extend(started);
        seen += 1;
    }
    for s in &sessions {
        let _ = client.close(&s.id);
    }
    let end = Instant::now() + Duration::from_secs(10);
    while Instant::now() < end
        && (client.list_sessions().is_ok_and(|v| !v.is_empty()) || programs.iter().any(|p| alive(*p)))
    {
        std::thread::sleep(Duration::from_millis(50));
    }
}

pub fn connect(ep: &Endpoint, name: &str) -> Client {
    let end = Instant::now() + Duration::from_secs(10);
    loop {
        match Client::connect(ep, Role::Control, name) {
            Ok(c) => return c,
            Err(_) if Instant::now() < end => std::thread::sleep(Duration::from_millis(20)),
            Err(e) => panic!("daemon: {e}"),
        }
    }
}

pub fn spec(program: &str, args: &[&str]) -> CreateSpec {
    CreateSpec {
        program: program.into(),
        args: args.iter().map(|a| a.to_string()).collect(),
        cwd: None,
        env: vec![],
        size: Grid { cols: 40, rows: 8, cell_width: 9, cell_height: 18 },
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

#[cfg(windows)]
fn powershell(cmd: &str) -> String {
    let out = Command::new("powershell.exe")
        .args(["-NoProfile", "-NonInteractive", "-Command", cmd])
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .expect("powershell");
    String::from_utf8_lossy(&out.stdout).into_owned()
}

/// Whether process `pid` runs (a zombie does not count).
pub fn alive(pid: u32) -> bool {
    #[cfg(unix)]
    {
        std::fs::read_to_string(format!("/proc/{pid}/stat"))
            .is_ok_and(|s| s.rsplit(')').next().is_some_and(|r| !r.trim_start().starts_with('Z')))
    }
    #[cfg(windows)]
    {
        let out = Command::new("tasklist").args(["/FI", &format!("PID eq {pid}"), "/NH", "/FO", "CSV"]).output();
        out.is_ok_and(|o| String::from_utf8_lossy(&o.stdout).contains(&format!("\"{pid}\"")))
    }
}

/// Threads of process `pid`.
pub fn threads(pid: u32) -> usize {
    #[cfg(unix)]
    {
        std::fs::read_dir(format!("/proc/{pid}/task")).map_or(0, |d| d.count())
    }
    #[cfg(windows)]
    {
        powershell(&format!("(Get-Process -Id {pid}).Threads.Count")).trim().parse().unwrap_or(0)
    }
}

/// Thread names and counts (Linux); Windows threads have no names here.
pub fn thread_names(pid: u32) -> String {
    #[cfg(unix)]
    {
        let mut m = std::collections::BTreeMap::new();
        for e in std::fs::read_dir(format!("/proc/{pid}/task")).into_iter().flatten().flatten() {
            let n = std::fs::read_to_string(e.path().join("comm")).unwrap_or_default().trim().to_string();
            *m.entry(n).or_insert(0usize) += 1;
        }
        format!("{m:?}")
    }
    #[cfg(windows)]
    {
        format!("{} threads", threads(pid))
    }
}

/// Direct children of `pid`.
pub fn children(pid: u32) -> Vec<u32> {
    #[cfg(unix)]
    {
        let mut v = vec![];
        for e in std::fs::read_dir("/proc").into_iter().flatten().flatten() {
            let Some(p) = e.file_name().to_str().and_then(|n| n.parse::<u32>().ok()) else { continue };
            let Ok(stat) = std::fs::read_to_string(e.path().join("stat")) else { continue };
            let ppid = stat.rsplit(')').next().and_then(|r| r.split_whitespace().nth(1)).and_then(|x| x.parse().ok());
            if ppid == Some(pid) {
                v.push(p);
            }
        }
        v
    }
    #[cfg(windows)]
    {
        powershell(&format!(
            "Get-CimInstance Win32_Process -Filter 'ParentProcessId={pid}' | ForEach-Object {{ $_.ProcessId }}"
        ))
        .lines()
        .filter_map(|l| l.trim().parse().ok())
        .collect()
    }
}

/// One running process. A PID alone names it only for a moment (Windows gives an ended process's PID to the next
/// one), so two readings are the same process only with the same start time.
#[cfg(windows)]
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Proc {
    pub pid: u32,
    pub parent: u32,
    pub started: u64,
    pub name: String,
}

#[cfg(windows)]
fn procs(filter: &str) -> Vec<Proc> {
    powershell(&format!(
        "Get-CimInstance Win32_Process {filter} | ForEach-Object {{ \"$($_.ProcessId) $($_.ParentProcessId) \
         $($_.CreationDate.Ticks) $($_.Name)\" }}"
    ))
    .lines()
    .filter_map(|l| {
        let mut w = l.trim().splitn(4, ' ');
        Some(Proc {
            pid: w.next()?.parse().ok()?,
            parent: w.next()?.parse().ok()?,
            started: w.next()?.parse().ok()?,
            name: w.next()?.to_string(),
        })
    })
    .collect()
}

/// Every running process, read once.
#[cfg(windows)]
pub fn processes() -> Vec<Proc> {
    procs("")
}

/// The processes of `table` below `pid` (children, their children and so on), without `pid` itself. A child started
/// after its parent: a process that names an older, ended process of the same PID as its parent is no child.
#[cfg(windows)]
pub fn below(pid: u32, table: &[Proc]) -> Vec<Proc> {
    let mut out: Vec<Proc> = vec![];
    let Some(root) = table.iter().find(|p| p.pid == pid) else { return out };
    let mut todo = vec![root.clone()];
    while let Some(p) = todo.pop() {
        for c in table {
            if c.parent == p.pid && c.started >= p.started && c.pid != pid && !out.iter().any(|o| o.pid == c.pid) {
                out.push(c.clone());
                todo.push(c.clone());
            }
        }
    }
    out
}

/// The running processes whose command line matches the regular expression `pattern`.
#[cfg(windows)]
pub fn processes_matching(pattern: &str) -> Vec<Proc> {
    procs(&format!("| Where-Object {{ $_.CommandLine -match '{pattern}' -and $_.ProcessId -ne $PID }}"))
}
