//! Lessons: one-line notes the person writes when they corrected the AI by hand,
//! grouped, which a worker later turns into a check. Stored in the repository's
//! `.haetty/lessons.tsv`; `docs/RULES.md` (rows and counts) is read and one row can be changed.

use std::fs;
use std::io::{self, ErrorKind};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use crate::orch;

/// The first line of the file.
pub const HEADER: &str = "# haetty lessons 1: id, time, location, signal, note, group, state, link, evidence, incident";

const FIELDS: usize = 10;
const LOCK_RETRY: Duration = Duration::from_millis(20);
const LOCK_WAIT: Duration = Duration::from_secs(3);
const LOCK_STALE: Duration = Duration::from_secs(10);

/// Where a lesson stands.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State {
    Open,
    Encoded,
    Dropped,
}

impl State {
    pub fn as_str(self) -> &'static str {
        match self {
            State::Open => "open",
            State::Encoded => "encoded",
            State::Dropped => "dropped",
        }
    }

    pub fn parse(s: &str) -> Option<State> {
        match s {
            "open" => Some(State::Open),
            "encoded" => Some(State::Encoded),
            "dropped" => Some(State::Dropped),
            _ => None,
        }
    }
}

/// One note.
#[derive(Clone, Debug, PartialEq)]
pub struct Lesson {
    pub id: String,
    /// UTC, like `2026-12-01T10:44:10Z`.
    pub time: String,
    /// `path/in/repo:12-18`, `path` or empty.
    pub location: String,
    /// A kind name (`rejected`, `interrupted`, `person-edit`, `repeated-failure`, `re-edited`) or `note`.
    pub signal: String,
    pub note: String,
    pub group: String,
    pub state: State,
    /// A RULES.md row as `#93` and/or a check name; empty when none.
    pub link: String,
    /// A commit hash or an edit-snapshot id; empty when none.
    pub evidence: String,
    pub incident: bool,
}

/// Unix ms to `2026-12-01T10:44:10Z` (UTC).
pub fn utc(ms: u64) -> String {
    let secs = ms / 1000;
    let days = (secs / 86_400) as i64;
    let rem = secs % 86_400;
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(m <= 2);
    format!("{y:04}-{m:02}-{d:02}T{:02}:{:02}:{:02}Z", rem / 3600, rem % 3600 / 60, rem % 60)
}

fn escape(s: &str) -> String {
    let mut o = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '\\' => o.push_str("\\\\"),
            '\t' => o.push_str("\\t"),
            '\n' => o.push_str("\\n"),
            '\r' => o.push_str("\\r"),
            c => o.push(c),
        }
    }
    o
}

fn unescape(s: &str) -> Option<String> {
    let mut o = String::with_capacity(s.len());
    let mut it = s.chars();
    while let Some(c) = it.next() {
        if c != '\\' {
            o.push(c);
            continue;
        }
        o.push(match it.next()? {
            '\\' => '\\',
            't' => '\t',
            'n' => '\n',
            'r' => '\r',
            _ => return None,
        });
    }
    Some(o)
}

fn render_lesson(l: &Lesson) -> String {
    let incident = if l.incident { "yes" } else { "" };
    [&l.id, &l.time, &l.location, &l.signal, &l.note, &l.group, l.state.as_str(), &l.link, &l.evidence, incident]
        .iter()
        .map(|f| escape(f))
        .collect::<Vec<_>>()
        .join("\t")
}

fn parse_lesson(line: &str) -> Option<Lesson> {
    let f: Vec<&str> = line.split('\t').collect();
    if f.len() != FIELDS {
        return None;
    }
    let mut u = Vec::with_capacity(FIELDS);
    for x in &f {
        u.push(unescape(x)?);
    }
    let state = State::parse(&u[6])?;
    let incident = match u[9].as_str() {
        "yes" => true,
        "" => false,
        _ => return None,
    };
    if u[0].is_empty() {
        return None;
    }
    let mut it = u.into_iter();
    let mut next = || it.next().unwrap_or_default();
    let (id, time, location, signal, note, group) = (next(), next(), next(), next(), next(), next());
    let (_, link, evidence) = (next(), next(), next());
    Some(Lesson { id, time, location, signal, note, group, state, link, evidence, incident })
}

#[derive(Clone, Debug, PartialEq)]
enum Line {
    Lesson(Lesson),
    Raw(String),
}

/// A lessons file: lessons and lines kept verbatim, in order.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Book {
    lines: Vec<Line>,
}

