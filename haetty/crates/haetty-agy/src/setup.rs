use std::path::{Path, PathBuf};

use crate::json::Json;
use crate::resume::Places;
use crate::settings;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    Print,
    Install,
    Uninstall,
}

pub const USAGE: &str = "usage: haetty hook --agy-hooks [--print | --install | --uninstall]";

pub fn parse_args(args: &[String]) -> Result<Action, String> {
    match args {
        [] => Ok(Action::Print),
        [f] if f == "--print" => Ok(Action::Print),
        [f] if f == "--install" => Ok(Action::Install),
        [f] if f == "--uninstall" => Ok(Action::Uninstall),
        _ => Err(USAGE.into()),
    }
}

pub fn hooks_path() -> Result<PathBuf, String> {
    let p = Places::from_env().ok_or_else(|| "cannot resolve user home directory for ~/.gemini/config".to_string())?;
    Ok(p.config_dir.join("hooks.json"))
}

pub fn apply_at(action: Action, path: &Path, hook_exe: &str) -> Result<String, String> {
    let existing = match std::fs::read_to_string(path) {
        Ok(t) if !t.trim().is_empty() => Some(Json::parse(&t).map_err(|e| format!("{}: {e}", path.display()))?),
        Ok(_) => None,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
        Err(e) => return Err(format!("{}: {e}", path.display())),
    };
    match action {
        Action::Print => {
            let merged = settings::merge_hooks(existing, hook_exe)?;
            Ok(merged.to_string())
        }
        Action::Install => {
            if let Some(parent) = path.parent() {
                std::fs::create_dir_all(parent).map_err(|e| format!("{}: {e}", parent.display()))?;
            }
            if path.is_file() {
                let bak = path.with_extension("json.bak");
                std::fs::copy(path, &bak).map_err(|e| format!("{}: {e}", bak.display()))?;
            }
            let merged = settings::merge_hooks(existing, hook_exe)?;
            let tmp = path.with_extension(format!("json.tmp-{}", std::process::id()));
            std::fs::write(&tmp, format!("{merged}\n")).map_err(|e| format!("{}: {e}", tmp.display()))?;
            std::fs::rename(&tmp, path).map_err(|e| {
                let _ = std::fs::remove_file(&tmp);
                format!("{}: {e}", path.display())
            })?;
            Ok(format!("installed haetty agy hooks in {}", path.display()))
        }
        Action::Uninstall => {
            let Some(cur) = existing else {
                return Ok(format!("no hooks file at {}", path.display()));
            };
            let (updated, removed) = settings::remove_hooks(cur)?;
            if !removed {
                return Ok(format!("no haetty block in {}", path.display()));
            }
            let bak = path.with_extension("json.bak");
            std::fs::copy(path, &bak).map_err(|e| format!("{}: {e}", bak.display()))?;
            let tmp = path.with_extension(format!("json.tmp-{}", std::process::id()));
            std::fs::write(&tmp, format!("{updated}\n")).map_err(|e| format!("{}: {e}", tmp.display()))?;
            std::fs::rename(&tmp, path).map_err(|e| {
                let _ = std::fs::remove_file(&tmp);
                format!("{}: {e}", path.display())
            })?;
            Ok(format!("removed haetty agy hooks from {}", path.display()))
        }
    }
}

pub fn run(args: &[String]) -> Result<String, String> {
    if (haetty_proto::product::env_os("TEST_TMP").is_some() || haetty_proto::product::env_os("RUN").is_some())
        && std::env::var_os(crate::resume::AGY_DIR_ENV).is_none()
        && std::env::var_os("CLAUDE_CONFIG_DIR").is_none()
    {
        return Err("refusing to touch real ~/.gemini/config inside a test environment".into());
    }
    let action = parse_args(args)?;
    let path = hooks_path()?;
    let exe = settings::preferred_hook_exe(&haetty_proto::product::exe_path());
    let safe = haetty_cc::settings::shell_safe_exe(&exe);
    apply_at(action, &path, &safe)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn prints_installs_with_backup_and_uninstalls_cleanly() {
        let dir = haetty_testkit::run_dir("agy-setup");
        let path = dir.join("config").join("hooks.json");
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, r#"{"user-lint":{"Stop":[{"command":"./lint.sh"}]}}"#).unwrap();

        let printed = apply_at(Action::Print, &path, "/opt/haetty/haetty").unwrap();
        assert!(printed.contains("\"haetty\"") && printed.contains("\"user-lint\""));
        assert!(!path.with_extension("json.bak").exists());

        let msg = apply_at(Action::Install, &path, "/opt/haetty/haetty").unwrap();
        assert!(msg.contains("installed"));
        assert!(path.with_extension("json.bak").is_file());
        let saved = std::fs::read_to_string(&path).unwrap();
        assert!(saved.contains("\"haetty\"") && saved.contains("\"user-lint\""));

        let rm = apply_at(Action::Uninstall, &path, "/opt/haetty/haetty").unwrap();
        assert!(rm.contains("removed"));
        let after = Json::parse(&std::fs::read_to_string(&path).unwrap()).unwrap();
        assert!(after.get("haetty").is_none());
        assert!(after.get("user-lint").is_some());
        haetty_testkit::remove_dir_all(&dir);
    }
}
