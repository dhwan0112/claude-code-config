use std::collections::HashMap;
use std::path::PathBuf;

use haetty_cc::json::Json;
use haetty_proto::query::Task;
use haetty_proto::wire::{MessageState, SessionInfo, VERSION};
use haetty_proto::{Client, ConnectError, Role};

use crate::fleetview::{self, FleetView, Link, Machine};

pub fn fleet_file(host: &str) -> PathBuf {
    let name: String =
        host.chars().map(|c| if c.is_ascii_alphanumeric() || "-_.@".contains(c) { c } else { '_' }).collect();
    haetty_proto::paths::state_dir().join(format!("fleet-on-{name}.json"))
}

pub fn save_host(m: &Machine, at: u64, connected: bool) -> std::io::Result<()> {
    let Some(host) = m.host.as_deref() else { return Ok(()) };
    let file = fleet_file(host);
    if let Some(d) = file.parent() {
        std::fs::create_dir_all(d)?;
    }
    let tmp = file.with_extension(format!("tmp{}", std::process::id()));
    std::fs::write(&tmp, fleetview::file_text(m, at, connected))?;
    std::fs::rename(&tmp, &file)
}

pub fn load_host(host: &str, now: Option<u64>) -> Option<Machine> {
    let text = std::fs::read_to_string(fleet_file(host)).ok()?;
    fleetview::from_file(&text, now).filter(|m| m.host.as_deref() == Some(host))
}

fn read_config() -> crate::config::Config {
    let path = haetty_proto::paths::config_dir().join("config");
    let mut c = crate::config::Config::default();
    if let Ok(text) = std::fs::read_to_string(&path) {
        c.apply_file(&text, &mut crate::keymap::Keymap::default());
    }
    c
}

pub fn daemon_hosts() -> Vec<String> {
    read_config().ssh_hosts.iter().filter(|(_, s)| s.daemon).map(|(h, _)| h.clone()).collect()
}

pub fn tailnet_entries() -> Vec<crate::tsfind::Entry> {
    if read_config().tailnet_discover {
        crate::tsfind::load()
    } else {
        vec![]
    }
}

pub fn tailnet_hosts(entries: &[crate::tsfind::Entry], configured: &[String]) -> Vec<String> {
    entries.iter().filter(|e| e.state == "answered" && !configured.contains(&e.name)).map(|e| e.name.clone()).collect()
}

pub fn local_machine(
    sessions: &[SessionInfo],
    tasks: &[Task],
    asks: &HashMap<String, String>,
    control: bool,
) -> Machine {
    let mut rows = fleetview::observable_only(fleetview::rows(sessions, tasks, asks));
    if !control {
        rows.retain(|r| !r.session.is_empty());
        for r in &mut rows {
            r.why.clear();
        }
    }
    Machine::new(None, Link::Local, VERSION, rows)
}

pub fn machines(sessions: &[SessionInfo], asks: &HashMap<String, String>, control: bool) -> Vec<Machine> {
    let tasks = crate::tasks::load_all(&crate::tasks::dir());
    let now = crate::app::now_ms();
    let mut out = vec![local_machine(sessions, &tasks, asks, control)];
    let configured = daemon_hosts();
    out.extend(configured.iter().filter_map(|h| load_host(h, Some(now))));
    out.extend(tailnet_hosts(&tailnet_entries(), &configured).iter().filter_map(|h| load_host(h, Some(now))));
    out
}

pub fn with_marks(list: Vec<Machine>, state: &crate::dispatchstate::State) -> Vec<Machine> {
    list.into_iter()
        .map(|m| {
            let reason = m.host.as_deref().and_then(|h| state.reason(h));
            m.with_not_now(reason)
        })
        .collect()
}

pub fn json(sessions: &[SessionInfo]) -> String {
    fleetview::json(&machines(sessions, &HashMap::new(), false))
}

pub struct Seen {
    pub task: String,
    pub state: fleetview::State,
    pub phase: crate::dispatch::Phase,
}

pub struct Own {
    pub load: crate::dispatch::Load,
    pub tasks: Vec<Seen>,
    pub other_running: usize,
}

