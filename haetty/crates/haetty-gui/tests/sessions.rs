//! Windows: `haetty sessions --json` over made-up transcripts in a `.claude` folder inside the run directory (the
//! PW3 merge's `daf2d50`, never run on Windows). A transcript that names no folder is listed in the project of its
//! transcript folder's newest conversation, with a drive path, a Hangul folder and a UNC path; alone in its folder
//! it keeps the folder's name. And which `.claude` haetty reads when `HOME` (Git Bash sets it, and Claude Code's own
//! shell on Windows is Git Bash) and `USERPROFILE` name different folders: `haetty sessions`, `haetty tokens` and
//! the daemon's Connections and conversation list all take `CLAUDE_CONFIG_DIR`, else `USERPROFILE`'s (the
//! documented `~` of Claude Code on Windows), and `HOME`'s only without a `USERPROFILE`. Which one Claude Code
//! itself uses when the two differ is not known from a run here.
#![cfg(windows)]

mod common;

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use haetty_cc::json::{obj, s, Json};
use haetty_proto::query::{Answer, Query};

const A1: &str = "0b8e7a52-1111-4222-8333-444455556666";
const A2: &str = "1c9f8b63-1111-4222-8333-444455556666";
const A3: &str = "2daf9c74-1111-4222-8333-444455556666";
const LONE: &str = "3eb0ad85-1111-4222-8333-444455556666";
const U1: &str = "4fc1be96-1111-4222-8333-444455556666";
const U2: &str = "50d2cfa7-1111-4222-8333-444455556666";

fn line(j: Json) -> String {
    let mut out = String::new();
    j.write(&mut out);
    out.push('\n');
    out
}

fn with_folder(cwd: &str, at: &str) -> String {
    line(obj([("type", s("user")), ("timestamp", s(at)), ("cwd", s(cwd)), ("message", obj([("content", s("hi"))]))]))
}

fn without_folder() -> String {
    line(obj([("type", s("summary")), ("summary", s("cut short")), ("leafUuid", s("x"))]))
}

/// Writes `<home>\.claude\projects\<folder>\<id>.jsonl`.
fn transcript(home: &Path, folder: &str, id: &str, text: &str) {
    let dir = home.join(".claude").join("projects").join(folder);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join(format!("{id}.jsonl")), text).unwrap();
}

fn cli(dir: &Path, state: &str) -> Command {
    let mut c = Command::new(common::bin());
    c.env("HAETTY_INSTANCE", "dev")
        .env("HAETTY_SOCKET", &common::endpoint(dir, "sessions-none").0)
        .env("HAETTY_STATE_DIR", dir.join(state))
        .env("HAETTY_CONFIG_DIR", dir.join("cfg"))
        .env_remove("HAETTY_SESSION_ID")
        .env_remove("CLAUDE_CONFIG_DIR")
        .env_remove("HOME")
        .env_remove("USERPROFILE")
        .current_dir(dir)
        .stdin(Stdio::null());
    c
}

fn ran(c: &mut Command) -> (Option<i32>, String, String) {
    let o = c.output().unwrap();
    let text = |b: &[u8]| String::from_utf8_lossy(b).trim().to_string();
    (o.status.code(), text(&o.stdout), text(&o.stderr))
}

/// `haetty sessions --json`: the projects folder it read and each conversation's id and project.
fn listed(c: &mut Command) -> (PathBuf, Vec<(String, String)>) {
    let (code, out, err) = ran(c.args(["sessions", "--json"]));
    assert_eq!(code, Some(0), "{out} {err}");
    let j = Json::parse(&out).unwrap_or_else(|e| panic!("{e}: {out}"));
    let rows = j.get("conversations").and_then(Json::arr).expect("conversations");
    let field = |r: &Json, k: &str| r.get(k).and_then(Json::str).unwrap_or_default().to_string();
    let mut rows: Vec<(String, String)> = rows.iter().map(|r| (field(r, "id"), field(r, "project"))).collect();
    rows.sort();
    (PathBuf::from(j.get("projects").and_then(Json::str).expect("projects")), rows)
}