/// The lessons of one group.
#[derive(Clone, Debug, PartialEq)]
pub struct Group {
    /// Empty for the lessons without a group.
    pub name: String,
    pub open: usize,
    pub encoded: usize,
    pub dropped: usize,
    pub incident_open: bool,
    /// The first non-empty link among the group's lessons.
    pub link: String,
}

impl Group {
    /// `encode: <group>` is shown for it.
    pub fn waiting(&self) -> bool {
        self.open >= 2 || (self.incident_open && self.open >= 1)
    }
}

impl Book {
    pub fn parse(text: &str) -> Book {
        let mut lines = Vec::new();
        for (i, line) in text.split_terminator('\n').enumerate() {
            if i == 0 && line == HEADER {
                continue;
            }
            match parse_lesson(line) {
                Some(l) if !line.starts_with('#') => lines.push(Line::Lesson(l)),
                _ => lines.push(Line::Raw(line.to_string())),
            }
        }
        Book { lines }
    }

    pub fn render(&self) -> String {
        let mut o = String::from(HEADER);
        o.push('\n');
        for l in &self.lines {
            match l {
                Line::Lesson(l) => o.push_str(&render_lesson(l)),
                Line::Raw(r) => o.push_str(r),
            }
            o.push('\n');
        }
        o
    }

    pub fn lessons(&self) -> impl Iterator<Item = &Lesson> {
        self.lines.iter().filter_map(|l| match l {
            Line::Lesson(l) => Some(l),
            Line::Raw(_) => None,
        })
    }

    fn lessons_mut(&mut self) -> impl Iterator<Item = &mut Lesson> {
        self.lines.iter_mut().filter_map(|l| match l {
            Line::Lesson(l) => Some(l),
            Line::Raw(_) => None,
        })
    }

    pub fn get(&self, id: &str) -> Option<&Lesson> {
        self.lessons().find(|l| l.id == id)
    }

    pub fn get_mut(&mut self, id: &str) -> Option<&mut Lesson> {
        self.lessons_mut().find(|l| l.id == id)
    }

    pub fn add(&mut self, l: Lesson) {
        self.lines.push(Line::Lesson(l));
    }

    /// `L<n>` with n one above the highest numeric suffix in use.
    pub fn next_id(&self) -> String {
        let max = self.lessons().filter_map(|l| l.id.strip_prefix('L')?.parse::<u64>().ok()).max().unwrap_or(0);
        format!("L{}", max + 1)
    }

    /// Groups in first-seen order.
    pub fn groups(&self) -> Vec<Group> {
        let mut out: Vec<Group> = Vec::new();
        for l in self.lessons() {
            let i = match out.iter().position(|g| g.name == l.group) {
                Some(i) => i,
                None => {
                    out.push(Group {
                        name: l.group.clone(),
                        open: 0,
                        encoded: 0,
                        dropped: 0,
                        incident_open: false,
                        link: String::new(),
                    });
                    out.len() - 1
                }
            };
            let g = &mut out[i];
            match l.state {
                State::Open => {
                    g.open += 1;
                    g.incident_open |= l.incident;
                }
                State::Encoded => g.encoded += 1,
                State::Dropped => g.dropped += 1,
            }
            if g.link.is_empty() {
                g.link = l.link.clone();
            }
        }
        out
    }

    /// Sets the state of every open lesson of `group` (and its link when `link` is not empty); returns how many.
    pub fn set_state(&mut self, group: &str, state: State, link: &str) -> usize {
        let mut n = 0;
        for l in self.lessons_mut().filter(|l| l.group == group && l.state == State::Open) {
            l.state = state;
            if !link.is_empty() {
                l.link = link.to_string();
            }
            n += 1;
        }
        n
    }

    /// Puts a lesson into a group; false when the id is unknown.
    pub fn move_to(&mut self, id: &str, group: &str) -> bool {
        match self.get_mut(id) {
            Some(l) => {
                l.group = group.to_string();
                true
            }
            None => false,
        }
    }
}

/// The directory holding a `.git` entry, searching `dir` and its parents.
pub fn repo_root(dir: &Path) -> Option<PathBuf> {
    dir.ancestors().find(|d| d.join(".git").exists()).map(Path::to_path_buf)
}

