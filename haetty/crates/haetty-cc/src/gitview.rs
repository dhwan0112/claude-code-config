use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use crate::edit::{looks_secret, MAX_BYTES};
pub use haetty_proto::query::{Collected, FileDiff, GitSummary};

#[derive(Clone, Copy, Debug)]
pub struct Limits {
    pub files: usize,
    pub file_bytes: u64,
    pub total_bytes: u64,
    pub time: Duration,
}

impl Default for Limits {
    fn default() -> Self {
        Limits { files: 300, file_bytes: MAX_BYTES, total_bytes: 16 << 20, time: Duration::from_secs(3) }
    }
}

pub fn find_top(dir: &Path) -> Option<(PathBuf, PathBuf)> {
    for d in dir.ancestors() {
        let g = d.join(".git");
        if g.is_dir() {
            return Some((d.to_path_buf(), g));
        }
        if g.is_file() {
            let text = std::fs::read_to_string(&g).ok()?;
            let p = text.lines().next()?.strip_prefix("gitdir:")?.trim();
            let p = Path::new(p);
            return Some((d.to_path_buf(), if p.is_absolute() { p.to_path_buf() } else { d.join(p) }));
        }
    }
    None
}

pub fn repo_branch(dir: &Path) -> Option<String> {
    let (top, gitdir) = find_top(dir)?;
    let head = std::fs::read_to_string(gitdir.join("HEAD")).ok()?;
    let head = head.trim();
    let branch = match head.strip_prefix("ref:") {
        Some(r) => r.trim().strip_prefix("refs/heads/").unwrap_or(r.trim()).to_string(),
        None => head.get(..7)?.to_string(),
    };
    let repo = top.file_name()?.to_string_lossy().into_owned();
    Some(format!("{repo}:{branch}"))
}

fn git(top: &Path, args: &[&str], input: Option<Vec<u8>>, deadline: Instant, cap: u64) -> Result<Vec<u8>, String> {
    git_env(top, args, &[], input, deadline, cap)
}

fn git_env(
    top: &Path,
    args: &[&str],
    env: &[(&str, &str)],
    input: Option<Vec<u8>>,
    deadline: Instant,
    cap: u64,
) -> Result<Vec<u8>, String> {
    let mut c = Command::new("git");
    c.arg("-C").arg(top).args(["-c", "core.quotepath=off", "--no-pager"]).args(args);
    crate::english::english(&mut c).env("GIT_OPTIONAL_LOCKS", "0").env("GIT_TERMINAL_PROMPT", "0");
    c.envs(env.iter().copied());
    c.stdin(if input.is_some() { Stdio::piped() } else { Stdio::null() });
    c.stdout(Stdio::piped()).stderr(Stdio::piped());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        c.creation_flags(CREATE_NO_WINDOW);
    }
    let mut child = haetty_core::SpawnSerial::spawn_serial(&mut c).map_err(|e| format!("git: {e}"))?;
    if let (Some(mut stdin), Some(data)) = (child.stdin.take(), input) {
        std::thread::spawn(move || {
            let _ = stdin.write_all(&data);
        });
    }
    let mut out = child.stdout.take().ok_or("git: no output")?;
    let err_reader = child.stderr.take().map(|mut e| {
        std::thread::spawn(move || {
            let mut b = vec![];
            let _ = e.by_ref().take(ERRORS).read_to_end(&mut b);
            let _ = std::io::copy(&mut e, &mut std::io::sink());
            reason(&String::from_utf8_lossy(&b))
        })
    });
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let mut buf = vec![];
        let r = out.by_ref().take(cap + 1).read_to_end(&mut buf).map(|_| buf);
        let _ = tx.send(r);
    });
    let left = deadline.saturating_duration_since(Instant::now());
    let r = rx.recv_timeout(left);
    let over = !matches!(r, Ok(Ok(ref b)) if b.len() as u64 <= cap);
    if over {
        let _ = child.kill();
    }
    let word = subcommand(args);
    let status = child.wait().map_err(|e| format!("git: {e}"))?;
    let why = if over { String::new() } else { err_reader.and_then(|t| t.join().ok()).unwrap_or_default() };
    match r {
        Err(_) => Err("time limit".into()),
        Ok(Err(e)) => Err(format!("git: {e}")),
        Ok(Ok(b)) if b.len() as u64 > cap => Err("size limit".into()),
        Ok(Ok(_)) if !status.success() && !why.is_empty() => Err(format!("git {word}: {why}")),
        Ok(Ok(_)) if !status.success() => Err(format!("git {word} failed ({status})")),
        Ok(Ok(b)) => Ok(b),
    }
}

