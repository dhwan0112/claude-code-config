//! Claude Code's conversations as a list (stage P4): one entry per transcript `<projects>/<key>/<id>.jsonl`, with
//! what a row of the session browser shows. Transcripts are only read, and only what grew since the last read
//! (keyed by size and modification time; a file that shrank is read again from the start). Of the content only the
//! names and the start of the first prompt are kept. The transcript format is Claude Code's internal one: every field
//! is optional, unknown records are skipped, a line that does not parse is counted.

use crate::json::Json;
use std::collections::HashMap;
use std::io::{BufRead, BufReader, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

const PROMPT_CHARS: usize = 80;
const BIG_LINE: usize = 1 << 20;
const HEADER: &str = "# haetty conversations 1";

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Conversation {
    pub id: String,
    pub path: PathBuf,
    pub size: u64,
    pub mtime_ms: u64,
    pub offset: u64,
    pub cwd: String,
    pub branch: String,
    pub first_ms: u64,
    pub last_ms: u64,
    pub model: String,
    pub tokens: u64,
    pub custom_title: String,
    pub ai_title: String,
    pub prompt: String,
    pub last_message: String,
    pub bad_lines: u32,
    pub agents: u32,
    /// For a transcript that names no working directory: the one of the newest conversation in its folder that does
    /// (filled by the index, never saved).
    pub folder_project: String,
}

impl Conversation {
    /// The name Claude Code's own picker shows first: the name given with `/rename` or `-n`, the generated title,
    /// else the start of the first prompt.
    pub fn name(&self) -> &str {
        [&self.custom_title, &self.ai_title, &self.prompt].into_iter().find(|s| !s.is_empty()).map_or("", |s| s)
    }

    /// The project folder: the working directory the conversation started in, else that of its transcript folder's
    /// other conversations, else the folder's key.
    pub fn project(&self) -> String {
        if !self.cwd.is_empty() {
            return self.cwd.clone();
        }
        if !self.folder_project.is_empty() {
            return self.folder_project.clone();
        }
        self.path.parent().and_then(|p| p.file_name()).map_or(String::new(), |n| n.to_string_lossy().into_owned())
    }

    /// The project as two conversations' projects are compared (`folder_key`).
    pub fn group_key(&self) -> String {
        folder_key(&self.project())
    }

    fn read_line(&mut self, line: &str) {
        if line.trim().is_empty() {
            return;
        }
        if line.len() > BIG_LINE {
            if let Some(ms) = field_after(line, "\"timestamp\":\"").and_then(rfc3339_ms) {
                self.seen(ms);
            }
            return;
        }
        let Ok(j) = Json::parse(line) else {
            self.bad_lines = self.bad_lines.saturating_add(1);
            return;
        };
        let text = |k: &str| j.get(k).and_then(Json::str).unwrap_or("");
        if let Some(ms) = j.get("timestamp").and_then(Json::str).and_then(rfc3339_ms) {
            self.seen(ms);
        }
        match text("type") {
            "custom-title" if !text("customTitle").is_empty() => self.custom_title = one_line(text("customTitle"), 200),
            "ai-title" if !text("aiTitle").is_empty() => self.ai_title = one_line(text("aiTitle"), 200),
            t @ ("user" | "assistant") => {
                if self.cwd.is_empty() {
                    self.cwd = text("cwd").to_string();
                }
                if !text("gitBranch").is_empty() {
                    self.branch = text("gitBranch").to_string();
                }
                if t == "user" {
                    if self.prompt.is_empty() {
                        if let Some(p) = first_prompt(&j) {
                            self.prompt = p;
                        }
                    }
                } else {
                    self.assistant(&j);
                }
            }
            _ => {}
        }
    }

    fn assistant(&mut self, j: &Json) {
        let Some(m) = j.get("message") else { return };
        if let Some(model) = m.get("model").and_then(Json::str).filter(|s| !s.is_empty() && !s.starts_with('<')) {
            self.model = model.to_string();
        }
        let id = m.get("id").and_then(Json::str).unwrap_or("");
        if !id.is_empty() && id == self.last_message {
            return;
        }
        self.last_message = id.to_string();
        if let Some(u) = m.get("usage") {
            let n = |k: &str| u.get(k).and_then(Json::num).unwrap_or(0.0).max(0.0) as u64;
            let sum = n("input_tokens")
                + n("output_tokens")
                + n("cache_creation_input_tokens")
                + n("cache_read_input_tokens");
            self.tokens = self.tokens.saturating_add(sum);
        }
    }

    fn seen(&mut self, ms: u64) {
        if self.first_ms == 0 || ms < self.first_ms {
            self.first_ms = ms;
        }
        self.last_ms = self.last_ms.max(ms);
    }

    /// Reads what was appended since `offset`, up to the last complete line.
    fn read_more(&mut self) -> std::io::Result<()> {
        let mut f = std::fs::File::open(&self.path)?;
        f.seek(SeekFrom::Start(self.offset))?;
        let mut r = BufReader::with_capacity(1 << 16, f.take(self.size.saturating_sub(self.offset)));
        let mut buf = Vec::new();
        loop {
            buf.clear();
            let n = r.read_until(b'\n', &mut buf)?;
            if n == 0 || buf.last() != Some(&b'\n') {
                return Ok(());
            }
            self.offset += n as u64;
            self.read_line(&String::from_utf8_lossy(&buf));
        }
    }
}

/// A folder path as two spellings of one folder are compared. A path that is a Windows path by its text, a drive
/// path (`X:` then `\` or `/`) or a network path (`\\` first): ASCII lower case, `\` for every `/`, no separator at its
/// end, so every byte keeps its place in `path` (`haetty_proto::paths::windows_folder_key`). Any other path: as it is.
pub fn folder_key(path: &str) -> String {
    let b = path.as_bytes();
    let drive = b.len() >= 3 && b[0].is_ascii_alphabetic() && b[1] == b':' && matches!(b[2], b'\\' | b'/');
    if drive || path.starts_with(r"\\") {
        return haetty_proto::paths::windows_folder_key(path);
    }
    path.to_string()
}

/// The first thing the person typed: a `user` record of the main conversation that is not a tool result, not meta,
/// not a compaction summary and not wrapped in a tag (slash commands, shell commands, messages from other programs);
/// its first line, cut short.
fn first_prompt(j: &Json) -> Option<String> {
    if j.get("isSidechain").and_then(Json::bool) == Some(true)
        || j.get("isMeta").and_then(Json::bool) == Some(true)
        || j.get("isCompactSummary").and_then(Json::bool) == Some(true)
        || j.get("toolUseResult").is_some()
    {
        return None;
    }
    let content = j.at(&["message", "content"])?;
    let text = match content.str() {
        Some(s) => s,
        None => {
            let first = content.arr()?.first()?;
            if first.get("type").and_then(Json::str) != Some("text") {
                return None;
            }
            first.get("text").and_then(Json::str)?
        }
    };
    let t = text.trim_start();
    if t.is_empty() || t.starts_with('<') {
        return None;
    }
    Some(one_line(t, PROMPT_CHARS))
}

fn one_line(s: &str, max: usize) -> String {
    let line = s.lines().find(|l| !l.trim().is_empty()).unwrap_or("").trim();
    let mut out: String = line.chars().filter(|c| !c.is_control()).take(max).collect();
    if line.chars().count() > max {
        out.push('…');
    }
    out
}

fn field_after<'a>(line: &'a str, key: &str) -> Option<&'a str> {
    let at = line.find(key)? + key.len();
    let rest = &line[at..];
    Some(&rest[..rest.find('"')?])
}

