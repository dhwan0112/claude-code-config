use std::collections::HashMap;
use std::path::PathBuf;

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

pub fn daemon_hosts() -> Vec<String> {
    let path = haetty_proto::paths::config_dir().join("config");
    let mut c = crate::config::Config::default();
    if let Ok(text) = std::fs::read_to_string(&path) {
        c.apply_file(&text, &mut crate::keymap::Keymap::default());
    }
    c.ssh_hosts.iter().filter(|(_, s)| s.daemon).map(|(h, _)| h.clone()).collect()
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
    out.extend(daemon_hosts().iter().filter_map(|h| load_host(h, Some(now))));
    out
}

pub fn json(sessions: &[SessionInfo]) -> String {
    fleetview::json(&machines(sessions, &HashMap::new(), false))
}

pub fn cli(json: bool) -> (String, i32) {
    let run = || -> Result<Vec<Machine>, String> {
        let ep = haetty_proto::paths::Endpoint::default_for_user().map_err(|e| e.to_string())?;
        let c = match Client::connect(&ep, Role::Control, "fleet") {
            Ok(c) => c,
            Err(ConnectError::NotRunning) => return Ok(machines(&[], &HashMap::new(), true)),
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
        Ok(machines(&sessions, &asks, true))
    };
    match run() {
        Ok(list) => (if json { fleetview::json(&list) } else { FleetView::plain(&list) }, 0),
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
