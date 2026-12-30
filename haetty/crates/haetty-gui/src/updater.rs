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

#[cfg(any(windows, test))]
fn newer_current(form: &Form) -> Option<String> {
    let Form::Versioned { link, current, .. } = form else { return None };
    let version = |name: &str| Version::parse(name.rsplit_once('-')?.0);
    let name = layout::active(link)?;
    (version(&name)? > version(current)? && launcher(form).is_file()).then_some(name)
}

#[cfg(any(windows, test))]
fn asked_by_a_window(var: impl Fn(&str) -> Option<std::ffi::OsString>) -> bool {
    [crate::coord::WINDOW_ENV, crate::coord::OWNER_ENV, crate::msgcli::ATTACH_ENV]
        .iter()
        .any(|k| var(k).is_some_and(|v| !v.is_empty()))
}

#[cfg(windows)]
pub fn plain_launcher(form: &Form) -> PathBuf {
    haetty_cc::winpath::plain_path(&launcher(form))
}

#[cfg(any(windows, test))]
fn no_daemon_for_this_version(probe: Result<(), haetty_proto::client::ConnectError>) -> bool {
    use haetty_proto::client::ConnectError;
    match probe {
        Err(ConnectError::NotRunning) => true,
        Err(ConnectError::Refused(reason)) => reason.starts_with("protocol version"),
        _ => false,
    }
}

#[cfg(windows)]
fn start_with_my_arguments(exe: &std::path::Path) -> std::io::Result<std::process::Child> {
    std::process::Command::new(exe).args(std::env::args_os().skip(1)).process_group_if_unix().spawn()
}

#[cfg(windows)]
pub fn hand_over(from_terminal: bool) {
    use haetty_proto::client::{Client, ConnectError};
    #[link(name = "user32")]
    extern "system" {
        fn AllowSetForegroundWindow(pid: u32) -> i32;
    }
    if from_terminal || asked_by_a_window(|k| std::env::var_os(k)) {
        return;
    }
    let form = form();
    let Some(name) = newer_current(&form) else { return };
    let probe = haetty_proto::paths::Endpoint::default_for_user()
        .map_err(ConnectError::from)
        .and_then(|ep| Client::connect(&ep, haetty_proto::wire::Role::Control, "start").map(drop));
    if !no_daemon_for_this_version(probe) {
        log::info!("start: current is {name}, but a daemon that serves this version may run: staying on it");
        return;
    }
    let exe = plain_launcher(&form);
    match start_with_my_arguments(&exe) {
        Ok(child) => {
            // SAFETY: a plain Win32 call without pointers; without the right to give it does nothing.
            unsafe { AllowSetForegroundWindow(child.id()) };
            log::info!("start: current is {name}: {} started instead (pid {})", exe.display(), child.id());
            std::process::exit(0)
        }
        Err(e) => log::warn!("start: current is {name}, but {} did not start: {e}", exe.display()),
    }
}