/// `2026-12-02T10:11:12.345Z` (UTC, as Claude Code writes it) in Unix milliseconds.
pub fn rfc3339_ms(s: &str) -> Option<u64> {
    let b = s.as_bytes();
    if b.len() < 20 || b[4] != b'-' || b[7] != b'-' || b[10] != b'T' || b[13] != b':' || b[16] != b':' {
        return None;
    }
    let num = |r: std::ops::Range<usize>| s.get(r)?.parse::<i64>().ok();
    let (y, mo, d) = (num(0..4)?, num(5..7)?, num(8..10)?);
    let (h, mi, sec) = (num(11..13)?, num(14..16)?, num(17..19)?);
    let mut ms = 0;
    let mut rest = &s[19..];
    if let Some(frac) = rest.strip_prefix('.') {
        let digits: String = frac.chars().take_while(char::is_ascii_digit).collect();
        rest = &frac[digits.len()..];
        ms = format!("{digits:0<3}")[..3].parse::<i64>().ok()?;
    }
    if rest != "Z" && rest != "+00:00" {
        return None;
    }
    let (yy, mm) = if mo <= 2 { (y - 1, mo + 9) } else { (y, mo - 3) };
    let era = yy.div_euclid(400);
    let yoe = yy - era * 400;
    let doy = (153 * mm + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let days = era * 146_097 + doe - 719_468;
    let t = ((days * 24 + h) * 60 + mi) * 60 + sec;
    u64::try_from(t * 1000 + ms).ok()
}

/// A conversation's last file change, read from its transcript when asked (the `d` key): the file, its text before
/// and after, and when.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Change {
    pub path: String,
    pub before: String,
    pub after: String,
    pub at_ms: u64,
}

