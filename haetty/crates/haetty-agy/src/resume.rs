use std::ffi::OsString;
use std::path::PathBuf;

pub const AGY_DIR_ENV: &str = "HAETTY_AGY_DIR";

pub fn config_dir() -> Option<PathBuf> {
    let var = std::env::var_os;
    config_dir_of(var(AGY_DIR_ENV), var("CLAUDE_CONFIG_DIR"), var("HOME"), var("USERPROFILE"), cfg!(windows))
}

fn config_dir_of(
    agy_override: Option<OsString>,
    claude_config: Option<OsString>,
    home: Option<OsString>,
    profile: Option<OsString>,
    windows: bool,
) -> Option<PathBuf> {
    let set = |v: Option<OsString>| v.filter(|v| !v.is_empty()).map(PathBuf::from);
    let beside = |d: PathBuf| d.parent().map_or_else(|| d.clone(), |p| p.to_path_buf());
    if let Some(agy_dir) = set(agy_override) {
        return Some(beside(agy_dir).join("config"));
    }
    let home = match set(claude_config) {
        Some(claude) => beside(claude),
        None if windows => set(profile).or_else(|| set(home))?,
        None => set(home).or_else(|| set(profile))?,
    };
    Some(home.join(".gemini").join("config"))
}

pub fn valid_id(id: &str) -> bool {
    haetty_cc::resume::valid_id(id)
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
    fn the_hooks_folder_follows_claude_config_dir_when_set() {
        let real = || Some(OsString::from("/home/real"));
        let isolated = config_dir_of(None, Some(OsString::from("/tmp/haetty-run/claude")), real(), real(), true);
        assert_eq!(isolated, Some(PathBuf::from("/tmp/haetty-run/.gemini/config")));
        assert_eq!(config_dir_of(None, None, real(), None, true), Some(PathBuf::from("/home/real/.gemini/config")));
    }

    #[test]
    fn replaces_prior_resume_or_conversation_flags() {
        let args: Vec<String> =
            ["--model", "carbon", "--conversation", "old", "-c"].into_iter().map(String::from).collect();
        assert_eq!(without_resume(&args), ["--model", "carbon"]);
        assert_eq!(resume_args(&args, "new-id"), ["--model", "carbon", "--resume", "new-id"]);
    }
}
