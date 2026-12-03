//! `haetty lesson` (stage PL): the person's notes on corrections, kept in the repository's `.haetty/lessons.tsv`, and
//! the worker that turns a group of them into a check. Also the parts the window shares: attaching a candidate,
//! adding a note, a worker's report turning its group encoded.

use std::path::{Path, PathBuf};

use haetty_cc::lessons::{self, Book, Lesson, State};
use haetty_proto::wire::{Correction, SessionInfo};
use haetty_proto::{Client, ConnectError, Role};

use crate::cli::json_str;
use crate::tasks::{self, Task};

pub const LESSON_USAGE: &str = "usage: haetty lesson add TEXT [--group NAME] [--incident] [--at FILE[:A-B]] \
     [--commit HASH] | list [--json] | show ID | drop ID | move ID GROUP | encode GROUP [--model MODEL] | \
     encoded GROUP --by CHECK [--rule N]";

/// The longest note kept (characters).
pub const MAX_NOTE: usize = 500;

/// The lessons file for `dir`, and its repository.
pub fn place(dir: &Path) -> (PathBuf, Option<PathBuf>) {
    (lessons::path_for(dir, &haetty_proto::paths::state_dir()), lessons::repo_root(dir))
}

/// The `docs/RULES.md` nearest to `dir`, looking up to the repository's top (a project can be a folder of it).
pub fn rules_file(dir: &Path, root: Option<&Path>) -> Option<PathBuf> {
    let root = root?;
    let mut at = Some(dir);
    while let Some(d) = at.filter(|d| d.starts_with(root)) {
        let f = d.join("docs").join("RULES.md");
        if f.is_file() {
            return Some(f);
        }
        at = d.parent();
    }
    None
}

/// A path as the lessons file keeps it: relative to the repository when it is inside.
pub fn relative(file: &str, root: Option<&Path>) -> String {
    match root.and_then(|r| Path::new(file).strip_prefix(r).ok()) {
        Some(p) => p.to_string_lossy().replace('\\', "/"),
        None => file.to_string(),
    }
}

/// Whether a candidate is newer than every lesson of `book` (a note written after it hides its mark).
pub fn candidate_open(c: &Correction, book: &Book) -> bool {
    let at = lessons::utc(c.at_ms);
    book.lessons().all(|l| l.time < at)
}

/// What a note takes from a candidate: (location, signal, evidence). Evidence only names an edit snapshot of the
/// session (`edit:ID@SESSION`); the snapshot itself stays in the daemon and may be gone later.
pub fn from_candidate(c: Option<&Correction>, session: &str, root: Option<&Path>) -> (String, String, String) {
    let Some(c) = c else { return (String::new(), "note".into(), String::new()) };
    let mut at = if c.file.is_empty() { String::new() } else { relative(&c.file, root) };
    if let (false, Some((a, b))) = (at.is_empty(), c.lines) {
        at.push_str(&format!(":{a}-{b}"));
    }
    let snapshot = matches!(c.kind.as_str(), "person-edit" | "re-edited") && !c.evidence.is_empty();
    let evidence = if snapshot { format!("edit:{}@{session}", c.evidence) } else { String::new() };
    (at, c.kind.clone(), evidence)
}

pub struct Note {
    pub text: String,
    pub group: String,
    pub incident: bool,
    pub location: String,
    pub signal: String,
    pub evidence: String,
}

fn clean(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(MAX_NOTE).collect()
}

/// Adds a note; returns the lesson and the group's open count.
pub fn add(path: &Path, n: &Note, now_ms: u64) -> Result<(Lesson, usize), String> {
    let text = clean(&n.text);
    if text.is_empty() {
        return Err("an empty note is not kept".into());
    }
    let group = clean(&n.group);
    lessons::update(path, |b| {
        let l = Lesson {
            id: b.next_id(),
            time: lessons::utc(now_ms),
            location: n.location.clone(),
            signal: if n.signal.is_empty() { "note".into() } else { n.signal.clone() },
            note: text,
            group: group.clone(),
            state: State::Open,
            link: String::new(),
            evidence: n.evidence.clone(),
            incident: n.incident,
        };
        b.add(l.clone());
        let open = b.lessons().filter(|x| x.group == group && x.state == State::Open).count();
        (l, open)
    })
    .map_err(|e| format!("{}: {e}", path.display()))
}

