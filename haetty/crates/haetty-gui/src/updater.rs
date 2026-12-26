use std::path::PathBuf;
use std::sync::mpsc::{channel, Sender};
use std::time::{Duration, Instant};

use haetty_update::flow::{self, Done, Found, Origin, Release};
use haetty_update::layout::{self, Form};
use haetty_update::state::{self, Check};
use haetty_update::version::Version;

pub const FIRST_CHECK: Duration = Duration::from_secs(30);

pub fn current() -> Version {
    Version::parse(env!("HAETTY_BUILD_VERSION")).unwrap_or(Version { major: 0, minor: 0, patch: 0, pre: vec![] })
}

pub fn dir() -> PathBuf {
    flow::dir(&haetty_proto::paths::state_dir())
}

pub fn form() -> Form {
    layout::detect(&haetty_proto::product::exe_path(), &haetty_proto::product::instance())
}

pub fn may_check(form: &Form) -> bool {
    let test_asked = cfg!(feature = "update-test") && std::env::var_os("HAETTY_UPDATE_TEST").is_some_and(|v| v == "1");
    if test_asked {
        return true;
    }
    !matches!(form, Form::Dev(_)) && haetty_proto::product::env_os("TEST_TMP").is_none()
}

pub fn my_name(form: &Form) -> Option<String> {
    match form {
        Form::Versioned { current, .. } => Some(current.clone()),
        Form::Single { .. } => Some("single".into()),
        _ => None,
    }
}

#[derive(Debug)]
pub enum Event {
    Checked(Result<Found, String>),
    Progress(u64, u64),
    Installed(Result<Done, String>),
}

enum Cmd {
    Check { url: String },
    Install { keep: usize },
}

pub struct Updater {
    tx: Sender<Cmd>,
    pub form: Form,
    pub release: Option<Release>,
    pub done: Option<Done>,
    pub busy: bool,
    pub progress: Option<String>,
    pub last: Check,
    pub next_check: Option<Instant>,
    pub confirm_at: Option<Instant>,
    pub note: Option<String>,
    force_first: bool,
}

impl Updater {
    pub fn start(send: impl Fn(Event) + Send + 'static, watch: bool) -> Updater {
        let (tx, rx) = channel::<Cmd>();
        let form = form();
        let state_dir = dir();
        let f2 = form.clone();
        std::thread::Builder::new()
            .name("updater".into())
            .spawn(move || {
                let mut release: Option<Release> = None;
                for cmd in rx {
                    match cmd {
                        Cmd::Check { url } => {
                            let origin = Origin::of(&url);
                            log::debug!("update check: asking {}", origin.hosts().join(" "));
                            let https = haetty_update::net::Https::new(origin.hosts(), haetty_update::net::TIMEOUT);
                            let r = flow::check(&https, &origin, &current(), &haetty_update::sign::trusted());
                            if let Ok(Found::Newer(rel)) = &r {
                                release = Some((**rel).clone());
                            }
                            log::info!(
                                "update check: {}",
                                match &r {
                                    Ok(Found::UpToDate(v)) => format!("up to date (latest {v})"),
                                    Ok(Found::Newer(rel)) => format!("{} available", rel.manifest.version),
                                    Err(e) => format!("failed: {}", flow::loggable(e)),
                                }
                            );
                            send(Event::Checked(r));
                        }
                        Cmd::Install { keep } => {
                            let r = (|| {
                                let rel = release.clone().ok_or("check first")?;
                                if !haetty_update::sign::have_release_key() {
                                    return Err(
                                        "this build has no release key: install the new version by hand".to_string()
                                    );
                                }
                                let https = haetty_update::net::Https::new(
                                    Origin::of(&rel.base)
                                        .hosts()
                                        .into_iter()
                                        .chain(flow::GITHUB_HOSTS.iter().map(|h| h.to_string()))
                                        .collect(),
                                    Duration::from_secs(600),
                                );
                                let files =
                                    flow::download(&https, &rel, &state_dir, &mut |d, t| send(Event::Progress(d, t)))?;
                                flow::install(&f2, &rel, &files, &state_dir, keep)
                            })();
                            log::info!(
                                "update install: {}",
                                match &r {
                                    Ok(d) => format!("{} installed (before: {})", d.new, d.previous),
                                    Err(e) => format!("not installed: {e}"),
                                }
                            );
                            send(Event::Installed(r));
                        }
                    }
                }
            })
            .expect("updater thread");
        let last = Check::load(&dir());
        let note = state::take_note(&dir());
        if let Some(me) = my_name(&form) {
            state::mark_up(&dir(), &me);
        }
        let test_first: Option<u64> = std::env::var("HAETTY_UPDATE_TEST_FIRST_MS")
            .ok()
            .filter(|_| cfg!(feature = "update-test"))
            .and_then(|v| v.parse().ok());
        let first = test_first.map_or(FIRST_CHECK, Duration::from_millis);
        let next_check = Some(Instant::now() + first);
        Updater {
            tx,
            form,
            release: None,
            done: None,
            busy: false,
            progress: None,
            last,
            next_check,
            confirm_at: watch.then(|| Instant::now() + state::CONFIRM_AFTER),
            note,
            force_first: test_first.is_some(),
        }
    }