const CHANGE_TAIL: u64 = 32 << 20;

/// The last Edit or Write result in the last 32 MiB of a transcript (`toolUseResult` with `filePath` and
/// `originalFile`: Claude Code's own record of the file before, and the edit or the new content).
pub fn last_change(transcript: &Path) -> Option<Change> {
    let mut f = std::fs::File::open(transcript).ok()?;
    let size = f.metadata().ok()?.len();
    let start = size.saturating_sub(CHANGE_TAIL);
    f.seek(SeekFrom::Start(start)).ok()?;
    let mut r = BufReader::new(f);
    let mut buf = Vec::new();
    if start > 0 {
        r.read_until(b'\n', &mut buf).ok()?;
    }
    let mut last: Option<String> = None;
    loop {
        buf.clear();
        if r.read_until(b'\n', &mut buf).ok()? == 0 {
            break;
        }
        let line = String::from_utf8_lossy(&buf);
        if line.contains("\"toolUseResult\"") && line.contains("\"filePath\"") && line.contains("\"originalFile\"") {
            last = Some(line.into_owned());
        }
    }
    let j = Json::parse(last?.trim()).ok()?;
    let t = j.get("toolUseResult")?;
    let path = t.get("filePath").and_then(Json::str)?.to_string();
    let before = t.get("originalFile").and_then(Json::str).unwrap_or("").to_string();
    let after = match t.get("content").and_then(Json::str) {
        Some(c) => c.to_string(),
        None => {
            let old = t.get("oldString").and_then(Json::str)?;
            let new = t.get("newString").and_then(Json::str)?;
            if old.is_empty() || !before.contains(old) {
                return None;
            }
            if t.get("replaceAll").and_then(Json::bool) == Some(true) {
                before.replace(old, new)
            } else {
                before.replacen(old, new, 1)
            }
        }
    };
    let at_ms = j.get("timestamp").and_then(Json::str).and_then(rfc3339_ms).unwrap_or(0);
    Some(Change { path, before, after, at_ms })
}

/// What a refresh did, for the measurements.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Refresh {
    pub files: usize,
    pub read: usize,
    pub reread: usize,
    pub bytes: u64,
}

#[derive(Clone, Debug, Default)]
pub struct Index {
    pub items: Vec<Conversation>,
}

fn mtime_ms(m: &std::fs::Metadata) -> u64 {
    m.modified().ok().and_then(|t| t.duration_since(UNIX_EPOCH).ok()).map_or(0, |d| d.as_millis() as u64)
}

fn subagents(transcript: &Path) -> u32 {
    let dir = transcript.with_extension("").join("subagents");
    std::fs::read_dir(dir).map_or(0, |d| {
        d.flatten()
            .filter(|e| {
                let n = e.file_name();
                let n = n.to_string_lossy();
                n.starts_with("agent-") && n.ends_with(".jsonl")
            })
            .count() as u32
    })
}