/// The group names of `book`, the newest used first.
pub fn group_names(book: &Book) -> Vec<String> {
    let mut v: Vec<String> = vec![];
    let all: Vec<&Lesson> = book.lessons().collect();
    for l in all.iter().rev() {
        if !l.group.is_empty() && !v.contains(&l.group) {
            v.push(l.group.clone());
        }
    }
    v
}

fn first_line(s: &str) -> String {
    let l = s.lines().map(str::trim).find(|l| !l.is_empty()).unwrap_or("");
    haetty_cc::msg::first_line(l)
}

/// Tasks that encode a group of this repository's lessons: a verified report makes the group's open lessons encoded
/// with the check it names (L3); else the reason is returned to be shown. Returns (group, reason) for the others.
pub fn sync(path: &Path, tasks: &[Task], list: &[SessionInfo]) -> Vec<(String, String)> {
    let Ok(book) = lessons::read(path) else { return vec![] };
    let mut reasons = vec![];
    let mut verified: Vec<(String, String)> = vec![];
    for t in tasks.iter().filter(|t| !t.lesson.is_empty()) {
        let open = book.lessons().any(|l| l.group == t.lesson && l.state == State::Open);
        if !open {
            continue;
        }
        let s = crate::coord::task_session(t, list);
        match s.and_then(|s| s.report.as_ref()) {
            Some(r) if r.status == "verified" => {
                let check = lessons::check_name(&r.artifact.0).unwrap_or_else(|| format!("task {}", t.id));
                verified.push((t.lesson.clone(), check));
            }
            Some(r) if r.status == "blocked" => {
                reasons.push((t.lesson.clone(), format!("{} blocked: {}", t.id, first_line(&r.blockers.0))))
            }
            Some(r) => {
                reasons.push((t.lesson.clone(), format!("{} needs review: {}", t.id, first_line(&r.next_action.0))))
            }
            None if s.is_some() => reasons.push((t.lesson.clone(), format!("{} working", t.id))),
            None => reasons.push((t.lesson.clone(), format!("{}: no worker session", t.id))),
        }
    }
    if !verified.is_empty() {
        let _ = lessons::update(path, |b| {
            for (group, check) in &verified {
                let rows: Vec<String> = b
                    .lessons()
                    .filter(|l| l.group == *group)
                    .flat_map(|l| l.link.split_whitespace().filter(|t| t.starts_with('#')).map(str::to_string))
                    .collect();
                let mut link = rows.first().cloned().map(|r| format!("{r} ")).unwrap_or_default();
                link.push_str(check);
                b.set_state(group, State::Encoded, &link);
            }
        });
        log::info!("lessons: {} group(s) encoded by their workers' reports", verified.len());
    }
    reasons
}

/// The worker for a group (L3): a task with its own worktree, made the way `haetty handoff --to worktree` makes one;
/// the first prompt is the summary of the group's notes. Returns the task and its session.
pub fn encode(
    path: &Path,
    dir: &Path,
    root: &Path,
    group: &str,
    model: &str,
    parent: Option<String>,
) -> Result<(Task, String), String> {
    let book = lessons::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let items: Vec<&Lesson> = book.lessons().filter(|l| l.group == group && l.state == State::Open).collect();
    if items.is_empty() {
        return Err(format!("group \"{group}\" has no open lesson"));
    }
    let rules_path = rules_file(dir, Some(root));
    let rules = rules_path.as_ref().and_then(|f| std::fs::read_to_string(f).ok()).unwrap_or_default();
    let mut rows: Vec<(u32, String)> = vec![];
    for n in items.iter().flat_map(|l| l.link.split_whitespace()).filter_map(|t| t.strip_prefix('#')?.parse().ok()) {
        if let (false, Some((rule, _, _))) = (rows.iter().any(|(m, _)| *m == n), lessons::rule_row(&rules, n)) {
            rows.push((n, rule));
        }
    }
    let mut text =
        lessons::encode_prompt(group, &items, &rows, "this task's briefing (the sidebar's Workers: summary)");
    if let Some(f) = rules_path.map(|f| relative(&f.to_string_lossy(), Some(root))).filter(|f| f != "docs/RULES.md") {
        text = text.replace("docs/RULES.md", &f);
    }
    let description = text.strip_suffix(haetty_cc::orch::REPORT).unwrap_or(&text).trim_end().to_string();
    let n = crate::coord::NewTask {
        draft: tasks::Draft {
            title: format!("lesson: {group}"),
            description,
            model: model.to_string(),
            ..Default::default()
        },
        repo: Some(root.to_string_lossy().into_owned()),
        parent,
        ..Default::default()
    };
    let (mut t, sid, _) = crate::coord::make(&n)?;
    t.lesson = group.to_string();
    tasks::save(&tasks::dir(), &t).map_err(|e| e.to_string())?;
    log::info!("lessons: task {} encodes a group of {} lesson(s)", t.id, items.len());
    Ok((t, sid))
}

