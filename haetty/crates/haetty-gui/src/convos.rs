//! The conversations of the session browser and of `haetty sessions` (stage P4): the transcript index
//! (`haetty_cc::convo`, kept in haetty's state folder), the person's marks, and where each conversation is now (the
//! daemon's sessions, this window's tabs, the orchestrator's tasks).

use crate::sessionview::{Item, Place};
use haetty_cc::convo::{Index, Marks, Refresh};
use haetty_proto::{SessionInfo, SessionState};
use std::path::PathBuf;
use std::time::{Duration, Instant};

pub fn index_file() -> PathBuf {
    haetty_proto::paths::state_dir().join("conversations.idx")
}

pub fn marks_file() -> PathBuf {
    haetty_proto::paths::state_dir().join("conversation-marks.tsv")
}

pub fn projects_dir() -> Option<PathBuf> {
    haetty_cc::resume::claude_dir().map(|d| d.join("projects"))
}

/// The saved index; then brought up to the transcripts and saved again.
pub fn read_index() -> (Index, Refresh, Duration) {
    let t = Instant::now();
    let mut idx = Index::load(&index_file());
    let st = projects_dir().map(|p| idx.refresh(&p)).unwrap_or_default();
    if let Err(e) = idx.save(&index_file()) {
        log::warn!("sessions: the index was not saved: {e}");
    }
    (idx, st, t.elapsed())
}

/// A tab of this window as the browser needs it.
#[derive(Default)]
pub struct TabLook {
    pub session: String,
    pub claude_session: String,
    pub cwd: String,
    pub unintegrated: bool,
}

fn resumes(args: &[String], id: &str) -> bool {
    args.windows(2).any(|w| matches!(w[0].as_str(), "--resume" | "-r") && w[1] == id)
        || args.iter().any(|a| a.strip_prefix("--resume=") == Some(id))
}

fn same_folder(a: &str, b: &str) -> bool {
    let t = |s: &str| haetty_cc::convo::folder_key(s.trim_end_matches(['/', '\\']));
    !a.is_empty() && t(a) == t(b)
}

/// Every indexed conversation with its mark, where it is now and its parent (a worker's coordinator).
pub fn items(
    idx: &Index,
    marks: &Marks,
    live: &[SessionInfo],
    tabs: &[TabLook],
    tasks: &[crate::tasks::Task],
) -> Vec<Item> {
    let running: Vec<&SessionInfo> = live.iter().filter(|s| s.state == SessionState::Running).collect();
    let mut out: Vec<Item> = idx
        .items
        .iter()
        .map(|c| {
            let session = running.iter().find(|s| s.claude_session == c.id || resumes(&s.args, &c.id));
            let place = match session {
                Some(s) if s.attached == 0 => Place::Detached(s.id.clone()),
                Some(s) => Place::Open(tabs.iter().position(|t| t.session == s.id)),
                None => {
                    tabs.iter().position(|t| t.claude_session == c.id).map_or(Place::Closed, |i| Place::Open(Some(i)))
                }
            };
            let parent = tasks
                .iter()
                .find(|t| same_folder(&t.worktree, &c.cwd) && !t.parent.is_empty())
                .and_then(|t| live.iter().find(|s| s.id == t.parent))
                .map(|s| s.claude_session.clone())
                .filter(|p| !p.is_empty() && *p != c.id);
            Item { conv: c.clone(), mark: marks.get(&c.id), place, parent, host: None, as_of: None }
        })
        .collect();
    for (ti, t) in tabs.iter().enumerate().filter(|(_, t)| t.unintegrated) {
        let newest = out
            .iter_mut()
            .filter(|i| i.place == Place::Closed && same_folder(&i.conv.cwd, &t.cwd))
            .max_by_key(|i| i.conv.last_ms);
        if let Some(i) = newest {
            i.place = Place::Unintegrated(Some(ti));
        }
    }
    out
}

