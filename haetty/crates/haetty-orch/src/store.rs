use std::fs::{self, File, OpenOptions, TryLockError};
use std::io::{ErrorKind, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};

use haetty_json::{obj, s, Json};

use crate::model::{
    Accept, Base, Brake, Grade, Host, Item, ItemId, Lease, Ms, Need, Op, Spec, StartMode, State, Status,
};

pub const FORMAT: u64 = 2;
pub const FIRST_FORMAT: u64 = 1;
pub const SNAPSHOT: &str = "queue.json";
pub const JOURNAL: &str = "journal";
pub const LOCK: &str = "lock";
pub const HOLDER: &str = "lock.pid";
pub const READ_STOPPED: &str = "the read stopped there";
pub const SNAPSHOT_BAD: &str = "queue.json.bad";
pub const JOURNAL_BAD: &str = "journal.bad";
pub const BAD_KEPT: u32 = 100;

const MAX_SAFE: f64 = 9_007_199_254_740_991.0;
const TAIL_CHUNK: u64 = 4096;

fn num(v: u64) -> Json {
    Json::Num(v as f64)
}

fn opt_json<T>(v: &Option<T>, f: impl Fn(&T) -> Json) -> Json {
    v.as_ref().map_or(Json::Null, f)
}

fn id_json(id: &ItemId) -> Json {
    s(id.to_string())
}

fn ids_json(ids: &[ItemId]) -> Json {
    Json::Arr(ids.iter().map(id_json).collect())
}

fn encode_spec(spec: &Spec) -> Json {
    obj([
        ("title", s(spec.title.as_str())),
        ("brief", s(spec.brief.as_str())),
        ("brief_text", s(spec.brief_text.as_str())),
        ("repo", s(spec.repo.as_str())),
        ("base", s(spec.base.text())),
        ("host", s(spec.host.text())),
        ("after", ids_json(&spec.after)),
        (
            "needs",
            Json::Arr(
                spec.needs
                    .iter()
                    .map(|n| obj([("resource", s(n.resource.as_str())), ("units", num(u64::from(n.units)))]))
                    .collect(),
            ),
        ),
        ("priority", Json::Num(f64::from(spec.priority))),
        ("accept", s(spec.accept.word())),
        ("start", s(spec.start.word())),
    ])
}

fn encode_item(i: &Item) -> Json {
    obj([
        ("id", id_json(&i.id)),
        ("spec", encode_spec(&i.spec)),
        ("by", s(i.by.as_str())),
        ("by_grade", s(i.by_grade.word())),
        ("status", s(i.status.word())),
        ("added_ms", num(i.added_ms)),
        ("since_ms", num(i.since_ms)),
        ("attempts", num(u64::from(i.attempts))),
        ("token", opt_json(&i.token, |t| num(*t))),
        ("task", opt_json(&i.task, |t| s(t.as_str()))),
        ("branch", opt_json(&i.branch, |b| s(b.as_str()))),
        ("host_used", opt_json(&i.host_used, |h| s(h.as_str()))),
        ("why", s(i.why.as_str())),
        ("approved", Json::Bool(i.approved)),
        ("held", opt_json(&i.held, |g| s(g.word()))),
        ("version", num(i.version)),
    ])
}

fn encode_brake(b: &Brake) -> Json {
    obj([
        ("grade", s(b.grade.word())),
        ("by", s(b.by.as_str())),
        ("reason", s(b.reason.as_str())),
        ("at_ms", num(b.at_ms)),
    ])
}

fn encode_lease(l: &Lease) -> Json {
    obj([
        ("id", num(l.id)),
        ("resource", s(l.resource.as_str())),
        ("units", num(u64::from(l.units))),
        ("item", opt_json(&l.item, id_json)),
        ("pid", num(u64::from(l.pid))),
        ("since_ms", num(l.since_ms)),
    ])
}

pub fn encode_state(st: &State) -> Json {
    obj([
        ("format", num(FORMAT)),
        ("seq", num(st.seq)),
        ("next_id", num(u64::from(st.next_id))),
        ("next_token", num(st.next_token)),
        ("next_lease", num(st.next_lease)),
        ("brake", opt_json(&st.brake, encode_brake)),
        ("leases", Json::Arr(st.leases.iter().map(encode_lease).collect())),
        ("starts_ms", Json::Arr(st.starts_ms.iter().map(|t| num(*t)).collect())),
        ("items", Json::Arr(st.items.iter().map(encode_item).collect())),
    ])
}

pub fn encode_op(seq: u64, op: &Op) -> Json {
    let mut j = obj([("seq", num(seq)), ("op", s(op.kind()))]);
    let mut put = |k: &str, v: Json| j.set(k, v);
    match op {
        Op::Add { id, spec, by, grade, at_ms } => {
            put("id", id_json(id));
            put("spec", encode_spec(spec));
            put("by", s(by.as_str()));
            put("grade", s(grade.word()));
            put("at_ms", num(*at_ms));
        }
        Op::Edit { id, spec, at_ms } => {
            put("id", id_json(id));
            put("spec", encode_spec(spec));
            put("at_ms", num(*at_ms));
        }
        Op::Cancel { id, at_ms } | Op::Accept { id, at_ms } | Op::Skip { id, at_ms } => {
            put("id", id_json(id));
            put("at_ms", num(*at_ms));
        }
        Op::Approve { id, seen, at_ms } => {
            put("id", id_json(id));
            if let Some(v) = seen {
                put("seen", num(*v));
            }
            put("at_ms", num(*at_ms));
        }
        Op::Requeue { id, max_attempts, at_ms } => {
            put("id", id_json(id));
            put("max_attempts", num(u64::from(*max_attempts)));
            put("at_ms", num(*at_ms));
        }
        Op::Hold { id, grade, at_ms } | Op::Unhold { id, grade, at_ms } => {
            put("id", id_json(id));
            put("grade", s(grade.word()));
            put("at_ms", num(*at_ms));
        }
        Op::Pause { grade, by, reason, at_ms } => {
            put("grade", s(grade.word()));
            put("by", s(by.as_str()));
            put("reason", s(reason.as_str()));
            put("at_ms", num(*at_ms));
        }
        Op::Resume { grade, at_ms } => {
            put("grade", s(grade.word()));
            put("at_ms", num(*at_ms));
        }
        Op::Starting { id, token, host, at_ms } => {
            put("id", id_json(id));
            put("token", num(*token));
            put("host", s(host.as_str()));
            put("at_ms", num(*at_ms));
        }
        Op::Started { id, token, task, branch, at_ms } => {
            put("id", id_json(id));
            put("token", num(*token));
            put("task", s(task.as_str()));
            put("branch", s(branch.as_str()));
            put("at_ms", num(*at_ms));
        }
        Op::StartRefused { id, token, why, at_ms } => {
            put("id", id_json(id));
            put("token", num(*token));
            put("why", s(why.as_str()));
            put("at_ms", num(*at_ms));
        }
        Op::Observed { id, status, at_ms } => {
            put("id", id_json(id));
            put("status", s(status.word()));
            put("at_ms", num(*at_ms));
        }
        Op::Take { lease, resource, units, item, pid, at_ms } => {
            put("lease", num(*lease));
            put("resource", s(resource.as_str()));
            put("units", num(u64::from(*units)));
            put("item", opt_json(item, id_json));
            put("pid", num(u64::from(*pid)));
            put("at_ms", num(*at_ms));
        }
        Op::Give { lease, at_ms } => {
            put("lease", num(*lease));
            put("at_ms", num(*at_ms));
        }
    }
    j
}

fn member<'a>(j: &'a Json, k: &str) -> Result<&'a Json, String> {
    match j.get(k) {
        Some(v) => Ok(v),
        None if matches!(j, Json::Obj(_)) => Err(format!("missing {k}")),
        None => Err(format!("expected an object holding {k}")),
    }
}

fn present<'a>(j: &'a Json, k: &str) -> Option<&'a Json> {
    j.get(k).filter(|v| !matches!(v, Json::Null))
}

fn text_of(v: &Json, k: &str) -> Result<String, String> {
    v.str().map(str::to_string).ok_or_else(|| format!("{k} is not a string"))
}

fn text(j: &Json, k: &str) -> Result<String, String> {
    text_of(member(j, k)?, k)
}

fn opt_text(j: &Json, k: &str) -> Result<Option<String>, String> {
    present(j, k).map(|v| text_of(v, k)).transpose()
}

