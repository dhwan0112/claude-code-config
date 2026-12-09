//! What Claude Code has connected for a project folder (stage P5): the MCP servers of its three scopes, the skills,
//! commands and subagents, the enabled plugins and the hook events. Read from Claude Code's own files, never written
//! (adding and removing go through `claude mcp`). Only names, scopes and transports are kept: no command line, URL,
//! header or environment value, which can hold keys. Whether a server connects cannot be known without starting it,
//! so its state is left to `claude mcp list` (Claude Code 2.1.334 starts every approved server to check it).

use std::ffi::OsString;
use std::path::{Path, PathBuf};

use crate::json::Json;
use crate::winpath::same_folder_with_or_without_prefix;

pub use haetty_proto::query::{Scope, Server, Toolset};

/// Claude Code's configuration folder and its `.claude.json`: `CLAUDE_CONFIG_DIR` when set, else `~/.claude` and
/// `~/.claude.json` ([`Places::of`]).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Places {
    pub config_dir: PathBuf,
    pub claude_json: PathBuf,
}

impl Places {
    pub fn from_env() -> Option<Places> {
        let var = std::env::var_os;
        Places::of(var("CLAUDE_CONFIG_DIR"), var("HOME"), var("USERPROFILE"), cfg!(windows))
    }

    /// From the values of `CLAUDE_CONFIG_DIR`, `HOME` and `USERPROFILE`: `CLAUDE_CONFIG_DIR` itself, with
    /// `.claude.json` inside it; else the home folder's `.claude` and `.claude.json`. The home folder on Windows is
    /// `USERPROFILE` (Claude Code's documented `~`), `HOME` only without one, an empty value counting as missing; on
    /// Unix `HOME`, else `USERPROFILE`, and none when the one taken is empty.
    pub fn of(
        config: Option<OsString>,
        home: Option<OsString>,
        profile: Option<OsString>,
        windows: bool,
    ) -> Option<Places> {
        let set = |v: Option<OsString>| v.filter(|v| !v.is_empty());
        if let Some(d) = set(config) {
            let d = PathBuf::from(d);
            return Some(Places { claude_json: d.join(".claude.json"), config_dir: d });
        }
        let home = if windows { set(profile).or(set(home)) } else { set(home.or(profile)) };
        let home = PathBuf::from(home?);
        Some(Places { config_dir: home.join(".claude"), claude_json: home.join(".claude.json") })
    }
}

/// Whether two paths name one folder or file: equal as paths, or on Windows in another spelling (`crate::winpath`).
fn same_place(a: &Path, b: &Path) -> bool {
    a == b || same_folder_with_or_without_prefix(a, &b.to_string_lossy())
}

/// The git top folder of `dir` (a `.git` folder or file), else `dir`.
pub fn project_root(dir: &Path) -> PathBuf {
    dir.ancestors().find(|d| d.join(".git").exists()).unwrap_or(dir).to_path_buf()
}

/// `dir` and its parents up to `root` (`dir` first).
fn up_to<'a>(dir: &'a Path, root: &'a Path) -> impl Iterator<Item = &'a Path> {
    let mut done = false;
    dir.ancestors().take_while(move |d| {
        let go = !done;
        done = done || *d == root;
        go
    })
}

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

fn servers_of(map: Option<&Json>, scope: Scope, out: &mut Vec<Server>) {
    let Some(Json::Obj(m)) = map else { return };
    for (name, v) in m {
        if out.iter().any(|s| s.name == *name && s.scope == scope) {
            continue;
        }
        let transport = match v.get("type").and_then(Json::str) {
            Some(t) => t.to_string(),
            None if v.get("url").is_some() => "http".into(),
            None => "stdio".into(),
        };
        out.push(Server { name: name.clone(), scope, transport });
    }
}

