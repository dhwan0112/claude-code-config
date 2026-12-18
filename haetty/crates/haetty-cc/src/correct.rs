use std::collections::{HashMap, VecDeque};

use crate::edit;
use crate::json::Json;
use crate::settings::PRE_ALL;

const KEEP_FILES: usize = 8;
const KEEP_BYTES: usize = 512 << 10;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Rejected,
    Interrupted,
    PersonEdit,
    RepeatedFailure,
    Reedited,
}

impl Kind {
    pub fn as_str(self) -> &'static str {
        match self {
            Kind::Rejected => "rejected",
            Kind::Interrupted => "interrupted",
            Kind::PersonEdit => "person-edit",
            Kind::RepeatedFailure => "repeated-failure",
            Kind::Reedited => "re-edited",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Candidate {
    pub kind: Kind,
    pub file: String,
    pub lines: Option<(u32, u32)>,
    pub evidence: String,
    pub at_ms: u64,
}

struct Open {
    id: String,
    tool: String,
    file: Option<String>,
    asked: bool,
}

struct Kept {
    file: String,
    text: String,
    last_id: String,
}

#[derive(Default)]
pub struct Signals {
    open: Vec<Open>,
    running: bool,
    failures: HashMap<u64, u32>,
    ranges: HashMap<String, Vec<(u32, u32)>>,
    kept: VecDeque<Kept>,
}

fn fnv1a(s: &str) -> u64 {
    s.bytes().fold(0xcbf2_9ce4_8422_2325, |h, b| (h ^ u64::from(b)).wrapping_mul(0x0000_0100_0000_01b3))
}

fn cand(kind: Kind, file: &str, lines: Option<(u32, u32)>, evidence: &str, at_ms: u64) -> Candidate {
    Candidate { kind, file: file.to_string(), lines, evidence: evidence.to_string(), at_ms }
}

fn is_quiet(tool: &str) -> bool {
    edit::is_edit_tool(tool) || matches!(tool, "Read" | "Glob" | "Grep")
}

fn patch_ranges(j: &Json, tool: &str) -> Vec<(u32, u32)> {
    let hunks = j.at(&["tool_response", "structuredPatch"]).and_then(Json::arr).unwrap_or_default();
    let mut out: Vec<(u32, u32)> = hunks
        .iter()
        .filter_map(|h| {
            let start = (h.get("newStart")?.num()? as u32).max(1);
            let n = h.get("newLines").and_then(Json::num).unwrap_or(1.0) as u32;
            Some((start, start + n.max(1) - 1))
        })
        .collect();
    if out.is_empty() && tool == "Write" {
        if let Some(c) = j.at(&["tool_input", "content"]).and_then(Json::str) {
            out.push((1, (c.lines().count() as u32).max(1)));
        }
    }
    out
}

fn trimmed_lines(s: &str) -> Vec<&str> {
    let mut v: Vec<&str> = s.split('\n').map(|l| l.trim_end_matches([' ', '\t', '\r'])).collect();
    while v.last().is_some_and(|l| l.is_empty()) {
        v.pop();
    }
    v
}

fn only_trailing_whitespace(old: &str, new: &str) -> bool {
    trimmed_lines(old) == trimmed_lines(new)
}

fn changed_lines(old: &str, new: &str) -> (u32, u32) {
    let a: Vec<&str> = old.lines().collect();
    let b: Vec<&str> = new.lines().collect();
    let p = a.iter().zip(&b).take_while(|(x, y)| x == y).count();
    let room = a.len().min(b.len()) - p;
    let s = a.iter().rev().zip(b.iter().rev()).take(room).take_while(|(x, y)| x == y).count();
    let start = (p + 1).min(b.len().max(1)) as u32;
    let end = (b.len() - s) as u32;
    (start, end.max(start))
}

impl Signals {
    pub fn hook(&mut self, event: &str, j: &Json, ts_ms: u64, read: &dyn Fn(&str) -> Option<String>) -> Vec<Candidate> {
        if j.get("agent_id").and_then(Json::str).is_some_and(|a| !a.is_empty()) {
            return vec![];
        }
        let tool = j.get("tool_name").and_then(Json::str).unwrap_or_default();
        let id = j.get("tool_use_id").and_then(Json::str).unwrap_or_default();
        let file = if edit::is_edit_tool(tool) { j.get("tool_input").and_then(edit::target) } else { None };
        match event {
            "SessionStart" => {
                *self = Signals::default();
                vec![]
            }
            e if e == PRE_ALL || e == "PreToolUse" => {
                if !id.is_empty() && !self.open.iter().any(|o| o.id == id) {
                    self.open.push(Open { id: id.into(), tool: tool.into(), file: file.map(Into::into), asked: false });
                }
                vec![]
            }
            "PermissionRequest" => {
                if let Some(o) = self.open.iter_mut().rev().find(|o| o.tool == tool && o.file.as_deref() == file) {
                    o.asked = true;
                }
                vec![]
            }
            "PermissionDenied" => {
                self.open.retain(|o| o.id != id);
                vec![]
            }
            "Stop" | "StopFailure" => {
                self.running = false;
                self.open.clear();
                vec![]
            }
            "UserPromptSubmit" => self.prompt(ts_ms, read),
            "PostToolUse" => {
                self.open.retain(|o| o.id != id);
                self.after_tool(tool, id, file, j, ts_ms, read)
            }
            "PostToolUseFailure" => {
                self.open.retain(|o| o.id != id);
                if !is_quiet(tool) {
                    self.kept.clear();
                }
                self.failure(tool, id, j, ts_ms)
            }
            _ => vec![],
        }
    }

    fn prompt(&mut self, ts: u64, read: &dyn Fn(&str) -> Option<String>) -> Vec<Candidate> {
        let mut out = vec![];
        if self.running {
            let asked =
                self.open.iter().find(|o| o.asked && o.file.is_some()).or_else(|| self.open.iter().find(|o| o.asked));
            out.push(match asked {
                Some(o) => {
                    let file = o.file.as_deref().filter(|f| !edit::looks_secret(f)).unwrap_or_default();
                    cand(Kind::Rejected, file, None, &o.id, ts)
                }
                None => cand(Kind::Interrupted, "", None, "", ts),
            });
        }
        self.open.clear();
        self.running = true;
        let mut keep = VecDeque::new();
        for mut k in std::mem::take(&mut self.kept) {
            let Some(now) = read(&k.file) else { continue };
            if now != k.text && !only_trailing_whitespace(&k.text, &now) {
                out.push(cand(Kind::PersonEdit, &k.file, Some(changed_lines(&k.text, &now)), &k.last_id, ts));
            }
            k.text = now;
            keep.push_back(k);
        }
        self.kept = keep;
        out
    }

    fn failure(&mut self, tool: &str, id: &str, j: &Json, ts: u64) -> Vec<Candidate> {
        let interrupt = j.get("is_interrupt").and_then(Json::bool).unwrap_or(false);
        let cmd = j.at(&["tool_input", "command"]).and_then(Json::str);
        let (true, false, Some(cmd)) = (tool == "Bash", interrupt, cmd) else { return vec![] };
        let n = self.failures.entry(fnv1a(cmd.trim())).or_insert(0);
        *n += 1;
        if *n >= 2 {
            vec![cand(Kind::RepeatedFailure, "", None, id, ts)]
        } else {
            vec![]
        }
    }

    fn after_tool(
        &mut self,
        tool: &str,
        id: &str,
        file: Option<&str>,
        j: &Json,
        ts: u64,
        read: &dyn Fn(&str) -> Option<String>,
    ) -> Vec<Candidate> {
        if !is_quiet(tool) {
            self.kept.clear();
        }
        let Some(file) = file.filter(|f| !edit::looks_secret(f)) else { return vec![] };
        let mut out = vec![];
        let list = self.ranges.entry(file.to_string()).or_default();
        for (a, b) in patch_ranges(j, tool) {
            let overlap = |r: &(u32, u32)| r.0 <= b && a <= r.1;
            if list.iter().filter(|r| overlap(r)).count() >= 2 {
                out.push(cand(Kind::Reedited, file, Some((a, b)), id, ts));
                list.retain(|r| !overlap(r));
            }
            list.push((a, b));
        }
        self.kept.retain(|k| k.file != file);
        if let Some(text) = read(file).filter(|t| t.len() <= KEEP_BYTES) {
            self.kept.push_back(Kept { file: file.into(), text, last_id: id.into() });
            while self.kept.len() > KEEP_FILES {
                self.kept.pop_front();
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn j(t: &str) -> Json {
        Json::parse(t).unwrap()
    }

    type Ev = (&'static str, String);

    fn feed_with(s: &mut Signals, evs: &[Ev], read: &dyn Fn(&str) -> Option<String>) -> Vec<Candidate> {
        let mut all = vec![];
        for (n, (e, body)) in evs.iter().enumerate() {
            all.extend(s.hook(e, &j(body), n as u64, read));
        }
        all
    }

    fn run(s: &mut Signals, evs: &[Ev]) -> Vec<Candidate> {
        feed_with(s, evs, &|_| None)
    }

    fn up() -> Ev {
        ("UserPromptSubmit", r#"{"prompt":"x"}"#.into())
    }

    fn stop() -> Ev {
        ("Stop", "{}".into())
    }

    fn tool(ev: &'static str, name: &str, id: &str, input: &str) -> Ev {
        (ev, format!(r#"{{"tool_name":"{name}","tool_use_id":"{id}","tool_input":{input}}}"#))
    }

    fn write(path: &str) -> String {
        format!(r#"{{"file_path":"{path}","content":"a\nb\n"}}"#)
    }

    fn perm(name: &str, input: &str) -> Ev {
        ("PermissionRequest", format!(r#"{{"tool_name":"{name}","tool_input":{input}}}"#))
    }

    fn kinds(c: &[Candidate]) -> Vec<Kind> {
        c.iter().map(|c| c.kind).collect()
    }

    #[test]
    fn allowed_tool_gives_nothing() {
        let mut s = Signals::default();
        let w = write("/p/a.rs");
        let evs = [
            up(),
            tool("PreToolUse", "Write", "t1", &w),
            perm("Write", &w),
            tool("PostToolUse", "Write", "t1", &w),
            stop(),
            up(),
        ];
        let c = run(&mut s, &evs);
        assert!(c.is_empty(), "{c:?}");
    }

    #[test]
    fn esc_reject_of_a_write() {
        let mut s = Signals::default();
        let w = write("/p/a.rs");
        let evs =
            [up(), tool("PreToolUse", "Write", "t1", &w), tool(PRE_ALL, "Write", "t1", &w), perm("Write", &w), up()];
        let c = run(&mut s, &evs);
        assert_eq!(c.len(), 1);
        assert_eq!(
            (c[0].kind, c[0].file.as_str(), c[0].evidence.as_str(), c[0].at_ms),
            (Kind::Rejected, "/p/a.rs", "t1", 4)
        );
    }

    #[test]
    fn tell_claude_differently_is_rejected() {
        let mut s = Signals::default();
        let w = write("/p/a.rs");
        let c = run(&mut s, &[up(), tool("PreToolUse", "Write", "t1", &w), perm("Write", &w), up(), stop()]);
        assert_eq!(kinds(&c), [Kind::Rejected]);
    }

    #[test]
    fn esc_mid_turn_is_interrupted() {
        let mut s = Signals::default();
        let c = run(&mut s, &[up(), up()]);
        assert_eq!(kinds(&c), [Kind::Interrupted]);
        assert_eq!(c[0].file, "");
        let c = run(&mut s, &[tool(PRE_ALL, "Read", "r", r#"{"file_path":"/p/a"}"#), up()]);
        assert_eq!(kinds(&c), [Kind::Interrupted], "an unasked open call is no rejection");
    }

    #[test]
    fn bash_asked_then_esc_is_rejected_without_file() {
        let mut s = Signals::default();
        let b = r#"{"command":"rm x"}"#;
        let c = run(&mut s, &[up(), tool(PRE_ALL, "Bash", "b1", b), perm("Bash", b), up()]);
        assert_eq!(kinds(&c), [Kind::Rejected]);
        assert_eq!((c[0].file.as_str(), c[0].evidence.as_str()), ("", "b1"));
    }

    #[test]
    fn first_prompt_and_stop_then_prompt_give_nothing() {
        let mut s = Signals::default();
        assert!(run(&mut s, &[up()]).is_empty());
        assert!(run(&mut s, &[stop(), up()]).is_empty());
    }

    #[test]
    fn subagents_are_ignored() {
        let mut s = Signals::default();
        let w = write("/p/a.rs");
        let sub = |ev: &'static str| {
            (ev, format!(r#"{{"agent_id":"ag","tool_name":"Write","tool_use_id":"s1","tool_input":{w}}}"#))
        };
        let c = run(&mut s, &[up(), sub("PreToolUse"), sub("PermissionRequest"), up()]);
        assert_eq!(kinds(&c), [Kind::Interrupted]);
    }

    #[test]
    fn permission_denied_closes_without_candidate() {
        let mut s = Signals::default();
        let b = r#"{"command":"rm x"}"#;
        let evs = [
            up(),
            tool(PRE_ALL, "Bash", "b1", b),
            perm("Bash", b),
            tool("PermissionDenied", "Bash", "b1", b),
            stop(),
            up(),
        ];
        let c = run(&mut s, &evs);
        assert!(c.is_empty(), "{c:?}");
    }

    fn fail(id: &str, cmd: &str, interrupt: bool) -> Ev {
        (
            "PostToolUseFailure",
            format!(
                r#"{{"tool_name":"Bash","tool_use_id":"{id}","tool_input":{{"command":"{cmd}"}},"error":"e","is_interrupt":{interrupt}}}"#
            ),
        )
    }

    #[test]
    fn repeated_failure() {
        let mut s = Signals::default();
        assert!(run(&mut s, &[fail("a", "make", false)]).is_empty());
        let c = run(&mut s, &[fail("b", " make ", false)]);
        assert_eq!(kinds(&c), [Kind::RepeatedFailure]);
        assert_eq!(c[0].evidence, "b");
        assert_eq!(run(&mut s, &[fail("c", "make", false)]).len(), 1, "again at every further failure");
        let mut s = Signals::default();
        assert!(run(&mut s, &[fail("a", "make a", false), fail("b", "make b", false)]).is_empty());
        let mut s = Signals::default();
        assert!(run(&mut s, &[fail("a", "make", true), fail("b", "make", true), fail("c", "make", false)]).is_empty());
    }

    fn post_edit(id: &str, path: &str, start: u32, n: u32) -> Ev {
        (
            "PostToolUse",
            format!(
                r#"{{"tool_name":"Edit","tool_use_id":"{id}","tool_input":{{"file_path":"{path}","old_string":"a","new_string":"b"}},"tool_response":{{"structuredPatch":[{{"newStart":{start},"newLines":{n}}}]}}}}"#
            ),
        )
    }

    #[test]
    fn reedited_after_three_overlapping_edits() {
        let mut s = Signals::default();
        let evs =
            [post_edit("e1", "/p/a.rs", 10, 5), post_edit("e2", "/p/a.rs", 12, 3), post_edit("e3", "/p/a.rs", 14, 4)];
        let c = run(&mut s, &evs);
        assert_eq!(c.len(), 1);
        assert_eq!((c[0].kind, c[0].file.as_str(), c[0].lines), (Kind::Reedited, "/p/a.rs", Some((14, 17))));
        assert_eq!(c[0].evidence, "e3");
        assert!(run(&mut s, &[post_edit("e4", "/p/a.rs", 14, 2)]).is_empty(), "earlier ranges forgotten");
        assert_eq!(run(&mut s, &[post_edit("e5", "/p/a.rs", 14, 2)]).len(), 1);
    }

    #[test]
    fn disjoint_edits_are_not_reedits() {
        let mut s = Signals::default();
        let evs = [
            post_edit("e1", "/p/a.rs", 1, 2),
            post_edit("e2", "/p/a.rs", 10, 2),
            post_edit("e3", "/p/a.rs", 20, 2),
            post_edit("e4", "/p/b.rs", 1, 2),
        ];
        let c = run(&mut s, &evs);
        assert!(c.is_empty(), "{c:?}");
    }

    #[test]
    fn write_without_patch_uses_the_content() {
        let mut s = Signals::default();
        let w = write("/p/a.rs");
        let wr = |id: &str| tool("PostToolUse", "Write", id, &w);
        let c = run(&mut s, &[wr("w1"), wr("w2"), wr("w3")]);
        assert_eq!(kinds(&c), [Kind::Reedited]);
        assert_eq!(c[0].lines, Some((1, 2)));
    }

    #[test]
    fn secret_paths_are_never_read() {
        let mut s = Signals::default();
        let guard = |p: &str| -> Option<String> {
            if edit::looks_secret(p) {
                panic!("read {p}");
            }
            None
        };
        let w = write("/p/.env");
        let post = |id: &str| tool("PostToolUse", "Write", id, &w);
        let evs =
            [up(), tool("PreToolUse", "Write", "w1", &w), perm("Write", &w), post("w1"), post("w2"), post("w3"), up()];
        let c = feed_with(&mut s, &evs, &guard);
        assert_eq!(kinds(&c), [Kind::Interrupted], "{c:?}");
    }

    #[test]
    fn non_edit_files_are_never_read() {
        let mut s = Signals::default();
        let b = r#"{"command":"ls","file_path":"/p/a"}"#;
        let evs = [up(), tool("PostToolUse", "Bash", "b", b), tool("PostToolUse", "Read", "r", b), up()];
        feed_with(&mut s, &evs, &|p| panic!("read {p}"));
    }

    fn temp(name: &str) -> std::path::PathBuf {
        let d = std::env::temp_dir().join(format!("haetty-correct-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    fn reader(p: &str) -> Option<String> {
        std::fs::read_to_string(p).ok()
    }

    #[test]
    fn person_edit_is_found_once() {
        let dir = temp("person");
        let path = dir.join("a.txt");
        let ps = path.to_str().unwrap().to_string();
        std::fs::write(&path, "one\ntwo\nthree\nfour\n").unwrap();
        let mut s = Signals::default();
        let w = format!(r#"{{"file_path":{ps:?},"content":"x"}}"#);
        assert!(feed_with(&mut s, &[up(), tool("PostToolUse", "Write", "w1", &w), stop()], &reader).is_empty());
        std::fs::write(&path, "one\nTWO\nTHREE\nfour\n").unwrap();
        let c = feed_with(&mut s, &[up()], &reader);
        assert_eq!(c.len(), 1, "{c:?}");
        assert_eq!((c[0].kind, c[0].file.as_str(), c[0].lines), (Kind::PersonEdit, ps.as_str(), Some((2, 3))));
        assert_eq!(c[0].evidence, "w1");
        assert!(feed_with(&mut s, &[stop(), up()], &reader).is_empty(), "fires once");
        std::fs::write(&path, "one\nTWO\nfour\n").unwrap();
        let c = feed_with(&mut s, &[stop(), up()], &reader);
        assert_eq!(kinds(&c), [Kind::PersonEdit]);
        assert_eq!(c[0].lines, Some((3, 3)), "a deletion is one line");
        std::fs::remove_file(&path).unwrap();
        assert!(feed_with(&mut s, &[stop(), up()], &reader).is_empty(), "deleted file gives nothing");
        std::fs::write(&path, "z").unwrap();
        assert!(feed_with(&mut s, &[stop(), up()], &reader).is_empty(), "and is forgotten");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_format_on_save_is_not_a_person_edit() {
        let dir = temp("fmt");
        let path = dir.join("a.txt");
        let ps = path.to_str().unwrap().to_string();
        std::fs::write(&path, "one\ntwo  \nthree").unwrap();
        let mut s = Signals::default();
        let w = format!(r#"{{"file_path":{ps:?},"content":"x"}}"#);
        feed_with(&mut s, &[up(), tool("PostToolUse", "Write", "w1", &w), stop()], &reader);
        for text in ["one\ntwo  \nthree\n", "one\ntwo\nthree\n\n\n", "one\r\ntwo\t\r\nthree\r\n"] {
            std::fs::write(&path, text).unwrap();
            assert!(feed_with(&mut s, &[up(), stop()], &reader).is_empty(), "{text:?}");
        }
        std::fs::write(&path, " one\ntwo\nthree\n").unwrap();
        assert_eq!(kinds(&feed_with(&mut s, &[up(), stop()], &reader)), [Kind::PersonEdit], "indentation counts");
        std::fs::write(&path, " one\ntwo\nTHREE  \n").unwrap();
        let c = feed_with(&mut s, &[up(), stop()], &reader);
        assert_eq!(
            (kinds(&c), c[0].lines),
            (vec![Kind::PersonEdit], Some((3, 3))),
            "a real edit plus whitespace counts"
        );
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_bash_call_between_edit_and_change_hides_the_person_edit() {
        let dir = temp("bash");
        let path = dir.join("a.txt");
        let ps = path.to_str().unwrap().to_string();
        std::fs::write(&path, "one\n").unwrap();
        let mut s = Signals::default();
        let w = format!(r#"{{"file_path":{ps:?},"content":"x"}}"#);
        let b = r#"{"command":"fmt"}"#;
        feed_with(
            &mut s,
            &[up(), tool("PostToolUse", "Write", "w1", &w), tool("PostToolUse", "Bash", "b1", b)],
            &reader,
        );
        std::fs::write(&path, "formatted\n").unwrap();
        assert!(feed_with(&mut s, &[stop(), up()], &reader).is_empty());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn changed_lines_cases() {
        assert_eq!(changed_lines("a\nb\nc", "a\nB\nc"), (2, 2));
        assert_eq!(changed_lines("a\nb\nc", "a\nc"), (2, 2));
        assert_eq!(changed_lines("a\nb", "a"), (1, 1));
        assert_eq!(changed_lines("a", "a\nb\nc"), (2, 3));
        assert_eq!(changed_lines("a\n", "a"), (1, 1));
    }

    #[test]
    fn session_start_resets() {
        let mut s = Signals::default();
        let c = run(&mut s, &[up(), ("SessionStart", "{}".into()), up()]);
        assert!(c.is_empty());
    }
}