impl Index {
    /// Brings the index up to the transcripts under `projects` (`<claude dir>/projects`): new and grown files read
    /// from where the last read stopped, shrunk or replaced ones from the start, gone ones dropped.
    pub fn refresh(&mut self, projects: &Path) -> Refresh {
        let mut st = Refresh::default();
        let mut old: HashMap<PathBuf, Conversation> = self.items.drain(..).map(|c| (c.path.clone(), c)).collect();
        let Ok(dirs) = std::fs::read_dir(projects) else { return st };
        for d in dirs.flatten() {
            let Ok(files) = std::fs::read_dir(d.path()) else { continue };
            for f in files.flatten() {
                let path = f.path();
                if path.extension().is_none_or(|e| e != "jsonl") {
                    continue;
                }
                let Some(id) = path.file_stem().map(|s| s.to_string_lossy().into_owned()) else { continue };
                if !crate::resume::valid_id(&id) {
                    continue;
                }
                let Ok(meta) = f.metadata() else { continue };
                if !meta.is_file() {
                    continue;
                }
                st.files += 1;
                let (size, mtime) = (meta.len(), mtime_ms(&meta));
                let mut c = old.remove(&path).unwrap_or_default();
                if c.size == size && c.mtime_ms == mtime && c.offset <= size && !c.id.is_empty() {
                    c.agents = subagents(&path);
                    self.items.push(c);
                    continue;
                }
                if size < c.offset || c.id.is_empty() {
                    if !c.id.is_empty() {
                        st.reread += 1;
                    }
                    c = Conversation { id: id.clone(), path: path.clone(), ..Conversation::default() };
                }
                let before = c.offset;
                c.size = size;
                c.mtime_ms = mtime;
                if c.read_more().is_err() {
                    c.bad_lines = c.bad_lines.saturating_add(1);
                }
                if c.last_ms == 0 {
                    c.last_ms = mtime;
                }
                st.read += 1;
                st.bytes += c.offset - before;
                c.agents = subagents(&path);
                self.items.push(c);
            }
        }
        self.items.sort_by(|a, b| b.last_ms.cmp(&a.last_ms).then_with(|| a.id.cmp(&b.id)));
        self.fill_folder_projects();
        st
    }

    fn fill_folder_projects(&mut self) {
        let mut newest: HashMap<PathBuf, (u64, String)> = HashMap::new();
        for c in self.items.iter().filter(|c| !c.cwd.is_empty()) {
            let Some(folder) = c.path.parent() else { continue };
            let e = newest.entry(folder.to_path_buf()).or_insert((c.last_ms, c.cwd.clone()));
            if c.last_ms > e.0 {
                *e = (c.last_ms, c.cwd.clone());
            }
        }
        for c in &mut self.items {
            c.folder_project = match c.path.parent().and_then(|f| newest.get(f)) {
                Some((_, cwd)) if c.cwd.is_empty() => cwd.clone(),
                _ => String::new(),
            };
        }
    }

    pub fn get(&self, id: &str) -> Option<&Conversation> {
        self.items.iter().find(|c| c.id == id)
    }

    /// The index as saved in haetty's state folder (one line per conversation; tabs and newlines escaped).
    pub fn to_text(&self) -> String {
        let mut out = format!("{HEADER}\n");
        for c in &self.items {
            let nums =
                [c.size, c.mtime_ms, c.offset, c.first_ms, c.last_ms, c.tokens, c.bad_lines.into(), c.agents.into()];
            let mut fields: Vec<String> = vec![esc(&c.id), esc(&c.path.to_string_lossy())];
            fields.extend(nums.iter().map(u64::to_string));
            for s in [&c.cwd, &c.branch, &c.model, &c.custom_title, &c.ai_title, &c.prompt, &c.last_message] {
                fields.push(esc(s));
            }
            out.push_str(&fields.join("\t"));
            out.push('\n');
        }
        out
    }

    /// An index read back; a file of another version, or a broken line, counts as not indexed (read again).
    pub fn from_text(text: &str) -> Index {
        let mut lines = text.lines();
        if lines.next() != Some(HEADER) {
            return Index::default();
        }
        let items = lines
            .filter_map(|l| {
                let f: Vec<String> = l.split('\t').map(unesc).collect();
                if f.len() != 17 {
                    return None;
                }
                let n = |i: usize| f[i].parse::<u64>().ok();
                Some(Conversation {
                    id: f[0].clone(),
                    path: PathBuf::from(&f[1]),
                    size: n(2)?,
                    mtime_ms: n(3)?,
                    offset: n(4)?,
                    first_ms: n(5)?,
                    last_ms: n(6)?,
                    tokens: n(7)?,
                    bad_lines: u32::try_from(n(8)?).ok()?,
                    agents: u32::try_from(n(9)?).ok()?,
                    cwd: f[10].clone(),
                    branch: f[11].clone(),
                    model: f[12].clone(),
                    custom_title: f[13].clone(),
                    ai_title: f[14].clone(),
                    prompt: f[15].clone(),
                    last_message: f[16].clone(),
                    folder_project: String::new(),
                })
            })
            .collect();
        let mut idx = Index { items };
        idx.fill_folder_projects();
        idx
    }

    pub fn load(file: &Path) -> Index {
        std::fs::read_to_string(file).map(|t| Index::from_text(&t)).unwrap_or_default()
    }

