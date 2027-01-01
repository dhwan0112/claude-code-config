use haetty_cc::json::Json;
use std::ffi::{OsStr, OsString};
use std::io::Read;
use std::path::Path;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tool {
    Gh,
    Glab,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Pulls,
    Issues,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Hub {
    pub tool: Tool,
    pub host: String,
    pub path: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Item {
    pub number: u64,
    pub title: String,
    pub author: String,
    pub branch: String,
    pub draft: bool,
    pub updated: String,
    pub url: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Fail {
    Missing(Tool),
    Login(Tool),
    Timeout(Tool, u64),
    Refused(String),
}

#[derive(Clone, Debug)]
pub struct Tools {
    pub gh: OsString,
    pub glab: OsString,
}

impl Default for Tools {
    fn default() -> Self {
        Tools { gh: "gh".into(), glab: "glab".into() }
    }
}

impl Tools {
    fn program(&self, tool: Tool) -> &OsStr {
        match tool {
            Tool::Gh => &self.gh,
            Tool::Glab => &self.glab,
        }
    }
}

impl Tool {
    pub fn program(self) -> &'static str {
        match self {
            Tool::Gh => "gh",
            Tool::Glab => "glab",
        }
    }

    pub fn hub(self) -> &'static str {
        match self {
            Tool::Gh => "GitHub",
            Tool::Glab => "GitLab",
        }
    }

    pub fn kind_word(self, k: Kind) -> &'static str {
        match (self, k) {
            (Tool::Gh, Kind::Pulls) => "pull requests",
            (Tool::Glab, Kind::Pulls) => "merge requests",
            (_, Kind::Issues) => "issues",
        }
    }
}

impl Hub {
    pub fn repo_arg(&self) -> String {
        format!("{}/{}", self.host, self.path)
    }

    pub fn hostname(&self) -> String {
        host_only(&self.host)
    }
}

fn host_only(host: &str) -> String {
    host.split(':').next().unwrap_or("").to_ascii_lowercase()
}

pub fn checkout_branch(tool: Tool, number: u64) -> String {
    match tool {
        Tool::Gh => format!("hub-pr-{number}"),
        Tool::Glab => format!("hub-mr-{number}"),
    }
}

const LIST_LIMIT: Duration = Duration::from_secs(20);
const CHECKOUT_LIMIT: Duration = Duration::from_secs(60);
const LIST_CAP: usize = 2 << 20;
const STDERR_CAP: usize = 4096;

fn clean(s: &str) -> String {
    s.chars().map(|c| if c.is_control() { ' ' } else { c }).collect()
}

fn without_scp_userinfo(url: &str) -> &str {
    let head_end = url.find('/').unwrap_or(url.len());
    match url[..head_end].rfind('@') {
        Some(i) => &url[i + 1..],
        None => url,
    }
}

fn strip_userinfo(url: &str) -> String {
    match url.split_once("://") {
        Some((scheme, rest)) => {
            let end = rest.find('/').unwrap_or(rest.len());
            let (auth, tail) = rest.split_at(end);
            let auth = auth.rsplit_once('@').map_or(auth, |(_, h)| h);
            format!("{scheme}://{auth}{tail}")
        }
        None => without_scp_userinfo(url).to_string(),
    }
}

pub fn parse_remote_urls(text: &str) -> Vec<String> {
    let mut out: Vec<String> = vec![];
    for line in text.lines() {
        let Some((_, rest)) = line.split_once('\t') else { continue };
        let Some(url) = rest.trim().strip_suffix("(fetch)") else { continue };
        let url = strip_userinfo(url.trim());
        if !url.is_empty() && !out.contains(&url) {
            out.push(url);
        }
    }
    out
}

fn split_url(url: &str) -> Option<(String, String)> {
    let (host, path) = match url.split_once("://") {
        Some((scheme, rest)) => {
            let scheme = scheme.to_ascii_lowercase();
            if !matches!(scheme.as_str(), "https" | "http" | "ssh") {
                return None;
            }
            let (auth, path) = rest.split_once('/')?;
            let auth = auth.rsplit_once('@').map_or(auth, |(_, h)| h);
            let host = if scheme == "ssh" { auth.split(':').next()? } else { auth };
            (host, path)
        }
        None => {
            let rest = without_scp_userinfo(url);
            let (left, path) = rest.split_once(':')?;
            if left.contains('/') {
                return None;
            }
            (left, path)
        }
    };
    let path = path.trim_matches('/');
    let path = path.strip_suffix(".git").unwrap_or(path).trim_matches('/');
    let mut host = host.to_ascii_lowercase();
    if host_only(&host).is_empty() || path.is_empty() {
        return None;
    }
    if host == "ssh.github.com" {
        host = "github.com".into();
    }
    Some((host, path.to_string()))
}

pub fn detect(urls: &[String], github_hosts: &[String], gitlab_hosts: &[String]) -> Vec<Hub> {
    let listed = |hosts: &[String], host: &str| hosts.iter().any(|h| h.trim().eq_ignore_ascii_case(host));
    let mut out: Vec<Hub> = vec![];
    for url in urls {
        let Some((host, path)) = split_url(url) else { continue };
        let name = host_only(&host);
        let tool = if name == "github.com" || listed(github_hosts, &name) {
            Tool::Gh
        } else if name == "gitlab.com" || listed(gitlab_hosts, &name) {
            Tool::Glab
        } else {
            continue;
        };
        let dup = out.iter().any(|h| h.tool == tool && h.host == host && h.path.eq_ignore_ascii_case(&path));
        if !dup {
            out.push(Hub { tool, host, path });
        }
    }
    out
}

pub fn remotes(top: &Path) -> Result<Vec<String>, String> {
    let out = haetty_cc::gitview::run_git(top, &["remote", "-v"], Instant::now() + Duration::from_secs(3))?;
    Ok(parse_remote_urls(&String::from_utf8_lossy(&out)))
}

pub fn list_args(hub: &Hub, kind: Kind) -> Vec<String> {
    let repo = hub.repo_arg();
    let v: Vec<&str> = match (hub.tool, kind) {
        (Tool::Gh, Kind::Pulls) => vec![
            "pr",
            "list",
            "-R",
            &repo,
            "--state",
            "open",
            "--limit",
            "30",
            "--json",
            "number,title,author,headRefName,isDraft,updatedAt,url",
        ],
        (Tool::Gh, Kind::Issues) => vec![
            "issue",
            "list",
            "-R",
            &repo,
            "--state",
            "open",
            "--limit",
            "30",
            "--json",
            "number,title,author,updatedAt,url",
        ],
        (Tool::Glab, Kind::Pulls) => vec!["mr", "list", "-R", &repo, "--per-page", "30", "--output", "json"],
        (Tool::Glab, Kind::Issues) => vec!["issue", "list", "-R", &repo, "--per-page", "30", "--output", "json"],
    };
    v.into_iter().map(String::from).collect()
}

pub fn checkout_args(hub: &Hub, number: u64) -> Vec<String> {
    let word = match hub.tool {
        Tool::Gh => "pr",
        Tool::Glab => "mr",
    };
    vec![
        word.into(),
        "checkout".into(),
        number.to_string(),
        "--branch".into(),
        checkout_branch(hub.tool, number),
        "-R".into(),
        hub.repo_arg(),
    ]
}

pub fn create_args(tool: Tool) -> Vec<String> {
    let word = match tool {
        Tool::Gh => "pr",
        Tool::Glab => "mr",
    };
    vec![word.into(), "create".into()]
}

pub const CLEARED_ENV: [&str; 5] = ["GH_HOST", "GH_REPO", "GITLAB_HOST", "GL_HOST", "GITLAB_URI"];

pub fn read_env() -> Vec<(&'static str, &'static str)> {
    vec![
        ("GIT_TERMINAL_PROMPT", "0"),
        ("GCM_INTERACTIVE", "never"),
        ("GH_PROMPT_DISABLED", "1"),
        ("GH_SPINNER_DISABLED", "1"),
        ("GH_NO_UPDATE_NOTIFIER", "1"),
        ("GH_NO_EXTENSION_UPDATE_NOTIFIER", "1"),
        ("NO_COLOR", "1"),
        ("CLICOLOR", "0"),
        ("GLAB_NO_PROMPT", "1"),
        ("GLAB_CHECK_UPDATE", "false"),
    ]
}

