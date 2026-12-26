use std::path::Path;

use crate::json::{obj, s, Json};

pub const HOOK_BLOCK: &str = "haetty";

const FLAT_EVENTS: &[&str] = &["SessionStart", "PreInvocation", "Stop"];
const TOOL_EVENTS: &[&str] = &["PreToolUse", "PostToolUse"];
const HOOK_TIMEOUT: f64 = 5.0;

pub const STATUS_LINE_ENV: &str = "HAETTY_AGY_STATUS_LINE";

pub fn set_status_line(env: &mut Vec<(String, String)>, on: bool) {
    env.retain(|(k, _)| k != STATUS_LINE_ENV);
    if on {
        env.push((STATUS_LINE_ENV.into(), "1".into()));
    }
}

pub fn wants_status_line(env: &[(String, String)]) -> bool {
    env.iter().any(|(k, v)| k == STATUS_LINE_ENV && v == "1")
}

pub fn is_agy(program: &str) -> bool {
    let base = program.rsplit(['/', '\\']).next().unwrap_or(program).to_ascii_lowercase();
    matches!(base.as_str(), "agy" | "agy.exe" | "agy.cmd" | "agy.bat")
}

pub fn is_agent_program(program: &str) -> bool {
    haetty_cc::settings::is_claude(program) || is_agy(program)
}

fn quote_exe(exe: &str) -> String {
    let exe = haetty_cc::settings::exe_for_claude(exe);
    if haetty_cc::settings::is_plain(&exe) {
        exe
    } else {
        format!("\"{}\"", exe.replace('\\', "\\\\").replace('"', "\\\"").replace('$', "\\$").replace('`', "\\`"))
    }
}

pub fn statusline_command(statusline_exe: &str) -> String {
    format!("{} statusline --agy", quote_exe(statusline_exe))
}

pub fn hook_command(hook_exe: &str, event: &str) -> String {
    let base = hook_exe.rsplit(['/', '\\']).next().unwrap_or(hook_exe).to_ascii_lowercase();
    let q = quote_exe(hook_exe);
    if base.starts_with("haetty-headless") {
        format!("{q} agy-hook {event}")
    } else {
        format!("{q} hook --agy {event}")
    }
}

pub fn preferred_hook_exe(exe: &Path) -> std::path::PathBuf {
    #[cfg(windows)]
    {
        let headless = exe.with_file_name(haetty_cc::proxy::WINDOWS_CONSOLE_EXE);
        if headless.is_file() {
            return headless;
        }
    }
    exe.to_path_buf()
}

pub fn ours(statusline_exe: &str) -> Json {
    obj([(
        "statusLine",
        obj([
            ("type", s("command")),
            ("command", s(statusline_command(statusline_exe))),
            ("enabled", Json::Bool(true)),
            ("padding", Json::Num(0.0)),
            ("stack_with_default", Json::Bool(false)),
        ]),
    )])
}

pub fn merge(mut ours: Json, user: Option<Json>) -> (Json, Vec<String>) {
    let mut warnings = vec![];
    let Some(Json::Obj(user)) = user else {
        return (ours, warnings);
    };
    for (k, v) in user {
        if k == "statusLine" {
            warnings
                .push("your --settings statusLine is not used in haetty tabs (haetty draws its own status row)".into());
        } else {
            ours.set(&k, v);
        }
    }
    (ours, warnings)
}

pub fn split_user_settings(args: &[String]) -> (Vec<String>, Option<String>) {
    haetty_cc::settings::split_user_settings(args)
}

pub fn load_user(value: &str, cwd: Option<&Path>) -> Result<Json, String> {
    haetty_cc::settings::load_user(value, cwd)
}

pub fn ours_first(settings_file: &Path, rest: Vec<String>) -> Vec<String> {
    haetty_cc::settings::ours_first(settings_file, rest)
}

pub fn hook_block(hook_exe: &str) -> Json {
    let handler = |ev: &str| {
        obj([("type", s("command")), ("command", s(hook_command(hook_exe, ev))), ("timeout", Json::Num(HOOK_TIMEOUT))])
    };
    let mut entries: Vec<(String, Json)> = vec![];
    for &ev in FLAT_EVENTS {
        entries.push((ev.to_string(), Json::Arr(vec![handler(ev)])));
    }
    for &ev in TOOL_EVENTS {
        let grouped = obj([("matcher", s(".*")), ("hooks", Json::Arr(vec![handler(ev)]))]);
        entries.push((ev.to_string(), Json::Arr(vec![grouped])));
    }
    Json::Obj(entries)
}

