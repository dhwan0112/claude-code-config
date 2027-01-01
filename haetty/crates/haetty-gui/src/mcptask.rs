use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use haetty_cc::json::Json;
use haetty_proto::paths::Endpoint;
use haetty_proto::{ConnectError, TaskClient};

use crate::cli::json_str;
use crate::mcp::Tool;
use crate::tasks;

pub const MAX_OPEN: usize = 3;
pub const MAX_BRIEF: usize = 16 << 10;
pub const MAX_NAME: usize = 32;
const MAX_TITLE: usize = 60;

pub const TASK_TOOL: Tool = Tool {
    name: "task_new",
    about:
        "Make a task: a git worktree of a listed repository and a worker that stays held until the person starts it.",
    schema: r#"{"type":"object","properties":{"repo":{"type":"string","description":"a repository the person listed"},"brief":{"type":"string","description":"what to do and when it is done, at most 16 KiB"},"model":{"type":"string","description":"optional model name"}},"required":["repo","brief"]}"#,
};

static NAME: OnceLock<String> = OnceLock::new();

pub fn name_ok(n: &str) -> bool {
    !n.is_empty()
        && n.len() <= MAX_NAME
        && !n.starts_with('-')
        && n.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_'))
}

pub fn enable(name: String) {
    let _ = NAME.set(name);
}

pub fn enabled() -> Option<&'static str> {
    NAME.get().map(String::as_str)
}

pub fn tool() -> Option<&'static Tool> {
    enabled().map(|_| &TASK_TOOL)
}

pub fn instructions() -> &'static str {
    " task_new makes a task in a repository the person listed (mcp-task-repos) and its worker starts held: nothing runs until the person starts it in the sidebar. It cannot type into a tab or answer a permission question."
}

fn canonical(p: &Path) -> Option<PathBuf> {
    std::fs::canonicalize(p).ok().map(|p| haetty_cc::winpath::plain_path(&p))
}

pub fn listed(repo: &str, list: &[String]) -> Result<PathBuf, String> {
    let refused = || format!("{repo}: not a repository listed in mcp-task-repos");
    let asked = canonical(Path::new(repo)).ok_or_else(refused)?;
    let (top, _) = crate::gitview::find_top(&asked).ok_or_else(refused)?;
    let top = canonical(&top).unwrap_or(top);
    if asked == top && list.iter().filter_map(|l| canonical(Path::new(l))).any(|l| l == top) {
        Ok(top)
    } else {
        Err(refused())
    }
}

pub const SSH_MARKERS: [&str; 3] = ["SSH_CONNECTION", "SSH_CLIENT", "SSH_TTY"];
pub const MOVING: [&str; 5] =
    ["HAETTY_CONFIG_DIR", "HAETTY_STATE_DIR", "HAETTY_SOCKET", "XDG_CONFIG_HOME", "XDG_STATE_HOME"];

pub fn environment_refusal(flag: &str, has: impl Fn(&str) -> bool) -> Option<String> {
    if !SSH_MARKERS.iter().any(|m| has(m)) {
        return None;
    }
    let moved: Vec<&str> = MOVING.iter().copied().filter(|m| has(m)).collect();
    (!moved.is_empty()).then(|| {
        format!(
            "haetty mcp {flag}: not served: {} came in with an ssh login and would move the settings or the daemon; \
             use a forced command with `restrict` and no AcceptEnv for them",
            moved.join(", ")
        )
    })
}

pub fn plain_brief(brief: &str) -> Result<(), String> {
    if brief.chars().any(|c| (c.is_control() && c != '\n' && c != '\t') || tasks::is_format(c)) {
        return Err("brief has control characters other than newline and tab".into());
    }
    Ok(())
}

pub fn title_of(brief: &str, by: &str) -> String {
    let line = brief.lines().map(str::trim).find(|l| !l.is_empty()).unwrap_or("");
    let line = tasks::plain(line.trim_start_matches('#'));
    let line: String = line.chars().take(MAX_TITLE).collect();
    if line.trim().is_empty() {
        format!("task from {by}")
    } else {
        line.trim().to_string()
    }
}

fn text_arg(a: &Json, k: &str) -> Result<Option<String>, String> {
    match a.get(k) {
        None | Some(Json::Null) => Ok(None),
        Some(Json::Str(v)) => Ok(Some(v.clone())),
        Some(_) => Err(format!("{k} must be a string")),
    }
}