fn counts(state: fleetview::State) -> bool {
    !matches!(state, fleetview::State::Verified | fleetview::State::Ended)
}

impl Own {
    pub fn running(&self) -> usize {
        self.tasks.iter().filter(|t| counts(t.state)).count() + self.other_running
    }

    pub fn seen(&self) -> Vec<(String, crate::dispatch::Phase)> {
        self.tasks.iter().map(|t| (t.task.clone(), t.phase)).collect()
    }
}

#[cfg(any(not(windows), test))]
pub fn parse_loadavg(text: &str) -> Option<f64> {
    text.split_whitespace().next()?.parse().ok().filter(|l: &f64| l.is_finite() && *l >= 0.0)
}

#[cfg(any(not(windows), test))]
pub fn parse_meminfo(text: &str) -> Option<u64> {
    let line = text.lines().find_map(|l| l.strip_prefix("MemAvailable:"))?;
    let (n, unit) = line.trim().split_once(' ').unwrap_or((line.trim(), "kB"));
    let n: u64 = n.parse().ok()?;
    (unit.trim() == "kB").then(|| n.saturating_mul(1024))
}

#[cfg(any(windows, test))]
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CpuTimes {
    pub idle: u64,
    pub kernel: u64,
    pub user: u64,
}

#[cfg(any(windows, test))]
pub fn busy_cpus(a: CpuTimes, b: CpuTimes, cpus: u32) -> Option<f64> {
    let idle = b.idle.checked_sub(a.idle)?;
    let kernel = b.kernel.checked_sub(a.kernel)?;
    let total = kernel.checked_add(b.user.checked_sub(a.user)?)?;
    if total == 0 || idle > kernel || cpus == 0 {
        return None;
    }
    let busy = (total - idle) as f64 / total as f64 * f64::from(cpus);
    Some((busy * 100.0).round() / 100.0)
}

#[cfg(windows)]
pub const LOAD_SAMPLE: std::time::Duration = std::time::Duration::from_secs(1);

#[cfg(not(windows))]
pub fn read_load() -> crate::dispatch::Load {
    let cpus = std::thread::available_parallelism().ok().map(|n| n.get() as u32);
    let read = |p: &str| std::fs::read_to_string(p).unwrap_or_default();
    crate::dispatch::Load {
        load1: parse_loadavg(&read("/proc/loadavg")),
        cpus,
        mem_available: parse_meminfo(&read("/proc/meminfo")),
    }
}

#[cfg(windows)]
pub fn read_load() -> crate::dispatch::Load {
    let cpus = std::thread::available_parallelism().ok().map(|n| n.get() as u32);
    let load1 = cpus.and_then(|c| {
        let a = win_load::cpu_times()?;
        std::thread::sleep(LOAD_SAMPLE);
        busy_cpus(a, win_load::cpu_times()?, c)
    });
    crate::dispatch::Load { load1, cpus, mem_available: win_load::mem_available() }
}

#[cfg(windows)]
mod win_load {
    use windows_sys::Win32::Foundation::FILETIME;
    use windows_sys::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};
    use windows_sys::Win32::System::Threading::GetSystemTimes;

    fn ticks(f: &FILETIME) -> u64 {
        (u64::from(f.dwHighDateTime) << 32) | u64::from(f.dwLowDateTime)
    }

    pub fn cpu_times() -> Option<super::CpuTimes> {
        let zero = FILETIME { dwLowDateTime: 0, dwHighDateTime: 0 };
        let (mut idle, mut kernel, mut user) = (zero, zero, zero);
        let ok = unsafe { GetSystemTimes(&mut idle, &mut kernel, &mut user) };
        (ok != 0).then(|| super::CpuTimes { idle: ticks(&idle), kernel: ticks(&kernel), user: ticks(&user) })
    }

    pub fn mem_available() -> Option<u64> {
        let mut m: MEMORYSTATUSEX = unsafe { std::mem::zeroed() };
        m.dwLength = std::mem::size_of::<MEMORYSTATUSEX>() as u32;
        let ok = unsafe { GlobalMemoryStatusEx(&mut m) };
        (ok != 0 && m.ullTotalPhys > 0).then_some(m.ullAvailPhys)
    }
}