    /// Saves through a temporary file and a rename, so a reader never sees half of it.
    pub fn save(&self, file: &Path) -> std::io::Result<()> {
        if let Some(d) = file.parent() {
            std::fs::create_dir_all(d)?;
        }
        let tmp = file.with_extension(format!("tmp{}", std::process::id()));
        {
            let mut o = private_file(&tmp)?;
            o.write_all(self.to_text().as_bytes())?;
            o.sync_all()?;
        }
        std::fs::rename(&tmp, file)
    }
}

#[cfg(unix)]
fn private_file(p: &Path) -> std::io::Result<std::fs::File> {
    use std::os::unix::fs::OpenOptionsExt;
    std::fs::OpenOptions::new().write(true).create(true).truncate(true).mode(0o600).open(p)
}

#[cfg(not(unix))]
fn private_file(p: &Path) -> std::io::Result<std::fs::File> {
    std::fs::File::create(p)
}

fn esc(s: &str) -> String {
    s.replace('\\', "\\\\").replace('\t', "\\t").replace('\n', "\\n").replace('\r', "\\r")
}

fn unesc(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut it = s.chars();
    while let Some(c) = it.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        match it.next() {
            Some('t') => out.push('\t'),
            Some('n') => out.push('\n'),
            Some('r') => out.push('\r'),
            Some(o) => out.push(o),
            None => out.push('\\'),
        }
    }
    out
}

/// What the person set for a conversation in haetty (never in Claude Code's files): a name, pinned, hidden.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Mark {
    pub name: String,
    pub pinned: bool,
    pub hidden: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Marks(pub HashMap<String, Mark>);

const MARKS_HEADER: &str = "# haetty conversation marks 1: id, name, pinned, hidden";

impl Marks {
    pub fn from_text(text: &str) -> Marks {
        let mut m = HashMap::new();
        for l in text.lines().filter(|l| !l.starts_with('#')) {
            let f: Vec<String> = l.split('\t').map(unesc).collect();
            if f.len() == 4 && crate::resume::valid_id(&f[0]) {
                m.insert(f[0].clone(), Mark { name: f[1].clone(), pinned: f[2] == "1", hidden: f[3] == "1" });
            }
        }
        Marks(m)
    }

    pub fn to_text(&self) -> String {
        let mut ids: Vec<&String> = self.0.keys().collect();
        ids.sort();
        let mut out = format!("{MARKS_HEADER}\n");
        for id in ids {
            let m = &self.0[id];
            if *m == Mark::default() {
                continue;
            }
            let b = |v: bool| if v { "1" } else { "0" };
            out.push_str(&format!("{}\t{}\t{}\t{}\n", esc(id), esc(&m.name), b(m.pinned), b(m.hidden)));
        }
        out
    }

    pub fn get(&self, id: &str) -> Mark {
        self.0.get(id).cloned().unwrap_or_default()
    }

    pub fn load(file: &Path) -> Marks {
        std::fs::read_to_string(file).map(|t| Marks::from_text(&t)).unwrap_or_default()
    }