    pub fn check(&mut self, url: &str) {
        if self.busy {
            return;
        }
        self.busy = true;
        self.progress = Some("checking…".into());
        let _ = self.tx.send(Cmd::Check { url: url.to_string() });
    }

    pub fn install(&mut self, keep: usize) {
        if self.busy || self.release.is_none() {
            return;
        }
        self.busy = true;
        self.progress = Some("downloading…".into());
        let _ = self.tx.send(Cmd::Install { keep });
    }

    pub fn handle(&mut self, ev: Event) {
        let now = haetty_update::now_ms();
        match ev {
            Event::Checked(r) => {
                self.busy = false;
                self.progress = None;
                self.last.last_ms = now;
                match r {
                    Ok(Found::UpToDate(v)) => {
                        self.last.failures = 0;
                        self.last.latest.clear();
                        self.last.note = format!("no newer version (latest {v})");
                        self.release = None;
                    }
                    Ok(Found::Newer(rel)) => {
                        self.last.failures = 0;
                        self.last.latest = rel.manifest.version.to_string();
                        self.last.note = format!("{} available", rel.manifest.version);
                        self.release = Some(*rel);
                    }
                    Err(e) => {
                        self.last.failures = self.last.failures.saturating_add(1);
                        self.last.note = format!("failed: {}", flow::loggable(&e));
                    }
                }
                let _ = self.last.save(&dir());
            }
            Event::Progress(d, t) => {
                let mb = |b: u64| b as f64 / 1_048_576.0;
                self.progress = Some(if t > 0 {
                    format!("downloading {:.1} of {:.1} MB", mb(d), mb(t))
                } else {
                    format!("downloading {:.1} MB", mb(d))
                });
            }
            Event::Installed(r) => {
                self.busy = false;
                match r {
                    Ok(d) => {
                        self.progress = None;
                        self.done = Some(d);
                    }
                    Err(e) => self.progress = Some(format!("not installed: {e}")),
                }
            }
        }
    }

    pub fn due(&mut self, now: Instant, enabled: bool) -> Option<bool> {
        let t = self.next_check?;
        if now < t {
            return Some(false);
        }
        let wait_ms = if std::mem::take(&mut self.force_first) {
            0
        } else {
            self.last.next_due_ms().saturating_sub(haetty_update::now_ms())
        };
        if !enabled || wait_ms > 0 {
            self.next_check = Some(now + Duration::from_millis(wait_ms.max(3_600_000)));
            return Some(false);
        }
        self.next_check = Some(now + state::EVERY);
        Some(true)
    }

    pub fn rollback_target(&self) -> Option<String> {
        match &self.form {
            Form::Versioned { opt, link, current } => {
                layout::list(opt, link).into_iter().find(|v| v.name() != current).map(|v| v.name().to_string())
            }
            Form::Single { exe } => {
                let old = exe.with_file_name(format!("{}.old", exe.file_name()?.to_string_lossy()));
                old.is_file().then(|| "the version before (beside the executable)".into())
            }
            _ => None,
        }
    }