fn connect() -> Option<Client> {
    let ep = haetty_proto::paths::Endpoint::default_for_user().ok()?;
    match Client::connect(&ep, Role::Control, "lesson") {
        Ok(c) => Some(c),
        Err(ConnectError::NotRunning) => None,
        Err(_) => None,
    }
}

fn own_session(c: &Client) -> Option<String> {
    let id = std::env::var(haetty_proto::product::SESSION_ENV).ok()?;
    c.list_sessions().ok()?.iter().any(|s| s.id == id).then_some(id)
}

fn now_ms() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis() as u64)
}

fn flag(args: &[String], name: &str) -> Option<String> {
    args.iter().position(|a| a == name).and_then(|i| args.get(i + 1)).cloned()
}

fn plain(args: &[String], with_value: &[&str]) -> Vec<String> {
    let mut out = vec![];
    let mut skip = false;
    for a in args {
        if skip {
            skip = false;
        } else if with_value.contains(&a.as_str()) {
            skip = true;
        } else if !a.starts_with("--") {
            out.push(a.clone());
        }
    }
    out
}

fn lesson_text(l: &Lesson) -> String {
    let at = if l.location.is_empty() { String::new() } else { format!(" {}", l.location) };
    let mut t = format!("  {} {} {}{at} · {}", l.id, l.time, l.signal, l.note);
    if l.state != State::Open {
        t.push_str(&format!(
            " [{}{}]",
            l.state.as_str(),
            if l.link.is_empty() { String::new() } else { format!(": {}", l.link) }
        ));
    }
    if l.incident {
        t.push_str(" [incident]");
    }
    t
}

fn list_text(path: &Path, book: &Book, reasons: &[(String, String)]) -> String {
    let mut out = format!("{}\n", path.display());
    if book.lessons().next().is_none() {
        out.push_str("no lessons yet: haetty lesson add \"what was corrected\"\n");
        return out;
    }
    for g in book.groups() {
        let name = if g.name.is_empty() { "(no group)" } else { &g.name };
        let mut line = format!("{name}: {} open", g.open);
        if g.encoded > 0 {
            line.push_str(&format!(", {} encoded", g.encoded));
        }
        if g.waiting() && !g.name.is_empty() {
            line.push_str(&format!(" · encode: haetty lesson encode \"{}\"", g.name));
        }
        if let Some((_, r)) = reasons.iter().find(|(n, _)| *n == g.name) {
            line.push_str(&format!(" · {r}"));
        }
        out.push_str(&line);
        out.push('\n');
        for l in book.lessons().filter(|l| l.group == g.name) {
            out.push_str(&lesson_text(l));
            out.push('\n');
        }
    }
    out
}

fn list_json(book: &Book) -> String {
    let items: Vec<String> = book
        .lessons()
        .map(|l| {
            format!(
                "{{\"id\":{},\"time\":{},\"location\":{},\"signal\":{},\"note\":{},\"group\":{},\"state\":{},\"link\":{},\"evidence\":{},\"incident\":{}}}",
                json_str(&l.id),
                json_str(&l.time),
                json_str(&l.location),
                json_str(&l.signal),
                json_str(&l.note),
                json_str(&l.group),
                json_str(l.state.as_str()),
                json_str(&l.link),
                json_str(&l.evidence),
                l.incident
            )
        })
        .collect();
    format!("[{}]", items.join(","))
}