#[test]
fn a_transcript_without_a_folder_is_listed_in_its_project_with_windows_paths() {
    let dir = haetty_testkit::run_dir("sessions-cwd");
    let home = dir.join("home 홈");
    let drive = r"C:\w\프로젝트 a";
    let unc = r"\\server\share\proj 폴더";
    transcript(&home, "C--w------a", A1, &with_folder(drive, "2026-12-01T10:00:00Z"));
    transcript(&home, "C--w------a", A2, &without_folder());
    transcript(&home, "C--w------a", A3, &with_folder("c:/w/프로젝트 a/", "2026-12-01T09:00:00Z"));
    transcript(&home, "-w-lone", LONE, &without_folder());
    transcript(&home, "--server-share-proj---", U1, &with_folder(unc, "2026-12-01T10:00:00Z"));
    transcript(&home, "--server-share-proj---", U2, &without_folder());

    let both = |c: &mut Command| {
        c.env("HOME", &home).env("USERPROFILE", &home);
    };
    let mut c = cli(&dir, "state");
    both(&mut c);
    let (projects, rows) = listed(&mut c);
    assert_eq!(projects, home.join(".claude").join("projects"));
    let want = [(A1, drive), (A2, drive), (A3, "c:/w/프로젝트 a/"), (LONE, "-w-lone"), (U1, unc), (U2, unc)];
    let want: Vec<(String, String)> = want.iter().map(|(id, p)| (id.to_string(), p.to_string())).collect();
    assert_eq!(rows, want, "the one without a folder takes its folder's newest; every path as written");

    let mut c = cli(&dir, "state");
    both(&mut c);
    assert_eq!(listed(&mut c).1, want, "the same from the saved index");
    let mut c = cli(&dir, "state");
    both(&mut c);
    let (code, text, err) = ran(c.arg("sessions"));
    assert_eq!(code, Some(0), "{text} {err}");
    let of = |id: &str| text.lines().find(|l| l.starts_with(&id[..8])).unwrap_or_else(|| panic!("{id}: {text}"));
    assert!(of(A2).contains(drive) && of(U2).contains(unc) && of(LONE).contains("-w-lone"), "{text}");
    haetty_testkit::remove_dir_all(&dir);
}

