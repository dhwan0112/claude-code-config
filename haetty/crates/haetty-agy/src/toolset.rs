use std::path::{Path, PathBuf};

use haetty_proto::query::{Scope, Server, Toolset};

use crate::json::Json;
use crate::resume::Places;

const HOOK_EVENTS: &[&str] = &["SessionStart", "PreInvocation", "PreToolUse", "PostToolUse", "PostInvocation", "Stop"];

fn read_json(path: &Path, unreadable: &mut Vec<PathBuf>) -> Option<Json> {
    let text = match std::fs::read_to_string(path) {
        Ok(t) => t,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return None,
        Err(_) => {
            unreadable.push(path.to_path_buf());
            return None;
        }
    };
    match Json::parse(&text) {
        Ok(j) => Some(j),
        Err(_) => {
            unreadable.push(path.to_path_buf());
            None
        }
    }
}

fn skills_in(dir: &Path) -> usize {
    let Ok(rd) = std::fs::read_dir(dir) else { return 0 };
    rd.flatten().filter(|e| e.path().join("SKILL.md").is_file()).count()
}

fn plugins_in(dir: &Path) -> usize {
    let Ok(rd) = std::fs::read_dir(dir) else { return 0 };
    rd.flatten().filter(|e| e.path().join("plugin.json").is_file()).count()
}

fn servers_of(root: &Json, scope: Scope, out: &mut Vec<Server>) {
    let map = root.get("mcpServers").or(Some(root));
    let Some(Json::Obj(m)) = map else { return };
    for (name, v) in m {
        if !matches!(v, Json::Obj(_)) {
            continue;
        }
        if v.get("command").is_none() && v.get("url").is_none() && v.get("serverUrl").is_none() {
            continue;
        }
        if out.iter().any(|s| s.name == *name && s.scope == scope) {
            continue;
        }
        let transport = match v.get("type").and_then(Json::str) {
            Some(t) => t.to_string(),
            None if v.get("url").is_some() || v.get("serverUrl").is_some() => "http".into(),
            None => "stdio".into(),
        };
        out.push(Server { name: name.clone(), scope, transport });
    }
}

fn hooks_of(root: &Json, out: &mut Vec<(String, usize)>) {
    let Json::Obj(named) = root else { return };
    for (_, spec) in named {
        if spec.get("enabled").and_then(Json::bool) == Some(false) {
            continue;
        }
        for &ev in HOOK_EVENTS {
            let count: usize = match spec.get(ev).and_then(Json::arr) {
                Some(arr) => arr.iter().map(|item| item.get("hooks").and_then(Json::arr).map_or(1, |h| h.len())).sum(),
                None => 0,
            };
            if count == 0 {
                continue;
            }
            match out.iter_mut().find(|(h, _)| h == ev) {
                Some((_, n)) => *n = n.saturating_add(count),
                None => out.push((ev.to_string(), count)),
            }
        }
    }
}

fn up_to<'a>(dir: &'a Path, root: &'a Path) -> Vec<&'a Path> {
    let mut out = vec![];
    for d in dir.ancestors() {
        out.push(d);
        if d == root {
            break;
        }
    }
    out
}

pub fn merge_into(t: &mut Toolset, places: &Places, dir: &Path) {
    let root = haetty_cc::toolset::project_root(dir);
    for anc in up_to(dir, &root) {
        for dot in [".agents", ".agent"] {
            let base = anc.join(dot);
            t.skills = t.skills.saturating_add(skills_in(&base.join("skills")));
            t.plugins = t.plugins.saturating_add(plugins_in(&base.join("plugins")));
            if let Some(j) = read_json(&base.join("hooks.json"), &mut t.unreadable) {
                hooks_of(&j, &mut t.hooks);
            }
            if let Some(j) = read_json(&base.join("mcp_config.json"), &mut t.unreadable) {
                servers_of(&j, Scope::Project, &mut t.servers);
            }
        }
    }
    t.skills = t.skills.saturating_add(skills_in(&places.agents_dir.join("skills")));
    t.skills = t.skills.saturating_add(skills_in(&places.config_dir.join("skills")));
    t.plugins = t.plugins.saturating_add(plugins_in(&places.config_dir.join("plugins")));
    if let Some(j) = read_json(&places.config_dir.join("hooks.json"), &mut t.unreadable) {
        hooks_of(&j, &mut t.hooks);
    }
    for mcp_path in [places.config_dir.join("mcp_config.json"), places.agy_dir.join("mcp_config.json")] {
        if let Some(j) = read_json(&mcp_path, &mut t.unreadable) {
            servers_of(&j, Scope::User, &mut t.servers);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::ffi::OsString;

    #[test]
    fn scans_agy_skills_plugins_hooks_and_mcp_names_without_reading_secrets() {
        let dir = haetty_testkit::run_dir("agy-toolset");
        let home = dir.join("home");
        let repo = dir.join("repo");
        std::fs::create_dir_all(repo.join(".git")).unwrap();
        std::fs::create_dir_all(repo.join(".agents/skills/my-skill")).unwrap();
        std::fs::write(repo.join(".agents/skills/my-skill/SKILL.md"), "# skill\n").unwrap();
        std::fs::create_dir_all(repo.join(".agents/plugins/team-kit")).unwrap();
        std::fs::write(repo.join(".agents/plugins/team-kit/plugin.json"), r#"{"name":"team-kit"}"#).unwrap();
        std::fs::write(
            repo.join(".agents/hooks.json"),
            r#"{"haetty":{"SessionStart":[{"command":"x"}],"PreToolUse":[{"matcher":".*","hooks":[{"command":"x"}]}]}}"#,
        )
        .unwrap();
        std::fs::write(
            repo.join(".agents/mcp_config.json"),
            r#"{"mcpServers":{"local-db":{"command":"db","env":{"SECRET":"never"}}}}"#,
        )
        .unwrap();
        std::fs::create_dir_all(home.join(".agents/skills/global-skill")).unwrap();
        std::fs::write(home.join(".agents/skills/global-skill/SKILL.md"), "# global\n").unwrap();

        let places =
            Places::of(None, None, Some(OsString::from(&home)), Some(OsString::from(&home)), cfg!(windows)).unwrap();
        let mut t = Toolset { root: repo.clone(), ..Toolset::default() };
        merge_into(&mut t, &places, &repo);
        assert_eq!(t.skills, 2);
        assert_eq!(t.plugins, 1);
        assert_eq!(t.hooks, vec![("SessionStart".into(), 1), ("PreToolUse".into(), 1)]);
        assert_eq!(t.servers.len(), 1);
        assert_eq!((t.servers[0].name.as_str(), t.servers[0].scope), ("local-db", Scope::Project));
        assert!(!format!("{t:?}").contains("never"));
        haetty_testkit::remove_dir_all(&dir);
    }
}
