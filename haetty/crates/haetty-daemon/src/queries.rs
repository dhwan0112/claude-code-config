use std::collections::HashMap;
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Instant, UNIX_EPOCH};

use crossbeam_channel::{bounded, Receiver, Sender, TrySendError};
use haetty_cc::convo::Index;
use haetty_cc::transcript::Tracker;
use haetty_cc::{gitview, lessons, toolset};
use haetty_proto::query::{
    load_tasks, Answer, GitAnswer, GitScope, IndexRead, Lessons, ProcessRow, Query, RuleCounts, TokenTotals, Toolset,
};
use haetty_proto::wire::{DaemonMsg, Secret};

use crate::{gitq, procs};

pub const WORKERS: usize = 2;
const QUEUE: usize = 32;
pub const MAX_TASKS: usize = 500;
pub const MAX_INDEX_BYTES: usize = 8 << 20;
pub const MAX_LESSONS_BYTES: u64 = 4 << 20;
const MAX_SERVERS: usize = 500;

#[derive(Clone, Debug, Default)]
pub struct Seen {
    pub id: String,
    pub folder: String,
    pub claude_session: String,
    pub edited: Vec<String>,
    pub pid: Option<u32>,
}

pub struct Job {
    pub req: u32,
    pub query: Query,
    pub session: Option<Seen>,
    pub visible: Option<Vec<Seen>>,
    pub commands: bool,
    pub folders: Vec<String>,
    pub reply: Sender<DaemonMsg>,
}

struct Shared {
    state_dir: PathBuf,
    index: Mutex<Option<Index>>,
    trackers: Mutex<HashMap<String, Tracker>>,
    agy_trackers: Mutex<HashMap<String, haetty_agy::transcript::Tracker>>,
    proc_reads: AtomicU64,
    git: gitq::Cache,
}

pub struct Pool {
    shared: Arc<Shared>,
    tx: Option<Sender<Job>>,
}

impl Pool {
    pub fn new(state_dir: PathBuf) -> Pool {
        let shared = Shared {
            state_dir,
            index: Mutex::new(None),
            trackers: Mutex::new(HashMap::new()),
            agy_trackers: Mutex::new(HashMap::new()),
            proc_reads: AtomicU64::new(0),
            git: gitq::Cache::default(),
        };
        Pool { shared: Arc::new(shared), tx: None }
    }

    pub fn ask(&mut self, job: Job) {
        if self.tx.is_none() {
            let (tx, rx) = bounded::<Job>(QUEUE);
            for n in 0..WORKERS {
                let (rx, shared) = (rx.clone(), self.shared.clone());
                let _ = std::thread::Builder::new().name(format!("haetty-query-{n}")).spawn(move || work(&rx, &shared));
            }
            self.tx = Some(tx);
        }
        let Some(tx) = self.tx.as_ref() else { return };
        if let Err(TrySendError::Full(job) | TrySendError::Disconnected(job)) = tx.try_send(job) {
            let answer = Answer::Refused { query: job.query, why: "busy".into() };
            let _ = job.reply.send(DaemonMsg::Answer { req: job.req, answer });
        }
    }

    #[cfg(test)]
    fn proc_reads(&self) -> u64 {
        self.shared.proc_reads.load(Ordering::Relaxed)
    }

    pub fn forget(&self, session: &str) {
        let prefix = format!("{session}\t");
        if let Ok(mut t) = self.shared.trackers.lock() {
            t.retain(|k, _| !k.starts_with(&prefix));
        }
        if let Ok(mut t) = self.shared.agy_trackers.lock() {
            t.retain(|k, _| !k.starts_with(&prefix));
        }
    }
}

fn work(rx: &Receiver<Job>, shared: &Shared) {
    for job in rx {
        let t = Instant::now();
        let name = job.query.name();
        let answer = answer(shared, &job);
        if let Answer::Refused { why, .. } = &answer {
            log::info!("query {name}: refused ({why})");
        } else {
            log::debug!("query {name}: {} ms", t.elapsed().as_millis());
        }
        let _ = job.reply.send(DaemonMsg::Answer { req: job.req, answer });
    }
}

fn refused(query: &Query, why: &str) -> Answer {
    Answer::Refused { query: query.clone(), why: why.into() }
}