    pub fn blocked(&self, rel: &Release) -> Option<String> {
        if let Some(b) = &rel.blocked {
            return Some(b.clone());
        }
        if let Some(r) = self.form.refusal() {
            return Some(r);
        }
        (!haetty_update::sign::have_release_key()).then(|| "this build has no release key: install it by hand".into())
    }
}

pub fn start_guard() -> bool {
    let form = form();
    let Some(me) = my_name(&form) else { return false };
    let d = dir();
    match state::begin_start(&d, &me) {
        state::Start::Normal => {
            if let Form::Single { exe } = &form {
                layout::clean_old(exe);
                layout::clean_old(&exe.with_file_name(layout::headless_name()));
            }
            false
        }
        state::Start::Watch => true,
        state::Start::RollBack { new, previous } => {
            let back = match &form {
                Form::Versioned { opt, link, .. } => layout::activate(opt, link, &previous).map(|_| link.clone()),
                Form::Single { exe } => layout::rollback_single(exe).map(|_| exe.clone()),
                _ => return false,
            };
            match back {
                Ok(launcher) => {
                    let note = format!("{new} did not stay up for 20 s: rolled back to {previous}");
                    log::warn!("update: {note}");
                    state::set_note(&d, &note);
                    relaunch(&launcher);
                }
                Err(e) => {
                    log::error!("update: rollback to {previous} failed: {e}");
                    false
                }
            }
        }
    }
}

pub fn relaunch(launcher: &std::path::Path) -> ! {
    let args: Vec<String> = std::env::args().skip(1).collect();
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        let e = std::process::Command::new(launcher).args(&args).exec();
        log::error!("update: could not start {}: {e}", launcher.display());
        std::process::exit(1)
    }
    #[cfg(not(unix))]
    {
        let _ = std::process::Command::new(launcher).args(&args).spawn();
        std::process::exit(0)
    }
}

pub fn launcher(form: &Form) -> PathBuf {
    match form {
        Form::Versioned { link, .. } if cfg!(windows) => link.join(layout::exe_name()),
        Form::Versioned { link, .. } => link.clone(),
        _ => haetty_proto::product::exe_path(),
    }
}

pub struct Restart {
    pub form: Form,
    pub previous: Option<String>,
    pub daemon_pid: u32,
    pub release_protocol: Option<u32>,
    pub others: usize,
}

#[derive(Debug, PartialEq, Eq)]
pub enum AfterWait {
    StartNew,
    KeepRunning { sessions: usize },
}

pub fn after_wait(release_protocol: Option<u32>, daemon_running: bool, sessions: usize) -> AfterWait {
    match release_protocol {
        Some(p) if daemon_running && p != haetty_proto::wire::VERSION => AfterWait::KeepRunning { sessions },
        _ => AfterWait::StartNew,
    }
}

pub fn other_sessions(mine: &[&str], live: &[haetty_proto::SessionInfo]) -> usize {
    live.iter().filter(|s| !mine.contains(&s.id.as_str())).count()
}

pub fn waiting_note(sessions: usize) -> String {
    format!("the new version waits: {sessions} session(s) still run")
}

fn start_running_again(form: &Form, sessions: usize) -> bool {
    let Form::Versioned { opt, current, .. } = form else { return false };
    let exe = opt.join(current).join(layout::exe_name());
    if !exe.exists() {
        return false;
    }
    let note = waiting_note(sessions);
    log::warn!(
        "restart: the daemon still runs with another protocol; {current} started again, the update stays ready: {note}"
    );
    state::set_note(&dir(), &note);
    match std::process::Command::new(&exe).process_group_if_unix().spawn() {
        Ok(c) => {
            log::info!("restart: {current} started again (pid {})", c.id());
            true
        }
        Err(e) => {
            log::error!("restart: {current} did not start again: {e}");
            false
        }
    }
}