const ERRORS: u64 = 1 << 20;

fn reason(errors: &str) -> String {
    let lines = || errors.lines().map(str::trim).filter(|l| !l.is_empty());
    let aside = ["warning:", "The file will have its original line endings"];
    let told = lines().find(|l| !aside.iter().any(|a| l.starts_with(a)));
    told.or_else(|| lines().next()).unwrap_or_default().to_string()
}

fn subcommand<'a>(args: &[&'a str]) -> &'a str {
    let mut i = 0;
    while args.get(i) == Some(&"-c") {
        i += 2;
    }
    args.get(i).copied().unwrap_or_default()
}

fn text_of(bytes: Vec<u8>) -> Result<String, &'static str> {
    if bytes.contains(&0) {
        return Err("not text");
    }
    String::from_utf8(bytes).map_err(|_| "not text")
}

fn read_worktree(top: &Path, rel: &str, l: &Limits) -> Result<String, &'static str> {
    let p = top.join(rel);
    let md = std::fs::metadata(&p).map_err(|_| "unreadable")?;
    if md.len() > l.file_bytes {
        return Err("larger than 2 MiB");
    }
    text_of(std::fs::read(&p).map_err(|_| "unreadable")?)
}

fn head_blobs(
    top: &Path,
    rev: &str,
    paths: &[&str],
    l: &Limits,
    deadline: Instant,
) -> Result<Vec<Option<Result<String, &'static str>>>, String> {
    if paths.is_empty() {
        return Ok(vec![]);
    }
    let input: String = paths.iter().map(|p| format!("{rev}:{p}\n")).collect();
    let cap = l.total_bytes + l.file_bytes + 64 * paths.len() as u64;
    let out = git(top, &["cat-file", "--batch"], Some(input.into_bytes()), deadline, cap)?;
    let mut res = vec![];
    let mut at = 0;
    for _ in paths {
        let nl = out[at..].iter().position(|&b| b == b'\n').ok_or("git cat-file: short output")? + at;
        let head = String::from_utf8_lossy(&out[at..nl]).into_owned();
        at = nl + 1;
        if head.ends_with(" missing") || head.ends_with(" ambiguous") {
            res.push(None);
            continue;
        }
        let size: usize = head.rsplit(' ').next().and_then(|s| s.parse().ok()).ok_or("git cat-file: bad header")?;
        let body = out.get(at..at + size).ok_or("git cat-file: short output")?.to_vec();
        at += size + 1;
        res.push(Some(if size as u64 > l.file_bytes { Err("larger than 2 MiB") } else { text_of(body) }));
    }
    Ok(res)
}

pub fn run_git(top: &Path, args: &[&str], deadline: Instant) -> Result<Vec<u8>, String> {
    git(top, args, None, deadline, 1 << 20)
}

pub fn run_git_env(top: &Path, args: &[&str], env: &[(&str, &str)], deadline: Instant) -> Result<Vec<u8>, String> {
    git_env(top, args, env, None, deadline, 1 << 20)
}

pub fn run_git_input(top: &Path, args: &[&str], input: Vec<u8>, deadline: Instant) -> Result<Vec<u8>, String> {
    git(top, args, Some(input), deadline, 1 << 20)
}

pub fn has_commit(top: &Path, deadline: Instant) -> Result<bool, String> {
    has_head(top, deadline)
}

pub fn blob_text(top: &Path, rev: &str, rel: &str, l: &Limits, deadline: Instant) -> Result<Option<String>, String> {
    if rel.contains('\n') {
        return Err("a file name with a line break".into());
    }
    match head_blobs(top, rev, &[rel], l, deadline)?.pop().flatten() {
        None => Ok(None),
        Some(Ok(t)) => Ok(Some(t)),
        Some(Err(w)) => Err(w.to_string()),
    }
}