fn answer(shared: &Shared, job: &Job) -> Answer {
    let q = &job.query;
    match (q, &job.session) {
        (Query::ListTasks, _) => Answer::Tasks(tasks(shared, job.visible.as_deref())),
        (Query::ListConversations { since }, _) => conversations(shared, *since, job.visible.as_deref()),
        (Query::GetToolset { session }, Some(s)) => Answer::Toolset {
            session: session.clone(),
            folder: s.folder.clone(),
            toolset: Box::new(toolset_of(&s.folder)),
        },
        (Query::GetGitDiff { session, scope }, Some(s)) => match git(s, scope) {
            Ok(result) => Answer::GitDiff { session: session.clone(), scope: scope.clone(), result },
            Err(why) => refused(q, &why),
        },
        (Query::GetLessons { session, known }, Some(s)) => {
            Answer::Lessons { session: session.clone(), lessons: lessons_of(&shared.state_dir, &s.folder, *known) }
        }
        (Query::GetTokens { session }, Some(s)) => {
            Answer::Tokens { session: session.clone(), tokens: tokens_of(shared, s) }
        }
        (Query::ListProcesses { session }, Some(s)) => {
            shared.proc_reads.fetch_add(1, Ordering::Relaxed);
            let top = s.pid.unwrap_or(0);
            let rows = s.pid.map_or_else(Vec::new, |root| processes(root, &s.id, job.commands));
            Answer::Processes { session: session.clone(), top, rows }
        }
        (Query::GetGit { dir, op }, _) => {
            gitq::answer(&shared.git, &shared.state_dir, &haetty_proto::paths::config_dir(), job, dir, op)
        }
        (_, None) => refused(q, "no session"),
    }
}

fn processes(root: u32, session: &str, commands: bool) -> Vec<ProcessRow> {
    procs::list(root, session, commands)
        .into_iter()
        .map(|p| ProcessRow {
            pid: p.pid,
            ppid: p.ppid,
            start: p.start,
            name: p.name,
            command: p.command.map(Secret),
            cpu_ms: p.cpu_ms,
            rss_kb: p.rss_kb,
            left: p.left,
        })
        .collect()
}

fn tasks(shared: &Shared, visible: Option<&[Seen]>) -> Vec<haetty_proto::query::Task> {
    let mut all = load_tasks(&shared.state_dir.join("tasks"));
    if let Some(v) = visible {
        all.retain(|t| v.iter().any(|s| t.owns(&s.folder, &s.id)));
    }
    let skip = all.len().saturating_sub(MAX_TASKS);
    all.split_off(skip)
}

fn conversations(shared: &Shared, since: u64, visible: Option<&[Seen]>) -> Answer {
    let t = Instant::now();
    let file = shared.state_dir.join("conversations.idx");
    let mut guard = shared.index.lock().unwrap_or_else(|p| p.into_inner());
    let idx = guard.get_or_insert_with(|| Index::load(&file));
    let mut st = haetty_cc::resume::claude_dir().map(|d| idx.refresh(&d.join("projects"))).unwrap_or_default();
    if let Some(brain) = haetty_agy::resume::brain_dir() {
        let agy_st = haetty_agy::convo::refresh(idx, &brain);
        st.files += agy_st.files;
        st.read += agy_st.read;
        st.reread += agy_st.reread;
        st.bytes += agy_st.bytes;
    }
    if st.read > 0 || st.reread > 0 {
        if let Err(e) = idx.save(&file) {
            log::warn!("query ListConversations: the index was not saved: {e}");
        }
    }
    let mut items: Vec<_> = idx
        .items
        .iter()
        .filter(|c| c.last_ms >= since)
        .filter(|c| visible.is_none_or(|v| v.iter().any(|s| !s.claude_session.is_empty() && s.claude_session == c.id)))
        .cloned()
        .collect();
    drop(guard);
    items.sort_by_key(|c| std::cmp::Reverse(c.last_ms));
    let mut cut = 0;
    let mut text = Index { items: items.clone() }.to_text();
    while text.len() > MAX_INDEX_BYTES && !items.is_empty() {
        let drop_n = (items.len() / 4).max(1);
        items.truncate(items.len() - drop_n);
        cut += drop_n as u64;
        text = Index { items: items.clone() }.to_text();
    }
    let read = IndexRead {
        files: st.files as u64,
        read: st.read as u64,
        reread: st.reread as u64,
        bytes: st.bytes,
        took_ms: t.elapsed().as_millis() as u64,
        cut,
    };
    Answer::Conversations { since, index: Secret(text), read }
}

fn lossy(p: &Path) -> PathBuf {
    PathBuf::from(p.to_string_lossy().into_owned())
}