/// Live shell sessions whose foreground program is a claude without the integration (Linux), as tabs without a
/// window: for `haetty sessions`.
pub fn unintegrated_sessions(live: &[SessionInfo]) -> Vec<TabLook> {
    live.iter()
        .filter(|s| s.state == SessionState::Running && s.claude_session.is_empty())
        .filter(|s| !haetty_cc::settings::is_claude(&s.program))
        .filter(|s| s.pid.is_some_and(crate::fgproc::claude_in_foreground))
        .map(|s| TabLook {
            session: s.id.clone(),
            claude_session: String::new(),
            cwd: s.cwd.clone(),
            unintegrated: true,
        })
        .collect()
}

/// One conversation of `haetty sessions --json`; `s` is the session it is open in.
fn json_row(it: &Item, s: Option<&SessionInfo>) -> String {
    use crate::cli::{json_str, rfc3339};
    let sid = s.map_or("null".into(), |s| json_str(&s.id));
    if s.is_some_and(|s| !s.observable) {
        return format!(
            r#"{{"id":{},"state":{},"session":{sid},"observable":false}}"#,
            json_str(&it.conv.id),
            json_str(it.place.name())
        );
    }
    let c = &it.conv;
    format!(
        r#"{{"id":{},"state":{},"session":{sid},"name":{},"custom_title":{},"ai_title":{},"haetty_name":{},"project":{},"branch":{},"first":{},"last":{},"last_ms":{},"model":{},"tokens":{},"agents":{},"pinned":{},"hidden":{},"parent":{},"transcript":{},"bad_lines":{}}}"#,
        json_str(&c.id),
        json_str(it.place.name()),
        json_str(&it.name()),
        json_str(&c.custom_title),
        json_str(&c.ai_title),
        json_str(&it.mark.name),
        json_str(&c.project()),
        json_str(&c.branch),
        if c.first_ms > 0 { json_str(&rfc3339(c.first_ms)) } else { "null".into() },
        if c.last_ms > 0 { json_str(&rfc3339(c.last_ms)) } else { "null".into() },
        c.last_ms,
        json_str(&c.model),
        c.tokens,
        c.agents,
        it.mark.pinned,
        it.mark.hidden,
        it.parent.as_deref().map_or("null".into(), json_str),
        json_str(&c.path.to_string_lossy()),
        c.bad_lines
    )
}