fn u64_of(v: &Json, k: &str) -> Result<u64, String> {
    let x = v.num().ok_or_else(|| format!("{k} is not a number"))?;
    if x.is_finite() && (0.0..=MAX_SAFE).contains(&x) && x.trunc() == x {
        Ok(x as u64)
    } else {
        Err(format!("{k} is not a whole number from 0 to 2^53"))
    }
}

fn uint(j: &Json, k: &str) -> Result<u64, String> {
    u64_of(member(j, k)?, k)
}

fn opt_uint(j: &Json, k: &str) -> Result<Option<u64>, String> {
    present(j, k).map(|v| u64_of(v, k)).transpose()
}

fn uint32(j: &Json, k: &str) -> Result<u32, String> {
    u32::try_from(uint(j, k)?).map_err(|_| format!("{k} does not fit 32 bits"))
}

fn int32(j: &Json, k: &str) -> Result<i32, String> {
    let x = member(j, k)?.num().ok_or_else(|| format!("{k} is not a number"))?;
    if x.is_finite() && x.trunc() == x && x >= f64::from(i32::MIN) && x <= f64::from(i32::MAX) {
        Ok(x as i32)
    } else {
        Err(format!("{k} is not a whole number that fits 32 bits"))
    }
}

fn id_of(v: &Json, k: &str) -> Result<ItemId, String> {
    let t = text_of(v, k)?;
    ItemId::parse(&t).ok_or_else(|| format!("{k} {t:?} is not an item id"))
}

fn id(j: &Json, k: &str) -> Result<ItemId, String> {
    id_of(member(j, k)?, k)
}

fn opt_id(j: &Json, k: &str) -> Result<Option<ItemId>, String> {
    present(j, k).map(|v| id_of(v, k)).transpose()
}

fn opt_bool(j: &Json, k: &str) -> Result<Option<bool>, String> {
    match present(j, k) {
        None => Ok(None),
        Some(Json::Bool(b)) => Ok(Some(*b)),
        Some(_) => Err(format!("{k} is not true or false")),
    }
}

fn opt_word<T>(j: &Json, k: &str, parse: impl Fn(&str) -> Option<T>) -> Result<Option<T>, String> {
    opt_text(j, k)?.map(|t| parse(&t).ok_or_else(|| format!("{k} {t:?} is not known"))).transpose()
}

fn opt_uint32(j: &Json, k: &str) -> Result<Option<u32>, String> {
    opt_uint(j, k)?.map(|n| u32::try_from(n).map_err(|_| format!("{k} does not fit 32 bits"))).transpose()
}

fn word<T>(j: &Json, k: &str, parse: impl Fn(&str) -> Option<T>) -> Result<T, String> {
    let t = text(j, k)?;
    parse(&t).ok_or_else(|| format!("{k} {t:?} is not known"))
}

fn list<'a>(j: &'a Json, k: &str) -> Result<&'a [Json], String> {
    member(j, k)?.arr().ok_or_else(|| format!("{k} is not a list"))
}

fn within<T>(what: &str, r: Result<T, String>) -> Result<T, String> {
    r.map_err(|e| format!("{what}: {e}"))
}

fn decode_need(j: &Json) -> Result<Need, String> {
    Ok(Need { resource: text(j, "resource")?, units: uint32(j, "units")? })
}

fn decode_spec(j: &Json) -> Result<Spec, String> {
    let after = list(j, "after")?
        .iter()
        .enumerate()
        .map(|(n, v)| id_of(v, &format!("after[{n}]")))
        .collect::<Result<Vec<_>, _>>()?;
    let needs = list(j, "needs")?
        .iter()
        .enumerate()
        .map(|(n, v)| within(&format!("needs[{n}]"), decode_need(v)))
        .collect::<Result<Vec<_>, _>>()?;
    Ok(Spec {
        title: text(j, "title")?,
        brief: text(j, "brief")?,
        brief_text: opt_text(j, "brief_text")?.unwrap_or_default(),
        repo: text(j, "repo")?,
        base: word(j, "base", Base::parse)?,
        host: word(j, "host", Host::parse)?,
        after,
        needs,
        priority: int32(j, "priority")?,
        accept: word(j, "accept", Accept::parse)?,
        start: word(j, "start", StartMode::parse)?,
    })
}

fn spec(j: &Json) -> Result<Spec, String> {
    within("spec", decode_spec(member(j, "spec")?))
}

fn reads(format: u64) -> bool {
    (FIRST_FORMAT..=FORMAT).contains(&format)
}

fn decode_version(j: &Json, format: u64) -> Result<u64, String> {
    if format >= 2 {
        uint(j, "version")
    } else {
        Ok(opt_uint(j, "version")?.unwrap_or(1))
    }
}

fn decode_item(j: &Json, format: u64) -> Result<Item, String> {
    Ok(Item {
        id: id(j, "id")?,
        spec: spec(j)?,
        by: text(j, "by")?,
        by_grade: word(j, "by_grade", Grade::parse)?,
        status: word(j, "status", Status::parse)?,
        added_ms: uint(j, "added_ms")?,
        since_ms: uint(j, "since_ms")?,
        attempts: uint32(j, "attempts")?,
        token: opt_uint(j, "token")?,
        task: opt_text(j, "task")?,
        branch: opt_text(j, "branch")?,
        host_used: opt_text(j, "host_used")?,
        why: text(j, "why")?,
        approved: opt_bool(j, "approved")?.unwrap_or(true),
        held: opt_word(j, "held", Grade::parse)?,
        version: decode_version(j, format)?,
    })
}

fn decode_brake(j: &Json) -> Result<Brake, String> {
    Ok(Brake {
        grade: word(j, "grade", Grade::parse)?,
        by: text(j, "by")?,
        reason: text(j, "reason")?,
        at_ms: uint(j, "at_ms")?,
    })
}

fn decode_lease(j: &Json) -> Result<Lease, String> {
    Ok(Lease {
        id: uint(j, "id")?,
        resource: text(j, "resource")?,
        units: uint32(j, "units")?,
        item: opt_id(j, "item")?,
        pid: uint32(j, "pid")?,
        since_ms: uint(j, "since_ms")?,
    })
}

pub fn decode_state(j: &Json) -> Result<State, String> {
    let format = uint(j, "format")?;
    if !reads(format) {
        return Err(format!("format {format} is not known (this build reads formats {FIRST_FORMAT} to {FORMAT})"));
    }
    let items = list(j, "items")?
        .iter()
        .enumerate()
        .map(|(n, v)| within(&format!("items[{n}]"), decode_item(v, format)))
        .collect::<Result<Vec<_>, _>>()?;
    let leases = list(j, "leases")?
        .iter()
        .enumerate()
        .map(|(n, v)| within(&format!("leases[{n}]"), decode_lease(v)))
        .collect::<Result<Vec<_>, _>>()?;
    let starts_ms = list(j, "starts_ms")?
        .iter()
        .enumerate()
        .map(|(n, v)| u64_of(v, &format!("starts_ms[{n}]")))
        .collect::<Result<Vec<_>, _>>()?;
    let brake = present(j, "brake").map(|b| within("brake", decode_brake(b))).transpose()?;
    Ok(State {
        items,
        next_id: uint32(j, "next_id")?,
        next_token: uint(j, "next_token")?,
        next_lease: uint(j, "next_lease")?,
        brake,
        leases,
        starts_ms,
        seq: uint(j, "seq")?,
    })
}

pub fn decode_op(j: &Json) -> Result<(u64, Op), String> {
    let seq = uint(j, "seq")?;
    let kind = text(j, "op")?;
    let at_ms = uint(j, "at_ms")?;
    let op = match kind.as_str() {
        "add" => Op::Add {
            id: id(j, "id")?,
            spec: spec(j)?,
            by: text(j, "by")?,
            grade: word(j, "grade", Grade::parse)?,
            at_ms,
        },
        "edit" => Op::Edit { id: id(j, "id")?, spec: spec(j)?, at_ms },
        "cancel" => Op::Cancel { id: id(j, "id")?, at_ms },
        "accept" => Op::Accept { id: id(j, "id")?, at_ms },
        "requeue" => {
            Op::Requeue { id: id(j, "id")?, max_attempts: opt_uint32(j, "max_attempts")?.unwrap_or(u32::MAX), at_ms }
        }
        "approve" => Op::Approve { id: id(j, "id")?, seen: opt_uint(j, "seen")?, at_ms },
        "hold" => Op::Hold { id: id(j, "id")?, grade: word(j, "grade", Grade::parse)?, at_ms },
        "unhold" => Op::Unhold { id: id(j, "id")?, grade: word(j, "grade", Grade::parse)?, at_ms },
        "skip" => Op::Skip { id: id(j, "id")?, at_ms },
        "pause" => {
            Op::Pause { grade: word(j, "grade", Grade::parse)?, by: text(j, "by")?, reason: text(j, "reason")?, at_ms }
        }
        "resume" => Op::Resume { grade: word(j, "grade", Grade::parse)?, at_ms },
        "starting" => Op::Starting { id: id(j, "id")?, token: uint(j, "token")?, host: text(j, "host")?, at_ms },
        "started" => Op::Started {
            id: id(j, "id")?,
            token: uint(j, "token")?,
            task: text(j, "task")?,
            branch: text(j, "branch")?,
            at_ms,
        },
        "start_refused" => Op::StartRefused { id: id(j, "id")?, token: uint(j, "token")?, why: text(j, "why")?, at_ms },
        "observed" => Op::Observed { id: id(j, "id")?, status: word(j, "status", Status::parse)?, at_ms },
        "take" => Op::Take {
            lease: uint(j, "lease")?,
            resource: text(j, "resource")?,
            units: uint32(j, "units")?,
            item: opt_id(j, "item")?,
            pid: uint32(j, "pid")?,
            at_ms,
        },
        "give" => Op::Give { lease: uint(j, "lease")?, at_ms },
        other => return Err(format!("op {other:?} is not known")),
    };
    Ok((seq, op))
}