pub fn task_new(a: &Json) -> Result<String, String> {
    let by = enabled().ok_or("unknown tool: task_new")?;
    let repo = text_arg(a, "repo")?.filter(|v| !v.is_empty()).ok_or("repo is needed")?;
    let brief = text_arg(a, "brief")?.filter(|v| !v.trim().is_empty()).ok_or("brief is needed")?;
    let model = text_arg(a, "model")?.unwrap_or_default();
    plain_brief(&brief)?;
    if brief.len() > MAX_BRIEF {
        return Err(format!("brief is {} bytes: at most {} KiB", brief.len(), MAX_BRIEF >> 10));
    }
    let (cfg, _) = crate::config::reread(&[]);
    let top = listed(&repo, &cfg.mcp_task_repos)?;
    let dir = tasks::dir();
    let words = cfg.worker_words();
    let (program, base_args) = words.split_first().ok_or("worker-command is empty")?;
    let base = crate::gitview::repo_branch(&top)
        .and_then(|r| r.split_once(':').map(|x| x.1.to_string()))
        .ok_or_else(|| format!("{}: no current branch", top.display()))?;
    let ep = Endpoint::default_for_user().map_err(|e| e.to_string())?;
    let mut client = TaskClient::connect(&ep, by).map_err(|e| match e {
        ConnectError::NotRunning => "no haetty daemon runs: the person has to open haetty first".to_string(),
        e => e.to_string(),
    })?;
    let draft = tasks::Draft { title: title_of(&brief, by), description: brief, model, ..Default::default() };
    let t = tasks::create_by(&dir, &draft, &top.to_string_lossy(), &base, by, Some(MAX_OPEN))?;
    let mut args = tasks::worker_args(base_args, &t);
    args.push(tasks::prompt(&t));
    let at_once_ok = tasks::at_once_allowed(program, base_args);
    let (spec, _) = crate::coord::spec(&cfg, program, args, &t.worktree, None);
    let session = match client.create_held(spec, by) {
        Ok(s) => s,
        Err(e) => {
            tasks::remove_with_branch(&dir, &t);
            return Err(format!("the worker could not be made: {e}"));
        }
    };
    let start = match (cfg.mcp_task_at_once, !at_once_ok) {
        (false, _) => "held: the person starts it in the sidebar",
        (true, false) => "held: the person's window starts it at once (mcp-task-start = at-once)",
        (true, true) => {
            "held: at-once is ignored because the worker command is not the plain claude without permission options"
        }
    };
    Ok(format!(
        r#"{{"id":{},"branch":{},"worktree":{},"session":{},"state":"held","by":{},"start":{}}}"#,
        json_str(&t.id),
        json_str(&t.branch),
        json_str(&t.worktree),
        json_str(&session),
        json_str(by),
        json_str(start)
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_task_path_builds_only_the_task_messages() {
        let code = haetty_testkit::source::product(include_str!("mcptask.rs"));
        for word in ["Role::", "ClientMsg", "RemoteHandle", "Origin", "StartHeld", "connect_or_spawn", "send_message"] {
            assert!(!code.contains(word), "mcptask.rs names {word}");
        }
        assert!(code.contains("TaskClient::connect"));
        let others = code.matches("Client::").count() - code.matches("TaskClient::").count();
        assert_eq!(others, 0, "only TaskClient");
    }

    #[test]
    fn an_ssh_login_may_not_move_the_settings_or_the_daemon() {
        let set = |names: &'static [&'static str]| move |n: &str| names.contains(&n);
        assert!(environment_refusal("--tasks", set(&["SSH_CONNECTION", "HOME"])).is_none());
        assert!(
            environment_refusal("--tasks", set(&["HAETTY_CONFIG_DIR"])).is_none(),
            "not an ssh login: the person's own shell"
        );
        for moved in MOVING {
            let line = environment_refusal("--tasks", move |n| n == "SSH_CLIENT" || n == moved).expect(moved);
            assert!(line.contains(moved) && line.contains("restrict"), "{line}");
        }
    }

    #[test]
    fn a_brief_with_control_or_format_characters_is_refused() {
        assert!(plain_brief("a\nb\tc 한글").is_ok());
        for bad in ["a\u{0}b", "a\rb", "a\u{1b}[2J", "a\u{202e}b", "a\u{200b}b"] {
            assert!(plain_brief(bad).is_err(), "{bad:?}");
        }
        assert_eq!(title_of("\u{202e}Fix\u{200b} it", "bot"), "Fix it");
    }

    #[test]
    fn names_and_titles_are_plain() {
        assert!(name_ok("rakazo") && name_ok("a.b-c_1"));
        for bad in ["", "-x", "a b", "a/b", &"x".repeat(33)] {
            assert!(!name_ok(bad), "{bad}");
        }
        assert_eq!(title_of("\n## Fix the parser\nmore", "bot"), "Fix the parser");
        assert_eq!(title_of("  \n", "bot"), "task from bot");
        assert_eq!(title_of(&"é".repeat(100), "bot").chars().count(), MAX_TITLE);
    }

    #[test]
    fn listed_returns_a_plain_path_without_the_windows_verbatim_prefix() {
        let Some(r) = crate::gitview::tests::repo("mcptask-listed") else { return };
        let got = listed(&r.to_string_lossy(), &[r.to_string_lossy().into_owned()]).unwrap();
        assert!(!got.to_string_lossy().starts_with(r"\\?\"), "{got:?}");
        haetty_testkit::remove_dir_all(r.parent().unwrap());
    }
}
