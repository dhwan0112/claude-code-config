use std::io::{BufRead, Read, Write};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc, OnceLock};
use std::time::{Duration, Instant};

use haetty_pty::{ChildProcess, CommandSpec, PtySize};

use crate::config::RemoteShell;
use crate::transfer::{self, Answer, Meter, Reader, Tool};

pub const CONNECT_SECS: u64 = 8;
pub const GRACE: Duration = Duration::from_secs(3);
pub const EVERY: Duration = Duration::from_millis(250);
pub const BEAT: Duration = Duration::from_secs(1);
const ASKED: Duration = Duration::from_secs(600);
const DRY: Duration = Duration::from_secs(120);
const POLL: Duration = Duration::from_millis(20);
const DRAIN: Duration = Duration::from_millis(500);
const COLS: u16 = 200;
const ROWS: u16 = 24;

#[derive(Debug)]
pub enum Event {
    Checked(u64, Result<Answer, String>),
    Counted(u64, Result<usize, String>),
    Created(u64, Result<(), String>),
    Sized(u64, u64),
    Progress(u64, Meter),
    Ended(u64, End),
    Settled(u64),
    Expired,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum End {
    Done,
    Failed(String),
    Cancelled,
}

fn guard(program: &str) {
    if cfg!(test) && matches!(program, "ssh" | "scp" | "rsync") {
        panic!("a unit test reached the real {program}");
    }
}

pub fn ssh_args(host: &str, remote: &str, batch: bool) -> Vec<String> {
    let mut a = crate::hosts::config_args();
    if batch {
        a.push("-oBatchMode=yes".into());
    }
    a.extend([format!("-oConnectTimeout={CONNECT_SECS}"), "-T".into(), "--".into()]);
    a.push(host.to_string());
    a.push(remote.to_string());
    a
}

type Exit = (bool, Option<u32>);

fn read_all(r: Option<impl Read + Send + 'static>, which: usize, tx: mpsc::Sender<(usize, Vec<u8>)>) {
    let Some(mut r) = r else { return };
    let _ = std::thread::Builder::new().name("haetty-transfer-ask".into()).spawn(move || {
        let mut kept = vec![];
        let _ = r.by_ref().take(1 << 20).read_to_end(&mut kept);
        let _ = std::io::copy(&mut r, &mut std::io::sink());
        let _ = tx.send((which, kept));
    });
}

pub(crate) fn run_cancellable(
    mut c: Command,
    who: &str,
    limit: Duration,
    cancel: &AtomicBool,
) -> Result<(i32, String, String), String> {
    let mut child = haetty_core::SpawnSerial::spawn_serial(&mut c).map_err(|e| format!("{who}: {e}"))?;
    let (tx, rx) = mpsc::channel();
    read_all(child.stdout.take(), 0, tx.clone());
    read_all(child.stderr.take(), 1, tx);
    let code = wait_cancellable(&mut child, who, limit, cancel, false)?;
    let mut parts = [vec![], vec![]];
    let until = Instant::now() + DRAIN;
    for _ in 0..2 {
        match rx.recv_timeout(until.saturating_duration_since(Instant::now())) {
            Ok((i, b)) => parts[i] = b,
            Err(_) => break,
        }
    }
    let [out, err] = parts;
    Ok((code, String::from_utf8_lossy(&out).into_owned(), String::from_utf8_lossy(&err).into_owned()))
}

#[cfg(unix)]
fn end_group(child: &Child) {
    signal_group(Some(child.id()), true);
}

#[cfg(windows)]
fn end_group(_: &Child) {}

fn wait_cancellable(
    child: &mut Child,
    who: &str,
    limit: Duration,
    cancel: &AtomicBool,
    group: bool,
) -> Result<i32, String> {
    let t0 = Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(st)) => return Ok(st.code().unwrap_or(-1)),
            Ok(None) if cancel.load(Ordering::SeqCst) || t0.elapsed() >= limit => {
                if group {
                    end_group(child);
                }
                let _ = child.kill();
                let _ = child.wait();
                if cancel.load(Ordering::SeqCst) {
                    return Err("cancelled".into());
                }
                return Err(format!("{who}: no answer in {} s", limit.as_secs()));
            }
            Ok(None) => std::thread::sleep(POLL),
            Err(e) => return Err(format!("{who}: {e}")),
        }
    }
}

pub fn dry_count(plan: &transfer::Plan, cancel: &AtomicBool) -> Result<usize, String> {
    if !crate::hostrun::host_ok(&plan.host) {
        return Err(format!("{:?} is not a host name", plan.host));
    }
    let (program, args) = transfer::dry_command(plan, &crate::hosts::config_args());
    guard(&program);
    let mut c = Command::new(&program);
    c.args(&args).env_remove("DISPLAY").env_remove("WAYLAND_DISPLAY");
    crate::hosts::without_console_window(&mut c);
    c.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
    #[cfg(unix)]
    std::os::unix::process::CommandExt::process_group(&mut c, 0);
    let mut child = haetty_core::SpawnSerial::spawn_serial(&mut c).map_err(|e| format!("{program}: {e}"))?;
    let (tx, rx) = mpsc::channel();
    read_all(child.stderr.take(), 1, tx);
    let (ctx, crx) = mpsc::channel();
    if let Some(out) = child.stdout.take() {
        let _ = std::thread::Builder::new().name("haetty-transfer-count".into()).spawn(move || {
            let n = std::io::BufReader::new(out)
                .split(b'\n')
                .map_while(Result::ok)
                .filter(|l| transfer::replaced_line(&String::from_utf8_lossy(l)))
                .count();
            let _ = ctx.send(n);
        });
    }
    let code = wait_cancellable(&mut child, &program, DRY, cancel, true)?;
    let err = rx.recv_timeout(DRAIN).map(|(_, b)| String::from_utf8_lossy(&b).into_owned()).unwrap_or_default();
    if code != 0 {
        let lines: Vec<String> = err.lines().map(str::trim).filter(|l| !l.is_empty()).map(String::from).collect();
        return Err(transfer::failure(u32::try_from(code).ok(), &lines));
    }
    crx.recv_timeout(DRAIN).map_err(|_| format!("{program}: the dry run gave no list"))
}