pub fn restart_after_close(r: Restart) {
    let Restart { form, previous, daemon_pid, release_protocol, others } = r;
    let form = &form;
    let deadline = Instant::now() + Duration::from_secs(15);
    let daemon = crate::wait::PidWatch::new(daemon_pid);
    while Instant::now() < deadline && !daemon.ended().unwrap_or(true) {
        std::thread::sleep(Duration::from_millis(250));
    }
    let running = !daemon.ended().unwrap_or(true);
    if running {
        log::warn!("restart: the daemon {daemon_pid} still runs after 15 s (another window?)");
    }
    if let AfterWait::KeepRunning { sessions } = after_wait(release_protocol, running, others) {
        if start_running_again(form, sessions) {
            return;
        }
    }
    let exe = launcher(form);
    let new_name = std::fs::read_to_string(state::pending_path(&dir()))
        .ok()
        .and_then(|t| t.lines().find_map(|l| l.strip_prefix("new=").map(str::to_string)))
        .unwrap_or_default();
    let _ = state::take_up(&dir(), "");
    let mut cmd = std::process::Command::new(&exe);
    cmd.stdin(std::process::Stdio::null()).stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null());
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        cmd.process_group(0);
    }
    let started = Instant::now();
    let mut child = match cmd.spawn() {
        Ok(c) => c,
        Err(e) => {
            log::error!("restart: {} did not start: {e}", exe.display());
            return;
        }
    };
    log::info!("restart: {} started (pid {})", exe.display(), child.id());
    while started.elapsed() < state::CONFIRM_AFTER {
        if let Ok(Some(st)) = child.try_wait() {
            if state::take_up(&dir(), &new_name) {
                log::info!(
                    "restart: the new window closed by itself after {:?} ({st}); it had started",
                    started.elapsed()
                );
                return;
            }
            log::warn!("restart: the new version ended after {:?} ({st})", started.elapsed());
            let d = dir();
            if let (Form::Versioned { opt, link, .. }, Some(prev)) = (form, previous.as_deref()) {
                if layout::activate(opt, link, prev).is_ok() {
                    state::set_note(&d, &format!("the new version ended at its start: rolled back to {prev}"));
                    state::confirm(&d);
                    if let Ok(c) = std::process::Command::new(launcher(form)).process_group_if_unix().spawn() {
                        log::info!("restart: {prev} started (pid {})", c.id());
                    }
                }
            } else if let Form::Single { exe } = form {
                if layout::rollback_single(exe).is_ok() {
                    state::set_note(&d, "the new version ended at its start: rolled back");
                    state::confirm(&d);
                    if let Ok(c) = std::process::Command::new(exe).process_group_if_unix().spawn() {
                        log::info!("restart: the version before started (pid {})", c.id());
                    }
                }
            }
            return;
        }
        std::thread::sleep(Duration::from_millis(200));
    }
}

pub fn old_daemon_note(form: &Form) -> Option<String> {
    let Form::Versioned { opt, link, current } = form else { return None };
    let prev = layout::list(opt, link).into_iter().find(|v| v.name() != current)?.name().to_string();
    let out = std::process::Command::new(opt.join(&prev).join(layout::exe_name()))
        .args(["status", "--json"])
        .output()
        .ok()?;
    let j = haetty_cc::json::Json::parse(&String::from_utf8_lossy(&out.stdout)).ok()?;
    let n = j.get("sessions").and_then(|s| s.arr()).map_or(0, |s| s.len());
    Some(format!(
        "old daemon still running {n} session(s) ({prev}); they are not ended. It exits by itself 10 s after its last window closes; then start haetty again."
    ))
}

trait Detach {
    fn process_group_if_unix(&mut self) -> &mut Self;
}

impl Detach for std::process::Command {
    fn process_group_if_unix(&mut self) -> &mut Self {
        #[cfg(unix)]
        {
            use std::os::unix::process::CommandExt;
            self.process_group(0);
        }
        self
    }
}

