//! Windows: `haetty sessions --json` over made-up transcripts in a `.claude` folder inside the run directory (the
//! PW3 merge's `daf2d50`, never run on Windows). A transcript that names no folder is listed in the project of its
//! transcript folder's newest conversation, with a drive path, a Hangul folder and a UNC path; alone in its folder
//! it keeps the folder's name. And which `.claude` haetty reads when `HOME` (Git Bash sets it, and Claude Code's own
//! shell on Windows is Git Bash) and `USERPROFILE` name different folders: today `haetty sessions` takes `HOME`'s
//! and `haetty tokens` takes `USERPROFILE`'s. Which one Claude Code itself uses is not known from a run here.
#![cfg(windows)]

mod common;

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use haetty_cc::json::{obj, s, Json};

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

#[test]
fn with_home_and_userprofile_apart_sessions_reads_home_s_claude_folder_and_tokens_userprofile_s() {
    let dir = haetty_testkit::run_dir("sessions-homes");
    let (home, profile, config) = (dir.join("git bash home"), dir.join("profile 홈"), dir.join("claude config"));
    transcript(&home, "C--w-p", A1, &with_folder(r"C:\w\p", "2026-12-01T10:00:00Z"));
    transcript(&profile, "C--w-p", A2, &with_folder(r"C:\w\p", "2026-12-01T10:00:00Z"));
    let in_config = config.join("projects").join("C--w-p");
    std::fs::create_dir_all(&in_config).unwrap();
    std::fs::write(in_config.join(format!("{A3}.jsonl")), with_folder(r"C:\w\p", "2026-12-01T10:00:00Z")).unwrap();
    let ids = |rows: Vec<(String, String)>| rows.into_iter().map(|r| r.0).collect::<Vec<_>>();

    let (projects, rows) = listed(cli(&dir, "state-both").env("HOME", &home).env("USERPROFILE", &profile));
    assert_eq!((projects, ids(rows)), (home.join(".claude").join("projects"), vec![A1.to_string()]), "HOME first");
    let (projects, rows) = listed(cli(&dir, "state-profile").env("USERPROFILE", &profile));
    assert_eq!(
        (projects, ids(rows)),
        (profile.join(".claude").join("projects"), vec![A2.to_string()]),
        "USERPROFILE without HOME"
    );
    let (projects, rows) = listed(
        cli(&dir, "state-config").env("HOME", &home).env("USERPROFILE", &profile).env("CLAUDE_CONFIG_DIR", &config),
    );
    assert_eq!((projects, ids(rows)), (config.join("projects"), vec![A3.to_string()]), "CLAUDE_CONFIG_DIR before both");

    let (code, text, err) = ran(cli(&dir, "state-both").env("HOME", &home).env("USERPROFILE", &profile).arg("tokens"));
    assert_eq!(code, Some(0), "{text} {err}");
    assert!(text.starts_with(&format!("{A2}.jsonl:")), "haetty tokens takes USERPROFILE first: {text}");
    let (_, text, _) = ran(cli(&dir, "state-both")
        .env("HOME", &home)
        .env("USERPROFILE", &profile)
        .env("CLAUDE_CONFIG_DIR", &config)
        .arg("tokens"));
    assert!(text.starts_with(&format!("{A2}.jsonl:")), "and does not read CLAUDE_CONFIG_DIR: {text}");
    haetty_testkit::remove_dir_all(&dir);
}