pub fn ask(host: &str, remote: &str, batch: bool, cancel: &AtomicBool) -> Result<String, String> {
    if !crate::hostrun::host_ok(host) {
        return Err(format!("{host:?} is not a host name"));
    }
    guard("ssh");
    let mut c = Command::new("ssh");
    c.args(ssh_args(host, remote, batch)).env_remove("DISPLAY").env_remove("WAYLAND_DISPLAY");
    crate::hosts::without_console_window(&mut c);
    c.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
    let limit = if batch { Duration::from_secs(CONNECT_SECS * 4) } else { ASKED };
    let (code, out, err) = run_cancellable(c, host, limit, cancel)?;
    if code == 0 {
        return Ok(out);
    }
    let lines: Vec<String> = err.lines().map(str::trim).filter(|l| !l.is_empty()).map(String::from).collect();
    Err(transfer::failure(u32::try_from(code).ok(), &lines))
}

pub fn check(
    host: &str,
    shell: RemoteShell,
    base: Option<&str>,
    paths: &[String],
    batch: bool,
    cancel: &AtomicBool,
) -> Result<Answer, String> {
    let cmd = transfer::check_command(shell, base, paths)?;
    let _ = versions();
    let out = ask(host, &cmd, batch, cancel)?;
    transfer::parse_answer(&out).ok_or_else(|| format!("{host}: the check gave no answer"))
}

pub fn create(host: &str, shell: RemoteShell, dest: &str, batch: bool, cancel: &AtomicBool) -> Result<(), String> {
    ask(host, &transfer::mkdir_command(shell, dest)?, batch, cancel).map(|_| ())
}

fn tool_words(program: &str, arg: &str) -> Option<String> {
    guard(program);
    let mut c = Command::new(program);
    c.arg(arg).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
    crate::hosts::without_console_window(&mut c);
    let (_, out, err) = run_cancellable(c, program, Duration::from_secs(5), &AtomicBool::new(false)).ok()?;
    Some(format!("{out}{err}"))
}

pub fn versions() -> transfer::Versions {
    static SEEN: OnceLock<transfer::Versions> = OnceLock::new();
    *SEEN.get_or_init(|| {
        if cfg!(test) {
            return transfer::Versions::default();
        }
        let v = transfer::Versions {
            openssh: tool_words("ssh", "-V").and_then(|t| transfer::openssh_version(&t)),
            rsync: crate::hosts::on_path("rsync")
                .then(|| tool_words("rsync", "--version"))
                .flatten()
                .and_then(|t| transfer::rsync_version(&t)),
        };
        log::info!("transfers: OpenSSH {:?}, rsync {:?} here", v.openssh, v.rsync);
        v
    })
}

fn options() -> haetty_core::PtyOptions {
    #[cfg(windows)]
    {
        haetty_core::PtyOptions {
            conpty_dir: Some(haetty_proto::paths::state_dir().join("conpty")),
            ..haetty_core::PtyOptions::default()
        }
    }
    #[cfg(not(windows))]
    {
        haetty_core::PtyOptions::default()
    }
}

#[cfg(unix)]
fn signal_group(pid: Option<u32>, kill: bool) {
    if let Some(pid) = pid.and_then(|p| i32::try_from(p).ok()).filter(|p| *p > 1) {
        let sig = if kill { libc::SIGKILL } else { libc::SIGTERM };
        unsafe { libc::kill(-pid, sig) };
    }
}

trait Watched {
    fn poll(&mut self) -> Result<Option<Exit>, ()>;
    fn signal(&mut self, kill: bool);
}

struct OnPty(Box<dyn ChildProcess>);

impl Watched for OnPty {
    fn poll(&mut self) -> Result<Option<Exit>, ()> {
        match self.0.try_wait() {
            Ok(Some(st)) => Ok(Some((st.success(), st.code))),
            Ok(None) => Ok(None),
            Err(_) => Err(()),
        }
    }

    fn signal(&mut self, kill: bool) {
        #[cfg(unix)]
        signal_group(self.0.pid(), kill);
        #[cfg(windows)]
        {
            let _ = kill;
            let _ = self.0.kill();
        }
    }
}

struct OnPipes(std::process::Child);