pub fn still_running(new_protocol: u32, mine: &[&str], live: &[haetty_proto::SessionInfo]) -> Option<String> {
    let ours = haetty_proto::wire::VERSION;
    if new_protocol == ours {
        return None;
    }
    let others: Vec<&haetty_proto::SessionInfo> = live.iter().filter(|s| !mine.contains(&s.id.as_str())).collect();
    let windows = others.iter().filter(|s| s.attached > 0).count();
    let alone = others.len() - windows;
    let mut parts = vec![];
    if windows > 0 {
        parts.push(format!("{windows} session(s) in other windows"));
    }
    if alone > 0 {
        parts.push(format!("{alone} session(s) without a window (detached workers, held or ended tabs)"));
    }
    if parts.is_empty() {
        return None;
    }
    Some(format!(
        "{} keep this daemon (protocol {ours}) running; the new version (protocol {new_protocol}) starts only after it ends, so a restart before they close rolls back. Nothing is ended for you.",
        parts.join(" and ")
    ))
}

#[cfg(test)]
mod tests {
    use super::{after_wait, other_sessions, still_running, waiting_note, AfterWait};
    use haetty_proto::{SessionInfo, SessionState};

    fn session(id: &str, attached: u32, state: SessionState) -> SessionInfo {
        SessionInfo { attached, state, ..SessionInfo::reduced(id.into()) }
    }

    fn live() -> Vec<SessionInfo> {
        vec![
            session("mine-1", 1, SessionState::Running),
            session("mine-2", 1, SessionState::Running),
            session("other-window", 1, SessionState::Running),
            session("worker", 0, SessionState::Running),
            session("held", 0, SessionState::Held),
        ]
    }

    #[test]
    fn another_protocol_with_the_daemon_still_running_keeps_the_new_version_waiting() {
        let next = haetty_proto::wire::VERSION + 1;
        assert_eq!(after_wait(Some(next), true, 3), AfterWait::KeepRunning { sessions: 3 });
        assert_eq!(after_wait(Some(next), true, 0), AfterWait::KeepRunning { sessions: 0 });
    }

    #[test]
    fn the_new_version_starts_when_the_daemon_is_gone_the_protocol_is_the_same_or_unknown() {
        let next = haetty_proto::wire::VERSION + 1;
        assert_eq!(after_wait(Some(next), false, 3), AfterWait::StartNew);
        assert_eq!(after_wait(Some(haetty_proto::wire::VERSION), true, 3), AfterWait::StartNew);
        assert_eq!(after_wait(Some(haetty_proto::wire::VERSION), false, 0), AfterWait::StartNew);
        assert_eq!(after_wait(None, true, 3), AfterWait::StartNew);
    }

    #[test]
    fn the_note_names_the_count_of_sessions_not_this_windows() {
        assert_eq!(other_sessions(&["mine-1", "mine-2"], &live()), 3);
        assert_eq!(other_sessions(&["mine-1", "mine-2"], &live()[..2]), 0);
        assert_eq!(waiting_note(3), "the new version waits: 3 session(s) still run");
    }

    #[test]
    fn a_new_protocol_names_other_windows_and_sessions_without_a_window_before_the_update() {
        let next = haetty_proto::wire::VERSION + 1;
        let t = still_running(next, &["mine-1", "mine-2"], &live()).unwrap();
        assert!(t.starts_with("1 session(s) in other windows and 2 session(s) without a window"), "{t}");
        assert!(t.contains(&format!("protocol {next}")) && t.contains("rolls back"), "{t}");
    }

    #[test]
    fn nothing_is_named_when_only_this_window_uses_the_daemon() {
        let next = haetty_proto::wire::VERSION + 1;
        let only_mine = &live()[..2];
        assert_eq!(still_running(next, &["mine-1", "mine-2"], only_mine), None);
        assert_eq!(still_running(next, &["mine-1", "mine-2"], &[]), None);
    }

    #[test]
    fn the_same_protocol_names_nothing_because_the_new_windows_talk_to_the_running_daemon() {
        assert_eq!(still_running(haetty_proto::wire::VERSION, &["mine-1"], &live()), None);
    }

    #[test]
    fn an_ended_session_still_held_by_the_daemon_counts_as_one_without_a_window() {
        let next = haetty_proto::wire::VERSION + 1;
        let live = vec![session("ended", 0, SessionState::Exited { code: Some(0) })];
        let t = still_running(next, &[], &live).unwrap();
        assert!(t.starts_with("1 session(s) without a window"), "{t}");
    }
}
