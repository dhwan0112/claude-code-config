use std::collections::{HashMap, VecDeque};

use haetty_proto::wire::{PreSnapshot, WireHunk, WirePatch};

use crate::edit;
use crate::json::Json;

pub const KEEP: usize = 64;

#[derive(Default)]
pub struct Patches {
    list: VecDeque<WirePatch>,
    pub gen: u64,
    stops: u32,
}

impl Patches {
    pub fn hook(&mut self, event: &str, j: &Json, pending: &HashMap<String, PreSnapshot>) -> bool {
        if matches!(event, "Stop" | "StopFailure") {
            self.stops = self.stops.saturating_add(1);
            return false;
        }
        let turn = self.stops;
        let tool = j.get("tool_name").and_then(Json::str).unwrap_or_default();
        let (Some(id), Some(input)) = (j.get("tool_use_id").and_then(Json::str), j.get("tool_input")) else {
            return false;
        };
        let Some(path) = edit::target(input).filter(|p| edit::is_edit_tool(tool) && !edit::looks_secret(p)) else {
            return false;
        };
        let hunks = match event {
            "PreToolUse" => {
                let Some(before) = pending.get(id).and_then(edit::base) else { return false };
                let Some(after) = edit::apply_edit(tool, input, Some(before)) else { return false };
                Some(hunks_of(before, &after))
            }
            "PostToolUse" => j.at(&["tool_response", "structuredPatch"]).and_then(Json::arr).map(structured),
            _ => return false,
        };
        let done = event == "PostToolUse";
        let old = self.list.iter().position(|p| p.id == id);
        match (hunks.filter(|h| !h.is_empty()), old) {
            (Some(hunks), Some(n)) => {
                let turn = self.list[n].turn;
                self.list[n] = WirePatch { id: id.into(), path: path.into(), done, hunks, turn }
            }
            (Some(hunks), None) => {
                self.list.push_back(WirePatch { id: id.into(), path: path.into(), done, hunks, turn });
                while self.list.len() > KEEP {
                    self.list.pop_front();
                }
            }
            (None, Some(n)) if done => {
                self.list.remove(n);
            }
            (None, _) => return false,
        }
        self.gen += 1;
        true
    }

    pub fn list(&self) -> Vec<WirePatch> {
        self.list.iter().cloned().collect()
    }
}

fn structured(hunks: &[Json]) -> Vec<WireHunk> {
    hunks
        .iter()
        .filter_map(|h| {
            Some(WireHunk {
                old_start: h.get("oldStart")?.num()? as u32,
                new_start: h.get("newStart")?.num()? as u32,
                lines: h.get("lines")?.arr()?.iter().filter_map(Json::str).map(str::to_string).collect(),
            })
        })
        .collect()
}

pub const MAX_LINES: usize = 2000;

pub fn of_transcript(line: &str) -> Vec<WirePatch> {
    if !line.contains("\"bashEditDiff\"") {
        return vec![];
    }
    let Ok(j) = Json::parse(line) else { return vec![] };
    let Some(diff) = j.at(&["toolUseResult", "bashEditDiff"]) else { return vec![] };
    if diff.get("screened").and_then(Json::bool) != Some(false) {
        return vec![];
    }
    let results = j.at(&["message", "content"]).and_then(Json::arr).unwrap_or_default();
    let Some(id) = results.iter().find_map(|c| c.get("tool_use_id").and_then(Json::str)) else { return vec![] };
    let files = diff.get("files").and_then(Json::arr).unwrap_or_default();
    files
        .iter()
        .enumerate()
        .filter_map(|(n, f)| {
            let path = f.get("filePath").and_then(Json::str).filter(|p| !edit::looks_secret(p))?;
            let count = |h: &Json, key: &str| h.get(key).and_then(Json::num).unwrap_or(0.0);
            let both: Vec<Json> = f
                .get("hunks")?
                .arr()?
                .iter()
                .filter(|h| count(h, "oldLines") > 0.0 && count(h, "newLines") > 0.0)
                .cloned()
                .collect();
            let mut hunks = structured(&both);
            for l in hunks.iter_mut().flat_map(|h| &mut h.lines) {
                l.truncate(l.trim_end_matches('\r').len());
            }
            let fits = hunks.iter().map(|h| h.lines.len()).sum::<usize>() <= MAX_LINES;
            (!hunks.is_empty() && fits).then(|| WirePatch {
                id: format!("{id}#{n}"),
                path: path.into(),
                done: true,
                hunks,
                turn: 0,
            })
        })
        .collect()
}