impl Watched for OnPipes {
    fn poll(&mut self) -> Result<Option<Exit>, ()> {
        match self.0.try_wait() {
            Ok(Some(st)) => Ok(Some((st.success(), st.code().and_then(|c| u32::try_from(c).ok())))),
            Ok(None) => Ok(None),
            Err(_) => Err(()),
        }
    }

    fn signal(&mut self, kill: bool) {
        #[cfg(unix)]
        signal_group(Some(self.0.id()), kill);
        #[cfg(windows)]
        {
            let _ = kill;
            let _ = self.0.kill();
        }
    }
}

#[derive(Default)]
struct Text {
    bytes: Vec<u8>,
}

impl Text {
    fn take(&mut self, b: &[u8]) -> String {
        self.bytes.extend_from_slice(b);
        match std::str::from_utf8(&self.bytes) {
            Ok(s) => {
                let s = s.to_string();
                self.bytes.clear();
                s
            }
            Err(e) if e.error_len().is_none() => {
                let at = e.valid_up_to();
                let s = String::from_utf8_lossy(&self.bytes[..at]).into_owned();
                self.bytes.drain(..at);
                s
            }
            Err(_) => String::from_utf8_lossy(&std::mem::take(&mut self.bytes)).into_owned(),
        }
    }
}

struct Meterer {
    out: Reader,
    text: Text,
    sent: Option<Instant>,
    since: Instant,
    fresh: bool,
}

impl Meterer {
    fn new(tool: Tool) -> Meterer {
        Meterer { out: Reader::new(tool), text: Text::default(), sent: None, since: Instant::now(), fresh: false }
    }

    fn feed(&mut self, b: &[u8], on: &mut dyn FnMut(&Meter)) {
        self.fresh |= self.out.feed(&self.text.take(b));
        if self.fresh && self.sent.is_none_or(|t| t.elapsed() >= EVERY) {
            self.send(on);
        }
    }

    fn beat(&mut self, on: &mut dyn FnMut(&Meter)) {
        if self.sent.unwrap_or(self.since).elapsed() >= BEAT {
            self.send(on);
        }
    }

    fn send(&mut self, on: &mut dyn FnMut(&Meter)) {
        on(&self.out.meter());
        self.sent = Some(Instant::now());
        self.fresh = false;
    }
}

fn supervise(
    rx: &mpsc::Receiver<Vec<u8>>,
    child: &mut dyn Watched,
    cancel: &AtomicBool,
    m: &mut Meterer,
    on: &mut dyn FnMut(&Meter),
) -> (Option<Exit>, bool) {
    let mut asked: Option<Instant> = None;
    let mut killed = false;
    let status = loop {
        match rx.recv_timeout(POLL) {
            Ok(b) => m.feed(&b, on),
            Err(mpsc::RecvTimeoutError::Timeout) => {}
            Err(mpsc::RecvTimeoutError::Disconnected) => std::thread::sleep(POLL),
        }
        m.beat(on);
        match child.poll() {
            Ok(Some(st)) => break Some(st),
            Ok(None) => {}
            Err(()) => break None,
        }
        if !cancel.load(Ordering::SeqCst) {
            continue;
        }
        match asked {
            None => {
                child.signal(false);
                asked = Some(Instant::now());
            }
            Some(t) if !killed && t.elapsed() >= GRACE => {
                child.signal(true);
                killed = true;
            }
            _ => {}
        }
    };
    (status, asked.is_some())
}

fn drain(rx: &mpsc::Receiver<Vec<u8>>, m: &mut Meterer, on: &mut dyn FnMut(&Meter)) {
    let until = Instant::now() + DRAIN;
    while let Ok(b) = rx.recv_timeout(until.saturating_duration_since(Instant::now())) {
        m.feed(&b, on);
    }
}

fn ending(m: &mut Meterer, on: &mut dyn FnMut(&Meter), status: Option<Exit>, cancelled: bool) -> End {
    if m.out.finish() || m.fresh {
        on(&m.out.meter());
    }
    if cancelled {
        return End::Cancelled;
    }
    match status {
        Some((true, _)) => End::Done,
        Some((false, code)) => End::Failed(transfer::failure(code, m.out.tail())),
        None => End::Failed(transfer::failure(None, m.out.tail())),
    }
}

pub fn run(program: &str, args: &[String], tool: Tool, cancel: &AtomicBool, mut on: impl FnMut(&Meter)) -> End {
    guard(program);
    let spec = CommandSpec::new(program).args(args.iter()).env_remove("DISPLAY").env_remove("WAYLAND_DISPLAY");
    let spawned = match haetty_pty::spawn(&spec, PtySize::cells(COLS, ROWS), &options()) {
        Ok(s) => s,
        Err(e) => {
            log::warn!("transfers: no terminal for {program} ({e}): it runs on pipes, without its meter");
            return run_piped(program, args, tool, cancel, &mut on);
        }
    };
    let haetty_pty::Spawned { mut reader, writer, control, child } = spawned;
    let (tx, rx) = mpsc::channel::<Vec<u8>>();
    let pump = std::thread::Builder::new().name("haetty-transfer-out".into()).spawn(move || {
        let mut buf = [0u8; 8192];
        while let Ok(n @ 1..) = reader.read(&mut buf) {
            if tx.send(buf[..n].to_vec()).is_err() {
                break;
            }
        }
    });
    let mut m = Meterer::new(tool);
    let mut child = OnPty(child);
    let (status, cancelled) = supervise(&rx, &mut child, cancel, &mut m, &mut on);
    let status = status.or_else(|| child.0.wait().ok().map(|st| (st.success(), st.code)));
    drain(&rx, &mut m, &mut on);
    drop(control);
    drop(writer);
    if let Ok(p) = pump {
        let end = Instant::now() + DRAIN;
        while !p.is_finished() && Instant::now() < end {
            std::thread::sleep(POLL);
        }
    }
    ending(&mut m, &mut on, status, cancelled)
}