fn num_json<T: std::fmt::Display>(v: Option<T>) -> String {
    v.map_or("null".into(), |v| v.to_string())
}

pub fn own_json(o: &Own) -> String {
    let tasks: Vec<String> = o
        .tasks
        .iter()
        .map(|t| {
            format!(
                r#"{{"task":{},"state":"{}","seen":"{}"}}"#,
                crate::cli::json_str(&t.task),
                t.state.key(),
                t.phase.key()
            )
        })
        .collect();
    format!(
        r#"{{"self":true,"version":{},"load1":{},"cpus":{},"mem_available":{},"other_running":{},"workers":[{}]}}"#,
        crate::cli::json_str(&crate::version_line()),
        num_json(o.load.load1),
        num_json(o.load.cpus),
        num_json(o.load.mem_available),
        o.other_running,
        tasks.join(",")
    )
}

pub fn own_text(o: &Own) -> String {
    let mem = o
        .load
        .mem_available
        .map_or("memory unknown".to_string(), |m| format!("{:.1} GiB available", m as f64 / f64::from(1u32 << 30)));
    let cpus = o.load.cpus.map_or("cpus unknown".to_string(), |c| format!("{c} cpus"));
    let load = o.load.load1.map_or("load unknown".to_string(), |l| format!("load {l:.2}"));
    format!("{load} · {cpus} · {mem} · {}", crate::dispatch::workers_text(o.running()))
}

pub fn parse_own(text: &str) -> Option<Own> {
    let j = Json::parse(text.trim()).ok()?;
    j.get("self")?.bool().filter(|b| *b)?;
    let tasks = j
        .get("workers")?
        .arr()?
        .iter()
        .filter_map(|w| {
            Some(Seen {
                task: w.get("task")?.str()?.to_string(),
                state: fleetview::State::parse(w.get("state")?.str()?)?,
                phase: w
                    .get("seen")
                    .and_then(Json::str)
                    .and_then(crate::dispatch::Phase::parse)
                    .unwrap_or(crate::dispatch::Phase::Alive),
            })
        })
        .collect();
    let load = crate::dispatch::Load {
        load1: j.get("load1").and_then(Json::num),
        cpus: j.get("cpus").and_then(Json::num).map(|n| n as u32),
        mem_available: j.get("mem_available").and_then(Json::num).map(|n| n as u64),
    };
    let other_running = j.get("other_running").and_then(Json::num).map_or(0, |n| n as usize);
    Some(Own { load, tasks, other_running })
}

pub fn own_from(tasks: &[Task], sessions: &[SessionInfo], load: crate::dispatch::Load) -> Own {
    let phases = crate::dispatch::observed(tasks, sessions);
    let mut own = Own { load, tasks: vec![], other_running: 0 };
    for r in fleetview::rows(sessions, tasks, &HashMap::new()).into_iter().filter(|r| !r.task.is_empty()) {
        if !r.observable {
            own.other_running += usize::from(counts(r.state));
            continue;
        }
        let phase = phases.iter().find(|(id, _)| *id == r.task).map_or(crate::dispatch::Phase::Missing, |(_, p)| *p);
        own.tasks.push(Seen { task: r.task, state: r.state, phase });
    }
    own
}

fn own_cli(json: bool) -> (String, i32) {
    let sessions = || -> Result<Vec<SessionInfo>, String> {
        let ep = haetty_proto::paths::Endpoint::default_for_user().map_err(|e| e.to_string())?;
        match Client::connect(&ep, Role::Control, "fleet") {
            Ok(c) => c.list_sessions().map_err(|e| e.to_string()),
            Err(ConnectError::NotRunning) => Ok(vec![]),
            Err(e) => Err(e.to_string()),
        }
    };
    match sessions() {
        Ok(list) => {
            let o = own_from(&crate::tasks::load_all(&crate::tasks::dir()), &list, read_load());
            (if json { own_json(&o) } else { own_text(&o) }, 0)
        }
        Err(e) => (format!("haetty fleet: {e}"), 1),
    }
}

