use crate::json::Json;
use std::ffi::OsString;
use std::io::{BufRead, BufReader, Read};
use std::path::{Path, PathBuf};

const HEAD_BYTES: u64 = 8 << 20;
const BIG_LINE: usize = 1 << 20;

pub fn claude_dir() -> Option<PathBuf> {
    let var = std::env::var_os;
    dir_of(var("CLAUDE_CONFIG_DIR"), var("HOME"), var("USERPROFILE"), cfg!(windows))
}

fn dir_of(
    config: Option<OsString>,
    home: Option<OsString>,
    profile: Option<OsString>,
    windows: bool,
) -> Option<PathBuf> {
    if windows {
        return crate::toolset::Places::of(config, home, profile, true).map(|p| p.config_dir);
    }
    if let Some(d) = config.filter(|v| !v.is_empty()) {
        return Some(d.into());
    }
    Some(PathBuf::from(home.or(profile)?).join(".claude"))
}

pub fn project_key(cwd: &str) -> String {
    cwd.chars().map(|c| if c.is_ascii_alphanumeric() { c } else { '-' }).collect()
}

pub fn valid_id(id: &str) -> bool {
    !id.is_empty() && id.len() <= 64 && id.chars().all(|c| c.is_ascii_hexdigit() || c == '-')
}

pub fn transcript_exists(cwd: &str, id: &str) -> bool {
    valid_id(id)
        && claude_dir().is_some_and(|d| d.join("projects").join(project_key(cwd)).join(format!("{id}.jsonl")).is_file())
}

pub fn transcript_path(cwd: &str, id: &str) -> Option<std::path::PathBuf> {
    if !valid_id(id) {
        return None;
    }
    claude_dir().map(|d| d.join("projects").join(project_key(cwd)).join(format!("{id}.jsonl")))
}

pub fn transcript_folder(path: &Path) -> Option<String> {
    let key = path.parent()?.file_name()?.to_str()?;
    if path.parent()?.parent()?.file_name()? != "projects" || path.extension()? != "jsonl" {
        return None;
    }
    let mut r = BufReader::new(std::fs::File::open(path).ok()?.take(HEAD_BYTES));
    let mut buf = Vec::new();
    loop {
        buf.clear();
        if r.read_until(b'\n', &mut buf).ok()? == 0 {
            return None;
        }
        if buf.len() > BIG_LINE {
            continue;
        }
        let Ok(j) = Json::parse(&String::from_utf8_lossy(&buf)) else { continue };
        let cwd = j.get("cwd").and_then(Json::str).unwrap_or("");
        if !cwd.is_empty() && project_key(cwd) == key && Path::new(cwd).is_dir() {
            return Some(cwd.to_string());
        }
    }
}

pub fn folder_in(projects: &Path, saved: &str, id: &str) -> Option<String> {
    if !valid_id(id) {
        return None;
    }
    let name = format!("{id}.jsonl");
    if projects.join(project_key(saved)).join(&name).is_file() {
        return Some(saved.to_string());
    }
    let dirs = std::fs::read_dir(projects).ok()?;
    dirs.flatten().map(|e| e.path().join(&name)).filter(|p| p.is_file()).find_map(|p| transcript_folder(&p))
}

pub fn resume_args(args: &[String], id: &str) -> Vec<String> {
    let mut out = vec![];
    let mut it = args.iter();
    while let Some(a) = it.next() {
        match a.as_str() {
            "--resume" | "-r" => {
                if it.as_slice().first().is_some_and(|v| !v.starts_with('-')) {
                    it.next();
                }
            }
            "--continue" | "-c" => {}
            s if s.starts_with("--resume=") => {}
            _ => out.push(a.clone()),
        }
    }
    out.push("--resume".into());
    out.push(id.into());
    out
}