fn pipe_out(r: Option<impl Read + Send + 'static>, tx: mpsc::Sender<Vec<u8>>) {
    let Some(mut r) = r else { return };
    let _ = std::thread::Builder::new().name("haetty-transfer-out".into()).spawn(move || {
        let mut buf = [0u8; 8192];
        while let Ok(n @ 1..) = r.read(&mut buf) {
            if tx.send(buf[..n].to_vec()).is_err() {
                break;
            }
        }
    });
}

fn run_piped(program: &str, args: &[String], tool: Tool, cancel: &AtomicBool, on: &mut dyn FnMut(&Meter)) -> End {
    guard(program);
    let mut c = Command::new(program);
    c.args(args).env_remove("DISPLAY").env_remove("WAYLAND_DISPLAY");
    c.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
    crate::hosts::without_console_window(&mut c);
    #[cfg(unix)]
    std::os::unix::process::CommandExt::process_group(&mut c, 0);
    let mut child = match haetty_core::SpawnSerial::spawn_serial(&mut c) {
        Ok(ch) => OnPipes(ch),
        Err(e) => return End::Failed(format!("{program}: {e}")),
    };
    let (tx, rx) = mpsc::channel::<Vec<u8>>();
    pipe_out(child.0.stdout.take(), tx.clone());
    pipe_out(child.0.stderr.take(), tx);
    let mut m = Meterer::new(tool);
    let (status, cancelled) = supervise(&rx, &mut child, cancel, &mut m, on);
    let status =
        status.or_else(|| child.0.wait().ok().map(|st| (st.success(), st.code().and_then(|c| u32::try_from(c).ok()))));
    drain(&rx, &mut m, on);
    ending(&mut m, on, status, cancelled)
}

pub struct Job {
    pub cancel: Arc<AtomicBool>,
    pub thread: std::thread::JoinHandle<()>,
}

impl Job {
    pub fn stop(&self) {
        self.cancel.store(true, Ordering::SeqCst);
    }

    pub fn ended(&self) -> bool {
        self.thread.is_finished()
    }
}

pub fn start(
    id: u64,
    program: String,
    args: Vec<String>,
    tool: Tool,
    send: impl Fn(Event) + Send + 'static,
) -> std::io::Result<Job> {
    let cancel = Arc::new(AtomicBool::new(false));
    let flag = cancel.clone();
    let thread = std::thread::Builder::new().name("haetty-transfer".into()).spawn(move || {
        let end = run(&program, &args, tool, &flag, |m| send(Event::Progress(id, m.clone())));
        send(Event::Ended(id, end));
    })?;
    Ok(Job { cancel, thread })
}

pub fn end_all(jobs: &[&Job], limit: Duration) {
    for j in jobs {
        j.stop();
    }
    let until = Instant::now() + limit;
    while jobs.iter().any(|j| !j.ended()) && Instant::now() < until {
        std::thread::sleep(POLL);
    }
}

pub fn join_within(threads: Vec<std::thread::JoinHandle<()>>, limit: Duration) -> usize {
    let until = Instant::now() + limit;
    while threads.iter().any(|t| !t.is_finished()) && Instant::now() < until {
        std::thread::sleep(POLL);
    }
    let (done, left): (Vec<_>, Vec<_>) = threads.into_iter().partition(|t| t.is_finished());
    for t in done {
        let _ = t.join();
    }
    left.len()
}

static STOP: AtomicBool = AtomicBool::new(false);

#[cfg(unix)]
extern "C" fn on_signal(_: libc::c_int) {
    STOP.store(true, Ordering::SeqCst);
}

fn catch_signals() {
    #[cfg(unix)]
    unsafe {
        let h = on_signal as extern "C" fn(libc::c_int) as libc::sighandler_t;
        libc::signal(libc::SIGTERM, h);
        libc::signal(libc::SIGINT, h);
        libc::signal(libc::SIGHUP, h);
    }
}

pub const REFUSED: i32 = 3;
pub const CANCELLED: i32 = 143;

fn reply(input: &mut dyn BufRead, question: &str) -> String {
    print!("{question} ");
    let _ = std::io::stdout().flush();
    let mut line = String::new();
    let _ = input.read_line(&mut line);
    if !std::io::IsTerminal::is_terminal(&std::io::stdin()) {
        println!();
    }
    line.trim().to_ascii_lowercase()
}

fn stopped<T>(r: Result<T, String>) -> Result<T, i32> {
    match r {
        _ if STOP.load(Ordering::SeqCst) => {
            eprintln!("cancelled");
            Err(CANCELLED)
        }
        Ok(v) => Ok(v),
        Err(e) => {
            eprintln!("failed: {e}");
            Err(1)
        }
    }
}