fn io_err(path: &Path, e: std::io::Error) -> String {
    format!("{}: {e}", path.display())
}

pub(crate) fn parse_snapshot(bytes: &[u8]) -> Result<(State, u64), String> {
    let text = std::str::from_utf8(bytes).map_err(|e| format!("not UTF-8: {e}"))?;
    let j = Json::parse(text)?;
    Ok((decode_state(&j)?, uint(&j, "format")?))
}

fn known_format(bytes: &[u8]) -> Option<u64> {
    let j = Json::parse(std::str::from_utf8(bytes).ok()?).ok()?;
    u64_of(j.get("format")?, "format").ok().filter(|&f| !reads(f))
}

fn aside(dir: &Path, base: &str, bytes: &[u8]) -> PathBuf {
    let mut last = dir.join(base);
    for n in 0..BAD_KEPT {
        let path = if n == 0 { dir.join(base) } else { dir.join(format!("{base}.{n}")) };
        match fs::read(&path) {
            Err(e) if e.kind() == ErrorKind::NotFound => return path,
            Ok(kept) if kept == bytes => return path,
            Ok(_) | Err(_) => last = path,
        }
    }
    last
}

fn load_snapshot(dir: &Path, notes: &mut Vec<String>) -> Result<(State, bool), String> {
    let path = dir.join(SNAPSHOT);
    let bytes = match fs::read(&path) {
        Ok(b) => b,
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok((State::default(), false)),
        Err(e) => return Err(format!("{} could not be read ({e}); it is left as it is", path.display())),
    };
    match parse_snapshot(&bytes) {
        Ok((st, format)) => Ok((st, format == FORMAT)),
        Err(e) => {
            if let Some(format) = known_format(&bytes) {
                return Err(format!(
                    "{} is in format {format}, which this build does not read (it reads formats {FIRST_FORMAT} to {FORMAT}); it is left as it is",
                    path.display()
                ));
            }
            let bad = aside(dir, SNAPSHOT_BAD, &bytes);
            let kept = match fs::rename(&path, &bad) {
                Ok(()) => format!("kept as {}", bad.display()),
                Err(re) => format!("could not be moved aside ({re})"),
            };
            notes.push(format!("{} is damaged ({e}); {kept}; starting from an empty queue", path.display()));
            Ok((State::default(), false))
        }
    }
}

pub(crate) fn parse_line(bytes: &[u8]) -> Result<(u64, Op), String> {
    let text = std::str::from_utf8(bytes).map_err(|e| format!("not UTF-8: {e}"))?;
    decode_op(&Json::parse(text)?)
}

fn load_journal(dir: &Path, after_seq: u64, notes: &mut Vec<String>) -> Result<Vec<Op>, String> {
    let path = dir.join(JOURNAL);
    let bytes = match fs::read(&path) {
        Ok(b) => b,
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => return Err(format!("{} could not be read ({e}); it is left as it is", path.display())),
    };
    let mut pieces: Vec<&[u8]> = bytes.split(|&b| b == b'\n').collect();
    let tail = pieces.pop().unwrap_or_default();
    let lines: Vec<(usize, &[u8])> =
        pieces.into_iter().enumerate().filter(|(_, l)| !l.iter().all(u8::is_ascii_whitespace)).collect();
    let mut ops = Vec::new();
    for (k, &(n, line)) in lines.iter().enumerate() {
        match parse_line(line) {
            Ok((seq, op)) => {
                if seq > after_seq {
                    ops.push(op);
                }
            }
            Err(e) if k + 1 == lines.len() && tail.is_empty() => {
                notes.push(format!(
                    "{} line {} is damaged ({e}); it is the last line and is dropped",
                    path.display(),
                    n + 1
                ));
            }
            Err(e) => {
                let bad = aside(dir, JOURNAL_BAD, &bytes);
                let copied = if bad.exists() { Ok(()) } else { fs::write(&bad, &bytes) };
                let kept = match copied {
                    Ok(()) => format!("the journal is kept as {}", bad.display()),
                    Err(ce) => format!("the journal could not be copied aside ({ce})"),
                };
                let rest = lines.len() - k - 1 + usize::from(!tail.is_empty());
                notes.push(format!(
                    "{} line {} is damaged ({e}); {READ_STOPPED} with {rest} later line(s) not read; {kept}",
                    path.display(),
                    n + 1
                ));
                return Ok(ops);
            }
        }
    }
    if !tail.is_empty() {
        notes.push(format!(
            "{} ends in an incomplete line {} (a torn write); it is dropped",
            path.display(),
            bytes.iter().filter(|&&b| b == b'\n').count() + 1
        ));
    }
    Ok(ops)
}

pub struct Loaded {
    pub state: State,
    pub ops: Vec<Op>,
    pub notes: Vec<String>,
    pub current: bool,
}

pub fn read(dir: &Path) -> Result<Loaded, String> {
    let mut notes = Vec::new();
    let (state, current) = load_snapshot(dir, &mut notes)?;
    let ops = load_journal(dir, state.seq, &mut notes)?;
    Ok(Loaded { state, ops, notes, current })
}

pub fn load(dir: &Path) -> Result<(State, Vec<Op>, Vec<String>), String> {
    read(dir).map(|l| (l.state, l.ops, l.notes))
}

fn line_start(f: &mut File, end: u64) -> std::io::Result<u64> {
    let mut until = end;
    let mut buf = vec![0u8; usize::try_from(TAIL_CHUNK).unwrap_or(4096)];
    while until > 0 {
        let start = until.saturating_sub(TAIL_CHUNK);
        let part = buf.get_mut(..usize::try_from(until - start).unwrap_or(0)).unwrap_or_default();
        f.seek(SeekFrom::Start(start))?;
        f.read_exact(part)?;
        if let Some(k) = part.iter().rposition(|&b| b == b'\n') {
            return Ok(start + k as u64 + 1);
        }
        until = start;
    }
    Ok(0)
}

fn read_range(f: &mut File, start: u64, end: u64) -> std::io::Result<Vec<u8>> {
    let mut bytes = vec![0u8; usize::try_from(end.saturating_sub(start)).unwrap_or(0)];
    f.seek(SeekFrom::Start(start))?;
    f.read_exact(&mut bytes)?;
    Ok(bytes)
}

fn readable_end(f: &mut File, len: u64) -> std::io::Result<u64> {
    let whole = line_start(f, len)?;
    let mut stop = whole;
    while stop > 0 {
        let start = line_start(f, stop - 1)?;
        let line = read_range(f, start, stop - 1)?;
        if line.iter().all(u8::is_ascii_whitespace) {
            stop = start;
            continue;
        }
        if parse_line(&line).is_err() {
            return Ok(start);
        }
        break;
    }
    Ok(whole)
}

fn drop_damaged_tail(path: &Path) -> Result<(), String> {
    let mut f = match File::open(path) {
        Ok(f) => f,
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok(()),
        Err(e) => return Err(io_err(path, e)),
    };
    let len = f.metadata().map_err(|e| io_err(path, e))?.len();
    if len == 0 {
        return Ok(());
    }
    let keep = readable_end(&mut f, len).map_err(|e| io_err(path, e))?;
    if keep < len {
        let w = OpenOptions::new().write(true).open(path).map_err(|e| io_err(path, e))?;
        w.set_len(keep).map_err(|e| io_err(path, e))?;
        w.sync_data().map_err(|e| io_err(path, e))?;
    }
    Ok(())
}