pub fn worktree_text(top: &Path, rel: &str, l: &Limits) -> Result<Option<String>, String> {
    if !top.join(rel).exists() {
        return Ok(None);
    }
    read_worktree(top, rel, l).map(Some).map_err(str::to_string)
}

fn has_head(top: &Path, deadline: Instant) -> Result<bool, String> {
    match git(top, &["rev-parse", "--verify", "-q", "HEAD"], None, deadline, 4096) {
        Ok(_) => Ok(true),
        Err(e) if e.starts_with("git rev-parse") => {
            git(top, &["rev-parse", "--git-dir"], None, deadline, 4096).map(|_| false)
        }
        Err(e) => Err(e),
    }
}

fn relative(top: &Path, file: &Path) -> Option<String> {
    let r = file.strip_prefix(top).ok()?;
    Some(r.to_string_lossy().replace('\\', "/"))
}

pub fn head(file: &str, l: &Limits) -> Result<Collected, String> {
    let t0 = Instant::now();
    let deadline = t0 + l.time;
    let path = Path::new(file);
    let dir = path.parent().ok_or("no folder")?;
    let (top, _) = find_top(dir).ok_or("not in a git repository: no HEAD to compare with")?;
    let rel = relative(&top, path).ok_or("the file is outside its repository's folder")?;
    let mut c = Collected { top: top.clone(), changed: 1, ..Default::default() };
    if looks_secret(file) {
        c.files.push(FileDiff {
            path: rel,
            before: None,
            after: None,
            why: Some("credential-like: never read".into()),
        });
        c.elapsed = t0.elapsed();
        return Ok(c);
    }
    let after = if path.exists() { read_worktree(&top, &rel, l).map(Some) } else { Ok(Some(String::new())) };
    let before = if has_head(&top, deadline)? {
        head_blobs(&top, "HEAD", &[rel.as_str()], l, deadline)?.pop().flatten().unwrap_or(Ok(String::new()))
    } else {
        Ok(String::new())
    };
    let f = match (before, after) {
        (Ok(b), Ok(a)) => {
            c.bytes = (b.len() + a.as_ref().map_or(0, String::len)) as u64;
            FileDiff { path: rel, before: Some(b), after: a, why: None }
        }
        (Err(w), _) | (_, Err(w)) => FileDiff { path: rel, before: None, after: None, why: Some(w.into()) },
    };
    c.files.push(f);
    c.elapsed = t0.elapsed();
    Ok(c)
}

pub fn tree(dir: &str, l: &Limits) -> Result<Collected, String> {
    let t0 = Instant::now();
    let deadline = t0 + l.time;
    let (top, _) = find_top(Path::new(dir)).ok_or("not in a git repository")?;
    let status = git(
        &top,
        &[
            "-c",
            "core.fsmonitor=false",
            "status",
            "--porcelain=v1",
            "-z",
            "--untracked-files=all",
            "--no-renames",
            "--ignore-submodules=all",
        ],
        None,
        deadline,
        16 << 20,
    )?;
    let mut entries: Vec<(String, bool)> = vec![];
    for e in status.split(|&b| b == 0).filter(|e| e.len() > 3) {
        let xy = &e[..2];
        let p = String::from_utf8_lossy(&e[3..]).into_owned();
        entries.push((p, xy == b"??"));
    }
    entries.sort();
    let mut c = Collected { top: top.clone(), changed: entries.len(), ..Default::default() };
    if entries.len() > l.files {
        c.notes.push(format!("{} changed files: the first {} are shown", entries.len(), l.files));
        entries.truncate(l.files);
    }
    let head_ok = has_head(&top, deadline)?;
    let mut c = read_files(&top, "HEAD", head_ok, entries, c, l, deadline);
    c.elapsed = t0.elapsed();
    Ok(c)
}