pub fn without_resume(args: &[String]) -> Vec<String> {
    let mut a = resume_args(args, "x");
    a.truncate(a.len() - 2);
    a
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_config_directory_is_the_one_of_places_on_windows_and_unchanged_on_unix() {
        let value = |i: usize, name: &str| [None, Some(OsString::new()), Some(OsString::from(name))][i].clone();
        let mut cases = 0;
        for ci in 0..3 {
            for hi in 0..3 {
                for pi in 0..3 {
                    let (c, h, p) = (value(ci, "C"), value(hi, "H"), value(pi, "P"));
                    let places = crate::toolset::Places::of(c.clone(), h.clone(), p.clone(), true);
                    assert_eq!(dir_of(c.clone(), h.clone(), p.clone(), true), places.map(|p| p.config_dir));
                    let before = match c.clone().filter(|v| !v.is_empty()) {
                        Some(d) => Some(PathBuf::from(d)),
                        None => h.clone().or_else(|| p.clone()).map(|home| PathBuf::from(home).join(".claude")),
                    };
                    assert_eq!(dir_of(c.clone(), h.clone(), p.clone(), false), before, "Unix {c:?} {h:?} {p:?}");
                    cases += 1;
                }
            }
        }
        assert_eq!(cases, 27);
        let (h, p) = (Some(OsString::from("H")), Some(OsString::from("P")));
        assert_eq!(dir_of(None, h.clone(), p.clone(), true), Some(PathBuf::from("P").join(".claude")));
        assert_eq!(dir_of(None, h, p, false), Some(PathBuf::from("H").join(".claude")));
    }

    #[test]
    fn a_conversation_is_found_in_the_folder_claude_ran_in_when_the_tab_saved_another() {
        let d = haetty_testkit::run_dir("resume-folder");
        let projects = d.join("projects");
        let (shell, work) = (d.join("system32"), d.join("work tree"));
        std::fs::create_dir_all(&shell).unwrap();
        std::fs::create_dir_all(&work).unwrap();
        let (shell, work) = (shell.to_str().unwrap().to_string(), work.to_str().unwrap().to_string());
        let id = "b080398c-82e5-41a0-bb86-53768c4dff6a";
        let json = |s: &str| s.replace('\\', "\\\\");
        let put = |key: &str, cwd: &str| {
            let dir = projects.join(key);
            std::fs::create_dir_all(&dir).unwrap();
            let lines = [
                r#"{"type":"file-history-snapshot","messageId":"m"}"#.to_string(),
                "{not json".to_string(),
                format!(r#"{{"type":"user","cwd":"{}","sessionId":"{id}","message":{{"content":"hi"}}}}"#, json(cwd)),
            ];
            std::fs::write(dir.join(format!("{id}.jsonl")), lines.join("\n") + "\n").unwrap();
            dir.join(format!("{id}.jsonl"))
        };
        assert_eq!(folder_in(&projects, &shell, id), None, "no transcript anywhere");
        let file = put(&project_key(&work), &work);
        assert_eq!(transcript_folder(&file).as_deref(), Some(work.as_str()));
        assert_eq!(folder_in(&projects, &shell, id).as_deref(), Some(work.as_str()), "found beside the saved folder");
        assert_eq!(folder_in(&projects, &work, id).as_deref(), Some(work.as_str()));
        assert_eq!(folder_in(&projects, &shell, "../x"), None);
        std::fs::remove_dir_all(projects.join(project_key(&work))).unwrap();
        put("C--elsewhere", &work);
        assert_eq!(folder_in(&projects, &shell, id), None, "a folder that does not name the transcript's project");
        std::fs::remove_dir_all(projects.join("C--elsewhere")).unwrap();
        put(&project_key(&work), &work);
        std::fs::remove_dir_all(&work).unwrap();
        assert_eq!(folder_in(&projects, &shell, id), None, "claude's folder is gone");
        put(&project_key(&shell), &shell);
        assert_eq!(folder_in(&projects, &shell, id).as_deref(), Some(shell.as_str()), "the saved folder first");
        let outside = d.join(format!("{id}.jsonl"));
        std::fs::write(&outside, format!(r#"{{"cwd":"{}"}}"#, json(&shell))).unwrap();
        assert_eq!(transcript_folder(&outside), None, "only a transcript under projects");
        haetty_testkit::remove_dir_all(&d);
    }

    #[test]
    fn resume_arguments_and_project_keys() {
        assert_eq!(project_key("/home/a/my proj.x"), "-home-a-my-proj-x");
        assert_eq!(project_key(r"C:\Users\a\p"), "C--Users-a-p");
        let a: Vec<String> =
            ["--model", "opus", "-c", "--resume", "old-id", "--verbose"].iter().map(|s| s.to_string()).collect();
        assert_eq!(resume_args(&a, "abc-1"), ["--model", "opus", "--verbose", "--resume", "abc-1"]);
        assert!(valid_id("0f0fc5c9-9b5a-4538-81fb-def23b2a894b") && !valid_id("../x") && !valid_id(""));
        let d = haetty_testkit::run_dir("resume");
        let id = "0f0fc5c9-9b5a-4538-81fb-def23b2a894b";
        let p = d.join("projects").join(project_key("/tmp/p"));
        std::fs::create_dir_all(&p).unwrap();
        std::fs::write(p.join(format!("{id}.jsonl")), "").unwrap();
        // SAFETY of the env change: only this test reads CLAUDE_CONFIG_DIR.
        std::env::set_var("CLAUDE_CONFIG_DIR", &d);
        assert!(transcript_exists("/tmp/p", id));
        assert!(!transcript_exists("/tmp/q", id));
        std::env::remove_var("CLAUDE_CONFIG_DIR");
        haetty_testkit::remove_dir_all(&d);
    }
}