pub fn hunks_of(before: &str, after: &str) -> Vec<WireHunk> {
    if before.is_empty() {
        return vec![];
    }
    let diff = similar::TextDiff::configure().algorithm(similar::Algorithm::Myers).diff_lines(before, after);
    diff.grouped_ops(3)
        .iter()
        .filter_map(|group| {
            let first = group.first()?;
            let mut lines = vec![];
            for op in group {
                for c in diff.iter_changes(op) {
                    let mark = match c.tag() {
                        similar::ChangeTag::Equal => ' ',
                        similar::ChangeTag::Delete => '-',
                        similar::ChangeTag::Insert => '+',
                    };
                    lines.push(format!("{mark}{}", c.value().trim_end_matches(['\n', '\r']).replace('\t', "  ")));
                }
            }
            Some(WireHunk {
                old_start: first.old_range().start as u32 + 1,
                new_start: first.new_range().start as u32 + 1,
                lines,
            })
        })
        .collect()
}

pub type Span = (usize, usize);

pub fn changed_words(a: &str, b: &str) -> (Vec<Span>, Vec<Span>) {
    let d = similar::TextDiff::from_words(a, b);
    let (mut ra, mut rb, mut ia, mut ib) = (vec![], vec![], 0, 0);
    for c in d.iter_all_changes() {
        let n = c.value().chars().count();
        match c.tag() {
            similar::ChangeTag::Equal => {
                ia += n;
                ib += n;
            }
            similar::ChangeTag::Delete => {
                ra.push((ia, ia + n));
                ia += n;
            }
            similar::ChangeTag::Insert => {
                rb.push((ib, ib + n));
                ib += n;
            }
        }
    }
    (ra, rb)
}

#[cfg(test)]
mod tests {
    use super::*;
    use haetty_proto::wire::{Secret, SnapStatus};