fn evidence_text(c: Option<&Client>, e: &str) -> String {
    if e.is_empty() {
        return "none".into();
    }
    if let Some((id, sid)) = e.strip_prefix("edit:").and_then(|r| r.split_once('@')) {
        let kept = c.and_then(|c| c.get_edit_by(sid, Some(id)).ok().flatten()).is_some();
        return if kept { format!("{e} (kept)") } else { format!("{e} (no evidence: the snapshot is gone)") };
    }
    e.to_string()
}

pub fn run(args: &[String]) -> (String, i32) {
    match run_inner(args) {
        Ok(s) => (s, 0),
        Err(e) => (format!("haetty lesson: {e}"), 1),
    }
}

fn run_inner(args: &[String]) -> Result<String, String> {
    let Some((cmd, rest)) = args.split_first() else { return Err(LESSON_USAGE.into()) };
    let cwd = std::env::current_dir().map_err(|e| e.to_string())?;
    let (path, root) = place(&cwd);
    match cmd.as_str() {
        "add" => {
            let words = plain(rest, &["--group", "--at", "--commit"]);
            let text = words.join(" ");
            let c = connect();
            let sid = c.as_ref().and_then(own_session);
            let book = lessons::read(&path).unwrap_or_default();
            let cand = match (&c, &sid) {
                (Some(c), Some(s)) => {
                    c.claude_state(s).ok().and_then(|i| i.correction).filter(|x| candidate_open(x, &book))
                }
                _ => None,
            };
            let (mut location, signal, mut evidence) =
                from_candidate(cand.as_ref(), sid.as_deref().unwrap_or(""), root.as_deref());
            if let Some(at) = flag(rest, "--at") {
                let (f, lines) = at
                    .rsplit_once(':')
                    .filter(|(_, l)| l.contains('-') || l.parse::<u32>().is_ok())
                    .unwrap_or((&at, ""));
                let abs = cwd.join(f);
                location = relative(&abs.to_string_lossy(), root.as_deref());
                if !lines.is_empty() {
                    location.push_str(&format!(":{lines}"));
                }
            }
            if let Some(h) = flag(rest, "--commit") {
                evidence = format!("commit:{h}");
            }
            let n = Note {
                text,
                group: flag(rest, "--group").unwrap_or_default(),
                incident: rest.iter().any(|a| a == "--incident"),
                location,
                signal,
                evidence,
            };
            let (l, open) = add(&path, &n, now_ms())?;
            let group = if l.group.is_empty() { String::new() } else { format!(" in \"{}\"", l.group) };
            let mut out = format!("{} noted{group} ({}): {}", l.id, l.signal, path.display());
            if open >= 2 || (l.incident && !l.group.is_empty()) {
                out.push_str(&format!("\n{open} open: haetty lesson encode \"{}\" hands it to a worker", l.group));
            }
            Ok(out)
        }
        "list" => {
            let book = lessons::read(&path).map_err(|e| e.to_string())?;
            if rest.iter().any(|a| a == "--json") {
                return Ok(list_json(&book));
            }
            let reasons = match connect().and_then(|c| c.list_sessions().ok()) {
                Some(list) => sync(&path, &tasks::load_all(&tasks::dir()), &list),
                None => vec![],
            };
            let book = lessons::read(&path).map_err(|e| e.to_string())?;
            Ok(list_text(&path, &book, &reasons).trim_end().to_string())
        }
        "show" => {
            let id = rest.first().ok_or(LESSON_USAGE)?;
            let book = lessons::read(&path).map_err(|e| e.to_string())?;
            let l = book.get(id).ok_or(format!("no lesson {id} in {}", path.display()))?;
            let c = connect();
            Ok(format!(
                "{}\ntime      {}\nlocation  {}\nsignal    {}\nnote      {}\ngroup     {}\nstate     {}\nlink      {}\nevidence  {}\nincident  {}",
                l.id,
                l.time,
                if l.location.is_empty() { "none" } else { &l.location },
                l.signal,
                l.note,
                if l.group.is_empty() { "none" } else { &l.group },
                l.state.as_str(),
                if l.link.is_empty() { "none" } else { &l.link },
                evidence_text(c.as_ref(), &l.evidence),
                if l.incident { "yes" } else { "no" }
            ))
        }
        "drop" | "move" => {
            let id = rest.first().ok_or(LESSON_USAGE)?.clone();
            let group = rest.get(1).cloned();
            let move_to = cmd == "move";
            if move_to && group.is_none() {
                return Err(LESSON_USAGE.into());
            }
            let done = lessons::update(&path, |b| match (move_to, b.get_mut(&id)) {
                (true, Some(_)) => b.move_to(&id, &clean(group.as_deref().unwrap_or(""))),
                (false, Some(l)) => {
                    l.state = State::Dropped;
                    true
                }
                (_, None) => false,
            })
            .map_err(|e| e.to_string())?;
            if !done {
                return Err(format!("no lesson {id} in {}", path.display()));
            }
            Ok(if move_to { format!("{id} moved") } else { format!("{id} dropped") })
        }
        "encode" => {
            let group = plain(rest, &["--model"]).join(" ");
            if group.is_empty() {
                return Err(LESSON_USAGE.into());
            }
            let root = root.ok_or("not in a git repository: a worker needs one")?;
            let parent = connect().as_ref().and_then(own_session);
            let (t, sid) = encode(&path, &cwd, &root, &group, &flag(rest, "--model").unwrap_or_default(), parent)?;
            Ok(format!(
                "{} on {} in {}: session {sid}, detached (open it from the sidebar's Workers); its report turns \"{group}\" encoded; wait: haetty wait worker {}",
                t.id, t.branch, t.worktree, t.id
            ))
        }
        "encoded" => {
            let group = plain(rest, &["--by", "--rule"]).join(" ");
            let check = flag(rest, "--by").ok_or(LESSON_USAGE)?;
            if group.is_empty() {
                return Err(LESSON_USAGE.into());
            }
            let rule: Option<u32> = match flag(rest, "--rule") {
                Some(r) => Some(r.trim_start_matches('#').parse().map_err(|_| format!("--rule {r}: a row number"))?),
                None => None,
            };
            let link = match rule {
                Some(n) => format!("#{n} {check}"),
                None => check.clone(),
            };
            let row = match (rule, root.as_deref()) {
                (Some(n), Some(root)) => {
                    let file = rules_file(&cwd, Some(root)).ok_or("no docs/RULES.md in this repository")?;
                    let text = std::fs::read_to_string(&file).map_err(|e| format!("{}: {e}", file.display()))?;
                    let (_, enforcement, _) =
                        lessons::rule_row(&text, n).ok_or(format!("docs/RULES.md has no row #{n}"))?;
                    Some((n, file, text, enforcement.starts_with("`none`")))
                }
                _ => None,
            };
            let n =
                lessons::update(&path, |b| b.set_state(&group, State::Encoded, &link)).map_err(|e| e.to_string())?;
            if n == 0 {
                return Err(format!("group \"{group}\" has no open lesson"));
            }
            let mut out = format!("{n} lesson(s) of \"{group}\" encoded by {check}");
            if let Some((n, file, text, none)) = row {
                if none {
                    let new = lessons::set_enforcement(&text, n, &format!("Check: `{check}` (lessons, \"{group}\")."))?;
                    std::fs::write(&file, new).map_err(|e| format!("{}: {e}", file.display()))?;
                    out.push_str(&format!("; docs/RULES.md row #{n} now names it"));
                } else {
                    out.push_str(&format!("; docs/RULES.md row #{n} already has an enforcement (left as it is)"));
                }
            }
            Ok(out)
        }
        _ => Err(LESSON_USAGE.into()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn corr(kind: &str, file: &str, at_ms: u64) -> Correction {
        Correction { kind: kind.into(), file: file.into(), lines: Some((3, 5)), evidence: "toolu_1".into(), at_ms }
    }

    #[test]
    fn a_candidate_gives_place_kind_and_only_a_snapshot_as_evidence() {
        let root = Path::new("/r");
        let (at, kind, ev) = from_candidate(Some(&corr("person-edit", "/r/src/a.rs", 1)), "s1", Some(root));
        assert_eq!((at.as_str(), kind.as_str(), ev.as_str()), ("src/a.rs:3-5", "person-edit", "edit:toolu_1@s1"));
        let (at, kind, ev) = from_candidate(Some(&corr("rejected", "/elsewhere/b.rs", 1)), "s1", Some(root));
        assert_eq!((at.as_str(), kind.as_str(), ev.as_str()), ("/elsewhere/b.rs:3-5", "rejected", ""));
        let (at, kind, ev) = from_candidate(Some(&corr("interrupted", "", 1)), "s1", Some(root));
        assert_eq!((at.as_str(), kind.as_str(), ev.as_str()), ("", "interrupted", ""));
        assert_eq!(from_candidate(None, "s1", None), (String::new(), "note".into(), String::new()));
    }

    #[test]
    fn the_nearest_rules_file_up_to_the_repository_top() {
        let top = std::env::temp_dir().join(format!("haetty-rulesfile-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&top);
        let src = top.join("haetty").join("crates").join("x");
        std::fs::create_dir_all(&src).unwrap();
        std::fs::create_dir_all(top.join(".git")).unwrap();
        assert_eq!(rules_file(&src, Some(&top)), None);
        std::fs::create_dir_all(top.join("docs")).unwrap();
        std::fs::write(top.join("docs").join("RULES.md"), "| 1 | a | `none` | b |\n").unwrap();
        assert_eq!(rules_file(&src, Some(&top)), Some(top.join("docs").join("RULES.md")));
        std::fs::create_dir_all(top.join("haetty").join("docs")).unwrap();
        std::fs::write(top.join("haetty").join("docs").join("RULES.md"), "x").unwrap();
        assert_eq!(rules_file(&src, Some(&top)), Some(top.join("haetty").join("docs").join("RULES.md")));
        assert_eq!(rules_file(&src, None), None);
        assert_eq!(place(&src).1.as_deref(), Some(top.as_path()));
        let _ = std::fs::remove_dir_all(&top);
    }

    #[test]
    fn notes_groups_sync_and_the_mark() {
        let dir = std::env::temp_dir().join(format!("haetty-lessoncli-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let path = dir.join("lessons.tsv");
        let n = |text: &str, group: &str| Note {
            text: text.into(),
            group: group.into(),
            incident: false,
            location: String::new(),
            signal: String::new(),
            evidence: String::new(),
        };
        assert!(add(&path, &n("  ", "g"), 1000).is_err());
        let (l1, open) = add(&path, &n("wrong\tname\nagain", "names"), 1_764_000_000_000).unwrap();
        assert_eq!((l1.id.as_str(), l1.note.as_str(), l1.signal.as_str(), open), ("L1", "wrong name again", "note", 1));
        let (_, open) = add(&path, &n("the name once more", " names "), 1_764_000_001_000).unwrap();
        assert_eq!(open, 2);
        add(&path, &n("other", "stable"), 1_764_000_002_000).unwrap();
        let book = lessons::read(&path).unwrap();
        assert_eq!(group_names(&book), ["stable", "names"]);
        assert!(!candidate_open(&corr("rejected", "", 1_764_000_001_500), &book));
        assert!(candidate_open(&corr("rejected", "", 1_764_000_009_000), &book));
        let t = Task { id: "t7".into(), worktree: "/w/t7".into(), lesson: "names".into(), ..Default::default() };
        let mut s = SessionInfo {
            id: "s7".into(),
            program: "claude".into(),
            title: String::new(),
            cwd: "/w/t7".into(),
            state: haetty_proto::SessionState::Running,
            created_ms: 1,
            pid: None,
            cols: 80,
            rows: 24,
            args: vec![],
            attached: 0,
            claude_session: String::new(),
            attention: Default::default(),
            busy: false,
            turns: 0,
            background: 0,
            report: None,
            observable: false,
            scrollback: 0,
            messages: Default::default(),
            pty: String::new(),
        };
        assert_eq!(
            sync(&path, std::slice::from_ref(&t), std::slice::from_ref(&s)),
            [("names".into(), "t7 working".into())]
        );
        s.report = Some(haetty_proto::wire::WorkerReport {
            status: "verified".into(),
            artifact: haetty_proto::wire::Secret("CHECK: tools/check-names.sh; docs/RULES.md".into()),
            ..Default::default()
        });
        assert!(sync(&path, &[t], &[s]).is_empty());
        let book = lessons::read(&path).unwrap();
        let names: Vec<&Lesson> = book.lessons().filter(|l| l.group == "names").collect();
        assert!(names.iter().all(|l| l.state == State::Encoded && l.link == "tools/check-names.sh"), "{names:?}");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
