use std::collections::VecDeque;

use haetty_json::Json;
use haetty_proto::wire::ProgramActivity;

use super::event_name;

pub const KEEP: usize = 5;
const TEXT_MAX: usize = 300;
const SEEN: usize = 16;

pub const SHELL_TOOLS: [&str; 4] = ["bash", "shell", "local_shell", "exec_command"];
pub const FILE_TOOLS: [&str; 5] = ["apply_patch", "edit", "write", "multiedit", "read"];
pub const PATCH_HEADS: [&str; 4] = ["*** Add File: ", "*** Update File: ", "*** Delete File: ", "*** Move to: "];

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Note {
    pub model: Option<String>,
    pub mode: Option<String>,
    pub tool_id: Option<String>,
    pub command: Option<String>,
    pub files: Vec<String>,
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
        }
        if let Some(m) = n.mode {
            self.view.mode = Some(m);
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
}