fn sync_dir(dir: &Path) {
    let _ = File::open(dir).and_then(|d| d.sync_all());
}

pub fn append(dir: &Path, seq: u64, op: &Op) -> Result<(), String> {
    fs::create_dir_all(dir).map_err(|e| io_err(dir, e))?;
    let path = dir.join(JOURNAL);
    drop_damaged_tail(&path)?;
    let fresh = !path.exists();
    let mut line = encode_op(seq, op).to_string();
    line.push('\n');
    let mut f = OpenOptions::new().append(true).create(true).open(&path).map_err(|e| io_err(&path, e))?;
    f.write_all(line.as_bytes()).map_err(|e| io_err(&path, e))?;
    f.sync_data().map_err(|e| io_err(&path, e))?;
    if fresh {
        sync_dir(dir);
    }
    Ok(())
}

fn write_snapshot(dir: &Path, st: &State) -> Result<(), String> {
    fs::create_dir_all(dir).map_err(|e| io_err(dir, e))?;
    let path = dir.join(SNAPSHOT);
    let tmp = dir.join(format!("{SNAPSHOT}.tmp{}", std::process::id()));
    let written = File::create(&tmp)
        .and_then(|mut f| f.write_all(encode_state(st).to_string().as_bytes()).and_then(|()| f.sync_all()))
        .and_then(|()| fs::rename(&tmp, &path));
    if let Err(e) = written {
        let _ = fs::remove_file(&tmp);
        return Err(io_err(&path, e));
    }
    sync_dir(dir);
    Ok(())
}

fn truncate_journal(dir: &Path) -> Result<(), String> {
    let path = dir.join(JOURNAL);
    let fresh = !path.exists();
    let f = OpenOptions::new().write(true).create(true).truncate(true).open(&path).map_err(|e| io_err(&path, e))?;
    f.sync_all().map_err(|e| io_err(&path, e))?;
    if fresh {
        sync_dir(dir);
    }
    Ok(())
}

pub fn compact(dir: &Path, st: &State) -> Result<(), String> {
    write_snapshot(dir, st)?;
    truncate_journal(dir)
}

#[derive(Debug)]
pub struct Lock {
    path: PathBuf,
    holder: PathBuf,
    file: File,
}

impl Lock {
    pub fn path(&self) -> &Path {
        &self.path
    }
}

impl Drop for Lock {
    fn drop(&mut self) {
        let _ = OpenOptions::new().write(true).open(&self.holder).and_then(|f| f.set_len(0));
        let _ = self.file.unlock();
    }
}

fn holder_of(text: &str) -> Option<(u32, Ms)> {
    let mut parts = text.split_whitespace();
    let pid = parts.next()?.parse().ok()?;
    let ms = parts.next()?.parse().ok()?;
    parts.next().is_none().then_some((pid, ms))
}

fn holder_pid(dir: &Path) -> Option<u32> {
    fs::read_to_string(dir.join(HOLDER)).ok().as_deref().and_then(holder_of).map(|(pid, _)| pid)
}

fn busy(dir: &Path) -> String {
    match holder_pid(dir) {
        Some(pid) => format!("busy (pid {pid})"),
        None => "busy (pid unknown)".to_string(),
    }
}

pub fn held(dir: &Path) -> Option<Option<u32>> {
    let file = OpenOptions::new().read(true).write(true).open(dir.join(LOCK)).ok()?;
    match file.try_lock() {
        Ok(()) => {
            let _ = file.unlock();
            None
        }
        Err(TryLockError::WouldBlock) => Some(holder_pid(dir)),
        Err(TryLockError::Error(_)) => Some(None),
    }
}