/// `<repo root>/.haetty/lessons.tsv`, else `<state_dir>/lessons.tsv`.
pub fn path_for(dir: &Path, state_dir: &Path) -> PathBuf {
    match repo_root(dir) {
        Some(r) => r.join(".haetty").join("lessons.tsv"),
        None => state_dir.join("lessons.tsv"),
    }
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

/// Reads the book; a missing file is an empty book.
pub fn read(path: &Path) -> io::Result<Book> {
    match fs::read(path) {
        Ok(b) => Ok(Book::parse(&String::from_utf8_lossy(&b))),
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(Book::default()),
        Err(e) => Err(e),
    }
}

fn sibling(path: &Path, suffix: &str) -> PathBuf {
    let mut s = path.as_os_str().to_os_string();
    s.push(suffix);
    PathBuf::from(s)
}

struct Lock(PathBuf);

impl Lock {
    fn take(path: PathBuf) -> io::Result<Lock> {
        let start = std::time::Instant::now();
        loop {
            match fs::OpenOptions::new().write(true).create_new(true).open(&path) {
                Ok(_) => return Ok(Lock(path)),
                Err(e) if e.kind() == ErrorKind::AlreadyExists || refused_while_the_old_lock_goes(&e) => {
                    let age = fs::metadata(&path)
                        .and_then(|m| m.modified())
                        .ok()
                        .and_then(|t| SystemTime::now().duration_since(t).ok());
                    if e.kind() == ErrorKind::AlreadyExists && age.is_some_and(|a| a > LOCK_STALE) {
                        let _ = fs::remove_file(&path);
                        continue;
                    }
                    if start.elapsed() >= LOCK_WAIT {
                        return Err(if e.kind() == ErrorKind::AlreadyExists {
                            io::Error::new(ErrorKind::TimedOut, "the lessons file stays locked")
                        } else {
                            e
                        });
                    }
                    std::thread::sleep(LOCK_RETRY);
                }
                Err(e) => return Err(e),
            }
        }
    }
}

fn refused_while_the_old_lock_goes(e: &io::Error) -> bool {
    cfg!(windows) && e.kind() == ErrorKind::PermissionDenied
}

impl Drop for Lock {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.0);
    }
}

/// Reads the book under a lock, runs `f`, and writes it back (temp file, then rename).
pub fn update<R>(path: &Path, f: impl FnOnce(&mut Book) -> R) -> io::Result<R> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let _lock = Lock::take(sibling(path, ".lock"))?;
    let mut book = read(path)?;
    let r = f(&mut book);
    let tmp = sibling(path, ".tmp");
    let written = fs::write(&tmp, book.render()).and_then(|()| fs::rename(&tmp, path));
    if written.is_err() {
        let _ = fs::remove_file(&tmp);
    }
    written?;
    Ok(r)
}

pub use haetty_proto::query::RuleCounts as Rules;

/// Byte spans of the cells of a table line, split on `|` not preceded by a backslash.
fn cell_spans(line: &str) -> Vec<(usize, usize)> {
    let b = line.as_bytes();
    let mut spans = Vec::new();
    let mut start = 0;
    for (i, &c) in b.iter().enumerate() {
        if c == b'|' && (i == 0 || b[i - 1] != b'\\') {
            spans.push((start, i));
            start = i + 1;
        }
    }
    spans.push((start, b.len()));
    spans
}

fn body(line: &str) -> &str {
    line.trim_end_matches(['\n', '\r'])
}

/// A data row: its number and the spans of rule, enforcement and where.
type Row = (u32, [(usize, usize); 3]);

fn parse_row(line: &str) -> Option<Row> {
    let line = body(line);
    if !line.starts_with('|') {
        return None;
    }
    let s = cell_spans(line);
    if s.len() < 5 {
        return None;
    }
    let n = line[s[1].0..s[1].1].trim().parse::<u32>().ok()?;
    Some((n, [s[2], s[3], s[4]]))
}

fn cell(line: &str, span: (usize, usize)) -> &str {
    line[span.0..span.1].trim()
}

/// Total, `none` and `Partial` rows of the table.
pub fn rules_summary(text: &str) -> Rules {
    let mut r = Rules::default();
    for line in text.lines() {
        if let Some((_, [_, e, _])) = parse_row(line) {
            let e = cell(line, e);
            r.total += 1;
            r.none += usize::from(e.starts_with("`none`"));
            r.partial += usize::from(e.starts_with("Partial"));
        }
    }
    r
}

/// The rule, enforcement and where cells of row `n`, trimmed.
pub fn rule_row(text: &str, n: u32) -> Option<(String, String, String)> {
    text.lines().find_map(|line| {
        let (k, [a, b, c]) = parse_row(line)?;
        (k == n).then(|| (cell(line, a).to_string(), cell(line, b).to_string(), cell(line, c).to_string()))
    })
}