    #[test]
    fn a_bash_result_in_the_transcript_gives_its_edited_files() {
        let file = |path: &str, old: u32, new: u32| {
            format!(
                r#"{{"filePath":"{path}","hunks":[{{"oldStart":3,"oldLines":{old},"newStart":4,"newLines":{new},"lines":[" a","-b","+c"]}}]}}"#
            )
        };
        let line = |files: &[String], screened: &str| {
            format!(
                r#"{{"message":{{"content":[{{"tool_use_id":"t1","type":"tool_result"}}]}},"toolUseResult":{{"bashEditDiff":{{"files":[{}]{screened}}}}}}}"#,
                files.join(",")
            )
        };
        let files = [file("/w/a.rs", 2, 2), file("/w/.env", 2, 2), file("/w/new.rs", 0, 2), file("/w/gone.rs", 2, 0)];
        let got = of_transcript(&line(&files, r#","screened":false"#));
        assert_eq!(got.len(), 1, "not a secret file, a new one or a deleted one");
        assert_eq!((got[0].id.as_str(), got[0].path.as_str(), got[0].done), ("t1#0", "/w/a.rs", true));
        assert_eq!((got[0].hunks[0].old_start, got[0].hunks[0].new_start), (3, 4));
        assert_eq!(got[0].hunks[0].lines, [" a", "-b", "+c"]);
        assert!(of_transcript(&line(&files, r#","screened":true"#)).is_empty(), "Claude Code held the lines back");
        assert!(of_transcript(&line(&files, "")).is_empty(), "nor when it does not say");
        assert!(of_transcript(r#"{"message":{"content":"\"bashEditDiff\""}}"#).is_empty(), "only the words");
        assert!(of_transcript(r#"{"toolUseResult":{"bashEditDiff":"#).is_empty(), "half a line");
        let crlf = line(&files[..1], r#","screened":false"#).replace(r#""+c""#, r#""+c\r""#);
        assert_eq!(of_transcript(&crlf)[0].hunks[0].lines, [" a", "-b", "+c"], "no CR on the screen");
        let long = |n: usize| {
            let lines = vec![r#""+c""#; n].join(",");
            of_transcript(&line(&files[..1], r#","screened":false"#).replace(r#"" a","-b","+c""#, &lines)).len()
        };
        assert_eq!((long(MAX_LINES), long(MAX_LINES + 1)), (1, 0), "a huge edit stays as drawn");
    }

    fn j(t: &str) -> Json {
        Json::parse(t).unwrap()
    }

    fn pending(id: &str, text: &str) -> HashMap<String, PreSnapshot> {
        let snap = PreSnapshot { path: "/w/a.py".into(), status: SnapStatus::Copied, text: Secret(Some(text.into())) };
        HashMap::from([(id.to_string(), snap)])
    }

    #[test]
    fn each_patch_carries_the_turn_the_state_counts() {
        let mut c = crate::state::Claude::default();
        let edit = |id: &str| {
            j(&format!(
                r#"{{"session_id":"s","tool_name":"Edit","tool_use_id":"{id}","tool_input":{{"file_path":"/w/a.py"}},"tool_response":{{"structuredPatch":[{{"oldStart":1,"oldLines":1,"newStart":1,"newLines":1,"lines":["-a","+b"]}}]}}}}"#
            ))
        };
        let s = j(r#"{"session_id":"s"}"#);
        let mut seen = vec![];
        c.hook("UserPromptSubmit", &s, 10, None);
        c.hook("PostToolUse", &edit("t1"), 11, None);
        seen.push(c.info.turns);
        c.hook("Stop", &s, 12, None);
        c.hook("UserPromptSubmit", &s, 13, None);
        c.hook("PostToolUse", &edit("t2"), 14, None);
        seen.push(c.info.turns);
        c.hook("StopFailure", &s, 15, None);
        c.hook("SessionStart", &j(r#"{"session_id":"s","source":"resume"}"#), 16, None);
        c.hook("UserPromptSubmit", &s, 17, None);
        c.hook("PostToolUse", &edit("t3"), 18, None);
        seen.push(c.info.turns);
        let turns: Vec<u32> = c.patches().1.iter().map(|p| p.turn).collect();
        assert_eq!(turns, seen, "a patch's turn is the state's count of ended turns when it was made");
        assert_eq!(turns, [0, 1, 2]);
    }

    #[test]
    fn a_waiting_edit_has_hunks_from_the_snapshot_and_its_post_tool_use_replaces_them() {
        let mut p = Patches::default();
        let pre = j(
            r#"{"tool_name":"Edit","tool_use_id":"t1","tool_input":{"file_path":"/w/a.py","old_string":"b","new_string":"B"}}"#,
        );
        assert!(p.hook("PreToolUse", &pre, &pending("t1", "a\nb\n\tc\nd\n")));
        let l = p.list();
        assert_eq!(l.len(), 1);
        assert!(!l[0].done);
        assert_eq!(l[0].hunks[0].lines, [" a", "-b", "+B", "   c", " d"]);
        assert_eq!((l[0].hunks[0].old_start, l[0].hunks[0].new_start), (1, 1));
        let post = j(
            r#"{"tool_name":"Edit","tool_use_id":"t1","tool_input":{"file_path":"/w/a.py"},"tool_response":{"structuredPatch":[{"oldStart":1,"oldLines":4,"newStart":1,"newLines":4,"lines":[" a","-b","+B","   c"," d"]}]}}"#,
        );
        assert!(p.hook("PostToolUse", &post, &HashMap::new()));
        let l = p.list();
        assert_eq!(l.len(), 1);
        assert!(l[0].done);
        assert_eq!(p.gen, 2);
    }

    #[test]
    fn secret_files_new_files_and_other_tools_give_no_patch() {
        let mut p = Patches::default();
        let env = j(
            r#"{"tool_name":"Edit","tool_use_id":"t1","tool_input":{"file_path":"/w/.env","old_string":"a","new_string":"b"}}"#,
        );
        assert!(!p.hook("PreToolUse", &env, &pending("t1", "a\n")));
        let new = j(
            r#"{"tool_name":"Write","tool_use_id":"t2","tool_input":{"file_path":"/w/n.py","content":"x\n"},"tool_response":{"type":"create","structuredPatch":[]}}"#,
        );
        assert!(!p.hook("PostToolUse", &new, &HashMap::new()));
        let read = j(r#"{"tool_name":"Read","tool_use_id":"t3","tool_input":{"file_path":"/w/a.py"}}"#);
        assert!(!p.hook("PreToolUse", &read, &pending("t3", "a\n")));
        assert!(p.list().is_empty());
        assert_eq!(p.gen, 0);
    }

    #[test]
    fn a_word_diff_marks_only_the_changed_words() {
        let (a, b) = changed_words("def add(a, b):", "def add_numbers(a, b):");
        assert_eq!(a, [(4, 10)]);
        assert_eq!(b, [(4, 18)]);
    }

    #[test]
    fn only_the_newest_patches_are_kept() {
        let mut p = Patches::default();
        for k in 0..KEEP + 5 {
            let post = j(&format!(
                r#"{{"tool_name":"Edit","tool_use_id":"t{k}","tool_input":{{"file_path":"/w/a.py"}},"tool_response":{{"structuredPatch":[{{"oldStart":1,"newStart":1,"lines":["-a","+b"]}}]}}}}"#
            ));
            p.hook("PostToolUse", &post, &HashMap::new());
        }
        let l = p.list();
        assert_eq!(l.len(), KEEP);
        assert_eq!(l[0].id, "t5");
    }
}