    /// Reads the file, changes one conversation's mark, writes it back (temporary file and rename).
    pub fn update(file: &Path, id: &str, f: impl FnOnce(&mut Mark)) -> std::io::Result<Marks> {
        let mut m = Marks::load(file);
        f(m.0.entry(id.to_string()).or_default());
        if let Some(d) = file.parent() {
            std::fs::create_dir_all(d)?;
        }
        let tmp = file.with_extension(format!("tmp{}", std::process::id()));
        {
            let mut o = private_file(&tmp)?;
            o.write_all(m.to_text().as_bytes())?;
        }
        std::fs::rename(&tmp, file)?;
        Ok(m)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::time::SystemTime;

    struct Tmp(PathBuf);

    impl Tmp {
        fn new() -> Tmp {
            static N: AtomicUsize = AtomicUsize::new(0);
            let nanos = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).map_or(0, |d| d.as_nanos());
            let p = std::env::temp_dir().join(format!(
                "haetty-convo-{}-{}-{nanos}",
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

    const A: &str = "0b8e7a52-1111-4222-8333-444455556666";
    const B: &str = "1c9f8b63-1111-4222-8333-444455556666";
    const C: &str = "2daf9c74-1111-4222-8333-444455556666";

    fn user(ts: &str, text: &str) -> String {
        format!(
            r#"{{"type":"user","timestamp":"{ts}","cwd":"/w/proj","gitBranch":"main","isSidechain":false,"message":{{"role":"user","content":{}}}}}"#,
            {
                let mut o = String::new();
                Json::Str(text.into()).write(&mut o);
                o
            }
        )
    }

    fn assistant(ts: &str, id: &str, model: &str, out: u64) -> String {
        format!(
            r#"{{"type":"assistant","timestamp":"{ts}","cwd":"/w/other","gitBranch":"feat","message":{{"id":"{id}","model":"{model}","usage":{{"input_tokens":10,"output_tokens":{out},"cache_creation_input_tokens":100,"cache_read_input_tokens":1000}}}}}}"#
        )
    }

    fn write(dir: &Path, id: &str, lines: &[String]) -> PathBuf {
        let p = dir.join(format!("{id}.jsonl"));
        fs::write(&p, lines.iter().map(|l| format!("{l}\n")).collect::<String>()).unwrap();
        p
    }

    #[test]
    fn a_row_from_a_transcript_without_its_bodies() {
        let t = Tmp::new();
        let proj = t.0.join("projects/-w-proj");
        fs::create_dir_all(proj.join(A).join("subagents")).unwrap();
        fs::write(proj.join(A).join("subagents/agent-x1.jsonl"), "{}\n").unwrap();
        let tool_result = r#"{"type":"user","timestamp":"2026-12-01T10:00:01Z","toolUseResult":{},"message":{"content":[{"type":"tool_result","content":"secret file"}]}}"#;
        write(
            &proj,
            A,
            &[
                r#"{"type":"mode","mode":"normal"}"#.into(),
                r#"{"type":"user","timestamp":"2026-12-01T10:00:00.250Z","isMeta":true,"message":{"content":"meta text"}}"#.into(),
                user("2026-12-01T10:00:00.500Z", "<command-name>/model</command-name>"),
                tool_result.into(),
                user("2026-12-01T10:00:02Z", "  fix the parser\nsecond line is not kept"),
                assistant("2026-12-01T10:00:03Z", "msg_1", "claude-sonnet-5-5", 5),
                assistant("2026-12-01T10:00:03Z", "msg_1", "claude-sonnet-5-5", 5),
                "{not json".into(),
                r#"{"type":"ai-title","aiTitle":"Parser fix"}"#.into(),
                user("2026-12-01T10:05:00Z", "later prompt"),
                assistant("2026-12-01T10:06:00Z", "msg_2", "claude-opus-5-5", 7),
            ],
        );
        let mut idx = Index::default();
        let st = idx.refresh(&t.0.join("projects"));
        assert_eq!((st.files, st.read, st.reread), (1, 1, 0));
        let c = idx.get(A).unwrap();
        assert_eq!(c.prompt, "fix the parser");
        assert_eq!(c.name(), "Parser fix");
        assert_eq!((c.cwd.as_str(), c.branch.as_str(), c.model.as_str()), ("/w/proj", "feat", "claude-opus-5-5"));
        assert_eq!(
            c.tokens,
            (10 + 5 + 100 + 1000) + (10 + 7 + 100 + 1000),
            "a response repeated per block counts once"
        );
        assert_eq!(c.first_ms, rfc3339_ms("2026-12-01T10:00:00.250Z").unwrap());
        assert_eq!(c.last_ms, rfc3339_ms("2026-12-01T10:06:00Z").unwrap());
        assert_eq!((c.bad_lines, c.agents), (1, 1));
        let saved = idx.to_text();
        assert!(!saved.contains("secret file") && !saved.contains("second line") && !saved.contains("meta text"));
        assert_eq!(Index::from_text(&saved).items, idx.items);
    }

    #[test]
    fn grows_by_appends_a_partial_line_waits_and_a_shrunk_file_is_read_again() {
        let t = Tmp::new();
        let proj = t.0.join("projects/-w-proj");
        fs::create_dir_all(&proj).unwrap();
        let p = write(&proj, B, &[user("2026-12-01T10:00:00Z", "first")]);
        let mut idx = Index::default();
        idx.refresh(&t.0.join("projects"));
        assert_eq!(idx.get(B).unwrap().name(), "first");
        let mut f = fs::OpenOptions::new().append(true).open(&p).unwrap();
        f.write_all(br#"{"type":"custom-title","customTitle":"Named"}"#).unwrap();
        f.write_all(b"\n").unwrap();
        f.write_all(br#"{"type":"custom-title","custom"#).unwrap();
        drop(f);
        let st = idx.refresh(&t.0.join("projects"));
        let c = idx.get(B).unwrap().clone();
        assert_eq!((st.read, c.name()), (1, "Named"));
        assert!(c.offset < c.size, "the unfinished line is left for the next read");
        let mut f = fs::OpenOptions::new().append(true).open(&p).unwrap();
        writeln!(f, r#"Title":"Renamed"}}"#).unwrap();
        drop(f);
        idx.refresh(&t.0.join("projects"));
        assert_eq!(idx.get(B).unwrap().name(), "Renamed");
        assert_eq!(idx.get(B).unwrap().bad_lines, 0);
        write(&proj, B, &[user("2026-12-02T10:00:00Z", "new")]);
        let st = idx.refresh(&t.0.join("projects"));
        assert_eq!((st.reread, idx.get(B).unwrap().name()), (1, "new"));
        fs::remove_file(&p).unwrap();
        idx.refresh(&t.0.join("projects"));
        assert!(idx.items.is_empty());
    }

    #[test]
    fn a_large_transcript_and_a_huge_line() {
        let t = Tmp::new();
        let proj = t.0.join("projects/-w-proj");
        fs::create_dir_all(&proj).unwrap();
        let mut lines = vec![user("2026-12-01T10:00:00Z", "big one")];
        let pad = "x".repeat(4000);
        for i in 0..5000 {
            lines.push(assistant("2026-12-01T11:00:00Z", &format!("m{i}"), "claude-haiku-5-5", 1));
            lines.push(format!(r#"{{"type":"attachment","timestamp":"2026-12-01T11:00:00Z","pad":"{pad}"}}"#));
        }
        let huge = "y".repeat(BIG_LINE + 10);
        lines.push(format!(r#"{{"type":"user","message":{{"content":"{huge}"}},"timestamp":"2026-12-01T12:00:00Z"}}"#));
        write(&proj, A, &lines);
        let mut idx = Index::default();
        let st = idx.refresh(&t.0.join("projects"));
        let c = idx.get(A).unwrap();
        assert!(st.bytes > 20_000_000);
        assert_eq!(c.tokens, 5000 * (10 + 1 + 100 + 1000));
        assert_eq!(c.last_ms, rfc3339_ms("2026-12-01T12:00:00Z").unwrap());
        assert_eq!(c.prompt, "big one");
    }

    #[test]
    fn the_last_change_from_edit_and_write_results() {
        let t = Tmp::new();
        let p = write(
            &t.0,
            A,
            &[
                r#"{"type":"user","timestamp":"2026-12-01T10:00:00Z","toolUseResult":{"filePath":"/w/a.rs","originalFile":"fn a() {}\nfn b() {}\n","oldString":"fn b","newString":"fn c","replaceAll":false,"structuredPatch":[]}}"#.into(),
                r#"{"type":"user","timestamp":"2026-12-01T10:01:00Z","toolUseResult":{"type":"create","filePath":"/w/new.txt","content":"hello\n","originalFile":null,"structuredPatch":[]}}"#.into(),
            ],
        );
        let c = last_change(&p).unwrap();
        assert_eq!((c.path.as_str(), c.before.as_str(), c.after.as_str()), ("/w/new.txt", "", "hello\n"));
        let p = write(&t.0, B, &[r#"{"type":"user","timestamp":"2026-12-01T10:00:00Z","toolUseResult":{"filePath":"/w/a.rs","originalFile":"x b b","oldString":"b","newString":"c","replaceAll":true}}"#.into()]);
        assert_eq!(last_change(&p).unwrap().after, "x c c");
        let p = write(&t.0, "c0000000-0000-0000-0000-000000000000", &[user("2026-12-01T10:00:00Z", "no edits")]);
        assert_eq!(last_change(&p), None);
    }

    #[test]
    fn a_transcript_without_a_folder_is_in_the_project_of_its_neighbours() {
        let t = Tmp::new();
        let projects = t.0.join("projects");
        let proj = projects.join("-w-proj");
        let lone = projects.join("-w-lone");
        fs::create_dir_all(&proj).unwrap();
        fs::create_dir_all(&lone).unwrap();
        let with = |cwd: &str, ts: &str| {
            format!(r#"{{"type":"user","timestamp":"{ts}","cwd":"{cwd}","message":{{"content":"hi"}}}}"#)
        };
        let without = r#"{"type":"summary","summary":"cut short","leafUuid":"x"}"#.to_string();
        write(&proj, A, &[with("/w/proj", "2026-12-01T10:00:00Z")]);
        write(&proj, B, std::slice::from_ref(&without));
        write(&lone, C, &[without]);
        let mut idx = Index::default();
        idx.refresh(&projects);
        let project = |idx: &Index, id: &str| idx.get(id).unwrap().project();
        assert_eq!(project(&idx, A), "/w/proj");
        assert_eq!(project(&idx, B), "/w/proj", "the folder's other conversation names its project");
        assert_eq!(idx.get(B).unwrap().cwd, "", "the transcript's own fields stay as written");
        assert_eq!(project(&idx, C), "-w-lone", "alone in its folder: the folder's name, as before");
        let back = Index::from_text(&idx.to_text());
        assert_eq!(project(&back, B), "/w/proj", "also from the saved index");
        assert_eq!(back.items, idx.items);
    }

    #[test]
    fn windows_paths_are_kept_whole_and_compared_as_one_folder() {
        let c = Conversation {
            id: A.into(),
            path: PathBuf::from(format!(r"C:\Users\me\.claude\projects\C--temp-new-run\{A}.jsonl")),
            cwd: r"C:\temp\new\run".into(),
            ai_title: r"paths: C:\temp, \\server\share and a\tb".into(),
            ..Conversation::default()
        };
        assert_eq!(c.project(), r"C:\temp\new\run");
        let idx = Index { items: vec![c] };
        assert_eq!(Index::from_text(&idx.to_text()).items, idx.items);
        assert_eq!(idx.to_text().lines().count(), 2);

        let t = Tmp::new();
        let proj = t.0.join("projects").join(crate::resume::project_key(r"C:\w\proj"));
        fs::create_dir_all(&proj).unwrap();
        let line =
            r#"{"type":"user","timestamp":"2026-12-01T10:00:00Z","cwd":"c:/w/proj/","message":{"content":"hi"}}"#;
        write(&proj, B, &[line.into()]);
        let mut idx = Index::default();
        idx.refresh(&t.0.join("projects"));
        let b = idx.get(B).unwrap();
        assert_eq!(
            (b.cwd.as_str(), b.project().as_str()),
            ("c:/w/proj/", "c:/w/proj/"),
            "the path as Claude Code wrote it"
        );
        assert_eq!(b.group_key(), r"c:\w\proj");

        for same in [r"C:\w\proj", r"c:\w\proj", "C:/w/proj", r"C:\w\proj\", "c:/W/Proj/", r"C:\w/proj"] {
            assert_eq!(folder_key(same), r"c:\w\proj", "{same}");
        }
        assert_eq!(folder_key(r"C:\"), "c:");
        assert_ne!(folder_key(r"C:\w\proj2"), folder_key(r"C:\w\proj"));
        assert_ne!(folder_key(r"D:\w\proj"), folder_key(r"C:\w\proj"));
        for same in [r"\\server\share\p", r"\\SERVER\Share\p\", r"\\server\share/p", r"\\server/share/p//"] {
            assert_eq!(folder_key(same), r"\\server\share\p", "{same}");
        }
        assert_eq!(folder_key(r"\\?\C:\w\Proj\"), r"\\?\c:\w\proj", "a long-path prefix stays: another spelling");
        assert_ne!(folder_key(r"\\server\share\p"), folder_key(r"\\server\share2\p"));
        for as_it_is in ["/w/Proj/", "/w/proj", "", "C:", "C:proj", "c", "//server/share/P/", "-w-proj", r"\w\Proj\"] {
            assert_eq!(folder_key(as_it_is), as_it_is);
        }
    }

    #[test]
    fn marks_and_times() {
        let t = Tmp::new();
        let f = t.0.join("marks.tsv");
        Marks::update(&f, A, |m| m.name = "tab\tname".into()).unwrap();
        let m = Marks::update(&f, B, |m| m.hidden = true).unwrap();
        assert_eq!(m.get(A).name, "tab\tname");
        assert!(Marks::load(&f).get(B).hidden && !Marks::load(&f).get(A).pinned);
        Marks::update(&f, B, |m| m.hidden = false).unwrap();
        assert!(!fs::read_to_string(&f).unwrap().contains(B), "an empty mark is not kept");
        assert_eq!(rfc3339_ms("1970-01-01T00:00:01Z"), Some(1000));
        assert_eq!(rfc3339_ms("2026-12-02T00:00:00.5Z"), Some(1_796_169_600_500));
        assert_eq!(rfc3339_ms("2026-12-02 00:00:00Z"), None);
        assert_eq!(rfc3339_ms("2026-12-02T09:00:00+09:00"), None);
    }
}