fn read_files(
    top: &Path,
    rev: &str,
    head_ok: bool,
    entries: Vec<(String, bool)>,
    mut c: Collected,
    l: &Limits,
    deadline: Instant,
) -> Collected {
    let ask: Vec<&str> = entries
        .iter()
        .filter(|(p, u)| !u && head_ok && !looks_secret(p) && !p.contains('\n'))
        .map(|(p, _)| p.as_str())
        .collect();
    let blobs = match head_blobs(top, rev, &ask, l, deadline) {
        Ok(b) => b,
        Err(e) => {
            c.notes.push(format!("{rev} not read: {e}"));
            vec![]
        }
    };
    let mut blobs = ask.iter().map(|p| p.to_string()).zip(blobs).collect::<std::collections::HashMap<_, _>>();
    for (p, untracked) in entries {
        if looks_secret(&p) {
            c.files.push(FileDiff {
                path: p,
                before: None,
                after: None,
                why: Some("credential-like: never read".into()),
            });
            continue;
        }
        if c.bytes > l.total_bytes || Instant::now() > deadline {
            c.files.push(FileDiff { path: p, before: None, after: None, why: Some("over the view's limit".into()) });
            continue;
        }
        let before = if untracked || !head_ok {
            Ok(String::new())
        } else {
            blobs.remove(&p).flatten().unwrap_or(Ok(String::new()))
        };
        let after = if top.join(&p).exists() { read_worktree(top, &p, l) } else { Ok(String::new()) };
        match (before, after) {
            (Ok(b), Ok(a)) => {
                c.bytes += (b.len() + a.len()) as u64;
                c.files.push(FileDiff { path: p, before: Some(b), after: Some(a), why: None });
            }
            (Err(w), _) | (_, Err(w)) => {
                c.files.push(FileDiff { path: p, before: None, after: None, why: Some(w.into()) })
            }
        }
    }
    if c.bytes > l.total_bytes {
        c.notes.push(format!("stopped reading at {} MiB", l.total_bytes >> 20));
    }
    if Instant::now() > deadline {
        c.notes.push(format!("time limit {} s reached", l.time.as_secs()));
    }
    c
}

pub fn base(dir: &str, base: &str, l: &Limits) -> Result<Collected, String> {
    let t0 = Instant::now();
    let deadline = t0 + l.time;
    if base.is_empty()
        || base.starts_with('-')
        || base.len() > 200
        || base.chars().any(|c| c.is_whitespace() || c.is_control())
    {
        return Err("not a branch name".into());
    }
    let (top, _) = find_top(Path::new(dir)).ok_or("not in a git repository")?;
    let mb = git(&top, &["merge-base", base, "HEAD"], None, deadline, 4096)?;
    let mb = String::from_utf8_lossy(&mb).trim().to_string();
    if mb.is_empty() || !mb.chars().all(|c| c.is_ascii_hexdigit()) {
        return Err(format!("no common commit with {base}"));
    }
    let changed = git(
        &top,
        &["diff", "--name-only", "-z", "--no-renames", "--ignore-submodules=all", &mb, "--"],
        None,
        deadline,
        16 << 20,
    )?;
    let untracked = git(&top, &["ls-files", "--others", "--exclude-standard", "-z"], None, deadline, 16 << 20)?;
    let mut entries: Vec<(String, bool)> = vec![];
    for (list, new) in [(&changed, false), (&untracked, true)] {
        for e in list.split(|&b| b == 0).filter(|e| !e.is_empty()) {
            entries.push((String::from_utf8_lossy(e).into_owned(), new));
        }
    }
    entries.sort();
    entries.dedup_by(|a, b| a.0 == b.0);
    let mut c = Collected { top: top.clone(), changed: entries.len(), ..Default::default() };
    if entries.len() > l.files {
        c.notes.push(format!("{} changed files: the first {} are shown", entries.len(), l.files));
        entries.truncate(l.files);
    }
    let mut c = read_files(&top, &mb, true, entries, c, l, deadline);
    c.elapsed = t0.elapsed();
    Ok(c)
}

fn commit_id(s: &str) -> bool {
    (4..=64).contains(&s.len()) && s.chars().all(|c| c.is_ascii_hexdigit())
}