fn toolset_of(folder: &str) -> Toolset {
    let dir = Path::new(folder);
    let mut t = match toolset::Places::from_env() {
        Some(places) => toolset::scan(&places, dir),
        None => Toolset { root: toolset::project_root(dir), ..Toolset::default() },
    };
    if let Some(agy_places) = haetty_agy::resume::Places::from_env() {
        haetty_agy::toolset::merge_into(&mut t, &agy_places, dir);
    }
    t.root = lossy(&t.root);
    t.unreadable = t.unreadable.iter().map(|p| lossy(p)).collect();
    t.servers.truncate(MAX_SERVERS);
    t
}

fn roots(s: &Seen) -> Vec<PathBuf> {
    let folder = Path::new(&s.folder);
    let mut v = vec![gitview::find_top(folder).map_or_else(|| folder.to_path_buf(), |t| t.0)];
    for e in &s.edited {
        if let Some((top, _)) = Path::new(e).parent().and_then(gitview::find_top) {
            if !v.contains(&top) {
                v.push(top);
            }
        }
    }
    v
}

fn inside(path: &str, roots: &[PathBuf]) -> bool {
    let p = Path::new(path);
    p.is_absolute()
        && !p.components().any(|c| matches!(c, Component::ParentDir))
        && roots.iter().any(|r| !r.as_os_str().is_empty() && p.starts_with(r))
}

fn git(s: &Seen, scope: &GitScope) -> Result<Result<GitAnswer, String>, String> {
    if s.folder.is_empty() {
        return Err("the session's folder is not known".into());
    }
    let limits = gitview::Limits::default();
    Ok(match scope {
        GitScope::Summary => {
            let (summary, branch) = gitview::summary(Path::new(&s.folder));
            Ok(GitAnswer::Summary { summary, branch })
        }
        GitScope::Head { file } => {
            if !inside(file, &roots(s)) {
                return Err("outside the session's repository".into());
            }
            gitview::head(file, &limits).map(|c| GitAnswer::Files(Box::new(c)))
        }
        GitScope::Tree { dir } => {
            let dir = dir.clone().unwrap_or_else(|| s.folder.clone());
            if !inside(&dir, &roots(s)) {
                return Err("outside the session's repository".into());
            }
            gitview::tree(&dir, &limits).map(|c| GitAnswer::Files(Box::new(c)))
        }
        GitScope::Base { dir, base } => {
            let dir = dir.clone().unwrap_or_else(|| s.folder.clone());
            if !inside(&dir, &roots(s)) {
                return Err("outside the session's repository".into());
            }
            gitview::base(&dir, base, &limits).map(|c| GitAnswer::Files(Box::new(c)))
        }
    })
}

fn mtime_ms(p: &Path) -> u64 {
    std::fs::metadata(p)
        .and_then(|m| m.modified())
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map_or(0, |d| d.as_millis() as u64)
}

fn stamp(parts: &[&str], times: &[u64]) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    let mut mix = |b: &[u8]| {
        for x in b {
            h ^= u64::from(*x);
            h = h.wrapping_mul(0x0100_0000_01b3);
        }
    };
    for p in parts {
        mix(p.as_bytes());
        mix(&[0]);
    }
    for t in times {
        mix(&t.to_le_bytes());
    }
    h.max(1)
}

fn lessons_of(state_dir: &Path, folder: &str, known: u64) -> Option<Box<Lessons>> {
    if folder.is_empty() {
        return None;
    }
    let dir = Path::new(folder);
    let path = lessons::path_for(dir, state_dir);
    let root = lessons::repo_root(dir);
    let rules_path = lessons::rules_file(dir, root.as_deref());
    let path_s = path.to_string_lossy().into_owned();
    let rules_s = rules_path.as_deref().map(|p| p.to_string_lossy().into_owned()).unwrap_or_default();
    let st = stamp(&[&path_s, &rules_s], &[mtime_ms(&path), rules_path.as_deref().map_or(0, mtime_ms)]);
    let root = root.map(|r| r.to_string_lossy().into_owned());
    if st == known {
        return Some(Box::new(Lessons {
            path: path_s,
            root,
            book: Secret(String::new()),
            rules: None,
            stamp: st,
            unchanged: true,
        }));
    }
    let small = |p: &Path| std::fs::metadata(p).is_ok_and(|m| m.len() <= MAX_LESSONS_BYTES);
    let book = if small(&path) {
        std::fs::read(&path).map(|b| String::from_utf8_lossy(&b).into_owned())
    } else {
        Ok(String::new())
    };
    let rules: Option<RuleCounts> = rules_path
        .filter(|p| small(p))
        .and_then(|p| std::fs::read_to_string(p).ok())
        .map(|t| lessons::rules_summary(&t));
    Some(Box::new(Lessons {
        path: path_s,
        root,
        book: Secret(book.unwrap_or_default()),
        rules,
        stamp: st,
        unchanged: false,
    }))
}