fn text_at(v: &Json, path: &[&str]) -> String {
    v.at(path).and_then(Json::str).map(clean).unwrap_or_default()
}

pub fn parse_list(tool: Tool, kind: Kind, text: &str) -> Result<Vec<Item>, String> {
    let root = Json::parse(text).map_err(|_| "unexpected answer".to_string())?;
    let rows = root.arr().ok_or_else(|| "unexpected answer".to_string())?;
    let (num_key, url_key, branch_key, draft_key, updated_key) = match tool {
        Tool::Gh => ("number", "url", "headRefName", "isDraft", "updatedAt"),
        Tool::Glab => ("iid", "web_url", "source_branch", "draft", "updated_at"),
    };
    let author_key = match tool {
        Tool::Gh => "login",
        Tool::Glab => "username",
    };
    let mut items = vec![];
    for row in rows {
        let number = match row.get(num_key).and_then(Json::num) {
            Some(n) if n.is_finite() && n >= 0.0 && n.fract() == 0.0 => n as u64,
            _ => continue,
        };
        let url = match row.get(url_key).and_then(Json::str) {
            Some(u) if !u.is_empty() => u.to_string(),
            _ => continue,
        };
        let pulls = kind == Kind::Pulls;
        items.push(Item {
            number,
            title: text_at(row, &["title"]),
            author: text_at(row, &["author", author_key]),
            branch: if pulls { text_at(row, &[branch_key]) } else { String::new() },
            draft: pulls && row.get(draft_key).and_then(Json::bool).unwrap_or(false),
            updated: text_at(row, &[updated_key]),
            url,
        });
    }
    Ok(items)
}

fn token_is(low: &str, want: &str) -> bool {
    low.split_whitespace().any(|t| t.trim_matches(|c: char| ":,;.()[]\"'".contains(c)) == want)
}

pub fn classify(tool: Tool, code: Option<i32>, line: &str) -> Fail {
    let low = line.to_lowercase();
    let login = (tool == Tool::Gh && code == Some(4))
        || token_is(&low, "401")
        || [
            "http 401",
            "401 unauthorized",
            "authentication required",
            "gh auth login",
            "glab auth login",
            "not logged",
        ]
        .iter()
        .any(|n| low.contains(n));
    if login {
        return Fail::Login(tool);
    }
    if line.is_empty() {
        return Fail::Refused(format!("`{}` failed", tool.program()));
    }
    if token_is(&low, "404") && low.contains("not found") {
        return Fail::Refused(format!("{line} (or it needs a login: run `{} auth login` in a tab)", tool.program()));
    }
    Fail::Refused(line.to_string())
}

struct Ran {
    ok: bool,
    code: Option<i32>,
    out: Vec<u8>,
    line: String,
}

enum RunErr {
    Missing,
    Start(String),
    Over,
}

#[derive(Clone, Copy)]
enum Keep {
    Cap(usize),
    Nothing,
}

const NOISE: [&str; 4] = ["From ", "remote:", " * ", " + "];
const ERROR_WORDS: [&str; 4] = ["error", "fatal:", "failed", "could not"];

fn failure_line(text: &str) -> String {
    let lines: Vec<&str> =
        text.lines().filter(|l| !l.trim().is_empty() && l.trim() != "ERROR" && !l.trim().starts_with('{')).collect();
    let flagged = lines.iter().rev().find(|l| {
        let low = l.trim().to_lowercase();
        ERROR_WORDS.iter().any(|w| low.starts_with(w))
    });
    let quiet = || lines.iter().rev().find(|l| !NOISE.iter().any(|n| l.starts_with(n)) && !l.starts_with(" - "));
    flagged.or_else(quiet).map(|l| clean(l.trim())).unwrap_or_default()
}

#[cfg(unix)]
struct Tree(u32);

#[cfg(unix)]
impl Tree {
    fn of(child: &std::process::Child) -> Tree {
        Tree(child.id())
    }

    fn end(&self) {
        let _ = Command::new("kill")
            .args(["-s", "KILL", "--"])
            .arg(format!("-{}", self.0))
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
    }
}

#[cfg(windows)]
pub(crate) struct Tree(Option<std::os::windows::io::OwnedHandle>);

#[cfg(windows)]
impl Tree {
    pub(crate) fn of(child: &std::process::Child) -> Tree {
        use std::os::windows::io::{AsRawHandle as _, FromRawHandle as _, OwnedHandle};
        use windows_sys::Win32::System::JobObjects::{AssignProcessToJobObject, CreateJobObjectW};
        // SAFETY: plain Win32 calls; the new job's handle is owned from its creation on and the child's is open while
        // the child is borrowed.
        unsafe {
            let job = CreateJobObjectW(std::ptr::null(), std::ptr::null());
            if job.is_null() {
                return Tree(None);
            }
            let job = OwnedHandle::from_raw_handle(job);
            let joined = AssignProcessToJobObject(job.as_raw_handle(), child.as_raw_handle()) != 0;
            Tree(joined.then_some(job))
        }
    }

    pub(crate) fn end(&self) {
        use std::os::windows::io::AsRawHandle as _;
        use windows_sys::Win32::System::JobObjects::TerminateJobObject;
        if let Some(job) = &self.0 {
            // SAFETY: the job's handle is open while self is.
            unsafe {
                TerminateJobObject(job.as_raw_handle(), 1);
            }
        }
    }
}

fn terminate(child: &mut std::process::Child, tree: &Tree) {
    tree.end();
    let _ = child.kill();
    let _ = child.wait();
}

fn run(program: &OsStr, args: &[String], top: &Path, limit: Duration, keep: Keep) -> Result<Ran, RunErr> {
    let end = Instant::now() + limit;
    let mut c = Command::new(program);
    c.args(args).current_dir(top).envs(read_env());
    for name in CLEARED_ENV {
        c.env_remove(name);
    }
    c.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        c.process_group(0);
    }
    let _ = crate::hosts::without_console_window(&mut c);
    let mut child = haetty_core::SpawnSerial::spawn_serial(&mut c).map_err(|e| {
        if e.kind() == std::io::ErrorKind::NotFound {
            RunErr::Missing
        } else {
            RunErr::Start(e.to_string())
        }
    })?;
    let tree = Tree::of(&child);
    let mut stdout = child.stdout.take().ok_or_else(|| RunErr::Start("no output".into()))?;
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let mut buf = vec![];
        let r = match keep {
            Keep::Cap(cap) => stdout.by_ref().take(cap as u64 + 1).read_to_end(&mut buf).map(|_| buf),
            Keep::Nothing => std::io::copy(&mut stdout, &mut std::io::sink()).map(|_| buf),
        };
        let _ = tx.send(r);
    });
    let (etx, erx) = std::sync::mpsc::channel();
    if let Some(mut stderr) = child.stderr.take() {
        std::thread::spawn(move || {
            let mut tail: Vec<u8> = vec![];
            let mut chunk = [0u8; 4096];
            while let Ok(n) = stderr.read(&mut chunk) {
                if n == 0 {
                    break;
                }
                tail.extend_from_slice(&chunk[..n]);
                if tail.len() > STDERR_CAP {
                    let excess = tail.len() - STDERR_CAP;
                    tail.drain(..excess);
                }
            }
            let _ = etx.send(failure_line(&String::from_utf8_lossy(&tail)));
        });
    }
    let got = rx.recv_timeout(end.saturating_duration_since(Instant::now()));
    let out = match got {
        Ok(Ok(b)) if matches!(keep, Keep::Nothing) || b.len() <= keep_cap(keep) => b,
        _ => {
            terminate(&mut child, &tree);
            return Err(RunErr::Over);
        }
    };
    let status = loop {
        match child.try_wait() {
            Ok(Some(s)) => break s,
            Ok(None) if Instant::now() >= end => {
                terminate(&mut child, &tree);
                return Err(RunErr::Over);
            }
            Ok(None) => std::thread::sleep(Duration::from_millis(5)),
            Err(e) => return Err(RunErr::Start(e.to_string())),
        }
    };
    let line = erx.recv_timeout(Duration::from_millis(500)).unwrap_or_default();
    Ok(Ran { ok: status.success(), code: status.code(), out, line })
}

