use std::collections::VecDeque;

use haetty_json::Json;
use haetty_proto::wire::ProgramActivity;

use super::event_name;

pub const KEEP: usize = 5;
const TEXT_MAX: usize = 300;
const SEEN: usize = 16;

pub const SHELL_TOOLS: [&str; 4] = ["bash", "shell", "local_shell", "exec_command"];
pub const AGY_SHELL_TOOLS: [&str; 5] = ["run_command", "bash", "shell", "local_shell", "exec_command"];
pub const FILE_TOOLS: [&str; 5] = ["apply_patch", "edit", "write", "multiedit", "read"];
pub const AGY_FILE_TOOLS: [&str; 12] = [
    "edit_file",
    "write_file",
    "read_file",
    "view_file",
    "multi_edit",
    "replace_file_content",
    "multi_replace_file_content",
    "apply_patch",
    "edit",
    "write",
    "multiedit",
    "read",
];
pub const PATCH_HEADS: [&str; 4] = ["*** Add File: ", "*** Update File: ", "*** Delete File: ", "*** Move to: "];
pub const AGY_EFFORTS: [&str; 7] = ["none", "low", "medium", "high", "xhigh", "extra", "max"];
const AGY_MODE_KEYS: [&str; 5] = ["mode", "approvalMode", "permissionMode", "toolPermission", "permission_mode"];
pub(super) const AGY_VALUE_FLAGS: [&str; 15] = [
    "--add-dir",
    "--agent",
    "--conversation",
    "--hub-port",
    "-i",
    "--input-format",
    "--json-schema",
    "--log-file",
    "--output-format",
    "--print-timeout",
    "--project",
    "--prompt-interactive",
    "-r",
    "--resume",
    "--settings",
];

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct AgyCli {
    pub model: Option<String>,
    pub effort: Option<String>,
    pub mode: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Note {
    pub model: Option<String>,
    pub mode: Option<String>,
    pub clear_model: bool,
    pub clear_mode: bool,
    pub tool_id: Option<String>,
    pub command: Option<String>,
    pub files: Vec<String>,
    pub conversation: Option<String>,
    pub clear_conversation: bool,
}

#[derive(Clone, Debug, Default)]
pub struct Tracker {
    view: ProgramActivity,
    seen: VecDeque<String>,
}

impl Tracker {
    pub fn view(&self) -> &ProgramActivity {
        &self.view
    }

    pub fn is_empty(&self) -> bool {
        self.view.is_empty()
    }

    pub fn note(&mut self, n: Note) -> bool {
        let before = self.view.clone();
        if let Some(m) = n.model {
            self.view.model = Some(m);
        } else if n.clear_model {
            self.view.model = None;
        }
        if let Some(m) = n.mode {
            self.view.mode = Some(m);
        } else if n.clear_mode {
            self.view.mode = None;
        }
        if let Some(c) = n.conversation {
            self.view.conversation = Some(c);
        } else if n.clear_conversation {
            self.view.conversation = None;
        }
        let fresh = match &n.tool_id {
            Some(id) if self.seen.contains(id) => false,
            Some(id) => {
                if self.seen.len() >= SEEN {
                    self.seen.pop_front();
                }
                self.seen.push_back(id.clone());
                true
            }
            None => true,
        };
        if fresh {
            if let Some(c) = n.command {
                newest_first(&mut self.view.commands, c);
            }
            for f in n.files {
                newest_first(&mut self.view.files, f);
            }
        }
        self.view != before
    }
}

fn newest_first(list: &mut Vec<String>, item: String) {
    list.retain(|x| *x != item);
    list.insert(0, item);
    list.truncate(KEEP);
}

fn flat(text: &str) -> Option<String> {
    let one: String = text.split_whitespace().collect::<Vec<_>>().join(" ");
    let cut: String = one.chars().take(TEXT_MAX).collect();
    (!cut.is_empty()).then_some(cut)
}

fn field(json: &Json, key: &str) -> Option<String> {
    json.get(key).and_then(Json::str).and_then(flat)
}

fn command_text(input: &Json) -> Option<String> {
    match input.get("command")? {
        Json::Str(s) => flat(s),
        Json::Arr(words) => flat(&words.iter().filter_map(Json::str).collect::<Vec<_>>().join(" ")),
        _ => None,
    }
}

fn patch_files(text: &str) -> Vec<String> {
    text.lines().filter_map(|l| PATCH_HEADS.iter().find_map(|h| l.strip_prefix(h))).filter_map(flat).collect()
}

fn input_files(input: &Json) -> Vec<String> {
    let mut out = vec![];
    for key in ["file_path", "path", "file"] {
        out.extend(field(input, key));
    }
    if let Some(list) = input.get("paths").and_then(Json::arr) {
        out.extend(list.iter().filter_map(Json::str).filter_map(flat));
    }
    for key in ["command", "input", "patch"] {
        if let Some(text) = input.get(key).and_then(Json::str) {
            out.extend(patch_files(text));
        }
    }
    out
}

pub fn codex_note(event: &str, json: &Json) -> Note {
    let event = if event.is_empty() { event_name(json).unwrap_or("") } else { event };
    let mut note = Note { model: field(json, "model"), mode: field(json, "permission_mode"), ..Note::default() };
    if !matches!(event, "PreToolUse" | "PostToolUse") {
        return note;
    }
    let tool = json.get("tool_name").and_then(Json::str).unwrap_or("").to_ascii_lowercase();
    let Some(input) = json.get("tool_input") else { return note };
    note.tool_id = field(json, "tool_use_id");
    if SHELL_TOOLS.contains(&tool.as_str()) {
        note.command = command_text(input);
    } else if FILE_TOOLS.contains(&tool.as_str()) {
        note.files = input_files(input);
    }
    note
}

pub fn split_agy_model_effort(raw: &str) -> (String, Option<String>) {
    let trimmed = raw.trim();
    if let Some((head, tail)) = trimmed.rsplit_once('(') {
        if let Some(level) = tail.strip_suffix(')') {
            let head = head.trim();
            let low = level.trim().to_ascii_lowercase();
            if !head.is_empty() && AGY_EFFORTS.contains(&low.as_str()) {
                return (head.to_string(), Some(low));
            }
        }
    }
    let lower = trimmed.to_ascii_lowercase();
    for level in AGY_EFFORTS {
        let suffix = format!("-{level}");
        if lower.ends_with(&suffix) {
            let head = trimmed[..trimmed.len() - suffix.len()].trim();
            if !head.is_empty() {
                return (head.to_string(), Some(level.to_string()));
            }
        }
    }
    (trimmed.to_string(), None)
}

fn agy_raw_model(json: &Json) -> Option<String> {
    field(json, "modelName").or_else(|| field(json, "model"))
}

fn agy_raw_effort(json: &Json) -> Option<String> {
    field(json, "effort").map(|e| e.to_ascii_lowercase())
}

fn agy_raw_mode(json: &Json) -> Option<String> {
    AGY_MODE_KEYS.into_iter().find_map(|k| field(json, k))
}

pub fn split_windows_command_words(command: &str) -> Vec<String> {
    let trimmed = command.trim_start_matches(|c: char| c.is_ascii_whitespace());
    if trimmed.is_empty() {
        return Vec::new();
    }
    let mut words = Vec::new();
    let mut chars = trimmed.chars().peekable();
    let mut first = String::new();
    if chars.peek() == Some(&'"') {
        chars.next();
        for c in chars.by_ref() {
            if c == '"' {
                break;
            }
            first.push(c);
        }
    } else {
        while let Some(&c) = chars.peek() {
            if c.is_ascii_whitespace() {
                break;
            }
            first.push(c);
            chars.next();
        }
    }
    words.push(first);

    loop {
        while chars.peek().is_some_and(|c| c.is_ascii_whitespace()) {
            chars.next();
        }
        if chars.peek().is_none() {
            break;
        }
        let mut cur = String::new();
        let mut in_quotes = false;
        while let Some(&c) = chars.peek() {
            if c == '\\' {
                let mut bs = 0usize;
                while chars.peek() == Some(&'\\') {
                    chars.next();
                    bs += 1;
                }
                if chars.peek() == Some(&'"') {
                    chars.next();
                    for _ in 0..(bs / 2) {
                        cur.push('\\');
                    }
                    if bs % 2 == 1 {
                        cur.push('"');
                    } else if in_quotes && chars.peek() == Some(&'"') {
                        chars.next();
                        cur.push('"');
                    } else {
                        in_quotes = !in_quotes;
                    }
                } else {
                    for _ in 0..bs {
                        cur.push('\\');
                    }
                }
            } else if c == '"' {
                chars.next();
                if in_quotes && chars.peek() == Some(&'"') {
                    chars.next();
                    cur.push('"');
                } else {
                    in_quotes = !in_quotes;
                }
            } else if !in_quotes && c.is_ascii_whitespace() {
                break;
            } else {
                cur.push(c);
                chars.next();
            }
        }
        words.push(cur);
    }
    words
}

pub fn agy_cli_from_args(args: &[String]) -> AgyCli {
    let mut out = AgyCli::default();
    let mut skips_permissions = false;
    let mut i = 0;
    while i < args.len() {
        let a = args[i].as_str();
        i += 1;
        if a == "--" {
            break;
        }
        if a == "--dangerously-skip-permissions" {
            skips_permissions = true;
            continue;
        }
        if AGY_VALUE_FLAGS.contains(&a) {
            if i < args.len() {
                i += 1;
            }
            continue;
        }
        let (key, val) = match a.split_once('=') {
            Some((k, v)) if matches!(k, "--model" | "--effort" | "--mode") => (k, Some(v)),
            _ if matches!(a, "--model" | "--effort" | "--mode") => {
                let next = args.get(i).map(String::as_str).filter(|v| !v.starts_with('-'));
                if next.is_some() {
                    i += 1;
                }
                (a, next)
            }
            _ => continue,
        };
        let Some(clean) = val.and_then(flat) else { continue };
        match key {
            "--model" => out.model = Some(clean),
            "--effort" => out.effort = Some(clean.to_ascii_lowercase()).filter(|e| AGY_EFFORTS.contains(&e.as_str())),
            "--mode" => out.mode = Some(clean),
            _ => {}
        }
    }
    if skips_permissions {
        out.mode = Some("dangerously-skip-permissions".into());
    }
    out
}

pub fn agy_cli_from_command(command: &str) -> AgyCli {
    let words = split_windows_command_words(command);
    if words.len() <= 1 {
        return AgyCli::default();
    }
    agy_cli_from_args(&words[1..])
}

fn agy_command_text(args: &Json) -> Option<String> {
    for key in ["CommandLine", "commandLine", "command", "cmd"] {
        let Some(val) = args.get(key) else { continue };
        let got = match val {
            Json::Str(s) => flat(s),
            Json::Arr(words) => flat(&words.iter().filter_map(Json::str).collect::<Vec<_>>().join(" ")),
            _ => None,
        };
        if got.is_some() {
            return got;
        }
    }
    None
}

fn agy_input_files(args: &Json) -> Vec<String> {
    let mut out = vec![];
    for key in ["Path", "TargetFile", "file_path", "path", "file"] {
        out.extend(field(args, key));
    }
    for key in ["Paths", "paths"] {
        if let Some(list) = args.get(key).and_then(Json::arr) {
            out.extend(list.iter().filter_map(Json::str).filter_map(flat));
        }
    }
    for key in ["CommandLine", "commandLine", "command", "input", "patch"] {
        if let Some(text) = args.get(key).and_then(Json::str) {
            out.extend(patch_files(text));
        }
    }
    out
}

pub fn agy_conversation(json: &Json) -> Option<String> {
    ["rootConversationId", "conversationId"].iter().find_map(|key| {
        json.get(key).and_then(Json::str).filter(|id| super::agy::valid_conversation(id)).map(str::to_string)
    })
}

pub fn agy_note(event: &str, json: &Json, current: &ProgramActivity, cli: Option<&AgyCli>) -> Note {
    let event = if event.is_empty() { event_name(json).unwrap_or("") } else { event };
    let is_start = event == "SessionStart";
    let hook_model = agy_raw_model(json);
    let raw_model = match hook_model {
        Some(m) => Some(m),
        None if is_start || current.model.is_none() => cli.and_then(|c| c.model.clone()),
        None => None,
    };
    let hook_effort = agy_raw_effort(json);
    let cli_effort = cli.and_then(|c| c.effort.clone());
    let explicit_mode = agy_raw_mode(json).or_else(|| cli.and_then(|c| c.mode.clone()));
    let prior_mode = if is_start { None } else { current.mode.as_deref() };
    let sticky_non_effort =
        explicit_mode.is_none() && prior_mode.is_some_and(|m| !AGY_EFFORTS.contains(&m.to_ascii_lowercase().as_str()));

    let (model, mode, clear_mode) = match raw_model {
        Some(raw) => {
            let (base, parsed_eff) = split_agy_model_effort(&raw);
            let eff = hook_effort.or_else(|| parsed_eff.clone()).or(cli_effort);
            if let Some(m) = explicit_mode {
                let shown = match (parsed_eff.is_some(), eff) {
                    (true, _) => raw,
                    (false, Some(e)) => format!("{base} ({e})"),
                    (false, None) => base,
                };
                (Some(shown), Some(m), false)
            } else if sticky_non_effort {
                let shown = match (parsed_eff.is_some(), eff) {
                    (true, _) => raw,
                    (false, Some(e)) => format!("{base} ({e})"),
                    (false, None) => base,
                };
                (Some(shown), None, false)
            } else {
                let clear = eff.is_none();
                (Some(base), eff, clear)
            }
        }
        None => {
            let m = if explicit_mode.is_some() {
                explicit_mode
            } else if sticky_non_effort {
                None
            } else {
                hook_effort.or(cli_effort)
            };
            let clear = is_start && m.is_none();
            (None, m, clear)
        }
    };
    let clear_model = is_start && model.is_none();
    let conversation = agy_conversation(json);
    let clear_conversation = is_start && conversation.is_none();
    let mut note = Note { model, mode, clear_model, clear_mode, conversation, clear_conversation, ..Note::default() };
    if !matches!(event, "PreToolUse" | "PostToolUse") {
        return note;
    }
    let tool = json
        .at(&["toolCall", "name"])
        .or_else(|| json.get("tool_name"))
        .and_then(Json::str)
        .unwrap_or("")
        .to_ascii_lowercase();
    let Some(args) = json.at(&["toolCall", "args"]).or_else(|| json.get("tool_input")) else {
        return note;
    };
    note.tool_id =
        json.at(&["toolCall", "id"]).and_then(Json::str).and_then(flat).or_else(|| field(json, "tool_use_id"));
    if AGY_SHELL_TOOLS.contains(&tool.as_str()) {
        note.command = agy_command_text(args);
    } else if AGY_FILE_TOOLS.contains(&tool.as_str()) {
        note.files = agy_input_files(args);
    }
    note
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(text: &str) -> Json {
        Json::parse(text).unwrap()
    }

    fn pre(tool: &str, id: &str, input: &str) -> Json {
        parse(&format!(
            r#"{{"hook_event_name":"PreToolUse","model":"gpt-5-codex","permission_mode":"default","tool_name":"{tool}","tool_use_id":"{id}","tool_input":{input}}}"#
        ))
    }

    #[test]
    fn a_shell_tool_gives_its_command_and_nothing_else_a_file() {
        let n = codex_note("PreToolUse", &pre("Bash", "u1", r#"{"command":"cargo  test\n -p x"}"#));
        assert_eq!(n.model.as_deref(), Some("gpt-5-codex"));
        assert_eq!(n.mode.as_deref(), Some("default"));
        assert_eq!(n.command.as_deref(), Some("cargo test -p x"));
        assert!(n.files.is_empty());
        let words = codex_note("PreToolUse", &pre("shell", "u2", r#"{"command":["bash","-lc","ls"]}"#));
        assert_eq!(words.command.as_deref(), Some("bash -lc ls"));
    }

    #[test]
    fn an_edit_tool_gives_its_paths_from_fields_and_from_a_patch() {
        let n = codex_note("PreToolUse", &pre("Edit", "u1", r#"{"file_path":"/w/a.rs"}"#));
        assert_eq!(n.files, ["/w/a.rs"]);
        assert_eq!(n.command, None);
        let patch = "*** Begin Patch\\n*** Update File: src/b.rs\\n@@\\n-x\\n+y\\n*** Add File: c.txt\\n*** End Patch";
        let n = codex_note("PreToolUse", &pre("apply_patch", "u2", &format!(r#"{{"command":"{patch}"}}"#)));
        assert_eq!(n.files, ["src/b.rs", "c.txt"]);
        assert_eq!(n.command, None);
        let n = codex_note("PreToolUse", &pre("Write", "u3", r#"{"paths":["x","y"]}"#));
        assert_eq!(n.files, ["x", "y"]);
    }

    #[test]
    fn other_tools_and_other_events_give_no_command_or_file() {
        let n = codex_note("PreToolUse", &pre("mcp__x__y", "u1", r#"{"command":"not shell","path":"/p"}"#));
        assert_eq!((n.command, n.files), (None, vec![]));
        let n = codex_note(
            "UserPromptSubmit",
            &parse(r#"{"model":"m","prompt":"secret words","tool_input":{"command":"x"}}"#),
        );
        assert_eq!((n.model.as_deref(), n.command, n.files.len()), (Some("m"), None, 0));
        assert_eq!(codex_note("Stop", &parse("{}")), Note::default());
    }

    #[test]
    fn the_tracker_keeps_five_newest_first_without_repeats_and_counts_a_tool_once() {
        let mut t = Tracker::default();
        for i in 0..8 {
            let json = pre("Bash", &format!("u{i}"), &format!(r#"{{"command":"c{i}"}}"#));
            assert!(t.note(codex_note("PreToolUse", &json)));
        }
        assert_eq!(t.view().commands, ["c7", "c6", "c5", "c4", "c3"]);
        let again = parse(
            r#"{"hook_event_name":"PostToolUse","tool_name":"Bash","tool_use_id":"u7","tool_input":{"command":"c7"}}"#,
        );
        assert!(!t.note(codex_note("PostToolUse", &again)), "the Post of a seen tool changes nothing");
        let late = parse(
            r#"{"hook_event_name":"PostToolUse","tool_name":"Bash","tool_use_id":"u6","tool_input":{"command":"c6"}}"#,
        );
        assert!(!t.note(codex_note("PostToolUse", &late)), "a late Post of a seen tool does not move it to the front");
        assert_eq!(t.view().commands, ["c7", "c6", "c5", "c4", "c3"]);
        let repeat = pre("Bash", "u9", r#"{"command":"c5"}"#);
        assert!(t.note(codex_note("PreToolUse", &repeat)));
        assert_eq!(t.view().commands, ["c5", "c7", "c6", "c4", "c3"]);
        for i in 0..7 {
            t.note(codex_note("PreToolUse", &pre("Edit", &format!("e{i}"), &format!(r#"{{"file_path":"f{i}"}}"#))));
        }
        assert_eq!(t.view().files, ["f6", "f5", "f4", "f3", "f2"]);
    }

    #[test]
    fn a_long_command_is_cut_and_an_empty_one_is_not_kept() {
        let long = "x".repeat(900);
        let n = codex_note("PreToolUse", &pre("Bash", "u1", &format!(r#"{{"command":"{long}"}}"#)));
        assert_eq!(n.command.map(|c| c.chars().count()), Some(TEXT_MAX));
        let n = codex_note("PreToolUse", &pre("Bash", "u2", r#"{"command":"  \n "}"#));
        assert_eq!(n.command, None);
    }

    #[test]
    fn agy_model_and_effort_split_cleanly_and_combine_with_explicit_or_cli_mode() {
        let empty = ProgramActivity::default();
        let j = parse(r#"{"hookEventName":"SessionStart","modelName":"Gemini Carbon (High)"}"#);
        let n = agy_note("SessionStart", &j, &empty, None);
        assert_eq!((n.model.as_deref(), n.mode.as_deref()), (Some("Gemini Carbon"), Some("high")));

        let cli = agy_cli_from_command(r#""C:\Users\me\AppData\Local\agy\bin\agy.exe" --mode plan"#);
        assert_eq!(cli.mode.as_deref(), Some("plan"));
        let with_cli = agy_note("SessionStart", &j, &empty, Some(&cli));
        assert_eq!((with_cli.model.as_deref(), with_cli.mode.as_deref()), (Some("Gemini Carbon (High)"), Some("plan")));

        let plan_view =
            ProgramActivity { model: Some("Gemini Carbon (High)".into()), mode: Some("plan".into()), ..empty.clone() };
        let follow = parse(r#"{"hookEventName":"PreInvocation","modelName":"Gemini Neon (Low)"}"#);
        let kept = agy_note("PreInvocation", &follow, &plan_view, None);
        assert_eq!((kept.model.as_deref(), kept.mode.as_deref()), (Some("Gemini Neon (Low)"), None));

        let explicit = parse(r#"{"hookEventName":"PreInvocation","modelName":"gemini-2.5-pro-medium","mode":"auto"}"#);
        let exp_note = agy_note("PreInvocation", &explicit, &plan_view, None);
        assert_eq!(
            (exp_note.model.as_deref(), exp_note.mode.as_deref()),
            (Some("gemini-2.5-pro-medium"), Some("auto"))
        );

        let status_shape =
            parse(r#"{"model":{"display_name":"Gemini Helium (Medium)","id":"helium"},"effort":{"level":"high"}}"#);
        let ignored = agy_note("PreInvocation", &status_shape, &empty, None);
        assert_eq!((ignored.model, ignored.mode), (None, None));
    }

    #[test]
    fn agy_cli_flags_extract_model_effort_and_mode_without_reading_positional_words() {
        let cli =
            agy_cli_from_command(r#"agy --model "Gemini Carbon" --effort=High --mode accept-edits -- --mode auto"#);
        assert_eq!(cli.model.as_deref(), Some("Gemini Carbon"));
        assert_eq!(cli.effort.as_deref(), Some("high"));
        assert_eq!(cli.mode.as_deref(), Some("accept-edits"));
        let skip = agy_cli_from_command("agy --dangerously-skip-permissions");
        assert_eq!(skip.mode.as_deref(), Some("dangerously-skip-permissions"));
    }

    #[test]
    fn agy_skipping_permissions_is_shown_over_a_mode_given_beside_it_in_either_order() {
        for line in [
            "agy --dangerously-skip-permissions --mode plan",
            "agy --mode plan --dangerously-skip-permissions",
            "agy --mode=plan --model Carbon --dangerously-skip-permissions --effort high",
            "agy --dangerously-skip-permissions --mode plan --mode accept-edits",
        ] {
            let cli = agy_cli_from_command(line);
            assert_eq!(cli.mode.as_deref(), Some("dangerously-skip-permissions"), "{line}");
        }
        let both = agy_cli_from_command("agy --mode=plan --model Carbon --dangerously-skip-permissions --effort high");
        assert_eq!((both.model.as_deref(), both.effort.as_deref()), (Some("Carbon"), Some("high")));
        assert_eq!(agy_cli_from_command("agy --mode plan").mode.as_deref(), Some("plan"));
        let after_the_end = agy_cli_from_command("agy --mode plan -- --dangerously-skip-permissions");
        assert_eq!(after_the_end.mode.as_deref(), Some("plan"));
    }

    #[test]
    fn agy_cli_handles_quoted_multiword_model_apostrophe_prompts_and_print_flag_values() {
        let c1 = agy_cli_from_command(r#"agy --model "Gemini Carbon" --effort high"#);
        assert_eq!(c1.model.as_deref(), Some("Gemini Carbon"));
        assert_eq!(c1.effort.as_deref(), Some("high"));
        assert_eq!(c1.mode, None);

        let c2 = agy_cli_from_command(r#"agy "don't stop" --model X"#);
        assert_eq!(c2.model.as_deref(), Some("X"));
        assert_eq!(c2.mode, None);
        let c2_bare = agy_cli_from_command("agy don't --model X");
        assert_eq!(c2_bare.model.as_deref(), Some("X"));

        let c3 = agy_cli_from_command(r#"agy -p "use --mode=foo""#);
        assert_eq!(c3.mode, None);
        assert_eq!(c3.model, None);
        let c3_own_flag = agy_cli_from_command(r#"agy -p "--mode=foo""#);
        assert_eq!(c3_own_flag.mode.as_deref(), Some("foo"));
        for bare in ["-p", "--print", "--prompt"] {
            let after = agy_cli_from_command(&format!("agy {bare} --model X --effort high"));
            assert_eq!((after.model.as_deref(), after.effort.as_deref()), (Some("X"), Some("high")), "{bare}");
        }
        let valued = agy_cli_from_command("agy --prompt-interactive --model -r --mode --print-timeout --effort");
        assert_eq!(valued, AgyCli::default());
        let c3_escaped = agy_cli_from_command(r#"agy -p "use \"--mode=foo\"""#);
        assert_eq!(c3_escaped.mode, None);

        let args1: Vec<String> =
            ["agy", "--model", "Gemini Carbon", "--effort", "high"].into_iter().map(String::from).collect();
        assert_eq!(agy_cli_from_args(&args1[1..]).model.as_deref(), Some("Gemini Carbon"));
        let args2: Vec<String> = ["agy", "don't stop", "--model", "X"].into_iter().map(String::from).collect();
        assert_eq!(agy_cli_from_args(&args2[1..]).model.as_deref(), Some("X"));
        let args3: Vec<String> = ["agy", "-p", "use --mode=foo"].into_iter().map(String::from).collect();
        assert_eq!(agy_cli_from_args(&args3[1..]).mode, None);
    }

    #[test]
    fn agy_switching_from_effort_tagged_model_to_untagged_model_clears_effort_mode() {
        let mut t = Tracker::default();
        let tagged = parse(r#"{"hookEventName":"SessionStart","modelName":"Gemini Carbon (High)"}"#);
        assert!(t.note(agy_note("SessionStart", &tagged, t.view(), None)));
        assert_eq!((t.view().model.as_deref(), t.view().mode.as_deref()), (Some("Gemini Carbon"), Some("high")));

        let tool = parse(
            r#"{"hookEventName":"PreToolUse","toolCall":{"id":"t1","name":"run_command","args":{"CommandLine":"cargo check"}}}"#,
        );
        assert!(t.note(agy_note("PreToolUse", &tool, t.view(), None)));
        assert_eq!(t.view().mode.as_deref(), Some("high"));

        let untagged = parse(r#"{"hookEventName":"PreInvocation","modelName":"Gemini Flash"}"#);
        assert!(t.note(agy_note("PreInvocation", &untagged, t.view(), None)));
        assert_eq!((t.view().model.as_deref(), t.view().mode.as_deref()), (Some("Gemini Flash"), None));
    }

    #[test]
    fn the_agy_conversation_is_the_root_id_before_the_conversation_id_and_only_a_valid_one() {
        let of = |text: &str| agy_conversation(&parse(text));
        assert_eq!(of(r#"{"conversationId":"c1","rootConversationId":"r1"}"#).as_deref(), Some("r1"));
        assert_eq!(of(r#"{"conversationId":"c1"}"#).as_deref(), Some("c1"));
        assert_eq!(of(r#"{"conversationId":"c1","rootConversationId":"not valid"}"#).as_deref(), Some("c1"));
        assert_eq!(of(r#"{"conversationId":"c1","rootConversationId":""}"#).as_deref(), Some("c1"));
        let long = "a".repeat(super::super::agy::CONVERSATION_MAX + 1);
        for bad in ["", "-r", "a b", "a;b", "$(x)", long.as_str()] {
            assert_eq!(of(&format!(r#"{{"conversationId":"{bad}"}}"#)), None, "{bad:?}");
        }
        assert_eq!(of(r#"{"conversationId":7}"#), None);
        assert_eq!(of("{}"), None);
    }

    #[test]
    fn the_tracker_holds_the_conversation_of_the_last_agy_event_that_named_one() {
        let note = |t: &Tracker, event: &str, rest: &str| {
            agy_note(event, &parse(&format!(r#"{{"hookEventName":"{event}"{rest}}}"#)), t.view(), None)
        };
        let mut t = Tracker::default();
        assert!(t.note(note(&t, "SessionStart", r#","conversationId":"c1""#)), "the id alone is a change");
        assert_eq!(t.view().conversation.as_deref(), Some("c1"));
        assert!(!t.is_empty(), "an activity that holds only the id is sent");
        assert!(!t.note(note(&t, "PreInvocation", r#","conversationId":"c1""#)), "the same id again");
        assert!(!t.note(note(&t, "PreInvocation", "")), "an event without an id keeps what is held");
        assert!(!t.note(note(&t, "PreInvocation", r#","conversationId":"not valid""#)), "so does an invalid one");
        assert_eq!(t.view().conversation.as_deref(), Some("c1"));
        assert!(t.note(note(&t, "PreToolUse", r#","conversationId":"inner""#)), "a run inside it shows its id");
        assert!(t.note(note(&t, "PostInvocation", r#","conversationId":"c1""#)), "and the outer one's next event");
        assert_eq!(t.view().conversation.as_deref(), Some("c1"));
        assert!(t.note(note(&t, "SessionStart", r#","conversationId":"c2""#)), "another agy in the same tab");
        assert_eq!(t.view().conversation.as_deref(), Some("c2"));
        assert!(t.note(note(&t, "SessionStart", "")), "a start that names none does not keep the one before");
        assert_eq!(t.view().conversation, None);
        assert!(t.is_empty());
    }

    #[test]
    fn a_codex_note_names_no_conversation() {
        let n = codex_note("SessionStart", &parse(r#"{"hook_event_name":"SessionStart","conversationId":"c1"}"#));
        assert_eq!((n.conversation, n.clear_conversation), (None, false));
    }

    #[test]
    fn agy_cli_effort_and_mode_persist_across_later_untagged_hooks() {
        let cli = agy_cli_from_command(r#"agy --model "Gemini Carbon" --mode plan --effort high"#);
        let mut t = Tracker::default();
        let start = parse(r#"{"hookEventName":"SessionStart","conversationId":"c1"}"#);
        assert!(t.note(agy_note("SessionStart", &start, t.view(), Some(&cli))));
        assert_eq!((t.view().model.as_deref(), t.view().mode.as_deref()), (Some("Gemini Carbon (high)"), Some("plan")));

        let inv = parse(r#"{"hookEventName":"PreInvocation","modelName":"Gemini Carbon"}"#);
        assert!(!t.note(agy_note("PreInvocation", &inv, t.view(), Some(&cli))));
        assert_eq!((t.view().model.as_deref(), t.view().mode.as_deref()), (Some("Gemini Carbon (high)"), Some("plan")));

        let effort_only = agy_cli_from_command(r#"agy --model "Gemini Carbon" --effort high"#);
        let mut t2 = Tracker::default();
        t2.note(agy_note("SessionStart", &start, t2.view(), Some(&effort_only)));
        t2.note(agy_note("PreInvocation", &inv, t2.view(), Some(&effort_only)));
        assert_eq!((t2.view().model.as_deref(), t2.view().mode.as_deref()), (Some("Gemini Carbon"), Some("high")));
    }

    #[test]
    fn agy_cli_effort_is_kept_only_when_it_is_a_known_level() {
        for level in AGY_EFFORTS {
            let spaced = agy_cli_from_command(&format!("agy --effort {}", level.to_ascii_uppercase()));
            assert_eq!(spaced.effort.as_deref(), Some(level));
            let joined = agy_cli_from_command(&format!("agy --effort={level}"));
            assert_eq!(joined.effort.as_deref(), Some(level));
        }
        for word in ["plan", "highest", "hi", "(high)", "high low", "ultra"] {
            let args: Vec<String> = ["--model", "X", "--effort", word].into_iter().map(String::from).collect();
            let cli = agy_cli_from_args(&args);
            assert_eq!((cli.model.as_deref(), cli.effort), (Some("X"), None), "{word}");
        }
        assert_eq!(agy_cli_from_command("agy --effort=ultra --mode plan").effort, None);
        assert_eq!(agy_cli_from_command("agy --effort high --effort ultra").effort, None);

        let unknown = agy_cli_from_command("agy --model X --effort plan");
        let mut t = Tracker::default();
        let start = parse(r#"{"hookEventName":"SessionStart","conversationId":"c1"}"#);
        assert!(t.note(agy_note("SessionStart", &start, t.view(), Some(&unknown))));
        assert_eq!((t.view().model.as_deref(), t.view().mode.as_deref()), (Some("X"), None));
    }

    #[test]
    fn agy_session_start_rebuilds_mode_without_keeping_prior_run_mode() {
        let cli_plan = agy_cli_from_command("agy --mode plan");
        let mut t = Tracker::default();
        let run1 = parse(r#"{"hookEventName":"SessionStart","modelName":"Gemini Carbon (High)"}"#);
        assert!(t.note(agy_note("SessionStart", &run1, t.view(), Some(&cli_plan))));
        assert_eq!(t.view().mode.as_deref(), Some("plan"));

        let plain = AgyCli::default();
        let run2_flash = parse(r#"{"hookEventName":"SessionStart","modelName":"Gemini Flash"}"#);
        assert!(t.note(agy_note("SessionStart", &run2_flash, t.view(), Some(&plain))));
        assert_eq!((t.view().model.as_deref(), t.view().mode.as_deref()), (Some("Gemini Flash"), None));

        t.note(agy_note("SessionStart", &run1, t.view(), Some(&cli_plan)));
        assert_eq!(t.view().mode.as_deref(), Some("plan"));
        let run2_bare = parse(r#"{"hookEventName":"SessionStart","conversationId":"c2"}"#);
        assert!(t.note(agy_note("SessionStart", &run2_bare, t.view(), Some(&plain))));
        assert_eq!((t.view().model.as_deref(), t.view().mode.as_deref()), (None, None));
    }

    #[test]
    fn agy_run_command_extracts_flattened_command_line_and_deduplicates_by_call_id() {
        let empty = ProgramActivity::default();
        let agy_pre = |tool: &str, id: &str, args: &str| {
            parse(&format!(
                r#"{{"hookEventName":"PreToolUse","modelName":"Gemini Carbon (High)","toolCall":{{"id":"{id}","name":"{tool}","args":{args}}}}}"#
            ))
        };
        let n = agy_note(
            "",
            &agy_pre(
                "run_command",
                "call-1",
                r#"{"CommandLine":"cargo  test\n -p haetty-daemon","WaitMsBeforeAsync":5000}"#,
            ),
            &empty,
            None,
        );
        assert_eq!(n.command.as_deref(), Some("cargo test -p haetty-daemon"));
        assert_eq!(n.tool_id.as_deref(), Some("call-1"));
        assert!(n.files.is_empty());

        let mut tracker = Tracker::default();
        assert!(tracker.note(n));
        let post = parse(
            r#"{"hookEventName":"PostToolUse","toolCall":{"id":"call-1","name":"run_command","args":{"CommandLine":"cargo test -p haetty-daemon"}},"result":"ok"}"#,
        );
        assert!(!tracker.note(agy_note("PostToolUse", &post, tracker.view(), None)));
        assert_eq!(tracker.view().commands, ["cargo test -p haetty-daemon"]);
        let between = agy_pre("run_command", "call-9", r#"{"CommandLine":"git status"}"#);
        assert!(tracker.note(agy_note("PreToolUse", &between, tracker.view(), None)));
        assert!(
            !tracker.note(agy_note("PostToolUse", &post, tracker.view(), None)),
            "the Post of a seen call, arriving after another call's Pre, does not move its command to the front"
        );
        assert_eq!(tracker.view().commands, ["git status", "cargo test -p haetty-daemon"]);

        let non_shell = agy_note("PreToolUse", &agy_pre("search_web", "call-2", r#"{"query":"rust"}"#), &empty, None);
        assert_eq!(non_shell.command, None);
        let non_tool = agy_note(
            "PreInvocation",
            &parse(
                r#"{"hookEventName":"PreInvocation","toolCall":{"id":"c3","name":"run_command","args":{"CommandLine":"ls"}}}"#,
            ),
            &empty,
            None,
        );
        assert_eq!(non_tool.command, None);
    }

    #[test]
    fn agy_file_tools_extract_paths_from_pascal_and_snake_fields_and_deduplicate() {
        let empty = ProgramActivity::default();
        let agy_tool = |ev: &str, tool: &str, id: &str, args: &str| {
            parse(&format!(
                r#"{{"hookEventName":"{ev}","modelName":"Gemini Carbon (High)","toolCall":{{"id":"{id}","name":"{tool}","args":{args}}}}}"#
            ))
        };
        let n1 = agy_note(
            "PreToolUse",
            &agy_tool("PreToolUse", "edit_file", "f1", r#"{"Path":"/repo/src/lib.rs","Target":"a","Replacement":"b"}"#),
            &empty,
            None,
        );
        assert_eq!(n1.files, ["/repo/src/lib.rs"]);
        assert_eq!(n1.command, None);

        let n2 = agy_note(
            "PreToolUse",
            &agy_tool("PreToolUse", "write_file", "f2", r#"{"Path":"C:\\proj\\main.rs","Content":"fn main() {}"}"#),
            &empty,
            None,
        );
        assert_eq!(n2.files, [r"C:\proj\main.rs"]);

        let n3 = agy_note(
            "PreToolUse",
            &agy_tool("PreToolUse", "read_file", "f3", r#"{"Path":"/repo/Cargo.toml"}"#),
            &empty,
            None,
        );
        assert_eq!(n3.files, ["/repo/Cargo.toml"]);

        let patch = "*** Begin Patch\\n*** Update File: src/x.rs\\n*** Add File: src/y.rs\\n*** End Patch";
        let n4 = agy_note(
            "PreToolUse",
            &agy_tool("PreToolUse", "apply_patch", "f4", &format!(r#"{{"patch":"{patch}"}}"#)),
            &empty,
            None,
        );
        assert_eq!(n4.files, ["src/x.rs", "src/y.rs"]);

        let mut tracker = Tracker::default();
        assert!(tracker.note(n1));
        assert!(!tracker.note(agy_note(
            "PostToolUse",
            &agy_tool("PostToolUse", "edit_file", "f1", r#"{"Path":"/repo/src/lib.rs"}"#),
            tracker.view(),
            None,
        )));
        assert!(tracker.note(n2));
        assert!(tracker.note(n3));
        assert_eq!(tracker.view().files, ["/repo/Cargo.toml", r"C:\proj\main.rs", "/repo/src/lib.rs"]);
        assert!(
            !tracker.note(agy_note(
                "PostToolUse",
                &agy_tool("PostToolUse", "edit_file", "f1", r#"{"Path":"/repo/src/lib.rs"}"#),
                tracker.view(),
                None,
            )),
            "the Post of a seen call, arriving after other calls, does not move its file to the front"
        );
        assert_eq!(tracker.view().files, ["/repo/Cargo.toml", r"C:\proj\main.rs", "/repo/src/lib.rs"]);

        let other = agy_note(
            "PreToolUse",
            &agy_tool("PreToolUse", "invoke_subagent", "f5", r#"{"Role":"Reader","Prompt":"p"}"#),
            &empty,
            None,
        );
        assert!(other.files.is_empty() && other.command.is_none());
    }
}