const NONE_HEADING: &str = "## Rules without an enforcement";
const NONE_COUNT: &str = "Rows whose enforcement is `none`";

/// Changes the enforcement cell of row `n` and recomputes the count and list lines of the
/// "Rules without an enforcement" section; every other byte stays as it was.
pub fn set_enforcement(text: &str, n: u32, enforcement: &str) -> Result<String, String> {
    if enforcement.contains(['\n', '\r']) {
        return Err("the enforcement must be one line".to_string());
    }
    let new_cell = format!(" {} ", enforcement.trim().replace('|', "\\|"));
    let mut lines: Vec<String> = text.split_inclusive('\n').map(str::to_string).collect();
    let mut found = false;
    for l in &mut lines {
        if let Some((k, [_, e, _])) = parse_row(l) {
            if k == n {
                l.replace_range(e.0..e.1, &new_cell);
                found = true;
                break;
            }
        }
    }
    if !found {
        return Err(format!("no row #{n} in RULES.md"));
    }
    let mut total = 0;
    let mut none = Vec::new();
    for l in &lines {
        if let Some((k, [_, e, _])) = parse_row(l) {
            total += 1;
            if cell(l, e).starts_with("`none`") {
                none.push(k);
            }
        }
    }
    let mut in_section = false;
    let mut list_done = false;
    for l in &mut lines {
        let b = body(l);
        let end = l[b.len()..].to_string();
        if b == NONE_HEADING {
            in_section = true;
        } else if in_section && b.starts_with(NONE_COUNT) {
            if let Some(i) = b.rfind(": ") {
                *l = format!("{}: {} of {total}.{end}", &b[..i], none.len());
            }
        } else if in_section && !list_done && b.starts_with('#') {
            let list: Vec<String> = none.iter().map(|k| format!("#{k}")).collect();
            *l = format!("{}{end}", list.join(", "));
            list_done = true;
        }
    }
    Ok(lines.concat())
}

/// The prompt of the worker that turns a group of lessons into a check.
pub fn encode_prompt(group: &str, items: &[&Lesson], rules: &[(u32, String)], summary_path: &str) -> String {
    let mut p = format!("[haetty: lesson group \"{group}\"; the summary file: {summary_path}]\n\nThe lessons:\n");
    for l in items {
        let location = if l.location.is_empty() { "no location" } else { &l.location };
        let evidence = if l.evidence.is_empty() { "no evidence" } else { &l.evidence };
        p.push_str(&format!("- {} ({}; {}; {}; {}): {}", l.id, l.time, location, l.signal, evidence, l.note));
        if l.incident {
            p.push_str(" [incident]");
        }
        p.push('\n');
    }
    p.push_str("\nRelated rows of docs/RULES.md:\n");
    if rules.is_empty() {
        p.push_str("none linked\n");
    }
    for (n, rule) in rules {
        p.push_str(&format!("#{n} {rule}\n"));
    }
    p.push_str(
        "\nFollow the encode-in-structure skill. Choose the smallest means of enforcement \
         (structure or types > lint > test > CI). First show the new check failing by reproducing \
         the past mistake, then show it passing on the current code. Change that line of docs/RULES.md. \
         Do not build a tool that grows bigger than the work; report it as a proposal. \
         Do not touch protected areas (CLAUDE.md, \"Protected areas\").\n\n",
    );
    p.push_str(
        "Put the check's name as the first item of ARTIFACT, as `CHECK: <name>` \
         (a script path, a test name or a lint name).\n\n",
    );
    p.push_str(orch::REPORT);
    p
}