pub fn merge_hooks(existing: Option<Json>, hook_exe: &str) -> Result<Json, String> {
    let mut root = match existing {
        None | Some(Json::Null) => Json::Obj(vec![]),
        Some(j @ Json::Obj(_)) => j,
        Some(_) => return Err("hooks.json root is not a JSON object".into()),
    };
    root.set(HOOK_BLOCK, hook_block(hook_exe));
    Ok(root)
}

pub fn remove_hooks(mut existing: Json) -> Result<(Json, bool), String> {
    if !matches!(existing, Json::Obj(_)) {
        return Err("hooks.json root is not a JSON object".into());
    }
    let removed = existing.remove(HOOK_BLOCK).is_some();
    Ok((existing, removed))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_status_line_is_asked_for_only_by_the_switch_and_not_by_an_inherited_value() {
        let mut env = vec![("PATH".to_string(), "/bin".to_string())];
        assert!(!wants_status_line(&env));
        set_status_line(&mut env, true);
        set_status_line(&mut env, true);
        assert!(wants_status_line(&env));
        assert_eq!(env.len(), 2);
        set_status_line(&mut env, false);
        assert_eq!(env, [("PATH".to_string(), "/bin".to_string())]);
    }

    #[test]
    fn recognizes_agy_and_leaves_other_names_out() {
        assert!(is_agy("agy"));
        assert!(is_agy("/usr/local/bin/agy"));
        assert!(is_agy(r"C:\tools\bin\AGY.EXE"));
        assert!(is_agy("agy.cmd"));
        assert!(!is_agy("agy-helper"));
        assert!(!is_agy("claude"));
        assert!(is_agent_program("claude") && is_agent_program("agy.exe") && !is_agent_program("pwsh"));
    }

    #[test]
    fn merges_user_settings_while_keeping_haetty_statusline() {
        let user = Json::parse(r#"{"theme":"dark","statusLine":{"enabled":false}}"#).unwrap();
        let (merged, warnings) = merge(ours("/opt/haetty/haetty"), Some(user));
        assert_eq!(warnings.len(), 1);
        assert_eq!(merged.get("theme").and_then(Json::str), Some("dark"));
        assert_eq!(
            merged.at(&["statusLine", "command"]).and_then(Json::str),
            Some("/opt/haetty/haetty statusline --agy")
        );
        assert_eq!(merged.at(&["statusLine", "stack_with_default"]).and_then(Json::bool), Some(false));
    }

    #[test]
    fn merges_and_removes_haetty_block_in_hooks_json_without_touching_user_hooks() {
        let existing = Json::parse(r#"{"lint":{"PostToolUse":[{"matcher":"run_command","hooks":[]}]}}"#).unwrap();
        let merged = merge_hooks(Some(existing.clone()), "/usr/bin/haetty").unwrap();
        assert!(merged.get("lint").is_some());
        let block = merged.get(HOOK_BLOCK).unwrap();
        assert_eq!(
            block
                .at(&["SessionStart"])
                .and_then(Json::arr)
                .and_then(|a| a.first())
                .and_then(|h| h.get("command"))
                .and_then(Json::str),
            Some("/usr/bin/haetty hook --agy SessionStart")
        );
        assert_eq!(
            block
                .at(&["PreToolUse"])
                .and_then(Json::arr)
                .and_then(|a| a.first())
                .and_then(|g| g.get("matcher"))
                .and_then(Json::str),
            Some(".*")
        );
        let (back, removed) = remove_hooks(merged).unwrap();
        assert!(removed);
        assert_eq!(back, existing);
    }

    #[test]
    fn headless_exe_uses_agy_hook_subcommand() {
        assert_eq!(
            hook_command(r"C:\haetty\haetty-headless.exe", "PreToolUse"),
            "C:/haetty/haetty-headless.exe agy-hook PreToolUse"
        );
    }
}