pub fn lock(dir: &Path, now_ms: Ms) -> Result<Lock, String> {
    fs::create_dir_all(dir).map_err(|e| io_err(dir, e))?;
    let path = dir.join(LOCK);
    let file = OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(&path)
        .map_err(|e| io_err(&path, e))?;
    match file.try_lock() {
        Ok(()) => {}
        Err(TryLockError::WouldBlock) => return Err(busy(dir)),
        Err(TryLockError::Error(e)) => return Err(io_err(&path, e)),
    }
    let holder = dir.join(HOLDER);
    let mark = format!("{} {now_ms}", std::process::id());
    let lock = Lock { path, holder, file };
    let mut h = OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(true)
        .open(&lock.holder)
        .map_err(|e| io_err(&lock.holder, e))?;
    h.write_all(mark.as_bytes()).map_err(|e| io_err(&lock.holder, e))?;
    Ok(lock)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Stop, Wait};
    use std::collections::BTreeSet;
    use std::sync::Arc;
    use std::time::Duration;

    fn dir(name: &str) -> PathBuf {
        haetty_testkit::run_dir(&format!("orch-store-{name}"))
    }

    fn rich_spec(n: u32) -> Spec {
        let mut sp = Spec::new(&format!("title {n} with \"quotes\", a tab\tand a newline\n and ünïcode"));
        sp.brief = format!("brief {n}\\ back\\slash");
        sp.brief_text = format!("text {n}\n\"line\"\tand ünïcode");
        sp.repo = format!("/home/someone/repo{n}");
        sp.base =
            if n.is_multiple_of(2) { Base::Branch(format!("feature/b{n}")) } else { Base::After(ItemId(n.max(2) - 1)) };
        sp.host = if n.is_multiple_of(3) { Host::Named(format!("pauli{n}")) } else { Host::Local };
        sp.after = (1..n).filter(|d| d % 2 == 1).map(ItemId).collect();
        sp.needs = if n.is_multiple_of(2) { vec![Need { resource: "heavy".into(), units: n }] } else { Vec::new() };
        sp.priority = i32::try_from(n).unwrap_or(0) * if n.is_multiple_of(2) { -7 } else { 5 };
        sp.accept = if n.is_multiple_of(2) { Accept::Review } else { Accept::Auto };
        sp.start = if n % 4 == 1 { StartMode::Held } else { StartMode::Run };
        sp
    }

    fn rich_state() -> State {
        let items = Status::ALL
            .into_iter()
            .zip(1u32..)
            .map(|(status, n)| {
                let started = n.is_multiple_of(2);
                Item {
                    id: ItemId(n),
                    spec: rich_spec(n),
                    by: format!("planner-{n}"),
                    by_grade: Grade::ALL[usize::try_from(n).unwrap_or(0) % Grade::ALL.len()],
                    status,
                    added_ms: 1_700_000_000_000 + u64::from(n),
                    since_ms: 1_700_000_100_000 + u64::from(n),
                    attempts: n / 2,
                    token: started.then_some(u64::from(n) * 11),
                    task: started.then(|| format!("t{n}")),
                    branch: started.then(|| format!("haetty/t{n}")),
                    host_used: started.then(|| format!("host-{n}")),
                    why: if n.is_multiple_of(5) { format!("reason {n}: it broke") } else { String::new() },
                    approved: !n.is_multiple_of(3),
                    held: n.is_multiple_of(4).then_some(if n.is_multiple_of(8) { Grade::Person } else { Grade::Plan }),
                    version: u64::from(n) * 7 + 1,
                }
            })
            .collect();
        State {
            items,
            next_id: 17,
            next_token: 165,
            next_lease: 9,
            brake: Some(Brake {
                grade: Grade::Plan,
                by: "planner".into(),
                reason: "too \"many\" fails".into(),
                at_ms: 1_700_000_200_000,
            }),
            leases: vec![
                Lease {
                    id: 8,
                    resource: "heavy".into(),
                    units: 1,
                    item: Some(ItemId(4)),
                    pid: 4242,
                    since_ms: 1_700_000_300_000,
                },
                Lease { id: 9, resource: "gpu".into(), units: 2, item: None, pid: 99, since_ms: 1_700_000_300_001 },
            ],
            starts_ms: vec![1_700_000_000_001, 1_700_000_000_500, 9_007_199_254_740_000],
            seq: 1234,
        }
    }

    fn every_op() -> Vec<Op> {
        let at_ms = 1_700_000_000_123;
        vec![
            Op::Add { id: ItemId(3), spec: rich_spec(4), by: "plan \"x\"".into(), grade: Grade::Propose, at_ms },
            Op::Edit { id: ItemId(3), spec: rich_spec(5), at_ms },
            Op::Cancel { id: ItemId(1), at_ms },
            Op::Accept { id: ItemId(2), at_ms },
            Op::Requeue { id: ItemId(12), max_attempts: 3, at_ms },
            Op::Pause { grade: Grade::Person, by: "person".into(), reason: "lunch\nbreak".into(), at_ms },
            Op::Resume { grade: Grade::Plan, at_ms },
            Op::Starting { id: ItemId(7), token: 42, host: "pauli".into(), at_ms },
            Op::Started { id: ItemId(7), token: 42, task: "t12".into(), branch: "haetty/t12".into(), at_ms },
            Op::StartRefused { id: ItemId(8), token: 43, why: "worktree exists".into(), at_ms },
            Op::Observed { id: ItemId(7), status: Status::Waiting(Wait::NeedsReview), at_ms },
            Op::Observed { id: ItemId(9), status: Status::Stopped(Stop::Lost), at_ms },
            Op::Take { lease: 5, resource: "heavy".into(), units: 1, item: Some(ItemId(7)), pid: 4242, at_ms },
            Op::Take { lease: 6, resource: "heavy".into(), units: 2, item: None, pid: 77, at_ms },
            Op::Give { lease: 5, at_ms },
            Op::Approve { id: ItemId(3), seen: Some(4), at_ms },
            Op::Hold { id: ItemId(4), grade: Grade::Plan, at_ms },
            Op::Unhold { id: ItemId(4), grade: Grade::Person, at_ms },
            Op::Skip { id: ItemId(5), at_ms },
            Op::Observed { id: ItemId(9), status: Status::Stopped(Stop::GaveUp), at_ms },
        ]
    }

    fn give(n: u64) -> Op {
        Op::Give { lease: n, at_ms: 1000 + n }
    }

    fn journal_lines(d: &Path) -> Vec<String> {
        fs::read_to_string(d.join(JOURNAL)).unwrap().lines().map(str::to_string).collect()
    }

    #[test]
    fn a_rich_state_survives_a_round_trip_through_text() {
        let st = rich_state();
        let text = encode_state(&st).to_string();
        let back = decode_state(&Json::parse(&text).unwrap()).unwrap();
        assert_eq!(back, st);
        let mut plain = st.clone();
        plain.brake = None;
        plain.leases.clear();
        let back = decode_state(&Json::parse(&encode_state(&plain).to_string()).unwrap()).unwrap();
        assert_eq!(back, plain);
        assert_eq!(decode_state(&encode_state(&State::default())).unwrap(), State::default());
    }

    #[test]
    fn the_rich_state_covers_every_status_and_variant() {
        let st = rich_state();
        let statuses: Vec<Status> = st.items.iter().map(|i| i.status).collect();
        assert_eq!(statuses, Status::ALL.to_vec());
        assert!(st.items.iter().any(|i| matches!(i.spec.base, Base::After(_))));
        assert!(st.items.iter().any(|i| matches!(i.spec.base, Base::Branch(_))));
        assert!(st.items.iter().any(|i| i.spec.host == Host::Local));
        assert!(st.items.iter().any(|i| matches!(i.spec.host, Host::Named(_))));
        for g in Grade::ALL {
            assert!(st.items.iter().any(|i| i.by_grade == g));
        }
        assert!(st.items.iter().any(|i| i.spec.accept == Accept::Auto));
        assert!(st.items.iter().any(|i| i.spec.accept == Accept::Review));
        assert!(st.items.iter().any(|i| i.spec.start == StartMode::Held));
        assert!(st.items.iter().any(|i| i.spec.start == StartMode::Run));
    }

    #[test]
    fn the_snapshot_says_its_format_and_uses_words_and_ids() {
        let j = encode_state(&rich_state());
        assert_eq!(j.get("format").and_then(Json::num), Some(2.0));
        let item = &j.get("items").and_then(Json::arr).unwrap()[5];
        assert_eq!(item.get("id").and_then(Json::str), Some("q6"));
        assert_eq!(item.get("status").and_then(Json::str), Some("asks"));
        assert_eq!(item.at(&["spec", "base"]).and_then(Json::str), Some("feature/b6"));
        let other = &j.get("items").and_then(Json::arr).unwrap()[4];
        assert_eq!(other.at(&["spec", "base"]).and_then(Json::str), Some("@q4"));
    }

    #[test]
    fn every_op_kind_survives_a_round_trip_with_its_seq() {
        let ops = every_op();
        let kinds: BTreeSet<&str> = ops.iter().map(Op::kind).collect();
        assert_eq!(kinds.len(), 17);
        for (n, op) in ops.iter().enumerate() {
            let seq = 9_007_199_254_740_000 + n as u64;
            let text = encode_op(seq, op).to_string();
            assert!(!text.contains('\n'));
            assert_eq!(decode_op(&Json::parse(&text).unwrap()).unwrap(), (seq, op.clone()));
        }
    }

    #[test]
    fn a_missing_required_member_is_refused_with_its_name() {
        let mut j = encode_state(&rich_state());
        j.remove("next_token");
        assert!(decode_state(&j).unwrap_err().contains("next_token"));
        let mut j = encode_state(&rich_state());
        j.remove("format");
        assert!(decode_state(&j).unwrap_err().contains("format"));
        let mut op = encode_op(1, &every_op()[0]);
        op.remove("by");
        assert!(decode_op(&op).unwrap_err().contains("by"));
        let mut op = encode_op(1, &every_op()[7]);
        op.remove("token");
        assert!(decode_op(&op).unwrap_err().contains("token"));
    }

    #[test]
    fn a_missing_member_inside_an_item_names_the_item_and_member() {
        let text = encode_state(&rich_state()).to_string().replacen("\"repo\"", "\"rep0\"", 1);
        let e = decode_state(&Json::parse(&text).unwrap()).unwrap_err();
        assert!(e.contains("items[0]") && e.contains("spec") && e.contains("repo"), "{e}");
    }

    #[test]
    fn unknown_members_are_ignored_and_optional_members_may_be_absent() {
        let st = rich_state();
        let mut j = encode_state(&st);
        j.set("future", s("something"));
        j.remove("brake");
        let back = decode_state(&j).unwrap();
        assert_eq!(back.brake, None);
        assert_eq!(back.items, st.items);
        let mut op = encode_op(4, &every_op()[13]);
        op.remove("item");
        op.set("note", num(3));
        assert_eq!(decode_op(&op).unwrap(), (4, every_op()[13].clone()));
    }

    #[test]
    fn an_unknown_format_word_or_number_is_refused() {
        let mut j = encode_state(&State::default());
        j.set("format", num(3));
        assert!(decode_state(&j).unwrap_err().contains("format 3"));
        j.set("format", num(0));
        assert!(decode_state(&j).unwrap_err().contains("format 0"));
        let text = encode_state(&rich_state()).to_string().replacen("\"pending\"", "\"paused\"", 1);
        assert!(decode_state(&Json::parse(&text).unwrap()).unwrap_err().contains("paused"));
        let mut op = encode_op(1, &every_op()[2]);
        op.set("op", s("explode"));
        assert!(decode_op(&op).unwrap_err().contains("explode"));
        let mut op = encode_op(1, &every_op()[2]);
        op.set("at_ms", Json::Num(-1.0));
        assert!(decode_op(&op).unwrap_err().contains("at_ms"));
        let mut op = encode_op(1, &every_op()[2]);
        op.set("at_ms", Json::Num(1.5));
        assert!(decode_op(&op).unwrap_err().contains("at_ms"));
        let mut op = encode_op(1, &every_op()[2]);
        op.set("id", s("q0"));
        assert!(decode_op(&op).unwrap_err().contains("q0"));
    }

    #[test]
    fn an_empty_folder_loads_as_an_empty_queue_without_notes() {
        let d = dir("empty");
        assert_eq!(load(&d).unwrap(), (State::default(), Vec::new(), Vec::new()));
        let missing = d.join("not-there");
        assert_eq!(load(&missing).unwrap(), (State::default(), Vec::new(), Vec::new()));
        haetty_testkit::remove_dir_all(&d);
    }

    #[test]
    fn appended_ops_load_back_in_file_order() {
        let d = dir("append");
        let ops = every_op();
        for (n, op) in ops.iter().enumerate() {
            append(&d, n as u64 + 1, op).unwrap();
        }
        let (st, back, notes) = load(&d).unwrap();
        assert_eq!(st, State::default());
        assert_eq!(back, ops);
        assert!(notes.is_empty(), "{notes:?}");
        assert_eq!(journal_lines(&d).len(), ops.len());
        haetty_testkit::remove_dir_all(&d);
    }

    #[test]
    fn a_torn_last_line_is_dropped_with_a_note_and_the_next_append_is_clean() {
        let d = dir("torn");
        for n in 1..=3 {
            append(&d, n, &give(n)).unwrap();
        }
        let whole = encode_op(4, &give(4)).to_string();
        let mut f = OpenOptions::new().append(true).open(d.join(JOURNAL)).unwrap();
        f.write_all(&whole.as_bytes()[..whole.len() / 2]).unwrap();
        drop(f);
        let (_, ops, notes) = load(&d).unwrap();
        assert_eq!(ops, vec![give(1), give(2), give(3)]);
        assert_eq!(notes.len(), 1);
        assert!(notes[0].contains("torn"), "{notes:?}");
        assert!(!d.join(JOURNAL_BAD).exists());
        append(&d, 4, &give(4)).unwrap();
        let (_, ops, notes) = load(&d).unwrap();
        assert_eq!(ops, vec![give(1), give(2), give(3), give(4)]);
        assert!(notes.is_empty(), "{notes:?}");
        haetty_testkit::remove_dir_all(&d);
    }

    #[test]
    fn a_torn_line_that_parses_but_lacks_its_newline_is_still_dropped() {
        let d = dir("torn-whole");
        append(&d, 1, &give(1)).unwrap();
        let mut f = OpenOptions::new().append(true).open(d.join(JOURNAL)).unwrap();
        f.write_all(encode_op(2, &give(2)).to_string().as_bytes()).unwrap();
        drop(f);
        let (_, ops, notes) = load(&d).unwrap();
        assert_eq!(ops, vec![give(1)]);
        assert_eq!(notes.len(), 1);
        append(&d, 2, &give(22)).unwrap();
        assert_eq!(load(&d).unwrap().1, vec![give(1), give(22)]);
        haetty_testkit::remove_dir_all(&d);
    }

    #[test]
    fn a_torn_journal_without_any_whole_line_is_emptied_by_the_next_append() {
        let d = dir("torn-only");
        fs::write(d.join(JOURNAL), "x".repeat(10_000)).unwrap();
        let (_, ops, notes) = load(&d).unwrap();
        assert!(ops.is_empty());
        assert_eq!(notes.len(), 1);
        append(&d, 1, &give(1)).unwrap();
        assert_eq!(load(&d).unwrap(), (State::default(), vec![give(1)], Vec::new()));
        haetty_testkit::remove_dir_all(&d);
    }

    #[test]
    fn a_damaged_last_line_with_its_newline_is_dropped_with_a_note() {
        let d = dir("damaged-last");
        append(&d, 1, &give(1)).unwrap();
        let mut f = OpenOptions::new().append(true).open(d.join(JOURNAL)).unwrap();
        f.write_all(b"{\"seq\":2,\"op\":\"give\"}\n").unwrap();
        drop(f);
        let (_, ops, notes) = load(&d).unwrap();
        assert_eq!(ops, vec![give(1)]);
        assert_eq!(notes.len(), 1);
        assert!(notes[0].contains("line 2") && notes[0].contains("at_ms"), "{notes:?}");
        assert!(!d.join(JOURNAL_BAD).exists());
        haetty_testkit::remove_dir_all(&d);
    }

    #[test]
    fn a_damaged_middle_line_stops_the_read_and_keeps_a_copy() {
        let d = dir("damaged-middle");
        append(&d, 1, &give(1)).unwrap();
        append(&d, 2, &give(2)).unwrap();
        let mut f = OpenOptions::new().append(true).open(d.join(JOURNAL)).unwrap();
        f.write_all(format!("garbage {{\n{}\n{}\n", encode_op(4, &give(4)), encode_op(5, &give(5))).as_bytes())
            .unwrap();
        drop(f);
        let (_, ops, notes) = load(&d).unwrap();
        assert_eq!(ops, vec![give(1), give(2)]);
        assert_eq!(notes.len(), 1);
        assert!(notes[0].contains("line 3") && notes[0].contains("2 later line"), "{notes:?}");
        assert_eq!(fs::read(d.join(JOURNAL_BAD)).unwrap(), fs::read(d.join(JOURNAL)).unwrap());
        haetty_testkit::remove_dir_all(&d);
    }

    #[test]
    fn blank_lines_in_the_journal_are_skipped() {
        let d = dir("blank");
        append(&d, 1, &give(1)).unwrap();
        let mut f = OpenOptions::new().append(true).open(d.join(JOURNAL)).unwrap();
        f.write_all(b"\n  \n").unwrap();
        drop(f);
        append(&d, 2, &give(2)).unwrap();
        assert_eq!(load(&d).unwrap(), (State::default(), vec![give(1), give(2)], Vec::new()));
        haetty_testkit::remove_dir_all(&d);
    }

    #[test]
    fn a_damaged_snapshot_is_moved_aside_and_the_journal_still_loads() {
        let d = dir("damaged-snapshot");
        fs::write(d.join(SNAPSHOT), "{\"format\":1,\"seq\":").unwrap();
        append(&d, 1, &give(1)).unwrap();
        let (st, ops, notes) = load(&d).unwrap();
        assert_eq!(st, State::default());
        assert_eq!(ops, vec![give(1)]);
        assert_eq!(notes.len(), 1);
        assert!(notes[0].contains(SNAPSHOT_BAD), "{notes:?}");
        assert!(!d.join(SNAPSHOT).exists());
        assert_eq!(fs::read_to_string(d.join(SNAPSHOT_BAD)).unwrap(), "{\"format\":1,\"seq\":");
        let (_, _, notes) = load(&d).unwrap();
        assert!(notes.is_empty(), "{notes:?}");
        haetty_testkit::remove_dir_all(&d);
    }

    #[test]
    fn a_snapshot_missing_a_member_counts_as_damaged() {
        let d = dir("snapshot-member");
        let mut j = encode_state(&rich_state());
        j.remove("items");
        fs::write(d.join(SNAPSHOT), j.to_string()).unwrap();
        let (st, _, notes) = load(&d).unwrap();
        assert_eq!(st, State::default());
        assert!(notes[0].contains("missing items"), "{notes:?}");
        assert!(d.join(SNAPSHOT_BAD).exists());
        haetty_testkit::remove_dir_all(&d);
    }

    #[test]
    fn compact_writes_the_snapshot_and_empties_the_journal() {
        let d = dir("compact");
        for n in 1..=3 {
            append(&d, n, &give(n)).unwrap();
        }
        let mut st = rich_state();
        st.seq = 3;
        compact(&d, &st).unwrap();
        assert_eq!(fs::read(d.join(JOURNAL)).unwrap(), Vec::<u8>::new());
        assert_eq!(load(&d).unwrap(), (st.clone(), Vec::new(), Vec::new()));
        append(&d, 4, &give(4)).unwrap();
        assert_eq!(load(&d).unwrap(), (st, vec![give(4)], Vec::new()));
        let leftovers: Vec<_> = fs::read_dir(&d)
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .filter(|n| n.contains(".tmp"))
            .collect();
        assert!(leftovers.is_empty(), "{leftovers:?}");
        haetty_testkit::remove_dir_all(&d);
    }

    #[test]
    fn a_crash_between_the_compact_steps_replays_nothing_twice() {
        let d = dir("compact-crash");
        for n in 1..=5 {
            append(&d, n, &give(n)).unwrap();
        }
        let mut st = State { seq: 3, ..State::default() };
        write_snapshot(&d, &st).unwrap();
        assert_eq!(journal_lines(&d).len(), 5);
        let (back, ops, notes) = load(&d).unwrap();
        assert_eq!(back, st);
        assert_eq!(ops, vec![give(4), give(5)]);
        assert!(notes.is_empty(), "{notes:?}");
        st.seq = 5;
        write_snapshot(&d, &st).unwrap();
        append(&d, 6, &give(6)).unwrap();
        assert_eq!(load(&d).unwrap(), (st, vec![give(6)], Vec::new()));
        haetty_testkit::remove_dir_all(&d);
    }

    fn mini_apply(st: &mut State, op: &Op) {
        st.starts_ms.push(op.at_ms());
        st.seq += 1;
    }

    const LOCK_DEADLINE: Duration = Duration::from_secs(120);

    fn lock_waiting(d: &Path, now: Ms) -> Lock {
        let start = std::time::Instant::now();
        loop {
            match lock(d, now) {
                Ok(l) => return l,
                Err(e) => {
                    assert!(e.starts_with("busy (pid "), "{e}");
                    assert!(start.elapsed() < LOCK_DEADLINE, "the lock was never free in {LOCK_DEADLINE:?}");
                    std::thread::sleep(Duration::from_micros(200));
                }
            }
        }
    }

    #[test]
    fn two_writers_serialised_by_the_lock_lose_nothing() {
        let d = Arc::new(dir("two-writers"));
        let writers: Vec<_> = (0..2u64)
            .map(|w| {
                let d = Arc::clone(&d);
                std::thread::spawn(move || {
                    for n in 0..50u64 {
                        {
                            let _guard = lock_waiting(&d, 5_000);
                            let (mut st, ops, notes) = load(&d).unwrap();
                            assert!(notes.is_empty(), "{notes:?}");
                            for op in &ops {
                                mini_apply(&mut st, op);
                            }
                            let op = Op::Give { lease: w * 1000 + n, at_ms: w * 1000 + n };
                            append(&d, st.seq + 1, &op).unwrap();
                            mini_apply(&mut st, &op);
                            if (n + w).is_multiple_of(10) {
                                compact(&d, &st).unwrap();
                            }
                        }
                        std::thread::sleep(Duration::from_millis(1));
                    }
                })
            })
            .collect();
        for w in writers {
            w.join().unwrap();
        }
        let (mut st, ops, notes) = load(&d).unwrap();
        assert!(notes.is_empty(), "{notes:?}");
        let journal_seqs: Vec<u64> = journal_lines(&d)
            .iter()
            .map(|l| decode_op(&Json::parse(l).unwrap()).unwrap().0)
            .filter(|&q| q > st.seq)
            .collect();
        let expected: Vec<u64> = (st.seq + 1..=100).collect();
        assert_eq!(journal_seqs, expected);
        for op in &ops {
            mini_apply(&mut st, op);
        }
        assert_eq!(st.seq, 100);
        let seen: BTreeSet<u64> = st.starts_ms.iter().copied().collect();
        let all: BTreeSet<u64> = (0..2u64).flat_map(|w| (0..50u64).map(move |n| w * 1000 + n)).collect();
        assert_eq!(seen, all);
        assert_eq!(st.starts_ms.len(), 100);
        drop(lock(&d, 0).unwrap());
        haetty_testkit::remove_dir_all(&d);
    }

    #[test]
    fn a_held_lock_refuses_a_second_holder_however_old_it_is_and_drop_frees_it() {
        let d = dir("lock-held");
        assert_eq!(held(&d), None);
        let first = lock(&d, 1_000).unwrap();
        assert_eq!(first.path(), d.join(LOCK));
        assert_eq!(fs::read_to_string(d.join(HOLDER)).unwrap(), format!("{} 1000", std::process::id()));
        for now in [1_001, 61_001, 10 * 3_600_000] {
            assert_eq!(lock(&d, now).unwrap_err(), format!("busy (pid {})", std::process::id()));
        }
        assert_eq!(held(&d), Some(Some(std::process::id())));
        drop(first);
        assert_eq!(fs::read_to_string(d.join(LOCK)).unwrap(), "", "the locked file itself is never read");
        assert_eq!(fs::read_to_string(d.join(HOLDER)).unwrap(), "");
        assert_eq!(held(&d), None);
        let again = lock(&d, 2_000).unwrap();
        assert_eq!(fs::read_to_string(d.join(HOLDER)).unwrap(), format!("{} 2000", std::process::id()));
        drop(again);
        haetty_testkit::remove_dir_all(&d);
    }

    #[test]
    fn a_lock_file_left_by_a_holder_that_is_gone_is_taken_at_once() {
        let d = dir("lock-left");
        for left in ["4242 1000", "", "garbled \u{0} text"] {
            fs::write(d.join(LOCK), left).unwrap();
            fs::write(d.join(HOLDER), left).unwrap();
            assert_eq!(held(&d), None, "a holder file without a held lock is no holder");
            let taken = lock(&d, 1_001).unwrap();
            assert_eq!(fs::read_to_string(d.join(HOLDER)).unwrap(), format!("{} 1001", std::process::id()));
            drop(taken);
        }
        haetty_testkit::remove_dir_all(&d);
    }

    #[test]
    fn two_holders_racing_for_a_free_lock_never_both_get_it() {
        let d = Arc::new(dir("lock-race"));
        let held = Arc::new(std::sync::atomic::AtomicU32::new(0));
        let racers: Vec<_> = (0..4u64)
            .map(|r| {
                let d = Arc::clone(&d);
                let held = Arc::clone(&held);
                std::thread::spawn(move || {
                    let mut wins = 0u32;
                    for n in 0..200u64 {
                        if let Ok(guard) = lock(&d, r * 1000 + n) {
                            assert_eq!(held.fetch_add(1, std::sync::atomic::Ordering::SeqCst), 0);
                            wins += 1;
                            held.fetch_sub(1, std::sync::atomic::Ordering::SeqCst);
                            drop(guard);
                        }
                    }
                    wins
                })
            })
            .collect();
        let wins: u32 = racers.into_iter().map(|r| r.join().unwrap()).sum();
        assert!(wins > 0);
        haetty_testkit::remove_dir_all(&d);
    }

    #[test]
    fn a_damaged_last_line_with_its_newline_is_cut_by_the_next_append() {
        let d = dir("damaged-last-append");
        append(&d, 1, &give(1)).unwrap();
        let mut f = OpenOptions::new().append(true).open(d.join(JOURNAL)).unwrap();
        f.write_all(b"{\"seq\":2,\"op\":\"give\"}\n\n").unwrap();
        drop(f);
        append(&d, 2, &give(2)).unwrap();
        append(&d, 3, &give(3)).unwrap();
        let (_, ops, notes) = load(&d).unwrap();
        assert_eq!(ops, vec![give(1), give(2), give(3)]);
        assert!(notes.is_empty(), "{notes:?}");
        assert!(!d.join(JOURNAL_BAD).exists());
        haetty_testkit::remove_dir_all(&d);
    }

    #[test]
    fn a_torn_tail_after_a_damaged_line_is_cut_together_with_that_line() {
        let d = dir("torn-after-damaged");
        append(&d, 1, &give(1)).unwrap();
        let mut f = OpenOptions::new().append(true).open(d.join(JOURNAL)).unwrap();
        f.write_all(b"not json\n{\"seq\":3,\"op\":").unwrap();
        drop(f);
        append(&d, 2, &give(2)).unwrap();
        assert_eq!(load(&d).unwrap(), (State::default(), vec![give(1), give(2)], Vec::new()));
        haetty_testkit::remove_dir_all(&d);
    }

    #[test]
    fn a_long_last_line_is_read_back_whole_when_the_next_append_checks_it() {
        let d = dir("long-last");
        let mut long = Spec::new("long");
        long.brief = "b".repeat(3 * TAIL_CHUNK as usize);
        let add = Op::Add { id: ItemId(1), spec: long, by: "person".into(), grade: Grade::Person, at_ms: 1 };
        append(&d, 1, &add).unwrap();
        append(&d, 2, &give(2)).unwrap();
        assert_eq!(load(&d).unwrap(), (State::default(), vec![add, give(2)], Vec::new()));
        haetty_testkit::remove_dir_all(&d);
    }

    #[test]
    fn a_snapshot_in_a_format_this_build_does_not_read_is_left_alone_and_refused() {
        let d = dir("snapshot-newer");
        let mut j = encode_state(&rich_state());
        j.set("format", num(3));
        j.set("items", s("a shape this build does not know"));
        fs::write(d.join(SNAPSHOT), j.to_string()).unwrap();
        append(&d, 1235, &give(1)).unwrap();
        let e = load(&d).unwrap_err();
        assert!(e.contains("format 3") && e.contains("left as it is"), "{e}");
        assert_eq!(fs::read_to_string(d.join(SNAPSHOT)).unwrap(), j.to_string());
        assert!(!d.join(SNAPSHOT_BAD).exists());
        haetty_testkit::remove_dir_all(&d);
    }

    #[test]
    fn an_unreadable_snapshot_or_journal_is_refused_without_moving_it() {
        let d = dir("unreadable");
        fs::create_dir_all(d.join(SNAPSHOT)).unwrap();
        assert!(load(&d).unwrap_err().contains("could not be read"));
        assert!(d.join(SNAPSHOT).is_dir());
        fs::remove_dir(d.join(SNAPSHOT)).unwrap();
        fs::create_dir_all(d.join(JOURNAL)).unwrap();
        assert!(load(&d).unwrap_err().contains("could not be read"));
        haetty_testkit::remove_dir_all(&d);
    }

    #[test]
    fn each_new_damage_is_kept_under_its_own_name_and_a_repeated_load_keeps_no_extra_copy() {
        let d = dir("bad-names");
        for (n, text) in ["{\"format\":1", "{\"format\":1,\"seq\":"].iter().enumerate() {
            fs::write(d.join(SNAPSHOT), text).unwrap();
            let (_, _, notes) = load(&d).unwrap();
            let kept = if n == 0 { SNAPSHOT_BAD.to_string() } else { format!("{SNAPSHOT_BAD}.{n}") };
            assert!(notes[0].contains(&kept), "{notes:?}");
            assert_eq!(fs::read_to_string(d.join(&kept)).unwrap(), *text);
        }
        append(&d, 1, &give(1)).unwrap();
        fs::write(d.join(JOURNAL), format!("garbage\n{}\n", encode_op(2, &give(2)))).unwrap();
        for _ in 0..3 {
            load(&d).unwrap();
        }
        fs::write(d.join(JOURNAL), format!("other garbage\n{}\n", encode_op(2, &give(2)))).unwrap();
        load(&d).unwrap();
        let mut names: Vec<String> = fs::read_dir(&d)
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .filter(|n| n.starts_with(JOURNAL_BAD))
            .collect();
        names.sort();
        assert_eq!(names, vec![JOURNAL_BAD.to_string(), format!("{JOURNAL_BAD}.1")]);
        assert!(fs::read_to_string(d.join(JOURNAL_BAD)).unwrap().starts_with("garbage"));
        haetty_testkit::remove_dir_all(&d);
    }

    #[test]
    fn specs_that_the_queue_accepts_read_back_the_same_from_journal_and_snapshot() {
        let d = dir("odd-specs");
        let person = crate::model::Actor::person();
        let mut live = State::default();
        let mut odd = Spec::new("odd");
        odd.base = Base::Branch("feature/a@b".into());
        odd.host = Host::Named("dirac.lab-2_x".into());
        for spec in [Spec::new("one"), odd] {
            let op =
                Op::Add { id: ItemId(live.next_id + 1), spec, by: "person".into(), grade: Grade::Person, at_ms: 1 };
            crate::queue::check(&person, &live, &op).unwrap();
            append(&d, live.seq + 1, &op).unwrap();
            crate::queue::apply(&mut live, &op).unwrap();
        }
        let (mut back, ops, notes) = load(&d).unwrap();
        assert!(notes.is_empty(), "{notes:?}");
        assert!(crate::queue::replay(&mut back, &ops).is_empty());
        assert_eq!(back, live);
        compact(&d, &live).unwrap();
        assert_eq!(load(&d).unwrap(), (live, Vec::new(), Vec::new()));
        haetty_testkit::remove_dir_all(&d);
    }

    fn without(mut j: Json, keys: &[&str]) -> Json {
        if let Json::Obj(members) = &mut j {
            members.retain(|(k, _)| !keys.contains(&k.as_str()));
        }
        j
    }

    #[test]
    fn a_snapshot_written_before_approval_and_holds_reads_as_approved_and_not_held() {
        let mut st = rich_state();
        let mut j = encode_state(&st);
        if let Some(Json::Arr(items)) = j.get("items").cloned() {
            let old: Vec<Json> = items.into_iter().map(|i| without(i, &["approved", "held"])).collect();
            j.set("items", Json::Arr(old));
        }
        for item in &mut st.items {
            item.approved = true;
            item.held = None;
        }
        assert_eq!(decode_state(&j).unwrap(), st);
    }

    #[test]
    fn a_requeue_line_written_before_the_attempt_limit_reads_as_no_limit() {
        let j = without(encode_op(4, &Op::Requeue { id: ItemId(2), max_attempts: 3, at_ms: 9 }), &["max_attempts"]);
        assert_eq!(decode_op(&j).unwrap(), (4, Op::Requeue { id: ItemId(2), max_attempts: u32::MAX, at_ms: 9 }));
    }

    #[test]
    fn the_new_members_are_written_as_words_and_a_bad_one_is_refused_with_its_name() {
        let j = encode_state(&rich_state());
        let items = j.get("items").and_then(Json::arr).unwrap();
        assert_eq!(items[7].get("held").and_then(Json::str), Some("person"));
        assert_eq!(items[3].get("held").and_then(Json::str), Some("plan"));
        assert_eq!(items[2].get("approved"), Some(&Json::Bool(false)));
        assert_eq!(items[16].get("status").and_then(Json::str), Some("skipped"));
        assert_eq!(items[13].get("status").and_then(Json::str), Some("gave_up"));
        let mut bad = items[0].clone();
        bad.set("held", s("boss"));
        assert_eq!(decode_item(&bad, FORMAT).unwrap_err(), "held \"boss\" is not known");
        let mut bad = items[0].clone();
        bad.set("approved", s("yes"));
        assert_eq!(decode_item(&bad, FORMAT).unwrap_err(), "approved is not true or false");
        let hold = encode_op(1, &Op::Hold { id: ItemId(1), grade: Grade::Person, at_ms: 2 });
        assert_eq!(hold.to_string(), r#"{"seq":1,"op":"hold","id":"q1","grade":"person","at_ms":2}"#);
    }

    #[test]
    fn an_approve_line_round_trips_with_and_without_seen_and_an_old_line_reads_as_seen_none() {
        let seen = Op::Approve { id: ItemId(2), seen: Some(3), at_ms: 9 };
        let text = encode_op(5, &seen).to_string();
        assert_eq!(text, r#"{"seq":5,"op":"approve","id":"q2","seen":3,"at_ms":9}"#);
        assert_eq!(decode_op(&Json::parse(&text).unwrap()).unwrap(), (5, seen));
        let unseen = Op::Approve { id: ItemId(2), seen: None, at_ms: 9 };
        let text = encode_op(6, &unseen).to_string();
        assert_eq!(text, r#"{"seq":6,"op":"approve","id":"q2","at_ms":9}"#);
        assert_eq!(decode_op(&Json::parse(&text).unwrap()).unwrap(), (6, unseen.clone()));
        let old = Json::parse(r#"{"seq":7,"op":"approve","id":"q2","at_ms":9}"#).unwrap();
        assert_eq!(decode_op(&old).unwrap(), (7, unseen));
    }

    #[test]
    fn a_snapshot_keeps_the_version_and_one_in_format_1_reads_as_version_one() {
        let mut st = rich_state();
        let j = encode_state(&st);
        let items = j.get("items").and_then(Json::arr).unwrap();
        assert_eq!(items[2].get("version").and_then(Json::num), Some(22.0));
        assert_eq!(decode_state(&j).unwrap(), st);
        let mut unversioned = j.clone();
        if let Some(Json::Arr(items)) = j.get("items").cloned() {
            unversioned.set("items", Json::Arr(items.into_iter().map(|i| without(i, &["version"])).collect()));
        }
        assert_eq!(decode_state(&unversioned).unwrap_err(), "items[0]: missing version");
        let mut old = unversioned.clone();
        old.set("format", num(1));
        for item in &mut st.items {
            item.version = 1;
        }
        assert_eq!(decode_state(&old).unwrap(), st);
    }

    #[test]
    fn a_format_1_snapshot_loads_and_counts_as_not_current_while_this_format_does() {
        let d = dir("snapshot-format-1");
        assert!(!read(&d).unwrap().current, "no snapshot is not current");
        let st = rich_state();
        let mut j = encode_state(&st);
        j.set("format", num(1));
        fs::write(d.join(SNAPSHOT), j.to_string()).unwrap();
        let loaded = read(&d).unwrap();
        assert!(!loaded.current);
        assert_eq!(loaded.state, st);
        assert!(loaded.notes.is_empty(), "{:?}", loaded.notes);
        compact(&d, &st).unwrap();
        let loaded = read(&d).unwrap();
        assert!(loaded.current);
        assert_eq!(loaded.state, st);
        haetty_testkit::remove_dir_all(&d);
    }

    #[test]
    fn a_bad_version_or_seen_is_refused_with_its_name() {
        let j = encode_state(&rich_state());
        let item = &j.get("items").and_then(Json::arr).unwrap()[0];
        let mut bad = item.clone();
        bad.set("version", s("2"));
        assert_eq!(decode_item(&bad, FORMAT).unwrap_err(), "version is not a number");
        assert_eq!(decode_item(&bad, 1).unwrap_err(), "version is not a number");
        bad.set("version", Json::Num(1.5));
        assert_eq!(decode_item(&bad, FORMAT).unwrap_err(), "version is not a whole number from 0 to 2^53");
        let mut op = encode_op(1, &Op::Approve { id: ItemId(1), seen: Some(1), at_ms: 2 });
        op.set("seen", s("1"));
        assert_eq!(decode_op(&op).unwrap_err(), "seen is not a number");
        op.set("seen", Json::Num(-1.0));
        assert_eq!(decode_op(&op).unwrap_err(), "seen is not a whole number from 0 to 2^53");
    }
}
