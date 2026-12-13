//! `haetty ps [--json] [SESSION]` (stage TM): the processes of the running sessions of the local daemon, asked of it
//! as Control (the person's own command line gets command lines; the MCP tool and Observe never do). Nothing is
//! read until the command runs.

use haetty_proto::query::{Answer, ProcessRow, Query};
use haetty_proto::wire::{SessionInfo, SessionState};
use haetty_proto::{Client, ConnectError, Role};

use crate::cli::json_str;

const ASK: std::time::Duration = std::time::Duration::from_secs(10);

pub struct Listed {
    pub id: String,
    pub title: String,
    pub top: u32,
    pub rows: Vec<ProcessRow>,
}

pub fn ask_all(c: &Client, list: &[SessionInfo]) -> Result<Vec<Listed>, String> {
    let mut out = Vec::new();
    for s in list.iter().filter(|s| s.state == SessionState::Running) {
        match c.ask(Query::ListProcesses { session: s.id.clone() }, ASK).map_err(|e| e.to_string())? {
            Answer::Processes { top, rows, .. } => {
                out.push(Listed { id: s.id.clone(), title: s.title.clone(), top, rows })
            }
            Answer::Refused { why, .. } => return Err(format!("{}: {why}", s.id)),
            _ => return Err(format!("{}: unexpected answer", s.id)),
        }
    }
    Ok(out)
}

pub fn pick<'a>(list: &'a [SessionInfo], want: &str) -> Result<Vec<&'a SessionInfo>, String> {
    let m: Vec<&SessionInfo> = list.iter().filter(|s| s.id.starts_with(want)).collect();
    match m.as_slice() {
        [] => Err(format!("no session {want}")),
        [_] => Ok(m),
        _ => Err(format!("{want} names more than one session")),
    }
}

pub fn cli(json: bool, want: Option<&str>) -> (String, i32) {
    let run = || -> Result<Vec<Listed>, String> {
        let ep = haetty_proto::paths::Endpoint::default_for_user().map_err(|e| e.to_string())?;
        let c = match Client::connect(&ep, Role::Control, "ps") {
            Ok(c) => c,
            Err(ConnectError::NotRunning) => return Ok(vec![]),
            Err(e) => return Err(e.to_string()),
        };
        let all = c.list_sessions().map_err(|e| e.to_string())?;
        let chosen: Vec<SessionInfo> = match want {
            Some(w) => pick(&all, w)?.into_iter().cloned().collect(),
            None => all,
        };
        ask_all(&c, &chosen)
    };
    match run() {
        Ok(list) => (if json { json_text(&list, true) } else { text(&list) }, 0),
        Err(e) => (format!("haetty ps: {e}"), 1),
    }
}

pub fn json_text(list: &[Listed], commands: bool) -> String {
    let sessions: Vec<String> = list
        .iter()
        .map(|s| {
            let rows: Vec<String> = s.rows.iter().map(|r| row_json(r, commands)).collect();
            format!(r#"{{"id":{},"top":{},"processes":[{}]}}"#, json_str(&s.id), s.top, rows.join(","))
        })
        .collect();
    format!(r#"{{"sessions":[{}]}}"#, sessions.join(","))
}

fn row_json(r: &ProcessRow, commands: bool) -> String {
    let command = match (&r.command, commands) {
        (Some(c), true) => json_str(&c.0),
        _ => "null".to_string(),
    };
    format!(
        r#"{{"pid":{},"ppid":{},"start":{},"name":{},"command":{command},"cpu_ms":{},"rss_kb":{},"left":{}}}"#,
        r.pid,
        r.ppid,
        r.start,
        json_str(&r.name),
        r.cpu_ms,
        r.rss_kb,
        r.left
    )
}

fn text(list: &[Listed]) -> String {
    if list.is_empty() {
        return "no running sessions".into();
    }
    let mut out = String::new();
    let mut left = false;
    for s in list {
        out.push_str(&format!("{}  {}\n", s.id, s.title));
        out.push_str(&format!("{:>8} {:>8} {:>8} {:>8}  {}\n", "PID", "PPID", "CPU", "MEM", "COMMAND"));
        for r in &s.rows {
            left |= r.left;
            let what = r.command.as_ref().map_or(r.name.as_str(), |c| c.0.as_str());
            out.push_str(&format!(
                "{:>8} {:>8} {:>8} {:>8}  {}{}{}\n",
                r.pid,
                r.ppid,
                seconds(r.cpu_ms),
                megabytes(r.rss_kb),
                if r.left { "* " } else { "" },
                what,
                if r.pid == s.top { "  (the session's program)" } else { "" }
            ));
        }
    }
    if left {
        out.push_str("* left the session's process tree; found by its HAETTY_SESSION_ID\n");
    }
    out.trim_end().to_string()
}

fn seconds(ms: u64) -> String {
    format!("{}.{}s", ms / 1000, (ms % 1000) / 100)
}

fn megabytes(kb: u64) -> String {
    format!("{}M", kb / 1024)
}

#[cfg(test)]
mod tests {
    use super::*;
    use haetty_proto::wire::Secret;

    fn row(pid: u32, command: Option<&str>, left: bool) -> ProcessRow {
        ProcessRow {
            pid,
            ppid: 1,
            start: 5,
            name: "sleep".into(),
            command: command.map(|c| Secret(c.to_string())),
            cpu_ms: 1500,
            rss_kb: 2048,
            left,
        }
    }

    #[test]
    fn json_has_command_lines_only_when_asked_for_and_text_marks_what_left() {
        let l = vec![Listed {
            id: "s-1".into(),
            title: "t".into(),
            top: 7,
            rows: vec![row(7, Some("sh -c \"x\""), false), row(8, Some("sleep 9"), true)],
        }];
        let with = json_text(&l, true);
        assert!(with.contains(r#""command":"sh -c \"x\"""#) && with.contains(r#""left":true"#), "{with}");
        let without = json_text(&l, false);
        assert!(!without.contains("sleep 9") && without.contains(r#""command":null"#), "{without}");
        let t = text(&l);
        assert!(t.contains("* sleep 9") && t.contains("(the session's program)") && t.contains("1.5s"), "{t}");
        assert!(t.contains("2M") && t.ends_with("found by its HAETTY_SESSION_ID"), "{t}");
        assert_eq!(text(&[]), "no running sessions");
    }
}