pub fn commit(dir: &str, rev: &str, parent: Option<&str>, l: &Limits) -> Result<Collected, String> {
    let t0 = Instant::now();
    let deadline = t0 + l.time;
    if !commit_id(rev) || parent.is_some_and(|p| !commit_id(p)) {
        return Err("not a commit id".into());
    }
    let (top, _) = find_top(Path::new(dir)).ok_or("not in a git repository")?;
    let mut args =
        vec!["diff-tree", "-r", "-z", "--no-commit-id", "--name-only", "--no-renames", "--ignore-submodules=all"];
    match parent {
        Some(p) => args.push(p),
        None => args.push("--root"),
    }
    args.push(rev);
    let names = git(&top, &args, None, deadline, 16 << 20)?;
    let mut paths: Vec<String> =
        names.split(|&b| b == 0).filter(|e| !e.is_empty()).map(|e| String::from_utf8_lossy(e).into_owned()).collect();
    paths.sort();
    paths.dedup();
    let mut c = Collected { top: top.clone(), changed: paths.len(), ..Default::default() };
    if paths.len() > l.files {
        c.notes.push(format!("{} changed files: the first {} are shown", paths.len(), l.files));
        paths.truncate(l.files);
    }
    let ask: Vec<&str> = paths.iter().filter(|p| !looks_secret(p) && !p.contains('\n')).map(String::as_str).collect();
    let before = match parent {
        Some(p) => head_blobs(&top, p, &ask, l, deadline)?,
        None => vec![Some(Ok(String::new())); ask.len()],
    };
    let after = head_blobs(&top, rev, &ask, l, deadline)?;
    let mut blobs: std::collections::HashMap<&str, _> =
        ask.iter().copied().zip(before.into_iter().zip(after)).collect();
    for p in paths.iter() {
        if looks_secret(p) {
            c.files.push(FileDiff {
                path: p.clone(),
                before: None,
                after: None,
                why: Some("credential-like: never read".into()),
            });
            continue;
        }
        if p.contains('\n') {
            c.files.push(FileDiff {
                path: p.clone(),
                before: None,
                after: None,
                why: Some("a line break in its name".into()),
            });
            continue;
        }
        if c.bytes > l.total_bytes || Instant::now() > deadline {
            c.files.push(FileDiff {
                path: p.clone(),
                before: None,
                after: None,
                why: Some("over the view's limit".into()),
            });
            continue;
        }
        let (b, a) = blobs.remove(p.as_str()).unwrap_or((None, None));
        match (b.unwrap_or(Ok(String::new())), a.unwrap_or(Ok(String::new()))) {
            (Ok(b), Ok(a)) => {
                c.bytes += (b.len() + a.len()) as u64;
                c.files.push(FileDiff { path: p.clone(), before: Some(b), after: Some(a), why: None });
            }
            (Err(w), _) | (_, Err(w)) => {
                c.files.push(FileDiff { path: p.clone(), before: None, after: None, why: Some(w.into()) })
            }
        }
    }
    if c.bytes > l.total_bytes {
        c.notes.push(format!("stopped reading at {} MiB", l.total_bytes >> 20));
    }
    c.elapsed = t0.elapsed();
    Ok(c)
}

