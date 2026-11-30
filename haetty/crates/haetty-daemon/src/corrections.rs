//! Correction candidates and "caught by" lines (stage PL, DESIGN.md §13): what the hooks already report, read once
//! more for the moments the person probably corrected Claude. A candidate is a mark on the tab, never a record; the
//! person's note is written by the GUI or `haetty lesson add`.

use haetty_cc::correct::Candidate;
use haetty_cc::json::Json;
use haetty_cc::lessons;
use haetty_proto::wire::Correction;

use crate::Daemon;

/// A candidate's mark goes after this many further turns.
const MARK_TURNS: u32 = 3;
/// Files larger than this are not compared (a person's edit of them is not seen).
const MAX_READ: u64 = 512 * 1024;

fn read_small(path: &str) -> Option<String> {
    let m = std::fs::metadata(path).ok()?;
    if !m.is_file() || m.len() > MAX_READ {
        return None;
    }
    std::fs::read_to_string(path).ok()
}

fn wire(c: Candidate) -> Correction {
    Correction { kind: c.kind.as_str().to_string(), file: c.file, lines: c.lines, evidence: c.evidence, at_ms: c.at_ms }
}

/// Whether `name` occurs in `text` as a whole word (no letter, digit, `_`, `-`, `.` or `/` on either side).
pub(crate) fn names(text: &str, name: &str) -> bool {
    let part = |c: char| c.is_alphanumeric() || matches!(c, '_' | '-' | '.' | '/');
    !name.is_empty()
        && text.match_indices(name).any(|(i, _)| {
            !text[..i].chars().next_back().is_some_and(part) && !text[i + name.len()..].chars().next().is_some_and(part)
        })
}

/// The groups whose encoded lessons name a check that `text` names (L4: by the name only, never a guess).
pub(crate) fn caught(book: &lessons::Book, text: &str) -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = vec![];
    for l in book.lessons().filter(|l| l.state == lessons::State::Encoded) {
        for check in l.link.split_whitespace().filter(|t| !t.starts_with('#')) {
            if names(text, check) && !out.iter().any(|(g, c)| *g == l.group && c == check) {
                out.push((l.group.clone(), check.to_string()));
            }
        }
    }
    out
}

impl Daemon {
    /// After a hook event of `sid`: its correction signals, the mark's age, and a failed command's "caught by".
    pub(crate) fn corrections(&mut self, sid: &str, event: &str, json: &str, ts_ms: u64) {
        let Ok(j) = Json::parse(json) else { return };
        let Some(s) = self.sessions.get_mut(sid) else { return };
        let Some(cl) = s.claude.as_mut() else { return };
        let found = s.signals.hook(event, &j, ts_ms, &read_small);
        let mut changed = false;
        if let Some(c) = found.into_iter().last() {
            s.mark_turns = cl.info.turns;
            cl.info.correction = Some(wire(c));
            changed = true;
        } else if cl.info.correction.is_some() && cl.info.turns >= s.mark_turns.saturating_add(MARK_TURNS) {
            cl.info.correction = None;
            changed = true;
        }
        let mark = cl.info.correction.clone().filter(|_| changed);
        if let Some(c) = &mark {
            let lines = c.lines.map(|(a, b)| format!("{a}-{b}")).unwrap_or_default();
            self.event("correction", sid, &[("kind", &c.kind), ("file", &c.file), ("lines", &lines)]);
        }
        if changed {
            self.push_claude(sid);
        }
        if event == "PostToolUseFailure"
            && j.get("tool_name").and_then(Json::str) == Some("Bash")
            && j.get("is_interrupt").and_then(Json::bool) != Some(true)
        {
            let cwd = j.get("cwd").and_then(Json::str).unwrap_or_default();
            let error = j.get("error").and_then(Json::str).unwrap_or_default();
            if cwd.is_empty() || error.is_empty() {
                return;
            }
            let path = lessons::path_for(std::path::Path::new(cwd), &haetty_proto::paths::state_dir());
            let Ok(book) = lessons::read(&path) else { return };
            for (group, check) in caught(&book, error) {
                self.event("lesson_caught", sid, &[("group", &group), ("check", &check)]);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_check_is_named_only_as_a_whole_word() {
        assert!(names("FAIL tools/check-exec.sh: 2 files", "tools/check-exec.sh"));
        assert!(names("test lessons::tsv_escapes ... FAILED", "lessons::tsv_escapes"));
        assert!(!names("tools/check-exec.sh.bak failed", "tools/check-exec.sh"));
        assert!(!names("my-tools/check-exec.sh", "tools/check-exec.sh"));
        assert!(!names("anything", ""));
        let mut book = lessons::Book::parse("");
        for (id, group, state, link) in [
            ("L1", "exec bits", lessons::State::Encoded, "#137 tools/check-exec.sh"),
            ("L2", "exec bits", lessons::State::Encoded, "tools/check-exec.sh"),
            ("L3", "open one", lessons::State::Open, "tools/check-open.sh"),
        ] {
            book.add(lessons::Lesson {
                id: id.into(),
                time: "2026-12-01T00:00:00Z".into(),
                location: String::new(),
                signal: "note".into(),
                note: "n".into(),
                group: group.into(),
                state,
                link: link.into(),
                evidence: String::new(),
                incident: false,
            });
        }
        let text = "FAIL tools/check-exec.sh\nFAIL tools/check-open.sh\n#137";
        assert_eq!(caught(&book, text), vec![("exec bits".to_string(), "tools/check-exec.sh".to_string())]);
    }
}
