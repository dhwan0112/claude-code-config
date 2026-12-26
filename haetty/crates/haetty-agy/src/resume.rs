use std::ffi::OsString;
use std::io::{BufRead, BufReader, Read};
use std::path::{Path, PathBuf};

use crate::json::Json;

const HEAD_BYTES: u64 = 4 << 20;
const BIG_LINE: usize = 1 << 20;

pub const AGY_DIR_ENV: &str = "HAETTY_AGY_DIR";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Places {
    pub home_dir: PathBuf,
    pub agy_dir: PathBuf,
    pub config_dir: PathBuf,
    pub agents_dir: PathBuf,
}

impl Places {
    pub fn from_env() -> Option<Places> {
        let var = std::env::var_os;
        Places::of(var(AGY_DIR_ENV), var("CLAUDE_CONFIG_DIR"), var("HOME"), var("USERPROFILE"), cfg!(windows))
    }

    pub fn of(
        agy_override: Option<OsString>,
        claude_config: Option<OsString>,
        home: Option<OsString>,
        profile: Option<OsString>,
        windows: bool,
    ) -> Option<Places> {
        let set = |v: Option<OsString>| v.filter(|v| !v.is_empty());
        if let Some(d) = set(agy_override) {
            let agy_dir = PathBuf::from(d);
            let gemini = agy_dir.parent().unwrap_or(&agy_dir).to_path_buf();
            let home_dir = gemini.parent().unwrap_or(&gemini).to_path_buf();
            return Some(Places {
                config_dir: gemini.join("config"),
                agents_dir: home_dir.join(".agents"),
                home_dir,
                agy_dir,
            });
        }
        if let Some(cc) = set(claude_config) {
            let cc_path = PathBuf::from(cc);
            let fake_home = cc_path.parent().unwrap_or(&cc_path).to_path_buf();
            let gemini = fake_home.join(".gemini");
            return Some(Places {
                agy_dir: gemini.join("antigravity-cli"),
                config_dir: gemini.join("config"),
                agents_dir: fake_home.join(".agents"),
                home_dir: fake_home,
            });
        }
        let home_os = if windows { set(profile).or_else(|| set(home)) } else { set(home).or_else(|| set(profile)) };
        let home_dir = PathBuf::from(home_os?);
        let gemini = home_dir.join(".gemini");
        Some(Places {
            agy_dir: gemini.join("antigravity-cli"),
            config_dir: gemini.join("config"),
            agents_dir: home_dir.join(".agents"),
            home_dir,
        })
    }
}

pub fn agy_dir() -> Option<PathBuf> {
    Places::from_env().map(|p| p.agy_dir)
}

pub fn brain_dir() -> Option<PathBuf> {
    agy_dir().map(|d| d.join("brain"))
}

pub fn valid_id(id: &str) -> bool {
    haetty_cc::resume::valid_id(id)
}

pub fn transcript_path_in(brain: &Path, id: &str) -> Option<PathBuf> {
    if !valid_id(id) {
        return None;
    }
    Some(brain.join(id).join(".system_generated").join("logs").join("transcript.jsonl"))
}

pub fn transcript_path(id: &str) -> Option<PathBuf> {
    transcript_path_in(&brain_dir()?, id)
}

pub fn transcript_exists(id: &str) -> bool {
    transcript_path(id).is_some_and(|p| p.is_file())
}

pub fn is_agy_transcript(path: &Path) -> bool {
    path.file_name().and_then(|n| n.to_str()) == Some("transcript.jsonl")
        && path.parent().and_then(|p| p.file_name()).and_then(|n| n.to_str()) == Some("logs")
        && path.parent().and_then(|p| p.parent()).and_then(|p| p.file_name()).and_then(|n| n.to_str())
            == Some(".system_generated")
}

pub fn subagent_transcript_of(transcript: &str, id: &str) -> Option<PathBuf> {
    if !valid_id(id) {
        return None;
    }
    let p = Path::new(transcript);
    if is_agy_transcript(p) {
        let brain = p.parent()?.parent()?.parent()?.parent()?;
        return transcript_path_in(brain, id);
    }
    transcript_path(id).filter(|cand| cand.is_file())
}

pub fn extract_workspace_cwd(text: &str) -> Option<String> {
    for marker in ["Command Working Directory:", "Active Workspaces:"] {
        if let Some((_, rest)) = text.split_once(marker) {
            for line in rest.lines().take(3) {
                let cleaned = line.trim().trim_start_matches('-').trim();
                if !cleaned.is_empty() {
                    return Some(cleaned.to_string());
                }
            }
        }
    }
    None
}

pub fn transcript_folder(path: &Path) -> Option<String> {
    if !is_agy_transcript(path) {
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
        if let Some(c) = j.get("content").and_then(Json::str) {
            if let Some(dir) = extract_workspace_cwd(c).filter(|d| Path::new(d).is_dir()) {
                return Some(dir);
            }
        }
        if let Some(calls) = j.get("tool_calls").and_then(Json::arr) {
            for call in calls {
                if let Some(p) = call.at(&["args", "Path"]).or_else(|| call.at(&["args", "Cwd"])).and_then(Json::str) {
                    let trimmed = p.trim_matches('"');
                    let candidate = Path::new(trimmed);
                    let dir =
                        if candidate.is_dir() { Some(candidate) } else { candidate.parent().filter(|d| d.is_dir()) };
                    if let Some(d) = dir {
                        return Some(d.to_string_lossy().into_owned());
                    }
                }
            }
        }
    }
}

pub fn without_resume(args: &[String]) -> Vec<String> {
    let mut out = vec![];
    let mut it = args.iter();
    while let Some(a) = it.next() {
        match a.as_str() {
            "--resume" | "-r" | "--conversation" => {
                if it.as_slice().first().is_some_and(|v| !v.starts_with('-')) {
                    it.next();
                }
            }
            "--continue" | "-c" => {}
            s if s.starts_with("--resume=") || s.starts_with("--conversation=") => {}
            _ => out.push(a.clone()),
        }
    }
    out
}

pub fn resume_args(args: &[String], id: &str) -> Vec<String> {
    let mut out = without_resume(args);
    out.push("--resume".into());
    out.push(id.into());
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn places_isolates_under_claude_config_dir_when_set() {
        let p = Places::of(
            None,
            Some(OsString::from("/tmp/haetty-run/claude")),
            Some(OsString::from("/home/real")),
            Some(OsString::from(r"C:\Users\real")),
            true,
        )
        .unwrap();
        assert_eq!(p.agy_dir, PathBuf::from("/tmp/haetty-run/.gemini/antigravity-cli"));
        assert_eq!(p.agents_dir, PathBuf::from("/tmp/haetty-run/.agents"));
    }

    #[test]
    fn locates_subagent_transcript_beside_parent_brain_entry() {
        let parent = "/home/u/.gemini/antigravity-cli/brain/1111-2222/.system_generated/logs/transcript.jsonl";
        assert!(is_agy_transcript(Path::new(parent)));
        assert_eq!(
            subagent_transcript_of(parent, "aaaa-bbbb"),
            Some(PathBuf::from(
                "/home/u/.gemini/antigravity-cli/brain/aaaa-bbbb/.system_generated/logs/transcript.jsonl"
            ))
        );
    }

    #[test]
    fn replaces_prior_resume_or_conversation_flags() {
        let args: Vec<String> =
            ["--model", "carbon", "--conversation", "old", "-c"].into_iter().map(String::from).collect();
        assert_eq!(without_resume(&args), ["--model", "carbon"]);
        assert_eq!(resume_args(&args, "new-id"), ["--model", "carbon", "--resume", "new-id"]);
    }
}