fn keep_cap(keep: Keep) -> usize {
    match keep {
        Keep::Cap(n) => n,
        Keep::Nothing => usize::MAX,
    }
}

fn exec(tools: &Tools, top: &Path, tool: Tool, args: &[String], limit: Duration, keep: Keep) -> Result<Ran, Fail> {
    match run(tools.program(tool), args, top, limit, keep) {
        Ok(r) if r.ok => Ok(r),
        Ok(r) => Err(classify(tool, r.code, &r.line)),
        Err(RunErr::Missing) => Err(Fail::Missing(tool)),
        Err(RunErr::Over) => Err(Fail::Timeout(tool, limit.as_secs())),
        Err(RunErr::Start(s)) => Err(Fail::Refused(clean(&s))),
    }
}

fn list_in(tools: &Tools, top: &Path, hub: &Hub, kind: Kind, limit: Duration, cap: usize) -> Result<Vec<Item>, Fail> {
    let ran = exec(tools, top, hub.tool, &list_args(hub, kind), limit, Keep::Cap(cap))?;
    parse_list(hub.tool, kind, &String::from_utf8_lossy(&ran.out)).map_err(Fail::Refused)
}

pub fn list(tools: &Tools, top: &Path, hub: &Hub, kind: Kind) -> Result<Vec<Item>, Fail> {
    list_in(tools, top, hub, kind, LIST_LIMIT, LIST_CAP)
}

fn checkout_in(tools: &Tools, top: &Path, hub: &Hub, number: u64, limit: Duration) -> Result<(), Fail> {
    exec(tools, top, hub.tool, &checkout_args(hub, number), limit, Keep::Nothing).map(|_| ())
}

pub fn checkout(tools: &Tools, top: &Path, hub: &Hub, number: u64) -> Result<(), Fail> {
    checkout_in(tools, top, hub, number, CHECKOUT_LIMIT)
}

pub fn url_ok(url: &str, hub: &Hub) -> Result<(), String> {
    let rest = url.strip_prefix("https://").or_else(|| url.strip_prefix("http://"));
    let Some(r) = rest.filter(|r| !r.is_empty() && !url.chars().any(char::is_control)) else {
        return Err("not opened".into());
    };
    let end = r.find(['/', '?', '#']).unwrap_or(r.len());
    let auth = &r[..end];
    let auth = auth.rsplit_once('@').map_or(auth, |(_, h)| h);
    if host_only(auth) == hub.hostname() {
        Ok(())
    } else {
        Err("the link is not on this hub".into())
    }
}

pub fn missing_line(tool: Tool, kind: Kind) -> String {
    format!("`{}` is not installed: {} {} are not shown", tool.program(), tool.hub(), tool.kind_word(kind))
}

pub fn login_line(tool: Tool) -> String {
    format!("`{0}` needs a login: run `{0} auth login` in a tab", tool.program())
}