fn roll_back(form: &Form, previous: &str) -> Option<Result<PathBuf, String>> {
    match form {
        Form::Versioned { opt, link, .. } => Some(layout::activate(opt, link, previous).map(|_| launcher(form))),
        Form::Single { exe } => Some(layout::rollback_single(exe).map(|_| exe.clone())),
        _ => None,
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
            let Some(back) = roll_back(&form, &previous) else { return false };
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
        if let Err(e) = std::process::Command::new(launcher).args(&args).process_group_if_unix().spawn() {
            log::error!("update: could not start {}: {e}", launcher.display());
            std::process::exit(1)
        }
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

pub fn restart_after_close(form: &Form, previous: Option<String>, daemon_pid: u32) {
    let deadline = Instant::now() + Duration::from_secs(15);
    let daemon = crate::wait::PidWatch::new(daemon_pid);
    while Instant::now() < deadline && !daemon.ended().unwrap_or(true) {
        std::thread::sleep(Duration::from_millis(250));
    }
    if !daemon.ended().unwrap_or(true) {
        log::warn!("restart: the daemon {daemon_pid} still runs after 15 s (another window?); starting anyway");
    }
    let exe = launcher(form);
    let new_name = std::fs::read_to_string(state::pending_path(&dir()))
        .ok()
        .and_then(|t| t.lines().find_map(|l| l.strip_prefix("new=").map(str::to_string)))
        .unwrap_or_default();
    let _ = state::take_up(&dir(), "");
    let mut cmd = std::process::Command::new(&exe);
    cmd.process_group_if_unix();
    let started = Instant::now();
    let mut child = match haetty_core::SpawnSerial::spawn_serial(&mut cmd) {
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
        self.stdin(std::process::Stdio::null()).stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null());
        #[cfg(unix)]
        {
            use std::os::unix::process::CommandExt;
            self.process_group(0);
        }
        #[cfg(windows)]
        haetty_proto::client::keep_standard_handles();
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
    use super::{asked_by_a_window, layout, newer_current, no_daemon_for_this_version, roll_back, still_running, Form};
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

    #[test]
    fn rollback_spawn_does_not_inherit_parent_stdio_pipes() {
        use std::io::Read as _;
        use std::path::PathBuf;
        use std::process::{Command, Stdio};
        use std::time::{Duration, Instant};

        if let Ok(root) = std::env::var("HAETTY_TEST_ROLLBACK_ROOT") {
            let root = PathBuf::from(root);
            let form =
                super::Form::Versioned { opt: root.join("opt"), link: root.join("current"), current: "0.90.1".into() };
            super::restart_after_close(&form, Some("0.90.0".into()), 0);
            return;
        }

        let make_crasher = |path: &std::path::Path| {
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            #[cfg(windows)]
            {
                std::fs::write(path, haetty_testkit::fake::failing_exe("")).unwrap();
            }
            #[cfg(unix)]
            {
                haetty_testkit::executable_script(path, "#!/bin/sh\nexit 1\n");
            }
        };
        let make_sleeper = |path: &std::path::Path| {
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            #[cfg(windows)]
            {
                haetty_testkit::fake::recording(path);
            }
            #[cfg(unix)]
            {
                haetty_testkit::executable_script(
                    path,
                    format!("#!/bin/sh\n: > '{}.started'\nsleep 4\n: > '{}.ended'\n", path.display(), path.display()),
                );
            }
        };

        let dir = haetty_testkit::run_dir("updater-stdio-versioned");
        let state_dir = dir.join("state");
        std::fs::create_dir_all(&state_dir).unwrap();
        let opt = dir.join("opt");
        let link = dir.join("current");
        let prev_exe = opt.join("0.90.0").join(super::layout::exe_name());
        let new_exe = opt.join("0.90.1").join(super::layout::exe_name());
        make_sleeper(&prev_exe);
        make_crasher(&new_exe);
        super::layout::activate(&opt, &link, "0.90.1").unwrap();
        let started_marker = PathBuf::from(format!("{}.started", prev_exe.display()));
        let ended_marker = PathBuf::from(format!("{}.ended", prev_exe.display()));

        let mut cmd = Command::new(std::env::current_exe().unwrap());
        cmd.args(["--exact", "updater::tests::rollback_spawn_does_not_inherit_parent_stdio_pipes", "--nocapture"])
            .env("HAETTY_TEST_ROLLBACK_ROOT", &dir)
            .env("HAETTY_STATE_DIR", &state_dir)
            .env("HAETTY_FAKE_STAY_MS", "4000")
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        let mut child = cmd.spawn().unwrap();
        let mut out = child.stdout.take().unwrap();
        let mut err = child.stderr.take().unwrap();
        let (tx_out, rx_out) = std::sync::mpsc::channel();
        let (tx_err, rx_err) = std::sync::mpsc::channel();
        let t_out = std::thread::spawn(move || {
            let mut buf = Vec::new();
            let _ = out.read_to_end(&mut buf);
            let _ = tx_out.send(Instant::now());
        });
        let t_err = std::thread::spawn(move || {
            let mut buf = Vec::new();
            let _ = err.read_to_end(&mut buf);
            let _ = tx_err.send(Instant::now());
        });

        let st = child.wait().unwrap();
        let exited = Instant::now();
        assert!(st.success(), "helper child failed: {st}");

        let out_eof = rx_out.recv_timeout(Duration::from_secs(10)).expect("stdout eof");
        let err_eof = rx_err.recv_timeout(Duration::from_secs(10)).expect("stderr eof");
        let out_lag = out_eof.saturating_duration_since(exited);
        let err_lag = err_eof.saturating_duration_since(exited);

        let wait_start = Instant::now();
        while !started_marker.exists() && wait_start.elapsed() < Duration::from_secs(3) {
            std::thread::sleep(Duration::from_millis(50));
        }
        assert!(started_marker.exists(), "rolled-back binary did not run ({})", started_marker.display());

        let _ = t_out.join();
        let _ = t_err.join();
        let cleanup_wait = Instant::now();
        while !ended_marker.exists() && cleanup_wait.elapsed() < Duration::from_secs(6) {
            std::thread::sleep(Duration::from_millis(100));
        }
        haetty_testkit::remove_dir_all(&dir);

        assert!(
            out_lag < Duration::from_secs(1) && err_lag < Duration::from_secs(1),
            "rolled-back child held parent stdio open after exit (stdout {} ms, stderr {} ms)",
            out_lag.as_millis(),
            err_lag.as_millis()
        );
    }
    struct Layout {
        root: std::path::PathBuf,
        opt: std::path::PathBuf,
        link: std::path::PathBuf,
    }

    impl Layout {
        fn new(name: &str, versions: &[&str], active: &str) -> Layout {
            let root = haetty_testkit::run_dir(name);
            let opt = root.join("opt").join("haetty");
            for v in versions {
                std::fs::create_dir_all(opt.join(v)).unwrap();
                std::fs::write(opt.join(v).join(layout::exe_name()), v).unwrap();
            }
            let link = layout::link_of(&opt).unwrap();
            layout::activate(&opt, &link, active).unwrap();
            Layout { root, opt, link }
        }

        fn newer(&self, current: &str) -> Option<String> {
            newer_current(&Form::Versioned { opt: self.opt.clone(), link: self.link.clone(), current: current.into() })
        }
    }

    impl Drop for Layout {
        fn drop(&mut self) {
            #[cfg(windows)]
            let _ = std::fs::remove_dir(&self.link);
            haetty_testkit::remove_dir_all(&self.root);
        }
    }

    #[test]
    fn an_older_version_folder_gives_way_to_a_newer_current() {
        let all = ["0.9.0-aaaaaaaaaaaa", "0.11.0-d420be317e76", "0.14.0-rc.1-cccccccccccc"];
        let l = Layout::new("handover-newer", &all, "0.14.0-rc.1-cccccccccccc");
        assert_eq!(l.newer("0.11.0-d420be317e76").as_deref(), Some("0.14.0-rc.1-cccccccccccc"));
        assert_eq!(l.newer("0.14.0-dddddddddddd"), None, "a release is newer than its candidate");
        layout::activate(&l.opt, &l.link, "0.11.0-d420be317e76").unwrap();
        assert_eq!(l.newer("0.9.0-aaaaaaaaaaaa").as_deref(), Some("0.11.0-d420be317e76"), "numbers, not text");
    }

    #[test]
    fn a_rolled_back_or_equal_current_keeps_this_version() {
        let l = Layout::new("handover-older", &["0.11.0-ffffffffffff"], "0.11.0-ffffffffffff");
        assert_eq!(l.newer("0.13.0-aaaaaaaaaaaa"), None, "rolled back");
        assert_eq!(l.newer("0.11.0-ffffffffffff"), None, "itself");
        assert_eq!(l.newer("0.11.0-aaaaaaaaaaaa"), None, "the same version, another commit");
        assert_eq!(l.newer("nightly"), None, "a name without a version");
    }

    #[test]
    fn a_missing_current_or_another_form_keeps_this_version() {
        let l = Layout::new("handover-missing", &["0.14.0-aaaaaaaaaaaa"], "0.14.0-aaaaaaaaaaaa");
        assert!(l.newer("0.11.0-aaaaaaaaaaaa").is_some());
        std::fs::remove_file(l.opt.join("0.14.0-aaaaaaaaaaaa").join(layout::exe_name())).unwrap();
        assert_eq!(l.newer("0.11.0-aaaaaaaaaaaa"), None, "current without its executable");
        for form in [Form::Dev("x".into()), Form::NoWrite("x".into()), Form::Single { exe: "haetty".into() }] {
            assert_eq!(newer_current(&form), None, "{form:?}");
        }
    }

    #[test]
    fn a_start_asked_by_a_window_is_never_handed_over() {
        let only = |name: &'static str, value: &'static str| move |k: &str| (k == name).then(|| value.into());
        assert!(!asked_by_a_window(|_| None));
        assert!(!asked_by_a_window(only("HAETTY_WINDOW", "")));
        for name in ["HAETTY_WINDOW", "HAETTY_WINDOW_OWNER", "HAETTY_ATTACH"] {
            assert!(asked_by_a_window(only(name, "7")), "{name}");
        }
    }
    #[test]
    fn only_a_clear_answer_says_that_no_daemon_serves_this_version() {
        use haetty_proto::client::ConnectError;
        use std::io::{Error, ErrorKind};
        assert!(no_daemon_for_this_version(Err(ConnectError::NotRunning)));
        assert!(no_daemon_for_this_version(Err(ConnectError::Refused("protocol version 33, daemon speaks 34".into()))));
        assert!(!no_daemon_for_this_version(Ok(())), "it serves this version");
        assert!(!no_daemon_for_this_version(Err(ConnectError::Refused("unexpected answer to Hello".into()))));
        assert!(!no_daemon_for_this_version(Err(ConnectError::Remote("ssh".into()))));
        for kind in [ErrorKind::PermissionDenied, ErrorKind::UnexpectedEof, ErrorKind::BrokenPipe, ErrorKind::TimedOut]
        {
            assert!(!no_daemon_for_this_version(Err(ConnectError::Io(Error::from(kind)))), "{kind:?}");
        }
        let busy = Error::from_raw_os_error(231);
        assert!(!no_daemon_for_this_version(Err(ConnectError::Io(busy))), "ERROR_PIPE_BUSY");
    }

    #[test]
    fn after_a_rollback_the_version_before_is_started_by_its_executable() {
        let (new, before) = ("0.14.0-bbbbbbbbbbbb", "0.13.0-aaaaaaaaaaaa");
        let l = Layout::new("rollback-start", &[new, before], new);
        let form = Form::Versioned { opt: l.opt.clone(), link: l.link.clone(), current: new.into() };
        let start = roll_back(&form, before).expect("an installed form").expect("rolled back");
        assert_eq!(layout::active(&l.link).as_deref(), Some(before));
        assert!(start.is_file(), "{} is not a program", start.display());
        assert_eq!(std::fs::read_to_string(&start).unwrap(), before);
        assert!(roll_back(&form, "0.1.0-cccccccccccc").expect("an installed form").is_err(), "not installed");
        assert!(roll_back(&Form::Dev("x".into()), before).is_none());
    }
}