pub fn cli(json: bool, own: bool) -> (String, i32) {
    if own {
        return own_cli(json);
    }
    let run = || -> Result<Vec<Machine>, String> {
        let ep = haetty_proto::paths::Endpoint::default_for_user().map_err(|e| e.to_string())?;
        let c = match Client::connect(&ep, Role::Control, "fleet") {
            Ok(c) => c,
            Err(ConnectError::NotRunning) => {
                return Ok(with_marks(machines(&[], &HashMap::new(), true), &crate::dispatchstate::load()))
            }
            Err(e) => return Err(e.to_string()),
        };
        let sessions = c.list_sessions().map_err(|e| e.to_string())?;
        let asks: HashMap<String, String> = c
            .messages(None)
            .unwrap_or_default()
            .into_iter()
            .filter(|m| m.ask && matches!(m.state, MessageState::Queued | MessageState::Delivered))
            .filter_map(|m| Some((m.from.clone()?, haetty_cc::msg::first_line(&m.text.0))))
            .collect();
        Ok(with_marks(machines(&sessions, &asks, true), &crate::dispatchstate::load()))
    };
    match run() {
        Ok(list) if json => {
            let extra = read_config().tailnet_discover.then(|| crate::tsfind::unreached_json(&crate::tsfind::load()));
            (fleetview::json_with(&list, extra.as_deref()), 0)
        }
        Ok(list) => (FleetView::plain(&list), 0),
        Err(e) => (format!("haetty fleet: {e}"), 1),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use haetty_proto::wire::{Attention, SessionState};

    fn visible(id: &str) -> SessionInfo {
        let mut s = SessionInfo::reduced(id.into());
        s.state = SessionState::Running;
        s.claude_session = "c".into();
        s.attention = Attention::Ask;
        s.observable = true;
        s
    }

    fn task(id: &str, session: &str) -> Task {
        Task { id: id.into(), title: format!("title-{id}"), session: session.into(), ..Task::default() }
    }

    #[test]
    fn the_kernel_files_give_the_load_and_the_available_memory() {
        assert_eq!(parse_loadavg("0.21 0.30 0.28 1/523 12345\n"), Some(0.21));
        assert_eq!(parse_loadavg(""), None);
        assert_eq!(parse_loadavg("nan 1 1"), None);
        assert_eq!(parse_loadavg("-1 1 1"), None);
        let mem = "MemTotal:       16384000 kB\nMemFree:  100 kB\nMemAvailable:    2048000 kB\nBuffers: 1 kB\n";
        assert_eq!(parse_meminfo(mem), Some(2_048_000 * 1024));
        assert_eq!(parse_meminfo("MemTotal: 1 kB\n"), None);
        assert_eq!(parse_meminfo("MemAvailable: lots kB\n"), None);
    }

    #[test]
    fn two_system_time_samples_give_the_busy_cpus() {
        let t = |idle, kernel, user| CpuTimes { idle, kernel, user };
        let a = t(1000, 1500, 500);
        assert_eq!(busy_cpus(a, t(1400, 2100, 900), 8), Some(4.8));
        assert_eq!(busy_cpus(a, t(1400, 2000, 600), 8), Some(2.67));
        assert_eq!(busy_cpus(a, t(1600, 2100, 500), 4), Some(0.0));
        assert_eq!(busy_cpus(a, t(1000, 1600, 600), 2), Some(2.0));
        assert_eq!(busy_cpus(a, a, 8), None);
        assert_eq!(busy_cpus(a, t(1900, 1600, 600), 8), None);
        assert_eq!(busy_cpus(a, t(900, 2000, 600), 8), None);
        assert_eq!(busy_cpus(a, t(1400, 2000, 600), 0), None);
    }

    #[cfg(windows)]
    #[test]
    fn this_windows_machine_reports_its_load_and_available_memory() {
        let l = read_load();
        let cpus = l.cpus.expect("cpus");
        let load = l.load1.expect("load1 from GetSystemTimes");
        assert!((0.0..=f64::from(cpus)).contains(&load), "{load} of {cpus}");
        let mem = l.mem_available.expect("mem_available from GlobalMemoryStatusEx");
        assert!(mem > 0);
    }

    #[test]
    fn the_self_report_reads_back_as_written_and_unknown_values_are_null() {
        use crate::dispatch::Phase;
        let seen = |t: &str, state, phase| Seen { task: t.into(), state, phase };
        let o = Own {
            load: crate::dispatch::Load { load1: Some(0.5), cpus: Some(8), mem_available: Some(1 << 33) },
            tasks: vec![
                seen("t1", fleetview::State::Running, Phase::Alive),
                seen("t2", fleetview::State::Verified, Phase::Alive),
                seen("t3", fleetview::State::NoReport, Phase::Silent),
            ],
            other_running: 2,
        };
        let text = own_json(&o);
        let back = parse_own(&text).unwrap();
        assert_eq!(back.load, o.load);
        assert_eq!(
            back.seen(),
            [("t1".into(), Phase::Alive), ("t2".into(), Phase::Alive), ("t3".into(), Phase::Silent)]
        );
        assert_eq!((back.running(), back.other_running), (4, 2));
        let none = Own {
            load: crate::dispatch::Load { load1: None, cpus: Some(4), mem_available: None },
            tasks: vec![],
            other_running: 0,
        };
        let t = own_json(&none);
        assert!(t.contains(r#""load1":null,"cpus":4,"mem_available":null,"other_running":0,"workers":[]"#), "{t}");
        assert_eq!(parse_own(&t).unwrap().load, none.load);
        assert!(parse_own("{}").is_none() && parse_own("not json").is_none());
        assert!(parse_own(r#"{"hosts":[]}"#).is_none(), "a full fleet answer is not a self report");
        let old =
            r#"{"self":true,"load1":1,"cpus":1,"mem_available":null,"workers":[{"task":"t1","state":"running"}]}"#;
        assert_eq!(parse_own(old).unwrap().seen(), [("t1".into(), Phase::Alive)], "no sign of trouble when not said");
        assert_eq!(own_text(&o), "load 0.50 · 8 cpus · 8.0 GiB available · 4 workers");
    }

    #[test]
    fn every_task_of_the_machine_is_counted_and_a_hidden_one_is_only_a_number() {
        let mut tasks = vec![];
        let mut sessions = vec![];
        for i in 0..205 {
            let id = format!("t{i}");
            tasks.push(task(&id, &format!("s{i}")));
            let mut s = visible(&format!("s{i}"));
            s.busy = true;
            sessions.push(s);
        }
        for i in 0..3 {
            tasks.push(Task { title: format!("secret-title-{i}"), ..task(&format!("h{i}"), &format!("hs{i}")) });
            let mut s = visible(&format!("hs{i}"));
            s.busy = true;
            s.observable = false;
            sessions.push(s);
        }
        let o = own_from(&tasks, &sessions, crate::dispatch::Load::default());
        assert_eq!((o.tasks.len(), o.other_running, o.running()), (205, 3, 208), "more than the screen's 200 rows");
        let j = own_json(&o);
        assert!(!j.contains("\"h0\"") && !j.contains("secret"), "a hidden task has no id or title in the report");
    }

    #[test]
    fn the_tool_path_lists_no_task_of_a_session_it_cannot_see_and_no_blocker_text() {
        let seen = vec![visible("s1")];
        let tasks = vec![task("t1", "s1"), task("t2", "hidden")];
        let m = local_machine(&seen, &tasks, &HashMap::new(), false);
        let titles: Vec<&str> = m.rows.iter().map(|r| r.title.as_str()).collect();
        assert_eq!(titles, ["title-t1"]);
        let all = vec![visible("s1"), SessionInfo { observable: false, ..visible("hidden") }];
        let c = local_machine(&all, &tasks, &HashMap::new(), true);
        let titles: Vec<&str> = c.rows.iter().map(|r| r.title.as_str()).collect();
        assert_eq!(titles, ["title-t1"]);
    }
}
