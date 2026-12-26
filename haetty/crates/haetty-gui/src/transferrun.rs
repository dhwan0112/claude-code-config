use std::io::Read;
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc;
use std::sync::Arc;
use std::time::{Duration, Instant};

use haetty_pty::{ChildProcess, CommandSpec, PtySize};

use crate::config::RemoteShell;
use crate::transfer::{self, Answer, Meter, Reader, Tool};

pub const CONNECT_SECS: u64 = 8;
pub const GRACE: Duration = Duration::from_secs(3);
pub const EVERY: Duration = Duration::from_millis(250);
const POLL: Duration = Duration::from_millis(20);
const DRAIN: Duration = Duration::from_millis(500);
const COLS: u16 = 200;
const ROWS: u16 = 24;

#[derive(Debug)]
pub enum Event {
    Checked(u64, Result<Answer, String>),
    Created(u64, Result<(), String>),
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

pub fn ssh_args(host: &str, remote: &str) -> Vec<String> {
    let mut a = crate::hosts::config_args();
    a.extend(["-oBatchMode=yes".to_string(), format!("-oConnectTimeout={CONNECT_SECS}"), "-T".into(), "--".into()]);
    a.push(host.to_string());
    a.push(remote.to_string());
    a
}

pub fn ask(host: &str, remote: &str) -> Result<String, String> {
    if !crate::hostrun::host_ok(host) {
        return Err(format!("{host:?} is not a host name"));
    }
    guard("ssh");
    let mut c = Command::new("ssh");
    c.args(ssh_args(host, remote)).env_remove("DISPLAY").env_remove("WAYLAND_DISPLAY");
    crate::hosts::without_console_window(&mut c);
    c.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
    let limit = Duration::from_secs(CONNECT_SECS * 4);
    let a = crate::remote_install::run_limited(c, host, None, limit)?;
    if a.code == 0 {
        return Ok(a.out);
    }
    let lines: Vec<String> = a.err.lines().map(str::trim).filter(|l| !l.is_empty()).map(String::from).collect();
    Err(transfer::failure(u32::try_from(a.code).ok(), &lines))
}

pub fn check(host: &str, shell: RemoteShell, base: Option<&str>, paths: &[String]) -> Result<Answer, String> {
    let cmd = transfer::check_command(shell, base, paths)?;
    let out = ask(host, &cmd)?;
    transfer::parse_answer(&out).ok_or_else(|| format!("{host}: the check gave no answer"))
}

pub fn create(host: &str, shell: RemoteShell, dest: &str) -> Result<(), String> {
    ask(host, &transfer::mkdir_command(shell, dest)?).map(|_| ())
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
fn signal(child: &dyn ChildProcess, kill: bool) {
    if let Some(pid) = child.pid().and_then(|p| i32::try_from(p).ok()).filter(|p| *p > 1) {
        let sig = if kill { libc::SIGKILL } else { libc::SIGTERM };
        unsafe { libc::kill(-pid, sig) };
    }
}

#[cfg(windows)]
fn signal(child: &mut dyn ChildProcess) {
    let _ = child.kill();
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

pub fn run(program: &str, args: &[String], tool: Tool, cancel: &AtomicBool, mut on: impl FnMut(&Meter)) -> End {
    guard(program);
    let spec = CommandSpec::new(program).args(args.iter()).env_remove("DISPLAY").env_remove("WAYLAND_DISPLAY");
    let spawned = match haetty_pty::spawn(&spec, PtySize::cells(COLS, ROWS), &options()) {
        Ok(s) => s,
        Err(e) => return End::Failed(format!("{program}: {e}")),
    };
    let haetty_pty::Spawned { mut reader, writer, control, mut child } = spawned;
    let (tx, rx) = mpsc::channel::<Vec<u8>>();
    let pump = std::thread::Builder::new().name("haetty-transfer-out".into()).spawn(move || {
        let mut buf = [0u8; 8192];
        while let Ok(n @ 1..) = reader.read(&mut buf) {
            if tx.send(buf[..n].to_vec()).is_err() {
                break;
            }
        }
    });
    let mut out = Reader::new(tool);
    let mut text = Text::default();
    let mut sent: Option<Instant> = None;
    let mut fresh = false;
    let mut feed = |b: &[u8], out: &mut Reader, on: &mut dyn FnMut(&Meter)| {
        fresh |= out.feed(&text.take(b));
        if fresh && sent.is_none_or(|t| t.elapsed() >= EVERY) {
            on(&out.meter());
            sent = Some(Instant::now());
            fresh = false;
        }
    };
    let mut asked: Option<Instant> = None;
    let mut killed = false;
    let status = loop {
        match rx.recv_timeout(POLL) {
            Ok(b) => feed(&b, &mut out, &mut on),
            Err(mpsc::RecvTimeoutError::Timeout | mpsc::RecvTimeoutError::Disconnected) => {}
        }
        match child.try_wait() {
            Ok(Some(st)) => break Some(st),
            Ok(None) => {}
            Err(_) => break None,
        }
        if !cancel.load(Ordering::SeqCst) {
            if pump.is_err() {
                std::thread::sleep(POLL);
            }
            continue;
        }
        #[cfg(unix)]
        match asked {
            None => {
                signal(child.as_ref(), false);
                asked = Some(Instant::now());
            }
            Some(t) if !killed && t.elapsed() >= GRACE => {
                signal(child.as_ref(), true);
                killed = true;
            }
            _ => {}
        }
        #[cfg(windows)]
        if asked.is_none() {
            signal(child.as_mut());
            asked = Some(Instant::now());
            killed = true;
        }
    };
    let status = status.or_else(|| child.wait().ok());
    let until = Instant::now() + DRAIN;
    while let Ok(b) = rx.recv_timeout(until.saturating_duration_since(Instant::now())) {
        feed(&b, &mut out, &mut on);
    }
    drop(control);
    drop(writer);
    if let Ok(p) = pump {
        let end = Instant::now() + DRAIN;
        while !p.is_finished() && Instant::now() < end {
            std::thread::sleep(POLL);
        }
    }
    if out.finish() || fresh {
        on(&out.meter());
    }
    let _ = killed;
    if asked.is_some() {
        return End::Cancelled;
    }
    match status {
        Some(st) if st.success() => End::Done,
        Some(st) => End::Failed(transfer::failure(st.code, out.tail())),
        None => End::Failed(transfer::failure(None, out.tail())),
    }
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

pub fn cli(c: &transfer::Cli, cfg: &crate::config::Config) -> i32 {
    catch_signals();
    let shell = cfg.ssh_host(&c.host).shell;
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
        transfer::Dir::Send => check(&c.host, shell, Some(&to), &names),
        transfer::Dir::Get => check(&c.host, shell, None, &from),
    };
    let answer = match checked {
        Ok(a) => a,
        Err(e) => {
            eprintln!("failed: {e}");
            return 1;
        }
    };
    if STOP.load(Ordering::SeqCst) {
        eprintln!("cancelled");
        return CANCELLED;
    }
    let tool =
        transfer::choose(c.tool.unwrap_or(cfg.transfer_tool), crate::hosts::on_path("rsync"), shell, answer.rsync);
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
    };
    let place = transfer::place(&plan);
    match next {
        transfer::Next::Start => {}
        transfer::Next::Missing(m) => {
            eprintln!("not on {}: {}", c.host, m.join(", "));
            return 1;
        }
        transfer::Next::Create if c.create => {
            let made = match c.dir {
                transfer::Dir::Send => create(&c.host, shell, &to),
                transfer::Dir::Get => std::fs::create_dir_all(&to).map_err(|e| format!("{to}: {e}")),
            };
            if let Err(e) = made {
                eprintln!("failed: {e}");
                return 1;
            }
            println!("created {place}");
        }
        transfer::Next::Create => {
            eprintln!("{place} does not exist (--create creates it)");
            return REFUSED;
        }
        transfer::Next::Replace { have, .. } if c.keep => plan.names = transfer::Names::Keep(have),
        transfer::Next::Replace { .. } if c.replace => {}
        transfer::Next::Replace { have, of } => {
            eprintln!(
                "{} of {of} exist in {place}: {} (--replace replaces them, --keep keeps them and copies the rest)",
                have.len(),
                have.join(", ")
            );
            return REFUSED;
        }
    }
    let sources = transfer::sources(&plan);
    if sources.is_empty() {
        println!("nothing to copy: every name exists in {place}");
        return 0;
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
            let (p, a) = transfer::command(&plan, &crate::hosts::config_args(), false);
            eprintln!("in a terminal, where ssh can ask: {}", transfer::line(&p, &a));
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
        let _ = check("pauli", RemoteShell::Posix, Some("~"), &[]);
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

    #[test]
    fn split_utf8_stays_whole() {
        let mut t = Text::default();
        let b = "é".as_bytes();
        assert_eq!(t.take(&b[..1]), "");
        assert_eq!(t.take(&b[1..]), "é");
    }

    #[test]
    fn the_check_s_ssh_has_batch_mode_a_connect_time_and_the_config() {
        let a = ssh_args("pauli", "echo end");
        let n = a.len();
        assert_eq!(a[n - 6..], ["-oBatchMode=yes", "-oConnectTimeout=8", "-T", "--", "pauli", "echo end"]);
        assert_eq!(a[..n - 6], crate::hosts::config_args()[..]);
        assert!(ask("-oProxyCommand=x", "true").is_err());
    }
}
