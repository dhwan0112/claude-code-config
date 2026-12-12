//! Reopening a Claude Code conversation in a restored tab: `--resume ID`
//! when Claude Code still has its transcript (after ccx's savetabs.sh). Only
//! the file's existence is checked; it is never read.

use std::ffi::OsString;
use std::path::PathBuf;

/// Claude Code's config directory: `CLAUDE_CONFIG_DIR`, else `~/.claude`.
pub fn claude_dir() -> Option<PathBuf> {
    let var = std::env::var_os;
    dir_of(var("CLAUDE_CONFIG_DIR"), var("HOME"), var("USERPROFILE"), cfg!(windows))
}

/// On Windows [`crate::toolset::Places::of`]'s folder; on Unix `CLAUDE_CONFIG_DIR`, else `HOME`'s (or without one
/// `USERPROFILE`'s) `.claude`, an empty home value taken as given.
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

/// Claude Code's project folder name: every character that is not ASCII
/// alphanumeric becomes `-`.
pub fn project_key(cwd: &str) -> String {
    cwd.chars().map(|c| if c.is_ascii_alphanumeric() { c } else { '-' }).collect()
}

pub fn valid_id(id: &str) -> bool {
    !id.is_empty() && id.len() <= 64 && id.chars().all(|c| c.is_ascii_hexdigit() || c == '-')
}

/// Whether the conversation `id` started in `cwd` can be resumed.
pub fn transcript_exists(cwd: &str, id: &str) -> bool {
    valid_id(id)
        && claude_dir().is_some_and(|d| d.join("projects").join(project_key(cwd)).join(format!("{id}.jsonl")).is_file())
}

/// Where Claude Code keeps a session's transcript (`<claude dir>/projects/<project key of cwd>/<id>.jsonl`); None
/// for an id that is not a session id, or with no home folder.
pub fn transcript_path(cwd: &str, id: &str) -> Option<std::path::PathBuf> {
    if !valid_id(id) {
        return None;
    }
    claude_dir().map(|d| d.join("projects").join(project_key(cwd)).join(format!("{id}.jsonl")))
}

/// Claude Code arguments for a restored tab: the saved ones without an
/// earlier resume/continue request, plus `--resume ID`.
pub fn resume_args(args: &[String], id: &str) -> Vec<String> {
    let mut out = vec![];
    let mut it = args.iter();
    while let Some(a) = it.next() {
        match a.as_str() {
            "--resume" | "-r" => {
                // Its value, if it has one (not another option).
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

/// Claude Code arguments without a resume or continue request.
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
