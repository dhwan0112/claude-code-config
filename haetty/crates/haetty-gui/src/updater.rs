use std::path::{Path, PathBuf};
use std::sync::mpsc::{channel, Sender};
use std::time::{Duration, Instant};

use haetty_update::flow::{self, Done, Found, Origin, Release};
use haetty_update::layout::{self, Form};
use haetty_update::state::{self, Check};
use haetty_update::version::Version;

pub const FIRST_CHECK: Duration = Duration::from_secs(30);
const RESTART_WAIT: Duration = Duration::from_secs(30);
const OWN_WAIT: Duration = Duration::from_secs(15);
const STATUS_WITHIN: Duration = Duration::from_secs(3);
pub(crate) const STATUS_ARGS: [&str; 2] = ["status", "--json"];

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
            let _ = state::mark_up(&dir(), &me);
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

    pub fn note_shown(&self) -> Option<String> {
        self.note.as_deref().map(|n| note_with_the_way_back(n, self.rollback_target().is_some()))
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

const BEFORE: &str = "the version before";

pub fn back_by_hand(form: &Form, target: Option<&str>) -> Result<(), String> {
    let to = if matches!(form, Form::Versioned { .. }) { target.ok_or("no version to go back to")? } else { BEFORE };
    let tried = roll_back(form, to).ok_or_else(|| form.refusal().unwrap_or_default())?;
    tried.map(|_| ()).map_err(|e| {
        log::error!("update: the rollback to {to} by hand failed: {e}");
        "the log says why".to_string()
    })
}

const FAILED: &str = " failed; ";

fn note_with_the_way_back(note: &str, target: bool) -> String {
    match note.split_once(FAILED).filter(|_| target) {
        Some((_, why)) => format!("the rollback failed: use the \"Roll back to\" row below; {why}"),
        None => note.to_string(),
    }
}

fn back_to(form: &Form, to: &str, why: &str, d: &Path) -> Option<PathBuf> {
    match roll_back(form, to)? {
        Ok(start) => {
            log::warn!("update: {why}: rolled back to {to}");
            state::set_note(d, &format!("{why}: rolled back to {to}"));
            state::confirm(d);
            Some(start)
        }
        Err(e) => {
            log::error!("update: {why}, and the rollback to {to} failed: {e}");
            state::set_note(d, &format!("the rollback to {to}{FAILED}{why}; the log says why"));
            None
        }
    }
}

fn back_after_a_failed_start(form: &Form, previous: Option<&str>, d: &Path) -> Option<PathBuf> {
    let previous = previous?;
    let to = if matches!(form, Form::Versioned { .. }) { previous } else { BEFORE };
    back_to(form, to, "the new version ended at its start", d)
}

fn back_at_the_start(form: &Form, new: &str, previous: &str, d: &Path) -> Option<PathBuf> {
    back_to(form, previous, &format!("{new} did not stay up for 20 s"), d)
}

fn born(pid: u32) -> Option<u64> {
    #[cfg(windows)]
    {
        crate::fgwin::born_of_pid(pid)
    }
    #[cfg(not(windows))]
    {
        crate::panelprog::start_of(pid)
    }
}

fn is_haetty(image: Option<&Path>, ours: Option<&Path>) -> bool {
    let name = |p: Option<&Path>| p.and_then(Path::file_name).map(|n| n.to_string_lossy().to_ascii_lowercase());
    match (name(image), name(ours)) {
        (Some(theirs), Some(ours)) => theirs == ours || theirs == format!("{ours} (deleted)"),
        _ => false,
    }
}

fn now_secs() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

pub fn this_process() -> Option<state::Proc> {
    let pid = std::process::id();
    born(pid).map(|born| state::Proc { pid, born })
}

pub fn is_running(p: &state::Proc) -> bool {
    born(p.pid) == Some(p.born)
        && !crate::wait::pid_ended(p.pid).unwrap_or(true)
        && is_haetty(image_of(p.pid).as_deref(), std::env::current_exe().ok().as_deref())
}

pub fn start_failed() {
    if let (Some(me), Some(this)) = (my_name(&form()), this_process()) {
        if state::fail_start(&dir(), &me, this) {
            log::warn!("update: this start failed; the next start goes back to the version before");
        }
    }
}

pub fn start_guard() -> bool {
    let form = form();
    let Some(me) = my_name(&form) else { return false };
    let d = dir();
    match state::begin_start(&d, &me, this_process(), now_secs(), is_running) {
        state::Start::Normal => {
            if let Form::Single { exe } = &form {
                layout::clean_old(exe);
                layout::clean_old(&exe.with_file_name(layout::headless_name()));
            }
            false
        }
        state::Start::Watch | state::Start::Beside => true,
        state::Start::RollBack { new, previous } => match back_at_the_start(&form, &new, &previous, &d) {
            Some(launcher) => relaunch(&launcher),
            None => false,
        },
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

fn ended_within(limit: Duration, step: Duration, mut ended: impl FnMut() -> bool) -> bool {
    let deadline = Instant::now() + limit;
    while !ended() {
        if Instant::now() >= deadline {
            return false;
        }
        std::thread::sleep(step);
    }
    true
}

pub struct Restart {
    pub form: Form,
    pub previous: Option<String>,
    pub daemon: u32,
    pub wait: Duration,
    pub ending: Vec<u32>,
}

pub fn own_programs(mine: &[&str], live: &[haetty_proto::SessionInfo]) -> Vec<u32> {
    live.iter().filter(|s| mine.contains(&s.id.as_str()) && s.attached < 2).filter_map(|s| s.pid).collect()
}

fn programs_ended_within(pids: &[u32], limit: Duration) -> bool {
    let own: Vec<crate::wait::PidWatch> = pids.iter().map(|p| crate::wait::PidWatch::new(*p)).collect();
    ended_within(limit, Duration::from_millis(100), || own.iter().all(|w| w.ended().unwrap_or(true)))
}

pub fn restart_after_close(r: Restart) {
    let Restart { form, previous, daemon: daemon_pid, wait, ending } = r;
    let form = &form;
    let daemon = crate::wait::PidWatch::new(daemon_pid);
    if wait.is_zero() {
        let gone = programs_ended_within(&ending, OWN_WAIT);
        log::info!(
            "restart: the daemon {daemon_pid} speaks the new version's protocol and others keep it; not waited for. This window's {} program(s): {}",
            ending.len(),
            if gone { "ended" } else { "still running after 15 s" }
        );
    } else if !ended_within(wait, Duration::from_millis(250), || daemon.ended().unwrap_or(true)) {
        log::warn!(
            "restart: the daemon {daemon_pid} still runs after {} s; the new version says what keeps it",
            wait.as_secs()
        );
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
    #[cfg(windows)]
    // SAFETY: a plain Win32 call without pointers; without the right to give it does nothing.
    unsafe {
        windows_sys::Win32::UI::WindowsAndMessaging::AllowSetForegroundWindow(child.id());
    }
    log::info!("restart: {} started (pid {})", exe.display(), child.id());
    while started.elapsed() < state::CONFIRM_AFTER {
        if let Ok(Some(st)) = child.try_wait() {
            if state::take_up(&dir(), &new_name) {
                log::info!(
                    "restart: the new version ended by itself after {:?} ({st}); it had started or met an older daemon",
                    started.elapsed()
                );
                return;
            }
            log::warn!("restart: the new version ended after {:?} ({st})", started.elapsed());
            let d = dir();
            if let Some(before) = back_after_a_failed_start(form, previous.as_deref(), &d) {
                match std::process::Command::new(&before).process_group_if_unix().spawn() {
                    Ok(c) => log::info!("restart: {} started again (pid {})", before.display(), c.id()),
                    Err(e) => log::error!("restart: {} did not start: {e}", before.display()),
                }
            }
            return;
        }
        std::thread::sleep(Duration::from_millis(200));
    }
}

pub fn refused_for_protocol(e: &haetty_proto::client::ConnectError) -> bool {
    matches!(e, haetty_proto::client::ConnectError::Refused(r) if r.starts_with("protocol version"))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Counted {
    NotWatched,
    TakenBack,
    Kept,
}

fn take_back_start(dir: &Path, me: &str, this: Option<state::Proc>) -> Counted {
    match state::forgive_start(dir, me, this) {
        Ok(state::Forgiven::NotPending) => Counted::NotWatched,
        Ok(_) if state::mark_up(dir, me).is_ok() => Counted::TakenBack,
        _ => Counted::Kept,
    }
}

pub fn refused_start(
    dir: &Path,
    me: &str,
    this: Option<state::Proc>,
    e: &haetty_proto::client::ConnectError,
) -> Option<Counted> {
    refused_for_protocol(e).then(|| take_back_start(dir, me, this))
}

pub fn named_program_not_started(named: bool, error: &str, missing: bool) -> bool {
    named && missing && error.starts_with(haetty_daemon::CANNOT_START)
}

#[cfg(windows)]
fn with_a_drive(path: &Path) -> bool {
    path.is_absolute()
        && matches!(
            path.components().next(),
            Some(std::path::Component::Prefix(p)) if matches!(p.kind(), std::path::Prefix::Disk(_))
        )
}

#[cfg(windows)]
fn first_tab_folders(launch: Option<&Path>, home: Option<&Path>) -> Option<Vec<std::path::PathBuf>> {
    let mut folders = vec![launch?.to_path_buf()];
    folders.extend(home.filter(|home| *home != folders[0]).map(Path::to_path_buf));
    folders.iter().all(|folder| with_a_drive(folder) && folder.is_dir()).then_some(folders)
}

#[cfg(windows)]
pub fn named_program_missing(program: &str, env: &[(String, String)]) -> bool {
    let launch = std::env::current_dir().ok();
    let home = crate::config::home_folder().map(std::path::PathBuf::from);
    named_program_missing_in(program, env, first_tab_folders(launch.as_deref(), home.as_deref()))
}

#[cfg(windows)]
fn named_program_missing_in(program: &str, env: &[(String, String)], folders: Option<Vec<std::path::PathBuf>>) -> bool {
    use std::ffi::{OsStr, OsString};
    let value = |key: &str| {
        let mut all = env.iter().filter(|(k, _)| k.eq_ignore_ascii_case(key)).map(|(_, v)| v);
        let first = all.next()?;
        (!first.is_empty() && all.all(|v| v == first)).then_some(first)
    };
    let name = Path::new(program);
    let bare = name.components().count() == 1 && !name.is_absolute();
    let whole = with_a_drive(name) && name.file_name().is_some();
    let relative = haetty_pty::from_the_folder(name) && name.file_name().is_some();
    let Some(exts) = value("PATHEXT") else { return false };
    let stem = name.file_stem().map(|n| n.to_string_lossy().to_ascii_lowercase()).unwrap_or_default();
    if !(bare || whole || relative)
        || haetty_cc::settings::is_claude(program)
        || ["claude", "haetty"].contains(&stem.as_str())
    {
        return false;
    }
    let not_found_at = |word: &OsStr, sent: &[(OsString, OsString)]| {
        haetty_pty::resolve_program(word, sent).is_err_and(|e| e.kind() == std::io::ErrorKind::NotFound)
    };
    let not_found = |sent: &[(OsString, OsString)]| not_found_at(OsStr::new(program), sent);
    let something_at = |plain: &Path| {
        std::iter::once(plain.as_os_str().to_owned())
            .chain(exts.split(';').filter(|e| !e.is_empty()).map(|e| {
                let mut with = plain.as_os_str().to_owned();
                with.push(e);
                with
            }))
            .any(|candidate| std::fs::symlink_metadata(&candidate).is_ok())
    };
    if whole {
        return not_found(&[("PATHEXT".into(), exts.into())]) && !something_at(name);
    }
    if relative {
        return folders.is_some_and(|folders| {
            folders
                .iter()
                .map(|folder| folder.join(name))
                .all(|at| not_found_at(at.as_os_str(), &[("PATHEXT".into(), exts.into())]) && !something_at(&at))
        });
    }
    let Some(path) = value("PATH") else { return false };
    let dirs: Vec<std::path::PathBuf> = std::env::split_paths(path).filter(|d| !d.as_os_str().is_empty()).collect();
    if dirs.is_empty() || dirs.iter().any(|dir| !dir.is_absolute()) {
        return false;
    }
    let Ok(searched) = std::env::join_paths(&dirs) else { return false };
    not_found(&[("PATH".into(), searched), ("PATHEXT".into(), exts.into())])
        && !dirs.iter().any(|dir| something_at(&dir.join(name)))
}

#[cfg(not(windows))]
pub fn named_program_missing(_program: &str, _env: &[(String, String)]) -> bool {
    false
}

fn forgive_named_program(dir: &Path, me: &str, this: Option<state::Proc>) -> Counted {
    match state::forgive_start(dir, me, this) {
        Ok(state::Forgiven::NotPending) => Counted::NotWatched,
        Ok(state::Forgiven::TakenBack) => Counted::TakenBack,
        _ => Counted::Kept,
    }
}

fn named_program_mistake(
    dir: &Path,
    me: &str,
    this: Option<state::Proc>,
    named: bool,
    error: &str,
    program: &str,
    env: &[(String, String)],
) -> Option<Counted> {
    named_program_not_started(named, error, named && named_program_missing(program, env))
        .then(|| forgive_named_program(dir, me, this))
}

pub fn ends_as_meant(exit_code: i32, restarting: bool) -> bool {
    exit_code == 0 && !restarting
}

fn quick_end_in(dir: &Path, me: &str, this: Option<state::Proc>) -> Counted {
    match state::forgive_quick(dir, me, this) {
        Ok(state::Forgiven::NotPending) => Counted::NotWatched,
        Ok(state::Forgiven::TakenBack) => Counted::TakenBack,
        _ => Counted::Kept,
    }
}

pub fn quick_end() {
    let Some(me) = my_name(&form()) else { return };
    match quick_end_in(&dir(), &me, this_process()) {
        Counted::NotWatched => {}
        counted => log::warn!(
            "start: the window ended in the ordinary way before the update was confirmed; this start's count: {counted:?}"
        ),
    }
}

pub fn named_program_failed(named: bool, error: &str, program: &str, env: &[(String, String)]) {
    let Some(me) = my_name(&form()) else { return };
    if let Some(counted) = named_program_mistake(&dir(), &me, this_process(), named, error, program, env) {
        log::warn!(
            "start: the program named on the command line could not be started; this start's count: {counted:?}"
        );
    }
}

pub fn confirms_now(at: Option<Instant>, now: Instant, quitting: bool) -> bool {
    !quitting && at.is_some_and(|t| now >= t)
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Older {
    pub version: Option<String>,
    pub answered: String,
    pub windows: usize,
    pub alone: usize,
}

fn answer_of(json: &str) -> Option<(u32, usize, usize)> {
    let j = haetty_cc::json::Json::parse(json).ok()?;
    let pid = j.get("daemon_pid")?.num()?;
    let sessions = j.get("sessions").and_then(|s| s.arr()).unwrap_or(&[]);
    let windows = sessions.iter().filter(|s| s.get("attached").and_then(|a| a.num()).is_some_and(|a| a > 0.0)).count();
    Some((pid as u32, windows, sessions.len() - windows))
}

fn version_of(opt: &Path, link: &Path, exe: &Path) -> Option<String> {
    let dir = exe.parent()?;
    let name = dir.file_name()?;
    let inside = dir.parent()?.file_name() == opt.file_name();
    let version = inside && Some(name) != link.file_name() && opt.join(name).join("INSTALLED").is_file();
    version.then(|| name.to_string_lossy().into_owned())
}

pub fn older_daemon(
    form: &Form,
    ask: impl Fn(&Path) -> Option<String>,
    image: impl Fn(u32) -> Option<PathBuf>,
) -> Option<Older> {
    let Form::Versioned { opt, link, current } = form else { return None };
    layout::list(opt, link).into_iter().filter(|v| v.name() != current).find_map(|v| {
        let (pid, windows, alone) = answer_of(&ask(&opt.join(v.name()).join(layout::exe_name()))?)?;
        let version = image(pid).and_then(|exe| version_of(opt, link, &exe));
        Some(Older { version, answered: v.name().to_string(), windows, alone })
    })
}

fn ask_status(exe: &Path) -> Option<String> {
    let mut c = std::process::Command::new(exe);
    c.args(STATUS_ARGS);
    crate::hosts::output_within(c, STATUS_WITHIN)
}

fn image_of(pid: u32) -> Option<PathBuf> {
    #[cfg(windows)]
    {
        crate::fgwin::image_of_pid(pid).map(PathBuf::from)
    }
    #[cfg(target_os = "linux")]
    {
        std::fs::read_link(format!("/proc/{pid}/exe")).ok()
    }
    #[cfg(target_os = "macos")]
    {
        haetty_pty::macproc::exe(pid)
    }
    #[cfg(not(any(windows, target_os = "linux", target_os = "macos")))]
    {
        let _ = pid;
        None
    }
}

pub fn older_daemon_text(reason: &str, older: Option<&Older>, tailnet: bool, counted: Counted) -> String {
    let who = match older {
        Some(Older { version: Some(v), .. }) => format!("The haetty daemon of {v} is still running ({reason})"),
        Some(o) => {
            format!("A haetty daemon of another version is still running ({reason}; {} can talk to it)", o.answered)
        }
        None => format!("A haetty daemon of another version is still running ({reason})"),
    };
    let mut kept = vec![];
    if let Some(o) = older {
        if o.windows > 0 {
            kept.push(format!("{} session(s) in open windows", o.windows));
        }
        if o.alone > 0 {
            kept.push(format!("{} session(s) without a window", o.alone));
        }
    }
    if tailnet {
        kept.push("tailnet-listen being on (a daemon of 0.10.0 or later then does not exit by itself)".to_string());
    }
    let why = match (kept.is_empty(), older) {
        (false, _) => format!("It is kept running by {}.", kept.join(" and ")),
        (true, Some(_)) => {
            "It has no session left: it is about to exit, or another program is still connected to it.".to_string()
        }
        (true, None) => "What keeps it running could not be asked.".to_string(),
    };
    let record = match counted {
        Counted::TakenBack => " This start was not counted against the update and nothing was rolled back.",
        Counted::Kept => {
            " This could not be written to the update's state, so haetty may still roll back to the version before."
        }
        Counted::NotWatched => "",
    };
    let after = if tailnet { ", once tailnet-listen is off (the daemon reads the setting every 30 s)" } else { "" };
    format!(
        "{who}, so this version did not start. {why} Nothing was ended. It exits by itself 10 s after its last window is closed and its last session has ended{after}. Wait at least that long, then start haetty again.{record}"
    )
}

pub fn connect_failure(e: &haetty_proto::client::ConnectError, tailnet: bool) -> String {
    let haetty_proto::client::ConnectError::Refused(reason) = e else { return e.to_string() };
    let form = form();
    let counted = my_name(&form).and_then(|me| refused_start(&dir(), &me, this_process(), e));
    let Some(counted) = counted else { return e.to_string() };
    log::warn!("start: refused by the daemon of another version ({reason}); this start's count: {counted:?}");
    let older = older_daemon(&form, ask_status, image_of);
    older_daemon_text(reason, older.as_ref(), tailnet, counted)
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

pub fn daemon_version(form: &Form, image: Option<PathBuf>) -> Option<String> {
    let Form::Versioned { opt, link, current } = form else { return None };
    let theirs = version_of(opt, link, &image?)?;
    (theirs != *current).then_some(theirs)
}

pub fn daemon_older(daemon_pid: u32) -> Option<String> {
    daemon_version(&form(), image_of(daemon_pid))
}

pub fn daemon_row(theirs: &str, mine: &[&str], live: Option<&[haetty_proto::SessionInfo]>, tailnet: bool) -> String {
    let Some(live) = live else {
        return format!("still the build of {theirs}; its sessions could not be listed");
    };
    let kept = kept_by(mine, live, tailnet);
    if kept.is_empty() {
        format!("still the build of {theirs}; no other session keeps it")
    } else {
        format!("still the build of {theirs}; kept by {}", kept.join(" and "))
    }
}

pub fn restart_wait(
    new_protocol: Option<u32>,
    mine: &[&str],
    live: &[haetty_proto::SessionInfo],
    tailnet: bool,
) -> Duration {
    let same = new_protocol == Some(haetty_proto::wire::VERSION);
    if same && !kept_by(mine, live, tailnet).is_empty() {
        Duration::ZERO
    } else {
        RESTART_WAIT
    }
}

fn kept_by(mine: &[&str], live: &[haetty_proto::SessionInfo], tailnet: bool) -> Vec<String> {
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
    if tailnet {
        parts.push("tailnet-listen being on (the daemon then does not exit by itself)".to_string());
    }
    parts
}

pub fn still_running(
    new_protocol: u32,
    mine: &[&str],
    live: &[haetty_proto::SessionInfo],
    tailnet: bool,
) -> Option<String> {
    let ours = haetty_proto::wire::VERSION;
    if new_protocol == ours {
        return None;
    }
    let parts = kept_by(mine, live, tailnet);
    if parts.is_empty() {
        return None;
    }
    Some(format!(
        "{} keep this daemon (protocol {ours}) running; the new version (protocol {new_protocol}) starts only after it ends: a restart before that closes this window, and the new version only says that it cannot start yet. Nothing is ended for you.",
        parts.join(" and ")
    ))
}

#[cfg(test)]
mod tests {
    use super::{
        asked_by_a_window, back_after_a_failed_start, back_at_the_start, back_by_hand, confirms_now, daemon_version,
        ended_within, ends_as_meant, forgive_named_program, is_haetty, is_running, launcher, layout,
        named_program_missing, named_program_not_started, newer_current, no_daemon_for_this_version,
        note_with_the_way_back, older_daemon, older_daemon_text, quick_end_in, refused_start, restart_wait, roll_back,
        state, still_running, this_process, Counted, Form, Older, RESTART_WAIT,
    };
    #[cfg(windows)]
    use super::{first_tab_folders, named_program_missing_in, named_program_mistake};
    use haetty_proto::client::ConnectError;
    use haetty_proto::{SessionInfo, SessionState};
    use std::path::{Path, PathBuf};
    use std::time::{Duration, Instant};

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
        let t = still_running(next, &["mine-1", "mine-2"], &live(), false).unwrap();
        assert!(t.starts_with("1 session(s) in other windows and 2 session(s) without a window"), "{t}");
        assert!(t.contains(&format!("protocol {next}")) && t.contains("cannot start yet"), "{t}");
    }

    #[test]
    fn nothing_is_named_when_only_this_window_uses_the_daemon() {
        let next = haetty_proto::wire::VERSION + 1;
        let only_mine = &live()[..2];
        assert_eq!(still_running(next, &["mine-1", "mine-2"], only_mine, false), None);
        assert_eq!(still_running(next, &["mine-1", "mine-2"], &[], false), None);
    }

    #[test]
    fn the_same_protocol_names_nothing_because_the_new_windows_talk_to_the_running_daemon() {
        assert_eq!(still_running(haetty_proto::wire::VERSION, &["mine-1"], &live(), false), None);
    }

    #[test]
    fn an_ended_session_still_held_by_the_daemon_counts_as_one_without_a_window() {
        let next = haetty_proto::wire::VERSION + 1;
        let live = vec![session("ended", 0, SessionState::Exited { code: Some(0) })];
        let t = still_running(next, &[], &live, false).unwrap();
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
            super::restart_after_close(super::Restart {
                form,
                previous: Some("0.90.0".into()),
                daemon: 0,
                wait: super::RESTART_WAIT,
                ending: vec![],
            });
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

    #[test]
    fn a_rollback_after_a_failed_start_leaves_a_note_without_a_path_whether_it_worked_or_not() {
        let (new, before) = ("0.14.0-bbbbbbbbbbbb", "0.13.0-aaaaaaaaaaaa");
        type Back = fn(&Form, &Path) -> Option<PathBuf>;
        let ways: [(&str, &str, Back); 2] = [
            ("rollback-restart", "the new version ended at its start", |f, d| {
                back_after_a_failed_start(f, Some("0.13.0-aaaaaaaaaaaa"), d)
            }),
            ("rollback-start-note", "0.14.0-bbbbbbbbbbbb did not stay up for 20 s", |f, d| {
                back_at_the_start(f, "0.14.0-bbbbbbbbbbbb", "0.13.0-aaaaaaaaaaaa", d)
            }),
        ];
        for (tag, why, back) in ways {
            let l = Layout::new(tag, &[new, before], new);
            let form = Form::Versioned { opt: l.opt.clone(), link: l.link.clone(), current: before.into() };
            let d = haetty_testkit::run_dir(&format!("{tag}-state"));
            state::set_pending(&d, new, before).unwrap();
            let aside = l.link.with_file_name("aside");
            std::fs::rename(&l.link, &aside).unwrap();
            std::fs::write(&l.link, b"not a link").unwrap();
            assert_eq!(back(&form, &d), None, "{tag}");
            let note = state::take_note(&d).unwrap_or_default();
            assert_eq!(note, format!("the rollback to {before} failed; {why}; the log says why"), "{tag}");
            assert_eq!(
                note_with_the_way_back(&note, true),
                format!("the rollback failed: use the \"Roll back to\" row below; {why}; the log says why"),
                "{tag}"
            );
            assert_eq!(note_with_the_way_back(&note, false), note, "{tag}: no version to go back to");
            assert!(state::pending_path(&d).exists(), "{tag}: a failed rollback forgets nothing");
            std::fs::remove_file(&l.link).unwrap();
            std::fs::rename(&aside, &l.link).unwrap();
            assert_eq!(back(&form, &d), Some(launcher(&form)), "{tag}");
            assert_eq!(layout::active(&l.link).as_deref(), Some(before), "{tag}");
            let note = state::take_note(&d).unwrap_or_default();
            assert_eq!(note, format!("{why}: rolled back to {before}"), "{tag}");
            assert_eq!(note_with_the_way_back(&note, true), note, "{tag}: nothing left to do");
            assert!(!state::pending_path(&d).exists(), "{tag}");
        }
        assert_eq!(back_after_a_failed_start(&Form::Dev("x".into()), Some(before), Path::new("unused")), None);
    }

    #[test]
    fn a_rollback_by_hand_that_fails_names_no_path() {
        let (new, before) = ("0.14.0-bbbbbbbbbbbb", "0.13.0-aaaaaaaaaaaa");
        let l = Layout::new("rollback-hand", &[new, before], new);
        let form = Form::Versioned { opt: l.opt.clone(), link: l.link.clone(), current: new.into() };
        let aside = l.link.with_file_name("aside");
        std::fs::rename(&l.link, &aside).unwrap();
        std::fs::write(&l.link, b"not a link").unwrap();
        assert_eq!(back_by_hand(&form, Some(before)), Err("the log says why".into()));
        std::fs::remove_file(&l.link).unwrap();
        std::fs::rename(&aside, &l.link).unwrap();
        assert_eq!(back_by_hand(&form, None), Err("no version to go back to".into()));
        assert_eq!(back_by_hand(&form, Some(before)), Ok(()));
        assert_eq!(layout::active(&l.link).as_deref(), Some(before));
        let dev = Form::Dev("x".into());
        assert_eq!(back_by_hand(&dev, Some(before)), Err(dev.refusal().unwrap()));
    }

    #[test]
    fn a_single_executable_put_back_by_hand_is_not_put_back_once_more() {
        let d = haetty_testkit::run_dir("rollback-single");
        let exe = d.join(layout::exe_name());
        let old = d.join(format!("{}.old", layout::exe_name()));
        std::fs::write(&exe, "new").unwrap();
        std::fs::write(&old, "before").unwrap();
        let form = Form::Single { exe: exe.clone() };
        assert_eq!(back_by_hand(&form, None), Ok(()));
        assert_eq!(std::fs::read_to_string(&exe).unwrap(), "before");
        assert_eq!(back_after_a_failed_start(&form, None, &d), None);
        assert_eq!(state::take_note(&d), None, "the rollback by hand had worked");
        std::fs::write(&old, "older").unwrap();
        assert_eq!(back_after_a_failed_start(&form, Some("0.13.0"), &d), Some(exe.clone()));
        assert_eq!(std::fs::read_to_string(&exe).unwrap(), "older", "after an update it is put back");
    }

    const NEWER: &str = "0.14.0-cccccccccccc";
    const MIDDLE: &str = "0.13.0-bbbbbbbbbbbb";
    const OLDEST: &str = "0.11.0-aaaaaaaaaaaa";
    const REASON: &str = "protocol version 41, daemon speaks 39";
    const ANSWER: &str =
        r#"{"daemon_pid":77,"sessions":[{"id":"a","attached":1},{"id":"b","attached":0},{"id":"c","attached":0}]}"#;

    fn rolled_back() -> state::Start {
        state::Start::RollBack { new: NEWER.into(), previous: MIDDLE.into() }
    }

    fn watched(d: &Path) {
        state::set_pending(d, NEWER, MIDDLE).unwrap();
        assert_eq!(state::begin_start(d, NEWER, Some(ONE), NOW, dead), state::Start::Watch);
    }

    #[test]
    fn a_start_refused_for_its_protocol_is_not_counted_and_the_window_that_restarted_is_told() {
        let d = haetty_testkit::run_dir("update-refused");
        let refused = ConnectError::Refused(REASON.into());
        state::set_pending(&d, NEWER, MIDDLE).unwrap();
        for round in 0..3 {
            assert_eq!(state::begin_start(&d, NEWER, Some(ONE), NOW, dead), state::Start::Watch, "round {round}");
            assert_eq!(refused_start(&d, NEWER, Some(ONE), &refused), Some(Counted::TakenBack), "round {round}");
            assert!(state::take_up(&d, NEWER), "round {round}: the window that pressed Restart now sees no failure");
        }
        assert_eq!(state::begin_start(&d, NEWER, Some(ONE), NOW, dead), state::Start::Watch);
        assert_eq!(
            state::begin_start(&d, NEWER, Some(TWO), NOW, dead),
            rolled_back(),
            "a start that was not refused still counts"
        );
        assert_eq!(refused_start(&d, NEWER, Some(ONE), &refused), Some(Counted::NotWatched), "nothing is pending now");
        assert!(!d.join("up").exists(), "and no mark is written for a start that nobody watches");
        watched(&d);
        let before = std::fs::read_to_string(state::pending_path(&d)).unwrap();
        assert_eq!(
            refused_start(&d, MIDDLE, Some(ONE), &refused),
            Some(Counted::NotWatched),
            "another version's start"
        );
        assert_eq!(std::fs::read_to_string(state::pending_path(&d)).unwrap(), before);
        assert!(!d.join("up").exists());
        haetty_testkit::remove_dir_all(&d);
    }

    #[test]
    fn every_other_end_of_a_start_still_rolls_the_new_version_back() {
        use std::io::{Error, ErrorKind};
        let d = haetty_testkit::run_dir("update-not-refused");
        let others = [
            ConnectError::NotRunning,
            ConnectError::Refused("unexpected answer to Hello".into()),
            ConnectError::Refused("the protocol version is unknown".into()),
            ConnectError::Remote("ssh".into()),
            ConnectError::Io(Error::from(ErrorKind::TimedOut)),
            ConnectError::Io(Error::from(ErrorKind::BrokenPipe)),
            ConnectError::Io(Error::from_raw_os_error(231)),
        ];
        for e in &others {
            watched(&d);
            assert_eq!(refused_start(&d, NEWER, Some(ONE), e), None, "{e}");
            assert!(!d.join("up").exists(), "{e}");
            assert_eq!(state::begin_start(&d, NEWER, Some(TWO), NOW, dead), rolled_back(), "{e}");
        }
        watched(&d);
        assert_eq!(
            state::begin_start(&d, NEWER, Some(TWO), NOW, dead),
            rolled_back(),
            "a start that ended before it reached the daemon"
        );
        watched(&d);
        state::mark_up(&d, NEWER).unwrap();
        assert_eq!(
            state::begin_start(&d, NEWER, Some(TWO), NOW, dead),
            rolled_back(),
            "a window that came up and ended inside 20 s"
        );
        haetty_testkit::remove_dir_all(&d);
    }

    #[test]
    fn only_a_program_named_on_the_command_line_that_the_daemon_could_not_start_is_the_callers_mistake() {
        const WHY: &str = "cannot start \"list\": program not found";
        assert!(WHY.starts_with(haetty_daemon::CANNOT_START));
        assert!(named_program_not_started(true, WHY, true));
        assert!(!named_program_not_started(false, WHY, true), "the default shell or the program of the config file");
        for other in ["no answer from the daemon", "denied: create", "daemon connection: broken pipe", "list", ""] {
            assert!(!named_program_not_started(true, other, true), "{other}");
        }
        for broken in [
            "cannot start \"claude\": CreatePseudoConsole: The parameter is incorrect. (os error 87)",
            "cannot start \"ssh\": conpty.dll could not be loaded",
            "cannot start \"pwsh\": The directory name is invalid. (os error 267)",
            "cannot start \"sh\": openpty: Too many open files (os error 24)",
            WHY,
        ] {
            assert!(broken.starts_with(haetty_daemon::CANNOT_START));
            assert!(
                !named_program_not_started(true, broken, false),
                "{broken}: the window finds the program, or cannot say: a version that opens no tab stays counted"
            );
        }
    }

    #[cfg(windows)]
    #[test]
    fn a_relative_program_is_missing_only_when_nothing_is_there_under_every_folder_the_first_tab_can_get() {
        let d = haetty_testkit::run_dir("update-named-relative");
        let (launch, home, other) = (d.join("launch"), d.join("home"), d.join("other"));
        for (folder, file) in [(&launch, "here.cmd"), (&home, "athome.exe"), (&other, "elsewhere.exe")] {
            std::fs::create_dir_all(folder.join("sub")).unwrap();
            std::fs::write(folder.join("sub").join(file), "").unwrap();
        }
        std::fs::create_dir_all(launch.join("sub").join("folder.exe")).unwrap();
        std::fs::write(home.join("sub").join("noext"), "").unwrap();
        let var = |k: &str, v: &str| (k.to_string(), v.to_string());
        let env = vec![var("Path", &other.join("sub").display().to_string()), var("PATHEXT", ".COM;.EXE;.BAT;.CMD")];
        let both = || first_tab_folders(Some(&launch), Some(&home));
        assert_eq!(both(), Some(vec![launch.clone(), home.clone()]), "SETUP: two folders with a drive letter");
        for missing in [
            r"sub\nosuch-qz",
            r".\nosuch-qz",
            "sub/nosuch-qz.exe",
            r"sub\elsewhere",
            r"..\nosuch-qz\x.exe",
            r"nosub\here",
        ] {
            assert!(named_program_missing_in(missing, &env, both()), "{missing}: under neither folder");
        }
        for (found, wher) in [
            (r"sub\here", "the launch folder"),
            (r".\sub\here.cmd", "the launch folder"),
            ("sub/athome", "the home folder"),
            (r"sub\athome.exe", "the home folder"),
            (r"..\launch\sub\here", "the launch folder"),
        ] {
            assert!(
                !named_program_missing_in(found, &env, both()),
                "{found}: it is under {wher}, which the tab may get"
            );
        }
        for unsure in [r"sub\folder", r"sub\noext", r"sub\claude.exe", r".\haetty"] {
            assert!(!named_program_missing_in(unsure, &env, both()), "{unsure}: something is there, or one of the two");
        }
        let word = r"sub\nosuch-qz";
        assert!(!named_program_missing_in(word, &env, None), "no folder is known: not sure");
        assert!(
            named_program_missing_in(word, &env, first_tab_folders(Some(&launch), None)),
            "no home: the launch folder"
        );
        assert!(named_program_missing_in(word, &env, first_tab_folders(Some(&launch), Some(&launch))));
        assert_eq!(first_tab_folders(Some(&launch), Some(&launch)), Some(vec![launch.clone()]));
        assert!(
            named_program_missing_in(r"sub\here", &env, first_tab_folders(Some(&home), None)),
            "only the home folder"
        );
        assert!(!named_program_missing_in(word, &env[1..], None) && named_program_missing_in(word, &env[1..], both()));
        assert!(!named_program_missing_in(word, &env[..1], both()), "no PATHEXT: not sure");
        let unc = Path::new(r"\\nohost-qz\share\folder");
        let gone = d.join("no-such-folder");
        let file = launch.join("sub").join("here.cmd");
        for (launch_of, home_of, why) in [
            (None, Some(home.as_path()), "the folder the window was started in cannot be read"),
            (Some(unc), Some(home.as_path()), "a launch folder on another machine"),
            (Some(launch.as_path()), Some(unc), "a home folder on another machine"),
            (Some(gone.as_path()), Some(home.as_path()), "a launch folder that is not there"),
            (Some(launch.as_path()), Some(gone.as_path()), "a home folder that is not there"),
            (Some(file.as_path()), None, "a file where the folder should be"),
            (Some(Path::new(r"sub")), None, "a launch folder without a drive letter"),
            (Some(Path::new(r"\sub")), None, "a launch folder without a drive letter"),
        ] {
            assert_eq!(first_tab_folders(launch_of, home_of), None, "{why}");
            assert!(!named_program_missing_in(word, &env, first_tab_folders(launch_of, home_of)), "{why}: not sure");
        }
        let own = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/src/updater.rs")).unwrap();
        let own = own.split("#[cfg(test)]").next().unwrap();
        assert!(
            own.contains(
                "named_program_missing_in(program, env, first_tab_folders(launch.as_deref(), home.as_deref()))"
            ) && own.contains("let launch = std::env::current_dir().ok();")
                && own.contains("let home = crate::config::home_folder().map(std::path::PathBuf::from);"),
            "the question is asked with the folder the window was started in and the home folder"
        );
        let config = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/src/config.rs")).unwrap();
        let config = config.replace("\r\n", "\n");
        let start = &config[config.find("pub fn start_folder(").unwrap()..];
        let start = &start[..start.find("\n}\n").unwrap()];
        assert!(
            start.matches("Some(h.to_string())").count() == 2
                && start.contains("_ => Some(cwd),")
                && !start.contains("Some(root"),
            "the first tab gets the home folder or the launch folder and no third one: {start}"
        );
        haetty_testkit::remove_dir_all(&d);
    }

    #[cfg(windows)]
    #[test]
    fn a_named_program_is_missing_only_when_the_daemon_s_own_lookup_finds_nothing_for_a_bare_name() {
        let d = haetty_testkit::run_dir("update-named-lookup");
        let (bin, sub) = (d.join("bin"), d.join("bin").join("sub"));
        std::fs::create_dir_all(&sub).unwrap();
        for file in ["there.cmd", "more.com", "tool.exe", "noext"] {
            std::fs::write(bin.join(file), "").unwrap();
        }
        std::fs::create_dir_all(bin.join("folder.exe")).unwrap();
        let var = |k: &str, v: &str| (k.to_string(), v.to_string());
        let path = format!("{};{}", d.join("nowhere").display(), bin.display());
        let env = vec![var("Path", &path), var("PATHEXT", ".COM;.EXE;.BAT;.CMD"), var("OTHER", "x")];
        for missing in ["nosuch-qz", "list", "help", "noext.txt"] {
            assert!(named_program_missing(missing, &env), "{missing}");
        }
        for found in ["there", "there.cmd", "THERE", "more", "tool", "tool.exe"] {
            assert!(!named_program_missing(found, &env), "{found}: the daemon finds it, so the failure is another one");
        }
        assert!(!named_program_missing("folder", &env), "something of that name is there: not sure");
        assert!(!named_program_missing("noext", &env), "a file without an ending is there: not sure");
        for unsure in ["C:nosuch-qz", r"\nosuch-qz.exe", r"\\nohost-qz\share\nosuch-qz.exe", ""] {
            assert!(
                !named_program_missing(unsure, &env),
                "{unsure:?}: tried from a drive's own folder or root, or on a machine that may not answer"
            );
            assert!(
                !named_program_missing_in(unsure, &env, Some(vec![bin.clone()])),
                "{unsure:?}: no folder decides it"
            );
        }
        let at = |rest: &str| bin.join(rest).display().to_string();
        assert!(
            bin.is_absolute() && !bin.display().to_string().starts_with(r"\\"),
            "SETUP: a folder with a drive letter"
        );
        let only_exts = vec![var("PATHEXT", ".COM;.EXE;.BAT;.CMD")];
        for missing in ["nosuch-qz.exe", "nosuch-qz", r"nowhere\tool.exe", r"sub\tool"] {
            assert!(named_program_missing(&at(missing), &env), "{missing}: a whole path with nothing at it");
            assert!(named_program_missing(&at(missing), &only_exts), "{missing}: a whole path needs no search path");
        }
        for found in ["tool.exe", "tool", "there", "more.com"] {
            assert!(!named_program_missing(&at(found), &env), "{found}: the daemon finds it at that path");
        }
        for unsure in ["folder", "noext", "sub", "claude.exe", "haetty"] {
            assert!(!named_program_missing(&at(unsure), &env), "{unsure}: something is there, or it is one of the two");
        }
        assert!(!named_program_missing(&at("nosuch-qz.exe"), &[var("PATH", &path)]), "no PATHEXT: not sure");
        for own in ["claude", "claude.exe", "Claude.EXE", "haetty", "HAETTY.exe", "claude.cmd"] {
            assert!(!named_program_missing(own, &env), "{own}: the daemon looks in one more folder, which holds both");
        }
        let no_path = vec![var("PATHEXT", ".COM;.EXE;.BAT;.CMD")];
        let no_exts = vec![var("PATH", &path)];
        let empty = vec![var("PATH", ""), var("PATHEXT", ".EXE")];
        for (env, why) in [(&no_path, "no PATH"), (&no_exts, "no PATHEXT"), (&empty, "an empty PATH")] {
            assert!(!named_program_missing("nosuch-qz", env), "{why}: the daemon would use its own");
        }
        let exts = || var("PATHEXT", ".COM;.EXE;.BAT;.CMD");
        let with = |path: String| vec![var("PATH", &path), exts()];
        let whole = bin.display().to_string();
        assert!(named_program_missing("nosuch-qz", &with(whole.clone())));
        for (path, why) in [
            (format!("{whole};sub"), "a folder without a drive and a root"),
            (format!("{whole};."), "the current folder"),
            (";".to_string(), "nothing but an empty entry"),
            (";;".to_string(), "nothing but empty entries"),
            (format!(r"{whole};\tools"), "a root without a drive"),
            (format!("{whole};C:tools"), "a drive without a root"),
        ] {
            assert!(!named_program_missing("nosuch-qz", &with(path)), "{why}: the daemon looks from its own folder");
        }
        for path in [format!("{whole};"), format!(";{whole}"), format!("{whole};;{whole}"), format!(";{whole};;")] {
            let env = with(path.clone());
            assert!(named_program_missing("nosuch-qz", &env), "{path:?}: an empty entry is passed over");
            assert!(!named_program_missing("there", &env), "{path:?}: and what is there is still found");
            assert!(!named_program_missing("folder", &env), "{path:?}: and what is no plain file is still seen");
        }
        let in_this_folder = vec![var("PATH", &format!("{whole};")), var("PATHEXT", ".toml")];
        assert!(Path::new("Cargo.toml").is_file(), "the test runs in the crate's folder");
        assert!(
            named_program_missing("Cargo", &in_this_folder),
            "an empty entry is not read as the window's own current folder either"
        );
        let twice = |a: &str, b: &str| vec![var("PATH", a), var("Path", b), exts()];
        let other = sub.display().to_string();
        assert!(!named_program_missing("nosuch-qz", &twice(&whole, &other)), "two search paths: which one counts?");
        assert!(!named_program_missing("nosuch-qz", &twice(&other, &whole)));
        assert!(!named_program_missing("nosuch-qz", &twice("", &whole)));
        assert!(named_program_missing("nosuch-qz", &twice(&whole, &whole)), "the same value twice is one value");
        let two_exts = vec![var("PATH", &whole), exts(), var("PathExt", ".EXE")];
        assert!(!named_program_missing("nosuch-qz", &two_exts), "two lists of endings");
        assert!(named_program_not_started(true, "cannot start \"nosuch-qz\": nosuch-qz not found on PATH", true));
        haetty_testkit::remove_dir_all(&d);
    }

    #[cfg(not(windows))]
    #[test]
    fn where_the_lookup_was_not_read_no_named_program_is_called_missing() {
        let env = vec![("PATH".to_string(), "/nonexistent-qz".to_string())];
        assert!(!named_program_missing("nosuch-qz", &env));
        assert!(!named_program_not_started(true, "cannot start \"nosuch-qz\": No such file", false));
    }

    #[test]
    fn a_start_whose_named_program_could_not_be_started_is_not_counted_and_not_marked_as_up() {
        let d = haetty_testkit::run_dir("update-named-program");
        watched(&d);
        state::mark_up(&d, NEWER).unwrap();
        assert_eq!(forgive_named_program(&d, NEWER, Some(ONE)), Counted::TakenBack);
        assert!(!state::fail_start(&d, NEWER, ONE), "the fatal end after it finds nothing counted");
        assert_eq!(state::begin_start(&d, NEWER, Some(TWO), NOW, dead), state::Start::Watch, "the next start");
        assert_eq!(forgive_named_program(&d, NEWER, Some(ONE)), Counted::Kept, "another start's count is not taken");
        assert_eq!(state::begin_start(&d, NEWER, Some(ONE), NOW, dead), rolled_back());
        assert_eq!(forgive_named_program(&d, NEWER, Some(ONE)), Counted::NotWatched, "no update is pending");
        haetty_testkit::remove_dir_all(&d);
    }

    #[cfg(windows)]
    #[test]
    fn the_one_call_takes_the_count_back_only_for_a_named_program_that_the_lookup_does_not_find() {
        let d = haetty_testkit::run_dir("update-named-call");
        let bin = d.join("bin");
        std::fs::create_dir_all(&bin).unwrap();
        std::fs::write(bin.join("there.cmd"), "").unwrap();
        let var = |k: &str, v: &str| (k.to_string(), v.to_string());
        let env = vec![var("PATH", &bin.display().to_string()), var("PATHEXT", ".COM;.EXE;.BAT;.CMD")];
        const WHY: &str = "cannot start \"nosuch-qz\": program not found";
        assert!(WHY.starts_with(haetty_daemon::CANNOT_START));
        let call = |named: bool, error: &str, program: &str| {
            watched(&d);
            named_program_mistake(&d, NEWER, Some(ONE), named, error, program, &env)
        };
        assert_eq!(call(true, WHY, "nosuch-qz"), Some(Counted::TakenBack));
        assert!(!state::fail_start(&d, NEWER, ONE), "nothing is left to count");
        assert_eq!(call(true, WHY, "there"), None, "the lookup finds it: this failure is not the caller's word");
        assert!(state::fail_start(&d, NEWER, ONE), "so the start stays counted");
        assert_eq!(call(false, WHY, "nosuch-qz"), None, "not named on the command line");
        assert!(state::fail_start(&d, NEWER, ONE), "so the start stays counted");
        assert_eq!(call(true, "attach refused", "nosuch-qz"), None, "another failure");
        assert!(state::fail_start(&d, NEWER, ONE), "so the start stays counted");
        haetty_testkit::remove_dir_all(&d);
    }

    #[test]
    fn a_window_that_ends_in_the_ordinary_way_before_the_update_is_confirmed_is_forgiven_once() {
        assert!(ends_as_meant(0, false));
        assert!(!ends_as_meant(1, false), "a first tab that failed, or a program that ended with an error");
        assert!(!ends_as_meant(0, true), "a restart into another version is no end of the person's");
        let d = haetty_testkit::run_dir("updater-quick-end");
        const NEW: &str = "0.9.0-aaaaaaaaaaaa";
        const OLD: &str = "0.8.0-bbbbbbbbbbbb";
        let me = Some(state::Proc { pid: 7, born: 70 });
        let other = Some(state::Proc { pid: 8, born: 80 });
        let none = |_: &state::Proc| false;
        assert_eq!(quick_end_in(&d, NEW, me), Counted::NotWatched, "no update waits to be confirmed");
        state::set_pending(&d, NEW, OLD).unwrap();
        assert_eq!(state::begin_start(&d, NEW, me, 1000, none), state::Start::Watch);
        assert_eq!(quick_end_in(&d, NEW, other), Counted::Kept, "a window beside the counted one");
        assert_eq!(quick_end_in(&d, NEW, me), Counted::TakenBack);
        assert_eq!(state::begin_start(&d, NEW, other, 1000, none), state::Start::Watch);
        assert_eq!(quick_end_in(&d, NEW, other), Counted::Kept, "the second quick end is counted");
        assert!(matches!(state::begin_start(&d, NEW, me, 2000, none), state::Start::RollBack { .. }));
        haetty_testkit::remove_dir_all(&d);
        let main = production("main.rs");
        let end = &main[main.find("    let ran = el.run_app(&mut app);").unwrap()..];
        let (fatal, forgiven, exit) = (
            end.find("fatal(&format!(\"event loop: {e}\"));").unwrap(),
            end.find("    if updater::ends_as_meant(exit_code, restarting) {\n        updater::quick_end();\n    }")
                .unwrap(),
            end.find("std::process::exit(exit_code);").unwrap(),
        );
        assert!(
            fatal < forgiven && forgiven < exit,
            "only an event loop that ended by itself, and before the process ends"
        );
        assert!(end.contains("let restarting = restart.is_some();"));
        assert_eq!(main.matches("quick_end()").count(), 1);
    }

    #[test]
    fn a_window_that_is_ending_confirms_no_update() {
        let now = Instant::now();
        let due = Some(now - Duration::from_secs(1));
        assert!(confirms_now(due, now, false));
        assert!(confirms_now(Some(now), now, false));
        assert!(!confirms_now(due, now, true), "a window whose first tab failed has not stayed up");
        assert!(!confirms_now(Some(now + Duration::from_secs(1)), now, false));
        assert!(!confirms_now(None, now, false));
        let panel = production("app_settings.rs");
        assert!(
            panel.contains("if crate::updater::confirms_now(self.updater.confirm_at, now, self.quit.is_some()) {"),
            "the tick asks with the window's own end"
        );
        let app = production("app.rs");
        let wait = &app[app.find("    fn about_to_wait(").unwrap()..];
        let wait = &wait[..wait.find("\n    }\n").unwrap()];
        let (tick, ends) = (wait.find("win.tick()").unwrap(), wait.find("win.quit.take()").unwrap());
        assert!(tick < ends, "an end that the tick decided is seen before the window waits again");
        assert!(wait.contains("if win.quit.is_none() {"), "a window that is ending does not tick first");
        assert_eq!(wait.matches("win.tick()").count(), 1);
        let ticking = &app[app.find("    fn tick(&mut self) -> Option<Instant> {").unwrap()..];
        assert!(
            ticking.find("=> self.start_pending(),").unwrap() < ticking.find("self.update_tick(now)").unwrap(),
            "the start that can end the window runs before the update's tick"
        );
    }

    #[test]
    fn a_first_tab_that_fails_without_a_named_program_still_counts_as_a_failed_start() {
        let d = haetty_testkit::run_dir("update-own-program");
        watched(&d);
        assert!(!named_program_not_started(false, "cannot start \"pwsh\": program not found", true));
        assert!(state::fail_start(&d, NEWER, ONE), "the fatal end gives the record up and keeps the count");
        assert_eq!(state::begin_start(&d, NEWER, Some(TWO), NOW, dead), rolled_back());
        watched(&d);
        state::mark_up(&d, NEWER).unwrap();
        assert_eq!(
            state::begin_start(&d, NEWER, Some(TWO), NOW, dead),
            rolled_back(),
            "where the tabs open after the first frame the window ends with code 1 and nothing more is written"
        );
        haetty_testkit::remove_dir_all(&d);
    }

    #[test]
    fn the_first_tab_is_the_only_place_that_asks_whether_the_named_program_failed() {
        let app = production("app.rs");
        assert_eq!(callers(&app, "updater::named_program_failed("), ["start_tabs"]);
        assert_eq!(app.matches("crate::updater::named_program_failed(").count(), 1);
        assert!(
            app.contains("let sent = self.session_env(&self.command.0);")
                && app.contains("crate::updater::named_program_failed(p.explicit, &e, &self.command.0, &sent);"),
            "asked with the program and the environment that were sent to the daemon"
        );
        assert_eq!(app.matches("env: self.session_env(&spec.program),").count(), 1, "what a new tab is sent with");
        let body = &app[app.find("fn start_tabs(").unwrap()..];
        let body = &body[..body.find("\n    }\n").unwrap()];
        let named = body.find("if p.explicit || ").unwrap();
        let asked = body.find("crate::updater::named_program_failed(").unwrap();
        let fallback = body.find("if self.tabs.is_empty() {").unwrap();
        assert!(named < asked && asked < fallback, "the tab opened because a program was named");
        let own = production("updater.rs");
        assert_eq!(callers(&own, "forgive_named_program("), ["named_program_mistake"]);
        assert_eq!(callers(&own, "named_program_mistake("), ["named_program_failed"]);
        assert!(
            own.contains("named_program_mistake(&dir(), &me, this_process(), named, error, program, env)"),
            "handed on in the order it came"
        );
        assert_eq!(callers(&own, "named_program_missing(program, env)"), ["named_program_mistake"]);
        assert_eq!(callers(&own, "state::forgive_start("), ["take_back_start", "forgive_named_program"]);
        assert_eq!(callers(&app, "start_tabs("), ["create", "start_pending"], "both ways to the first tab");
    }

    #[test]
    fn a_mark_that_cannot_be_written_is_said_and_not_called_taken_back() {
        let d = haetty_testkit::run_dir("update-refused-kept");
        watched(&d);
        std::fs::create_dir_all(d.join("up")).unwrap();
        let kept = refused_start(&d, NEWER, Some(ONE), &ConnectError::Refused(REASON.into()));
        assert_eq!(kept, Some(Counted::Kept));
        let t = older_daemon_text(REASON, None, false, Counted::Kept);
        assert!(t.contains("may still roll back") && !t.contains("nothing was rolled back"), "{t}");
        haetty_testkit::remove_dir_all(&d);
    }

    fn three_versions(name: &str) -> (Layout, Form) {
        let l = Layout::new(name, &[NEWER, MIDDLE, OLDEST], NEWER);
        for (v, at) in [(NEWER, "2026-12-31"), (MIDDLE, "2026-12-20"), (OLDEST, "2026-11-01")] {
            std::fs::write(l.opt.join(v).join("INSTALLED"), format!("installed={at}\n")).unwrap();
        }
        let form = Form::Versioned { opt: l.opt.clone(), link: l.link.clone(), current: NEWER.into() };
        (l, form)
    }

    #[test]
    fn the_daemon_that_refused_is_named_by_its_own_program_and_not_by_the_newest_other_version() {
        let (l, form) = three_versions("older-daemon");
        let exe = |v: &str| l.opt.join(v).join(layout::exe_name());
        let asked = std::cell::RefCell::new(vec![]);
        let ask = |p: &Path| {
            asked.borrow_mut().push(p.to_path_buf());
            (p == exe(OLDEST).as_path()).then(|| ANSWER.to_string())
        };
        let older = older_daemon(&form, ask, |pid| (pid == 77).then(|| exe(OLDEST))).unwrap();
        assert_eq!(older, Older { version: Some(OLDEST.into()), answered: OLDEST.into(), windows: 1, alone: 2 });
        assert_eq!(*asked.borrow(), [exe(MIDDLE), exe(OLDEST)], "newest first; never this version, never the link");
        let unnamed = Older { version: None, ..older.clone() };
        assert_eq!(older_daemon(&form, ask, |_| None), Some(unnamed.clone()), "its program is not known");
        let through_link = l.link.join(layout::exe_name());
        assert_eq!(older_daemon(&form, ask, |_| Some(through_link.clone())), Some(unnamed.clone()));
        let elsewhere = l.root.join("elsewhere").join(OLDEST).join(layout::exe_name());
        assert_eq!(older_daemon(&form, ask, |_| Some(elsewhere.clone())), Some(unnamed));
        let other = older_daemon(&form, ask, |_| Some(exe(MIDDLE))).unwrap();
        assert_eq!(other.version.as_deref(), Some(MIDDLE), "the daemon's program names it, not the one that answered");
        assert_eq!(other.answered, OLDEST);
    }

    #[cfg(windows)]
    #[test]
    fn a_daemon_started_through_the_link_is_named_by_the_folder_it_was_started_from() {
        let (l, form) = three_versions("older-daemon-image");
        let cmd = Path::new(&std::env::var_os("SystemRoot").unwrap()).join("System32").join("cmd.exe");
        let program = l.opt.join(OLDEST).join(layout::exe_name());
        std::fs::copy(cmd, haetty_testkit::check(&program)).unwrap();
        layout::activate(&l.opt, &l.link, OLDEST).unwrap();
        let mut c = std::process::Command::new(l.link.join(layout::exe_name()));
        c.stdin(std::process::Stdio::piped()).stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null());
        std::os::windows::process::CommandExt::creation_flags(&mut c, 0x0800_0000);
        let mut child = c.spawn().unwrap();
        layout::activate(&l.opt, &l.link, NEWER).unwrap();
        let image = super::image_of(child.id());
        let ask = |_: &Path| Some(ANSWER.replace("77", &child.id().to_string()));
        let older = older_daemon(&form, ask, super::image_of);
        drop(child.stdin.take());
        let _ = child.kill();
        child.wait().unwrap();
        println!("started through the link, the system names {image:?}");
        let image = image.expect("the image of a running process");
        assert_eq!(image.parent().and_then(|d| d.file_name()), Path::new(OLDEST).file_name(), "{}", image.display());
        assert_eq!(older.and_then(|o| o.version).as_deref(), Some(OLDEST));
    }

    #[test]
    fn a_version_that_reaches_no_daemon_is_no_answer() {
        let (l, form) = three_versions("older-daemon-none");
        let no_daemon = |_: &Path| Some(r#"{"daemon_pid":null,"sessions":[]}"#.to_string());
        assert_eq!(older_daemon(&form, no_daemon, |_| None), None);
        assert_eq!(older_daemon(&form, |_: &Path| None, |_| None), None);
        assert_eq!(older_daemon(&form, |_: &Path| Some("protocol version 39".into()), |_| None), None);
        let alone = Form::Versioned {
            opt: l.root.join("empty"),
            link: l.root.join("empty").join("current"),
            current: NEWER.into(),
        };
        assert_eq!(older_daemon(&alone, |_: &Path| Some(ANSWER.into()), |_| None), None, "nothing else is installed");
        assert_eq!(older_daemon(&Form::Dev("x".into()), |_: &Path| Some(ANSWER.into()), |_| None), None);
    }

    #[test]
    fn the_refusal_says_who_runs_what_keeps_it_and_whether_the_start_was_counted() {
        let older = Older { version: Some(OLDEST.into()), answered: OLDEST.into(), windows: 1, alone: 2 };
        let t = older_daemon_text(REASON, Some(&older), false, Counted::TakenBack);
        assert!(t.starts_with(&format!("The haetty daemon of {OLDEST} is still running ({REASON}), so this")), "{t}");
        assert!(t.contains("kept running by 1 session(s) in open windows and 2 session(s) without a window."), "{t}");
        assert!(t.contains("Nothing was ended.") && t.ends_with("and nothing was rolled back."), "{t}");
        assert!(!t.contains("tailnet"), "{t}");
        let t = older_daemon_text(REASON, Some(&older), true, Counted::Kept);
        assert!(
            t.contains("and tailnet-listen being on (a daemon of 0.10.0 or later then does not exit by itself).")
                && t.contains(
                    "once tailnet-listen is off (the daemon reads the setting every 30 s). Wait at least that long"
                ),
            "{t}"
        );
        assert!(t.contains("may still roll back") && !t.contains("nothing was rolled back"), "{t}");
        let unnamed = Older { version: None, ..older.clone() };
        let t = older_daemon_text(REASON, Some(&unnamed), false, Counted::NotWatched);
        assert!(t.contains(&format!("another version is still running ({REASON}; {OLDEST} can talk to it)")), "{t}");
        assert!(!t.contains("rolled back") && !t.contains("roll back") && t.ends_with("start haetty again."), "{t}");
        let idle = Older { windows: 0, alone: 0, ..older };
        let t = older_daemon_text(REASON, Some(&idle), false, Counted::TakenBack);
        assert!(t.contains("It has no session left"), "{t}");
        let t = older_daemon_text(REASON, Some(&idle), true, Counted::TakenBack);
        assert!(t.contains("kept running by tailnet-listen being on") && !t.contains("no session left"), "{t}");
        let t = older_daemon_text(REASON, None, false, Counted::TakenBack);
        assert!(t.contains("What keeps it running could not be asked."), "{t}");
    }

    fn production(file: &str) -> String {
        let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("src").join(file);
        let text = std::fs::read_to_string(path).unwrap().replace("\r\n", "\n");
        let tests = text.find("\n#[cfg(test)]\nmod tests {").or_else(|| text.find("\n#[cfg(test)]\nmod "));
        let end = tests.unwrap_or(text.len());
        text[..end].to_string()
    }

    fn callers(text: &str, call: &str) -> Vec<String> {
        let mut inside = String::new();
        let mut found = vec![];
        for line in text.lines() {
            let l = line.trim_start();
            let l = ["pub(crate) ", "pub(super) ", "pub "].iter().find_map(|p| l.strip_prefix(p)).unwrap_or(l);
            if let Some(rest) = l.strip_prefix("fn ") {
                inside = rest.split(['(', '<']).next().unwrap_or_default().to_string();
            } else if line.contains(call) && !found.contains(&inside) {
                found.push(inside.clone());
            }
        }
        found
    }

    #[test]
    fn only_a_protocol_refusal_takes_a_start_back_and_marks_it_up_before_the_window() {
        let updater = production("updater.rs");
        assert_eq!(callers(&updater, "state::mark_up("), ["start", "take_back_start"]);
        assert_eq!(callers(&updater, "state::forgive_start("), ["take_back_start", "forgive_named_program"]);
        assert_eq!(callers(&updater, "take_back_start("), ["refused_start"]);
        assert_eq!(callers(&updater, "refused_start("), ["connect_failure"]);
        assert_eq!(callers(&updater, "args(STATUS_ARGS)"), ["ask_status"]);
        let src = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
        let mut read = 0;
        for e in std::fs::read_dir(&src).unwrap().flatten() {
            let name = e.file_name().to_string_lossy().into_owned();
            if !name.ends_with(".rs") {
                continue;
            }
            read += 1;
            let text = production(&name);
            if name != "updater.rs" {
                for call in ["mark_up(", "forgive_start(", "take_back_start(", "updater::refused_start("] {
                    assert!(callers(&text, call).is_empty(), "{name}: {call}");
                }
            }
            let wanted: &[&str] = if name == "app.rs" { &["create"] } else { &[] };
            assert_eq!(callers(&text, "connect_failure("), wanted, "{name}");
        }
        assert!(read > 50, "{read} files read");
        for file in ["app.rs", "coord.rs"] {
            assert!(!production(file).contains("process::exit"), "{file}: a start may end before it asks the daemon");
        }
    }

    #[test]
    fn restart_waits_for_the_daemon_to_end_and_says_when_it_did_not() {
        assert!(ended_within(Duration::ZERO, Duration::ZERO, || true));
        let mut asked = 0;
        let third = || {
            asked += 1;
            asked == 3
        };
        assert!(ended_within(Duration::from_secs(5), Duration::from_millis(1), third));
        assert_eq!(asked, 3);
        let t0 = Instant::now();
        assert!(!ended_within(Duration::from_millis(60), Duration::from_millis(5), || false));
        assert!(t0.elapsed() >= Duration::from_millis(60), "{:?}", t0.elapsed());
        let idle_exit = Duration::from_secs(10);
        assert!(RESTART_WAIT >= idle_exit * 3, "{RESTART_WAIT:?}");
    }

    #[test]
    fn tailnet_listen_being_on_keeps_the_daemon_of_another_protocol_too() {
        let next = haetty_proto::wire::VERSION + 1;
        let t = still_running(next, &["mine-1", "mine-2"], &live()[..2], true).unwrap();
        assert!(
            t.starts_with("tailnet-listen being on (the daemon then does not exit by itself) keep this daemon"),
            "{t}"
        );
        let t = still_running(next, &["mine-1", "mine-2"], &live(), true).unwrap();
        assert!(
            t.contains("without a window (detached workers, held or ended tabs) and tailnet-listen being on"),
            "{t}"
        );
        assert_eq!(still_running(haetty_proto::wire::VERSION, &["mine-1"], &live(), true), None);
    }

    const ONE: state::Proc = state::Proc { pid: 5100, born: 11 };
    const TWO: state::Proc = state::Proc { pid: 5200, born: 22 };
    const NOW: u64 = 7000;

    fn dead(_: &state::Proc) -> bool {
        false
    }

    #[test]
    fn a_window_beside_the_counted_one_is_watched_too_and_confirms_only_once_it_has_its_daemon() {
        let d = haetty_testkit::run_dir("update-beside-window");
        watched(&d);
        assert_eq!(state::begin_start(&d, NEWER, Some(TWO), NOW, |p| *p == ONE), state::Start::Beside);
        assert!(state::pending_path(&d).exists(), "a start beside the counted one confirms nothing by starting");
        let app = production("app.rs");
        let connect = app.find("Client::connect_or_spawn(").expect("the window's connection");
        let updater = app.find("Updater::start(").expect("the updater's start");
        assert!(connect < updater, "the 20 s of a watched start begin after the daemon has answered");
        let own = production("updater.rs");
        assert_eq!(callers(&own, "confirm_at: watch.then("), ["start"]);
        assert_eq!(own.matches("confirm_at").count(), 2, "set in one place only");
        assert_eq!(callers(&own, "state::Start::Watch | state::Start::Beside => true"), ["start_guard"]);
        let panel = production("app_settings.rs");
        assert_eq!(callers(&panel, "state::confirm("), ["update_effect", "update_tick"]);
        haetty_testkit::remove_dir_all(&d);
    }

    #[test]
    fn a_failed_start_and_a_refused_start_leave_different_marks() {
        let d = haetty_testkit::run_dir("update-two-ends");
        let text = |d: &Path| std::fs::read_to_string(state::pending_path(d)).unwrap();
        watched(&d);
        assert_eq!(
            refused_start(&d, NEWER, Some(ONE), &ConnectError::Refused(REASON.into())),
            Some(Counted::TakenBack)
        );
        assert_eq!(
            text(&d),
            format!("new={NEWER}\nprevious={MIDDLE}\nstarts=0\nby=5100:11\nat=7000\n"),
            "count back, record kept"
        );
        assert!(!state::fail_start(&d, NEWER, ONE), "the message of a refusal changes nothing more");
        assert!(state::take_up(&d, NEWER), "the refusal's mark");
        assert_eq!(state::begin_start(&d, NEWER, Some(TWO), NOW, |_| true), state::Start::Watch);
        watched(&d);
        assert!(state::fail_start(&d, NEWER, ONE));
        assert_eq!(text(&d), format!("new={NEWER}\nprevious={MIDDLE}\nstarts=1\n"), "count kept, record gone");
        assert!(!state::take_up(&d, NEWER), "and no mark that it came up");
        assert_eq!(
            state::begin_start(&d, NEWER, Some(TWO), NOW, |_| true),
            rolled_back(),
            "its message may still be open"
        );
        let own = production("updater.rs");
        assert_eq!(callers(&own, "state::fail_start("), ["start_failed"]);
        assert_eq!(callers(&production("main.rs"), "updater::start_failed("), ["fatal"]);
        haetty_testkit::remove_dir_all(&d);
    }

    #[test]
    fn a_refusal_marks_the_start_as_no_failure_also_when_its_count_was_never_written() {
        let d = haetty_testkit::run_dir("update-refused-uncounted");
        state::set_pending(&d, NEWER, MIDDLE).unwrap();
        let refused = ConnectError::Refused(REASON.into());
        assert_eq!(refused_start(&d, NEWER, Some(ONE), &refused), Some(Counted::TakenBack));
        assert!(state::take_up(&d, NEWER), "the window that pressed Restart now sees no failure");
        assert_eq!(state::begin_start(&d, NEWER, Some(TWO), NOW, dead), state::Start::Watch);
        haetty_testkit::remove_dir_all(&d);
    }

    #[cfg(any(windows, target_os = "linux", target_os = "macos"))]
    #[test]
    fn this_process_is_running_and_one_with_another_start_time_or_another_program_is_not() {
        let me = this_process().expect("this process's start time");
        assert_eq!(me.pid, std::process::id());
        assert!(is_running(&me));
        assert!(!is_running(&state::Proc { born: me.born + 1, ..me }), "the same number, started at another time");
        let ours = Path::new("opt").join(NEWER).join(layout::exe_name());
        assert!(is_haetty(Some(&ours), Some(&ours)));
        let deleted = ours.with_file_name(format!("{} (deleted)", layout::exe_name()));
        assert!(is_haetty(Some(&deleted), Some(&ours)), "Linux names a replaced program so");
        assert!(!is_haetty(Some(Path::new("bin/other")), Some(&ours)));
        assert!(!is_haetty(None, Some(&ours)) && !is_haetty(Some(&ours), None));
    }

    #[cfg(windows)]
    #[test]
    fn an_ended_process_is_not_running_while_its_handle_is_still_held() {
        let cmd = Path::new(&std::env::var_os("SystemRoot").unwrap()).join("System32").join("cmd.exe");
        let mut c = std::process::Command::new(cmd);
        c.stdin(std::process::Stdio::piped()).stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null());
        std::os::windows::process::CommandExt::creation_flags(&mut c, 0x0800_0000);
        let mut child = c.spawn().unwrap();
        let pid = child.id();
        let stranger = state::Proc { pid, born: super::born(pid).expect("a running process's start time") };
        assert_eq!(crate::wait::pid_ended(pid), Ok(false));
        assert!(!is_running(&stranger), "running, but it is not haetty");
        drop(child.stdin.take());
        let _ = child.kill();
        child.wait().unwrap();
        assert_eq!(super::born(pid), Some(stranger.born), "the handle keeps the ended process's record");
        assert_eq!(crate::wait::pid_ended(pid), Ok(true), "and it is told apart by having ended");
        drop(child);
    }

    #[cfg(any(windows, target_os = "linux", target_os = "macos"))]
    fn idle_child() -> std::process::Child {
        let mut c = std::process::Command::new(std::env::current_exe().unwrap());
        c.args([
            "--exact",
            "updater::tests::the_counted_process_is_asked_for_from_another_process_while_it_runs_and_after_it_ended",
            "--nocapture",
        ])
        .env("HAETTY_TEST_IDLE", "1")
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null());
        #[cfg(windows)]
        std::os::windows::process::CommandExt::creation_flags(&mut c, 0x0800_0000);
        c.spawn().unwrap()
    }

    #[cfg(any(windows, target_os = "linux", target_os = "macos"))]
    #[test]
    fn a_restart_that_does_not_wait_for_the_daemon_waits_for_this_windows_programs() {
        let short = Duration::from_millis(300);
        assert!(super::programs_ended_within(&[], short), "no program of its own");
        let mut child = idle_child();
        let pid = child.id();
        assert!(!super::programs_ended_within(&[pid], short), "a program that still runs");
        drop(child.stdin.take());
        assert!(super::programs_ended_within(&[pid], Duration::from_secs(20)), "seen as soon as it has ended");
        assert!(child.wait().unwrap().success());
        let mut l = live();
        (l[0].pid, l[0].attached) = (Some(11), 1);
        (l[1].pid, l[1].attached) = (Some(22), 2);
        (l[2].pid, l[2].attached) = (Some(33), 1);
        assert_eq!(l[2].id, "other-window", "the list this test reads");
        assert_eq!(super::own_programs(&["mine-1", "mine-2"], &l), [11], "not one shown elsewhere, not another's");
    }

    #[cfg(any(windows, target_os = "linux", target_os = "macos"))]
    #[test]
    fn the_counted_process_is_asked_for_from_another_process_while_it_runs_and_after_it_ended() {
        if std::env::var_os("HAETTY_TEST_IDLE").is_some() {
            let _ = std::io::Read::read_to_end(&mut std::io::stdin(), &mut vec![]);
            return;
        }
        let mut child = idle_child();
        let first = state::Proc { pid: child.id(), born: super::born(child.id()).expect("the child's start time") };
        let d = haetty_testkit::run_dir("update-beside-process");
        state::set_pending(&d, NEWER, MIDDLE).unwrap();
        assert_eq!(state::begin_start(&d, NEWER, Some(first), NOW, dead), state::Start::Watch);
        assert!(is_running(&first), "another process of this program, asked from outside it");
        assert_eq!(state::begin_start(&d, NEWER, this_process(), NOW, is_running), state::Start::Beside);
        drop(child.stdin.take());
        assert!(child.wait().unwrap().success());
        assert!(!is_running(&first), "ended, and its handle is still held here");
        assert_eq!(state::begin_start(&d, NEWER, this_process(), NOW, is_running), rolled_back());
        haetty_testkit::remove_dir_all(&d);
    }

    #[test]
    fn restart_waits_only_when_the_daemon_must_or_can_end() {
        let ours = haetty_proto::wire::VERSION;
        let mine = ["mine-1", "mine-2"];
        assert_eq!(
            restart_wait(Some(ours), &mine, &live(), false),
            Duration::ZERO,
            "others keep it and it need not end"
        );
        assert_eq!(restart_wait(Some(ours), &mine, &live()[..2], true), Duration::ZERO, "tailnet-listen keeps it");
        assert_eq!(
            restart_wait(Some(ours), &mine, &live()[..2], false),
            RESTART_WAIT,
            "nothing keeps it: a new daemon"
        );
        assert_eq!(restart_wait(Some(ours + 1), &mine, &live(), true), RESTART_WAIT, "another protocol: it must end");
        assert_eq!(restart_wait(None, &mine, &live(), true), RESTART_WAIT, "a rollback's protocol is not known");
    }

    #[test]
    fn a_daemon_of_another_build_with_the_same_protocol_is_named() {
        let (l, form) = three_versions("daemon-build");
        let exe = |v: &str| l.opt.join(v).join(layout::exe_name());
        assert_eq!(daemon_version(&form, Some(exe(OLDEST))).as_deref(), Some(OLDEST));
        let mine = ["mine-1", "mine-2"];
        let row = super::daemon_row(OLDEST, &mine, Some(&live()), true);
        assert!(row.starts_with(&format!("still the build of {OLDEST}; kept by ")), "{row}");
        assert!(row.contains("session(s) in other windows") && row.contains("tailnet-listen being on"), "{row}");
        let alone = super::daemon_row(OLDEST, &mine, Some(&live()[..2]), false);
        assert_eq!(alone, format!("still the build of {OLDEST}; no other session keeps it"));
        let unread = super::daemon_row(OLDEST, &mine, None, true);
        assert_eq!(unread, format!("still the build of {OLDEST}; its sessions could not be listed"));
        assert_eq!(daemon_version(&form, Some(exe(NEWER))), None, "this version's own");
        assert_eq!(daemon_version(&form, Some(l.link.join(layout::exe_name()))), None, "through the link: not known");
        assert_eq!(daemon_version(&form, None), None);
        assert_eq!(daemon_version(&Form::Dev("x".into()), Some(exe(OLDEST))), None);
    }

    #[test]
    fn the_new_version_gets_the_right_to_come_to_the_front_as_soon_as_it_runs() {
        let src = include_str!("updater.rs").replace("\r\n", "\n");
        let src = src.split("\n#[cfg(test)]\nmod tests {").next().unwrap();
        let body = src.split("\npub fn restart_after_close(").nth(1).and_then(|s| s.split("\n}\n").next()).unwrap();
        let at = |part: &str| body.find(part).unwrap_or_else(|| panic!("no {part} in: {body}"));
        let given = at("AllowSetForegroundWindow(child.id())");
        assert!(at("spawn_serial(&mut cmd)") < given && given < at("while started.elapsed()"));
    }
}