fn run_here(plan: &transfer::Plan) -> i32 {
    let (program, args) = transfer::command(plan, &crate::hosts::config_args(), false);
    println!("{}", transfer::line(&program, &args));
    guard(&program);
    let mut c = Command::new(&program);
    c.args(&args);
    crate::hosts::without_console_window(&mut c);
    let mut child = match haetty_core::SpawnSerial::spawn_serial(&mut c) {
        Ok(ch) => ch,
        Err(e) => {
            eprintln!("failed: {program}: {e}");
            return 1;
        }
    };
    let mut asked: Option<Instant> = None;
    loop {
        match child.try_wait() {
            Ok(Some(_)) if asked.is_some() => {
                eprintln!("cancelled");
                return CANCELLED;
            }
            Ok(Some(st)) if st.success() => {
                println!("{}", plan.dir.done());
                return 0;
            }
            Ok(Some(st)) => {
                eprintln!(
                    "failed: {program} ended with {}",
                    st.code().map_or("a signal".into(), |c| format!("exit {c}"))
                );
                return 1;
            }
            Ok(None) => {}
            Err(e) => {
                eprintln!("failed: {e}");
                return 1;
            }
        }
        if STOP.load(Ordering::SeqCst) {
            match asked {
                None => {
                    #[cfg(unix)]
                    if let Ok(pid) = i32::try_from(child.id()) {
                        unsafe { libc::kill(pid, libc::SIGTERM) };
                    }
                    #[cfg(windows)]
                    let _ = child.kill();
                    asked = Some(Instant::now());
                }
                Some(t) if t.elapsed() >= GRACE => {
                    let _ = child.kill();
                }
                _ => {}
            }
        }
        std::thread::sleep(POLL);
    }
}