/// The name after `CHECK:` in a worker's ARTIFACT text, up to `;`, `, ` or the line end.
pub fn check_name(artifact: &str) -> Option<String> {
    let lower = artifact.to_ascii_lowercase();
    let mut from = 0;
    while let Some(i) = lower[from..].find("check:") {
        let at = from + i;
        from = at + 6;
        if artifact[..at].chars().next_back().is_some_and(|c| c.is_alphanumeric()) {
            continue;
        }
        let rest = artifact[from..].trim_start_matches([' ', '\t', '*', '`']);
        let line = rest.lines().next().unwrap_or("");
        let end = [line.find(';'), line.find(", ")].into_iter().flatten().min().unwrap_or(line.len());
        let name = line[..end].replace('`', "");
        let name = name.trim().trim_end_matches('*').trim();
        if !name.is_empty() {
            return Some(name.to_string());
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};

    const RULES: &str = include_str!("../../../docs/RULES.md");

    struct Tmp(PathBuf);

    impl Tmp {
        fn new() -> Tmp {
            static N: AtomicUsize = AtomicUsize::new(0);
            let nanos = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).map_or(0, |d| d.as_nanos());
            let p = std::env::temp_dir().join(format!(
                "haetty-lessons-{}-{}-{nanos}",
                std::process::id(),
                N.fetch_add(1, Ordering::SeqCst)
            ));
            fs::create_dir_all(&p).unwrap();
            Tmp(p)
        }
    }

    impl Drop for Tmp {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn lesson(id: &str, group: &str, state: State, incident: bool) -> Lesson {
        Lesson {
            id: id.into(),
            time: "2026-12-01T10:44:10Z".into(),
            location: "src/a.rs:12-18".into(),
            signal: "note".into(),
            note: "use the helper".into(),
            group: group.into(),
            state,
            link: String::new(),
            evidence: String::new(),
            incident,
        }
    }

    #[test]
    fn escapes_round_trip() {
        let mut l = lesson("L1", "g", State::Open, true);
        l.note = "a\tb\nc\r\nd\\e\\t\\".into();
        l.location = "tail\\".into();
        let mut b = Book::default();
        b.add(l.clone());
        let text = b.render();
        assert_eq!(text.lines().count(), 2);
        let back = Book::parse(&text);
        assert_eq!(back.get("L1"), Some(&l));
        assert_eq!(back.render(), text);
    }

    #[test]
    fn broken_lines_survive_byte_for_byte() {
        let good = render_lesson(&lesson("L2", "g", State::Open, false));
        let raw = [
            "# a comment",
            "too\tfew",
            "",
            "L9\tt\tl\ts\tn\tg\tweird\t\t\t",
            "\tt\tl\ts\tn\tg\topen\t\t\t",
            "L8\tt\tl\ts\tbad\\q\tg\topen\t\t\t",
            "L7\tt\tl\ts\tn\tg\topen\t\t\tmaybe",
            "L6\tt\tl\ts\tn\tg\topen\t\t\t\r",
        ];
        let mut text = format!("{HEADER}\n");
        for r in &raw[..4] {
            text.push_str(r);
            text.push('\n');
        }
        text.push_str(&good);
        text.push('\n');
        for r in &raw[4..] {
            text.push_str(r);
            text.push('\n');
        }
        let b = Book::parse(&text);
        assert_eq!(b.lessons().count(), 1);
        assert_eq!(b.render(), text);
        assert_eq!(Book::default().render(), format!("{HEADER}\n"));
        assert_eq!(Book::parse("").render(), format!("{HEADER}\n"));
    }

    #[test]
    fn groups_and_waiting() {
        let mut b = Book::default();
        b.add(lesson("L1", "a", State::Open, false));
        b.add(lesson("L2", "", State::Open, true));
        b.add(lesson("L3", "a", State::Open, false));
        b.add(lesson("L4", "b", State::Encoded, false));
        b.add(lesson("L5", "b", State::Open, true));
        b.add(lesson("L6", "c", State::Open, false));
        b.add(lesson("L7", "c", State::Dropped, false));
        let g = b.groups();
        let names: Vec<&str> = g.iter().map(|g| g.name.as_str()).collect();
        assert_eq!(names, ["a", "", "b", "c"]);
        assert_eq!((g[0].open, g[0].waiting()), (2, true));
        assert_eq!((g[1].open, g[1].incident_open, g[1].waiting()), (1, true, true));
        assert_eq!((g[2].open, g[2].encoded, g[2].waiting()), (1, 1, true));
        assert_eq!((g[3].open, g[3].dropped, g[3].waiting()), (1, 1, false));
    }

    #[test]
    fn set_state_changes_only_open_lessons() {
        let mut b = Book::default();
        b.add(lesson("L1", "a", State::Open, false));
        b.add(lesson("L2", "a", State::Dropped, false));
        b.add(lesson("L3", "a", State::Open, false));
        b.add(lesson("L4", "b", State::Open, false));
        assert_eq!(b.set_state("a", State::Encoded, "#93 scripts/x.sh"), 2);
        assert_eq!(b.get("L1").unwrap().state, State::Encoded);
        assert_eq!(b.get("L1").unwrap().link, "#93 scripts/x.sh");
        assert_eq!(b.get("L2").unwrap().state, State::Dropped);
        assert_eq!(b.get("L2").unwrap().link, "");
        assert_eq!(b.set_state("b", State::Dropped, ""), 1);
        assert_eq!(b.get("L4").unwrap().link, "");
        assert_eq!(b.set_state("a", State::Dropped, ""), 0);
        assert!(b.move_to("L4", "z"));
        assert!(!b.move_to("L99", "z"));
        assert_eq!(b.get("L4").unwrap().group, "z");
        assert_eq!(b.groups()[0].link, "#93 scripts/x.sh");
    }

    #[test]
    fn next_id_counts_up() {
        let mut b = Book::default();
        assert_eq!(b.next_id(), "L1");
        b.add(lesson("L1", "", State::Open, false));
        b.add(lesson("L7", "", State::Open, false));
        b.add(lesson("x", "", State::Open, false));
        assert_eq!(b.next_id(), "L8");
    }

    #[test]
    fn utc_matches_known_dates() {
        assert_eq!(utc(0), "1970-01-01T00:00:00Z");
        assert_eq!(utc(951_782_400_000), "2000-02-29T00:00:00Z");
        assert_eq!(utc(1_785_581_050_000), "2026-08-01T10:44:10Z");
        assert_eq!(utc(1_780_000_000_999), "2026-05-28T20:26:40Z");
        assert_eq!(utc(4_102_444_799_000), "2099-12-31T23:59:59Z");
    }

    #[test]
    fn files_are_found_and_missing_is_empty() {
        let t = Tmp::new();
        let repo = t.0.join("repo");
        fs::create_dir_all(repo.join("a/b")).unwrap();
        fs::write(repo.join(".git"), "gitdir: x").unwrap();
        assert_eq!(repo_root(&repo.join("a/b")), Some(repo.clone()));
        let state = t.0.join("state");
        assert_eq!(path_for(&repo.join("a"), &state), repo.join(".haetty").join("lessons.tsv"));
        let p = repo.join(".haetty").join("lessons.tsv");
        assert_eq!(read(&p).unwrap(), Book::default());
        update(&p, |b| b.add(lesson("L1", "", State::Open, false))).unwrap();
        assert_eq!(read(&p).unwrap().lessons().count(), 1);
        assert!(!sibling(&p, ".lock").exists());
        assert!(!sibling(&p, ".tmp").exists());
    }

    #[test]
    fn a_stale_lock_is_ignored_and_a_failed_update_unlocks() {
        let t = Tmp::new();
        let p = t.0.join("lessons.tsv");
        let lock = sibling(&p, ".lock");
        fs::write(&lock, "").unwrap();
        let old = SystemTime::now() - Duration::from_secs(60);
        fs::File::options().write(true).open(&lock).unwrap().set_modified(old).unwrap();
        assert_eq!(update(&p, |_| 5).unwrap(), 5);
        assert!(!lock.exists());
        fs::create_dir_all(sibling(&p, ".tmp")).unwrap();
        assert!(update(&p, |_| ()).is_err());
        assert!(!lock.exists());
    }

    #[cfg(windows)]
    fn on_its_way_out(lock: &Path) -> fs::File {
        use std::os::windows::fs::OpenOptionsExt;
        let (every_sharing, delete_access, delete_on_close) = (7, 0x0001_0000, 0x0400_0000);
        let still_open = fs::OpenOptions::new().read(true).share_mode(every_sharing).open(lock).unwrap();
        let remover = fs::OpenOptions::new()
            .access_mode(delete_access)
            .share_mode(every_sharing)
            .custom_flags(delete_on_close)
            .open(lock)
            .unwrap();
        drop(remover);
        still_open
    }

    #[cfg(windows)]
    #[test]
    fn a_lock_file_on_its_way_out_is_waited_for() {
        let t = Tmp::new();
        let p = t.0.join("lessons.tsv");
        let lock = sibling(&p, ".lock");
        fs::write(&lock, "").unwrap();
        let still_open = on_its_way_out(&lock);
        let refused = fs::OpenOptions::new().write(true).create_new(true).open(&lock).unwrap_err();
        assert_eq!(refused.kind(), ErrorKind::PermissionDenied, "a name whose file is being removed: {refused}");
        let waiting = std::thread::spawn({
            let p = p.clone();
            move || update(&p, |_| 7)
        });
        std::thread::sleep(Duration::from_millis(200));
        assert!(!waiting.is_finished(), "the update waits while the old lock file is on its way out");
        drop(still_open);
        assert_eq!(waiting.join().unwrap().unwrap(), 7);
        assert!(!lock.exists());
    }

    #[cfg(windows)]
    #[test]
    fn a_refused_lock_name_never_counts_as_a_stale_lock() {
        use std::os::windows::fs::OpenOptionsExt;
        let (write_attributes, opens_a_folder) = (0x0100, 0x0200_0000);
        let old = SystemTime::now() - Duration::from_secs(60);
        let t = Tmp::new();
        let going = t.0.join("going").join("lessons.tsv");
        let folder = t.0.join("folder").join("lessons.tsv");
        let (going_lock, folder_lock) = (sibling(&going, ".lock"), sibling(&folder, ".lock"));
        fs::create_dir_all(going.parent().unwrap()).unwrap();
        fs::write(&going_lock, "").unwrap();
        fs::File::options().write(true).open(&going_lock).unwrap().set_modified(old).unwrap();
        let still_open = on_its_way_out(&going_lock);
        fs::create_dir_all(&folder_lock).unwrap();
        fs::OpenOptions::new()
            .access_mode(write_attributes)
            .custom_flags(opens_a_folder)
            .open(&folder_lock)
            .unwrap()
            .set_modified(old)
            .unwrap();
        for lock in [&going_lock, &folder_lock] {
            let refused = fs::OpenOptions::new().write(true).create_new(true).open(lock).unwrap_err();
            assert_eq!(refused.kind(), ErrorKind::PermissionDenied, "{}: {refused}", lock.display());
            let age = SystemTime::now().duration_since(fs::metadata(lock).unwrap().modified().unwrap()).unwrap();
            assert!(age > LOCK_STALE, "{} is listed as {age:?} old", lock.display());
        }
        let (start, limit) = (std::time::Instant::now(), LOCK_WAIT + Duration::from_secs(2));
        let updates = [going, folder].map(|p| std::thread::spawn(move || update(&p, |_| ())));
        while updates.iter().any(|u| !u.is_finished()) && start.elapsed() < limit {
            std::thread::sleep(LOCK_RETRY);
        }
        let ended = updates.each_ref().map(|u| u.is_finished());
        drop(still_open);
        fs::remove_dir(&folder_lock).unwrap();
        let results = updates.map(|u| u.join().unwrap());
        assert_eq!(ended, [true, true], "an update ends after the wait while its lock name stays refused, however old");
        for r in results {
            assert_eq!(r.unwrap_err().kind(), ErrorKind::PermissionDenied);
        }
    }

    #[test]
    fn two_threads_update_without_losing_lessons() {
        let t = Tmp::new();
        let p = t.0.join(".haetty").join("lessons.tsv");
        let work = |p: PathBuf| {
            move || {
                for _ in 0..40 {
                    update(&p, |b| {
                        let id = b.next_id();
                        b.add(lesson(&id, "g", State::Open, false));
                    })
                    .unwrap();
                }
            }
        };
        let a = std::thread::spawn(work(p.clone()));
        let b = std::thread::spawn(work(p.clone()));
        a.join().unwrap();
        b.join().unwrap();
        let book = read(&p).unwrap();
        let mut ids: Vec<String> = book.lessons().map(|l| l.id.clone()).collect();
        assert_eq!(ids.len(), 80);
        ids.sort();
        ids.dedup();
        assert_eq!(ids.len(), 80);
    }

    /// The "N of M." of the file's own "Rules without an enforcement" section.
    fn footer(text: &str) -> (usize, usize) {
        let line = text.lines().find(|l| l.starts_with(NONE_COUNT)).expect("the count line");
        let tail = &line[line.rfind(": ").unwrap() + 2..];
        let (n, m) = tail.trim_end_matches('.').split_once(" of ").unwrap();
        (n.parse().unwrap(), m.parse().unwrap())
    }

    #[test]
    fn rules_summary_counts_the_real_file() {
        let r = rules_summary(RULES);
        assert_eq!((r.none, r.total), footer(RULES), "docs/RULES.md's footer must match its rows");
        assert!(r.total >= 137 && r.partial >= 18, "{r:?}");
        let (rule, enf, wh) = rule_row(RULES, 93).unwrap();
        assert!(rule.contains("\\| grep -q"));
        assert!(enf.starts_with("Code: `scripts/gate.sh`"));
        assert_eq!(wh, "`docs/pitfalls.md`; `scripts/gate.sh`");
        assert_eq!(rule_row(RULES, 4).unwrap().1, "`none`");
        assert_eq!(rule_row(RULES, 9999), None);
    }

    #[test]
    fn set_enforcement_changes_only_what_is_derived() {
        let r = rules_summary(RULES);
        let changed = set_enforcement(RULES, 4, "Test: `tests/win.sh` | checked").unwrap();
        assert_eq!(rules_summary(&changed), Rules { none: r.none - 1, ..r });
        assert_eq!(footer(&changed), (r.none - 1, r.total));
        assert_eq!(rule_row(&changed, 4).unwrap().1, "Test: `tests/win.sh` \\| checked");
        let before: Vec<&str> = RULES.split_inclusive('\n').collect();
        let after: Vec<&str> = changed.split_inclusive('\n').collect();
        assert_eq!(before.len(), after.len());
        let diff: Vec<usize> = (0..before.len()).filter(|&i| before[i] != after[i]).collect();
        assert_eq!(diff.len(), 3, "{diff:?}");
        assert!(before[diff[0]].starts_with("| 4 |"));
        assert!(after[diff[1]].contains(&format!(": {} of {}.", r.none - 1, r.total)));
        assert!(!after[diff[2]].contains("#4,"));
        let back = set_enforcement(&changed, 4, "`none`").unwrap();
        assert_eq!(back, RULES);
        assert!(set_enforcement(RULES, 4, "a\nb").is_err());
        assert!(set_enforcement(RULES, 5000, "x").is_err());
    }

    #[test]
    fn set_enforcement_keeps_crlf() {
        let head = "| # | Rule | Enforcement | Where |\r\n|---|---|---|---|\r\n";
        let tail = "\r\n## Rules without an enforcement\r\n\r\nRows whose enforcement is `none` (x): ";
        let text = format!("{head}| 1 | r | `none` | w |\r\n| 2 | s | `none` | w |\r\n{tail}2 of 2.\r\n\r\n#1, #2\r\n");
        let want = format!("{head}| 1 | r | lint | w |\r\n| 2 | s | `none` | w |\r\n{tail}1 of 2.\r\n\r\n#2\r\n");
        assert_eq!(set_enforcement(&text, 1, "lint").unwrap(), want);
    }

    #[test]
    fn check_names_are_found() {
        assert_eq!(check_name("CHECK: scripts/check-x.sh; and more"), Some("scripts/check-x.sh".into()));
        assert_eq!(check_name("`CHECK: tests::a_b`, tools/x.sh"), Some("tests::a_b".into()));
        assert_eq!(check_name("**CHECK:** `clippy::foo`\nfiles"), Some("clippy::foo".into()));
        assert_eq!(check_name("changed x\ncheck: a,b.sh, c"), Some("a,b.sh".into()));
        assert_eq!(check_name("recheck: nope"), None);
        assert_eq!(check_name("CHECK:   "), None);
        assert_eq!(check_name("nothing here"), None);
    }

    #[test]
    fn the_prompt_holds_the_lessons_and_the_instruction() {
        let mut a = lesson("L1", "g", State::Open, true);
        a.evidence = "abc123".into();
        let mut b = lesson("L2", "g", State::Open, false);
        b.location = String::new();
        b.note = "second note".into();
        b.link = "SECRETLINK".into();
        let p = encode_prompt("g", &[&a, &b], &[(93, "no pipefail grep".into())], "/st/sum.md");
        assert!(p.starts_with("[haetty: lesson group \"g\"; the summary file: /st/sum.md]\n"));
        assert!(p.contains("L1 (2026-12-01T10:44:10Z; src/a.rs:12-18; note; abc123): use the helper [incident]"));
        assert!(p.contains("L2 (2026-12-01T10:44:10Z; no location; note; no evidence): second note\n"));
        assert!(p.contains("Related rows of docs/RULES.md:\n#93 no pipefail grep\n"));
        assert!(p.contains(
            "Follow the encode-in-structure skill. Choose the smallest means of enforcement (structure or types > lint > test > CI). First show the new check failing by reproducing the past mistake, then show it passing on the current code. Change that line of docs/RULES.md. Do not build a tool that grows bigger than the work; report it as a proposal. Do not touch protected areas (CLAUDE.md, \"Protected areas\")."
        ));
        assert!(p.contains("as `CHECK: <name>`"));
        assert!(p.ends_with(orch::REPORT));
        assert!(!p.contains("SECRETLINK"));
        assert!(encode_prompt("g", &[], &[], "/s").contains("none linked"));
    }
}