/// What one Claude Code folder holds: a transcript of the project `C:\w\p` and a user MCP server in its
/// `.claude.json` (inside the folder for `CLAUDE_CONFIG_DIR`, beside its `.claude` for a home folder).
fn claude_folder(at: &Path, config: bool, id: &str, server: &str) {
    let (projects, json) = if config {
        (at.join("projects"), at.join(".claude.json"))
    } else {
        (at.join(".claude").join("projects"), at.join(".claude.json"))
    };
    let folder = projects.join("C--w-p");
    std::fs::create_dir_all(&folder).unwrap();
    std::fs::write(folder.join(format!("{id}.jsonl")), with_folder(r"C:\w\p", "2026-12-01T10:00:00Z")).unwrap();
    std::fs::write(json, format!(r#"{{"mcpServers":{{"{server}":{{"command":"x"}}}}}}"#)).unwrap();
}

/// What each reader saw with only `env` of the three variables: `haetty sessions`' projects folder and ids, the
/// transcript `haetty tokens` took, and a daemon's Connections (its user MCP servers) and conversation list.
#[derive(Debug, PartialEq)]
struct Seen {
    sessions: (PathBuf, Vec<String>),
    tokens: String,
    connections: Vec<String>,
    conversations: Vec<String>,
}

fn seen_with(dir: &Path, tag: &str, env: &[(&str, &std::ffi::OsStr)]) -> Seen {
    let with = |c: &mut Command| {
        for (k, v) in env {
            c.env(k, v);
        }
    };
    let mut c = cli(dir, &format!("state-{tag}"));
    with(&mut c);
    let (projects, rows) = listed(&mut c);
    let mut c = cli(dir, &format!("state-{tag}"));
    with(&mut c);
    let (code, text, err) = ran(c.arg("tokens"));
    assert_eq!(code, Some(0), "{tag}: {text} {err}");
    let tokens = text.split(".jsonl:").next().unwrap_or_default().to_string();

    let at = dir.join(format!("daemon-{tag}"));
    let project = dir.join("project");
    std::fs::create_dir_all(&project).unwrap();
    let ep = common::endpoint(&at, &format!("sessions-{tag}"));
    let _daemon = common::daemon_env(&at, &ep, &["CLAUDE_CONFIG_DIR", "HOME", "USERPROFILE"], env);
    let client = common::connect(&ep, "sessions-test");
    let mut spec = common::spec("cmd.exe", &["/c", "ping -n 300 127.0.0.1 > nul"]);
    spec.cwd = Some(project.to_string_lossy().into_owned());
    let id = client.create(spec).unwrap();
    let end = Instant::now() + Duration::from_secs(20);
    let started = loop {
        let pid = client.list_sessions().unwrap().into_iter().find(|s| s.id == id).and_then(|s| s.pid);
        if pid.is_some_and(|p| !common::children(p).is_empty()) {
            break true;
        }
        if Instant::now() > end {
            break false;
        }
        std::thread::sleep(Duration::from_millis(100));
    };
    assert!(started, "{tag}: the session's ping started before its console is closed");
    let connections = match client.ask(Query::GetToolset { session: id }, Duration::from_secs(20)).unwrap() {
        Answer::Toolset { toolset, .. } => toolset.servers.iter().map(|s| s.name.clone()).collect(),
        other => panic!("{tag}: {other:?}"),
    };
    let conversations = match client.ask(Query::ListConversations { since: 0 }, Duration::from_secs(20)).unwrap() {
        Answer::Conversations { index, .. } => {
            [A1, A2, A3].iter().filter(|a| index.0.contains(*a)).map(|a| a.to_string()).collect()
        }
        other => panic!("{tag}: {other:?}"),
    };
    common::close_sessions(&client);
    Seen { sessions: (projects, rows.into_iter().map(|r| r.0).collect()), tokens, connections, conversations }
}

#[test]
fn with_home_and_userprofile_apart_every_reader_takes_claude_config_dir_else_userprofile_s_claude_folder() {
    let dir = haetty_testkit::run_dir("sessions-homes");
    let (home, profile, config) = (dir.join("git bash home"), dir.join("profile 홈"), dir.join("claude config"));
    claude_folder(&home, false, A1, "from-home");
    claude_folder(&profile, false, A2, "from-profile");
    claude_folder(&config, true, A3, "from-config");
    let want = |projects: PathBuf, id: &str, server: &str| Seen {
        sessions: (projects, vec![id.to_string()]),
        tokens: id.to_string(),
        connections: vec![server.to_string()],
        conversations: vec![id.to_string()],
    };
    let (h, p, c, empty) = (home.as_os_str(), profile.as_os_str(), config.as_os_str(), std::ffi::OsStr::new(""));

    assert_eq!(
        seen_with(&dir, "apart", &[("HOME", h), ("USERPROFILE", p)]),
        want(profile.join(".claude").join("projects"), A2, "from-profile"),
        "HOME and USERPROFILE apart: USERPROFILE's"
    );
    assert_eq!(
        seen_with(&dir, "config", &[("HOME", h), ("USERPROFILE", p), ("CLAUDE_CONFIG_DIR", c)]),
        want(config.join("projects"), A3, "from-config"),
        "CLAUDE_CONFIG_DIR before both"
    );
    assert_eq!(
        seen_with(&dir, "home", &[("HOME", h)]),
        want(home.join(".claude").join("projects"), A1, "from-home"),
        "HOME without USERPROFILE"
    );
    assert_eq!(
        seen_with(&dir, "empty", &[("HOME", h), ("USERPROFILE", empty), ("CLAUDE_CONFIG_DIR", empty)]),
        want(home.join(".claude").join("projects"), A1, "from-home"),
        "an empty USERPROFILE or CLAUDE_CONFIG_DIR counts as missing"
    );
    haetty_testkit::remove_dir_all(&dir);
}