pub fn fail_line(f: &Fail, kind: Kind) -> String {
    match f {
        Fail::Missing(t) => missing_line(*t, kind),
        Fail::Login(t) => login_line(*t),
        Fail::Timeout(t, s) => format!("{} did not answer in {s} s", t.program()),
        Fail::Refused(s) => s.clone(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hub(tool: Tool, host: &str, path: &str) -> Hub {
        Hub { tool, host: host.into(), path: path.into() }
    }

    fn urls(v: &[&str]) -> Vec<String> {
        v.iter().map(|s| s.to_string()).collect()
    }

    fn hosts(urls_in: &[&str]) -> Vec<Hub> {
        detect(&urls(urls_in), &[], &[])
    }

    #[test]
    fn remote_lines_keep_fetch_urls_once_without_userinfo() {
        let text =
            "origin\thttps://u:secret@github.com/o/r.git (fetch)\norigin\thttps://u:secret@github.com/o/r.git (push)\n\
                    up\tgit@gitlab.com:g/s/p.git (fetch)\nup\tgit@gitlab.com:g/s/p.git (push)\nbad line\n";
        let got = parse_remote_urls(text);
        assert_eq!(got, urls(&["https://github.com/o/r.git", "gitlab.com:g/s/p.git"]));
        let found = detect(&got, &[], &[]);
        assert!(!format!("{got:?}{found:?}").contains("secret"));
    }

    #[test]
    fn userinfo_with_a_password_never_reaches_a_hub() {
        let found = hosts(&["https://u:secret@github.com/o/r.git"]);
        assert_eq!(found, vec![hub(Tool::Gh, "github.com", "o/r")]);
        assert!(!format!("{found:?}").contains("secret"));
        let parsed = parse_remote_urls("o\thttps://u:secret@github.com/o/r.git (fetch)\n");
        assert!(!format!("{parsed:?}").contains("secret"));
    }

    #[test]
    fn url_forms_are_recognised() {
        let gh = |p: &str| vec![hub(Tool::Gh, "github.com", p)];
        assert_eq!(hosts(&["https://github.com/o/r.git"]), gh("o/r"));
        assert_eq!(hosts(&["http://github.com/o/r"]), gh("o/r"));
        assert_eq!(hosts(&["ssh://git@github.com/o/r.git"]), gh("o/r"));
        assert_eq!(hosts(&["ssh://git@github.com:22/o/r.git"]), gh("o/r"));
        assert_eq!(hosts(&["git@github.com:o/r.git"]), gh("o/r"));
        assert_eq!(hosts(&["github.com:o/r"]), gh("o/r"));
        assert_eq!(hosts(&["https://GitHub.COM/o/r/"]), gh("o/r"));
        assert_eq!(hosts(&["https://github.com/o/r.git/"]), gh("o/r"));
    }

    #[test]
    fn gitlab_keeps_nested_groups() {
        let want = vec![hub(Tool::Glab, "gitlab.com", "grp/sub/proj")];
        assert_eq!(hosts(&["git@gitlab.com:grp/sub/proj.git"]), want);
        assert_eq!(hosts(&["https://gitlab.com/grp/sub/proj"]), want);
        assert_eq!(hosts(&["ssh://git@gitlab.com:2222/grp/sub/proj.git"]), want);
    }

    #[test]
    fn unknown_hosts_and_odd_urls_give_no_hub() {
        assert!(hosts(&[
            "https://example.org/o/r.git",
            "/srv/git/r.git",
            "../r",
            "git://github.com/o/r",
            "https://github.com/"
        ])
        .is_empty());
        assert!(hosts(&["file:///x/y.git", "C:\\repo", "github.com"]).is_empty());
    }

    #[test]
    fn extra_hosts_come_from_the_lists() {
        let u = urls(&["https://ghe.example.invalid/team/proj.git", "git@code.example.invalid:a/b.git"]);
        let got = detect(&u, &urls(&["GHE.example.invalid"]), &urls(&["code.example.invalid"]));
        assert_eq!(
            got,
            vec![hub(Tool::Gh, "ghe.example.invalid", "team/proj"), hub(Tool::Glab, "code.example.invalid", "a/b")]
        );
        assert!(detect(&u, &[], &[]).is_empty());
    }

    #[test]
    fn duplicates_count_once_and_both_hubs_appear() {
        let got = hosts(&[
            "https://github.com/o/r.git",
            "git@github.com:o/r.git",
            "https://GITHUB.com/o/r",
            "https://gitlab.com/g/p",
            "https://github.com/o/other",
        ]);
        assert_eq!(
            got,
            vec![
                hub(Tool::Gh, "github.com", "o/r"),
                hub(Tool::Glab, "gitlab.com", "g/p"),
                hub(Tool::Gh, "github.com", "o/other"),
            ]
        );
    }

    #[test]
    fn repo_arg_is_owner_repo_or_host_path() {
        assert_eq!(hub(Tool::Gh, "github.com", "o/r").repo_arg(), "github.com/o/r");
        assert_eq!(hub(Tool::Glab, "gitlab.com", "g/s/p").repo_arg(), "gitlab.com/g/s/p");
        assert_eq!(hub(Tool::Gh, "ghe.corp:8443", "o/r").repo_arg(), "ghe.corp:8443/o/r");
        assert_eq!(hub(Tool::Gh, "ghe.example.invalid", "t/p").repo_arg(), "ghe.example.invalid/t/p");
        assert_eq!(hub(Tool::Glab, "code.example.invalid", "g/s/p").repo_arg(), "code.example.invalid/g/s/p");
    }

    #[test]
    fn names_of_tools_and_kinds() {
        assert_eq!((Tool::Gh.program(), Tool::Glab.program()), ("gh", "glab"));
        assert_eq!((Tool::Gh.hub(), Tool::Glab.hub()), ("GitHub", "GitLab"));
        assert_eq!(Tool::Gh.kind_word(Kind::Pulls), "pull requests");
        assert_eq!(Tool::Glab.kind_word(Kind::Pulls), "merge requests");
        assert_eq!(Tool::Gh.kind_word(Kind::Issues), "issues");
        assert_eq!(Tool::Glab.kind_word(Kind::Issues), "issues");
    }

    #[test]
    fn argument_builders_are_exact() {
        let gh = hub(Tool::Gh, "github.com", "o/r");
        let gl = hub(Tool::Glab, "gitlab.com", "g/s/p");
        let ghe = hub(Tool::Gh, "ghe.example.invalid", "t/p");
        let line = |v: Vec<String>| v.join(" ");
        assert_eq!(
            line(list_args(&gh, Kind::Pulls)),
            "pr list -R github.com/o/r --state open --limit 30 --json number,title,author,headRefName,isDraft,updatedAt,url"
        );
        assert_eq!(
            line(list_args(&ghe, Kind::Issues)),
            "issue list -R ghe.example.invalid/t/p --state open --limit 30 --json number,title,author,updatedAt,url"
        );
        assert_eq!(line(list_args(&gl, Kind::Pulls)), "mr list -R gitlab.com/g/s/p --per-page 30 --output json");
        assert_eq!(line(list_args(&gl, Kind::Issues)), "issue list -R gitlab.com/g/s/p --per-page 30 --output json");
        assert_eq!(line(checkout_args(&gh, 7)), "pr checkout 7 --branch hub-pr-7 -R github.com/o/r");
        assert_eq!(line(checkout_args(&gl, 12)), "mr checkout 12 --branch hub-mr-12 -R gitlab.com/g/s/p");
        assert_eq!(create_args(Tool::Gh), urls(&["pr", "create"]));
        assert_eq!(create_args(Tool::Glab), urls(&["mr", "create"]));
    }

    #[test]
    fn no_builder_names_auth_or_force() {
        let mut all = vec![];
        for h in [hub(Tool::Gh, "github.com", "o/r"), hub(Tool::Glab, "gitlab.com", "g/p")] {
            all.extend(list_args(&h, Kind::Pulls));
            all.extend(list_args(&h, Kind::Issues));
            all.extend(checkout_args(&h, 3));
            all.extend(create_args(h.tool));
        }
        assert!(all.iter().all(|a| a != "auth" && !a.contains("force")), "{all:?}");
    }

    #[test]
    fn read_env_names_no_credential_and_sets_the_switches() {
        let env = read_env();
        assert!(env.iter().all(|(k, _)| !k.contains("TOKEN")), "{env:?}");
        for want in
            [("GH_PROMPT_DISABLED", "1"), ("NO_COLOR", "1"), ("GIT_TERMINAL_PROMPT", "0"), ("GLAB_NO_PROMPT", "1")]
        {
            assert!(env.contains(&want), "{want:?}");
        }
        assert!(env.contains(&("GLAB_CHECK_UPDATE", "false")));
        assert_eq!(env.len(), 10);
    }

    #[test]
    fn gh_pull_requests_parse() {
        let text = r#"[{"number":12,"title":"Fix\tit","author":{"login":"ann","id":"x"},"headRefName":"fix","isDraft":true,
            "updatedAt":"2026-01-02T03:04:05Z","url":"https://github.com/o/r/pull/12"},
            {"number":13,"title":"Second","author":null,"headRefName":"two","isDraft":false,"url":"https://github.com/o/r/pull/13"}]"#;
        let got = parse_list(Tool::Gh, Kind::Pulls, text).unwrap();
        assert_eq!(got.len(), 2);
        assert_eq!(
            got[0],
            Item {
                number: 12,
                title: "Fix it".into(),
                author: "ann".into(),
                branch: "fix".into(),
                draft: true,
                updated: "2026-01-02T03:04:05Z".into(),
                url: "https://github.com/o/r/pull/12".into()
            }
        );
        assert_eq!((got[1].author.as_str(), got[1].updated.as_str(), got[1].draft), ("", "", false));
    }

    #[test]
    fn gh_issues_parse_without_branch_or_draft() {
        let text = r#"[{"number":5,"title":"Bug","author":{"login":"bob"},"updatedAt":"t","url":"https://github.com/o/r/issues/5","isDraft":true,"headRefName":"x"}]"#;
        let got = parse_list(Tool::Gh, Kind::Issues, text).unwrap();
        assert_eq!(
            (got[0].number, got[0].author.as_str(), got[0].branch.as_str(), got[0].draft),
            (5, "bob", "", false)
        );
    }

    #[test]
    fn glab_lists_parse() {
        let text = r#"[{"iid":3,"title":"MR","author":{"username":"cy","name":"C"},"source_branch":"feat","draft":true,
            "updated_at":"2026-02-03","web_url":"https://gitlab.com/g/p/-/merge_requests/3"}]"#;
        let mr = parse_list(Tool::Glab, Kind::Pulls, text).unwrap();
        assert_eq!(
            mr,
            vec![Item {
                number: 3,
                title: "MR".into(),
                author: "cy".into(),
                branch: "feat".into(),
                draft: true,
                updated: "2026-02-03".into(),
                url: "https://gitlab.com/g/p/-/merge_requests/3".into()
            }]
        );
        let issues = r#"[{"iid":9,"title":"I","author":{"username":"di"},"updated_at":"u","web_url":"https://gitlab.com/g/p/-/issues/9"}]"#;
        let got = parse_list(Tool::Glab, Kind::Issues, issues).unwrap();
        assert_eq!((got[0].number, got[0].author.as_str(), got[0].branch.as_str()), (9, "di", ""));
    }

    #[test]
    fn items_without_number_or_url_are_dropped() {
        let gh = r#"[{"title":"no number","url":"https://x/1"},{"number":2,"title":"no url"},{"number":3,"url":"https://x/3"}]"#;
        let got = parse_list(Tool::Gh, Kind::Pulls, gh).unwrap();
        assert_eq!(got.iter().map(|i| i.number).collect::<Vec<_>>(), vec![3]);
        assert_eq!(got[0].title, "");
        let gl = r#"[{"title":"x","web_url":"https://x/1"},{"iid":4,"web_url":""},{"iid":5,"web_url":"https://x/5"}]"#;
        let got = parse_list(Tool::Glab, Kind::Issues, gl).unwrap();
        assert_eq!(got.iter().map(|i| i.number).collect::<Vec<_>>(), vec![5]);
    }

    #[test]
    fn control_characters_are_replaced_in_titles_and_authors() {
        let text = "[{\"number\":1,\"title\":\"a\\u001b[31mb\\nc\",\"author\":{\"login\":\"x\\u0007y\"},\"url\":\"https://x/1\"}]";
        let got = parse_list(Tool::Gh, Kind::Issues, text).unwrap();
        assert_eq!((got[0].title.as_str(), got[0].author.as_str()), ("a [31mb c", "x y"));
        assert!(got[0].title.chars().all(|c| !c.is_control()));
    }

    #[test]
    fn non_array_answers_are_refused_and_empty_is_empty() {
        for t in ["{}", "\"x\"", "7", "not json", ""] {
            assert_eq!(parse_list(Tool::Gh, Kind::Pulls, t), Err("unexpected answer".to_string()), "{t}");
        }
        assert_eq!(parse_list(Tool::Glab, Kind::Issues, "[]"), Ok(vec![]));
        assert_eq!(parse_list(Tool::Gh, Kind::Pulls, " [ ] \n"), Ok(vec![]));
    }

    #[test]
    fn classification_of_failures() {
        assert_eq!(classify(Tool::Gh, Some(4), ""), Fail::Login(Tool::Gh));
        assert_eq!(classify(Tool::Gh, Some(1), "To get started, run: gh auth login"), Fail::Login(Tool::Gh));
        assert_eq!(classify(Tool::Glab, Some(1), "401 Unauthorized"), Fail::Login(Tool::Glab));
        assert_eq!(classify(Tool::Glab, Some(1), "You are Not Logged In"), Fail::Login(Tool::Glab));
        assert_eq!(classify(Tool::Glab, Some(1), "Authentication required"), Fail::Login(Tool::Glab));
        assert_eq!(classify(Tool::Gh, Some(1), "HTTP 401: Bad credentials"), Fail::Login(Tool::Gh));
        assert_eq!(classify(Tool::Glab, Some(1), "request failed: 401"), Fail::Login(Tool::Glab));
        assert_eq!(classify(Tool::Glab, Some(1), "To get started, run: glab auth login"), Fail::Login(Tool::Glab));
        assert_eq!(classify(Tool::Glab, Some(4), "boom"), Fail::Refused("boom".into()));
        assert_eq!(classify(Tool::Gh, Some(1), "no such repository"), Fail::Refused("no such repository".into()));
        assert_eq!(classify(Tool::Gh, None, ""), Fail::Refused("`gh` failed".into()));
    }

    #[test]
    fn failure_line_skips_the_boxed_glab_error_and_prefers_error_lines() {
        let text = "\n\n   ERROR  \n\n{\"error\":{\"message\":\"404 Not Found\"}}\n\n  404 Not Found.\n\n";
        assert_eq!(failure_line(text), "404 Not Found.");
        assert_eq!(failure_line("\n  \nfatal: x\nmore"), "fatal: x");
        assert_eq!(failure_line(""), "");
        assert_eq!(failure_line("From https://h/o/r\n * [new ref] a\nFatal: x\ntail words\nremote: hi\n"), "Fatal: x");
        assert_eq!(failure_line("first\nCould not do it\nFAILED to y\nlast"), "FAILED to y");
        assert_eq!(failure_line("From https://h/o/r\nreal words\n + a\n - b\nremote: x\n"), "real words");
    }

    #[test]
    fn a_login_needs_a_real_401_token_not_a_repository_name() {
        let line = "GraphQL: Could not resolve to a Repository with the name 'o/x401'.";
        assert_eq!(classify(Tool::Gh, Some(1), line), Fail::Refused(line.into()));
        let line = "failed to read authentication cache for x401";
        assert_eq!(classify(Tool::Glab, Some(1), line), Fail::Refused(line.into()));
        let line = "x401 Not Found";
        assert_eq!(classify(Tool::Glab, Some(1), line), Fail::Refused(line.into()));
    }

    #[test]
    fn the_404_hint_needs_the_token_and_names_the_tool() {
        assert_eq!(
            classify(Tool::Glab, Some(1), "404 Not Found."),
            Fail::Refused("404 Not Found. (or it needs a login: run `glab auth login` in a tab)".into())
        );
        assert_eq!(
            classify(Tool::Gh, Some(1), "HTTP 404: not found (https://api.github.com/repos/o/x401)"),
            Fail::Refused(
                "HTTP 404: not found (https://api.github.com/repos/o/x401) (or it needs a login: run `gh auth login` in a tab)"
                    .into()
            )
        );
        let line = "Not Found o/x404";
        assert_eq!(classify(Tool::Gh, Some(1), line), Fail::Refused(line.into()));
    }

    #[test]
    fn reserved_line_texts_are_exact() {
        let k = Kind::Pulls;
        assert_eq!(missing_line(Tool::Glab, k), "`glab` is not installed: GitLab merge requests are not shown");
        assert_eq!(missing_line(Tool::Gh, Kind::Issues), "`gh` is not installed: GitHub issues are not shown");
        assert_eq!(login_line(Tool::Gh), "`gh` needs a login: run `gh auth login` in a tab");
        assert_eq!(fail_line(&Fail::Missing(Tool::Gh), k), "`gh` is not installed: GitHub pull requests are not shown");
        assert_eq!(fail_line(&Fail::Login(Tool::Glab), k), "`glab` needs a login: run `glab auth login` in a tab");
        assert_eq!(fail_line(&Fail::Timeout(Tool::Gh, 20), k), "gh did not answer in 20 s");
        assert_eq!(fail_line(&Fail::Timeout(Tool::Glab, 60), Kind::Issues), "glab did not answer in 60 s");
        assert_eq!(fail_line(&Fail::Refused("fatal: dirty".into()), k), "fatal: dirty");
    }

    #[test]
    fn only_web_urls_on_the_hub_may_be_opened() {
        let gh = hub(Tool::Gh, "github.com", "o/r");
        let ghe = hub(Tool::Gh, "ghe.corp:8443", "o/r");
        assert_eq!(url_ok("https://github.com/o/r/pull/1", &gh), Ok(()));
        assert_eq!(url_ok("https://GitHub.com:443/o/r/pull/1", &gh), Ok(()));
        assert_eq!(url_ok("http://ghe.corp:8443/x", &ghe), Ok(()));
        assert_eq!(url_ok("https://ghe.corp/x?a=b", &ghe), Ok(()));
        for bad in [
            "file:///etc/passwd",
            "ftp://x/y",
            "https://",
            "",
            "javascript:1",
            "https://github.com/\u{1b}[0m",
            "https://github.com/a\nb",
            "HTTPS://github.com",
        ] {
            assert_eq!(url_ok(bad, &gh), Err("not opened".to_string()), "{bad:?}");
        }
        for elsewhere in [
            "https://evil.example.invalid/o/r/pull/1",
            "https://github.com.evil.example.invalid/o/r",
            "https://github.com@evil.example.invalid/o/r",
            "https://evil.example.invalid/github.com",
            "https://evil.example.invalid?github.com",
        ] {
            assert_eq!(url_ok(elsewhere, &gh), Err("the link is not on this hub".to_string()), "{elsewhere:?}");
        }
    }

    #[test]
    fn http_remotes_keep_their_port_and_ssh_over_443_is_github() {
        assert_eq!(hosts(&["https://ghe.corp:8443/o/r"]), Vec::<Hub>::new());
        let u = urls(&[
            "https://ghe.corp:8443/o/r.git",
            "ssh://git@ssh.github.com:443/o/r.git",
            "git@ssh.github.com:o/q.git",
        ]);
        let got = detect(&u, &urls(&["ghe.corp"]), &[]);
        assert_eq!(
            got,
            vec![
                hub(Tool::Gh, "ghe.corp:8443", "o/r"),
                hub(Tool::Gh, "github.com", "o/r"),
                hub(Tool::Gh, "github.com", "o/q")
            ]
        );
        assert_eq!(hub(Tool::Gh, "ghe.corp:8443", "o/r").hostname(), "ghe.corp");
        assert_eq!(hosts(&["ssh://git@ghe.corp:2222/o/r.git"]), Vec::<Hub>::new());
        let ssh = detect(&urls(&["ssh://git@ghe.corp:2222/o/r.git"]), &urls(&["ghe.corp"]), &[]);
        assert_eq!(ssh, vec![hub(Tool::Gh, "ghe.corp", "o/r")]);
    }

    #[test]
    fn scp_like_userinfo_is_cut_at_the_last_at_sign() {
        let text = "o\tuser:pa@ss:w@rd@github.com:o/r.git (fetch)\no\tuser:pa@ss:w@rd@github.com:o/r.git (push)\n";
        let got = parse_remote_urls(text);
        assert_eq!(got, urls(&["github.com:o/r.git"]));
        let found = detect(&got, &[], &[]);
        assert_eq!(found, vec![hub(Tool::Gh, "github.com", "o/r")]);
        assert!(!format!("{got:?}{found:?}").contains("pa@ss") && !format!("{got:?}").contains("user"));
        assert_eq!(hosts(&["us:er@x:y@gitlab.com:g/p.git"]), vec![hub(Tool::Glab, "gitlab.com", "g/p")]);
        assert_eq!(parse_remote_urls("o\tgit@h.example.invalid:a/b@c (fetch)\n"), urls(&["h.example.invalid:a/b@c"]));
    }

    #[test]
    fn remotes_reads_three_urls_from_a_repository() {
        let dir = scratch("remotes");
        let git = |args: &[&str]| {
            let st = Command::new("git").arg("-C").arg(&dir).args(args).status().unwrap();
            assert!(st.success());
        };
        git(&["init", "-q"]);
        git(&["remote", "add", "a", "https://github.com/o/r.git"]);
        git(&["remote", "add", "b", "https://ghe.example.invalid/team/proj.git"]);
        git(&["remote", "add", "c", "git@gitlab.com:grp/sub/proj.git"]);
        let got = remotes(&dir).unwrap();
        assert_eq!(
            got,
            urls(&[
                "https://github.com/o/r.git",
                "https://ghe.example.invalid/team/proj.git",
                "gitlab.com:grp/sub/proj.git"
            ])
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    fn scratch(name: &str) -> std::path::PathBuf {
        use std::sync::atomic::{AtomicUsize, Ordering};
        static N: AtomicUsize = AtomicUsize::new(0);
        haetty_testkit::run_dir(&format!("githubs-{name}-{}", N.fetch_add(1, Ordering::SeqCst)))
    }

    mod fakes {
        use super::*;

        #[cfg(unix)]
        fn fake(dir: &Path, name: &str, unix: &str, _windows: &str) -> OsString {
            let p = dir.join(name);
            haetty_testkit::executable_script(&p, format!("#!/bin/sh\n{unix}\n"));
            p.into_os_string()
        }

        #[cfg(windows)]
        fn fake(dir: &Path, name: &str, _unix: &str, windows: &str) -> OsString {
            let p = dir.join(format!("{name}.exe"));
            haetty_testkit::fake::named(&p, windows);
            p.into_os_string()
        }

        fn complains(text: &str, code: i32) -> String {
            format!("[Console]::Error.Write('{}')\nexit {code}\n", text.replace('\'', "''"))
        }

        fn tools_with(gh: OsString) -> Tools {
            Tools { gh, glab: "/nonexistent/glab".into() }
        }

        fn gh_hub() -> Hub {
            hub(Tool::Gh, "github.com", "o/r")
        }

        const CANNED: &str = r#"[{"number":1,"title":"One","author":{"login":"ann"},"headRefName":"b1","isDraft":false,"updatedAt":"t","url":"https://github.com/o/r/pull/1"},{"number":2,"title":"Two","author":{"login":"bob"},"headRefName":"b2","isDraft":true,"updatedAt":"t","url":"https://github.com/o/r/pull/2"}]"#;

        #[test]
        fn list_runs_in_the_top_with_the_argv_and_env_and_parses() {
            let dir = scratch("list");
            let top = dir.join("top");
            std::fs::create_dir_all(&top).unwrap();
            let log = dir.join("log");
            let body = format!(
                "echo \"ARGV $*\" >> '{0}'\necho \"PWD $PWD\" >> '{0}'\necho \"ENV $GH_PROMPT_DISABLED $NO_COLOR $GIT_TERMINAL_PROMPT\" >> '{0}'\ncat <<'EOF'\n{CANNED}\nEOF",
                log.display()
            );
            let windows = format!(
                "[IO.File]::WriteAllText('{}', \"ARGV $($args -join ' ')`nPWD $($PWD.ProviderPath)`nENV $env:GH_PROMPT_DISABLED $env:NO_COLOR $env:GIT_TERMINAL_PROMPT`n\")\n[Console]::Out.Write('{CANNED}')\n",
                log.display()
            );
            let tools = tools_with(fake(&dir, "gh", &body, &windows));
            let got = list(&tools, &top, &gh_hub(), Kind::Pulls).unwrap();
            assert_eq!(got.iter().map(|i| (i.number, i.draft)).collect::<Vec<_>>(), vec![(1, false), (2, true)]);
            let rec = std::fs::read_to_string(&log).unwrap();
            let lines: Vec<&str> = rec.lines().collect();
            assert_eq!(lines[0], format!("ARGV {}", list_args(&gh_hub(), Kind::Pulls).join(" ")));
            assert_eq!(
                std::fs::canonicalize(lines[1].strip_prefix("PWD ").unwrap()).unwrap(),
                std::fs::canonicalize(&top).unwrap()
            );
            assert_eq!(lines[2], "ENV 1 1 0");
            let _ = std::fs::remove_dir_all(&dir);
        }

        #[test]
        fn the_host_is_always_named_and_a_default_host_is_not_inherited() {
            let dir = scratch("host-env");
            let log = dir.join("log");
            let body = format!(
                "echo \"ARGV $*\" >> '{0}'\nenv | grep -c '^\\(GH_HOST\\|GH_REPO\\|GITLAB_HOST\\|GL_HOST\\|GITLAB_URI\\)=' >> '{0}'\necho '[]'",
                log.display()
            );
            let windows = format!(
                "$n = @(Get-ChildItem env: | Where-Object {{ '{}' -split ' ' -contains $_.Name }}).Count\n[IO.File]::WriteAllText('{}', \"ARGV $($args -join ' ')`n$n`n\")\n[Console]::Out.Write('[]')\n",
                CLEARED_ENV.join(" "),
                log.display()
            );
            let tools = tools_with(fake(&dir, "gh", &body, &windows));
            for name in CLEARED_ENV {
                std::env::set_var(name, "ghe.wrong.invalid");
            }
            let got = list(&tools, &dir, &gh_hub(), Kind::Issues);
            let glab_log = dir.join("glab-log");
            let glab_body = format!(
                "echo \"ARGV $*\" >> '{0}'\necho \"[$GITLAB_HOST$GL_HOST$GITLAB_URI]\" >> '{0}'\necho '[]'",
                glab_log.display()
            );
            let glab_windows = format!(
                "[IO.File]::WriteAllText('{}', \"ARGV $($args -join ' ')`n[$env:GITLAB_HOST$env:GL_HOST$env:GITLAB_URI]`n\")\n[Console]::Out.Write('[]')\n",
                glab_log.display()
            );
            let glab_tools =
                Tools { gh: "/nonexistent/gh".into(), glab: fake(&dir, "glab", &glab_body, &glab_windows) };
            let glab_got = list(&glab_tools, &dir, &hub(Tool::Glab, "gitlab.com", "g/s/p"), Kind::Pulls);
            for name in CLEARED_ENV {
                std::env::remove_var(name);
            }
            assert_eq!(glab_got, Ok(vec![]));
            assert_eq!(
                std::fs::read_to_string(&glab_log).unwrap(),
                "ARGV mr list -R gitlab.com/g/s/p --per-page 30 --output json\n[]\n"
            );
            assert_eq!(got, Ok(vec![]));
            let rec = std::fs::read_to_string(&log).unwrap();
            let lines: Vec<&str> = rec.lines().collect();
            assert!(lines[0].starts_with("ARGV issue list -R github.com/o/r "), "{rec}");
            assert_eq!(lines[1], "0", "{rec}");
            let _ = std::fs::remove_dir_all(&dir);
        }

        #[test]
        fn a_checkout_failure_shows_the_fatal_line_not_the_fetch_chatter() {
            let dir = scratch("checkout-fatal");
            let body = "echo 'From https://example.invalid/o/r' >&2\necho \" * [new ref] a -> b\" >&2\necho \"fatal: cannot lock ref\" >&2\necho 'hint: tidy up' >&2\nexit 1";
            let windows = complains(
                "From https://example.invalid/o/r\n * [new ref] a -> b\nfatal: cannot lock ref\nhint: tidy up\n",
                1,
            );
            let tools = tools_with(fake(&dir, "gh", body, &windows));
            assert_eq!(checkout(&tools, &dir, &gh_hub(), 8), Err(Fail::Refused("fatal: cannot lock ref".into())));
            let body = "echo 'From https://example.invalid/o/r' >&2\necho 'remote: counting' >&2\necho 'plain words' >&2\nexit 1";
            let windows = complains("From https://example.invalid/o/r\nremote: counting\nplain words\n", 1);
            let tools = tools_with(fake(&dir, "gh", body, &windows));
            assert_eq!(checkout(&tools, &dir, &gh_hub(), 8), Err(Fail::Refused("plain words".into())));
            let _ = std::fs::remove_dir_all(&dir);
        }

        #[test]
        fn stderr_is_drained_past_the_cap_and_checkout_stdout_is_not_capped() {
            let dir = scratch("drain");
            let body = "head -c 300000 /dev/zero | tr '\\0' y\necho\nhead -c 300000 /dev/zero | tr '\\0' z >&2\necho >&2\necho 'fatal: at the end' >&2\nexit 1";
            let windows = "[Console]::Out.WriteLine('y' * 300000)\n[Console]::Error.WriteLine('z' * 300000)\n[Console]::Error.WriteLine('fatal: at the end')\nexit 1\n";
            let tools = tools_with(fake(&dir, "gh", body, windows));
            assert_eq!(checkout(&tools, &dir, &gh_hub(), 8), Err(Fail::Refused("fatal: at the end".into())));
            let ok = "head -c 300000 /dev/zero | tr '\\0' y\nexit 0";
            let tools = tools_with(fake(&dir, "gh", ok, "[Console]::Out.Write('y' * 300000)\nexit 0\n"));
            assert_eq!(checkout(&tools, &dir, &gh_hub(), 8), Ok(()));
            let _ = std::fs::remove_dir_all(&dir);
        }

        #[cfg(unix)]
        #[test]
        fn a_checkout_timeout_names_its_limit_and_kills_the_grandchild() {
            let dir = scratch("group");
            let pid = dir.join("pid");
            let body = format!("sleep 30 &\necho $! > '{}'\nwait", pid.display());
            let tools = tools_with(fake(&dir, "gh", &body, ""));
            let t = Instant::now();
            let got = checkout_in(&tools, &dir, &gh_hub(), 8, Duration::from_secs(1));
            assert_eq!(got, Err(Fail::Timeout(Tool::Gh, 1)));
            assert_eq!(fail_line(&Fail::Timeout(Tool::Gh, 60), Kind::Pulls), "gh did not answer in 60 s");
            assert!(t.elapsed() < Duration::from_secs(10));
            let n = std::fs::read_to_string(&pid).unwrap();
            let mut alive = true;
            for _ in 0..40 {
                alive = Command::new("kill").args(["-0", n.trim()]).stderr(Stdio::null()).status().unwrap().success();
                if !alive {
                    break;
                }
                std::thread::sleep(Duration::from_millis(50));
            }
            assert!(!alive, "grandchild {n} still running");
            let _ = std::fs::remove_dir_all(&dir);
        }

        #[test]
        fn exit_four_with_a_login_hint_is_a_login_failure() {
            let dir = scratch("login");
            let tools = tools_with(fake(
                &dir,
                "gh",
                "echo 'To get started with GitHub CLI, please run:  gh auth login' >&2\nexit 4",
                &complains("To get started with GitHub CLI, please run:  gh auth login\n", 4),
            ));
            assert_eq!(list(&tools, &dir, &gh_hub(), Kind::Issues), Err(Fail::Login(Tool::Gh)));
            let _ = std::fs::remove_dir_all(&dir);
        }

        #[test]
        fn a_plain_refusal_carries_the_last_plain_stderr_line() {
            let dir = scratch("refuse");
            let tools = tools_with(fake(
                &dir,
                "gh",
                "printf '\\n  \\nGraphQL: not found\\nsecond\\n' >&2\nexit 1",
                &complains("\n  \nGraphQL: not found\nsecond\n", 1),
            ));
            assert_eq!(list(&tools, &dir, &gh_hub(), Kind::Pulls), Err(Fail::Refused("second".into())));
            let _ = std::fs::remove_dir_all(&dir);
        }

        #[test]
        fn a_boxed_glab_error_gives_the_404_line() {
            let dir = scratch("boxed");
            let body = "printf '\\n\\n   ERROR  \\n\\n{\"error\":{\"message\":\"404 Not Found\"}}\\n\\n  404 Not Found.\\n' >&2\nexit 1";
            let windows =
                complains("\n\n   ERROR  \n\n{\"error\":{\"message\":\"404 Not Found\"}}\n\n  404 Not Found.\n", 1);
            let glab = fake(&dir, "glab", body, &windows);
            let tools = Tools { gh: "/nonexistent/gh".into(), glab };
            let h = hub(Tool::Glab, "gitlab.com", "g/p");
            assert_eq!(
                list(&tools, &dir, &h, Kind::Pulls),
                Err(Fail::Refused("404 Not Found. (or it needs a login: run `glab auth login` in a tab)".into()))
            );
            let _ = std::fs::remove_dir_all(&dir);
        }

        #[test]
        fn an_unparsable_answer_is_refused() {
            let dir = scratch("bad");
            let tools = tools_with(fake(&dir, "gh", "echo '{}'", "[Console]::Out.Write('{}')\n"));
            assert_eq!(list(&tools, &dir, &gh_hub(), Kind::Pulls), Err(Fail::Refused("unexpected answer".into())));
            let _ = std::fs::remove_dir_all(&dir);
        }

        #[test]
        fn a_missing_program_is_missing() {
            let dir = scratch("missing");
            let tools =
                Tools { gh: dir.join("no-such-gh").into_os_string(), glab: dir.join("no-such-glab").into_os_string() };
            assert_eq!(list(&tools, &dir, &gh_hub(), Kind::Pulls), Err(Fail::Missing(Tool::Gh)));
            let h = hub(Tool::Glab, "gitlab.com", "g/p");
            assert_eq!(list(&tools, &dir, &h, Kind::Issues), Err(Fail::Missing(Tool::Glab)));
            assert_eq!(checkout(&tools, &dir, &h, 1), Err(Fail::Missing(Tool::Glab)));
            let _ = std::fs::remove_dir_all(&dir);
        }

        #[cfg(windows)]
        #[test]
        fn a_slow_tool_times_out_and_is_killed() {
            let dir = scratch("slow");
            let until_the_tool_ends = "$me = Get-CimInstance Win32_Process -Filter \"ProcessId=$PID\"\n$tool = Get-Process -Id $me.ParentProcessId -ErrorAction SilentlyContinue\nif ($tool) { [void]$tool.WaitForExit(30000) }\n";
            let gh = fake(&dir, "gh", "", until_the_tool_ends);
            let t = Instant::now();
            let got =
                list_in(&tools_with(gh.clone()), &dir, &gh_hub(), Kind::Pulls, Duration::from_millis(400), LIST_CAP);
            assert_eq!(got, Err(Fail::Timeout(Tool::Gh, 0)));
            assert!(t.elapsed() < Duration::from_secs(10));
            haetty_testkit::wait_until(
                "the killed tool's file, locked while it runs, to be removable",
                Duration::from_secs(10),
                || std::fs::remove_file(&gh).is_ok(),
            );
            let _ = std::fs::remove_dir_all(&dir);
        }

        #[cfg(unix)]
        #[test]
        fn a_slow_tool_times_out_and_is_killed() {
            let dir = scratch("slow");
            let pid = dir.join("pid");
            let tools = tools_with(fake(&dir, "gh", &format!("echo $$ > '{}'\nexec sleep 30", pid.display()), ""));
            let t = Instant::now();
            let got = list_in(&tools, &dir, &gh_hub(), Kind::Pulls, Duration::from_millis(400), LIST_CAP);
            assert_eq!(got, Err(Fail::Timeout(Tool::Gh, 0)));
            assert!(t.elapsed() < Duration::from_secs(10));
            let n = std::fs::read_to_string(&pid).unwrap();
            let alive = Command::new("kill").args(["-0", n.trim()]).stderr(Stdio::null()).status().unwrap().success();
            assert!(!alive, "child {n} still running");
            let _ = std::fs::remove_dir_all(&dir);
        }

        #[test]
        fn output_over_the_cap_is_a_timeout() {
            let dir = scratch("cap");
            let windows = "[Console]::Out.Write('x' * 5000)\n";
            let tools = tools_with(fake(&dir, "gh", "head -c 5000 /dev/zero | tr '\\0' x", windows));
            let got = list_in(&tools, &dir, &gh_hub(), Kind::Pulls, Duration::from_secs(10), 1000);
            assert_eq!(got, Err(Fail::Timeout(Tool::Gh, 10)));
            let _ = std::fs::remove_dir_all(&dir);
        }

        #[test]
        fn checkout_runs_in_the_top_with_its_argv() {
            let dir = scratch("checkout");
            let top = dir.join("top");
            std::fs::create_dir_all(&top).unwrap();
            let log = dir.join("log");
            let body = format!("pwd >> '{0}'\necho \"$*\" >> '{0}'", log.display());
            let windows = format!(
                "[IO.File]::WriteAllText('{}', \"$($PWD.ProviderPath)`n$($args -join ' ')`n\")\n",
                log.display()
            );
            let tools = tools_with(fake(&dir, "gh", &body, &windows));
            assert_eq!(checkout(&tools, &top, &gh_hub(), 7), Ok(()));
            let rec = std::fs::read_to_string(&log).unwrap();
            let lines: Vec<&str> = rec.lines().collect();
            assert_eq!(std::fs::canonicalize(lines[0]).unwrap(), std::fs::canonicalize(&top).unwrap());
            assert_eq!(lines[1], "pr checkout 7 --branch hub-pr-7 -R github.com/o/r");
            let _ = std::fs::remove_dir_all(&dir);
        }

        #[test]
        fn a_failed_checkout_gives_the_first_stderr_line() {
            let dir = scratch("checkout-fail");
            let log = dir.join("log");
            let body = format!(
                "pwd >> '{}'\necho 'error: Your local changes would be overwritten' >&2\necho second >&2\nexit 1",
                log.display()
            );
            let windows = format!(
                "[IO.File]::WriteAllText('{}', $PWD.ProviderPath)\n{}",
                log.display(),
                complains("error: Your local changes would be overwritten\nsecond\n", 1)
            );
            let tools = tools_with(fake(&dir, "gh", &body, &windows));
            assert_eq!(
                checkout(&tools, &dir, &gh_hub(), 7),
                Err(Fail::Refused("error: Your local changes would be overwritten".into()))
            );
            assert!(log.exists());
            let _ = std::fs::remove_dir_all(&dir);
        }
    }

    #[cfg(windows)]
    mod trees {
        use super::*;

        fn tools_with(dir: &Path, script: &str) -> Tools {
            let gh = dir.join("bin").join("gh.exe");
            haetty_testkit::fake::named(&gh, script);
            Tools { gh: gh.into_os_string(), glab: dir.join("bin").join("glab.exe").into_os_string() }
        }

        fn writes_its_id(pid: &Path) -> String {
            format!("Set-Content -LiteralPath '{}' -Value $PID\n", pid.display().to_string().replace('\'', "''"))
        }

        fn ended(pid: &Path) -> (u32, bool) {
            let n: u32 = haetty_testkit::wait_for(
                "the process id of the program the tool started",
                Duration::from_secs(20),
                || std::fs::read_to_string(pid).ok().and_then(|t| t.trim().parse().ok()),
            );
            let mut ended = false;
            for _ in 0..60 {
                ended = matches!(crate::wait::pid_ended(n), Ok(true));
                if ended {
                    break;
                }
                std::thread::sleep(Duration::from_millis(50));
            }
            if !ended {
                let _ = Command::new("taskkill").args(["/PID", &n.to_string(), "/F"]).output();
            }
            (n, ended)
        }

        #[test]
        fn a_checkout_timeout_names_its_limit_and_ends_what_the_tool_started() {
            let dir = scratch("tree-timeout");
            std::fs::create_dir_all(&dir).unwrap();
            let pid = dir.join("pid");
            let tools = tools_with(&dir, &format!("{}Start-Sleep -Seconds 90\n", writes_its_id(&pid)));
            for limit in [5, 20, 60] {
                let t = Instant::now();
                let of = Duration::from_secs(limit);
                let got = checkout_in(&tools, &dir, &hub(Tool::Gh, "github.com", "o/r"), 8, of);
                assert_eq!(got, Err(Fail::Timeout(Tool::Gh, limit)));
                assert!(t.elapsed() < of + Duration::from_secs(10));
                if pid.exists() {
                    break;
                }
            }
            let (n, ended) = ended(&pid);
            assert!(ended, "the program {n} that the tool started is still running");
            let _ = std::fs::remove_dir_all(&dir);
        }

        #[test]
        fn a_tool_ended_for_its_output_takes_what_it_started_with_it() {
            let dir = scratch("tree-cap");
            std::fs::create_dir_all(&dir).unwrap();
            let pid = dir.join("pid");
            let script = format!(
                "{}[Console]::Out.Write('x' * 5000)\n[Console]::Out.Flush()\nStart-Sleep -Seconds 30\n",
                writes_its_id(&pid)
            );
            let tools = tools_with(&dir, &script);
            let t = Instant::now();
            let got =
                list_in(&tools, &dir, &hub(Tool::Gh, "github.com", "o/r"), Kind::Pulls, Duration::from_secs(25), 1000);
            assert_eq!(got, Err(Fail::Timeout(Tool::Gh, 25)));
            assert!(t.elapsed() < Duration::from_secs(20));
            let (n, ended) = ended(&pid);
            assert!(ended, "the program {n} that the tool started is still running");
            let _ = std::fs::remove_dir_all(&dir);
        }

        #[test]
        fn a_tool_that_ends_in_time_leaves_what_it_started() {
            let dir = scratch("tree-kept");
            std::fs::create_dir_all(&dir).unwrap();
            let pid = dir.join("pid");
            let helper = dir.join("helper.ps1");
            haetty_testkit::fake::write_script(&helper, &format!("{}Start-Sleep -Seconds 30\n", writes_its_id(&pid)));
            let quoted = |p: &Path| p.display().to_string().replace('\'', "''");
            let script = format!(
                "Start-Process -WindowStyle Hidden -FilePath '{}' -ArgumentList '-NoProfile', '-ExecutionPolicy', \
                 'Bypass', '-File', '\"{}\"'\n[Console]::Out.Write('[]')\n",
                quoted(&haetty_testkit::fake::powershell()),
                quoted(&helper)
            );
            let tools = tools_with(&dir, &script);
            let got =
                list_in(&tools, &dir, &hub(Tool::Gh, "github.com", "o/r"), Kind::Pulls, Duration::from_secs(25), 1000);
            assert_eq!(got, Ok(vec![]));
            let n: u32 =
                haetty_testkit::wait_for("the process id of the helper the tool left", Duration::from_secs(20), || {
                    std::fs::read_to_string(&pid).ok().and_then(|t| t.trim().parse().ok())
                });
            std::thread::sleep(Duration::from_millis(500));
            let kept = matches!(crate::wait::pid_ended(n), Ok(false));
            let _ = Command::new("taskkill").args(["/PID", &n.to_string(), "/F"]).output();
            assert!(kept, "the helper {n} that the tool left running was ended with it");
            let _ = std::fs::remove_dir_all(&dir);
        }
    }
}