/// `haetty sessions [--json]` (Observe): every conversation of the transcripts with where it is now. A conversation
/// open in a session that does not allow observing shows only its id and that it is open.
pub fn cli(json: bool) -> (String, i32) {
    use crate::cli::json_str;
    let (idx, st, took) = read_index();
    let live = match haetty_proto::paths::Endpoint::default_for_user()
        .ok()
        .and_then(|ep| haetty_proto::Client::connect(&ep, haetty_proto::Role::Observe, "sessions").ok())
    {
        Some(c) => c.list_sessions().unwrap_or_default(),
        None => vec![],
    };
    let tasks = crate::tasks::load_all(&crate::tasks::dir());
    let looks = unintegrated_sessions(&live);
    let list = items(&idx, &Marks::load(&marks_file()), &live, &looks, &tasks);
    let session_of = |it: &Item| -> Option<&SessionInfo> {
        match &it.place {
            Place::Detached(s) => live.iter().find(|x| x.id == *s),
            Place::Unintegrated(Some(i)) => looks.get(*i).and_then(|t| live.iter().find(|x| x.id == t.session)),
            Place::Open(_) => live.iter().find(|x| {
                x.state == SessionState::Running && (x.claude_session == it.conv.id || resumes(&x.args, &it.conv.id))
            }),
            _ => None,
        }
    };
    if json {
        let rows: Vec<String> = list.iter().map(|it| json_row(it, session_of(it))).collect();
        let dir = projects_dir().map_or("null".into(), |p| json_str(&p.to_string_lossy()));
        return (
            format!(
                r#"{{"projects":{dir},"read_ms":{},"files":{},"files_read":{},"bytes_read":{},"conversations":[{}]}}"#,
                took.as_millis(),
                st.files,
                st.read,
                st.bytes,
                rows.join(",")
            ),
            0,
        );
    }
    let now = crate::app::now_ms();
    let mut out = format!("{} conversations (read in {} ms)\n", list.len(), took.as_millis());
    for it in list.iter().filter(|i| !i.mark.hidden) {
        let c = &it.conv;
        if session_of(it).is_some_and(|s| !s.observable) {
            out.push_str(&format!("{}  {}\n", c.id, it.place.name()));
            continue;
        }
        out.push_str(&format!(
            "{}  {:>4}  {:<15}  {}  {}{}\n",
            &c.id[..c.id.len().min(8)],
            crate::sessionview::ago(now, c.last_ms),
            it.place.name(),
            crate::sessionview::home_short(&c.project()),
            it.name(),
            if c.branch.is_empty() { String::new() } else { format!("  ({})", c.branch) }
        ));
    }
    (out.trim_end().to_string(), 0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use haetty_cc::convo::Conversation;
    use haetty_cc::json::Json;

    const A: &str = "0b8e7a52-1111-4222-8333-444455556666";
    const B: &str = "1c9f8b63-1111-4222-8333-444455556666";
    const PARENT: &str = "2daf9c74-1111-4222-8333-444455556666";

    fn conv(id: &str, cwd: &str, last_ms: u64) -> Conversation {
        let key = haetty_cc::resume::project_key(cwd);
        Conversation {
            id: id.into(),
            path: PathBuf::from(format!(r"C:\Users\me\.claude\projects\{key}\{id}.jsonl")),
            cwd: cwd.into(),
            last_ms,
            ..Conversation::default()
        }
    }

    fn session(id: &str, claude_session: &str) -> SessionInfo {
        SessionInfo {
            id: id.into(),
            program: "claude".into(),
            title: String::new(),
            cwd: String::new(),
            state: SessionState::Running,
            created_ms: 1,
            pid: None,
            cols: 80,
            rows: 24,
            args: vec![],
            attached: 1,
            claude_session: claude_session.into(),
            attention: haetty_proto::wire::Attention::None,
            busy: false,
            turns: 0,
            background: 0,
            report: None,
            observable: true,
            scrollback: 0,
            messages: Default::default(),
            pty: String::new(),
        }
    }

    #[test]
    fn a_windows_path_is_whole_in_the_json() {
        let idx = Index { items: vec![conv(A, r"C:\temp\new\run", 1)] };
        let list = items(&idx, &Marks::default(), &[], &[], &[]);
        let row = json_row(&list[0], None);
        let j = Json::parse(&row).unwrap_or_else(|e| panic!("{e:?}: {row}"));
        let text = |k: &str| j.get(k).and_then(Json::str).unwrap_or("").to_string();
        assert_eq!(text("project"), r"C:\temp\new\run");
        assert_eq!(text("transcript"), format!(r"C:\Users\me\.claude\projects\C--temp-new-run\{A}.jsonl"));
        assert_eq!((text("id").as_str(), text("state").as_str()), (A, "closed"));
        assert!(row.contains(r#""project":"C:\\temp\\new\\run""#), "{row}");
    }

    #[test]
    fn a_tab_and_a_worktree_match_a_windows_folder_in_any_spelling() {
        assert!(same_folder("/w/p/", "/w/p") && !same_folder("/w/p", "/W/p") && !same_folder("", ""));
        assert!(!same_folder(r"C:\w\p", r"C:\w\p2") && !same_folder(r"C:\w\p", r"D:\w\p"));
        let idx = Index { items: vec![conv(A, r"c:\w\p", 2), conv(B, "C:/w/wt/t1/", 1)] };
        let tabs = [TabLook {
            session: "s5".into(),
            claude_session: String::new(),
            cwd: r"C:\w\p\".into(),
            unintegrated: true,
        }];
        let task = crate::tasks::Task {
            id: "t1".into(),
            worktree: r"C:\w\wt\t1".into(),
            parent: "s1".into(),
            ..Default::default()
        };
        let list = items(&idx, &Marks::default(), &[session("s1", PARENT)], &tabs, &[task]);
        assert_eq!(list[0].place, Place::Unintegrated(Some(0)), "the tab's folder is the conversation's");
        assert_eq!(list[1].parent.as_deref(), Some(PARENT), "the worktree is the worker conversation's folder");
    }
}