fn tokens_of(shared: &Shared, s: &Seen) -> Option<TokenTotals> {
    let cc_path = haetty_cc::resume::transcript_path(&s.folder, &s.claude_session);
    if cc_path.as_ref().is_none_or(|p| !p.is_file()) {
        if let Some(agy_path) = haetty_agy::resume::transcript_path(&s.claude_session).filter(|p| p.is_file()) {
            let mut map = shared.agy_trackers.lock().unwrap_or_else(|p| p.into_inner());
            let key = format!("{}\t{}", s.id, s.claude_session);
            map.retain(|k, _| !k.starts_with(&format!("{}\t", s.id)) || *k == key);
            let t = map.entry(key).or_insert_with(|| haetty_agy::transcript::Tracker::new(agy_path));
            let _ = t.refresh();
            return Some(t.summary().into());
        }
    }
    let path = cc_path?;
    let mut map = shared.trackers.lock().unwrap_or_else(|p| p.into_inner());
    let key = format!("{}\t{}", s.id, s.claude_session);
    map.retain(|k, _| !k.starts_with(&format!("{}\t", s.id)) || *k == key);
    let t = map.entry(key).or_insert_with(|| Tracker::new(path));
    let _ = t.refresh();
    Some(t.summary().into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_path_must_be_absolute_inside_a_root_and_without_parent_steps() {
        let abs = |p: &str| if cfg!(windows) { format!("C:{}", p.replace('/', "\\")) } else { p.to_string() };
        let roots = [PathBuf::from(abs("/w/repo")), PathBuf::from(abs("/w/other"))];
        assert!(inside(&abs("/w/repo/src/a.rs"), &roots));
        assert!(inside(&abs("/w/other"), &roots));
        assert!(!inside(&abs("/w/repo/../secret"), &roots));
        assert!(!inside(&abs("/w/repository/a"), &roots));
        assert!(!inside("src/a.rs", &roots));
        assert!(!inside(&abs("/etc/passwd"), &roots));
        assert!(!inside(&abs("/w/repo/a"), &[PathBuf::new()]));
        if cfg!(windows) {
            assert!(!inside("/w/repo/src/a.rs", &roots), "a path without a drive is not absolute on Windows");
            assert!(inside("C:/w/repo/src/a.rs", &roots), "either separator");
        }
    }

    fn ask(pool: &mut Pool, query: Query, session: Option<Seen>, commands: bool) -> Answer {
        let (reply, rx) = crossbeam_channel::unbounded();
        pool.ask(Job { req: 1, query, session, visible: None, commands, folders: vec![], reply });
        match rx.recv_timeout(std::time::Duration::from_secs(30)).unwrap() {
            DaemonMsg::Answer { answer, .. } => answer,
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn processes_are_read_for_a_process_question_and_never_otherwise() {
        let mut pool = Pool::new(std::env::temp_dir().join("haetty-no-such-state-dir"));
        let own = Seen { id: "s-1".into(), pid: Some(std::process::id()), ..Seen::default() };
        ask(&mut pool, Query::ListTasks, None, true);
        ask(&mut pool, Query::GetTokens { session: "s-1".into() }, Some(own.clone()), true);
        ask(&mut pool, Query::GetToolset { session: "s-1".into() }, Some(own.clone()), true);
        ask(&mut pool, Query::ListProcesses { session: "gone".into() }, None, true);
        assert_eq!(pool.proc_reads(), 0, "nothing under /proc is read before a question about processes");
        let q = Query::ListProcesses { session: "s-1".into() };
        let Answer::Processes { top, .. } = ask(&mut pool, q.clone(), Some(own), false) else { panic!() };
        assert_eq!(top, std::process::id());
        assert_eq!(pool.proc_reads(), 1);
        let none = Seen { id: "s-2".into(), pid: None, ..Seen::default() };
        let Answer::Processes { top, rows, .. } = ask(&mut pool, q, Some(none), true) else { panic!() };
        assert_eq!((top, rows.len()), (0, 0));
    }

    #[test]
    fn the_stamp_follows_paths_and_times() {
        let a = stamp(&["/a", "/b"], &[1, 2]);
        assert_eq!(a, stamp(&["/a", "/b"], &[1, 2]));
        assert_ne!(a, stamp(&["/a", "/b"], &[1, 3]));
        assert_ne!(a, stamp(&["/a/", "b"], &[1, 2]));
        assert_ne!(a, 0);
    }
}
