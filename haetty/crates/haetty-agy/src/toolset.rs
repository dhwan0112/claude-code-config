use std::path::{Path, PathBuf};

use haetty_proto::query::{Scope, Server, Toolset};

use crate::json::Json;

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

fn servers_of(root: &Json, out: &mut Vec<Server>) {
    let map = root.get("mcpServers").or(Some(root));
    let Some(Json::Obj(m)) = map else { return };
    for (name, v) in m {
        if !matches!(v, Json::Obj(_)) {
            continue;
        }
        if v.get("command").is_none() && v.get("url").is_none() && v.get("serverUrl").is_none() {
            continue;
        }
        if out.iter().any(|s| s.name == *name && s.scope == Scope::Project) {
            continue;
        }
        let transport = match v.get("type").and_then(Json::str) {
            Some(t) => t.to_string(),
            None if v.get("url").is_some() || v.get("serverUrl").is_some() => "http".into(),
            None => "stdio".into(),
        };
        out.push(Server { name: name.clone(), scope: Scope::Project, transport });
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

fn home_dir() -> Option<PathBuf> {
    let set = |k: &str| std::env::var_os(k).filter(|v| !v.is_empty()).map(PathBuf::from);
    if cfg!(windows) {
        set("USERPROFILE").or_else(|| set("HOME"))
    } else {
        set("HOME").or_else(|| set("USERPROFILE"))
    }
}

pub fn merge_into(t: &mut Toolset, dir: &Path) {
    merge_into_with_home(t, dir, home_dir().as_deref());
}

pub fn merge_into_with_home(t: &mut Toolset, dir: &Path, home: Option<&Path>) {
    let root = haetty_cc::toolset::project_root(dir);
    for anc in up_to(dir, &root) {
        if home.is_some_and(|h| haetty_proto::paths::same_folder_spelling(anc, h)) {
            continue;
        }
        let base = anc.join(".agents");
        t.skills = t.skills.saturating_add(skills_in(&base.join("skills")));
        t.plugins = t.plugins.saturating_add(plugins_in(&base.join("plugins")));
        if let Some(j) = read_json(&base.join("hooks.json"), &mut t.unreadable) {
            hooks_of(&j, &mut t.hooks);
        }
        if let Some(j) = read_json(&base.join("mcp_config.json"), &mut t.unreadable) {
            servers_of(&j, &mut t.servers);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_only_the_projects_agents_folder_and_keeps_no_secrets() {
        let dir = haetty_testkit::run_dir("agy-toolset");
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
        for outside in [dir.join(".agents/skills/global"), dir.join(".gemini/config/skills/global")] {
            std::fs::create_dir_all(&outside).unwrap();
            std::fs::write(outside.join("SKILL.md"), "# global\n").unwrap();
        }
        std::fs::write(dir.join(".gemini/config/hooks.json"), r#"{"x":{"Stop":[{"command":"x"}]}}"#).unwrap();

        let mut t = Toolset { root: repo.clone(), ..Toolset::default() };
        merge_into(&mut t, &repo.join("src"));
        assert_eq!(t.skills, 1);
        assert_eq!(t.plugins, 1);
        assert_eq!(t.hooks, vec![("SessionStart".into(), 1), ("PreToolUse".into(), 1)]);
        assert_eq!(t.servers.len(), 1);
        assert_eq!((t.servers[0].name.as_str(), t.servers[0].scope), ("local-db", Scope::Project));
        assert!(!format!("{t:?}").contains("never"));

        let mut at_home = Toolset { root: dir.clone(), ..Toolset::default() };
        merge_into_with_home(&mut at_home, &dir, Some(&dir));
        assert_eq!(at_home.skills, 0, "a tab opened in the home folder does not read ~/.agents");
        haetty_testkit::remove_dir_all(&dir);
    }
}