/// The `SKILL.md` files one level under `dir`.
fn skills_in(dir: &Path) -> usize {
    let Ok(rd) = std::fs::read_dir(dir) else { return 0 };
    rd.flatten().filter(|e| e.path().join("SKILL.md").is_file()).count()
}

/// Markdown files under `dir`, at most `depth` folders down; `agent`: only those whose front matter has a name and a
/// description (Claude Code skips the others).
fn markdown_in(dir: &Path, depth: usize, agent: bool) -> usize {
    let Ok(rd) = std::fs::read_dir(dir) else { return 0 };
    let mut n = 0;
    for e in rd.flatten() {
        let p = e.path();
        let Ok(ft) = e.file_type() else { continue };
        if ft.is_dir() && depth > 0 {
            n += markdown_in(&p, depth - 1, agent);
        } else if p.extension().is_some_and(|x| x == "md") && (!agent || is_agent(&p)) {
            n += 1;
        }
    }
    n
}

fn is_agent(p: &Path) -> bool {
    let Ok(text) = std::fs::read_to_string(p) else { return false };
    let mut lines = text.lines();
    if lines.next().map(str::trim_end) != Some("---") {
        return false;
    }
    let head: Vec<&str> = lines.take_while(|l| l.trim_end() != "---").collect();
    let has = |k: &str| head.iter().any(|l| l.strip_prefix(k).is_some_and(|r| r.starts_with(':')));
    has("name") && has("description")
}

/// Reads what Claude Code has connected for the folder `dir` (a tab's folder).
pub fn scan(places: &Places, dir: &Path) -> Toolset {
    let root = project_root(dir);
    let mut t = Toolset { root: root.clone(), ..Toolset::default() };
    let mut unreadable = vec![];
    let state = read_json(&places.claude_json, &mut unreadable);
    if let Some(Json::Obj(projects)) = state.as_ref().and_then(|s| s.get("projects")) {
        for d in [dir, root.as_path()] {
            for (_, p) in projects.iter().filter(|(key, _)| same_folder_with_or_without_prefix(d, key)) {
                servers_of(p.get("mcpServers"), Scope::Local, &mut t.servers);
            }
        }
    }
    for d in up_to(dir, &root) {
        let mcp = read_json(&d.join(".mcp.json"), &mut unreadable);
        servers_of(mcp.as_ref().and_then(|m| m.get("mcpServers")), Scope::Project, &mut t.servers);
    }
    servers_of(state.as_ref().and_then(|s| s.get("mcpServers")), Scope::User, &mut t.servers);

    let user = &places.config_dir;
    t.skills = skills_in(&user.join("skills"));
    t.commands = markdown_in(&user.join("commands"), 4, false);
    t.agents = markdown_in(&user.join("agents"), 4, true);
    for d in up_to(dir, &root) {
        let c = d.join(".claude");
        if same_place(&c, user) {
            continue;
        }
        t.skills += skills_in(&c.join("skills"));
        t.commands += markdown_in(&c.join("commands"), 4, false);
        t.agents += markdown_in(&c.join("agents"), 4, true);
    }

    let mut plugins: Vec<(String, bool)> = vec![];
    let settings =
        [user.join("settings.json"), root.join(".claude/settings.json"), root.join(".claude/settings.local.json")];
    for (n, path) in settings.iter().enumerate() {
        if settings[..n].iter().any(|read| same_place(read, path)) {
            continue;
        }
        let Some(s) = read_json(path, &mut unreadable) else { continue };
        if let Some(Json::Obj(m)) = s.get("enabledPlugins") {
            for (k, v) in m {
                let on = v.bool().unwrap_or(false);
                match plugins.iter_mut().find(|(n, _)| n == k) {
                    Some(slot) => slot.1 = on,
                    None => plugins.push((k.clone(), on)),
                }
            }
        }
        if let Some(Json::Obj(events)) = s.get("hooks") {
            for (event, groups) in events {
                let n: usize = groups
                    .arr()
                    .unwrap_or_default()
                    .iter()
                    .map(|g| g.get("hooks").and_then(Json::arr).map_or(0, <[Json]>::len))
                    .sum();
                match t.hooks.iter_mut().find(|(e, _)| e == event) {
                    Some(slot) => slot.1 += n,
                    None => t.hooks.push((event.clone(), n)),
                }
            }
        }
    }
    t.plugins = plugins.iter().filter(|(_, on)| *on).count();
    t.unreadable = unreadable;
    t
}