pub fn cli(c: &transfer::Cli, cfg: &crate::config::Config, input: &mut dyn BufRead) -> i32 {
    catch_signals();
    let shell = transfer::shell_of(cfg, &c.host);
    let batch = !c.ask;
    let home = transfer::home();
    let local = |p: &str| transfer::local(p, home.as_deref()).to_string_lossy().into_owned();
    let (from, to) = match c.dir {
        transfer::Dir::Send => (c.from.iter().map(|f| local(f)).collect::<Vec<_>>(), c.to.clone()),
        transfer::Dir::Get => (c.from.clone(), local(&c.to)),
    };
    if c.dir == transfer::Dir::Send {
        let missing = transfer::missing_local(&from);
        if !missing.is_empty() {
            eprintln!("haetty transfer: not here: {}", missing.join(", "));
            return 1;
        }
    }
    let names: Vec<String> = from.iter().map(|f| transfer::name_of(f)).collect();
    let checked = match c.dir {
        transfer::Dir::Send => check(&c.host, shell, Some(&to), &names, batch, &STOP),
        transfer::Dir::Get => check(&c.host, shell, None, &from, batch, &STOP),
    };
    let answer = match stopped(checked) {
        Ok(a) => a,
        Err(code) => return code,
    };
    let setting = c.tool.unwrap_or(cfg.transfer_tool);
    let tool = transfer::choose(setting, transfer::rsync_here(crate::hosts::on_path("rsync")), shell, answer.rsync);
    println!("tool: {}", tool.name());
    let next = match c.dir {
        transfer::Dir::Send => transfer::send_next(&answer, &from),
        transfer::Dir::Get => transfer::get_next(&answer, &from, std::path::Path::new(&to)),
    };
    let mut plan = transfer::Plan {
        dir: c.dir,
        host: c.host.clone(),
        from,
        to: to.clone(),
        tool,
        names: transfer::Names::Replace,
        shell,
        versions: versions(),
    };
    let place = transfer::place(&plan);
    let counting = c.ask && transfer::counts(&plan, &next);
    if counting {
        println!("counting what y replaces (an rsync dry run, at most {} s)", DRY.as_secs());
    }
    let count = match counting.then(|| dry_count(&plan, &STOP)) {
        None => transfer::Count::Unasked,
        Some(Ok(n)) => transfer::Count::Files(n),
        Some(Err(_)) if STOP.load(Ordering::SeqCst) => {
            eprintln!("cancelled");
            return CANCELLED;
        }
        Some(Err(_)) => transfer::Count::Unknown,
    };
    match next {
        transfer::Next::Start => {}
        transfer::Next::Missing(m) => {
            eprintln!("not on {}: {}", c.host, m.join(", "));
            return 1;
        }
        transfer::Next::Create
            if c.create || (c.ask && reply(input, &format!("{place} does not exist: create it? [y/N]")) == "y") =>
        {
            let made = match c.dir {
                transfer::Dir::Send => create(&c.host, shell, &to, batch, &STOP),
                transfer::Dir::Get => std::fs::create_dir_all(&to).map_err(|e| format!("{to}: {e}")),
            };
            if let Err(code) = stopped(made) {
                return code;
            }
            println!("created {place}");
        }
        transfer::Next::Create => {
            eprintln!("{place} does not exist (--create creates it)");
            return REFUSED;
        }
        transfer::Next::Replace { have, .. } if c.keep => plan.names = transfer::Names::Keep(have),
        transfer::Next::Replace { .. } if c.replace => {}
        transfer::Next::Replace { have, of } if c.ask => {
            let counted = transfer::count_words(count).map(|w| format!(" ({w})")).unwrap_or_default();
            let q = format!(
                "{} of {of} exist in {place}: {}{counted} · y: replace them, n: keep them and copy the rest, Enter: stop",
                have.len(),
                have.join(", ")
            );
            match reply(input, &q).as_str() {
                "y" => {}
                "n" => plan.names = transfer::Names::Keep(have),
                _ => {
                    eprintln!("nothing was copied");
                    return REFUSED;
                }
            }
        }
        transfer::Next::Replace { have, of } => {
            eprintln!(
                "{} of {of} exist in {place}: {} (--replace replaces them, --keep keeps them and copies the rest)",
                have.len(),
                have.join(", ")
            );
            return REFUSED;
        }
    }
    if let Err(e) = transfer::remote_ok(&plan) {
        eprintln!("failed: {e}");
        return 1;
    }
    let sources = transfer::sources(&plan);
    if sources.is_empty() {
        println!("nothing to copy: every name exists in {place}");
        return 0;
    }
    if c.ask {
        return run_here(&plan);
    }
    let (program, args) = transfer::command(&plan, &crate::hosts::config_args(), true);
    let mut row = crate::transferview::Row::new(0, c.dir, &c.host, &transfer::join_words(&c.from), &c.to);
    row.tool = Some(tool);
    if c.dir == transfer::Dir::Send && (plan.names == transfer::Names::Replace || tool == Tool::Scp) {
        row.total = Some(sources.iter().map(|f| transfer::local_size(std::path::Path::new(f))).sum());
    }
    row.state = crate::transferview::State::Running;
    row.started = Some(Instant::now());
    let end = run(&program, &args, tool, &STOP, |m| {
        row.meter = m.clone();
        println!("{}", row.right(Instant::now()));
    });
    row.ended = Some(Instant::now());
    match end {
        End::Done => {
            row.state = crate::transferview::State::Done;
            println!("{}", row.right(Instant::now()));
            0
        }
        End::Failed(why) => {
            eprintln!("failed: {why}");
            let decided: Vec<&str> = [(c.keep, "--keep"), (c.replace, "--replace"), (c.create, "--create")]
                .into_iter()
                .filter_map(|(on, w)| on.then_some(w))
                .collect();
            let words = transfer::cli_words(&plan, Some(setting), &decided);
            eprintln!("in a terminal, where ssh can ask: haetty {}", transfer::line("", &words).trim_start());
            1
        }
        End::Cancelled => {
            eprintln!("cancelled");
            CANCELLED
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(windows)]
    #[test]
    fn a_transfer_and_an_ssh_command_wait_while_another_program_is_being_started() {
        use std::process::Command;
        let quick = || {
            let mut c = Command::new("cmd.exe");
            c.args(["/d", "/c", "exit 3"]).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
            c
        };
        let limit = Duration::from_secs(60);
        type Run = Box<dyn FnOnce() -> i32 + Send>;
        let runs: [(&str, Run); 2] = [
            (
                "a transfer's command",
                Box::new(move || run_cancellable(quick(), "x", limit, &AtomicBool::new(false)).unwrap().0),
            ),
            (
                "an ssh command",
                Box::new(move || crate::remote_install::run_limited(quick(), "x", None, limit).unwrap().code),
            ),
        ];
        for (name, run) in runs {
            let starting = haetty_pty::starting();
            let (tell, told) = mpsc::channel();
            let waiting = std::thread::spawn(move || tell.send(run()).unwrap());
            assert!(told.recv_timeout(Duration::from_secs(2)).is_err(), "{name} started inside another start's moment");
            drop(starting);
            assert_eq!(told.recv_timeout(limit), Ok(3), "{name}");
            waiting.join().unwrap();
        }
    }

    #[cfg(unix)]
    fn sh(script: &str) -> Vec<String> {
        vec!["-c".into(), script.into()]
    }

    #[test]
    #[should_panic(expected = "a unit test reached the real scp")]
    fn unit_tests_cannot_reach_the_real_tools() {
        run("scp", &[], Tool::Scp, &AtomicBool::new(false), |_| {});
    }

    #[test]
    #[should_panic(expected = "a unit test reached the real ssh")]
    fn unit_tests_cannot_reach_the_real_ssh() {
        let _ = check("pauli", RemoteShell::Posix, Some("~"), &[], true, &AtomicBool::new(false));
    }

    #[test]
    #[should_panic(expected = "a unit test reached the real rsync")]
    fn unit_tests_cannot_reach_the_real_rsync_dry_run() {
        let plan = transfer::Plan {
            dir: transfer::Dir::Send,
            host: "pauli".into(),
            from: vec!["/data/run-12".into()],
            to: "~/runs".into(),
            tool: Tool::Rsync,
            names: transfer::Names::Replace,
            shell: RemoteShell::Posix,
            versions: transfer::Versions::default(),
        };
        let _ = dry_count(&plan, &AtomicBool::new(false));
    }

    #[cfg(unix)]
    #[test]
    fn a_fake_s_progress_comes_through_the_terminal_at_most_four_times_a_second() {
        let script = "for i in 1 2 3 4 5 6 7 8 9 10; do printf '%s  %s%%  1.00MB/s  0:00:01\\r' $((i*1000)) $((i*10)); sleep 0.05; done";
        let mut seen = vec![];
        let t0 = Instant::now();
        let end =
            run("sh", &sh(script), Tool::Rsync, &AtomicBool::new(false), |m| seen.push((t0.elapsed(), m.clone())));
        assert_eq!(end, End::Done);
        assert_eq!(seen.last().unwrap().1.pct, Some(100), "{seen:?}");
        assert_eq!(seen.last().unwrap().1.done, 10_000);
        assert!(seen.len() <= 5, "throttled: {} updates in {:?}", seen.len(), t0.elapsed());
        let end =
            run("sh", &sh("[ -t 1 ] && echo 'on a terminal'; exit 3"), Tool::Scp, &AtomicBool::new(false), |_| {});
        assert_eq!(end, End::Failed("on a terminal".into()), "scp's meter needs a terminal: it has one");
        let end = run(
            "sh",
            &sh("echo 'Permission denied (publickey).' >&2; exit 255"),
            Tool::Scp,
            &AtomicBool::new(false),
            |_| {},
        );
        assert_eq!(end, End::Failed("the login was refused: Permission denied (publickey).".into()));
        let end = run("/no/such/program", &[], Tool::Scp, &AtomicBool::new(false), |_| {});
        assert!(matches!(end, End::Failed(_)), "{end:?}");
    }

    #[cfg(unix)]
    #[test]
    fn cancel_ends_the_whole_group_and_a_child_that_ignores_term_is_killed_after_three_seconds() {
        let dir = haetty_testkit::run_dir("transferrun-cancel");
        let pids = dir.join("pids");
        let script = format!(
            "sleep 60 & echo $! > {0}; trap '' TERM; echo $$ >> {0}; while :; do sleep 1; done",
            pids.display()
        );
        let flag = Arc::new(AtomicBool::new(false));
        let (f2, s2) = (flag.clone(), script.clone());
        let t = std::thread::spawn(move || run("sh", &sh(&s2), Tool::Scp, &f2, |_| {}));
        haetty_testkit::wait_until("the fake wrote its pids", Duration::from_secs(10), || {
            std::fs::read_to_string(&pids).is_ok_and(|s| s.lines().count() == 2)
        });
        let listed: Vec<u32> =
            std::fs::read_to_string(&pids).unwrap().lines().map(|l| l.trim().parse().unwrap()).collect();
        let t0 = Instant::now();
        flag.store(true, Ordering::SeqCst);
        let end = t.join().unwrap();
        let took = t0.elapsed();
        assert_eq!(end, End::Cancelled);
        assert!(took >= GRACE && took < GRACE + Duration::from_secs(3), "{took:?}");
        for pid in listed {
            haetty_testkit::wait_until("the group ended", Duration::from_secs(5), || {
                std::fs::read_to_string(format!("/proc/{pid}/stat"))
                    .map_or(true, |s| s.rsplit_once(')').is_some_and(|(_, r)| r.trim_start().starts_with(['Z', 'X'])))
            });
        }
        let quick = Arc::new(AtomicBool::new(true));
        let t0 = Instant::now();
        assert_eq!(run("sh", &sh("sleep 30"), Tool::Rsync, &quick, |_| {}), End::Cancelled);
        assert!(t0.elapsed() < GRACE, "a program that ends on TERM ends at once: {:?}", t0.elapsed());
        haetty_testkit::remove_dir_all(&dir);
    }

    #[cfg(unix)]
    #[test]
    fn a_stopped_group_wait_ends_what_the_tool_started_and_a_plain_one_only_the_tool() {
        let dir = haetty_testkit::run_dir("transferrun-dry-stop");
        for (group, name) in [(true, "group"), (false, "plain")] {
            let pid = dir.join(name);
            let mut c = Command::new("sh");
            c.args(sh(&format!("sleep 60 & echo $! > {}; wait", pid.display())));
            c.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
            std::os::unix::process::CommandExt::process_group(&mut c, 0);
            let mut child = c.spawn().unwrap();
            haetty_testkit::wait_until("the fake wrote its pid", Duration::from_secs(10), || {
                std::fs::read_to_string(&pid).is_ok_and(|s| s.trim().parse::<u32>().is_ok())
            });
            let grandchild: u32 = std::fs::read_to_string(&pid).unwrap().trim().parse().unwrap();
            let t0 = Instant::now();
            let r = wait_cancellable(&mut child, "sh", Duration::from_secs(30), &AtomicBool::new(true), group);
            assert_eq!(r, Err("cancelled".into()));
            assert!(t0.elapsed() < Duration::from_secs(2), "{:?}", t0.elapsed());
            let gone = || {
                std::fs::read_to_string(format!("/proc/{grandchild}/stat"))
                    .map_or(true, |s| s.rsplit_once(')').is_some_and(|(_, r)| r.trim_start().starts_with(['Z', 'X'])))
            };
            if group {
                haetty_testkit::wait_until("the grandchild ended with the group", Duration::from_secs(5), gone);
            } else {
                std::thread::sleep(Duration::from_millis(200));
                assert!(!gone(), "a plain wait signals the tool alone");
                signal_group(Some(child.id()), true);
            }
        }
        haetty_testkit::remove_dir_all(&dir);
    }

    #[test]
    fn join_within_waits_for_threads_that_end_and_counts_one_that_does_not() {
        let stop = Arc::new(AtomicBool::new(false));
        let quick: Vec<_> = (0..3)
            .map(|_| {
                let s = stop.clone();
                std::thread::spawn(move || {
                    while !s.load(Ordering::SeqCst) {
                        std::thread::sleep(Duration::from_millis(5));
                    }
                })
            })
            .collect();
        stop.store(true, Ordering::SeqCst);
        assert_eq!(join_within(quick, Duration::from_secs(5)), 0);
        let held = Arc::new(AtomicBool::new(false));
        let h = held.clone();
        let slow = std::thread::spawn(move || {
            while !h.load(Ordering::SeqCst) {
                std::thread::sleep(Duration::from_millis(5));
            }
        });
        let t0 = Instant::now();
        assert_eq!(join_within(vec![slow], Duration::from_millis(100)), 1);
        assert!(t0.elapsed() >= Duration::from_millis(100) && t0.elapsed() < Duration::from_secs(2));
        held.store(true, Ordering::SeqCst);
        assert_eq!(join_within(vec![], Duration::from_secs(1)), 0);
    }

    #[test]
    fn split_utf8_stays_whole() {
        let mut t = Text::default();
        let b = "é".as_bytes();
        assert_eq!(t.take(&b[..1]), "");
        assert_eq!(t.take(&b[1..]), "é");
    }

    #[test]
    fn the_check_s_ssh_has_batch_mode_a_connect_time_and_the_config() {
        let a = ssh_args("pauli", "echo end", true);
        let n = a.len();
        assert_eq!(a[n - 6..], ["-oBatchMode=yes", "-oConnectTimeout=8", "-T", "--", "pauli", "echo end"]);
        assert_eq!(a[..n - 6], crate::hosts::config_args()[..]);
        let t = ssh_args("pauli", "echo end", false);
        assert!(!t.iter().any(|w| w.contains("BatchMode")), "in a tab ssh may ask: {t:?}");
        assert!(ask("-oProxyCommand=x", "true", true, &AtomicBool::new(false)).is_err());
        assert_eq!(versions(), transfer::Versions::default(), "unit tests run no ssh -V");
    }

    #[cfg(unix)]
    #[test]
    fn a_waiting_question_ends_when_it_is_cancelled() {
        let mut c = Command::new("sh");
        c.args(["-c", "sleep 30"]).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
        let flag = Arc::new(AtomicBool::new(false));
        let f2 = flag.clone();
        let t0 = Instant::now();
        let t = std::thread::spawn(move || run_cancellable(c, "sh", Duration::from_secs(60), &f2));
        std::thread::sleep(Duration::from_millis(200));
        flag.store(true, Ordering::SeqCst);
        assert_eq!(t.join().unwrap(), Err("cancelled".into()));
        assert!(t0.elapsed() < Duration::from_secs(5), "{:?}", t0.elapsed());
        let mut c = Command::new("sh");
        c.args(["-c", "echo out; echo err >&2; exit 4"])
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        assert_eq!(
            run_cancellable(c, "sh", Duration::from_secs(20), &AtomicBool::new(false)),
            Ok((4, "out\n".into(), "err\n".into()))
        );
    }

    #[cfg(unix)]
    #[test]
    fn a_quiet_tool_still_reports_every_second_so_the_elapsed_time_moves() {
        let mut seen = 0;
        let end = run("sh", &sh("sleep 2.3"), Tool::Scp, &AtomicBool::new(false), |_| seen += 1);
        assert_eq!(end, End::Done);
        assert!((2..=4).contains(&seen), "{seen} reports in 2.3 s");
    }

    #[cfg(unix)]
    #[test]
    fn without_a_terminal_the_tool_runs_on_pipes_and_is_cancelled_the_same_way() {
        let script =
            "printf '1,000  10%%  1.00MB/s  0:00:01\\r'; printf '2,000  100%%  1.00MB/s  0:00:01\\n'; echo 'warn' >&2";
        let mut last = Meter::default();
        let end = run_piped("sh", &sh(script), Tool::Rsync, &AtomicBool::new(false), &mut |m| last = m.clone());
        assert_eq!(end, End::Done);
        assert_eq!((last.done, last.pct), (2000, Some(100)));
        let end =
            run_piped("sh", &sh("echo 'no such file' >&2; exit 23"), Tool::Rsync, &AtomicBool::new(false), &mut |_| {});
        assert_eq!(end, End::Failed("no such file".into()));
        let flag = Arc::new(AtomicBool::new(false));
        let f2 = flag.clone();
        let t = std::thread::spawn(move || run_piped("sh", &sh("sleep 30 & wait"), Tool::Scp, &f2, &mut |_| {}));
        std::thread::sleep(Duration::from_millis(300));
        let t0 = Instant::now();
        flag.store(true, Ordering::SeqCst);
        assert_eq!(t.join().unwrap(), End::Cancelled);
        assert!(t0.elapsed() < GRACE + Duration::from_secs(2), "{:?}", t0.elapsed());
        assert_eq!(
            run_piped("/no/such/program", &[], Tool::Scp, &AtomicBool::new(false), &mut |_| {}),
            End::Failed("/no/such/program: No such file or directory (os error 2)".into())
        );
    }
}