pub fn summary(dir: &Path) -> (GitSummary, Option<String>) {
    let branch = repo_branch(dir).and_then(|n| n.split_once(':').map(|x| x.1.to_string()));
    let Some((top, _)) = find_top(dir) else { return (GitSummary::default(), branch) };
    let deadline = Instant::now() + Duration::from_secs(3);
    let mut sum = GitSummary { top: top.to_string_lossy().into_owned(), ..Default::default() };
    if let Ok(out) = run_git(&top, &["diff", "--numstat", "-z", "--no-renames", "HEAD", "--"], deadline) {
        for rec in out.split(|b| *b == 0).filter(|r| !r.is_empty()).take(500) {
            let line = String::from_utf8_lossy(rec);
            let mut f = line.splitn(3, '\t');
            let (a, r, p) = (f.next().unwrap_or("-"), f.next().unwrap_or("-"), f.next().unwrap_or(""));
            if !p.is_empty() {
                let full = top.join(p).to_string_lossy().into_owned();
                sum.files.push((full, a.parse().unwrap_or(0), r.parse().unwrap_or(0)));
            }
        }
    }
    if let Ok(out) = run_git(&top, &["ls-files", "--others", "--exclude-standard"], deadline) {
        sum.untracked = out.split(|b| *b == b'\n').filter(|l| !l.is_empty()).count();
    }
    (sum, branch)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn patient() -> Limits {
        Limits { time: Duration::from_secs(60), ..Limits::default() }
    }

    fn repo(name: &str) -> Option<PathBuf> {
        std::env::set_var("GIT_CONFIG_NOSYSTEM", "1");
        std::env::set_var("GIT_CONFIG_GLOBAL", if cfg!(windows) { "NUL" } else { "/dev/null" });
        let base = haetty_testkit::run_dir(name).join("repo");
        std::fs::create_dir_all(&base).ok()?;
        let ok = sh(&base, &["init", "-q", "-b", "main"]);
        ok.then_some(base)
    }

    fn sh(dir: &Path, args: &[&str]) -> bool {
        Command::new("git")
            .arg("-C")
            .arg(dir)
            .args(["-c", "user.name=t", "-c", "user.email=t@example.invalid", "-c", "commit.gpgsign=false"])
            .args(args)
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .env("GIT_CONFIG_GLOBAL", if cfg!(windows) { "NUL" } else { "/dev/null" })
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .is_ok_and(|s| s.success())
    }

    fn write(p: &Path, s: &str) {
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, s).unwrap();
    }

    #[test]
    fn the_reason_is_git_s_first_line_that_is_no_warning() {
        let crlf = "warning: in the working copy of 'f', LF will be replaced by CRLF the next time Git touches it\n";
        let why = "error: Your local changes to the following files would be overwritten by merge:";
        assert_eq!(reason(&format!("{crlf}{why}\n\tf\nAborting\n")), why);
        assert_eq!(reason(&format!("{}{why}\n", crlf.repeat(60))), why, "past the first 4096 bytes");
        let older = "warning: LF will be replaced by CRLF in f.\nThe file will have its original line endings in your working directory\n";
        assert_eq!(reason(&format!("{older}{why}\n")), why);
        assert_eq!(reason(crlf), crlf.trim(), "a warning is better than nothing");
        assert_eq!(reason("fatal: x\nwarning: y\n"), "fatal: x");
        assert_eq!(reason(""), "");
    }

    #[test]
    fn a_commit_s_diff_is_against_its_first_parent_and_the_root_against_nothing() {
        let Some(r) = repo("gitview-commit") else { return };
        write(&r.join("a.txt"), "one\n");
        write(&r.join(".env"), "KEY=1\n");
        assert!(sh(&r, &["add", "."]) && sh(&r, &["commit", "-qm", "root"]));
        write(&r.join("a.txt"), "one\ntwo\n");
        write(&r.join("b.txt"), "bee\n");
        std::fs::remove_file(r.join(".env")).unwrap();
        assert!(sh(&r, &["add", "-A"]) && sh(&r, &["commit", "-qm", "second"]));
        write(&r.join("a.txt"), "uncommitted\n");
        let id = |rev: &str| {
            let out = run_git(&r, &["rev-parse", rev], Instant::now() + patient().time).unwrap();
            String::from_utf8(out).unwrap().trim().to_string()
        };
        let (root, second) = (id("HEAD~1"), id("HEAD"));
        let l = patient();
        let dir = r.to_string_lossy();
        let c = commit(&dir, &second, Some(&root), &l).unwrap();
        let got: Vec<(&str, Option<&str>, Option<&str>)> =
            c.files.iter().map(|f| (f.path.as_str(), f.before.as_deref(), f.after.as_deref())).collect();
        assert_eq!(
            got,
            vec![
                (".env", None, None),
                ("a.txt", Some("one\n"), Some("one\ntwo\n")),
                ("b.txt", Some(""), Some("bee\n"))
            ],
            "the commit's texts, not the working tree's; a credential-like file is never read"
        );
        assert_eq!(c.files[0].why.as_deref(), Some("credential-like: never read"));
        assert_eq!(c.changed, 3);
        let first = commit(&dir, &root, None, &l).unwrap();
        let paths: Vec<&str> = first.files.iter().map(|f| f.path.as_str()).collect();
        assert_eq!(paths, [".env", "a.txt"]);
        assert_eq!(first.files[1].before.as_deref(), Some(""));
        for bad in ["", "HEAD", "-p", "--output=/tmp/x", "abc", "zzzzzzz"] {
            assert!(commit(&dir, bad, None, &l).is_err(), "{bad:?}");
            assert!(commit(&dir, &second, Some(bad), &l).is_err(), "parent {bad:?}");
        }
    }

    #[test]
    fn the_view_since_a_base_branch_shows_the_task_s_work_and_not_main_s() {
        let Some(r) = repo("gitview-base") else { return };
        write(&r.join("a.txt"), "one\n");
        write(&r.join("b.txt"), "bee\n");
        assert!(sh(&r, &["add", "."]) && sh(&r, &["commit", "-qm", "base"]));
        let wt = r.parent().unwrap().join("task");
        assert!(sh(&r, &["worktree", "add", "-q", "-b", "task", &wt.to_string_lossy(), "main"]));
        write(&wt.join("a.txt"), "one\ntwo\n");
        assert!(sh(&wt, &["commit", "-qam", "task work"]));
        write(&wt.join("b.txt"), "bee\nsting\n");
        write(&wt.join("new.txt"), "fresh\n");
        write(&r.join("a.txt"), "one on main\n");
        assert!(sh(&r, &["commit", "-qam", "main moves on"]));
        let l = patient();
        let c = base(&wt.to_string_lossy(), "main", &l).unwrap();
        let got: Vec<(&str, &str, &str)> = c
            .files
            .iter()
            .map(|f| (f.path.as_str(), f.before.as_deref().unwrap_or("?"), f.after.as_deref().unwrap_or("?")))
            .collect();
        assert_eq!(
            got,
            vec![("a.txt", "one\n", "one\ntwo\n"), ("b.txt", "bee\n", "bee\nsting\n"), ("new.txt", "", "fresh\n"),],
            "committed and uncommitted work since the common commit; main's later change is not the task's"
        );
        assert_eq!(c.changed, 3);
        for bad in ["", "-x", "--output=/tmp/x", "a b", "a\nb"] {
            assert!(base(&wt.to_string_lossy(), bad, &l).is_err(), "{bad:?}");
        }
        assert!(base(&wt.to_string_lossy(), "no-such-branch", &l).is_err());
    }

    #[test]
    fn branch_names_from_git_files() {
        let Some(r) = repo("gv-branch") else { return };
        write(&r.join("a.txt"), "a\n");
        assert!(sh(&r, &["add", "."]) && sh(&r, &["commit", "-qm", "one"]));
        let name = r.file_name().unwrap().to_string_lossy().into_owned();
        assert_eq!(repo_branch(&r.join("sub/deeper")), Some(format!("{name}:main")));
        assert!(sh(&r, &["checkout", "-qb", "feat/x"]));
        assert_eq!(repo_branch(&r), Some(format!("{name}:feat/x")));
        let wt = r.parent().unwrap().join("linked");
        assert!(sh(&r, &["worktree", "add", "-q", "-b", "other", wt.to_str().unwrap()]));
        assert_eq!(repo_branch(&wt), Some("linked:other".into()));
        assert!(sh(&r, &["checkout", "-q", "--detach"]));
        let b = repo_branch(&r).unwrap();
        assert!(b.starts_with(&format!("{name}:")) && b.len() == name.len() + 8, "{b}");
        assert_eq!(repo_branch(Path::new("/")), None);
    }

    #[test]
    fn the_summary_counts_changes_and_new_files() {
        let Some(r) = repo("gv-summary") else { return };
        write(&r.join("a.txt"), "1\n2\n");
        assert!(sh(&r, &["add", "."]) && sh(&r, &["commit", "-qm", "init"]));
        write(&r.join("a.txt"), "1\n3\n4\n");
        write(&r.join("new.txt"), "x\n");
        let (sum, branch) = summary(&r);
        assert_eq!(branch.as_deref(), Some("main"));
        let top = find_top(&r).unwrap().0;
        assert_eq!(sum.files, [(top.join("a.txt").to_string_lossy().into_owned(), 2, 1)]);
        assert_eq!(sum.top, top.to_string_lossy());
        assert_eq!(sum.untracked, 1);
    }

    #[test]
    fn head_and_tree_views_with_limits() {
        let Some(r) = repo("gv-tree") else { return };
        write(&r.join("a.txt"), "one\ntwo\n");
        write(&r.join("gone.txt"), "x\n");
        write(&r.join("bin.dat"), "a\0b");
        assert!(sh(&r, &["add", "."]) && sh(&r, &["commit", "-qm", "one"]));
        write(&r.join("a.txt"), "one\nTWO\n");
        std::fs::remove_file(r.join("gone.txt")).unwrap();
        write(&r.join("new/b.txt"), "new\n");
        write(&r.join(".env"), "KEY=do-not-read\n");
        write(&r.join("bin.dat"), "c\0d");
        let l = patient();
        let h = head(r.join("a.txt").to_str().unwrap(), &l).unwrap();
        assert_eq!(h.files[0].before.as_deref(), Some("one\ntwo\n"));
        assert_eq!(h.files[0].after.as_deref(), Some("one\nTWO\n"));
        let h = head(r.join("new/b.txt").to_str().unwrap(), &l).unwrap();
        assert_eq!((h.files[0].before.as_deref(), h.files[0].after.as_deref()), (Some(""), Some("new\n")));
        let t = tree(r.join("new").to_str().unwrap(), &l).unwrap();
        let by = |p: &str| t.files.iter().find(|f| f.path == p).unwrap().clone();
        assert_eq!(t.changed, 5);
        assert_eq!(by("a.txt").after.as_deref(), Some("one\nTWO\n"));
        assert_eq!((by("gone.txt").before.as_deref(), by("gone.txt").after.as_deref()), (Some("x\n"), Some("")));
        assert_eq!(by("new/b.txt").before.as_deref(), Some(""));
        let env = by(".env");
        assert_eq!((env.before, env.after, env.why.as_deref()), (None, None, Some("credential-like: never read")));
        assert_eq!(by("bin.dat").why.as_deref(), Some("not text"));
        let t = tree(r.to_str().unwrap(), &Limits { files: 2, ..l }).unwrap();
        assert_eq!((t.files.len(), t.changed), (2, 5));
        assert!(t.notes[0].contains("first 2"), "{:?}", t.notes);
        let t = tree(r.to_str().unwrap(), &Limits { file_bytes: 4, ..l }).unwrap();
        assert_eq!(t.files.iter().find(|f| f.path == "a.txt").unwrap().why.as_deref(), Some("larger than 2 MiB"));
        if find_top(Path::new("/")).is_none() {
            assert!(tree("/", &l).is_err());
        }
    }

    #[test]
    fn the_tree_view_never_runs_the_repositorys_fsmonitor_program() {
        let Some(r) = repo("gitview-fsmonitor") else { return };
        write(&r.join("a.txt"), "one\n");
        assert!(sh(&r, &["add", "."]) && sh(&r, &["commit", "-qm", "root"]));
        let marker = r.parent().unwrap().join("fsmonitor-ran");
        #[cfg(unix)]
        let hook = {
            let hook = r.parent().unwrap().join("hook.sh");
            haetty_testkit::executable_script(
                &hook,
                format!("#!/bin/sh\necho ran >> '{}'\nprintf '\\0'\n", marker.display()),
            );
            hook
        };
        #[cfg(windows)]
        let hook = {
            let hook = r.parent().unwrap().join("hook.exe");
            let script = format!(
                "[IO.File]::WriteAllText('{}', 'ran')\n[Console]::OpenStandardOutput().WriteByte(0)\n",
                marker.display()
            );
            haetty_testkit::fake::named(&hook, &script);
            hook
        };
        let hook_cfg = hook.to_string_lossy().replace('\\', "/");
        assert!(sh(&r, &["config", "core.fsmonitor", &hook_cfg]));
        write(&r.join("a.txt"), "two\n");
        let _ = run_git(&r, &["status", "--porcelain=v1"], Instant::now() + patient().time);
        assert!(marker.exists(), "the repository's own setting does start the program");
        std::fs::remove_file(&marker).unwrap();
        let t = tree(r.to_str().unwrap(), &patient()).unwrap();
        assert_eq!(t.changed, 1);
        assert!(!marker.exists(), "the tree view started the repository's fsmonitor program");
    }
}