#[cfg(test)]
mod tests {
    use super::*;

    fn write(p: &Path, text: &str) {
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, text).unwrap();
    }

    #[test]
    fn servers_by_scope_and_counts_without_values() {
        let d = haetty_testkit::run_dir("toolset");
        let _ = std::fs::remove_dir_all(&d);
        let home = d.join("home");
        let proj = d.join("proj");
        let sub = proj.join("crates/a");
        std::fs::create_dir_all(proj.join(".git")).unwrap();
        std::fs::create_dir_all(&sub).unwrap();
        let places = Places { config_dir: home.join(".claude"), claude_json: home.join(".claude.json") };
        let proj_key = proj.display().to_string();
        write(
            &places.claude_json,
            &format!(
                r#"{{"oauthAccount":{{"emailAddress":"x"}},"mcpServers":{{"u1":{{"type":"stdio","command":"/bin/u1","env":{{"KEY":"secret-u"}}}},"both":{{"command":"b"}}}},
                "projects":{{{proj_key:?}:{{"mcpServers":{{"l1":{{"type":"http","url":"https://h/?token=secret-l","headers":{{"Authorization":"secret-h"}}}},"both":{{"command":"b"}}}}}},
                "/elsewhere":{{"mcpServers":{{"other":{{"command":"o"}}}}}}}}}}"#,
            ),
        );
        write(&proj.join(".mcp.json"), r#"{"mcpServers":{"p1":{"url":"https://p"},"p2":{"type":"sse","url":"u"}}}"#);
        write(&sub.join(".mcp.json"), r#"{"mcpServers":{"p3":{"command":"c"},"p1":{"command":"dup"}}}"#);
        write(&home.join(".claude/skills/s1/SKILL.md"), "x");
        write(&home.join(".claude/skills/not-a-skill/README.md"), "x");
        write(&proj.join(".claude/skills/s2/SKILL.md"), "x");
        write(&sub.join(".claude/skills/s3/SKILL.md"), "x");
        write(&home.join(".claude/commands/c1.md"), "x");
        write(&proj.join(".claude/commands/deep/c2.md"), "x");
        write(&home.join(".claude/agents/a1.md"), "---\nname: a1\ndescription: one\n---\nbody");
        write(&home.join(".claude/agents/broken.md"), "---\nname: b\n---\nno description");
        write(&proj.join(".claude/agents/team/a2.md"), "---\nname: a2\ndescription: two\nmodel: haiku\n---\n");
        write(
            &home.join(".claude/settings.json"),
            r#"{"enabledPlugins":{"x@m":true,"y@m":true},"hooks":{"Stop":[{"hooks":[{"type":"command","command":"secret-cmd"}]}]}}"#,
        );
        write(
            &proj.join(".claude/settings.json"),
            r#"{"enabledPlugins":{"y@m":false},"hooks":{"PreToolUse":[{"matcher":"Bash","hooks":[{"type":"command"},{"type":"command"}]}],"Stop":[{"hooks":[{"type":"command"}]}]}}"#,
        );
        write(&proj.join(".claude/settings.local.json"), "{not json");

        let t = scan(&places, &sub);
        assert_eq!(t.root, proj);
        let got: Vec<(&str, &str, &str)> =
            t.servers.iter().map(|s| (s.name.as_str(), s.scope.name(), s.transport.as_str())).collect();
        assert_eq!(
            got,
            [
                ("l1", "local", "http"),
                ("both", "local", "stdio"),
                ("p3", "project", "stdio"),
                ("p1", "project", "stdio"),
                ("p2", "project", "sse"),
                ("u1", "user", "stdio"),
                ("both", "user", "stdio"),
            ]
        );
        assert_eq!((t.skills, t.commands, t.agents, t.plugins), (3, 2, 2, 1));
        assert_eq!(t.hooks, [("Stop".to_string(), 2), ("PreToolUse".to_string(), 2)]);
        assert_eq!(t.unreadable, [proj.join(".claude/settings.local.json")]);
        assert!(!format!("{t:?}").contains("secret"), "no value of a server, a hook or a header is kept");

        let empty = scan(&Places { config_dir: d.join("none/.claude"), claude_json: d.join("none/.claude.json") }, &d);
        assert_eq!(empty, Toolset { root: d.clone(), ..Toolset::default() });
        let _ = std::fs::remove_dir_all(&d);
    }

    #[cfg(windows)]
    fn local_names(t: &Toolset) -> Vec<&str> {
        t.servers.iter().filter(|s| s.scope == Scope::Local).map(|s| s.name.as_str()).collect()
    }

    #[cfg(windows)]
    #[test]
    fn a_project_is_found_however_windows_spells_its_folder() {
        let d = haetty_testkit::run_dir("toolset-spelling");
        let home = d.join("home");
        let places = Places { config_dir: home.join(".claude"), claude_json: home.join(".claude.json") };
        fn lower_drive(p: &str) -> String {
            format!("{}{}", p[..1].to_ascii_lowercase(), &p[1..])
        }
        fn upper_drive(p: &str) -> String {
            format!("{}{}", p[..1].to_ascii_uppercase(), &p[1..])
        }
        type Spell = Box<dyn Fn(&str) -> String>;
        let cases: Vec<(&str, &str, Spell)> = vec![
            ("as it is", "plain", Box::new(|p| p.to_string())),
            ("/ for \\ and a lower-case drive letter", "slashes", Box::new(|p| lower_drive(&p.replace('\\', "/")))),
            ("a separator at the end", "trailing", Box::new(|p| format!("{p}\\"))),
            ("the \\\\?\\ prefix", "verbatim", Box::new(|p| format!(r"\\?\{p}"))),
            ("another case", "Case Of Letters", Box::new(|p| upper_drive(&p.to_ascii_lowercase()))),
            ("Hangul and a space, / for \\", "새 폴더", Box::new(|p| p.replace('\\', "/"))),
        ];
        let mut projects = vec![];
        for (n, (_, name, spell)) in cases.iter().enumerate() {
            let proj = d.join(name).join("proj");
            std::fs::create_dir_all(proj.join(".git")).unwrap();
            let key = spell(&proj.display().to_string());
            projects.push(format!(r#"{key:?}:{{"mcpServers":{{"local-{n}":{{"command":"c"}}}}}}"#));
        }
        write(&places.claude_json, &format!(r#"{{"projects":{{{}}}}}"#, projects.join(",")));
        for (n, (how, name, _)) in cases.iter().enumerate() {
            let proj = d.join(name).join("proj");
            let want = format!("local-{n}");
            assert_eq!(local_names(&scan(&places, &proj)), [want.as_str()], "the key spelled with {how}");
            let tab = proj.display().to_string();
            for (tab_how, folder) in [
                ("/ for \\", tab.replace('\\', "/")),
                ("a separator at the end", format!("{tab}\\")),
                ("a lower-case drive letter", lower_drive(&tab)),
                ("the \\\\?\\ prefix", format!(r"\\?\{tab}")),
            ] {
                let t = scan(&places, Path::new(&folder));
                assert_eq!(local_names(&t), [want.as_str()], "the key with {how}, the tab's folder with {tab_how}");
            }
        }
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn the_home_folder_as_the_project_is_counted_once() {
        let d = haetty_testkit::run_dir("toolset-home");
        let home = d.join("home");
        std::fs::create_dir_all(home.join(".git")).unwrap();
        let places = Places { config_dir: home.join(".claude"), claude_json: home.join(".claude.json") };
        write(&home.join(".claude/skills/s1/SKILL.md"), "x");
        write(&home.join(".claude/settings.json"), r#"{"hooks":{"Stop":[{"hooks":[{"type":"command"}]}]}}"#);
        let t = scan(&places, &home);
        assert_eq!((t.skills, &t.hooks), (1, &vec![("Stop".to_string(), 1)]), "{t:?}");
        #[cfg(windows)]
        {
            let spelled = home.display().to_string().to_ascii_lowercase().replace('\\', "/");
            let t = scan(&places, Path::new(&spelled));
            assert_eq!((t.skills, &t.hooks), (1, &vec![("Stop".to_string(), 1)]), "the folder spelled {spelled}");
        }
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn the_config_folder_comes_from_claude_config_dir() {
        let p = Places::from_env();
        match std::env::var_os("CLAUDE_CONFIG_DIR").filter(|d| !d.is_empty()) {
            Some(d) => assert_eq!(p.unwrap().claude_json, PathBuf::from(d).join(".claude.json")),
            None => assert!(p.is_none_or(|p| p.claude_json.ends_with(".claude.json"))),
        }
    }

    #[test]
    fn the_home_folder_is_userprofile_on_windows_and_home_on_unix_in_every_combination() {
        let value = |i: usize, name: &str| [None, Some(OsString::new()), Some(OsString::from(name))][i].clone();
        let in_home = |h: OsString| {
            let h = PathBuf::from(h);
            Places { config_dir: h.join(".claude"), claude_json: h.join(".claude.json") }
        };
        let in_config =
            |d: OsString| Places { claude_json: PathBuf::from(&d).join(".claude.json"), config_dir: d.into() };
        let mut cases = 0;
        for ci in 0..3 {
            for hi in 0..3 {
                for pi in 0..3 {
                    let (c, h, p) = (value(ci, "C"), value(hi, "H"), value(pi, "P"));
                    let first_set = [(&c, true), (&p, false), (&h, false)]
                        .into_iter()
                        .find(|(v, _)| v.as_ref().is_some_and(|v| !v.is_empty()));
                    let windows = first_set.map(|(v, config)| {
                        let v = v.clone().unwrap();
                        if config {
                            in_config(v)
                        } else {
                            in_home(v)
                        }
                    });
                    assert_eq!(Places::of(c.clone(), h.clone(), p.clone(), true), windows, "Windows {c:?} {h:?} {p:?}");
                    let unix = match c.clone().filter(|d| !d.is_empty()) {
                        Some(d) => Some(in_config(d)),
                        None => h.clone().or_else(|| p.clone()).filter(|h| !h.is_empty()).map(in_home),
                    };
                    assert_eq!(Places::of(c.clone(), h.clone(), p.clone(), false), unix, "Unix {c:?} {h:?} {p:?}");
                    cases += 1;
                }
            }
        }
        assert_eq!(cases, 27);
        let (h, p) = (Some(OsString::from("H")), Some(OsString::from("P")));
        assert_eq!(Places::of(None, h.clone(), p.clone(), true), Some(in_home("P".into())), "Windows: not HOME");
        assert_eq!(Places::of(None, h.clone(), p.clone(), false), Some(in_home("H".into())), "Unix: HOME");
        assert_eq!(Places::of(None, h.clone(), None, true), Some(in_home("H".into())), "Windows: HOME without one");
        assert_eq!(Places::of(None, None, p.clone(), false), Some(in_home("P".into())));
        assert_eq!(Places::of(None, Some(OsString::new()), p, false), None, "Unix: an empty HOME, as before");
        assert_eq!(Places::of(None, None, None, true), None);
    }
}
